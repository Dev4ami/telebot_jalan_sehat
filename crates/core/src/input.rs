//! Bulk ticket-number input parsing.
//!
//! Entering 100+ cards one by one is painful, so this turns a free-form blob
//! into a clean list of raw number strings. It is pure (no I/O) and shared by
//! every front-end (web, bot, PWA) so paste behavior is identical everywhere.
//!
//! Rules:
//!   * Tokens are separated by any whitespace, newline, comma, or semicolon.
//!   * A token of the form `<digits>-<digits>` is an inclusive **range** and
//!     expands to every number between, preserving zero-padding width taken
//!     from the wider endpoint (`"001-005"` -> `001,002,003,004,005`).
//!   * Any other token (including prefixed ones like `A-001`, or a plain
//!     `0473`) passes through verbatim as a single number.
//!   * Duplicates are NOT removed here — the repo layer enforces uniqueness
//!     and reports which number collided.
//!
//! Ranges are capped by [`MAX_RANGE`] to guard against a typo like
//! `1-1000000` blowing up memory.

/// Maximum count a single range token may expand to.
pub const MAX_RANGE: usize = 100_000;

/// Error from [`parse_batch`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// A range's end was smaller than its start (e.g. `060-001`).
    DescendingRange { start: String, end: String },
    /// A range would expand to more than [`MAX_RANGE`] numbers.
    RangeTooLarge { start: String, end: String, count: usize },
}

impl core::fmt::Display for ParseError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ParseError::DescendingRange { start, end } => {
                write!(f, "range {start}-{end} is descending")
            }
            ParseError::RangeTooLarge { start, end, count } => {
                write!(f, "range {start}-{end} expands to {count} (max {MAX_RANGE})")
            }
        }
    }
}

impl std::error::Error for ParseError {}

/// Parse a free-form blob into a list of raw ticket-number strings.
///
/// # Examples
/// ```
/// use jalan_sehat_core::input::parse_batch;
/// assert_eq!(parse_batch("001-003, 0473\nA-9").unwrap(),
///            vec!["001", "002", "003", "0473", "A-9"]);
/// ```
pub fn parse_batch(blob: &str) -> Result<Vec<String>, ParseError> {
    let mut out = Vec::new();
    for token in blob.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        match parse_range(token) {
            Some((start, end)) => expand_range(start, end, &mut out)?,
            None => out.push(token.to_string()),
        }
    }
    Ok(out)
}

/// If `token` is `<digits>-<digits>`, return the two endpoint strings.
fn parse_range(token: &str) -> Option<(&str, &str)> {
    let (a, b) = token.split_once('-')?;
    if !a.is_empty()
        && !b.is_empty()
        && a.bytes().all(|c| c.is_ascii_digit())
        && b.bytes().all(|c| c.is_ascii_digit())
    {
        Some((a, b))
    } else {
        None
    }
}

fn expand_range(start: &str, end: &str, out: &mut Vec<String>) -> Result<(), ParseError> {
    // Endpoints can be long; parse as u64 and reject absurd ranges early.
    let s: u64 = start.parse().map_err(|_| ParseError::RangeTooLarge {
        start: start.into(),
        end: end.into(),
        count: usize::MAX,
    })?;
    let e: u64 = end.parse().map_err(|_| ParseError::RangeTooLarge {
        start: start.into(),
        end: end.into(),
        count: usize::MAX,
    })?;
    if e < s {
        return Err(ParseError::DescendingRange {
            start: start.into(),
            end: end.into(),
        });
    }
    let count = (e - s + 1) as usize;
    if count > MAX_RANGE {
        return Err(ParseError::RangeTooLarge {
            start: start.into(),
            end: end.into(),
            count,
        });
    }
    // Zero-pad to the wider endpoint's width so "001-010" keeps 3 digits.
    let width = start.len().max(end.len());
    for n in s..=e {
        out.push(format!("{n:0width$}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separators() {
        assert_eq!(
            parse_batch("1 2,3;4\n5").unwrap(),
            vec!["1", "2", "3", "4", "5"]
        );
    }

    #[test]
    fn range_pads() {
        assert_eq!(
            parse_batch("008-012").unwrap(),
            vec!["008", "009", "010", "011", "012"]
        );
    }

    #[test]
    fn prefixed_is_literal() {
        // "A-001" has a non-digit side, so it is one literal token.
        assert_eq!(parse_batch("A-001").unwrap(), vec!["A-001"]);
    }

    #[test]
    fn mixed() {
        assert_eq!(
            parse_batch("001-003, 0473\nA-9").unwrap(),
            vec!["001", "002", "003", "0473", "A-9"]
        );
    }

    #[test]
    fn descending_errors() {
        assert!(matches!(
            parse_batch("010-001"),
            Err(ParseError::DescendingRange { .. })
        ));
    }

    #[test]
    fn too_large_errors() {
        assert!(matches!(
            parse_batch("1-200000"),
            Err(ParseError::RangeTooLarge { .. })
        ));
    }
}
