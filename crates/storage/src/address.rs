//! What the address bar does with what you typed: open a web address or search for it.
//! Pure logic, so the rules are testable and any UI gets the same behaviour.

use crate::{settings::validate_url, Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    DuckDuckGo,
    Google,
    Bing,
    Brave,
}

impl SearchEngine {
    pub fn query_url(self, query: &str) -> String {
        let base = match self {
            SearchEngine::DuckDuckGo => "https://duckduckgo.com/?q=",
            SearchEngine::Google => "https://www.google.com/search?q=",
            SearchEngine::Bing => "https://www.bing.com/search?q=",
            SearchEngine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", encode_query(query))
    }
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The input was (or was turned into) a web address.
    Navigate,
    /// The input became a search.
    Search,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub kind: Kind,
    /// The final address to load.
    pub url: String,
}

/// Percent-encodes everything except unreserved characters; spaces become `+`.
pub fn encode_query(q: &str) -> String {
    let mut out = String::with_capacity(q.len());
    for b in q.trim().bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Schemes that must never be opened, or searched for as if they were addresses.
const BLOCKED_SCHEMES: &[&str] = &[
    "javascript",
    "data",
    "file",
    "vbscript",
    "blob",
    "about",
    "chrome",
    "edge",
    "view-source",
    "ms-settings",
    "mailto",
    "tel",
    "ftp",
    "ws",
    "wss",
    "threadix-cmd",
];

fn is_port(s: &str) -> bool {
    (1..=5).contains(&s.len())
        && s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u32>().is_ok_and(|p| (1..=65535).contains(&p))
}

fn is_ipv4(host: &str) -> bool {
    let parts: Vec<&str> = host.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|p| {
            (1..=3).contains(&p.len())
                && p.bytes().all(|b| b.is_ascii_digit())
                && p.parse::<u16>().is_ok_and(|n| n <= 255)
        })
}

fn is_domain(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    let label_ok = |l: &&str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let tld = labels.last().copied().unwrap_or("");
    let tld_ok = tld.starts_with("xn--")
        || ((2..=24).contains(&tld.len()) && tld.bytes().all(|b| b.is_ascii_alphabetic()));
    labels.len() >= 2 && labels.iter().all(label_ok) && tld_ok
}

/// Decide what `input` means. Errors only for things that must not be opened (like `javascript:`).
pub fn resolve(input: &str, engine: SearchEngine) -> Result<Resolved> {
    let input = input.trim();
    if input.is_empty() {
        return Err(Error::InvalidInput(
            "Type an address or something to search for",
        ));
    }
    let search = || Resolved {
        kind: Kind::Search,
        url: engine.query_url(input),
    };
    let navigate = |url: String| {
        validate_url(&url).map(|url| Resolved {
            kind: Kind::Navigate,
            url,
        })
    };

    let lower = input.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        return navigate(input.to_string());
    }
    if input.chars().any(char::is_whitespace) {
        return Ok(search());
    }
    // `scheme:rest` for schemes we refuse. `localhost:3000` is a host and port, not a scheme.
    if let Some((head, rest)) = input.split_once(':') {
        let port_part = rest.split(['/', '?', '#']).next().unwrap_or("");
        if !is_port(port_part) && BLOCKED_SCHEMES.contains(&head.to_ascii_lowercase().as_str()) {
            return Err(Error::InvalidInput(
                "Only web addresses (http and https) can be opened",
            ));
        }
    }
    // Split `host[:port]` from the path.
    let authority = input.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return Ok(search());
    }
    let (host, port_ok) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.ends_with(']') || h.starts_with('[') => (h, is_port(p)),
        _ => (authority, true),
    };
    if !port_ok {
        return Ok(search());
    }
    let host_lower = host.to_ascii_lowercase();
    let local = host_lower == "localhost"
        || host_lower.ends_with(".localhost")
        || host_lower.ends_with(".local")
        || is_ipv4(&host_lower)
        || (host_lower.starts_with('[') && host_lower.ends_with(']'));
    if local {
        return navigate(format!("http://{input}"));
    }
    if is_domain(&host_lower) {
        return navigate(format!("https://{input}"));
    }
    Ok(search())
}

#[cfg(test)]
mod tests {
    use super::*;

    const E: SearchEngine = SearchEngine::DuckDuckGo;

    fn nav(input: &str) -> String {
        let r = resolve(input, E).unwrap();
        assert_eq!(r.kind, Kind::Navigate, "{input}");
        r.url
    }
    fn search(input: &str) -> String {
        let r = resolve(input, E).unwrap();
        assert_eq!(r.kind, Kind::Search, "{input}");
        r.url
    }

    #[test]
    fn full_addresses_pass_through() {
        assert_eq!(nav("https://claude.ai/new"), "https://claude.ai/new");
        assert_eq!(nav("  HTTP://Example.com  "), "http://Example.com");
    }

    #[test]
    fn bare_domains_get_https() {
        assert_eq!(nav("claude.ai"), "https://claude.ai");
        assert_eq!(
            nav("docs.rs/serde?x=1#top"),
            "https://docs.rs/serde?x=1#top"
        );
        assert_eq!(nav("example.co.uk"), "https://example.co.uk");
        assert_eq!(
            nav("münchen.de".replace("ü", "u").as_str()),
            "https://munchen.de"
        );
    }

    #[test]
    fn local_things_get_http() {
        assert_eq!(nav("localhost"), "http://localhost");
        assert_eq!(nav("localhost:3000/app"), "http://localhost:3000/app");
        assert_eq!(nav("127.0.0.1:8080"), "http://127.0.0.1:8080");
        assert_eq!(nav("192.168.1.10"), "http://192.168.1.10");
        assert_eq!(nav("printer.local"), "http://printer.local");
        assert_eq!(nav("[::1]:3000"), "http://[::1]:3000");
    }

    #[test]
    fn everything_else_is_a_search() {
        assert_eq!(
            search("rust lifetimes"),
            "https://duckduckgo.com/?q=rust+lifetimes"
        );
        assert_eq!(search("github"), "https://duckduckgo.com/?q=github");
        assert!(search("what is 2+2?").contains("%2B"));
        assert_eq!(search("999.1.1.1"), "https://duckduckgo.com/?q=999.1.1.1");
        assert_eq!(search("std::vec"), "https://duckduckgo.com/?q=std%3A%3Avec");
        assert_eq!(
            search("user@example.com"),
            "https://duckduckgo.com/?q=user%40example.com"
        );
        assert_eq!(
            search("example.123"),
            "https://duckduckgo.com/?q=example.123"
        );
        assert_eq!(
            search("localhost:99999"),
            "https://duckduckgo.com/?q=localhost%3A99999"
        );
    }

    #[test]
    fn dangerous_schemes_are_refused_not_searched() {
        for bad in [
            "javascript:alert(1)",
            "file:///c:/windows",
            "data:text/html,hi",
            "about:blank",
            "chrome://settings",
            "mailto:a@b.com",
            "view-source:https://a.com",
        ] {
            assert!(resolve(bad, E).is_err(), "{bad}");
        }
        assert!(resolve("", E).is_err());
        assert!(resolve("   ", E).is_err());
        // with spaces it is just text the user wants to search for
        assert_eq!(
            resolve("javascript: how do closures work", E).unwrap().kind,
            Kind::Search
        );
    }

    #[test]
    fn engines_and_encoding() {
        assert_eq!(
            SearchEngine::Google.query_url("a b&c"),
            "https://www.google.com/search?q=a+b%26c"
        );
        assert_eq!(
            SearchEngine::Bing.query_url("x"),
            "https://www.bing.com/search?q=x"
        );
        assert_eq!(
            SearchEngine::Brave.query_url("é"),
            "https://search.brave.com/search?q=%C3%A9"
        );
        assert_eq!(encode_query("  padded  "), "padded");
    }
}
