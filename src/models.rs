use crate::{BASE_URL, helpers::parse_date};
use aidoku::{
	Chapter, ContentRating, Manga, MangaStatus, Viewer,
	alloc::{String, Vec, string::ToString},
	prelude::*,
};
use serde::{Deserialize, Deserializer, de, de::Error};

// ---------------------------------------------------------------------------
// Search / Listing response
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct SeriesResponse {
	pub result: Vec<SeriesResult>,
	pub total: Option<i32>,
	pub pagination: Option<Pagination>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Pagination {
	pub total: i32,
}

#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SeriesResult {
	pub code: String,
	pub original_thumbnail: Option<String>,
	pub book_cover: Option<String>,
	pub title: String,
	pub is_original: Option<bool>,
	pub language: Option<String>,
	pub serialization_status: Option<String>,
	pub catch_copy: Option<String>,
	pub authors: Option<Vec<Author>>,
	pub internal: Option<InternalInfo>,
	pub label_info: Option<LabelInfo>,
	pub latest_update_date: Option<String>,
	pub episode: Option<EpisodeInfo>,
	pub is_new: Option<bool>,
}

impl SeriesResult {
	pub fn to_manga(&self, key: &str) -> Manga {
		let description = self.catch_copy.clone();
		let authors: Option<Vec<String>> = self
			.authors
			.as_ref()
			.map(|a| {
				a.iter()
					.filter(|a| crate::AUTHOR_ROLES.contains(&a.role.as_str()))
					.map(|a| a.name.clone())
					.collect::<Vec<_>>()
			})
			.filter(|v| !v.is_empty());
		let artists: Option<Vec<String>> = self
			.authors
			.as_ref()
			.map(|a| {
				a.iter()
					.filter(|a| crate::ARTIST_ROLES.contains(&a.role.as_str()))
					.map(|a| a.name.clone())
					.collect::<Vec<_>>()
			})
			.filter(|v| !v.is_empty());
		let mut tags = Vec::new();
		if let Some(label_names) = &self.internal.as_ref().and_then(|i| i.label_names.as_deref()) {
			tags.extend(label_names.iter().cloned());
		}
		if let Some(label_name) = &self.label_info.as_ref().and_then(|l| l.name.as_deref()) {
			if !tags.iter().any(|t| t == label_name) {
				tags.push(label_name.to_string());
			}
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
pub struct InternalInfo {
	pub label_names: Option<Vec<String>>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct LabelInfo {
	pub code: Option<String>,
	pub name: Option<String>,
	pub description: Option<String>,
	pub color: Option<String>,
}

// ---------------------------------------------------------------------------
// Details response
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct DetailsResponse {
	pub work: Work,
	pub latest_episodes: LatestEpisodes,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Work {
	pub code: String,
	pub original_thumbnail: Option<String>,
	pub book_cover: Option<String>,
	pub title: String,
	pub next_update_date_text: Option<String>,
	pub serialization_status: Option<String>,
	pub tags: Option<Vec<Genre>>,
	pub genre: Option<Genre>,
	pub sub_genre: Option<Genre>,
	pub summary: Option<String>,
	pub authors: Option<Vec<Author>>,
	pub rating_level: Option<String>,
	pub is_original: Option<bool>,
	pub labels: Option<Vec<Label>>,
}

impl Work {
	pub fn to_manga(&self, key: &str) -> Manga {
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
					.filter(|a| crate::AUTHOR_ROLES.contains(&a.role.as_str()))
					.map(|a| a.name.clone())
					.collect::<Vec<_>>()
			})
			.filter(|v| !v.is_empty());
		let artists: Option<Vec<String>> = self
			.authors
			.as_ref()
			.map(|a| {
				a.iter()
					.filter(|a| crate::ARTIST_ROLES.contains(&a.role.as_str()))
					.map(|a| a.name.clone())
					.collect::<Vec<_>>()
			})
			.filter(|v| !v.is_empty());
		let mut tags = Vec::new();
		if let Some(g) = &self.genre {
			tags.push(g.name.clone());
		}
		if let Some(sg) = &self.sub_genre {
			if !tags.iter().any(|t| *t == sg.name) {
				tags.push(sg.name.clone());
			}
		}
		if let Some(ts) = &self.tags {
			for t in ts {
				if !tags.iter().any(|existing| *existing == t.name) {
					tags.push(t.name.clone());
				}
			}
		}
		if let Some(labels) = &self.labels {
			for label in labels {
				if let Some(name) = &label.name {
					if !tags.iter().any(|existing| *existing == *name) {
						tags.push(name.clone());
					}
				}
			}
		}
		let tags = if tags.is_empty() { None } else { Some(tags) };
		let status = match self.serialization_status.as_deref().unwrap_or("").to_lowercase().as_str() {
			"ongoing" => MangaStatus::Ongoing,
			"finished" => MangaStatus::Completed,
			_ => MangaStatus::Unknown,
		};
		let content_rating = match self.rating_level.as_deref().unwrap_or("").to_lowercase().as_str() {
			"general" | "all" => ContentRating::Safe,
			"pg" | "pg13" => ContentRating::Suggestive,
			"r15" | "r18" => ContentRating::NSFW,
			_ => ContentRating::Unknown,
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
			content_rating,
			viewer: Viewer::RightToLeft,
			url: Some(format!("{BASE_URL}/detail/{}", self.code)),
			..Default::default()
		}
	}
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Genre {
	pub id: Option<String>,
	pub name: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Author {
	pub name: String,
	pub role: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Label {
	pub id: Option<String>,
	pub name: Option<String>,
	pub code: Option<String>,
}

// ---------------------------------------------------------------------------
// Episodes
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct LatestEpisodes {
	pub result: Vec<Episode>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
	pub id: String,
	pub code: String,
	pub title: String,
	pub sub_title: Option<String>,
	pub update_date: Option<String>,
	pub internal: Internal,
	pub is_active: bool,
}

impl Episode {
	pub fn to_chapter(&self, work_code: &str) -> Chapter {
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
pub struct Internal {
	pub episode_no: i32,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct EpisodeInfo {
	pub code: Option<String>,
	pub title: Option<String>,
}

// ---------------------------------------------------------------------------
// Viewer
// ---------------------------------------------------------------------------

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct ViewerResponse {
	pub manuscripts: Vec<Manuscript>,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Manuscript {
	pub drm_hash: String,
	pub drm_image_url: String,
	#[serde(default)]
	pub drm_mode: Option<String>,
}

// ---------------------------------------------------------------------------
// Helper deserializers
// ---------------------------------------------------------------------------

fn bool_from_any<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
	struct BoolVisitor;

	impl<'de> de::Visitor<'de> for BoolVisitor {
		type Value = bool;

		fn expecting(&self, formatter: &mut core::fmt::Formatter) -> core::fmt::Result {
			formatter.write_str("a boolean that can be converted to bool")
		}

		fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
			Ok(v)
		}

		fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
			match v {
				0 => Ok(false),
				_ => Ok(true),
			}
		}

		fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
			match v {
				0 => Ok(false),
				_ => Ok(true),
			}
		}

		fn visit_str<E: Error>(self, v: &str) -> Result<Self::Value, E> {
			match v.to_ascii_lowercase().as_str() {
				"true" => Ok(true),
				"false" => Ok(false),
				"1" => Ok(true),
				"0" => Ok(false),
				"yes" => Ok(true),
				"no" => Ok(false),
				_ => Err(E::custom(format!("invalid string for bool: {v}"))),
			}
		}

		fn visit_unit<E>(self) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(false)
		}
	}

	deserializer.deserialize_any(BoolVisitor)
}

fn bool_from_any_optional<'de, D: Deserializer<'de>>(
	deserializer: D,
) -> Result<Option<bool>, D::Error> {
	struct BoolVisitor;

	impl<'de> de::Visitor<'de> for BoolVisitor {
		type Value = Option<bool>;

		fn expecting(&self, formatter: &mut core::fmt::Formatter) -> core::fmt::Result {
			formatter.write_str("a boolean that can be converted to bool")
		}

		fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E> {
			Ok(Some(v))
		}

		fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
			match v {
				0 => Ok(Some(false)),
				_ => Ok(Some(true)),
			}
		}

		fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
			match v {
				0 => Ok(Some(false)),
				_ => Ok(Some(true)),
			}
		}

		fn visit_str<E: Error>(self, v: &str) -> Result<Self::Value, E> {
			match v.to_ascii_lowercase().as_str() {
				"true" => Ok(Some(true)),
				"false" => Ok(Some(false)),
				"1" => Ok(Some(true)),
				"0" => Ok(Some(false)),
				"yes" => Ok(Some(true)),
				"no" => Ok(Some(false)),
				_ => Err(E::custom(format!("invalid string for bool: {v}"))),
			}
		}

		fn visit_unit<E>(self) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(None)
		}
	}

	deserializer.deserialize_any(BoolVisitor)
}

fn f32_from_any_optional<'de, D: Deserializer<'de>>(
	deserializer: D,
) -> Result<Option<f32>, D::Error> {
	struct F32Visitor;

	impl<'de> de::Visitor<'de> for F32Visitor {
		type Value = Option<f32>;

		fn expecting(&self, formatter: &mut core::fmt::Formatter) -> core::fmt::Result {
			formatter.write_str("a number that can be converted to f32")
		}

		fn visit_i32<E>(self, v: i32) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(Some(v as f32))
		}

		fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(Some(v as f32))
		}

		fn visit_u32<E>(self, v: u32) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(Some(v as f32))
		}

		fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(Some(v as f32))
		}

		fn visit_f32<E>(self, v: f32) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(Some(v))
		}

		fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(Some(v as f32))
		}

		fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
		where
			E: Error,
		{
			v.parse::<f32>().map(Some).map_err(Error::custom)
		}

		fn visit_unit<E>(self) -> Result<Self::Value, E>
		where
			E: Error,
		{
			Ok(None)
		}
	}

	deserializer.deserialize_any(F32Visitor)
}
