//! Property-based tests for the invariants the product relies on: weights always sum to 100 %,
//! a suggested order never exceeds the budget, and identifiers and codes round-trip.

// Helpers outside `#[test]` functions build known-valid fixtures; a panic there is a test bug.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;

use pfl_domain::display::weights_for_display;
use pfl_domain::{
    Amount, Currency, FRACTIONAL_SHARE_SCALE, Holding, Isin, IsinError, LineFraction, Price,
    Quantity, WEIGHT_SCALE, Weight, WeightError, portfolio_weights, suggest_buy, suggest_sell,
};
use proptest::prelude::*;
use rust_decimal::Decimal;

/// A distinct, valid ISIN for each index.
fn isin_for(index: usize) -> Isin {
    let body = format!("FR{index:09}");
    let check = Isin::compute_check_digit(&body).unwrap();
    Isin::parse(&format!("{body}{check}")).unwrap()
}

/// Non-negative decimals with up to `max_scale` places.
fn decimal(max_mantissa: i64, max_scale: u32) -> impl Strategy<Value = Decimal> {
    (0..=max_mantissa, 0..=max_scale).prop_map(|(mantissa, scale)| Decimal::new(mantissa, scale))
}

fn positive_decimal(max_mantissa: i64, max_scale: u32) -> impl Strategy<Value = Decimal> {
    (1..=max_mantissa, 0..=max_scale).prop_map(|(mantissa, scale)| Decimal::new(mantissa, scale))
}

fn weight() -> impl Strategy<Value = Weight> {
    (0..=100 * 10_i64.pow(WEIGHT_SCALE))
        .prop_map(|units| Weight::from_percent(Decimal::new(units, WEIGHT_SCALE)).unwrap())
}

fn line_fraction() -> impl Strategy<Value = LineFraction> {
    (0..=100 * 10_i64.pow(WEIGHT_SCALE))
        .prop_map(|units| LineFraction::from_percent(Decimal::new(units, WEIGHT_SCALE)).unwrap())
}

/// A portfolio: (quantity, price) per line, plus cash, all in EUR.
fn portfolio() -> impl Strategy<Value = (Vec<(Decimal, Decimal)>, Decimal)> {
    (
        prop::collection::vec(
            (decimal(10_000_000_000, 6), positive_decimal(100_000_000, 4)),
            0..25,
        ),
        decimal(10_000_000_000, 2),
    )
}

fn build(lines: &[(Decimal, Decimal)]) -> (Vec<Holding>, BTreeMap<Isin, Price>) {
    let mut holdings = Vec::new();
    let mut prices = BTreeMap::new();
    for (index, (quantity, price)) in lines.iter().enumerate() {
        let isin = isin_for(index);
        holdings.push(Holding {
            isin: isin.clone(),
            quantity: Quantity::new(*quantity).unwrap(),
        });
        prices.insert(isin, Price::new(*price, Currency::Eur).unwrap());
    }
    (holdings, prices)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn weights_sum_to_exactly_one_hundred((lines, cash) in portfolio()) {
        let (holdings, prices) = build(&lines);
        let cash = Amount::new(cash, Currency::Eur).unwrap();
        let total: Decimal = lines.iter().map(|(q, p)| q * p).sum::<Decimal>() + cash.value();

        match portfolio_weights(&holdings, &prices, cash) {
            Err(WeightError::EmptyPortfolio) => prop_assert!(total.is_zero()),
            Err(other) => return Err(TestCaseError::fail(format!("unexpected error: {other}"))),
            Ok(weights) => {
                let all: Vec<Weight> = weights
                    .positions
                    .iter()
                    .map(|p| p.weight)
                    .chain([weights.cash])
                    .collect();
                let sum: Decimal = all.iter().map(Weight::as_percent).sum();
                prop_assert_eq!(sum, Decimal::ONE_HUNDRED);

                // Each weight is within one unit of the true share (plus the 28-digit rounding
                // of the reference division itself).
                let tolerance = Decimal::new(1, WEIGHT_SCALE) + Decimal::new(1, 20);
                let values = lines.iter().map(|(q, p)| q * p).chain([cash.value()]);
                for (weight, value) in all.iter().zip(values) {
                    prop_assert!(weight.as_percent() >= Decimal::ZERO);
                    prop_assert!(weight.as_percent() <= Decimal::ONE_HUNDRED);
                    let exact = value * Decimal::ONE_HUNDRED / total;
                    prop_assert!((weight.as_percent() - exact).abs() <= tolerance);
                }

                // Displayed weights still add up at any precision.
                for decimal_places in 0..=2 {
                    let shown = weights_for_display(&all, decimal_places);
                    prop_assert_eq!(shown.iter().sum::<Decimal>(), Decimal::ONE_HUNDRED);
                }
            }
        }
    }

    #[test]
    fn buy_never_exceeds_the_budget(
        trade_weight in weight(),
        budget in decimal(10_000_000_000, 2),
        price in positive_decimal(100_000_000, 4),
    ) {
        let budget = Amount::new(budget, Currency::Eur).unwrap();
        let price = Price::new(price, Currency::Eur).unwrap();
        let s = suggest_buy(trade_weight, budget, price).unwrap();

        let target = s.target_amount.value();
        prop_assert!(target <= budget.value());
        prop_assert!(target >= Decimal::ZERO);
        prop_assert!(s.whole_shares_cost.value() <= target);
        prop_assert!(s.fractional_shares_cost.value() <= target);
        prop_assert_eq!(s.whole_shares_cost.value(), s.whole_shares.value() * price.value());
        prop_assert_eq!(
            s.fractional_shares_cost.value(),
            s.fractional_shares.value() * price.value()
        );

        // Maximal: one more share (or step) would not fit.
        prop_assert_eq!(s.whole_shares.value().fract(), Decimal::ZERO);
        prop_assert!((s.whole_shares.value() + Decimal::ONE) * price.value() > target);
        let step = Decimal::new(1, FRACTIONAL_SHARE_SCALE);
        prop_assert!(s.fractional_shares.value().scale() <= FRACTIONAL_SHARE_SCALE);
        prop_assert!((s.fractional_shares.value() + step) * price.value() > target);
        prop_assert!(s.fractional_shares.value() >= s.whole_shares.value());
    }

    #[test]
    fn sell_never_exceeds_the_holding(
        fraction in line_fraction(),
        holding in decimal(10_000_000_000, 6),
    ) {
        let holding = Quantity::new(holding).unwrap();
        let shares = suggest_sell(fraction).shares_to_sell(holding).unwrap();
        prop_assert!(shares.fractional <= holding);
        prop_assert!(shares.whole <= shares.fractional);
        prop_assert_eq!(shares.whole.value().fract(), Decimal::ZERO);
        prop_assert!(shares.fractional.value().scale() <= FRACTIONAL_SHARE_SCALE);
    }

    #[test]
    fn isin_check_digit_round_trip(body in "[A-Z]{2}[A-Z0-9]{9}", other in 0..=9_u8) {
        let check = Isin::compute_check_digit(&body).unwrap();
        let valid = format!("{body}{check}");
        let isin = Isin::parse(&valid).unwrap();
        prop_assert_eq!(isin.as_str(), valid.as_str());
        prop_assert_eq!(isin.to_string().parse::<Isin>().unwrap(), isin);
        if other != check {
            prop_assert_eq!(Isin::parse(&format!("{body}{other}")), Err(IsinError::Checksum));
        }
    }

    #[test]
    fn currency_round_trip(index in 0..Currency::ALL.len()) {
        let currency = Currency::ALL[index];
        prop_assert_eq!(currency.code().parse::<Currency>().unwrap(), currency);
        let json = serde_json::to_string(&currency).unwrap();
        prop_assert_eq!(serde_json::from_str::<Currency>(&json).unwrap(), currency);
    }

    #[test]
    fn weight_serde_round_trip(weight in weight()) {
        let json = serde_json::to_string(&weight).unwrap();
        prop_assert!(json.starts_with('"'), "decimals travel as strings: {}", json);
        prop_assert_eq!(serde_json::from_str::<Weight>(&json).unwrap(), weight);
        prop_assert_eq!(weight.as_percent().to_string().parse::<Weight>().unwrap(), weight);
    }
}
