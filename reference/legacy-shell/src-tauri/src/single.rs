//! Only one Threadix may use a data folder at a time: two copies saving to the same vault would
//! overwrite each other. The lock is held by the OS and disappears if the app crashes.

use std::{fs::OpenOptions, path::Path};

pub enum Guard {
    /// We hold the lock; keep the file open for as long as the app runs.
    Held(std::fs::File),
    /// Another copy already has it.
    Busy,
    /// The lock file couldn't be created (read-only drive, say): carry on without one.
    Unavailable,
}

pub fn acquire(lock_file: &Path) -> Guard {
    let Ok(file) = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(lock_file)
    else {
        return Guard::Unavailable;
    };
    match file.try_lock() {
        Ok(()) => Guard::Held(file),
        Err(std::fs::TryLockError::WouldBlock) => Guard::Busy,
        Err(_) => Guard::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_holder_is_refused_until_the_first_lets_go() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join(".lock");
        let first = acquire(&path);
        assert!(matches!(first, Guard::Held(_)));
        assert!(matches!(acquire(&path), Guard::Busy));
        drop(first);
        assert!(matches!(acquire(&path), Guard::Held(_)));
    }
}
