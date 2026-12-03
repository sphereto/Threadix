//! A small key/value store for the interface's own state (recent sites, shortcuts, bookmarks,
//! preferences). It lives in the encrypted `state.bin`, so none of it sits in plain text on the
//! drive or in the webview's local storage. Limits keep a misbehaving UI from filling the drive.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_KEYS: usize = 200;
pub const MAX_VALUE_BYTES: usize = 256 * 1024;
pub const MAX_TOTAL_BYTES: usize = 2 * 1024 * 1024;

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
#[serde(default)]
pub struct Kv {
    pub version: u32,
    pub map: BTreeMap<String, serde_json::Value>,
}

// The values are private; show only how many there are.
impl std::fmt::Debug for Kv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Kv").field("keys", &self.map.len()).finish()
    }
}

/// `a-z 0-9 . _ -`, 1 to 64 characters.
pub fn valid_key(k: &str) -> bool {
    (1..=64).contains(&k.len())
        && k.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}

fn size(v: &serde_json::Value) -> usize {
    serde_json::to_vec(v).map_or(usize::MAX, |b| b.len())
}

impl Kv {
    pub fn get(&self, key: &str) -> Option<&serde_json::Value> {
        self.map.get(key)
    }

    /// Returns true if anything changed.
    pub fn set(&mut self, key: &str, value: serde_json::Value) -> Result<bool> {
        if !valid_key(key) {
            return Err(Error::InvalidInput("Invalid key"));
        }
        let new_size = size(&value);
        if new_size > MAX_VALUE_BYTES {
            return Err(Error::InvalidInput("That value is too large to store"));
        }
        if self.map.get(key) == Some(&value) {
            return Ok(false);
        }
        if !self.map.contains_key(key) && self.map.len() >= MAX_KEYS {
            return Err(Error::InvalidInput("Too many stored items"));
        }
        let others: usize = self
            .map
            .iter()
            .filter(|(k, _)| k.as_str() != key)
            .map(|(_, v)| size(v))
            .sum();
        if others + new_size > MAX_TOTAL_BYTES {
            return Err(Error::InvalidInput("Not enough storage space"));
        }
        self.map.insert(key.to_string(), value);
        Ok(true)
    }

    pub fn remove(&mut self, key: &str) -> bool {
        self.map.remove(key).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keys_are_restricted() {
        for ok in ["a", "recent.sites", "ui_theme-2"] {
            assert!(valid_key(ok), "{ok}");
        }
        for bad in ["", "Upper", "has space", "../x", "a/b", &"k".repeat(65)] {
            assert!(!valid_key(bad), "{bad}");
        }
    }

    #[test]
    fn set_get_remove_and_change_detection() {
        let mut kv = Kv::default();
        assert!(kv.set("a", json!({"x": 1})).unwrap());
        assert!(
            !kv.set("a", json!({"x": 1})).unwrap(),
            "same value is not a change"
        );
        assert_eq!(kv.get("a"), Some(&json!({"x": 1})));
        assert!(kv.remove("a") && !kv.remove("a"));
        assert!(kv.set("Bad Key", json!(1)).is_err());
    }

    #[test]
    fn limits_hold() {
        let mut kv = Kv::default();
        let big = json!("x".repeat(MAX_VALUE_BYTES));
        assert!(kv.set("big", big).is_err(), "single value too large");
        for i in 0..MAX_KEYS {
            kv.set(&format!("k{i}"), json!(i)).unwrap();
        }
        assert!(kv.set("one-too-many", json!(1)).is_err());
        assert!(kv.set("k0", json!("replace is fine")).is_ok());
    }

    #[test]
    fn total_size_is_capped_but_replacing_a_big_value_works() {
        let mut kv = Kv::default();
        let chunk = json!("y".repeat(200 * 1024));
        let mut stored = 0;
        for i in 0..20 {
            if kv.set(&format!("c{i}"), chunk.clone()).is_ok() {
                stored += 1;
            }
        }
        assert!(
            (9..20).contains(&stored),
            "stopped at the total cap, got {stored}"
        );
        assert!(kv.set("c0", json!("small")).is_ok());
    }

    #[test]
    fn debug_hides_values() {
        let mut kv = Kv::default();
        kv.set("secret.thing", json!("hunter2")).unwrap();
        assert!(!format!("{kv:?}").contains("hunter2"));
    }
}
