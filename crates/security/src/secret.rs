//! What counts as a valid secret, and how it becomes a key.
//! Two kinds: a 6-digit PIN (fast to type) or a passphrase of 12+ characters (far stronger
//! against someone who copies the drive and guesses offline).

use crate::{crypto::KEY_LEN, Error, Result};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

pub const PIN_LEN: usize = 6;
pub const MIN_PASSPHRASE_CHARS: usize = 12;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SecretKind {
    Pin,
    Passphrase,
}

pub fn classify(secret: &str) -> Result<SecretKind> {
    if secret.len() == PIN_LEN && secret.bytes().all(|b| b.is_ascii_digit()) {
        Ok(SecretKind::Pin)
    } else if secret.chars().count() >= MIN_PASSPHRASE_CHARS {
        Ok(SecretKind::Passphrase)
    } else {
        Err(Error::InvalidInput(
            "Use a 6-digit PIN or a passphrase of at least 12 characters",
        ))
    }
}

/// Stored beside the wrapped key so the cost can be raised later without breaking old drives.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    /// 64 MiB, 3 passes, 1 lane.
    fn default() -> Self {
        Self {
            m_cost_kib: 64 * 1024,
            t_cost: 3,
            p_cost: 1,
        }
    }
}

impl KdfParams {
    /// Rejects absurd values from a tampered config (memory/CPU exhaustion).
    pub fn check_sane(&self) -> Result<()> {
        let ok = (1..=8).contains(&self.p_cost)
            && (1..=32).contains(&self.t_cost)
            && self.m_cost_kib >= 8 * self.p_cost
            && self.m_cost_kib <= 1024 * 1024;
        if ok {
            Ok(())
        } else {
            Err(Error::Corrupt("config"))
        }
    }
}

pub fn derive_kek(secret: &str, salt: &[u8], p: KdfParams) -> Result<Zeroizing<[u8; KEY_LEN]>> {
    p.check_sane()?;
    let params =
        Params::new(p.m_cost_kib, p.t_cost, p.p_cost, Some(KEY_LEN)).map_err(|_| Error::Crypto)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let mut out = Zeroizing::new([0u8; KEY_LEN]);
    argon
        .hash_password_into(secret.as_bytes(), salt, &mut *out)
        .map_err(|_| Error::Crypto)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies() {
        assert_eq!(classify("123456").unwrap(), SecretKind::Pin);
        assert_eq!(
            classify("correct horse battery").unwrap(),
            SecretKind::Passphrase
        );
        assert_eq!(classify("123456789012").unwrap(), SecretKind::Passphrase);
        for bad in ["", "12345", "1234567", "abcdef", "short pass"] {
            assert!(classify(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn rejects_insane_params() {
        let mut p = KdfParams::default();
        assert!(p.check_sane().is_ok());
        p.m_cost_kib = u32::MAX;
        assert!(p.check_sane().is_err());
    }
}
