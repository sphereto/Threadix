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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_well_formed_and_unique() {
        let (a, b) = (new_session_id().unwrap(), new_session_id().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), 14);
        assert!(a.starts_with("s-") && a[2..].bytes().all(|c| c.is_ascii_hexdigit()));
    }
}
