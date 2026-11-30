//! Helpers shared by the unit tests: the part's data and its traced lists,
//! built once, and the SHA-256 the port's dumps are compared by.

use std::sync::OnceLock;

use sha2::{Digest, Sha256};

use crate::data::Data;
use crate::strip::{Traced, traced};

pub fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(|| Data::new().unwrap())
}

pub fn traced_lists() -> &'static [Traced] {
    static T: OnceLock<Vec<Traced>> = OnceLock::new();
    T.get_or_init(|| traced(data()))
}

/// SHA-256 of `bytes`, lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
