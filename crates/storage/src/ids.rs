use crate::{Error, Result};

/// `s-` plus 12 hex characters: lowercase, safe in file names and webview labels.
pub fn new_session_id() -> Result<String> {
    let mut b = [0u8; 6];
    getrandom::getrandom(&mut b).map_err(|_| Error::Random)?;
    Ok(format!(
        "s-{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

/// `<prefix>-` plus 12 hex characters, e.g. `dl-3fa91c0b77d2`.
pub fn new_id(prefix: &str) -> Result<String> {
    let mut b = [0u8; 6];
    getrandom::getrandom(&mut b).map_err(|_| Error::Random)?;
    Ok(format!(
        "{prefix}-{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

/// `t-` plus 12 hex characters, for browser tabs.
pub fn new_tab_id() -> Result<String> {
    let mut b = [0u8; 6];
    getrandom::getrandom(&mut b).map_err(|_| Error::Random)?;
    Ok(format!(
        "t-{}",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    ))
}

/// 32 hex characters of randomness, for values a page must not be able to guess.
pub fn new_token() -> Result<String> {
    let mut b = [0u8; 16];
    getrandom::getrandom(&mut b).map_err(|_| Error::Random)?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_long_and_unique() {
        let (a, b) = (new_token().unwrap(), new_token().unwrap());
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }

    #[test]
    fn ids_are_well_formed_and_unique() {
        let (a, b) = (new_session_id().unwrap(), new_session_id().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), 14);
        assert!(a.starts_with("s-") && a[2..].bytes().all(|c| c.is_ascii_hexdigit()));
    }
}
