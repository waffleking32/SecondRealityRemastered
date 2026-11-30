//! Helpers shared by LNS&ZOOM's test files.

#![allow(dead_code, reason = "each test file uses a subset")]

use lnszoom::textures::{PAINTED_X, PAINTED_Y};

/// The picture's painted bounds in picture pixels, as half-open ranges:
/// `[x0, y0]` to `[x1, y1]` (columns 47–282, rows 6–189).
pub const PAINTED: ([f64; 2], [f64; 2]) = (
    [PAINTED_X.0 as f64, PAINTED_Y.0 as f64],
    [(PAINTED_X.1 + 1) as f64, (PAINTED_Y.1 + 1) as f64],
);

/// The interior rule (sharp-pixels spec §6.3): a source position `s` whose
/// footprint `f` lies inside one source pixel.
pub fn interior(s: f64, f: f64) -> bool {
    let fr = s - s.floor();
    fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
}
