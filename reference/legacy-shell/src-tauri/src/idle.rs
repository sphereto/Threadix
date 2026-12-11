//! "Away from the computer" detection for auto-lock, using the operating system's own idle timer
//! (time since the last key press or mouse movement anywhere), so reading a long answer in a chat
//! page counts as activity only if you actually touch the computer.

use std::time::Duration;

/// True when auto-lock is on (`limit_minutes > 0`) and `idle` has reached the limit.
pub fn is_idle(idle: Duration, limit_minutes: u32) -> bool {
    limit_minutes > 0 && idle >= Duration::from_secs(u64::from(limit_minutes) * 60)
}

/// Time since the last keyboard or mouse input. `None` where it can't be read (then auto-lock
/// simply never fires, which is the safe direction for a convenience feature).
pub fn since_last_input() -> Option<Duration> {
    imp::since_last_input()
}

#[cfg(windows)]
mod imp {
    // One Win32 call. This and `platform.rs` are the only places the app uses `unsafe`.
    #![allow(unsafe_code)]

    use std::time::Duration;
    use windows::Win32::{
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
    };

    pub fn since_last_input() -> Option<Duration> {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is a valid, correctly sized LASTINPUTINFO that lives through the call.
        let ok = unsafe { GetLastInputInfo(&mut info) }.as_bool();
        if !ok {
            return None;
        }
        // SAFETY: no arguments, no memory involved.
        let now = unsafe { GetTickCount() };
        // Both are 32-bit millisecond counters that wrap every ~49 days; wrapping_sub stays correct.
        Some(Duration::from_millis(u64::from(
            now.wrapping_sub(info.dwTime),
        )))
    }
}

#[cfg(not(windows))]
mod imp {
    use std::time::Duration;

    pub fn since_last_input() -> Option<Duration> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_means_never() {
        assert!(!is_idle(Duration::from_secs(10_000_000), 0));
    }

    #[test]
    fn fires_at_the_limit_not_before() {
        assert!(!is_idle(Duration::from_secs(14 * 60 + 59), 15));
        assert!(is_idle(Duration::from_secs(15 * 60), 15));
        assert!(is_idle(Duration::from_secs(60 * 60), 15));
    }
}
