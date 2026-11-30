//! Helpers shared by the unit tests: the part's data and its traced lists,
//! built once.

use std::sync::OnceLock;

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
