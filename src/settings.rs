use aidoku::imports::defaults::{DefaultValue, defaults_set};

const HIDE_LOCKED_KEY: &str = "hide_locked";
const HIDE_NSFW_KEY: &str = "hide_nsfw";

pub fn reset_filters() {
    defaults_set(HIDE_LOCKED_KEY, DefaultValue::Null);
    defaults_set(HIDE_NSFW_KEY, DefaultValue::Null);
}
