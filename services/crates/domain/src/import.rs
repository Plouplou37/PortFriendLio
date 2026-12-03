//! Validation of trade lines extracted from uploaded files ([ADR-0021], lock 2).
//!
//! The AI reader fills a strict schema (lock 1), but its output is still untrusted input: a
//! misread digit, a hallucinated ISIN or text planted in the file to steer the model. Every line
//! goes through these deterministic checks before it can become a draft that a person confirms
//! (lock 3). A line that fails is flagged with *every* problem found; nothing is trimmed,
//! re-cased or otherwise fixed silently.
//!
//! [ADR-0021]: ../../../../docs/adr/0021-ai-file-reading-claude-opt-in.md

use std::fmt;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use time::Date;
use time::macros::format_description;

use crate::decimal::parse_plain;
use crate::isin::Isin;
use crate::money::{Currency, Price, Quantity, REDACTED};

/// Most integer digits accepted in an extracted quantity or price.
const MAX_INTEGER_DIGITS: usize = 12;
/// Most fraction digits accepted in an extracted quantity or price.
const MAX_FRACTION_DIGITS: usize = 8;
/// Longest accepted ticker.
const MAX_TICKER_LEN: usize = 12;

/// Whether a trade bought or sold shares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TradeSide {
    /// Shares were bought.
    Buy,
    /// Shares were sold.
    Sell,
}

impl TradeSide {
    /// The wire form: `"buy"` or `"sell"`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Buy => "buy",
            Self::Sell => "sell",
        }
    }
}

/// The input is neither `"buy"` nor `"sell"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a trade side is \"buy\" or \"sell\"")]
pub struct InvalidTradeSide;

impl FromStr for TradeSide {
    type Err = InvalidTradeSide;

    /// Parses exactly `"buy"` or `"sell"` (lower case).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "buy" => Ok(Self::Buy),
            "sell" => Ok(Self::Sell),
            _ => Err(InvalidTradeSide),
        }
    }
}

/// One trade line as returned by the AI reader, before validation: every field is the raw
/// string the model produced. Decimals stay strings so nothing is lost to floating point.
///
/// Its `Debug` output redacts the quantity and the price.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtractedLine {
    /// Exchange ticker, if the document shows one.
    pub ticker: Option<String>,
    /// ISIN as read.
    pub isin: String,
    /// `"buy"` or `"sell"`.
    pub side: String,
    /// Number of shares, as a plain decimal string.
    pub quantity: String,
    /// Price per share, as a plain decimal string.
    pub price: String,
    /// ISO 4217 code of the price.
    pub currency: String,
    /// Trade date, `YYYY-MM-DD`.
    pub date: String,
}

impl fmt::Debug for ExtractedLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ExtractedLine")
            .field("ticker", &self.ticker)
            .field("isin", &self.isin)
            .field("side", &self.side)
            .field("quantity", &format_args!("{REDACTED}"))
            .field("price", &format_args!("{REDACTED}"))
            .field("currency", &self.currency)
            .field("date", &self.date)
            .finish()
    }
}

/// What a line is checked against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValidationContext {
    /// Today's date in the user's time zone: a trade can't happen in the future.
    pub today: Date,
    /// When the portfolio's tracking started, if known: earlier trades are out of scope.
    pub portfolio_start: Option<Date>,
}

/// One problem found in an extracted line. Serialized as a `snake_case` code the UI translates.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    thiserror::Error,
)]
#[serde(rename_all = "snake_case")]
pub enum LineIssue {
    /// The ticker is empty, too long or has characters outside `A-Z 0-9 . -`.
    #[error("the ticker is not valid")]
    InvalidTicker,
    /// The ISIN is malformed or its check digit is wrong.
    #[error("the ISIN is not valid")]
    InvalidIsin,
    /// The side is neither `buy` nor `sell`.
    #[error("the side must be buy or sell")]
    InvalidSide,
    /// The quantity is not a plain decimal number.
    #[error("the quantity is not a valid number")]
    InvalidQuantity,
    /// The quantity is zero.
    #[error("the quantity must be greater than zero")]
    NonPositiveQuantity,
    /// The price is not a plain decimal number.
    #[error("the price is not a valid number")]
    InvalidPrice,
    /// The price is zero.
    #[error("the price must be greater than zero")]
    NonPositivePrice,
    /// The currency is not a supported ISO 4217 code.
    #[error("the currency is unknown")]
    UnknownCurrency,
    /// The date is not a real `YYYY-MM-DD` date.
    #[error("the date is not valid")]
    InvalidDate,
    /// The date is after today.
    #[error("the date is in the future")]
    DateInFuture,
    /// The date is before the portfolio's tracking started.
    #[error("the date is before the portfolio's start")]
    DateBeforePortfolioStart,
}

/// A line that passed every check. Its money fields keep their redacted `Debug` output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidatedLine {
    /// Exchange ticker, if one was given.
    pub ticker: Option<String>,
    /// The instrument.
    pub isin: Isin,
    /// Buy or sell.
    pub side: TradeSide,
    /// Number of shares, strictly positive.
    pub quantity: Quantity,
    /// Price per share, strictly positive.
    pub price: Price,
    /// Trade date.
    pub date: Date,
}

impl ExtractedLine {
    /// Checks the line and returns either a validated line or every issue found.
    pub fn validate(&self, context: &ValidationContext) -> Result<ValidatedLine, Vec<LineIssue>> {
        let mut issues = Vec::new();

        let ticker = match &self.ticker {
            None => None,
            Some(ticker) if is_valid_ticker(ticker) => Some(ticker.clone()),
            Some(_) => {
                issues.push(LineIssue::InvalidTicker);
                None
            }
        };
        let isin = flag(
            &mut issues,
            Isin::parse(&self.isin).ok(),
            LineIssue::InvalidIsin,
        );
        let side = flag(&mut issues, self.side.parse().ok(), LineIssue::InvalidSide);
        let quantity = positive_decimal(
            &mut issues,
            &self.quantity,
            LineIssue::InvalidQuantity,
            LineIssue::NonPositiveQuantity,
        );
        let price = positive_decimal(
            &mut issues,
            &self.price,
            LineIssue::InvalidPrice,
            LineIssue::NonPositivePrice,
        );
        let currency: Option<Currency> = flag(
            &mut issues,
            self.currency.parse().ok(),
            LineIssue::UnknownCurrency,
        );
        let date = flag(&mut issues, parse_date(&self.date), LineIssue::InvalidDate);
        if let Some(date) = date {
            if date > context.today {
                issues.push(LineIssue::DateInFuture);
            }
            if context.portfolio_start.is_some_and(|start| date < start) {
                issues.push(LineIssue::DateBeforePortfolioStart);
            }
        }

        match (isin, side, quantity, price, currency, date) {
            (Some(isin), Some(side), Some(quantity), Some(price), Some(currency), Some(date))
                if issues.is_empty() =>
            {
                // Both values were checked strictly positive above, so these can't fail.
                let quantity =
                    Quantity::new(quantity).map_err(|_| vec![LineIssue::InvalidQuantity])?;
                let price =
                    Price::new(price, currency).map_err(|_| vec![LineIssue::InvalidPrice])?;
                Ok(ValidatedLine {
                    ticker,
                    isin,
                    side,
                    quantity,
                    price,
                    date,
                })
            }
            _ => Err(issues),
        }
    }
}

/// Records `issue` when `value` is missing, passing the value through.
fn flag<T>(issues: &mut Vec<LineIssue>, value: Option<T>, issue: LineIssue) -> Option<T> {
    if value.is_none() {
        issues.push(issue);
    }
    value
}

/// Parses a strictly positive plain decimal, recording a format or sign issue.
fn positive_decimal(
    issues: &mut Vec<LineIssue>,
    input: &str,
    malformed: LineIssue,
    not_positive: LineIssue,
) -> Option<Decimal> {
    let value = flag(
        issues,
        parse_plain(input, MAX_INTEGER_DIGITS, MAX_FRACTION_DIGITS),
        malformed,
    )?;
    if value.is_zero() {
        issues.push(not_positive);
        return None;
    }
    Some(value)
}

/// Parses exactly `YYYY-MM-DD` (no sign, no time, no surrounding spaces).
fn parse_date(input: &str) -> Option<Date> {
    let bytes = input.as_bytes();
    let shape_ok = bytes.len() == 10
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            4 | 7 => *byte == b'-',
            _ => byte.is_ascii_digit(),
        });
    if !shape_ok {
        return None;
    }
    Date::parse(input, format_description!("[year]-[month]-[day]")).ok()
}

fn is_valid_ticker(ticker: &str) -> bool {
    let bytes = ticker.as_bytes();
    (1..=MAX_TICKER_LEN).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use time::macros::date;

    fn line() -> ExtractedLine {
        ExtractedLine {
            ticker: Some("MC.PA".to_owned()),
            isin: "FR0000121014".to_owned(),
            side: "buy".to_owned(),
            quantity: "2.5".to_owned(),
            price: "712.40".to_owned(),
            currency: "EUR".to_owned(),
            date: "2026-11-28".to_owned(),
        }
    }

    fn context() -> ValidationContext {
        ValidationContext {
            today: date!(2026 - 12 - 03),
            portfolio_start: Some(date!(2026 - 01 - 01)),
        }
    }

    fn issues_of(line: &ExtractedLine) -> Vec<LineIssue> {
        line.validate(&context()).unwrap_err()
    }

    #[test]
    fn a_good_line_validates() {
        let validated = line().validate(&context()).unwrap();
        assert_eq!(validated.ticker.as_deref(), Some("MC.PA"));
        assert_eq!(validated.isin.as_str(), "FR0000121014");
        assert_eq!(validated.side, TradeSide::Buy);
        assert_eq!(validated.quantity.value(), dec!(2.5));
        assert_eq!(validated.price.value(), dec!(712.40));
        assert_eq!(validated.price.currency(), Currency::Eur);
        assert_eq!(validated.date, date!(2026 - 11 - 28));
    }

    #[test]
    fn ticker_is_optional() {
        let mut l = line();
        l.ticker = None;
        assert_eq!(l.validate(&context()).unwrap().ticker, None);
    }

    #[test]
    fn boundary_dates_are_accepted() {
        let mut l = line();
        l.date = "2026-12-03".to_owned();
        assert!(l.validate(&context()).is_ok());
        l.date = "2026-01-01".to_owned();
        assert!(l.validate(&context()).is_ok());
        let no_start = ValidationContext {
            portfolio_start: None,
            ..context()
        };
        l.date = "1999-01-01".to_owned();
        assert!(l.validate(&no_start).is_ok());
    }

    #[test]
    fn every_issue_is_reported() {
        let bad = ExtractedLine {
            ticker: Some("mc pa".to_owned()),
            isin: "FR0000121015".to_owned(),
            side: "BUY".to_owned(),
            quantity: "-1".to_owned(),
            price: "0".to_owned(),
            currency: "eur".to_owned(),
            date: "2027-01-01".to_owned(),
        };
        assert_eq!(
            issues_of(&bad),
            vec![
                LineIssue::InvalidTicker,
                LineIssue::InvalidIsin,
                LineIssue::InvalidSide,
                LineIssue::InvalidQuantity,
                LineIssue::NonPositivePrice,
                LineIssue::UnknownCurrency,
                LineIssue::DateInFuture,
            ]
        );
    }

    #[test]
    fn nothing_is_silently_fixed() {
        type Case = (fn(&mut ExtractedLine), LineIssue);
        let cases: [Case; 12] = [
            (
                |l| l.isin = " FR0000121014".to_owned(),
                LineIssue::InvalidIsin,
            ),
            (
                |l| l.isin = "fr0000121014".to_owned(),
                LineIssue::InvalidIsin,
            ),
            (|l| l.side = "Sell".to_owned(), LineIssue::InvalidSide),
            (|l| l.side = "sold".to_owned(), LineIssue::InvalidSide),
            (
                |l| l.quantity = "2,5".to_owned(),
                LineIssue::InvalidQuantity,
            ),
            (
                |l| l.quantity = "1e2".to_owned(),
                LineIssue::InvalidQuantity,
            ),
            (
                |l| l.quantity = "0.000".to_owned(),
                LineIssue::NonPositiveQuantity,
            ),
            (|l| l.price = "712.40 ".to_owned(), LineIssue::InvalidPrice),
            (|l| l.price = "1 712.40".to_owned(), LineIssue::InvalidPrice),
            (|l| l.currency = "€".to_owned(), LineIssue::UnknownCurrency),
            (|l| l.date = "28/11/2026".to_owned(), LineIssue::InvalidDate),
            (|l| l.ticker = Some(String::new()), LineIssue::InvalidTicker),
        ];
        for (mutate, expected) in cases {
            let mut l = line();
            mutate(&mut l);
            assert_eq!(issues_of(&l), vec![expected], "{l:?}");
        }
    }

    #[test]
    fn dates_are_strict() {
        for bad in [
            "2026-02-30",
            "2026-13-01",
            "2026-1-01",
            "+2026-01-01",
            "2026-11-28T10:00",
            "",
        ] {
            let mut l = line();
            l.date = bad.to_owned();
            assert_eq!(issues_of(&l), vec![LineIssue::InvalidDate], "{bad}");
        }
    }

    #[test]
    fn date_before_portfolio_start() {
        let mut l = line();
        l.date = "2025-12-31".to_owned();
        assert_eq!(issues_of(&l), vec![LineIssue::DateBeforePortfolioStart]);
    }

    #[test]
    fn oversized_numbers_are_rejected() {
        let mut l = line();
        l.quantity = "1234567890123".to_owned();
        l.price = "1.123456789".to_owned();
        assert_eq!(
            issues_of(&l),
            vec![LineIssue::InvalidQuantity, LineIssue::InvalidPrice]
        );
    }

    #[test]
    fn json_shape_is_strict() {
        let json = r#"{"ticker":null,"isin":"FR0000121014","side":"sell","quantity":"3","price":"10.5","currency":"EUR","date":"2026-11-28"}"#;
        let parsed: ExtractedLine = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.side, "sell");
        assert_eq!(serde_json::to_string(&parsed).unwrap(), json);

        let extra = json.replace(r#""ticker":null,"#, r#""ticker":null,"account":"123","#);
        assert!(serde_json::from_str::<ExtractedLine>(&extra).is_err());
        let numeric = json.replace(r#""quantity":"3""#, r#""quantity":3"#);
        assert!(serde_json::from_str::<ExtractedLine>(&numeric).is_err());
    }

    #[test]
    fn debug_redacts_amounts() {
        let mut l = line();
        l.quantity = "98765".to_owned();
        l.price = "4321.5".to_owned();
        let debug = format!("{l:?}");
        assert!(!debug.contains("98765"));
        assert!(!debug.contains("4321"));
        assert!(debug.contains("FR0000121014"));
        let validated = format!("{:?}", line().validate(&context()).unwrap());
        assert!(!validated.contains("712"));
        assert!(!validated.contains("2.5"));
    }

    #[test]
    fn issues_serialize_as_snake_case_codes() {
        assert_eq!(
            serde_json::to_string(&LineIssue::DateBeforePortfolioStart).unwrap(),
            r#""date_before_portfolio_start""#
        );
        assert_eq!(
            serde_json::to_string(&TradeSide::Sell).unwrap(),
            r#""sell""#
        );
    }

    #[test]
    fn trade_side_parsing() {
        assert_eq!("buy".parse(), Ok(TradeSide::Buy));
        assert_eq!("sell".parse(), Ok(TradeSide::Sell));
        assert_eq!("BUY".parse::<TradeSide>(), Err(InvalidTradeSide));
        assert_eq!(TradeSide::Buy.as_str(), "buy");
    }
}
