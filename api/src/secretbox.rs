//! AES-256-GCM for secrets we must be able to read back (agent platform signing secrets, PLAN 37).
//! Key: `AGENT_SECRET_KEY` (64 hex chars or base64 of 32 bytes). Without it a key is derived from
//! `SESSION_SECRET` (dev only — rotating SESSION_SECRET then makes stored secrets unreadable).
//! Format: nonce (12) ‖ ciphertext ‖ tag (16). The platform id is bound as associated data, so a
//! ciphertext copied onto another platform row won't decrypt.

use std::sync::OnceLock;

use base64::Engine;
use ring::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM, NONCE_LEN},
    rand::{SecureRandom, SystemRandom},
};
use sha2::{Digest, Sha256};

fn env_key() -> Option<[u8; 32]> {
    static KEY: OnceLock<Option<[u8; 32]>> = OnceLock::new();
    *KEY.get_or_init(|| {
        let raw = std::env::var("AGENT_SECRET_KEY").ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;
        let bytes = hex::decode(&raw).ok().or_else(|| base64::engine::general_purpose::STANDARD.decode(&raw).ok());
        match bytes.and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok()) {
            Some(k) => Some(k),
            None => {
                tracing::error!("AGENT_SECRET_KEY must be 32 bytes (64 hex chars or base64); falling back to a derived key");
                None
            }
        }
    })
}

/// The encryption key: env, else derived from the session secret.
pub fn key(session_secret: &str) -> [u8; 32] {
    env_key().unwrap_or_else(|| {
        static WARNED: OnceLock<()> = OnceLock::new();
        WARNED.get_or_init(|| tracing::warn!("AGENT_SECRET_KEY unset: deriving the agent secret key from SESSION_SECRET (set it in production)"));
        Sha256::digest(format!("southstar-agent-secret-v1:{session_secret}").as_bytes()).into()
    })
}

fn sealing(key: &[u8; 32]) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).expect("32-byte key"))
}

pub fn seal(key: &[u8; 32], aad: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let mut nonce = [0u8; NONCE_LEN];
    SystemRandom::new().fill(&mut nonce).expect("system rng");
    let mut buf = plaintext.to_vec();
    sealing(key)
        .seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(aad), &mut buf)
        .expect("aes-gcm seal");
    let mut out = nonce.to_vec();
    out.extend_from_slice(&buf);
    out
}

pub fn open(key: &[u8; 32], aad: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    if sealed.len() < NONCE_LEN + 16 {
        return None;
    }
    let (nonce, ct) = sealed.split_at(NONCE_LEN);
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let mut buf = ct.to_vec();
    let pt = sealing(key).open_in_place(nonce, Aad::from(aad), &mut buf).ok()?;
    Some(pt.to_vec())
}

/// Constant-time byte comparison (length leaks only).
pub fn constant_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let diff = a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y));
    std::hint::black_box(diff) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_tamper() {
        let k = key("test-secret-test-secret");
        let sealed = seal(&k, b"platform-a", b"whsec_abc");
        assert_eq!(open(&k, b"platform-a", &sealed).as_deref(), Some(&b"whsec_abc"[..]));
        assert!(open(&k, b"platform-b", &sealed).is_none(), "aad binds the platform");
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(open(&k, b"platform-a", &bad).is_none());
        assert_ne!(seal(&k, b"x", b"same"), seal(&k, b"x", b"same"), "random nonce");
        assert!(constant_eq(b"abc", b"abc") && !constant_eq(b"abc", b"abd") && !constant_eq(b"abc", b"ab"));
    }
}
