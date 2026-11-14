//! The scale-1 decode (sharp-pixels spec §3.1): the picture as it is, in linear light, with its
//! mips.

mod common;

use common::{decode, grey_palette};
use srr_gpu::{read_f16, require_adapter, srgb};
use srr_picture::mips::mip_chain;
use srr_picture::{Enhanced, MaskRule, Palette};

const TOL: f32 = 1.0 / 1024.0;

fn lin(v6: f32) -> f32 {
    srgb::decode(v6 / 63.0)
}

/// The greys of [`pattern`]'s indices: 0..=5 a ramp, 6 and 7 two near greys, 8 and 9 two far
/// ones, 10 a bright dot.
const GREYS: [f32; 11] = [
    0.0, 12.0, 24.0, 36.0, 48.0, 60.0, 20.0, 22.0, 5.0, 60.0, 63.0,
];

/// A 16x8 picture: rows 0-1 a six-step ramp, rows 2-3 a one-pixel checker of two near greys, rows
/// 4-7 a diagonal stair of two far greys on the left and single dots on the right.
fn pattern() -> Vec<u8> {
    let mut idx = Vec::new();
    for y in 0..8u32 {
        for x in 0..16u32 {
            idx.push(match y {
                0 | 1 => (x * 6 / 16) as u8,
                2 | 3 => 6 + ((x + y) % 2) as u8,
                _ if x < 8 => {
                    if x > y - 4 {
                        9
                    } else {
                        8
                    }
                }
                _ => {
                    if (x, y) == (10, 5) || (x, y) == (13, 6) || (x, y) == (15, 4) {
                        10
                    } else {
                        0
                    }
                }
            });
        }
    }
    idx
}

#[test]
fn a_picture_decodes_to_its_palette() {
    let Some(gpu) = require_adapter() else { return };
    let idx = pattern();
    let pal = grey_palette(&GREYS);
    let (e, out) = decode(&gpu, 16, 8, &idx, None, &pal, MaskRule::None, false);
    assert_eq!(e.size(), (16, 8));
    assert_eq!(out.len(), idx.len());
    for (i, (t, &ix)) in out.iter().zip(&idx).enumerate() {
        let want = lin(GREYS[usize::from(ix)]);
        for (c, v) in t[..3].iter().enumerate() {
            assert!(
                (v - want).abs() <= TOL,
                "texel ({}, {}) channel {c}: {v} vs {want} (index {ix})",
                i % 16,
                i / 16
            );
        }
        assert_eq!(t[3], 1.0, "texel {i}");
    }
}

#[test]
fn the_masks_cut_or_cover() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[10.0, 30.0, 50.0, 63.0]);
    let idx: Vec<u8> = (0..16u8).map(|i| i % 4).collect();
    let green: Vec<u8> = (0..16u8).map(|i| u8::from(i % 3 != 0) * 255).collect();
    let colour = |i: usize| lin([10.0, 30.0, 50.0, 63.0][usize::from(idx[i])]);
    type Rule = (MaskRule, Box<dyn Fn(usize) -> bool>);
    let g = green.clone();
    let ix = idx.clone();
    let iy = idx.clone();
    let rules: Vec<Rule> = vec![
        (MaskRule::None, Box::new(|_| true)),
        (MaskRule::Green, Box::new(move |i| g[i] != 0)),
        (MaskRule::IndexAtLeast(2), Box::new(move |i| ix[i] >= 2)),
        (MaskRule::IndexIsNot(1), Box::new(move |i| iy[i] != 1)),
    ];
    for (rule, covered) in &rules {
        let plane = (*rule == MaskRule::Green).then_some(green.as_slice());
        for cutout in [false, true] {
            let (_, out) = decode(&gpu, 4, 4, &idx, plane, &pal, *rule, cutout);
            for (i, t) in out.iter().enumerate() {
                let mask = if covered(i) { 1.0 } else { 0.0 };
                let rgb = colour(i) * if cutout { mask } else { 1.0 };
                for v in &t[..3] {
                    assert!(
                        (v - rgb).abs() <= TOL,
                        "{rule:?} cutout={cutout} texel {i}: {t:?}, want {rgb}"
                    );
                }
                assert_eq!(t[3], mask, "{rule:?} cutout={cutout} texel {i} alpha");
            }
        }
    }
}

#[test]
fn a_fractional_palette_decodes() {
    let Some(gpu) = require_adapter() else { return };
    let mut p = [[0.0f32; 3]; 256];
    p[0] = [0.5, 0.5, 0.5];
    p[1] = [11.5, 11.5, 11.5];
    let pal = Palette::from_6bit_f32(&p);
    let (_, out) = decode(&gpu, 2, 1, &[0, 1], None, &pal, MaskRule::None, false);
    for (t, want) in out.iter().zip([lin(0.5), lin(11.5)]) {
        for v in &t[..3] {
            assert!((v - want).abs() <= TOL / 8.0, "{t:?} vs {want}");
        }
    }
    assert!(out[0][0] > 0.0 && out[1][0] > lin(11.0) && out[1][0] < lin(12.0));
}

#[test]
fn a_scale_one_enhanced_has_no_scratch() {
    let Some(gpu) = require_adapter() else { return };
    let e = Enhanced::new(&gpu, (320, 400), 1);
    assert_eq!(e.size(), (320, 400));
    assert_eq!(e.picture(), (320, 400));
    assert_eq!(e.scale(), 1);
    assert_eq!(e.mip_levels(), 9);
    assert_eq!(e.lod_bias(), 0.0);
    assert!(e.edge_texture().is_none());
    assert!(e.deband_texture().is_none());
}

#[test]
fn the_decode_builds_the_cpu_mips() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 63.0]);
    let idx: Vec<u8> = (0..15u8).map(|i| (i * 3) % 8).collect();
    let (e, l0) = decode(&gpu, 5, 3, &idx, None, &pal, MaskRule::None, false);
    let want = mip_chain(&l0, 5, 3);
    assert_eq!(e.mip_levels() as usize, want.len());
    assert_eq!(want.len(), 3);
    for (level, want) in want.iter().enumerate() {
        let got = read_f16(&gpu, e.texture(), level as u32).2;
        let got = got.as_chunks::<4>().0;
        assert_eq!(got.len(), want.len(), "level {level}");
        for (g, w) in got.iter().zip(want) {
            for c in 0..4 {
                assert!((g[c] - w[c]).abs() <= TOL, "level {level}: {g:?} vs {w:?}");
            }
        }
    }
}
