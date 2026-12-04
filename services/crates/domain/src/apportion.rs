//! Largest-remainder (Hamilton) apportionment.
//!
//! Rounding each share of a whole independently can make the shares sum to 99.9 or 100.1. This
//! module truncates every share at a fixed scale, then hands the leftover units to the shares
//! with the largest remainders, so the result always sums to the target exactly. The same
//! routine serves the internal weights and the display rounding.

use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

/// Splits `target` into shares that approximate `raw`, each a multiple of `10^-scale`, summing
/// to exactly `target`.
///
/// `raw` must be non-negative and `target` a multiple of `10^-scale` close to `raw`'s sum (the
/// residual is distributed one unit per share, cycling if ever needed). Ties are broken by
/// position, so the output is deterministic. Returns `None` on arithmetic overflow, a scale
/// above 28, an empty input with a non-zero target, or a residual that can't be absorbed without
/// a negative share.
pub(crate) fn apportion(raw: &[Decimal], target: Decimal, scale: u32) -> Option<Vec<Decimal>> {
    if raw.is_empty() {
        return target.is_zero().then(Vec::new);
    }

    let unit = Decimal::try_new(1, scale).ok()?;
    let mut shares: Vec<Decimal> = raw.iter().map(|r| r.trunc_with_scale(scale)).collect();
    let remainders: Vec<Decimal> = raw.iter().zip(&shares).map(|(r, s)| *r - *s).collect();

    let truncated_sum = shares
        .iter()
        .try_fold(Decimal::ZERO, |acc, s| acc.checked_add(*s))?;
    let residual = target.checked_sub(truncated_sum)?;
    let residual_units = residual.checked_div(unit)?;
    if residual_units.fract() != Decimal::ZERO {
        return None;
    }
    let residual_units = residual_units.to_i64()?;

    // Largest remainder first; equal remainders keep their input order.
    let mut order: Vec<usize> = (0..raw.len()).collect();
    order.sort_by(|&a, &b| remainders[b].cmp(&remainders[a]).then(a.cmp(&b)));

    if residual_units > 0 {
        for &index in order
            .iter()
            .cycle()
            .take(residual_units.unsigned_abs().try_into().ok()?)
        {
            shares[index] = shares[index].checked_add(unit)?;
        }
    } else if residual_units < 0 {
        // Only reachable when a 28-digit division rounded up: take units back from the
        // smallest remainders, never pushing a share below zero.
        let mut to_remove = residual_units.unsigned_abs();
        while to_remove > 0 {
            let mut removed_this_pass = false;
            for &index in order.iter().rev() {
                if to_remove == 0 {
                    break;
                }
                if shares[index] >= unit {
                    shares[index] -= unit;
                    to_remove -= 1;
                    removed_this_pass = true;
                }
            }
            if !removed_this_pass {
                return None;
            }
        }
    }

    Some(shares)
}

#[cfg(test)]
mod tests {
    use super::apportion;
    use rust_decimal_macros::dec;

    #[test]
    fn thirds_sum_to_the_target() {
        let third = dec!(100) / dec!(3);
        let shares = apportion(&[third, third, third], dec!(100), 1).unwrap();
        assert_eq!(shares, vec![dec!(33.4), dec!(33.3), dec!(33.3)]);
        assert_eq!(shares.iter().sum::<rust_decimal::Decimal>(), dec!(100));
    }

    #[test]
    fn largest_remainder_wins_the_leftover_unit() {
        // 12.34 + 45.67 + 41.99 = 100; at one decimal: 12.3 + 45.6 + 41.9 = 99.8, two units left.
        let shares = apportion(&[dec!(12.34), dec!(45.67), dec!(41.99)], dec!(100), 1).unwrap();
        assert_eq!(shares, vec![dec!(12.3), dec!(45.7), dec!(42.0)]);
    }

    #[test]
    fn exact_inputs_are_untouched() {
        let shares = apportion(&[dec!(25), dec!(75)], dec!(100), 2).unwrap();
        assert_eq!(shares, vec![dec!(25), dec!(75)]);
    }

    #[test]
    fn negative_residual_is_taken_from_the_smallest_remainders() {
        // Inputs summing slightly above the target, as a rounded-up division could produce.
        let shares = apportion(&[dec!(50.0), dec!(50.1)], dec!(100), 1).unwrap();
        assert_eq!(shares, vec![dec!(50.0), dec!(50.0)]);
    }

    #[test]
    fn empty_input() {
        assert_eq!(apportion(&[], dec!(0), 2), Some(vec![]));
        assert_eq!(apportion(&[], dec!(100), 2), None);
    }

    #[test]
    fn target_finer_than_scale_is_rejected() {
        assert_eq!(apportion(&[dec!(100)], dec!(100.05), 1), None);
    }

    #[test]
    fn unrepresentable_scale_is_rejected_not_a_panic() {
        assert_eq!(apportion(&[dec!(100)], dec!(100), 29), None);
    }

    #[test]
    fn ties_go_to_the_earlier_share() {
        // Four equal quarters of 1 at whole units: one unit, handed out by position.
        let quarter = dec!(0.25);
        let shares = apportion(&[quarter, quarter, quarter, quarter], dec!(1), 0).unwrap();
        assert_eq!(shares, vec![dec!(1), dec!(0), dec!(0), dec!(0)]);
    }

    #[test]
    fn zero_shares_never_receive_a_leftover_unit() {
        let shares =
            apportion(&[dec!(0), dec!(50.05), dec!(0), dec!(49.95)], dec!(100), 1).unwrap();
        assert_eq!(shares, vec![dec!(0), dec!(50.1), dec!(0), dec!(49.9)]);
    }
}
