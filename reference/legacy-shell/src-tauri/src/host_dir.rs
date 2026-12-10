//! The webview's working data (cache, local storage) lives on the computer's disk, because a flash
//! drive is far too slow for it. Each data folder gets its own subfolder, so a portable copy and an
//! installed copy running side by side never wipe each other's data.

use std::path::Path;

/// FNV-1a: stable across runs and Rust versions (unlike `DefaultHasher`).
pub fn key_for(data_root: &Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data_root.to_string_lossy().to_lowercase().bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:08x}", (h >> 32) ^ (h & 0xffff_ffff))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_distinct_and_case_insensitive() {
        let a = key_for(Path::new(r"E:\Threadix\ThreadixData"));
        assert_eq!(a, key_for(Path::new(r"e:\threadix\threadixdata")));
        assert_ne!(
            a,
            key_for(Path::new(r"C:\Users\me\AppData\Roaming\Threadix"))
        );
        assert_eq!(a.len(), 8);
    }
}
