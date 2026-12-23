#![no_std]

mod helpers;
mod models;
mod settings;

#[cfg(test)]
mod test;

use crate::{helpers::*, models::*, settings::*};
use aidoku::{
    Chapter, DeepLinkHandler, DeepLinkResult, DynamicFilters, DynamicSettings, Filter, FilterValue,
    Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, LinkValue, Manga,
    MangaPageResult, MangaStatus, NotificationHandler, Page, PageContent, Result, Setting, Source,
    ToggleSetting, UpdateStrategy,
    alloc::{boxed::Box, format, string::String, string::ToString, vec, vec::Vec},
    imports::{canvas::ImageRef, defaults::defaults_get, net::Request, std::send_partial_result},
    prelude::*,
};

const BASE_URL: &str = "https://comic-walker.com";
const API_URL: &str = "https://comic-walker.com/api";
const PAGE_LIMIT: i32 = 30;
const IMAGE_SIZE: &str = "width:1284";

const HIDE_LOCKED_PREF_KEY: &str = "hide_locked";

// Author roles that map to the "Author" field in Aidoku.
const AUTHOR_ROLES: &[&str] = &["原作", "著者"];
// Roles that map to the "Artist" field in Aidoku.
const ARTIST_ROLES: &[&str] = &["漫画", "作画", "著者"];

// Home section IDs.
const SECTION_POPULAR: &str = "popular";
const SECTION_LATEST: &str = "latest";
const SECTION_ORIGINAL: &str = "original";
const SECTION_COMPLETED: &str = "completed";

type SectionFilter = Box<dyn Fn(&SeriesResult) -> bool>;

struct KadoComi;

impl Source for KadoComi {
    fn new() -> Self {
        Self
    }

    fn get_search_manga_list(
        &self,
        query: Option<String>,
        page: i32,
        filters: Vec<FilterValue>,
    ) -> Result<MangaPageResult> {
        // Parse sort filter.
        let sort_index = filters
            .iter()
            .find_map(|f| match f {
                FilterValue::Sort { index, .. } => Some(*index as usize),
                _ => None,
            })
            .unwrap_or(0);
        let sort_by = match sort_index {
            1 => "update",
            _ => "popularity",
        };

        // Parse client-side filters from the declarative filter set.
        let filter_status = filters.iter().find_map(|f| match f {
            FilterValue::Select { id, value } if id == "status" => Some(value.as_str()),
            _ => None,
        });
        let filter_original = filters.iter().find_map(|f| match f {
            FilterValue::Select { id, value } if id == "original" => Some(value == "original"),
            _ => None,
        });

        let offset = (page - 1) * PAGE_LIMIT;
        let query_str = query.as_deref().unwrap_or("");
        // Fetch enough results for client-side filtering.
        let fetch_limit = 100;
        let url = format!(
            "{}/search/keywords?keywords={}&limit={}&offset={}&sortBy={}",
            API_URL,
            percent_encode(query_str),
            fetch_limit,
            offset,
            sort_by
        );
        let response: SeriesResponse = Request::get(&url)?.json_owned()?;

        let mangas: Vec<Manga> = response
            .result
            .into_iter()
            .filter(|r| {
                // Status filter.
                if let Some(status) = filter_status {
                    let s = r.serialization_status.as_deref().unwrap_or("");
                    let matches = match status {
                        "ongoing" => s.eq_ignore_ascii_case("ongoing"),
                        "finished" => s.eq_ignore_ascii_case("finished"),
                        _ => true,
                    };
                    if !matches {
                        return false;
                    }
                }
                // Original filter.
                if let Some(original) = filter_original
                    && r.is_original.unwrap_or(false) != original
                {
                    return false;
                }
                true
            })
            .map(|r| r.to_manga(&format!("/detail/{}", r.code)))
            .collect();

        let total = response
            .total
            .or(response.pagination.as_ref().map(|p| p.total))
            .unwrap_or(0);
        let has_next = offset + PAGE_LIMIT < total;
        let entries: Vec<Manga> = mangas.into_iter().take(PAGE_LIMIT as usize).collect();
        Ok(MangaPageResult {
            entries,
            has_next_page: has_next,
        })
    }

    fn get_manga_update(
        &self,
        mut manga: Manga,
        needs_details: bool,
        needs_chapters: bool,
    ) -> Result<Manga> {
        let hide_locked = defaults_get::<bool>(HIDE_LOCKED_PREF_KEY).unwrap_or(false);
        if needs_details || needs_chapters {
            let work_code = manga.key.trim_start_matches("/detail/");
            let url = format!("{}/contents/details/work?workCode={}", API_URL, work_code);
            let response: DetailsResponse = Request::get(&url)?.json_owned()?;
            if needs_details {
                let work_manga = response.work.to_manga(&manga.key);
                manga.title = work_manga.title;
                manga.cover = work_manga.cover;
                manga.description = work_manga.description;
                manga.authors = work_manga.authors;
                manga.artists = work_manga.artists;
                manga.tags = work_manga.tags;
                manga.status = work_manga.status;
                manga.content_rating = work_manga.content_rating;
                manga.url = work_manga.url;
                // Completed manga don't need periodic refreshes.
                manga.update_strategy = if work_manga.status == MangaStatus::Completed {
                    UpdateStrategy::Never
                } else {
                    UpdateStrategy::Always
                };
                // Schedule next refresh from the API's next-update date, if available.
                if let Some(nu) = &response.work.next_update_date_text
                    && let Some(ts) = parse_date(nu)
                {
                    manga.next_update_time = Some(ts);
                }
            }
            if needs_chapters {
                let chapters: Vec<Chapter> = response
                    .latest_episodes
                    .result
                    .into_iter()
                    .map(|e| e.to_chapter(&response.work.code))
                    .filter(|c| !hide_locked || !c.locked)
                    .collect();
                manga.chapters = Some(chapters);
            }
        }
        Ok(manga)
    }

    fn get_page_list(&self, _manga: Manga, chapter: Chapter) -> Result<Vec<Page>> {
        let episode_id = chapter.key;
        let url = format!(
            "{}/contents/viewer?episodeId={}&imageSizeType={}",
            API_URL, episode_id, IMAGE_SIZE
        );
        let response: ViewerResponse = Request::get(&url)?.json_owned()?;
        if response.manuscripts.is_empty() {
            bail!("このチャプターは非公開です\nChapter is not available!");
        }
        let manuscripts = response.manuscripts;
        let requests: Vec<Request> = manuscripts
            .iter()
            .map(|m| Request::get(&m.drm_image_url))
            .collect::<core::result::Result<Vec<Request>, _>>()?;
        let responses = Request::send_all(requests);
        let mut pages = Vec::with_capacity(responses.len());
        for (manuscript, resp) in manuscripts.into_iter().zip(responses) {
            let resp = resp?;
            let data = resp.get_data()?;
            let decrypted = if manuscript.drm_mode.as_deref() == Some("raw") {
                data
            } else {
                xor_decrypt(&data, &manuscript.drm_hash)
            };
            let image = ImageRef::new(&decrypted);
            pages.push(Page {
                content: PageContent::image(image),
                thumbnail: None,
                has_description: false,
                description: None,
            });
        }
        Ok(pages)
    }
}

impl DynamicFilters for KadoComi {
    fn get_dynamic_filters(&self) -> Result<Vec<Filter>> {
        Ok(Vec::from([
            Filter::note("Search and filters are applied together"),
            Filter::from(aidoku::SortFilter {
                id: "sort".into(),
                title: Some("Sort by".into()),
                can_ascend: false,
                options: Vec::from(["人気順".into(), "更新順".into(), "関連順".into()]),
                default: Some(aidoku::SortFilterDefault {
                    index: 0,
                    ascending: false,
                }),
                ..Default::default()
            }),
            Filter::from(aidoku::SelectFilter {
                id: "status".into(),
                title: Some("Status".into()),
                is_genre: false,
                uses_tag_style: false,
                options: Vec::from(["Any".into(), "Ongoing".into(), "Completed".into()]),
                ids: Some(Vec::from([
                    "any".into(),
                    "ongoing".into(),
                    "finished".into(),
                ])),
                default: Some("any".into()),
                ..Default::default()
            }),
            Filter::from(aidoku::SelectFilter {
                id: "original".into(),
                title: Some("Original".into()),
                is_genre: false,
                uses_tag_style: false,
                options: Vec::from(["Any".into(), "Original Works".into(), "Adaptations".into()]),
                ids: Some(Vec::from([
                    "any".into(),
                    "original".into(),
                    "adaptation".into(),
                ])),
                default: Some("any".into()),
                ..Default::default()
            }),
        ]))
    }
}

/// Enrich a SeriesResult manga with full details from the details API.
/// Returns full description (summary) and real genre tags (genre/subGenre/tags).
fn enrich_manga(series: &SeriesResult, key: &str) -> Result<Manga> {
    let url = format!("{API_URL}/contents/details/work?workCode={}", series.code);
    let response: DetailsResponse = Request::get(&url)?.json_owned()?;
    Ok(response.work.to_manga(key))
}

impl Home for KadoComi {
    fn get_home(&self) -> Result<HomeLayout> {
        let sections: Vec<(&str, &str, &str, &str, bool)> = vec![
            (
                SECTION_POPULAR,
                "人気",
                "よく読まれている作品",
                "/ranking",
                true,
            ),
            (
                SECTION_LATEST,
                "新着",
                "新しいタイトル",
                "/series/new",
                false,
            ),
            (
                SECTION_ORIGINAL,
                "オリジナル",
                "カドコミ発オリジナル",
                "/search/keywords",
                false,
            ),
            (
                SECTION_COMPLETED,
                "完結",
                "読み終えられる作品",
                "/ranking",
                false,
            ),
        ];

        // Send layout with empty placeholders first.
        let components: Vec<HomeComponent> = sections
            .iter()
            .map(|(_id, name, subtitle, _endpoint, is_big)| HomeComponent {
                title: Some(name.to_string()),
                subtitle: Some(subtitle.to_string()),
                value: if *is_big {
                    HomeComponentValue::empty_big_scroller()
                } else {
                    HomeComponentValue::empty_scroller()
                },
            })
            .collect();

        send_partial_result(&HomePartialResult::Layout(HomeLayout { components }));

        // Fill each section with data.
        for (_id, name, subtitle, endpoint, is_big) in sections {
            let (url, should_include): (String, SectionFilter) = match endpoint {
                "/ranking" => {
                    if _id == SECTION_COMPLETED {
                        // Completed: use search with no keywords, filter by status.
                        (
                            format!(
                                "{API_URL}/search/keywords?keywords=&limit=100&offset=0&sortBy=popularity"
                            ),
                            Box::new(|r: &SeriesResult| {
                                r.serialization_status
                                    .as_deref()
                                    .is_some_and(|s| s.eq_ignore_ascii_case("finished"))
                            }),
                        )
                    } else {
                        (
                            format!("{API_URL}/ranking?limit=100&offset=0"),
                            Box::new(|_| true),
                        )
                    }
                }
                "/series/new" => (
                    format!("{API_URL}/series/new?limit=100&offset=0"),
                    Box::new(|_| true),
                ),
                "/search/keywords" => {
                    // Original: fetch popular works, filter by is_original.
                    (
                        format!(
                            "{API_URL}/search/keywords?keywords=&limit=100&offset=0&sortBy=popularity"
                        ),
                        Box::new(|r: &SeriesResult| r.is_original.unwrap_or(false)),
                    )
                }
                _ => continue,
            };

            match Request::get(&url)?.send() {
                Ok(response) => {
                    let data: SeriesResponse = match response.get_json_owned() {
                        Ok(d) => d,
                        Err(_) => continue,
                    };

                    // Enrich each manga with full details (summary description + genre tags)
                    let mut enriched_mangas: Vec<Manga> = Vec::new();
                    for r in data.result.into_iter().filter(should_include).take(21) {
                        let key = format!("/detail/{}", r.code);
                        let manga = match enrich_manga(&r, &key) {
                            Ok(m) => m,
                            Err(_) => r.to_manga(&key),
                        };
                        enriched_mangas.push(manga);
                    }

                    let value = if is_big {
                        HomeComponentValue::BigScroller {
                            entries: enriched_mangas,
                            auto_scroll_interval: Some(8.0),
                        }
                    } else {
                        // For Scroller sections, hide author names and description:
                        // - subtitle = None (clean entries, no text under title)
                        // - clear authors from inner Manga
                        let links: Vec<Link> = enriched_mangas
                            .into_iter()
                            .map(|m| Link {
                                title: m.title.clone(),
                                subtitle: None,
                                image_url: m.cover.clone(),
                                value: Some(LinkValue::Manga(Manga { authors: None, ..m })),
                            })
                            .collect();
                        HomeComponentValue::Scroller {
                            entries: links,
                            listing: None,
                        }
                    };

                    send_partial_result(&HomePartialResult::Component(HomeComponent {
                        title: Some(name.to_string()),
                        subtitle: Some(subtitle.to_string()),
                        value,
                    }));
                }
                Err(_) => continue,
            }
        }

        Ok(HomeLayout::default())
    }
}

impl DynamicSettings for KadoComi {
    fn get_dynamic_settings(&self) -> Result<Vec<Setting>> {
        let hide_locked = defaults_get::<bool>(HIDE_LOCKED_PREF_KEY).unwrap_or(false);
        let hide_nsfw = defaults_get::<bool>("hide_nsfw").unwrap_or(false);

        let mut settings: Vec<Setting> = vec![
            ToggleSetting {
                key: HIDE_LOCKED_PREF_KEY.into(),
                title: "非公開チャプターを非表示".into(),
                notification: Some("settings".into()),
                refreshes: Some(vec!["settings".into()]),
                default: hide_locked,
                ..Default::default()
            }
            .into(),
            ToggleSetting {
                key: "hide_nsfw".into(),
                title: "NSFW コンテンツを非表示".into(),
                notification: Some("settings".into()),
                refreshes: Some(vec!["settings".into(), "listings".into()]),
                default: hide_nsfw,
                ..Default::default()
            }
            .into(),
        ];

        if hide_locked {
            settings.push(
                ToggleSetting {
                    key: "hide_locked_info".into(),
                    title: "ロック済みチャプターはチャプター一覧から非表示になります。".into(),
                    ..Default::default()
                }
                .into(),
            );
        }

        Ok(settings)
    }
}

impl DeepLinkHandler for KadoComi {
    fn handle_deep_link(&self, url: String) -> Result<Option<DeepLinkResult>> {
        let path = url.strip_prefix(BASE_URL).unwrap_or(&url);
        let rest = path.strip_prefix("/detail/").unwrap_or(path);
        let work_code = rest.split('/').next().unwrap_or(rest);
        if rest.contains("/episodes/") {
            let episode_code = rest.split("/episodes/").nth(1).unwrap_or("");
            return Ok(Some(DeepLinkResult::Chapter {
                manga_key: format!("/detail/{work_code}"),
                key: String::from(episode_code),
            }));
        }
        Ok(Some(DeepLinkResult::Manga {
            key: format!("/detail/{work_code}"),
        }))
    }
}

impl NotificationHandler for KadoComi {
    fn handle_notification(&self, notification: String) {
        if notification == "resetFilters" {
            reset_filters();
        }
    }
}

register_source!(
    KadoComi,
    Home,
    DynamicFilters,
    DynamicSettings,
    DeepLinkHandler,
    NotificationHandler
);
