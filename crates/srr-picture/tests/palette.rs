//! `Palette` and the CPU mip chain.

use srr_picture::Palette;
use srr_picture::mips::{level_count, mip_chain};

#[test]
fn from_6bit_keeps_values() {
    let mut p = [[0u8; 3]; 256];
    for (i, c) in p.iter_mut().enumerate() {
        *c = [(i & 63) as u8; 3];
    }
    let pal = Palette::from_6bit(&p);
    for i in 0..256 {
        let v = (i & 63) as f32;
        assert_eq!(pal.0[i], [v, v, v, 0.0]);
    }
}

#[test]
fn a_palette_clamps_to_six_bits() {
    let mut p = [[0.0f32; 3]; 256];
    p[0] = [70.0, -3.0, 11.5];
    let pal = Palette::from_6bit_f32(&p);
    assert_eq!(pal.0[0], [63.0, 0.0, 11.5, 0.0]);
}

#[test]
fn from_entries_pads_with_black() {
    let entries = vec![[1u8, 2, 3]; 64];
    let pal = Palette::from_entries(&entries);
    assert_eq!(pal.0[63], [1.0, 2.0, 3.0, 0.0]);
    assert!(pal.0[64..].iter().all(|c| *c == [0.0; 4]));
}

#[test]
fn shifted_wraps() {
    let mut p = [[0u8; 3]; 256];
    for (i, c) in p.iter_mut().enumerate() {
        *c = [(i % 64) as u8, (i / 4) as u8 & 63, 7];
    }
    let pal = Palette::from_6bit(&p);
    let s = pal.shifted(16);
    assert_eq!(s.0[0], pal.0[16]);
    assert_eq!(s.0[250], pal.0[10]);
}

#[test]
fn the_mip_chain_boxes_down_to_one_texel() {
    let flat = vec![[0.25f32; 4]; 640 * 950];
    assert_eq!(mip_chain(&flat, 640, 950).len(), 10);
    assert_eq!(level_count(640, 950), 10);
    assert_eq!(level_count(1280, 1900), 11);
    assert_eq!(level_count(1, 1), 1);
}
