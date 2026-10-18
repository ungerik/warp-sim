//! Revision ids: BLAKE3 of the canonical bytes, written as lowercase hex.

use std::fmt;
use std::str::FromStr;

/// A scene revision id: the BLAKE3 hash of the scene's canonical bytes.
///
/// Computed only by [`crate::revision_id`]. Displays as 64 lowercase hex
/// digits; [`FromStr`] accepts exactly that form.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RevisionId(pub [u8; 32]);

impl RevisionId {
    /// The raw hash bytes.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for RevisionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for RevisionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RevisionId({self})")
    }
}

/// A string that is not 64 lowercase hex digits.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a revision id is 64 lowercase hex digits, got {0:?}")]
pub struct ParseRevisionIdError(String);

impl FromStr for RevisionId {
    type Err = ParseRevisionIdError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = || ParseRevisionIdError(s.to_owned());
        let bytes = s.as_bytes();
        if bytes.len() != 64 {
            return Err(invalid());
        }
        let mut out = [0u8; 32];
        let (pairs, _) = bytes.as_chunks::<2>();
        for (i, pair) in pairs.iter().enumerate() {
            let hi = hex_digit(pair[0]).ok_or_else(invalid)?;
            let lo = hex_digit(pair[1]).ok_or_else(invalid)?;
            out[i] = hi << 4 | lo;
        }
        Ok(Self(out))
    }
}

fn hex_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let mut bytes = [0u8; 32];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(37).wrapping_add(5);
        }
        let id = RevisionId(bytes);
        let hex = id.to_string();
        assert_eq!(hex.len(), 64);
        assert_eq!(hex, hex.to_lowercase());
        assert_eq!(hex.parse::<RevisionId>(), Ok(id));
        assert_eq!(format!("{id:?}"), format!("RevisionId({hex})"));
    }

    #[test]
    fn rejects_wrong_length_case_and_digits() {
        let good = "ab".repeat(32);
        assert!(good.parse::<RevisionId>().is_ok());
        assert!(good[..62].parse::<RevisionId>().is_err());
        assert!(format!("{good}00").parse::<RevisionId>().is_err());
        assert!(good.to_uppercase().parse::<RevisionId>().is_err());
        assert!(format!("{}zz", &good[..62]).parse::<RevisionId>().is_err());
        assert!("".parse::<RevisionId>().is_err());
    }
}
