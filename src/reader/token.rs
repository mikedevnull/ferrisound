//! Bearer tokens readers use to authenticate.
//!
//! Only the SHA-256 hash is stored. A plain hash (no salt, no slow KDF) is
//! enough because tokens are 256 bits of randomness, not user-chosen passwords.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

/// Makes tokens recognisable in configs and to secret scanners.
const PREFIX: &str = "fs_";

/// A plaintext reader token. Only exists right after creation/regeneration,
/// to be shown to the user once.
#[derive(Clone, PartialEq, Eq)]
pub struct ReaderToken(String);

impl ReaderToken {
    pub fn generate() -> Self {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).expect("OS random number generator unavailable");
        Self(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn hash(&self) -> TokenHash {
        TokenHash::of(&self.0)
    }
}

/// Never print the secret, not even in debug logs.
impl std::fmt::Debug for ReaderToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReaderToken(<redacted>)")
    }
}

/// SHA-256 of a token, as stored in `reader.token_hash`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(transparent)]
pub struct TokenHash(Vec<u8>);

impl TokenHash {
    /// Hash a token as presented by a reader. Accepts any string, so a
    /// malformed token simply doesn't match any reader.
    pub fn of(token: &str) -> Self {
        Self(Sha256::digest(token.as_bytes()).to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_tokens_are_prefixed_and_unique() {
        let a = ReaderToken::generate();
        let b = ReaderToken::generate();
        assert!(a.as_str().starts_with("fs_"));
        assert_eq!(a.as_str().len(), 3 + 43);
        assert_ne!(a, b);
    }

    #[test]
    fn debug_is_redacted() {
        let token = ReaderToken::generate();
        assert!(!format!("{token:?}").contains(&token.as_str()[3..]));
    }

    #[test]
    fn hash_matches_presented_token() {
        let token = ReaderToken::generate();
        assert_eq!(token.hash(), TokenHash::of(token.as_str()));
        assert_ne!(TokenHash::of("fs_abc"), TokenHash::of("fs_abd"));
    }
}
