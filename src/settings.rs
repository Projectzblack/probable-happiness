use aidoku::imports::defaults::{DefaultValue, defaults_get, defaults_set};

const HIDE_LOCKED_KEY: &str = "hide_locked";
const HIDE_NSFW_KEY: &str = "hide_nsfw";

pub fn hide_locked() -> bool {
    defaults_get::<bool>(HIDE_LOCKED_KEY).unwrap_or(false)
}

pub fn hide_nsfw() -> bool {
    defaults_get::<bool>(HIDE_NSFW_KEY).unwrap_or(false)
}

pub fn reset_filters() {
    defaults_set(HIDE_LOCKED_KEY, DefaultValue::Null);
    defaults_set(HIDE_NSFW_KEY, DefaultValue::Null);
}
