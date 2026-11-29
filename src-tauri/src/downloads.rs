//! Where downloads go and what they are called. The webview does the transfer; we only choose the
//! destination: the user's Downloads folder, a safe file name, and never overwriting an old file.

use std::path::{Path, PathBuf};

/// A file name that can't escape the folder or use characters Windows rejects.
pub fn safe_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if "<>:\"/\\|?*".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.').to_string();
    if trimmed.is_empty() {
        "download".into()
    } else {
        trimmed.chars().take(180).collect()
    }
}

/// `report.pdf` -> `report (1).pdf` -> `report (2).pdf` until the name is free.
pub fn unique_path(dir: &Path, name: &str, exists: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(name);
    if !exists(&first) {
        return first;
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.into());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|c| !exists(c))
        .expect("endless range")
}

/// The final path for a download the page suggested as `suggested`.
pub fn destination(dir: &Path, suggested: &Path) -> PathBuf {
    let name = suggested
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    unique_path(dir, &safe_name(&name), |p| p.exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_escape_the_folder() {
        assert!(!safe_name("../../evil.exe").contains(['/', '\\']));
        assert!(!safe_name("a/b\\c:d.txt").contains(['/', '\\', ':']));
        assert_eq!(safe_name("   "), "download");
        assert_eq!(safe_name("..."), "download");
        assert_eq!(safe_name("ok name.pdf"), "ok name.pdf");
    }

    #[test]
    fn taken_names_get_a_number() {
        let taken = ["/d/a.pdf", "/d/a (1).pdf"];
        let exists = |p: &Path| taken.iter().any(|t| Path::new(t) == p);
        assert_eq!(
            unique_path(Path::new("/d"), "a.pdf", exists),
            PathBuf::from("/d/a (2).pdf")
        );
        assert_eq!(
            unique_path(Path::new("/d"), "b.pdf", exists),
            PathBuf::from("/d/b.pdf")
        );
        assert_eq!(
            unique_path(Path::new("/d"), "noext", |p| p == Path::new("/d/noext")),
            PathBuf::from("/d/noext (1)")
        );
    }

    #[test]
    fn destination_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("f.txt"), b"x").unwrap();
        let got = destination(d.path(), Path::new("/tmp/whatever/f.txt"));
        assert_eq!(got, d.path().join("f (1).txt"));
    }
}
