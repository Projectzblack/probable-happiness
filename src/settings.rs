use aidoku::imports::defaults::{DefaultValue, defaults_get, defaults_set};

const HIDE_LOCKED_KEY: &str = "hide_locked";
const SHOW_TAGS_KEY: &str = "show_tags_in_manga_page";
const HIDE_NSFW_KEY: &str = "hide_nsfw";

pub fn hide_locked() -> bool {
    defaults_get::<bool>(HIDE_LOCKED_KEY).unwrap_or(false)
}

pub fn show_tags_in_manga_page() -> bool {
    defaults_get::<bool>(SHOW_TAGS_KEY).unwrap_or(true)
}

pub fn hide_nsfw() -> bool {
    defaults_get::<bool>(HIDE_NSFW_KEY).unwrap_or(false)
}

pub fn reset_filters() {
    defaults_set(HIDE_LOCKED_KEY, DefaultValue::Null);
    defaults_set(SHOW_TAGS_KEY, DefaultValue::Null);
    defaults_set(HIDE_NSFW_KEY, DefaultValue::Null);
}
