//! Ticket-number normalization.
//!
//! The single most important correctness concern for lookup: when the
//! committee announces a winning number, what you type must match what you
//! stored — despite leading zeros, spaces, or letter case.
//!
//! We keep the number in two forms:
//!   - `raw`  : exactly as entered, for display ("A-047", "0473")
//!   - `norm` : canonical form used for equality, produced by [`normalize`]
//!
//! The normalization rules here are deliberately conservative and will be
//! finalized once real cards are in hand (the format — plain sequential,
//! random, or prefixed — is not yet known). Everything downstream compares
//! `norm` values only, so tightening these rules later is a one-place change.

/// Canonicalize a ticket number for comparison.
///
/// Current rules:
///   1. trim surrounding whitespace
///   2. uppercase (so `a-1` == `A-1`)
///   3. drop internal ASCII whitespace (so `12 34` == `1234`)
///   4. within each maximal run of ASCII digits, strip leading zeros
///      (so `0473` == `473`, and `A-007` == `A-7`)
///
/// Non-digit, non-space characters (like `-`) are preserved, so a prefixed
/// scheme such as `MERAH-023` still normalizes sensibly to `MERAH-23`.
///
/// # Examples
/// ```
/// use jalan_sehat_core::number::normalize;
/// assert_eq!(normalize(" 0473 "), "473");
/// assert_eq!(normalize("a-007"), "A-7");
/// assert_eq!(normalize("12 34"), "1234");
/// ```
pub fn normalize(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut digit_run = String::new();

    // Flush an accumulated digit run with leading zeros removed.
    fn flush(out: &mut String, run: &mut String) {
        if run.is_empty() {
            return;
        }
        let trimmed = run.trim_start_matches('0');
        if trimmed.is_empty() {
            // The run was all zeros — collapse to a single "0".
            out.push('0');
        } else {
            out.push_str(trimmed);
        }
        run.clear();
    }

    for ch in raw.trim().chars() {
        if ch.is_ascii_whitespace() {
            // Internal whitespace is a separator we drop, but it still ends a
            // digit run so "01 02" -> "1" then "2" -> "12".
            flush(&mut out, &mut digit_run);
        } else if ch.is_ascii_digit() {
            digit_run.push(ch);
        } else {
            flush(&mut out, &mut digit_run);
            out.extend(ch.to_uppercase());
        }
    }
    flush(&mut out, &mut digit_run);
    out
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn leading_zeros_dropped() {
        assert_eq!(normalize("0473"), "473");
        assert_eq!(normalize("000"), "0");
        assert_eq!(normalize("007"), "7");
    }

    #[test]
    fn case_and_space() {
        assert_eq!(normalize("  a-1 "), "A-1");
        assert_eq!(normalize("12 34"), "1234");
    }

    #[test]
    fn prefixed_scheme() {
        assert_eq!(normalize("MERAH-023"), "MERAH-23");
        assert_eq!(normalize("merah-023"), "MERAH-23");
    }

    #[test]
    fn equivalences() {
        assert_eq!(normalize("0473"), normalize("473"));
        assert_eq!(normalize("A-007"), normalize("a-7"));
    }
}
