//! International Securities Identification Numbers (ISO 6166).
//!
//! An ISIN is 12 characters: a 2-letter country prefix, a 9-character national identifier and a
//! final check digit. The check digit is a Luhn checksum over the code with every letter
//! expanded to two digits (`A` = 10 … `Z` = 35). Validating it catches the typical misread digit
//! of a screenshot before anything reaches the ledger.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Length of an ISIN.
const ISIN_LEN: usize = 12;

/// A syntactically valid ISIN whose check digit is correct.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Isin(String);

/// Why a string is not a valid ISIN.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IsinError {
    /// Not exactly 12 characters.
    #[error("an ISIN has exactly 12 characters")]
    Length,
    /// Wrong character classes (lower case, punctuation, letters where digits belong…).
    #[error("an ISIN is 2 upper-case letters, 9 upper-case letters or digits, then a digit")]
    Format,
    /// Well-formed, but the check digit does not match.
    #[error("the ISIN check digit is wrong")]
    Checksum,
}

impl Isin {
    /// Parses and validates an ISIN. The input is taken as is: no trimming, no case folding.
    pub fn parse(input: &str) -> Result<Self, IsinError> {
        if input.len() != ISIN_LEN || input.chars().count() != ISIN_LEN {
            return Err(IsinError::Length);
        }
        let bytes = input.as_bytes();
        let (prefix, rest) = bytes.split_at(2);
        let (national, check) = rest.split_at(9);
        let well_formed = prefix.iter().all(u8::is_ascii_uppercase)
            && national
                .iter()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            && check[0].is_ascii_digit();
        if !well_formed {
            return Err(IsinError::Format);
        }
        let expected = Self::compute_check_digit(&input[..ISIN_LEN - 1])?;
        if check[0] - b'0' != expected {
            return Err(IsinError::Checksum);
        }
        Ok(Self(input.to_owned()))
    }

    /// Computes the check digit (0–9) for the first 11 characters of an ISIN.
    pub fn compute_check_digit(body: &str) -> Result<u8, IsinError> {
        if body.len() != ISIN_LEN - 1 {
            return Err(IsinError::Length);
        }
        // Expand letters to two digits, then apply Luhn from the right: since the check digit
        // will be appended, the rightmost digit of the body is the first one doubled.
        let mut digits = Vec::with_capacity(2 * body.len());
        for byte in body.bytes() {
            match byte {
                b'0'..=b'9' => digits.push(byte - b'0'),
                b'A'..=b'Z' => {
                    let value = byte - b'A' + 10;
                    digits.push(value / 10);
                    digits.push(value % 10);
                }
                _ => return Err(IsinError::Format),
            }
        }
        let sum: u32 = digits
            .iter()
            .rev()
            .enumerate()
            .map(|(position, &digit)| {
                if position % 2 == 0 {
                    let doubled = u32::from(digit) * 2;
                    doubled / 10 + doubled % 10
                } else {
                    u32::from(digit)
                }
            })
            .sum();
        // `sum % 10` is below 10, so the result always fits in a `u8`.
        let check = (10 - sum % 10) % 10;
        u8::try_from(check).map_err(|_| IsinError::Format)
    }

    /// The ISIN as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Isin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Isin {
    type Err = IsinError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<String> for Isin {
    type Error = IsinError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Isin> for String {
    fn from(isin: Isin) -> Self {
        isin.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL_ISINS: [&str; 8] = [
        "FR0000121014", // LVMH
        "US0378331005", // Apple
        "DE0007164600", // SAP
        "IE00B4L5Y983", // iShares Core MSCI World
        "FR0000131104", // BNP Paribas
        "NL0010273215", // ASML
        "AU0000XVGZA3", // Treasury Corp. of Victoria: five letters in the national code
        "GB0002634946", // BAE Systems
    ];

    #[test]
    fn accepts_real_isins() {
        for isin in REAL_ISINS {
            let parsed = Isin::parse(isin).unwrap_or_else(|e| panic!("{isin}: {e}"));
            assert_eq!(parsed.as_str(), isin);
            assert_eq!(parsed.to_string(), isin);
        }
    }

    #[test]
    fn computes_known_check_digits() {
        assert_eq!(Isin::compute_check_digit("US037833100"), Ok(5));
        assert_eq!(Isin::compute_check_digit("IE00B4L5Y98"), Ok(3));
        assert_eq!(Isin::compute_check_digit("FR000012101"), Ok(4));
    }

    #[test]
    fn rejects_wrong_check_digits() {
        for isin in REAL_ISINS {
            let (body, check) = isin.split_at(11);
            for digit in 0..=9u8 {
                let candidate = format!("{body}{digit}");
                if candidate.ends_with(check) {
                    continue;
                }
                assert_eq!(
                    Isin::parse(&candidate),
                    Err(IsinError::Checksum),
                    "{candidate}"
                );
            }
        }
    }

    #[test]
    fn rejects_malformed_input() {
        assert_eq!(Isin::parse("fr0000121014"), Err(IsinError::Format));
        assert_eq!(Isin::parse("F10000121014"), Err(IsinError::Format));
        assert_eq!(Isin::parse("FR000012101A"), Err(IsinError::Format));
        assert_eq!(Isin::parse("FR00001210-4"), Err(IsinError::Format));
        assert_eq!(Isin::parse("FR000012101"), Err(IsinError::Length));
        assert_eq!(Isin::parse("FR00001210144"), Err(IsinError::Length));
        assert_eq!(Isin::parse(" FR0000121014"), Err(IsinError::Length));
        assert_eq!(Isin::parse(""), Err(IsinError::Length));
        // 12 bytes but not 12 characters.
        assert_eq!(Isin::parse("FR00001210é"), Err(IsinError::Length));
    }

    #[test]
    fn serde_round_trip_validates() {
        let isin = Isin::parse("FR0000121014").unwrap();
        let json = serde_json::to_string(&isin).unwrap();
        assert_eq!(json, r#""FR0000121014""#);
        assert_eq!(serde_json::from_str::<Isin>(&json).unwrap(), isin);
        assert!(serde_json::from_str::<Isin>(r#""FR0000121015""#).is_err());
    }
}
