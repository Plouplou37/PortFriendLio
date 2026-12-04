//! Portfolio weights, trade sizes and sell fractions: the numbers friends are allowed to see.
//!
//! A weight is a line's share of the whole portfolio, cash included. Weights are computed from
//! amounts (quantities × prices) but carry none of them, so they can leave the owner's scope.
//!
//! Exactness: weights are kept at [`WEIGHT_SCALE`] decimal places of a percent and always sum
//! to exactly 100. Each line's share is truncated at that scale and the leftover units go to the
//! largest remainders (Hamilton's method), so every weight is within one unit (10⁻¹⁰ %) of its
//! true value. Display rounding is a separate, later step (see [`crate::display`]).

use std::collections::{BTreeMap, BTreeSet};
use std::str::FromStr;

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::apportion::apportion;
use crate::isin::Isin;
use crate::money::{Amount, Currency, Price, Quantity};

/// Decimal places of a percent kept by [`Weight`] and [`LineFraction`] (10⁻¹⁰ %, i.e. a
/// relative precision of 10⁻¹²: under a cent on a portfolio of a billion euros).
pub const WEIGHT_SCALE: u32 = 10;

/// Longest accepted fraction when a percentage is parsed from a string; equals [`WEIGHT_SCALE`].
const PERCENT_FRACTION_DIGITS: usize = 10;

/// A value that is not a valid percentage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PercentageError {
    /// Below 0 or above 100.
    #[error("a percentage must be between 0 and 100")]
    OutOfRange,
    /// More decimal places than [`WEIGHT_SCALE`]: rejected rather than silently rounded.
    #[error("a percentage has at most 10 decimal places")]
    TooPrecise,
    /// Not a plain decimal string such as `"12.5"`.
    #[error("a percentage must be a plain decimal string")]
    Malformed,
}

fn validate_percent(value: Decimal) -> Result<Decimal, PercentageError> {
    if value < Decimal::ZERO || value > Decimal::ONE_HUNDRED {
        return Err(PercentageError::OutOfRange);
    }
    let normalized = value.normalize();
    if normalized.scale() > WEIGHT_SCALE {
        return Err(PercentageError::TooPrecise);
    }
    Ok(normalized)
}

fn parse_percent(input: &str) -> Result<Decimal, PercentageError> {
    let value = crate::decimal::parse_plain(input, 3, PERCENT_FRACTION_DIGITS)
        .ok_or(PercentageError::Malformed)?;
    validate_percent(value)
}

/// Declares a percentage newtype in `[0, 100]` with at most [`WEIGHT_SCALE`] decimal places,
/// serialized as a decimal string (ADR-0008: decimals never travel as JSON numbers).
macro_rules! percentage_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(Decimal);

        impl $name {
            /// 0 %.
            pub const ZERO: Self = Self(Decimal::ZERO);
            /// 100 %.
            pub const FULL: Self = Self(Decimal::ONE_HUNDRED);

            /// Builds the value from a percentage (`dec!(12.5)` is 12.5 %).
            pub fn from_percent(percent: Decimal) -> Result<Self, PercentageError> {
                validate_percent(percent).map(Self)
            }

            /// The percentage, e.g. `12.5` for 12.5 %.
            pub const fn as_percent(&self) -> Decimal {
                self.0
            }

            /// The same value as a fraction of one, e.g. `0.125` for 12.5 %.
            pub fn as_fraction(&self) -> Decimal {
                self.0 / Decimal::ONE_HUNDRED
            }
        }

        impl FromStr for $name {
            type Err = PercentageError;

            /// Parses a plain decimal percentage such as `"12.5"`.
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                parse_percent(s).map(Self)
            }
        }

        impl TryFrom<String> for $name {
            type Error = PercentageError;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                value.parse()
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.0.to_string()
            }
        }
    };
}

percentage_type!(
    /// A share of a whole portfolio, as an exact percentage (`100` = 100 %). Shareable with
    /// circles, so its `Debug` output is not redacted.
    Weight
);

percentage_type!(
    /// A share of one line (one instrument's holding), as an exact percentage: "sold half his
    /// LVMH" is a `LineFraction` of 50 %.
    LineFraction
);

/// Why weights, a trade size or a sell fraction can't be computed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WeightError {
    /// A holding has no price to value it.
    #[error("no price for {0}")]
    MissingPrice(Isin),
    /// The same instrument appears twice in the holdings.
    #[error("{0} appears more than once in the holdings")]
    DuplicateHolding(Isin),
    /// The portfolio is worth nothing, so shares of it are undefined.
    #[error("the portfolio is worth nothing, so weights are undefined")]
    EmptyPortfolio,
    /// Values in different currencies: convert them upstream first.
    #[error("all values must be in the same currency")]
    CurrencyMismatch,
    /// A value exceeded what an exact decimal can hold.
    #[error("arithmetic overflow")]
    Overflow,
    /// A trade worth more than the whole portfolio is inconsistent data.
    #[error("a trade cannot be worth more than the portfolio")]
    TradeLargerThanPortfolio,
    /// A sell from a line that held no shares.
    #[error("cannot sell from an empty line")]
    EmptyLine,
    /// A sell of more shares than the line held.
    #[error("cannot sell more shares than were held")]
    SoldMoreThanHeld,
}

/// One instrument held in a portfolio. Sensitive through its quantity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holding {
    /// The instrument.
    pub isin: Isin,
    /// How many shares are held.
    pub quantity: Quantity,
}

/// The weight of one instrument in a portfolio.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PositionWeight {
    /// The instrument.
    pub isin: Isin,
    /// Its share of the portfolio.
    pub weight: Weight,
}

/// Every line's weight plus the cash weight. They sum to exactly 100 %.
///
/// Holds weights only, never the amounts they were computed from, so it is safe to share.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortfolioWeights {
    /// One entry per holding, in the order the holdings were given.
    pub positions: Vec<PositionWeight>,
    /// The cash line.
    pub cash: Weight,
}

/// Values each holding (quantity × price) in `currency`, rejecting duplicates and missing or
/// foreign-currency prices.
fn line_values(
    holdings: &[Holding],
    prices: &BTreeMap<Isin, Price>,
    currency: Currency,
) -> Result<Vec<Decimal>, WeightError> {
    let mut seen = BTreeSet::new();
    holdings
        .iter()
        .map(|holding| {
            if !seen.insert(&holding.isin) {
                return Err(WeightError::DuplicateHolding(holding.isin.clone()));
            }
            let price = prices
                .get(&holding.isin)
                .ok_or_else(|| WeightError::MissingPrice(holding.isin.clone()))?;
            if price.currency() != currency {
                return Err(WeightError::CurrencyMismatch);
            }
            holding
                .quantity
                .value()
                .checked_mul(price.value())
                .ok_or(WeightError::Overflow)
        })
        .collect()
}

fn checked_sum(values: &[Decimal]) -> Result<Decimal, WeightError> {
    values
        .iter()
        .try_fold(Decimal::ZERO, |acc, value| acc.checked_add(*value))
        .ok_or(WeightError::Overflow)
}

/// The total value of a portfolio: every holding at its price, plus cash.
///
/// Prices must already be in the cash currency (FX conversion happens upstream, in the market
/// data adapter, ADR-0022). Sensitive: this is exactly what friends must never see.
pub fn portfolio_value(
    holdings: &[Holding],
    prices: &BTreeMap<Isin, Price>,
    cash: Amount,
) -> Result<Amount, WeightError> {
    let values = line_values(holdings, prices, cash.currency())?;
    let total = checked_sum(&values)?
        .checked_add(cash.value())
        .ok_or(WeightError::Overflow)?;
    Amount::new(total, cash.currency()).map_err(|_| WeightError::Overflow)
}

/// Computes each holding's weight and the cash weight, summing to exactly 100 %.
///
/// Prices must be in the cash currency: FX conversion happens upstream (ADR-0022). Holdings
/// with zero shares get a zero weight.
pub fn portfolio_weights(
    holdings: &[Holding],
    prices: &BTreeMap<Isin, Price>,
    cash: Amount,
) -> Result<PortfolioWeights, WeightError> {
    let mut values = line_values(holdings, prices, cash.currency())?;
    values.push(cash.value());
    let total = checked_sum(&values)?;
    if total.is_zero() {
        return Err(WeightError::EmptyPortfolio);
    }

    let raw = values
        .iter()
        .map(|value| {
            value
                .checked_mul(Decimal::ONE_HUNDRED)
                .and_then(|scaled| scaled.checked_div(total))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(WeightError::Overflow)?;
    let shares =
        apportion(&raw, Decimal::ONE_HUNDRED, WEIGHT_SCALE).ok_or(WeightError::Overflow)?;
    let mut weights = shares
        .into_iter()
        .map(|share| Weight::from_percent(share).map_err(|_| WeightError::Overflow))
        .collect::<Result<Vec<_>, _>>()?;

    let cash_weight = weights.pop().ok_or(WeightError::Overflow)?;
    let positions = holdings
        .iter()
        .zip(weights)
        .map(|(holding, weight)| PositionWeight {
            isin: holding.isin.clone(),
            weight,
        })
        .collect();
    Ok(PortfolioWeights {
        positions,
        cash: cash_weight,
    })
}

/// The size of a trade as a share of the portfolio it was made in ("bought 3 % of the
/// portfolio"), rounded half-to-even at [`WEIGHT_SCALE`].
///
/// `portfolio_value` is the portfolio's total value at the time of the trade, cash included.
pub fn trade_size(
    quantity: Quantity,
    price: Price,
    portfolio_value: Amount,
) -> Result<Weight, WeightError> {
    if price.currency() != portfolio_value.currency() {
        return Err(WeightError::CurrencyMismatch);
    }
    if portfolio_value.value().is_zero() {
        return Err(WeightError::EmptyPortfolio);
    }
    let trade_value = quantity
        .value()
        .checked_mul(price.value())
        .ok_or(WeightError::Overflow)?;
    if trade_value > portfolio_value.value() {
        return Err(WeightError::TradeLargerThanPortfolio);
    }
    let percent = trade_value
        .checked_mul(Decimal::ONE_HUNDRED)
        .and_then(|scaled| scaled.checked_div(portfolio_value.value()))
        .ok_or(WeightError::Overflow)?
        .round_dp_with_strategy(WEIGHT_SCALE, RoundingStrategy::MidpointNearestEven);
    Weight::from_percent(percent).map_err(|_| WeightError::Overflow)
}

/// The share of a line that a sell removed ("sold half his LVMH" → 50 %), rounded
/// half-to-even at [`WEIGHT_SCALE`].
///
/// `held_before` is the quantity held just before the sell. Followers apply the same fraction
/// to their own line (see [`crate::sizing::suggest_sell`]).
pub fn sell_fraction(sold: Quantity, held_before: Quantity) -> Result<LineFraction, WeightError> {
    if held_before.is_zero() {
        return Err(WeightError::EmptyLine);
    }
    if sold > held_before {
        return Err(WeightError::SoldMoreThanHeld);
    }
    let percent = sold
        .value()
        .checked_mul(Decimal::ONE_HUNDRED)
        .and_then(|scaled| scaled.checked_div(held_before.value()))
        .ok_or(WeightError::Overflow)?
        .round_dp_with_strategy(WEIGHT_SCALE, RoundingStrategy::MidpointNearestEven);
    LineFraction::from_percent(percent).map_err(|_| WeightError::Overflow)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn isin(code: &str) -> Isin {
        Isin::parse(code).unwrap()
    }

    fn eur(value: Decimal) -> Amount {
        Amount::new(value, Currency::Eur).unwrap()
    }

    fn price(value: Decimal) -> Price {
        Price::new(value, Currency::Eur).unwrap()
    }

    fn qty(value: Decimal) -> Quantity {
        Quantity::new(value).unwrap()
    }

    fn holding(code: &str, quantity: Decimal) -> Holding {
        Holding {
            isin: isin(code),
            quantity: qty(quantity),
        }
    }

    const LVMH: &str = "FR0000121014";
    const BNP: &str = "FR0000131104";
    const SAP: &str = "DE0007164600";

    #[test]
    fn percent_constructor_bounds() {
        assert_eq!(Weight::from_percent(dec!(0)), Ok(Weight::ZERO));
        assert_eq!(Weight::from_percent(dec!(100.000)), Ok(Weight::FULL));
        assert_eq!(
            Weight::from_percent(dec!(-0.0000000001)),
            Err(PercentageError::OutOfRange)
        );
        assert_eq!(
            Weight::from_percent(dec!(100.0000000001)),
            Err(PercentageError::OutOfRange)
        );
        assert_eq!(
            Weight::from_percent(dec!(1.00000000001)),
            Err(PercentageError::TooPrecise)
        );
        // Trailing zeros beyond the scale are not extra precision.
        assert!(Weight::from_percent(dec!(1.000000000000)).is_ok());
    }

    #[test]
    fn percent_conversions() {
        let weight = Weight::from_percent(dec!(12.5)).unwrap();
        assert_eq!(weight.as_percent(), dec!(12.5));
        assert_eq!(weight.as_fraction(), dec!(0.125));
    }

    #[test]
    fn weight_serializes_as_a_string_and_rejects_numbers() {
        let weight = Weight::from_percent(dec!(3.25)).unwrap();
        let json = serde_json::to_string(&weight).unwrap();
        assert_eq!(json, r#""3.25""#);
        assert_eq!(serde_json::from_str::<Weight>(&json).unwrap(), weight);
        assert!(serde_json::from_str::<Weight>("3.25").is_err());
        assert!(serde_json::from_str::<Weight>(r#""101""#).is_err());
        assert!(serde_json::from_str::<Weight>(r#""-1""#).is_err());
        assert!(serde_json::from_str::<Weight>(r#""1e1""#).is_err());
        assert!(serde_json::from_str::<Weight>(r#""1.00000000001""#).is_err());
    }

    #[test]
    fn percent_fraction_digits_match_the_scale() {
        assert_eq!(u32::try_from(PERCENT_FRACTION_DIGITS), Ok(WEIGHT_SCALE));
    }

    #[test]
    fn simple_portfolio_weights() {
        // LVMH 10 × 700 = 7 000, BNP 50 × 60 = 3 000, cash 0 → 70 % / 30 % / 0 %.
        let holdings = [holding(LVMH, dec!(10)), holding(BNP, dec!(50))];
        let prices = BTreeMap::from([(isin(LVMH), price(dec!(700))), (isin(BNP), price(dec!(60)))]);
        let weights = portfolio_weights(&holdings, &prices, eur(dec!(0))).unwrap();
        assert_eq!(weights.positions[0].isin, isin(LVMH));
        assert_eq!(weights.positions[0].weight.as_percent(), dec!(70));
        assert_eq!(weights.positions[1].weight.as_percent(), dec!(30));
        assert_eq!(weights.cash, Weight::ZERO);
    }

    #[test]
    fn cash_counts_as_a_line() {
        // 3 × 100 = 300 in shares, 700 in cash.
        let holdings = [holding(LVMH, dec!(3))];
        let prices = BTreeMap::from([(isin(LVMH), price(dec!(100)))]);
        let weights = portfolio_weights(&holdings, &prices, eur(dec!(700))).unwrap();
        assert_eq!(weights.positions[0].weight.as_percent(), dec!(30));
        assert_eq!(weights.cash.as_percent(), dec!(70));
    }

    #[test]
    fn thirds_sum_to_exactly_one_hundred() {
        let holdings = [holding(LVMH, dec!(1)), holding(BNP, dec!(1))];
        let prices = BTreeMap::from([
            (isin(LVMH), price(dec!(100))),
            (isin(BNP), price(dec!(100))),
        ]);
        let weights = portfolio_weights(&holdings, &prices, eur(dec!(100))).unwrap();
        let all: Vec<Decimal> = weights
            .positions
            .iter()
            .map(|p| p.weight.as_percent())
            .chain([weights.cash.as_percent()])
            .collect();
        assert_eq!(
            all,
            vec![
                dec!(33.3333333334),
                dec!(33.3333333333),
                dec!(33.3333333333)
            ]
        );
        assert_eq!(all.iter().sum::<Decimal>(), dec!(100));
    }

    #[test]
    fn fractional_shares_are_valued_exactly() {
        // 0.5 × 81.37 = 40.685 and cash 59.315: 40.685 % / 59.315 %.
        let holdings = [holding(SAP, dec!(0.5))];
        let prices = BTreeMap::from([(isin(SAP), price(dec!(81.37)))]);
        let weights = portfolio_weights(&holdings, &prices, eur(dec!(59.315))).unwrap();
        assert_eq!(weights.positions[0].weight.as_percent(), dec!(40.685));
        assert_eq!(weights.cash.as_percent(), dec!(59.315));
    }

    #[test]
    fn zero_quantity_lines_weigh_nothing() {
        let holdings = [holding(LVMH, dec!(0)), holding(BNP, dec!(2))];
        let prices = BTreeMap::from([(isin(LVMH), price(dec!(700))), (isin(BNP), price(dec!(50)))]);
        let weights = portfolio_weights(&holdings, &prices, eur(dec!(0))).unwrap();
        assert_eq!(weights.positions[0].weight, Weight::ZERO);
        assert_eq!(weights.positions[1].weight, Weight::FULL);
    }

    #[test]
    fn cash_only_portfolio() {
        let weights = portfolio_weights(&[], &BTreeMap::new(), eur(dec!(1000))).unwrap();
        assert_eq!(weights.positions, Vec::new());
        assert_eq!(weights.cash, Weight::FULL);
    }

    #[test]
    fn weight_errors() {
        let prices = BTreeMap::from([(isin(LVMH), price(dec!(700)))]);
        assert_eq!(
            portfolio_weights(&[], &prices, eur(dec!(0))),
            Err(WeightError::EmptyPortfolio)
        );
        assert_eq!(
            portfolio_weights(&[holding(LVMH, dec!(0))], &prices, eur(dec!(0))),
            Err(WeightError::EmptyPortfolio)
        );
        assert_eq!(
            portfolio_weights(&[holding(BNP, dec!(1))], &prices, eur(dec!(10))),
            Err(WeightError::MissingPrice(isin(BNP)))
        );
        assert_eq!(
            portfolio_weights(
                &[holding(LVMH, dec!(1)), holding(LVMH, dec!(2))],
                &prices,
                eur(dec!(10))
            ),
            Err(WeightError::DuplicateHolding(isin(LVMH)))
        );
        let usd_prices =
            BTreeMap::from([(isin(LVMH), Price::new(dec!(700), Currency::Usd).unwrap())]);
        assert_eq!(
            portfolio_weights(&[holding(LVMH, dec!(1))], &usd_prices, eur(dec!(10))),
            Err(WeightError::CurrencyMismatch)
        );
    }

    #[test]
    fn overflow_is_an_error_not_a_panic() {
        let prices = BTreeMap::from([(isin(LVMH), price(Decimal::MAX))]);
        assert_eq!(
            portfolio_weights(&[holding(LVMH, dec!(2))], &prices, eur(dec!(1))),
            Err(WeightError::Overflow)
        );
    }

    #[test]
    fn portfolio_value_sums_lines_and_cash() {
        let holdings = [holding(LVMH, dec!(10)), holding(BNP, dec!(0.5))];
        let prices = BTreeMap::from([
            (isin(LVMH), price(dec!(700.10))),
            (isin(BNP), price(dec!(61.01))),
        ]);
        let value = portfolio_value(&holdings, &prices, eur(dec!(12.34))).unwrap();
        assert_eq!(value.value(), dec!(7043.845));
        assert_eq!(value.currency(), Currency::Eur);
    }

    #[test]
    fn trade_size_is_a_share_of_the_portfolio() {
        // Buying 2 × 75 = 150 in a 5 000 portfolio is 3 %.
        let size = trade_size(qty(dec!(2)), price(dec!(75)), eur(dec!(5000))).unwrap();
        assert_eq!(size.as_percent(), dec!(3));
        // 1 / 3 rounds half-to-even at 10 places.
        let size = trade_size(qty(dec!(1)), price(dec!(1)), eur(dec!(3))).unwrap();
        assert_eq!(size.as_percent(), dec!(33.3333333333));
        let size = trade_size(qty(dec!(2)), price(dec!(1)), eur(dec!(3))).unwrap();
        assert_eq!(size.as_percent(), dec!(66.6666666667));
        let size = trade_size(qty(dec!(4)), price(dec!(25)), eur(dec!(100))).unwrap();
        assert_eq!(size, Weight::FULL);
    }

    #[test]
    fn trade_size_rounds_half_to_even() {
        // 1 € of 2 000 000 000 000 € is exactly 0.00000000005 %: a tie at the 11th place.
        let portfolio = eur(dec!(2000000000000));
        let size = trade_size(qty(dec!(1)), price(dec!(1)), portfolio).unwrap();
        assert_eq!(size, Weight::ZERO);
        // 3 € → 0.00000000015 % and 5 € → 0.00000000025 %: both ties go to the even neighbour.
        let size = trade_size(qty(dec!(3)), price(dec!(1)), portfolio).unwrap();
        assert_eq!(size.as_percent(), dec!(0.0000000002));
        let size = trade_size(qty(dec!(5)), price(dec!(1)), portfolio).unwrap();
        assert_eq!(size.as_percent(), dec!(0.0000000002));
    }

    #[test]
    fn single_holding_and_no_cash_is_the_whole_portfolio() {
        let holdings = [holding(SAP, dec!(0.000001))];
        let prices = BTreeMap::from([(isin(SAP), price(dec!(0.0001)))]);
        let weights = portfolio_weights(&holdings, &prices, eur(dec!(0))).unwrap();
        assert_eq!(weights.positions[0].weight, Weight::FULL);
        assert_eq!(weights.cash, Weight::ZERO);
    }

    #[test]
    fn a_tiny_line_beside_a_huge_one_still_sums_to_one_hundred() {
        // 0.01 € next to 10¹² €: 10⁻¹² %, below the weight scale, so it shows as 0 % and the
        // big line takes the full 100 %.
        let holdings = [holding(LVMH, dec!(1000000000)), holding(BNP, dec!(0.0001))];
        let prices = BTreeMap::from([
            (isin(LVMH), price(dec!(1000))),
            (isin(BNP), price(dec!(100))),
        ]);
        let weights = portfolio_weights(&holdings, &prices, eur(dec!(0))).unwrap();
        assert_eq!(weights.positions[0].weight, Weight::FULL);
        assert_eq!(weights.positions[1].weight, Weight::ZERO);
    }

    #[test]
    fn trade_size_errors() {
        assert_eq!(
            trade_size(qty(dec!(1)), price(dec!(10)), eur(dec!(0))),
            Err(WeightError::EmptyPortfolio)
        );
        assert_eq!(
            trade_size(qty(dec!(11)), price(dec!(10)), eur(dec!(100))),
            Err(WeightError::TradeLargerThanPortfolio)
        );
        assert_eq!(
            trade_size(
                qty(dec!(1)),
                Price::new(dec!(10), Currency::Usd).unwrap(),
                eur(dec!(100))
            ),
            Err(WeightError::CurrencyMismatch)
        );
    }

    #[test]
    fn sell_fraction_of_a_line() {
        assert_eq!(
            sell_fraction(qty(dec!(5)), qty(dec!(10)))
                .unwrap()
                .as_percent(),
            dec!(50)
        );
        assert_eq!(
            sell_fraction(qty(dec!(10)), qty(dec!(10))).unwrap(),
            LineFraction::FULL
        );
        assert_eq!(
            sell_fraction(qty(dec!(0.25)), qty(dec!(1.5)))
                .unwrap()
                .as_percent(),
            dec!(16.6666666667)
        );
        assert_eq!(
            sell_fraction(qty(dec!(1)), qty(dec!(0))),
            Err(WeightError::EmptyLine)
        );
        assert_eq!(
            sell_fraction(qty(dec!(11)), qty(dec!(10))),
            Err(WeightError::SoldMoreThanHeld)
        );
    }
}
