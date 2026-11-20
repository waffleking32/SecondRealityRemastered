//! The `lnszoom-tilt` experiment's cues (`tilt::ORDER_KS`) fall on the music's order
//! boundaries: at tick `ROT_START + k` MUSIC1, as the player starts it for LNS&ZOOM, is on row 0
//! of a new order, and on the tick before it was still on the previous one.

use lnszoom::tilt::ORDER_KS;
use lnszoom::timeline::ROT_START;
use srr_music::{LNSZOOM_START, Music};

const MUSIC1: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC1.S3M");

#[test]
fn the_tilt_cues_are_order_boundaries() {
    let mut m = Music::new(MUSIC1, &LNSZOOM_START).unwrap();
    let mut orders = Vec::new();
    for k in ORDER_KS {
        assert_eq!(k.fract(), 0.0, "cues are whole ticks");
        let tick = ROT_START + k as i64;
        while m.effect_tick() < tick - 1 {
            m.poll();
        }
        let before = m.position();
        m.poll();
        assert_eq!(m.effect_tick(), tick);
        let at = m.position();
        assert_eq!(at.1, 0, "k {k} (tick {tick}): {before:?} then {at:?}");
        assert_ne!(
            at.0, before.0,
            "k {k} (tick {tick}): {before:?} then {at:?}"
        );
        orders.push(at.0);
    }
    assert_eq!(orders, [54, 55, 56, 57, 58, 59, 60]);
}
