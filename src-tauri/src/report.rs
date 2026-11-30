//! The text behind "Copy diagnostics": enough for a bug report, nothing private.
//! It holds versions, counts and recent log lines. Never addresses, cookies or secrets, and the
//! user's home folder is replaced with `~`.

/// The last `n` lines of `text`.
pub fn tail_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// Replaces every occurrence of each non-empty `private` string with `~`.
pub fn redact(text: &str, private: &[String]) -> String {
    private
        .iter()
        .filter(|p| p.len() > 2)
        .fold(text.to_string(), |t, p| t.replace(p.as_str(), "~"))
}

pub struct Facts<'a> {
    pub version: &'a str,
    pub edition: &'a str,
    pub webview: &'a str,
    pub data_dir: &'a str,
    pub sessions: usize,
    pub layout: &'a str,
    pub auto_lock_minutes: u32,
    pub suspend_after_minutes: u32,
    pub log_tail: &'a str,
}

pub fn build(f: &Facts, private: &[String]) -> String {
    let body = format!(
        "Threadix {} ({})\nWebView: {}\nData folder: {}\nSessions: {}  Layout: {}\nAuto-lock: {} min  Pause hidden: {} min\n\n--- recent log ---\n{}\n",
        f.version, f.edition, f.webview, f.data_dir, f.sessions, f.layout, f.auto_lock_minutes, f.suspend_after_minutes, f.log_tail
    );
    redact(&body, private)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_last_lines() {
        assert_eq!(tail_lines("a\nb\nc\nd", 2), "c\nd");
        assert_eq!(tail_lines("a\nb", 10), "a\nb");
        assert_eq!(tail_lines("", 3), "");
    }

    #[test]
    fn hides_the_home_folder_everywhere() {
        let home = vec![
            r"C:\Users\alice".to_string(),
            String::new(),
            "x".to_string(),
        ];
        let out = redact(
            r"data C:\Users\alice\AppData and C:\Users\alice again, x stays",
            &home,
        );
        assert_eq!(out, r"data ~\AppData and ~ again, x stays");
    }

    #[test]
    fn report_contains_facts_and_is_redacted() {
        let f = Facts {
            version: "0.1.0",
            edition: "portable",
            webview: "130.0",
            data_dir: r"C:\Users\bob\Threadix\ThreadixData",
            sessions: 3,
            layout: "split2",
            auto_lock_minutes: 30,
            suspend_after_minutes: 10,
            log_tail: "ok",
        };
        let r = build(&f, &[r"C:\Users\bob".to_string()]);
        assert!(r.contains("Threadix 0.1.0 (portable)") && r.contains("Sessions: 3"));
        assert!(!r.contains("bob"));
    }
}
