//! Numbers as the author reads them (feature 024): one formatter for echoes, messages, the
//! Properties panel and text substitution, so the same value is always written the same way.

/// `value` with at most `places` decimals, trailing zeros and a trailing point removed. Never
/// empty, and never `-0`: zero is `0`.
pub fn decimal(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text.is_empty() || text == "-0" {
        "0".to_string()
    } else {
        text.to_string()
    }
}

/// Milliseconds as seconds, with at most three decimals: `1000` is `1`, `1250` is `1.25`.
pub fn seconds(ms: f64) -> String {
    decimal(ms / 1000.0, 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_zeros_and_the_point() {
        assert_eq!(decimal(1.0, 3), "1");
        assert_eq!(decimal(1.25, 3), "1.25");
        assert_eq!(decimal(1.2345678, 4), "1.2346");
        assert_eq!(decimal(10.0, 2), "10");
        assert_eq!(decimal(100.0, 0), "100");
    }

    #[test]
    fn zero_is_never_empty_or_negative() {
        assert_eq!(decimal(0.0, 3), "0");
        assert_eq!(decimal(-0.0, 3), "0");
        assert_eq!(decimal(-0.00001, 4), "0");
        assert_eq!(seconds(0.0), "0");
    }

    #[test]
    fn negative_values_keep_their_sign() {
        assert_eq!(decimal(-2.5, 2), "-2.5");
        assert_eq!(seconds(-250.0), "-0.25");
    }
}
