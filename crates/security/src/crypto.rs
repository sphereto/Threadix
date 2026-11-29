//! XChaCha20-Poly1305 sealing. Blob layout: 24-byte random nonce || ciphertext+tag.

use crate::{Error, Result};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    Key, XChaCha20Poly1305, XNonce,
};
use zeroize::Zeroizing;

pub const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 24;

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::getrandom(&mut b).map_err(|_| Error::Crypto)?;
    Ok(b)
}

/// `aad` binds the ciphertext to its purpose, so a wrapped key can't be swapped in as a vault.
pub fn seal(key: &[u8; KEY_LEN], aad: &[u8], plain: &[u8]) -> Result<Vec<u8>> {
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    let nonce: [u8; NONCE_LEN] = random()?;
    let ct = cipher
        .encrypt(XNonce::from_slice(&nonce), Payload { msg: plain, aad })
        .map_err(|_| Error::Crypto)?;
    let mut out = Vec::with_capacity(NONCE_LEN + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// `Err(Error::Crypto)` means wrong key or tampered data; callers decide what that means.
pub fn open(key: &[u8; KEY_LEN], aad: &[u8], blob: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    if blob.len() < NONCE_LEN + 16 {
        return Err(Error::Crypto);
    }
    let (nonce, ct) = blob.split_at(NONCE_LEN);
    let cipher = XChaCha20Poly1305::new(Key::from_slice(key));
    cipher
        .decrypt(XNonce::from_slice(nonce), Payload { msg: ct, aad })
        .map(Zeroizing::new)
        .map_err(|_| Error::Crypto)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_tamper() {
        let k = [7u8; KEY_LEN];
        let blob = seal(&k, b"a", b"hello").unwrap();
        assert_eq!(&**open(&k, b"a", &blob).unwrap(), b"hello");
        assert!(open(&[8u8; KEY_LEN], b"a", &blob).is_err(), "wrong key");
        assert!(open(&k, b"b", &blob).is_err(), "wrong purpose");
        let mut bad = blob.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(&k, b"a", &bad).is_err(), "tampered");
        assert!(open(&k, b"a", &[0u8; 5]).is_err(), "too short");
    }

    #[test]
    fn nonces_are_unique() {
        let k = [1u8; KEY_LEN];
        assert_ne!(seal(&k, b"", b"x").unwrap(), seal(&k, b"", b"x").unwrap());
    }
}
