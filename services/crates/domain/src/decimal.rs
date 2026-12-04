//! Strict parsing of decimal strings coming from outside the domain.
//!
//! `Decimal::from_str` is lenient (it accepts signs, underscores, exponents…). Inputs that cross
//! a trust boundary (API payloads, AI-extracted lines) must instead match one plain shape, so a
//! malformed value is rejected rather than silently reinterpreted.

use rust_decimal::Decimal;

/// Parses `digits[.digits]` with bounded integer and fraction lengths.
///
/// Rejects signs, exponents, separators, whitespace, a leading or trailing `.` and anything
/// longer than the given bounds. Returns `None` for any malformed input.
pub(crate) fn parse_plain(
    input: &str,
    max_int_digits: usize,
    max_frac_digits: usize,
) -> Option<Decimal> {
    let (int_part, frac_part) = match input.split_once('.') {
        Some((int_part, frac_part)) => (int_part, Some(frac_part)),
        None => (input, None),
    };

    let all_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !all_digits(int_part) || int_part.len() > max_int_digits {
        return None;
    }
    if let Some(frac) = frac_part
        && (!all_digits(frac) || frac.len() > max_frac_digits)
    {
        return None;
    }

    Decimal::from_str_exact(input).ok()
}

#[cfg(test)]
mod tests {
    use super::parse_plain;
    use rust_decimal_macros::dec;

    #[test]
    fn accepts_plain_decimals() {
        assert_eq!(parse_plain("0", 3, 2), Some(dec!(0)));
        assert_eq!(parse_plain("12.5", 3, 2), Some(dec!(12.5)));
        assert_eq!(parse_plain("007", 3, 2), Some(dec!(7)));
        assert_eq!(parse_plain("999.99", 3, 2), Some(dec!(999.99)));
    }

    #[test]
    fn rejects_everything_else() {
        for bad in [
            "", ".", ".5", "5.", "+5", "-5", "1e3", "1E3", "1_000", "1,5", "1 000", " 5", "5 ",
            "1.2.3", "0x10", "NaN", "inf", "1000", "1.234", "٣",
        ] {
            assert_eq!(parse_plain(bad, 3, 2), None, "{bad:?} should be rejected");
        }
    }
}
