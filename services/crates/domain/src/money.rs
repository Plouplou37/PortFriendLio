//! Currencies, amounts, prices and quantities on exact decimals ([ADR-0008]).
//!
//! [`Amount`], [`Price`] and [`Quantity`] are what "weights, never amounts" protects. Their
//! `Debug` output is redacted and they deliberately implement neither `Display` nor `Serialize`:
//! reading the number takes an explicit `.value()` call, which is easy to spot in review
//! ([ADR-0018]).
//!
//! [ADR-0008]: ../../../../docs/adr/0008-exact-decimal-money.md
//! [ADR-0018]: ../../../../docs/adr/0018-observability-opentelemetry.md

use std::fmt;
use std::str::FromStr;

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Placeholder printed instead of a sensitive number.
pub(crate) const REDACTED: &str = "[REDACTED]";

/// The currencies of the exchanges `PortFriendLio` covers: Euronext, the main European exchanges
/// and the US (ISO 4217 codes).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "&'static str")]
pub enum Currency {
    /// Euro.
    Eur,
    /// US dollar.
    Usd,
    /// Pound sterling.
    Gbp,
    /// Swiss franc.
    Chf,
    /// Swedish krona.
    Sek,
    /// Norwegian krone.
    Nok,
    /// Danish krone.
    Dkk,
    /// Polish złoty.
    Pln,
}

impl Currency {
    /// Every supported currency, in declaration order.
    pub const ALL: [Self; 8] = [
        Self::Eur,
        Self::Usd,
        Self::Gbp,
        Self::Chf,
        Self::Sek,
        Self::Nok,
        Self::Dkk,
        Self::Pln,
    ];

    /// The ISO 4217 alphabetic code, e.g. `"EUR"`.
    pub const fn code(self) -> &'static str {
        match self {
            Self::Eur => "EUR",
            Self::Usd => "USD",
            Self::Gbp => "GBP",
            Self::Chf => "CHF",
            Self::Sek => "SEK",
            Self::Nok => "NOK",
            Self::Dkk => "DKK",
            Self::Pln => "PLN",
        }
    }

    /// Number of decimal places of the currency's minor unit (2 for cents).
    pub const fn minor_units(self) -> u32 {
        // Every supported currency has hundredths; a zero-decimal currency (JPY…) would differ.
        2
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// The input is not one of the supported ISO 4217 codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unknown or unsupported currency code")]
pub struct UnknownCurrency;

impl FromStr for Currency {
    type Err = UnknownCurrency;

    /// Parses an exact, upper-case ISO 4217 code. `"eur"` or `" EUR"` are rejected, not fixed.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .into_iter()
            .find(|currency| currency.code() == s)
            .ok_or(UnknownCurrency)
    }
}

impl TryFrom<String> for Currency {
    type Error = UnknownCurrency;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl From<Currency> for &'static str {
    fn from(currency: Currency) -> Self {
        currency.code()
    }
}

/// A value that breaks a money type's invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MoneyError {
    /// Amounts are never negative: outflows are modelled by the operation kind, not the sign.
    #[error("an amount cannot be negative")]
    NegativeAmount,
    /// A price must be strictly positive.
    #[error("a price must be greater than zero")]
    NonPositivePrice,
    /// A quantity of shares cannot be negative.
    #[error("a quantity cannot be negative")]
    NegativeQuantity,
}

/// A non-negative sum of money in one currency (cash, budget, order size). Sensitive.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Amount {
    value: Decimal,
    currency: Currency,
}

impl Amount {
    /// Builds an amount, rejecting negative values.
    pub fn new(value: Decimal, currency: Currency) -> Result<Self, MoneyError> {
        if value.is_sign_negative() && !value.is_zero() {
            return Err(MoneyError::NegativeAmount);
        }
        Ok(Self { value, currency })
    }

    /// Zero in `currency`.
    pub const fn zero(currency: Currency) -> Self {
        Self {
            value: Decimal::ZERO,
            currency,
        }
    }

    /// The exact number. Handle with care: never log it.
    pub const fn value(&self) -> Decimal {
        self.value
    }

    /// The currency of the amount.
    pub const fn currency(&self) -> Currency {
        self.currency
    }
}

impl fmt::Debug for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Amount")
            .field("value", &format_args!("{REDACTED}"))
            .field("currency", &self.currency)
            .finish()
    }
}

/// The price of one share, strictly positive, in its quote currency. Sensitive.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Price {
    value: Decimal,
    currency: Currency,
}

impl Price {
    /// Builds a price, rejecting zero and negative values.
    pub fn new(value: Decimal, currency: Currency) -> Result<Self, MoneyError> {
        if value <= Decimal::ZERO {
            return Err(MoneyError::NonPositivePrice);
        }
        Ok(Self { value, currency })
    }

    /// The exact price per share. Handle with care: never log it.
    pub const fn value(&self) -> Decimal {
        self.value
    }

    /// The quote currency.
    pub const fn currency(&self) -> Currency {
        self.currency
    }
}

impl fmt::Debug for Price {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Price")
            .field("value", &format_args!("{REDACTED}"))
            .field("currency", &self.currency)
            .finish()
    }
}

/// A non-negative number of shares. Fractional shares are allowed, since some brokers sell
/// them. Sensitive.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Quantity(Decimal);

impl Quantity {
    /// No shares.
    pub const ZERO: Self = Self(Decimal::ZERO);

    /// Builds a quantity, rejecting negative values.
    pub fn new(value: Decimal) -> Result<Self, MoneyError> {
        if value.is_sign_negative() && !value.is_zero() {
            return Err(MoneyError::NegativeQuantity);
        }
        Ok(Self(value))
    }

    /// The exact number of shares. Handle with care: never log it.
    pub const fn value(&self) -> Decimal {
        self.0
    }

    /// Whether there are no shares at all.
    pub const fn is_zero(&self) -> bool {
        self.0.is_zero()
    }
}

impl fmt::Debug for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Quantity")
            .field(&format_args!("{REDACTED}"))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn currency_codes_round_trip() {
        for currency in Currency::ALL {
            assert_eq!(currency.code().parse::<Currency>(), Ok(currency));
            assert_eq!(currency.to_string(), currency.code());
            assert_eq!(currency.minor_units(), 2);
        }
    }

    #[test]
    fn currency_parsing_is_strict() {
        for bad in ["eur", "Eur", " EUR", "EUR ", "EURO", "", "JPY", "XXX"] {
            assert_eq!(bad.parse::<Currency>(), Err(UnknownCurrency), "{bad:?}");
        }
    }

    #[test]
    fn currency_serializes_as_its_code() {
        assert_eq!(serde_json::to_string(&Currency::Eur).unwrap(), r#""EUR""#);
        assert_eq!(
            serde_json::from_str::<Currency>(r#""USD""#).unwrap(),
            Currency::Usd
        );
        assert!(serde_json::from_str::<Currency>(r#""usd""#).is_err());
        assert!(serde_json::from_str::<Currency>("978").is_err());
    }

    #[test]
    fn amount_invariants() {
        assert!(Amount::new(dec!(0), Currency::Eur).is_ok());
        assert!(Amount::new(dec!(-0), Currency::Eur).is_ok());
        assert!(Amount::new(dec!(1234.56), Currency::Eur).is_ok());
        assert_eq!(
            Amount::new(dec!(-0.01), Currency::Eur),
            Err(MoneyError::NegativeAmount)
        );
        let amount = Amount::new(dec!(5000), Currency::Eur).unwrap();
        assert_eq!(amount.value(), dec!(5000));
        assert_eq!(amount.currency(), Currency::Eur);
        assert_eq!(Amount::zero(Currency::Usd).value(), dec!(0));
    }

    #[test]
    fn price_invariants() {
        assert!(Price::new(dec!(0.0001), Currency::Eur).is_ok());
        assert_eq!(
            Price::new(dec!(0), Currency::Eur),
            Err(MoneyError::NonPositivePrice)
        );
        assert_eq!(
            Price::new(dec!(-3), Currency::Eur),
            Err(MoneyError::NonPositivePrice)
        );
    }

    #[test]
    fn quantity_invariants() {
        assert!(Quantity::new(dec!(0.123456)).is_ok());
        assert!(Quantity::ZERO.is_zero());
        assert_eq!(Quantity::new(dec!(-1)), Err(MoneyError::NegativeQuantity));
        assert_eq!(Quantity::new(dec!(10)).unwrap().value(), dec!(10));
    }

    #[test]
    fn amount_debug_is_redacted() {
        let amount = Amount::new(dec!(98765.43), Currency::Eur).unwrap();
        let debug = format!("{amount:?}");
        assert_eq!(debug, "Amount { value: [REDACTED], currency: Eur }");
        assert!(!debug.contains("98765"));
        assert!(!format!("{amount:#?}").contains("98765"));
    }

    #[test]
    fn price_debug_is_redacted() {
        let price = Price::new(dec!(712.34), Currency::Eur).unwrap();
        let debug = format!("{price:?}");
        assert!(debug.contains(REDACTED));
        assert!(!debug.contains("712"));
    }

    #[test]
    fn quantity_debug_is_redacted() {
        let quantity = Quantity::new(dec!(4242.5)).unwrap();
        let debug = format!("{quantity:?}");
        assert_eq!(debug, "Quantity([REDACTED])");
        assert!(!debug.contains("4242"));
    }
}
