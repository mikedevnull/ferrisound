//! RFID tag UIDs as reported by readers.

use std::{fmt, str::FromStr};

use serde::Deserialize;

const MAX_BYTES: usize = 16;

/// A tag's UID in canonical form: uppercase hex, two digits per byte, no
/// separators, e.g. `04E19C77`. Parsing also accepts lowercase and `:`
/// between bytes (`04:e1:9c:77`), as the reader protocol allows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, sqlx::Type)]
#[serde(try_from = "String")]
#[sqlx(transparent)]
pub struct TagUid(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "invalid tag UID: expected 1 to {MAX_BYTES} bytes as hex digits, optionally separated by ':'"
)]
pub struct InvalidTagUid;

impl TagUid {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for TagUid {
    type Err = InvalidTagUid;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let is_hex = |part: &str| part.bytes().all(|b| b.is_ascii_hexdigit());
        let valid = if s.contains(':') {
            // Separators only between bytes: every part is exactly one byte.
            s.split(':').all(|byte| byte.len() == 2 && is_hex(byte))
        } else {
            s.len().is_multiple_of(2) && is_hex(s)
        };
        let hex: String = s.chars().filter(|&c| c != ':').collect();
        let bytes = hex.len() / 2;
        if !valid || !(1..=MAX_BYTES).contains(&bytes) {
            return Err(InvalidTagUid);
        }
        Ok(Self(hex.to_ascii_uppercase()))
    }
}

impl TryFrom<String> for TagUid {
    type Error = InvalidTagUid;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        s.parse()
    }
}

impl fmt::Display for TagUid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<String, InvalidTagUid> {
        s.parse::<TagUid>().map(|uid| uid.to_string())
    }

    #[test]
    fn normalises() {
        assert_eq!(parse("04E19C77").as_deref(), Ok("04E19C77"));
        assert_eq!(parse("04e19c77").as_deref(), Ok("04E19C77"));
        assert_eq!(parse("04:e1:9C:77").as_deref(), Ok("04E19C77"));
    }

    #[test]
    fn keeps_leading_zeros() {
        assert_eq!(parse("0001").as_deref(), Ok("0001"));
    }

    #[test]
    fn accepts_1_to_16_bytes() {
        assert!(parse("AB").is_ok());
        assert!(parse(&"AB".repeat(16)).is_ok());
        assert!(parse(&"AB".repeat(17)).is_err());
        assert!(parse(&vec!["ab"; 16].join(":")).is_ok());
        assert!(parse(&vec!["ab"; 17].join(":")).is_err());
    }

    #[test]
    fn rejects_malformed() {
        for s in [
            "", ":", "A", "ABC", "0G", "04:E19C", "04::E1", ":04", "04:", "04 E1", "04-E1", "ÄÖ",
        ] {
            assert_eq!(parse(s), Err(InvalidTagUid), "{s:?}");
        }
    }

    #[test]
    fn deserializes_with_validation() {
        let uid: TagUid = serde_json::from_str(r#""04:e1""#).unwrap();
        assert_eq!(uid.as_str(), "04E1");
        assert!(serde_json::from_str::<TagUid>(r#""nope""#).is_err());
    }
}
