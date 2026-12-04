//! Rounding for display only.
//!
//! The maths in [`crate::weights`] and [`crate::sizing`] works at full precision. These helpers
//! produce the short numbers people read (`33.3 %`, `1 234.57 €`) and their output must never
//! feed back into a calculation: keeping them in their own module makes that boundary visible.
//! Locale formatting (`1 234,57 €`) is the frontend's job (ADR-0008).

use rust_decimal::{Decimal, RoundingStrategy};

use crate::apportion::apportion;
use crate::money::Amount;
use crate::weights::{WEIGHT_SCALE, Weight};

/// Rounds a set of weights to `decimal_places` so the displayed values still add up.
///
/// Rounding each weight on its own can show 33.3 + 33.3 + 33.3 = 99.9 %. Instead the leftover
/// units go to the largest remainders (Hamilton's method): a full portfolio's weights always
/// display as exactly 100. More generally the output sums to the rounded sum of the inputs.
/// `decimal_places` above [`WEIGHT_SCALE`] is treated as [`WEIGHT_SCALE`].
pub fn weights_for_display(weights: &[Weight], decimal_places: u32) -> Vec<Decimal> {
    let decimal_places = decimal_places.min(WEIGHT_SCALE);
    let raw: Vec<Decimal> = weights.iter().map(Weight::as_percent).collect();
    let target = raw
        .iter()
        .fold(Decimal::ZERO, |acc, weight| acc + *weight)
        .round_dp_with_strategy(decimal_places, RoundingStrategy::MidpointAwayFromZero);
    // Weights are at most 100 each and the target is a multiple of the display unit at least
    // as large as the truncated sum, so apportionment cannot fail; the fallback only keeps this
    // function total.
    apportion(&raw, target, decimal_places).unwrap_or_else(|| {
        weights
            .iter()
            .map(|weight| percent(*weight, decimal_places))
            .collect()
    })
}

/// Rounds one weight to `decimal_places`, half away from zero (12.25 → 12.3).
pub fn percent(weight: Weight, decimal_places: u32) -> Decimal {
    weight
        .as_percent()
        .round_dp_with_strategy(decimal_places, RoundingStrategy::MidpointAwayFromZero)
}

/// Rounds an amount to its currency's minor unit, half away from zero (0.125 € → 0.13 €).
///
/// The owner's own screens only: amounts are never shown to anyone else.
pub fn amount(amount: Amount) -> Decimal {
    amount.value().round_dp_with_strategy(
        amount.currency().minor_units(),
        RoundingStrategy::MidpointAwayFromZero,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Currency;
    use rust_decimal_macros::dec;

    fn weights(percents: &[Decimal]) -> Vec<Weight> {
        percents
            .iter()
            .map(|p| Weight::from_percent(*p).unwrap())
            .collect()
    }

    #[test]
    fn thirds_display_as_one_hundred() {
        let w = weights(&[
            dec!(33.3333333334),
            dec!(33.3333333333),
            dec!(33.3333333333),
        ]);
        assert_eq!(
            weights_for_display(&w, 1),
            vec![dec!(33.4), dec!(33.3), dec!(33.3)]
        );
        assert_eq!(
            weights_for_display(&w, 0),
            vec![dec!(34), dec!(33), dec!(33)]
        );
    }

    #[test]
    fn naive_rounding_would_miss_one_hundred() {
        // Rounded one by one: 16.7 × 6 = 100.2. Apportioned: exactly 100.
        let sixth = dec!(16.6666666667);
        let w = weights(&[
            sixth,
            sixth,
            sixth,
            sixth,
            dec!(16.6666666666),
            dec!(16.6666666666),
        ]);
        let shown = weights_for_display(&w, 1);
        assert_eq!(shown.iter().sum::<Decimal>(), dec!(100));
        assert!(shown.iter().all(|s| *s == dec!(16.7) || *s == dec!(16.6)));
    }

    #[test]
    fn scale_is_capped() {
        let w = weights(&[dec!(12.3456789012), dec!(87.6543210988)]);
        assert_eq!(
            weights_for_display(&w, 20),
            vec![dec!(12.3456789012), dec!(87.6543210988)]
        );
    }

    #[test]
    fn empty_set() {
        assert_eq!(weights_for_display(&[], 1), Vec::<Decimal>::new());
    }

    #[test]
    fn single_values() {
        let w = Weight::from_percent(dec!(12.25)).unwrap();
        assert_eq!(percent(w, 1), dec!(12.3));
        assert_eq!(percent(w, 0), dec!(12));
        let a = Amount::new(dec!(1234.565), Currency::Eur).unwrap();
        assert_eq!(amount(a), dec!(1234.57));
        let a = Amount::new(dec!(149.9999175), Currency::Eur).unwrap();
        assert_eq!(amount(a), dec!(150.00));
    }
}
