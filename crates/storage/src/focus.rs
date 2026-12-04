//! "Focus time": minutes the window was in use, per local day. The interface ticks once a minute
//! while it has focus and sends the user's own date, so "today" matches their clock.

use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_DAYS: usize = 60;
/// A day cannot hold more minutes than this.
const MAX_MINUTES: u32 = 24 * 60;

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Focus {
    pub version: u32,
    /// `YYYY-MM-DD` -> minutes.
    pub days: BTreeMap<String, u32>,
}

/// Exactly `YYYY-MM-DD` with plausible numbers.
pub fn valid_day(d: &str) -> bool {
    let b = d.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| d.get(r).and_then(|s| s.parse::<u32>().ok());
    matches!((num(0..4), num(5..7), num(8..10)), (Some(y), Some(m), Some(day)) if (2000..=2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&day))
}

impl Focus {
    /// One more minute for `day`. Returns the updated map.
    pub fn tick(&mut self, day: &str) -> Result<&BTreeMap<String, u32>> {
        if !valid_day(day) {
            return Err(Error::InvalidInput("Invalid date"));
        }
        let minutes = self.days.entry(day.to_string()).or_insert(0);
        *minutes = (*minutes + 1).min(MAX_MINUTES);
        while self.days.len() > MAX_DAYS {
            let Some(oldest) = self.days.keys().next().cloned() else {
                break;
            };
            self.days.remove(&oldest);
        }
        Ok(&self.days)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_checked() {
        for ok in ["2026-12-03", "2000-01-01"] {
            assert!(valid_day(ok), "{ok}");
        }
        for bad in [
            "",
            "2026-13-01",
            "2026-12-32",
            "26-12-03",
            "2026/12/03",
            "2026-1-03",
            "abcd-ef-gh",
            "1999-01-01",
            "2026-12-03x",
        ] {
            assert!(!valid_day(bad), "{bad}");
        }
    }

    #[test]
    fn minutes_add_up_per_day_and_cap() {
        let mut f = Focus::default();
        for _ in 0..3 {
            f.tick("2026-12-03").unwrap();
        }
        f.tick("2026-12-04").unwrap();
        assert_eq!((f.days["2026-12-03"], f.days["2026-12-04"]), (3, 1));
        for _ in 0..2000 {
            f.tick("2026-12-04").unwrap();
        }
        assert_eq!(f.days["2026-12-04"], 24 * 60);
        assert!(f.tick("tomorrow").is_err());
    }

    #[test]
    fn only_the_newest_days_are_kept() {
        let mut f = Focus::default();
        for i in 0..(MAX_DAYS + 10) {
            f.tick(&format!("2026-{:02}-{:02}", 1 + i / 28, 1 + i % 28))
                .unwrap();
        }
        assert_eq!(f.days.len(), MAX_DAYS);
        assert!(!f.days.contains_key("2026-01-01"), "oldest dropped");
    }
}
