//! Escalating lockout: 5 free failures, then 30s, 1m, 2m ... capped at 1h.
//! This slows guessing through the app only. Offline guessing is limited by the KDF cost.

use serde::{Deserialize, Serialize};

pub const FREE_ATTEMPTS: u32 = 5;
const BASE_DELAY_SECS: u64 = 30;
const MAX_DELAY_SECS: u64 = 3600;

pub fn delay_secs(failed: u32) -> u64 {
    if failed < FREE_ATTEMPTS {
        return 0;
    }
    let doublings = (failed - FREE_ATTEMPTS).min(16);
    (BASE_DELAY_SECS << doublings).min(MAX_DELAY_SECS)
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct LockoutState {
    pub failed_attempts: u32,
    /// Unix seconds.
    pub locked_until: Option<i64>,
}

impl LockoutState {
    pub fn remaining_secs(&self, now: i64) -> Option<u64> {
        self.locked_until
            .filter(|&t| t > now)
            .map(|t| (t - now) as u64)
    }

    /// Counts the attempt as failed until `register_success`.
    pub fn register_attempt(&mut self, now: i64) {
        self.failed_attempts = self.failed_attempts.saturating_add(1);
        let d = delay_secs(self.failed_attempts);
        self.locked_until = (d > 0).then(|| now.saturating_add(d as i64));
    }

    pub fn register_success(&mut self) {
        *self = Self::default();
    }

    pub fn attempts_left(&self) -> u32 {
        FREE_ATTEMPTS.saturating_sub(self.failed_attempts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule() {
        let d: Vec<u64> = (0..12).map(delay_secs).collect();
        assert_eq!(d, [0, 0, 0, 0, 0, 30, 60, 120, 240, 480, 960, 1920]);
        assert_eq!(delay_secs(12), 3600);
        assert_eq!(delay_secs(u32::MAX), 3600);
    }

    #[test]
    fn locks_after_free_attempts_and_resets() {
        let mut s = LockoutState::default();
        for _ in 0..4 {
            s.register_attempt(100);
            assert_eq!(s.remaining_secs(100), None);
        }
        s.register_attempt(100);
        assert_eq!(s.remaining_secs(100), Some(30));
        assert_eq!(s.remaining_secs(131), None);
        s.register_success();
        assert_eq!(s, LockoutState::default());
        assert_eq!(s.attempts_left(), FREE_ATTEMPTS);
    }
}
