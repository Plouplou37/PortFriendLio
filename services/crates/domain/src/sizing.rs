//! Suggested orders for followers (PRODUCT §9).
//!
//! The maths only ever combines a trade's *weight* (shareable) with the follower's *own* budget
//! or holding: the leader's amounts are never involved.
//!
//! - **Buy**: the trade's weight × the follow budget gives a target amount, floored to the
//!   currency's minor unit, then the largest number of whole shares (and, for brokers that sell
//!   fractions, of fractional shares) whose cost stays within it. A suggestion never exceeds the
//!   budget.
//! - **Sell**: the same fraction of the follower's line as the leader sold of theirs.
//!
//! The app never places the order: the follower does, at their own broker.

use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

use crate::money::{Amount, Price, Quantity};
use crate::weights::{LineFraction, Weight};

/// Decimal places of a fractional-share suggestion (a millionth of a share, finer than what
/// brokers offering fractional shares accept).
pub const FRACTIONAL_SHARE_SCALE: u32 = 6;

/// Why a suggestion can't be computed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SizingError {
    /// The price is not in the budget's currency: convert it upstream first.
    #[error("the price and the budget must be in the same currency")]
    CurrencyMismatch,
    /// A value exceeded what an exact decimal can hold.
    #[error("arithmetic overflow")]
    Overflow,
}

/// A suggested buy, sized to the follower's budget. Sensitive (amounts and quantities).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuySuggestion {
    /// Weight × budget, floored to the currency's minor unit. Never above the budget.
    pub target_amount: Amount,
    /// The most whole shares whose cost fits in `target_amount`.
    pub whole_shares: Quantity,
    /// Exact cost of `whole_shares` at the reference price (≤ `target_amount`).
    pub whole_shares_cost: Amount,
    /// The most shares at [`FRACTIONAL_SHARE_SCALE`] whose cost fits in `target_amount`.
    pub fractional_shares: Quantity,
    /// Exact cost of `fractional_shares` at the reference price (≤ `target_amount`).
    pub fractional_shares_cost: Amount,
}

/// Sizes a buy for a follower: `trade_weight` of `budget`, at the reference `price`.
///
/// `price` must be in the budget's currency (FX conversion happens upstream, ADR-0022).
pub fn suggest_buy(
    trade_weight: Weight,
    budget: Amount,
    price: Price,
) -> Result<BuySuggestion, SizingError> {
    let currency = budget.currency();
    if price.currency() != currency {
        return Err(SizingError::CurrencyMismatch);
    }

    // Weight ≤ 100 % and rounding toward zero keep the target within the budget.
    let target = budget
        .value()
        .checked_mul(trade_weight.as_percent())
        .and_then(|scaled| scaled.checked_div(Decimal::ONE_HUNDRED))
        .ok_or(SizingError::Overflow)?
        .round_dp_with_strategy(currency.minor_units(), RoundingStrategy::ToZero);

    let whole = max_shares_within(target, price.value(), 0)?;
    let fractional = max_shares_within(target, price.value(), FRACTIONAL_SHARE_SCALE)?;

    let amount = |value: Decimal| Amount::new(value, currency).map_err(|_| SizingError::Overflow);
    let quantity = |value: Decimal| Quantity::new(value).map_err(|_| SizingError::Overflow);
    Ok(BuySuggestion {
        target_amount: amount(target)?,
        whole_shares: quantity(whole)?,
        whole_shares_cost: amount(cost(whole, price.value())?)?,
        fractional_shares: quantity(fractional)?,
        fractional_shares_cost: amount(cost(fractional, price.value())?)?,
    })
}

fn cost(shares: Decimal, price: Decimal) -> Result<Decimal, SizingError> {
    shares.checked_mul(price).ok_or(SizingError::Overflow)
}

/// The largest multiple of `10^-scale` shares whose cost at `price` stays within `budget`.
///
/// Decimal division rounds at 28 significant digits, so the quotient may land one step off; the
/// result is then checked, and corrected, with multiplication.
fn max_shares_within(budget: Decimal, price: Decimal, scale: u32) -> Result<Decimal, SizingError> {
    let step = Decimal::new(1, scale);
    let mut shares = budget
        .checked_div(price)
        .ok_or(SizingError::Overflow)?
        .trunc_with_scale(scale);
    while shares > Decimal::ZERO && cost(shares, price)? > budget {
        shares = shares.checked_sub(step).ok_or(SizingError::Overflow)?;
    }
    loop {
        let next = shares.checked_add(step).ok_or(SizingError::Overflow)?;
        if cost(next, price)? > budget {
            break;
        }
        shares = next;
    }
    Ok(shares.normalize())
}

/// A suggested sell: the same fraction of the follower's line as the leader sold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SellSuggestion {
    /// Share of the line to sell.
    pub fraction: LineFraction,
}

/// How many of their own shares a follower would sell. Sensitive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SellShares {
    /// The fraction of the holding, rounded to [`FRACTIONAL_SHARE_SCALE`] and never above it.
    pub fractional: Quantity,
    /// `fractional` rounded down to whole shares.
    pub whole: Quantity,
}

/// Suggests selling the same fraction of the follower's line ("sold half his LVMH → sell half
/// of yours"). The app doesn't track followers' holdings in v1, so the fraction is the answer;
/// [`SellSuggestion::shares_to_sell`] turns it into shares when a holding is known.
pub const fn suggest_sell(fraction: LineFraction) -> SellSuggestion {
    SellSuggestion { fraction }
}

impl SellSuggestion {
    /// Applies the fraction to `holding`.
    ///
    /// The fraction itself was rounded at [`crate::WEIGHT_SCALE`] (a third is 33.3333333333 %),
    /// so the product is rounded to [`FRACTIONAL_SHARE_SCALE`] to absorb that error before
    /// flooring: selling a third of 3 shares gives 1 share, not 0. The result never exceeds the
    /// holding.
    pub fn shares_to_sell(&self, holding: Quantity) -> Result<SellShares, SizingError> {
        let fractional = holding
            .value()
            .checked_mul(self.fraction.as_fraction())
            .ok_or(SizingError::Overflow)?
            .round_dp_with_strategy(
                FRACTIONAL_SHARE_SCALE,
                RoundingStrategy::MidpointNearestEven,
            )
            .min(holding.value())
            .normalize();
        let whole = fractional.floor();
        Ok(SellShares {
            fractional: Quantity::new(fractional).map_err(|_| SizingError::Overflow)?,
            whole: Quantity::new(whole).map_err(|_| SizingError::Overflow)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Currency;
    use rust_decimal_macros::dec;

    fn eur(value: Decimal) -> Amount {
        Amount::new(value, Currency::Eur).unwrap()
    }

    fn price(value: Decimal) -> Price {
        Price::new(value, Currency::Eur).unwrap()
    }

    fn weight(percent: Decimal) -> Weight {
        Weight::from_percent(percent).unwrap()
    }

    fn fraction(percent: Decimal) -> LineFraction {
        LineFraction::from_percent(percent).unwrap()
    }

    fn qty(value: Decimal) -> Quantity {
        Quantity::new(value).unwrap()
    }

    #[test]
    fn the_architecture_example() {
        // ARCHITECTURE.md flow (c): 3.0 % × 5 000 € = 150 €, at 142.50 € → 1 share.
        let s = suggest_buy(weight(dec!(3.0)), eur(dec!(5000)), price(dec!(142.50))).unwrap();
        assert_eq!(s.target_amount.value(), dec!(150));
        assert_eq!(s.whole_shares.value(), dec!(1));
        assert_eq!(s.whole_shares_cost.value(), dec!(142.50));
        assert_eq!(s.fractional_shares.value(), dec!(1.052631));
        assert_eq!(s.fractional_shares_cost.value(), dec!(149.9999175));
        assert_eq!(s.target_amount.currency(), Currency::Eur);
    }

    #[test]
    fn target_is_floored_to_cents() {
        // 33.3333333333 % of 100 € = 33.33333333333 € → 33.33 €.
        let s = suggest_buy(weight(dec!(33.3333333333)), eur(dec!(100)), price(dec!(10))).unwrap();
        assert_eq!(s.target_amount.value(), dec!(33.33));
        assert_eq!(s.whole_shares.value(), dec!(3));
        assert_eq!(s.whole_shares_cost.value(), dec!(30));
        assert_eq!(s.fractional_shares.value(), dec!(3.333));
    }

    #[test]
    fn exact_fit_buys_the_share() {
        let s = suggest_buy(weight(dec!(10)), eur(dec!(1000)), price(dec!(50))).unwrap();
        assert_eq!(s.target_amount.value(), dec!(100));
        assert_eq!(s.whole_shares.value(), dec!(2));
        assert_eq!(s.whole_shares_cost.value(), dec!(100));
        assert_eq!(s.fractional_shares.value(), dec!(2));
    }

    #[test]
    fn budget_below_one_share() {
        let s = suggest_buy(weight(dec!(1)), eur(dec!(1000)), price(dec!(700))).unwrap();
        assert_eq!(s.target_amount.value(), dec!(10));
        assert!(s.whole_shares.is_zero());
        assert_eq!(s.whole_shares_cost.value(), dec!(0));
        assert_eq!(s.fractional_shares.value(), dec!(0.014285));
    }

    #[test]
    fn zero_weight_or_budget_suggests_nothing() {
        let s = suggest_buy(Weight::ZERO, eur(dec!(1000)), price(dec!(7))).unwrap();
        assert!(s.whole_shares.is_zero() && s.fractional_shares.is_zero());
        let s = suggest_buy(Weight::FULL, eur(dec!(0)), price(dec!(7))).unwrap();
        assert!(s.whole_shares.is_zero() && s.fractional_shares.is_zero());
    }

    #[test]
    fn full_weight_spends_at_most_the_budget() {
        let s = suggest_buy(Weight::FULL, eur(dec!(999.99)), price(dec!(0.3333))).unwrap();
        assert_eq!(s.target_amount.value(), dec!(999.99));
        assert_eq!(s.whole_shares.value(), dec!(3000));
        assert!(s.whole_shares_cost.value() <= dec!(999.99));
        assert!(s.fractional_shares_cost.value() <= dec!(999.99));
    }

    #[test]
    fn currency_must_match() {
        let usd = Price::new(dec!(10), Currency::Usd).unwrap();
        assert_eq!(
            suggest_buy(weight(dec!(5)), eur(dec!(1000)), usd),
            Err(SizingError::CurrencyMismatch)
        );
    }

    #[test]
    fn overflow_is_an_error() {
        assert_eq!(
            suggest_buy(Weight::FULL, eur(Decimal::MAX), price(dec!(0.0000001))),
            Err(SizingError::Overflow)
        );
    }

    #[test]
    fn sell_half() {
        let s = suggest_sell(fraction(dec!(50)));
        let shares = s.shares_to_sell(qty(dec!(7))).unwrap();
        assert_eq!(shares.fractional.value(), dec!(3.5));
        assert_eq!(shares.whole.value(), dec!(3));
    }

    #[test]
    fn sell_a_third_absorbs_fraction_rounding() {
        // A third rounds down to 33.3333333333 %; 3 × that is 0.999999999999 → 1 share.
        let s = suggest_sell(fraction(dec!(33.3333333333)));
        let shares = s.shares_to_sell(qty(dec!(3))).unwrap();
        assert_eq!(shares.whole.value(), dec!(1));
        assert_eq!(shares.fractional.value(), dec!(1));
        // Two thirds round up to 66.6666666667 %; still exactly 2 shares.
        let s = suggest_sell(fraction(dec!(66.6666666667)));
        assert_eq!(
            s.shares_to_sell(qty(dec!(3))).unwrap().whole.value(),
            dec!(2)
        );
    }

    #[test]
    fn sell_everything_or_nothing() {
        let all = suggest_sell(LineFraction::FULL)
            .shares_to_sell(qty(dec!(12.5)))
            .unwrap();
        assert_eq!(all.fractional.value(), dec!(12.5));
        assert_eq!(all.whole.value(), dec!(12));
        let none = suggest_sell(LineFraction::ZERO)
            .shares_to_sell(qty(dec!(12.5)))
            .unwrap();
        assert!(none.fractional.is_zero() && none.whole.is_zero());
        let empty = suggest_sell(fraction(dec!(50)))
            .shares_to_sell(Quantity::ZERO)
            .unwrap();
        assert!(empty.whole.is_zero());
    }

    #[test]
    fn suggestions_debug_is_redacted() {
        let s = suggest_buy(weight(dec!(3)), eur(dec!(5000)), price(dec!(142.5))).unwrap();
        let debug = format!("{s:?}");
        assert!(!debug.contains("150"));
        assert!(!debug.contains("142"));
        assert!(debug.contains("[REDACTED]"));
    }
}
