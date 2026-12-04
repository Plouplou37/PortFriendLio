//! The languages the app speaks (ADR-0014): UI, emails and a user's stored preference.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A supported locale. Stored as text (`users.locale`, `join_requests.locale`), where a
/// `CHECK` constraint mirrors this list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    /// French, the default.
    #[default]
    Fr,
    /// English.
    En,
}

impl Locale {
    /// Every supported locale, default first.
    pub const ALL: [Self; 2] = [Self::Fr, Self::En];

    /// The BCP 47 tag, as stored and as used in URLs (`/fr/…`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fr => "fr",
            Self::En => "en",
        }
    }
}

impl fmt::Display for Locale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The text is not a supported locale.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unsupported locale (expected one of: fr, en)")]
pub struct UnsupportedLocale;

impl FromStr for Locale {
    type Err = UnsupportedLocale;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|locale| locale.as_str() == value)
            .ok_or(UnsupportedLocale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_round_trip_through_text_and_json() {
        for (locale, text) in [(Locale::Fr, "fr"), (Locale::En, "en")] {
            assert_eq!(locale.as_str(), text);
            assert_eq!(text.parse::<Locale>().unwrap(), locale);
            assert_eq!(
                serde_json::to_string(&locale).unwrap(),
                format!("\"{text}\"")
            );
        }
        assert!("FR".parse::<Locale>().is_err());
        assert!("de".parse::<Locale>().is_err());
        assert_eq!(Locale::default(), Locale::Fr);
    }
}
