//! The plasma's three sine tables in analytic form (spec §4), and the parser
//! for the original's `.INC` fragments.
//!
//! Adapted from the port's `bins/secondreality/src/parts/plzpart/tables.rs`
//! (`parse_inc`); the analytic forms are the spec's. They are continuous in
//! `a` with period 4096, and truncating them toward zero reproduces the
//! shipped `PSINI.INC`, `LSINI4.INC` and `LSINI16.INC` but for a handful of
//! entries.

use std::f64::consts::TAU;

/// The tables' period, in table entries.
pub const PERIOD: f64 = 4096.0;

fn theta(a: f64) -> f64 {
    TAU * a / PERIOD
}

/// `psini(a) = 55 sin θ + 5 sin 6θ + 4 sin 21θ + 64`.
pub fn psini(a: f64) -> f64 {
    let t = theta(a);
    55.0 * t.sin() + 5.0 * (6.0 * t).sin() + 4.0 * (21.0 * t).sin() + 64.0
}

/// `lsini4(a) = (55 sin θ + 8 sin 5θ + 2 sin 15θ + 64) · 8`.
pub fn lsini4(a: f64) -> f64 {
    let t = theta(a);
    (55.0 * t.sin() + 8.0 * (5.0 * t).sin() + 2.0 * (15.0 * t).sin() + 64.0) * 8.0
}

/// `lsini16(a) = (55 sin θ + 5 sin 4θ + 3 sin 17θ + 64) · 16`.
pub fn lsini16(a: f64) -> f64 {
    let t = theta(a);
    (55.0 * t.sin() + 5.0 * (4.0 * t).sin() + 3.0 * (17.0 * t).sin() + 64.0) * 16.0
}

/// Parse one of the original's `.INC` fragments: the decimal values of its
/// `db`/`dw` lines, in file order. `;` starts a comment, and `PTAU.INC` has no
/// keyword at all (its values sit between braces). From the port's
/// `tables.rs` `parse_inc`.
pub(crate) fn parse_inc(text: &str) -> Result<Vec<i32>, String> {
    let mut values = Vec::new();
    let mut saw_keyword = false;
    for (line_number, raw) in text.lines().enumerate() {
        let trimmed = raw.split(';').next().unwrap_or("").trim();
        if trimmed.is_empty() {
            continue;
        }
        let starts = trimmed.starts_with("db") || trimmed.starts_with("dw");
        if starts {
            saw_keyword = true;
        } else if saw_keyword {
            continue;
        }
        let body = if starts { &trimmed[2..] } else { trimmed };
        for token in body.split(|c: char| c == ',' || c == '{' || c == '}' || c.is_whitespace()) {
            if token.is_empty() {
                continue;
            }
            let value = token
                .parse::<i32>()
                .map_err(|_| format!("line {}: {token:?} is not a number", line_number + 1))?;
            values.push(value);
        }
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PSINI_INC: &str = include_str!("../../../assets/PLZPART/PSINI.INC");
    const LSINI4_INC: &str = include_str!("../../../assets/PLZPART/LSINI4.INC");
    const LSINI16_INC: &str = include_str!("../../../assets/PLZPART/LSINI16.INC");

    fn mismatches(text: &str, len: usize, f: fn(f64) -> f64) -> usize {
        let table = parse_inc(text).unwrap();
        assert_eq!(table.len(), len);
        table
            .iter()
            .enumerate()
            .filter(|&(a, &v)| f(a as f64) as i64 != v as i64)
            .count()
    }

    #[test]
    fn analytic_tables_match_the_shipped_inc_files_when_truncated() {
        assert_eq!(mismatches(PSINI_INC, 16_384, psini), 3);
        assert_eq!(mismatches(LSINI4_INC, 8_192, lsini4), 2);
        assert_eq!(mismatches(LSINI16_INC, 8_192, lsini16), 2);
    }

    #[test]
    fn the_tables_have_period_4096_and_are_continuous() {
        for a in [0.0, 17.25, 1000.5, 4095.9] {
            for f in [psini, lsini4, lsini16] {
                assert!((f(a) - f(a + PERIOD)).abs() < 1e-9);
                assert!((f(a) - f(a + 0.001)).abs() < 0.1);
            }
        }
    }
}
