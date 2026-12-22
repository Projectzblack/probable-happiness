#![no_std]

mod helpers;
mod models;
mod settings;

use crate::{helpers::*, models::*, settings::*};
use aidoku::{
	alloc::{format, string::String, string::ToString, vec::Vec, vec},
	imports::{
		canvas::ImageRef,
		net::Request,
		defaults::defaults_get,
		std::send_partial_result,
	},
	prelude::*,
	Chapter, DeepLinkResult, DeepLinkHandler, DynamicListings, DynamicSettings, FilterValue,
	Home, HomeComponent, HomeComponentValue, HomeLayout, HomePartialResult, Link, Listing,
	ListingKind, ListingProvider, Manga, MangaPageResult, MangaStatus, NotificationHandler, Page,
	PageContent, Result, Setting, Source, ToggleSetting, UpdateStrategy,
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
const SECTION_ONGOING: &str = "ongoing";
const SECTION_COMPLETED: &str = "completed";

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
			2 => "alpha",
			_ => "popularity",
		};

		// Parse client-side filters from the declarative filter set.
		let filter_status = filters.iter().find_map(|f| match f {
			FilterValue::Select { id, value } if id == "status" => Some(value.as_str()),
			_ => None,
		});
		let filter_original = filters.iter().find_map(|f| match f {
			FilterValue::Select { id, value } if id == "original" => {
				Some(value == "original")
			}
			_ => None,
		});
		let filter_labels: Vec<&str> = filters
			.iter()
			.filter_map(|f| match f {
				FilterValue::MultiSelect { id, included, .. } if id == "label" => {
					Some(included.as_slice())
				}
				_ => None,
			})
			.flatten()
			.map(|s| s.as_str())
			.collect();
		let _filter_tags: Vec<&str> = filters
			.iter()
			.filter_map(|f| match f {
				FilterValue::MultiSelect { id, included, .. } if id == "tag" => {
					Some(included.as_slice())
				}
				_ => None,
			})
			.flatten()
			.map(|s| s.as_str())
			.collect();
		let _filter_genres: Vec<&str> = filters
			.iter()
			.filter_map(|f| match f {
				FilterValue::MultiSelect { id, included, .. } if id == "genre" => {
					Some(included.as_slice())
				}
				_ => None,
			})
			.flatten()
			.map(|s| s.as_str())
			.collect();

		let offset = (page - 1) * PAGE_LIMIT;
		let query_str = query.as_deref().unwrap_or("");
		// Fetch a larger batch so client-side filtering has enough results.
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
				if let Some(original) = filter_original {
					if r.is_original.unwrap_or(false) != original {
						return false;
					}
				}
				// Label filter.
				if !filter_labels.is_empty() {
					let label_names =
						r.internal.as_ref().and_then(|i| i.label_names.as_deref());
					let label_info = r.label_info.as_ref().and_then(|l| l.name.as_deref());
					let has_label = filter_labels.iter().any(|filter_label| {
						label_names.map_or(false, |names| {
							names.iter().any(|n| n == *filter_label)
						}) || label_info.map_or(false, |name| name == *filter_label)
					});
					if !has_label {
						return false;
					}
				}
				true
			})
			.map(|r| r.to_manga(&format!("/detail/{}", r.code)))
			.collect();

		// Note: tag and genre filters cannot be applied to search results because
		// the search endpoint does not return tags/genre per item. They are
		// available on the manga detail page and via home sections.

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
				if let Some(nu) = &response.work.next_update_date_text {
					if let Some(ts) = parse_date(nu) {
						manga.next_update_time = Some(ts);
					}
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

impl ListingProvider for KadoComi {
	fn get_manga_list(&self, listing: Listing, page: i32) -> Result<MangaPageResult> {
		let offset = (page - 1) * PAGE_LIMIT;
		let (endpoint, sort_by) = match listing.id.as_str() {
			SECTION_POPULAR => ("/ranking", "popularity"),
			SECTION_LATEST => ("/series/new", "update"),
			SECTION_ORIGINAL => ("/search/keywords", "popularity"),
			SECTION_ONGOING => ("/series/new", "update"),
			SECTION_COMPLETED => ("/ranking", "popularity"),
			_ => bail!("Unknown listing: {}", listing.id),
		};

		let base = format!("{API_URL}{endpoint}");
		let url = if endpoint == "/search/keywords" {
			// For filtered sections, fetch without keywords but with sort.
			format!(
				"{}?keywords=&limit={}&offset={}&sortBy={}",
				base, PAGE_LIMIT * 3, offset, sort_by
			)
		} else {
			format!("{}?limit={}&offset={}", base, PAGE_LIMIT * 3, offset)
		};

		let response: SeriesResponse = Request::get(&url)?.json_owned()?;

		let mangas: Vec<Manga> = response
			.result
			.into_iter()
			.filter(|r| {
				match listing.id.as_str() {
					SECTION_ORIGINAL => r.is_original.unwrap_or(false),
					SECTION_ONGOING => r
						.serialization_status
						.as_deref()
						.is_some_and(|s| s.eq_ignore_ascii_case("ongoing")),
					SECTION_COMPLETED => r
						.serialization_status
						.as_deref()
						.is_some_and(|s| s.eq_ignore_ascii_case("finished")),
					_ => true,
				}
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
}

impl DynamicListings for KadoComi {
	fn get_dynamic_listings(&self) -> Result<Vec<Listing>> {
		Ok(vec![
			Listing {
				id: String::from(SECTION_POPULAR),
				name: String::from("Popular"),
				kind: ListingKind::List,
				..Default::default()
			},
			Listing {
				id: String::from(SECTION_LATEST),
				name: String::from("Latest"),
				kind: ListingKind::List,
				..Default::default()
			},
			Listing {
				id: String::from(SECTION_ORIGINAL),
				name: String::from("Original Works"),
				kind: ListingKind::List,
				..Default::default()
			},
			Listing {
				id: String::from(SECTION_ONGOING),
				name: String::from("Ongoing"),
				kind: ListingKind::List,
				..Default::default()
			},
			Listing {
				id: String::from(SECTION_COMPLETED),
				name: String::from("Completed"),
				kind: ListingKind::List,
				..Default::default()
			},
		])
	}
}

impl Home for KadoComi {
	fn get_home(&self) -> Result<HomeLayout> {
		let sections: Vec<(&str, &str, &str, bool)> = vec![
			(SECTION_POPULAR, "Popular", "Most read manga", true),
			(SECTION_LATEST, "Latest", "New titles", false),
			(SECTION_ORIGINAL, "Original Works", "KadoComi originals", false),
			(SECTION_ONGOING, "Ongoing", "Currently serializing", false),
			(SECTION_COMPLETED, "Completed", "Finished series", false),
		];

		// Send layout with empty placeholders first.
		let components: Vec<HomeComponent> = sections
			.iter()
			.map(|(id, name, subtitle, is_big)| {
				HomeComponent {
					title: Some(name.to_string()),
					subtitle: Some(subtitle.to_string()),
					value: if *is_big {
						HomeComponentValue::empty_big_scroller()
					} else {
						HomeComponentValue::empty_scroller()
					},
				}
			})
			.collect();

		send_partial_result(&HomePartialResult::Layout(HomeLayout {
			components,
		}));

		// Fill each section with data.
		for (id, name, subtitle, is_big) in sections {
			let (endpoint, sort_by) = match id {
				SECTION_POPULAR => ("/ranking", "popularity"),
				SECTION_LATEST => ("/series/new", "update"),
				SECTION_ORIGINAL => ("/search/keywords", "popularity"),
				SECTION_ONGOING => ("/series/new", "update"),
				SECTION_COMPLETED => ("/ranking", "popularity"),
				_ => continue,
			};

			let base = format!("{API_URL}{endpoint}");
			let url = if endpoint == "/search/keywords" {
				format!("{}?keywords=&limit=100&offset=0&sortBy={}", base, sort_by)
			} else {
				format!("{}?limit=100&offset=0", base)
			};

			match Request::get(&url)?.send() {
				Ok(response) => {
					let data: SeriesResponse = match response.get_json_owned() {
						Ok(d) => d,
						Err(_) => continue,
					};

					let mut mangas: Vec<Manga> = data
						.result
						.into_iter()
						.filter(|r| {
							match id {
								SECTION_ORIGINAL => r.is_original.unwrap_or(false),
								SECTION_ONGOING => r
									.serialization_status
									.as_deref()
									.is_some_and(|s| s.eq_ignore_ascii_case("ongoing")),
								SECTION_COMPLETED => r
									.serialization_status
									.as_deref()
									.is_some_and(|s| s.eq_ignore_ascii_case("finished")),
								_ => true,
							}
						})
						.map(|r| r.to_manga(&format!("/detail/{}", r.code)))
						.collect();

					// Take up to 21 items per section.
					mangas.truncate(21);

					let listing = Some(Listing {
						id: id.to_string(),
						name: name.to_string(),
						kind: ListingKind::Default,
						..Default::default()
					});

					let value = if is_big {
						HomeComponentValue::BigScroller {
							entries: mangas,
							auto_scroll_interval: Some(8.0),
						}
					} else {
						// Convert Manga to Link for Scroller.
						let links: Vec<Link> = mangas.into_iter().map(Link::from).collect();
						HomeComponentValue::Scroller {
							entries: links,
							listing,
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
		let show_tags = defaults_get::<bool>("show_tags_in_manga_page").unwrap_or(true);

		let mut settings: Vec<Setting> = vec![
			ToggleSetting {
				key: HIDE_LOCKED_PREF_KEY.into(),
				title: "Hide Unavailable Chapters".into(),
				notification: Some("settings".into()),
				refreshes: Some(vec!["settings".into()]),
				default: hide_locked,
				..Default::default()
			}
			.into(),
			ToggleSetting {
				key: "hide_nsfw".into(),
				title: "Hide NSFW Content".into(),
				notification: Some("settings".into()),
				refreshes: Some(vec!["settings".into(), "listings".into()]),
				default: hide_nsfw,
				..Default::default()
			}
			.into(),
			ToggleSetting {
				key: "show_tags_in_manga_page".into(),
				title: "Show Tags in Manga Page".into(),
				notification: Some("settings".into()),
				refreshes: Some(vec!["settings".into()]),
				default: show_tags,
				..Default::default()
			}
			.into(),
		];

		if hide_locked {
			settings.push(
				ToggleSetting {
					key: "hide_locked_info".into(),
					title: "Locked chapters are hidden from the chapter list.".into(),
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
	ListingProvider,
	Home,
	DynamicListings,
	DynamicSettings,
	DeepLinkHandler,
	NotificationHandler
);
