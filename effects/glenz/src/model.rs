//! The two solids: a cube with a low pyramid on each face, 14 vertices and 24
//! triangles, and the triangles' colour words (spec §4.4 "The solids").
//!
//! Adapted from the port's `bins/secondreality/src/parts/glenz/mod.rs`
//! (`POINTS`, `POINTSB`; `MAIN.C:60-74`, `135-149`) and `poly.rs` (`EPOLYS`,
//! `EPOLYSB`; `MAIN.C:176-240`).

/// `ZZZ` (`MAIN.C:57`): the first solid's corners are ±100·ZZZ, apexes ±170·ZZZ.
const ZZZ: f64 = 50.0;
/// `QQQ`: the second solid's corners are ±60·QQQ, apexes ±105·QQQ.
const QQQ: f64 = 99.0;

/// The 14 vertices of a solid with corner half-edge `c` and apex `a`, in the
/// source's order: eight corners, then the apexes on −z, +z, +x, −x, +y, −y.
const fn solid(c: f64, a: f64) -> [[f64; 3]; 14] {
    [
        [-c, -c, -c],
        [c, -c, -c],
        [c, c, -c],
        [-c, c, -c],
        [-c, -c, c],
        [c, -c, c],
        [c, c, c],
        [-c, c, c],
        [0.0, 0.0, -a],
        [0.0, 0.0, a],
        [a, 0.0, 0.0],
        [-a, 0.0, 0.0],
        [0.0, a, 0.0],
        [0.0, -a, 0.0],
    ]
}

/// `points` (`MAIN.C:60-74`): corners ±5000, apexes ±8500.
pub const POINTS: [[f64; 3]; 14] = solid(100.0 * ZZZ, 170.0 * ZZZ);
/// `pointsb` (`MAIN.C:135-149`): corners ±5940, apexes ±10395.
pub const POINTSB: [[f64; 3]; 14] = solid(60.0 * QQQ, 105.0 * QQQ);

/// `zpos` (`MAIN.C:277`).
pub(crate) const ZPOS: i16 = 7500;
/// The transform's translation `ypos + 1500` (`MAIN.C:606`), and
/// `ccliplist`'s floor while `frame < 800` (`MAIN.C:612`).
pub(crate) const Y_OFFSET: i16 = 1500;
pub(crate) const FLOOR: i32 = 1500;
pub(crate) const CLIP_UNTIL: usize = 800;
/// `init320x200` (`VID.ASM:199-218`): `sx = 160 + 256·X/Z`,
/// `row = 130 + 213·Y/Z`.
pub(crate) const ADD_X: i16 = 160;
pub(crate) const ADD_Y: i16 = 130;
pub(crate) const MUL_X: i64 = 256;
pub(crate) const MUL_Y: i64 = 213;

/// The triangles' vertex indices, shared by both tables (`MAIN.C:176-240`).
#[rustfmt::skip]
pub const TRIANGLES: [[usize; 3]; 24] = [
    [0, 1, 8], [1, 2, 8], [2, 3, 8], [3, 0, 8],
    [2, 1, 10], [1, 5, 10], [5, 6, 10], [6, 2, 10],
    [2, 6, 12], [6, 7, 12], [7, 3, 12], [3, 2, 12],
    [0, 3, 11], [3, 7, 11], [7, 4, 11], [4, 0, 11],
    [5, 1, 13], [1, 0, 13], [0, 4, 13], [4, 5, 13],
    [5, 4, 9], [4, 7, 9], [7, 6, 9], [6, 5, 9],
];

/// `epolys`' colour words: `0x4002..=0x4030` step 2, in table order.
pub const WORDS1: [u16; 24] = {
    let mut words = [0u16; 24];
    let mut i = 0;
    while i < 24 {
        words[i] = 0x4002 + 2 * i as u16;
        i += 1;
    }
    words
};

/// `epolysb`'s colour words: `0x4004`, `0x4002` alternating.
pub const WORDS2: [u16; 24] = {
    let mut words = [0u16; 24];
    let mut i = 0;
    while i < 24 {
        words[i] = if i % 2 == 0 { 0x4004 } else { 0x4002 };
        i += 1;
    }
    words
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_have_the_sources_shape() {
        assert_eq!(POINTS[0], [-5000.0, -5000.0, -5000.0]);
        assert_eq!(POINTS[8], [0.0, 0.0, -8500.0]);
        assert_eq!(POINTSB[6], [5940.0, 5940.0, 5940.0]);
        assert_eq!(POINTSB[12], [0.0, 10395.0, 0.0]);
        assert_eq!(TRIANGLES[0], [0, 1, 8]);
        assert_eq!(TRIANGLES[23], [6, 5, 9]);
    }
}
