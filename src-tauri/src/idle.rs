//! How long since the last keyboard or mouse input anywhere in Windows. Input inside web pages
//! never reaches the interface, so the app cannot count this itself.

use std::time::Duration;

/// `None` where it cannot be read, which never locks.
pub fn since_last_input() -> Option<Duration> {
    imp::since_last_input()
}

#[cfg(windows)]
mod imp {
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
        // SAFETY: `info` is a valid, correctly sized structure for the length of the call.
        let (ok, now) = unsafe { (GetLastInputInfo(&mut info).as_bool(), GetTickCount()) };
        ok.then(|| Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime))))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn since_last_input() -> Option<std::time::Duration> {
        None
    }
}
