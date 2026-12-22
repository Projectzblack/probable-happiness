#![no_std]

use aidoku::{
	alloc::{format, string::String, vec::Vec},
	imports::{
		canvas::ImageRef,
		net::Request,
		defaults::defaults_get,
	},
	prelude::*,
	Chapter, DeepLinkResult, DeepLinkHandler, DynamicFilters, DynamicListings, DynamicSettings,
	Filter, FilterValue, Listing, ListingKind, ListingProvider, Manga, MangaPageResult, MangaStatus,
	Page, PageContent, Result, Setting, Source, ToggleSetting, UpdateStrategy, Viewer,
};
use serde::Deserialize;

const BASE_URL: &str = "https://comic-walker.com";
const API_URL: &str = "https://comic-walker.com/api";
const PAGE_LIMIT: i32 = 30;
const IMAGE_SIZE: &str = "width:1284";

const HIDE_LOCKED_PREF_KEY: &str = "hide_locked";

// Author roles that map to the "Author" field in Aidoku.
const AUTHOR_ROLES: &[&str] = &["原作", "著者"];
// Roles that map to the "Artist" field in Aidoku.
const ARTIST_ROLES: &[&str] = &["漫画", "作画", "著者"];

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
		let sort = filters
			.iter()
			.find_map(|f| match f {
				FilterValue::Sort { id, index, .. } if id == "sort" => Some(*index as usize),
				_ => None,
			})
			.unwrap_or(0);
		let sort_by = if sort == 1 { "update" } else { "popularity" };
		let offset = (page - 1) * PAGE_LIMIT;
		let query_str = query.as_deref().unwrap_or("");
		let url = format!(
			"{}/search/keywords?keywords={}&limit={}&offset={}&sortBy={}",
			API_URL,
			percent_encode(query_str),
			PAGE_LIMIT,
			offset,
			sort_by
		);
		let response: SeriesResponse = Request::get(&url)?.json_owned()?;
		let mut mangas = Vec::with_capacity(response.result.len());
		for result in response.result {
			let key = format!("/detail/{}", result.code);
			mangas.push(result.to_manga(&key));
		}
		let total = response
			.total
			.or(response.pagination.as_ref().map(|p| p.total))
			.unwrap_or(0);
		let has_next = offset + PAGE_LIMIT < total;
		Ok(MangaPageResult {
			entries: mangas,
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
			// Comic-Walker / KadoComi encrypts page images with a single-byte XOR
			// using a key derived from the first 8 bytes of the drmHash.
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
		let endpoint = match listing.id.as_str() {
			"popular" => "/ranking",
			"latest" => "/series/new",
			_ => bail!("Unknown listing: {}", listing.id),
		};
		let base = format!("{API_URL}{endpoint}");
		let url = format!("{}?limit={}&offset={}", base, PAGE_LIMIT, offset);
		let response: SeriesResponse = Request::get(&url)?.json_owned()?;
		let mut mangas = Vec::with_capacity(response.result.len());
		for result in response.result {
			let key = format!("/detail/{}", result.code);
			mangas.push(result.to_manga(&key));
		}
		let total = response
			.total
			.or(response.pagination.as_ref().map(|p| p.total))
			.unwrap_or(0);
		let has_next = offset + PAGE_LIMIT < total;
		Ok(MangaPageResult {
			entries: mangas,
			has_next_page: has_next,
		})
	}
}

impl DynamicListings for KadoComi {
	fn get_dynamic_listings(&self) -> Result<Vec<Listing>> {
		Ok(Vec::from([
			Listing {
				id: String::from("popular"),
				name: String::from("Popular"),
				kind: ListingKind::List,
			},
			Listing {
				id: String::from("latest"),
				name: String::from("Latest"),
				kind: ListingKind::List,
			},
		]))
	}
}

impl DynamicSettings for KadoComi {
	fn get_dynamic_settings(&self) -> Result<Vec<Setting>> {
		let hide_locked = defaults_get::<bool>(HIDE_LOCKED_PREF_KEY).unwrap_or(false);
		let mut settings = Vec::from([ToggleSetting {
			key: HIDE_LOCKED_PREF_KEY.into(),
			title: "Hide Unavailable Chapters".into(),
			notification: Some("settings".into()),
			refreshes: Some(Vec::from(["settings".into()])),
			..Default::default()
		}
		.into()]);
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

impl DynamicFilters for KadoComi {
	fn get_dynamic_filters(&self) -> Result<Vec<Filter>> {
		Ok(Vec::from([
			Filter::note("Search and filters are applied together"),
			Filter::from(aidoku::SortFilter {
				id: "sort".into(),
				title: Some("Sort by".into()),
				can_ascend: false,
				options: Vec::from(["人気順".into(), "更新順".into()]),
				default: Some(aidoku::SortFilterDefault {
					index: 0,
					ascending: false,
				}),
				..Default::default()
			}),
		]))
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

// ---------------------------------------------------------------------------
// Data Transfer Objects (mirrors the Mihon/Kotlin `Dto.kt`)
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct SeriesResponse {
	result: Vec<SeriesResult>,
	total: Option<i32>,
	pagination: Option<Pagination>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Pagination {
	total: i32,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct SeriesResult {
	code: String,
	original_thumbnail: Option<String>,
	book_cover: Option<String>,
	title: String,
}

impl SeriesResult {
	fn to_manga(&self, key: &str) -> Manga {
		Manga {
			key: String::from(key),
			title: self.title.clone(),
			cover: self.book_cover.clone().or(self.original_thumbnail.clone()),
			url: Some(format!("{BASE_URL}/detail/{}", self.code)),
			viewer: Viewer::RightToLeft,
			..Default::default()
		}
	}
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct DetailsResponse {
	work: Work,
	latest_episodes: LatestEpisodes,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Work {
	code: String,
	original_thumbnail: Option<String>,
	book_cover: Option<String>,
	title: String,
	next_update_date_text: Option<String>,
	serialization_status: Option<String>,
	tags: Option<Vec<Genre>>,
	genre: Option<Genre>,
	sub_genre: Option<Genre>,
	summary: Option<String>,
	authors: Option<Vec<Author>>,
}

impl Work {
	fn to_manga(&self, key: &str) -> Manga {
		let description = self.summary.as_deref().map(|s| {
			let mut d = String::from(s);
			if let Some(nu) = &self.next_update_date_text {
				d.push_str(&format!("\n\nNext Update: {nu}"));
			}
			d
		});
		let authors: Option<Vec<String>> = self
			.authors
			.as_ref()
			.map(|a| {
				a.iter()
					.filter(|a| AUTHOR_ROLES.contains(&a.role.as_str()))
					.map(|a| a.name.clone())
					.collect::<Vec<_>>()
			})
			.filter(|v| !v.is_empty());
		let artists: Option<Vec<String>> = self
			.authors
			.as_ref()
			.map(|a| {
				a.iter()
					.filter(|a| ARTIST_ROLES.contains(&a.role.as_str()))
					.map(|a| a.name.clone())
					.collect::<Vec<_>>()
			})
			.filter(|v| !v.is_empty());
		let mut tags = Vec::new();
		if let Some(g) = &self.genre {
			tags.push(g.name.clone());
		}
		if let Some(sg) = &self.sub_genre {
			tags.push(sg.name.clone());
		}
		if let Some(ts) = &self.tags {
			tags.extend(ts.iter().map(|t| t.name.clone()));
		}
		let tags = if tags.is_empty() { None } else { Some(tags) };
		let status = match self.serialization_status.as_deref().unwrap_or("").to_lowercase().as_str() {
			"ongoing" => MangaStatus::Ongoing,
			"finished" => MangaStatus::Completed,
			_ => MangaStatus::Unknown,
		};
		Manga {
			key: String::from(key),
			title: self.title.clone(),
			cover: self.book_cover.clone().or(self.original_thumbnail.clone()),
			description,
			authors,
			artists,
			tags,
			status,
			viewer: Viewer::RightToLeft,
			url: Some(format!("{BASE_URL}/detail/{}", self.code)),
			..Default::default()
		}
	}
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Genre {
	name: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Author {
	name: String,
	role: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct LatestEpisodes {
	result: Vec<Episode>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Episode {
	id: String,
	code: String,
	title: String,
	sub_title: Option<String>,
	update_date: Option<String>,
	internal: Internal,
	is_active: bool,
}

impl Episode {
	fn to_chapter(&self, work_code: &str) -> Chapter {
		let lock = if !self.is_active { "🔒 " } else { "" };
		let title = match &self.sub_title {
			Some(sub) if !sub.is_empty() => format!("{lock}{} - {}", self.title, sub),
			_ => format!("{lock}{}", self.title),
		};
		Chapter {
			key: self.id.clone(),
			title: Some(title),
			chapter_number: Some(self.internal.episode_no as f32),
			date_uploaded: self.update_date.as_deref().map(parse_date).flatten(),
			url: Some(format!("{BASE_URL}/detail/{work_code}/episodes/{}", self.code)),
			language: Some(String::from("ja")),
			locked: !self.is_active,
			..Default::default()
		}
	}
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Internal {
	episode_no: i32,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct ViewerResponse {
	manuscripts: Vec<Manuscript>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
struct Manuscript {
	drm_hash: String,
	drm_image_url: String,
	#[serde(default)]
	drm_mode: Option<String>,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Percent-encode a string for use in a URL query value.
fn percent_encode(s: &str) -> String {
	let mut result = String::new();
	for byte in s.bytes() {
		match byte {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
				result.push(byte as char);
			}
			_ => {
				result.push_str(&format!("%{:02X}", byte));
			}
		}
	}
	result
}

/// Parse a date string (e.g. `2024-01-15` or `2024-01-15T10:30:00`) into a
/// Unix timestamp (seconds, midnight UTC).
fn parse_date(s: &str) -> Option<i64> {
	let parts: Vec<&str> = s.splitn(3, '-').collect();
	if parts.len() != 3 {
		return None;
	}
	let year: i64 = parts[0].parse().ok()?;
	let month: i64 = parts[1].parse().ok()?;
	let day_part = parts[2].splitn(2, 'T').next()?;
	let day: i64 = day_part.parse().ok()?;
	// Days-from-civil algorithm (Howard Hinnant).
	let y = if month <= 2 { year - 1 } else { year };
	let era = if y >= 0 { y } else { y - 399 } / 400;
	let yoe = y - era * 400;
	let doy = (153 * (month + if month <= 2 { 9 } else { -3 }) + 2) / 5 + day - 1;
	let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
	let days = era * 146097 + doe - 719468;
	Some(days * 86400)
}

/// XOR-decrypt Comic-Walker / KadoComi page images.
///
/// The key is derived from the first 16 hex characters of `drm_hash` (i.e. the
/// first 8 bytes), then applied cyclically to the encrypted data. This mirrors
/// the `_generateKey` / `_xor` logic from the official Comic-Walker client.
fn xor_decrypt(data: &[u8], drm_hash: &str) -> Vec<u8> {
	let key: Vec<u8> = drm_hash
		.chars()
		.take(16)
		.collect::<Vec<_>>()
		.chunks(2)
		.filter_map(|pair| {
			if pair.len() == 2 {
				let hex: String = pair.iter().copied().collect();
				u8::from_str_radix(&hex, 16).ok()
			} else {
				None
			}
		})
		.collect();
	if key.is_empty() {
		return data.to_vec();
	}
	data.iter()
		.enumerate()
		.map(|(i, b)| b ^ key[i % key.len()])
		.collect()
}

register_source!(
	KadoComi,
	ListingProvider,
	DynamicListings,
	DynamicFilters,
	DynamicSettings,
	DeepLinkHandler
);
