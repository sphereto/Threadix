//! The list of downloads. The webview does the transfer; this is only the record of it, kept in
//! the encrypted state and wiped from memory on lock. Pure data and rules, no files touched here.

use serde::{Deserialize, Serialize};

pub const MAX_ITEMS: usize = 200;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Downloading,
    Done,
    Failed,
}

/// Field names match what the interface already uses (camelCase).
#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub url: String,
    pub file_name: String,
    pub host: String,
    pub path: Option<String>,
    pub state: State,
    pub size: Option<u64>,
    /// Unix epoch, milliseconds.
    pub started_at: u64,
}

// Addresses and file names are private.
impl std::fmt::Debug for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Item")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct DownloadList {
    pub version: u32,
    /// Newest first.
    pub items: Vec<Item>,
}

impl DownloadList {
    pub fn start(&mut self, item: Item) {
        self.items.insert(0, item);
        self.items.truncate(MAX_ITEMS);
    }

    /// A transfer ended. Matches the newest unfinished download of that address.
    pub fn finish(
        &mut self,
        url: &str,
        success: bool,
        path: Option<String>,
        size: Option<u64>,
    ) -> bool {
        let Some(item) = self
            .items
            .iter_mut()
            .find(|d| d.url == url && d.state == State::Downloading)
        else {
            return false;
        };
        item.state = if success { State::Done } else { State::Failed };
        if let Some(p) = path {
            item.path = Some(p);
        }
        item.size = size;
        true
    }

    /// Removes finished and failed entries. The files on disk are never touched.
    pub fn clear_finished(&mut self) -> bool {
        let before = self.items.len();
        self.items.retain(|d| d.state == State::Downloading);
        self.items.len() != before
    }

    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|d| d.id != id);
        self.items.len() != before
    }

    pub fn find(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|d| d.id == id)
    }

    /// Anything still marked "downloading" when we load was cut off by a lock or a crash.
    pub fn mark_interrupted(&mut self) -> bool {
        let mut changed = false;
        for d in self
            .items
            .iter_mut()
            .filter(|d| d.state == State::Downloading)
        {
            d.state = State::Failed;
            changed = true;
        }
        changed
    }
}

/// File types that run code when opened. They can be shown in their folder, never launched from here.
pub fn is_risky(file_name: &str) -> bool {
    const RISKY: &[&str] = &[
        "exe",
        "msi",
        "msix",
        "appx",
        "bat",
        "cmd",
        "com",
        "scr",
        "pif",
        "ps1",
        "psm1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "hta",
        "jar",
        "reg",
        "lnk",
        "dll",
        "cpl",
        "msc",
        "gadget",
        "application",
        "chm",
        "iso",
        "vhd",
        "vhdx",
        "img",
        "msixbundle",
        "appxbundle",
        "appinstaller",
        "appref-ms",
        "msp",
        "mst",
        "ps2",
        "vb",
        "ws",
        "scf",
        "sct",
        "inf",
        "url",
        "xll",
        "diagcab",
        "settingcontent-ms",
        // scripts, remote sessions, shortcuts in disguise, and documents that carry code
        "py",
        "pyw",
        "pyz",
        "ps1xml",
        "psc1",
        "psd1",
        "rdp",
        "wsb",
        "library-ms",
        "search-ms",
        "searchconnector-ms",
        "theme",
        "themepack",
        "deskthemepack",
        "website",
        "xbap",
        "jnlp",
        "msu",
        "ppkg",
        "ocx",
        "job",
        "iqy",
        "slk",
        "ade",
        "adp",
        "mde",
        "docm",
        "dotm",
        "xlsm",
        "xltm",
        "xlam",
        "pptm",
        "one",
    ];
    let name = file_name.trim().trim_end_matches(['.', ' ']);
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| RISKY.contains(&ext.to_ascii_lowercase().as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, url: &str) -> Item {
        Item {
            id: id.into(),
            url: url.into(),
            file_name: "f.pdf".into(),
            host: "a.com".into(),
            path: Some("C:/Downloads/f.pdf".into()),
            state: State::Downloading,
            size: None,
            started_at: 1,
        }
    }

    #[test]
    fn lifecycle() {
        let mut l = DownloadList::default();
        l.start(item("a", "https://a.com/1"));
        l.start(item("b", "https://a.com/2"));
        assert_eq!(l.items[0].id, "b", "newest first");
        assert!(l.finish("https://a.com/1", true, Some("C:/D/f.pdf".into()), Some(10)));
        assert!(
            !l.finish("https://a.com/1", true, None, None),
            "already finished"
        );
        assert!(l.finish("https://a.com/2", false, None, None));
        assert_eq!(
            (l.find("a").unwrap().state, l.find("a").unwrap().size),
            (State::Done, Some(10))
        );
        assert_eq!(l.find("b").unwrap().state, State::Failed);
    }

    #[test]
    fn clearing_keeps_running_downloads() {
        let mut l = DownloadList::default();
        l.start(item("done", "https://a.com/1"));
        l.finish("https://a.com/1", true, None, None);
        l.start(item("running", "https://a.com/2"));
        assert!(l.clear_finished());
        assert_eq!(l.items.len(), 1);
        assert!(!l.clear_finished());
        assert!(l.remove("running") && !l.remove("running"));
    }

    #[test]
    fn the_list_is_capped_and_interrupted_ones_fail() {
        let mut l = DownloadList::default();
        for i in 0..MAX_ITEMS + 20 {
            l.start(item(&i.to_string(), "https://a.com"));
        }
        assert_eq!(l.items.len(), MAX_ITEMS);
        assert!(l.mark_interrupted());
        assert!(l.items.iter().all(|d| d.state == State::Failed));
        assert!(!l.mark_interrupted());
    }

    #[test]
    fn programs_are_never_launched() {
        for risky in [
            "setup.exe",
            "A.MSI",
            "run.bat",
            "x.ps1",
            "evil.JS",
            "disk.iso",
            "trick.pdf.exe",
            "dot.exe.",
            "shortcut.lnk",
        ] {
            assert!(is_risky(risky), "{risky}");
        }
        for fine in [
            "report.pdf",
            "photo.jpg",
            "notes.txt",
            "archive.zip",
            "noextension",
            "exe",
            ".gitignore",
        ] {
            assert!(!is_risky(fine), "{fine}");
        }
    }

    #[test]
    fn serialises_the_way_the_interface_expects() {
        let json = serde_json::to_value(item("a", "https://a.com")).unwrap();
        assert_eq!(json["fileName"], "f.pdf");
        assert_eq!(json["startedAt"], 1);
        assert_eq!(json["state"], "downloading");
    }

    #[test]
    fn debug_hides_names_and_addresses() {
        let shown = format!("{:?}", item("a", "https://secret.example/x"));
        assert!(!shown.contains("secret") && !shown.contains("f.pdf"));
    }
}
