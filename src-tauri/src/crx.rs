//! Reads the package the Chrome Web Store hands out (CRX3) into a folder the engine can load.
//!
//! The package comes over HTTPS from Google. Its header is checked to be about the extension that
//! was asked for; the signature itself is not, so nothing but the store may be a source.

use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Read},
    path::{Component, Path, PathBuf},
};

pub const MAX_PACKAGE: u64 = 120 * 1024 * 1024;
const MAX_UNPACKED: u64 = 400 * 1024 * 1024;
const MAX_FILES: usize = 20_000;

/// The store's name for an extension: 32 letters, a to p.
pub fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The id in a store address, or the id itself.
pub fn id_from(input: &str) -> Option<String> {
    let t = input.trim();
    if valid_id(t) {
        return Some(t.to_string());
    }
    let url = url::Url::parse(t).ok()?;
    let store = match url.host_str()? {
        "chromewebstore.google.com" => true,
        "chrome.google.com" => url.path().starts_with("/webstore/"),
        _ => false,
    };
    if !store || url.scheme() != "https" {
        return None;
    }
    let found = url.path_segments()?.find(|s| valid_id(s))?;
    Some(found.to_string())
}

/// An extension's id is the start of its public key's SHA-256, written with the letters a to p.
pub fn id_of_key(key: &[u8]) -> String {
    Sha256::digest(key)
        .iter()
        .take(16)
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| char::from(b'a' + n))
        .collect()
}

/// One length-delimited or varint field of a protobuf message; other kinds end the reading.
fn fields(mut b: &[u8]) -> Vec<(u64, &[u8])> {
    fn varint(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (first, rest) = b.split_first()?;
            *b = rest;
            v |= u64::from(first & 127) << shift;
            if first & 128 == 0 {
                return Some(v);
            }
        }
        None
    }
    let mut out = Vec::new();
    while let Some(tag) = varint(&mut b) {
        match tag & 7 {
            0 => {
                if varint(&mut b).is_none() {
                    break;
                }
            }
            2 => {
                let Some(len) = varint(&mut b).and_then(|n| usize::try_from(n).ok()) else {
                    break;
                };
                if len > b.len() {
                    break;
                }
                let (value, rest) = b.split_at(len);
                out.push((tag >> 3, value));
                b = rest;
            }
            _ => break,
        }
    }
    out
}

/// The public key and the zip inside a package made for `id`.
fn open<'a>(crx: &'a [u8], id: &str) -> Result<(&'a [u8], &'a [u8]), String> {
    const BAD: &str = "The store sent something that is not an extension";
    let word = |at: usize| -> Option<u32> {
        crx.get(at..at + 4)
            .and_then(|b| b.try_into().ok())
            .map(u32::from_le_bytes)
    };
    if crx.get(..4) != Some(b"Cr24") || word(4) != Some(3) {
        return Err(BAD.into());
    }
    let end = word(8)
        .and_then(|n| usize::try_from(n).ok())
        .and_then(|n| n.checked_add(12))
        .ok_or(BAD)?;
    let header = crx.get(12..end).ok_or(BAD)?;
    let key = fields(header)
        .into_iter()
        .filter(|(n, _)| matches!(n, 2 | 3)) // the RSA and ECDSA proofs
        .filter_map(|(_, proof)| fields(proof).into_iter().find(|(n, _)| *n == 1))
        .map(|(_, key)| key)
        .find(|key| id_of_key(key) == id)
        .ok_or("The store sent a different extension from the one asked for")?;
    Ok((key, &crx[end..]))
}

/// Where a zip entry may be written, relative to the extension's folder. `None`: not at all.
fn safe_path(name: &str) -> Option<PathBuf> {
    if name.contains(['\\', ':', '\0']) {
        return None;
    }
    let path = Path::new(name);
    let ok = path.components().all(|c| match c {
        // Windows drops a trailing dot or space, so two names could become one
        Component::Normal(p) => p
            .to_str()
            .is_some_and(|p| !p.ends_with(['.', ' ']) && !p.is_empty()),
        _ => false,
    });
    (ok && !name.is_empty()).then(|| path.to_path_buf())
}

/// JSON as extensions write it: maybe with a byte order mark.
pub fn read_json(path: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Unpacks into `to`, which must not exist yet. Leaves a partial folder behind when it fails.
pub fn unpack(crx: &[u8], id: &str, to: &Path) -> Result<(), String> {
    let (key, zip) = open(crx, id)?;
    let mut zip = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| e.to_string())?;
    if zip.len() > MAX_FILES {
        return Err("That extension has too many files".into());
    }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut left = MAX_UNPACKED;
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = file.name().map_err(|e| e.to_string())?.into_owned();
        // The store's own notes. The engine refuses an unpacked extension that has them.
        if name.starts_with("_metadata/") {
            continue;
        }
        let path = safe_path(name.trim_end_matches('/'))
            .ok_or("That extension has a file name that is not allowed")?;
        let path = to.join(path);
        if file.is_dir() {
            std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        // Always a plain file, whatever the archive says it is, so never a link out of the folder.
        let mut out = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        // the size in the archive can lie: count what comes out
        let wrote =
            std::io::copy(&mut (&mut file).take(left + 1), &mut out).map_err(|e| e.to_string())?;
        left = left
            .checked_sub(wrote)
            .ok_or("That extension is too large")?;
    }

    let manifest = to.join("manifest.json");
    let mut json = read_json(&manifest).ok_or("That extension's manifest can't be read")?;
    if json.get("manifest_version").and_then(|v| v.as_u64()) != Some(3) {
        return Err("That extension is made for an older kind of browser and can't run".into());
    }
    let fields = json
        .as_object_mut()
        .ok_or("That extension's manifest can't be read")?;
    if fields.contains_key("theme") || fields.contains_key("app") {
        return Err("Themes and Chrome apps can't be added, only extensions".into());
    }
    // Keeps the store's id. Without it the engine makes one up from the folder's address, and
    // sign-ins that expect the real id fail.
    fields.insert("key".into(), STANDARD.encode(key).into());
    let text = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    std::fs::write(&manifest, text).map_err(|e| e.to_string())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;

    fn field(n: u64, value: &[u8]) -> Vec<u8> {
        fn varint(mut v: u64, out: &mut Vec<u8>) {
            while v > 127 {
                out.push((v as u8 & 127) | 128);
                v >>= 7;
            }
            out.push(v as u8);
        }
        let mut out = Vec::new();
        varint((n << 3) | 2, &mut out);
        varint(value.len() as u64, &mut out);
        out.extend_from_slice(value);
        out
    }

    pub const KEY: &[u8] = &[7u8; 294];

    pub fn package(files: &[(&str, &str)]) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let how = zip::write::SimpleFileOptions::default();
        for (name, text) in files {
            zip.start_file(*name, how).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        let zip = zip.finish().unwrap().into_inner();
        let proof = |key: &[u8]| [field(1, key), field(2, b"signature")].concat();
        // the store adds its own proof next to the developer's
        let header = [
            field(2, &proof(b"google")),
            field(2, &proof(KEY)),
            field(10000, b"x"),
        ]
        .concat();
        let len = (header.len() as u32).to_le_bytes();
        [b"Cr24".as_slice(), &3u32.to_le_bytes(), &len, &header, &zip].concat()
    }

    const MANIFEST: &str = "\u{feff}{\"manifest_version\":3,\"name\":\"x\",\"version\":\"1\"}";

    #[test]
    fn ids_come_only_from_the_store() {
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        for ok in [
            id.to_string(),
            format!(" https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=en "),
            format!("https://chromewebstore.google.com/detail/{id}"),
            format!("https://chrome.google.com/webstore/detail/x/{id}"),
        ] {
            assert_eq!(id_from(&ok).as_deref(), Some(id), "{ok}");
        }
        for bad in [
            "".to_string(),
            "https://chromewebstore.google.com/category/extensions".into(),
            format!("https://chromewebstore.google.com.evil.example/detail/x/{id}"),
            format!("http://chromewebstore.google.com/detail/x/{id}"),
            format!("https://chrome.google.com/other/{id}"),
            "ddkjiahejlhfcafbddmgiahcphecmpfz".into(),
        ] {
            assert_eq!(id_from(&bad), None, "{bad}");
        }
    }

    #[test]
    fn unpacks_and_keeps_the_store_id() {
        let d = tempfile::tempdir().unwrap();
        let to = d.path().join("x");
        let id = id_of_key(KEY);
        let crx = package(&[
            ("manifest.json", MANIFEST),
            ("js/a.js", "1"),
            ("_metadata/verified_contents.json", "[]"),
        ]);
        unpack(&crx, &id, &to).unwrap();
        let json = read_json(&to.join("manifest.json")).unwrap();
        let key = STANDARD.decode(json["key"].as_str().unwrap()).unwrap();
        assert_eq!(id_of_key(&key), id);
        assert!(to.join("js/a.js").is_file());
        assert!(!to.join("_metadata").exists());
    }

    #[test]
    fn refuses_what_is_not_the_extension_asked_for() {
        let d = tempfile::tempdir().unwrap();
        let id = id_of_key(KEY);
        let good = package(&[("manifest.json", MANIFEST)]);
        let to = |n: &str| d.path().join(n);
        assert!(unpack(&good, "ddkjiahejlhfcafbddmgiahcphecmpfh", &to("a")).is_err());
        for cut in [0, 3, 11, 12, 40, good.len() - 30] {
            assert!(unpack(&good[..cut], &id, &to("b")).is_err(), "cut at {cut}");
        }
        let mut long = good.clone();
        long[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(unpack(&long, &id, &to("c")).is_err());
        let old = package(&[("manifest.json", "{\"manifest_version\":2}")]);
        assert!(unpack(&old, &id, &to("d")).is_err());
        let theme = package(&[("manifest.json", "{\"manifest_version\":3,\"theme\":{}}")]);
        assert!(unpack(&theme, &id, &to("e")).is_err());
        assert!(unpack(&package(&[("a.js", "")]), &id, &to("f")).is_err());
    }

    #[test]
    fn a_file_can_not_leave_the_folder() {
        for bad in [
            "../x",
            "/x",
            "a/../../x",
            "a\\..\\x",
            "C:x",
            "a:b",
            "",
            "a./b",
            "x ",
        ] {
            assert_eq!(safe_path(bad), None, "{bad:?}");
        }
        assert!(safe_path("a/b.js").is_some());
        let d = tempfile::tempdir().unwrap();
        let crx = package(&[("manifest.json", MANIFEST), ("../out.js", "1")]);
        assert!(unpack(&crx, &id_of_key(KEY), &d.path().join("x")).is_err());
        assert!(!d.path().join("out.js").exists());
    }
}
