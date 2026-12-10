//! Cookie <-> storable form, and reading/writing the cookies of a session's webview.
//! Cookie values are logins: never log them.

use tauri::webview::cookie::{time::OffsetDateTime, Cookie, SameSite};
use threadix_security::vault::StoredCookie;

/// Session cookies (no expiry) die on exit, which is what logs you out.
/// Give them a long expiry on restore so logins survive restarts.
pub const SESSION_COOKIE_TTL_S: i64 = 30 * 24 * 60 * 60;

pub fn to_stored(c: &Cookie<'static>) -> StoredCookie {
    StoredCookie {
        name: c.name().to_string(),
        value: c.value().to_string(),
        domain: c.domain().map(str::to_string),
        path: c.path().map(str::to_string),
        secure: c.secure().unwrap_or(false),
        http_only: c.http_only().unwrap_or(false),
        same_site: c.same_site().map(|s| s.to_string()),
        expires: c.expires_datetime().map(|d| d.unix_timestamp()),
    }
}

pub fn from_stored(s: &StoredCookie) -> Cookie<'static> {
    let mut b = Cookie::build((s.name.clone(), s.value.clone()))
        .secure(s.secure)
        .http_only(s.http_only);
    if let Some(d) = &s.domain {
        b = b.domain(d.clone());
    }
    if let Some(p) = &s.path {
        b = b.path(p.clone());
    }
    b = match s.same_site.as_deref() {
        Some("Strict") => b.same_site(SameSite::Strict),
        Some("Lax") => b.same_site(SameSite::Lax),
        Some("None") => b.same_site(SameSite::None),
        _ => b,
    };
    let ts = s
        .expires
        .unwrap_or_else(|| OffsetDateTime::now_utc().unix_timestamp() + SESSION_COOKIE_TTL_S);
    if let Ok(dt) = OffsetDateTime::from_unix_timestamp(ts) {
        b = b.expires(dt);
    }
    b.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(expires: Option<i64>) -> StoredCookie {
        StoredCookie {
            name: "sid".into(),
            value: "abc".into(),
            domain: Some("example.com".into()),
            path: Some("/".into()),
            secure: true,
            http_only: true,
            same_site: Some("Lax".into()),
            expires,
        }
    }

    #[test]
    fn session_cookies_get_a_long_expiry_on_restore() {
        let expiry = from_stored(&sample(None))
            .expires_datetime()
            .expect("expiry set")
            .unix_timestamp();
        assert!(expiry > OffsetDateTime::now_utc().unix_timestamp() + SESSION_COOKIE_TTL_S - 60);
    }

    #[test]
    fn fields_survive_a_round_trip() {
        let back = to_stored(&from_stored(&sample(Some(2_000_000_000))));
        assert_eq!((back.name.as_str(), back.value.as_str()), ("sid", "abc"));
        assert_eq!(back.domain.as_deref(), Some("example.com"));
        assert!(back.secure && back.http_only);
        assert_eq!(back.same_site.as_deref(), Some("Lax"));
        assert_eq!(back.expires, Some(2_000_000_000));
    }
}
