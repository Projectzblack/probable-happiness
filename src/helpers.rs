use crate::BASE_URL;
use aidoku::{
    alloc::{string::String, vec::Vec},
    imports::net::Request,
    prelude::*,
};
use serde::de::DeserializeOwned;

pub fn get_json_data<T>(url: &str) -> aidoku::Result<T>
where
    T: DeserializeOwned,
{
    let request = Request::get(url)?;
    let response = request.send()?;
    response.get_json_owned::<T>()
}

/// Percent-encode a string for use in a URL query value.
pub fn percent_encode(s: &str) -> String {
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
pub fn parse_date(s: &str) -> Option<i64> {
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
pub fn xor_decrypt(data: &[u8], drm_hash: &str) -> Vec<u8> {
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

pub fn base_url_join(uri: &str) -> String {
    if uri.starts_with("/") {
        format!("{BASE_URL}{uri}")
    } else {
        format!("{BASE_URL}/{uri}")
    }
}
