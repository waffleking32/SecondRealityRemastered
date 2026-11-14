//! The decode (sharp-pixels spec §3.1): the picture as it is, in linear light, with its mips; two
//! runs in one encoder; the time budget.

mod common;

use common::{decode, grey_palette, upload};
use srr_gpu::{read_f16, require_adapter, srgb};
use srr_picture::mips::mip_chain;
use srr_picture::{Enhanced, Enhancer, Input, MaskRule, Palette};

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

#[test]
fn a_one_colour_picture_keeps_its_colour() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[0.0, 0.0, 0.0, 40.0]);
    let (e, _) = decode(&gpu, 8, 8, &[3; 64], None, &pal, MaskRule::None, false);
    assert_eq!(e.mip_levels(), 4);
    for level in 0..e.mip_levels() {
        let (w, h, texels) = read_f16(&gpu, e.texture(), level);
        assert_eq!((w, h), (8 >> level, 8 >> level));
        for t in texels.as_chunks::<4>().0 {
            for v in &t[..3] {
                assert!((v - lin(40.0)).abs() <= TOL, "level {level}: {t:?}");
            }
            assert!((t[3] - 1.0).abs() <= TOL, "level {level}: {t:?}");
        }
    }
}

#[test]
fn mips_box_down_to_one_texel() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[5.0, 20.0, 35.0, 60.0]);
    let idx: Vec<u8> = (0..64u32).map(|i| ((i * 7 + i / 8) % 4) as u8).collect();
    let (e, l0) = decode(&gpu, 8, 8, &idx, None, &pal, MaskRule::None, false);
    assert_eq!(e.mip_levels(), 4);
    let (w3, h3, l3) = read_f16(&gpu, e.texture(), 3);
    assert_eq!((w3, h3), (1, 1));
    for c in 0..4 {
        let mean = l0.iter().map(|t| t[c]).sum::<f32>() / 64.0;
        assert!(
            (l3[c] - mean).abs() <= 1.0 / 256.0,
            "c{c}: {} vs {mean}",
            l3[c]
        );
    }
    assert!(l0.iter().any(|t| (t[0] - l3[0]).abs() > 0.05));
}

#[test]
fn two_runs_in_one_encoder_keep_their_palettes() {
    let Some(gpu) = require_adapter() else { return };
    let tex = upload(&gpu, 4, 4, wgpu::TextureFormat::R8Uint, &[0; 16]);
    let view = tex.create_view(&Default::default());
    let input = Input {
        index: &view,
        size: (4, 4),
        mask: MaskRule::None,
        cutout: false,
    };
    let enhancer = Enhancer::new(&gpu);
    let a = Enhanced::new(&gpu, (4, 4));
    let b = Enhanced::new(&gpu, (4, 4));
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enhancer.run(&gpu, &mut enc, &input, &grey_palette(&[10.0]), &a);
    enhancer.run(&gpu, &mut enc, &input, &grey_palette(&[50.0]), &b);
    gpu.queue.submit([enc.finish()]);
    for (out, grey) in [(&a, 10.0), (&b, 50.0)] {
        let (_, _, l0) = read_f16(&gpu, out.texture(), 0);
        for t in l0.as_chunks::<4>().0 {
            assert!((t[0] - lin(grey)).abs() <= TOL, "grey {grey}: {t:?}");
        }
    }
}

/// Wall-clock of one `Enhancer::run` (320×400), command encoding included: 9 render passes (one
/// decode, eight mips), whose per-pass encoding cost dominates on WSL2/Dozen and in debug builds.
/// The limits are the ones this gate has always had (3 ms release / 6 ms debug; 50 / 100 ms
/// when the adapter is a CPU rasteriser, `DeviceType::Cpu`: llvmpipe, WARP, SwiftShader); the
/// decode is far inside them. When the environment variable `CI` is set (GitHub Actions sets
/// `CI=true`) the timing and limit are printed but not asserted, since shared runners are too
/// noisy for a wall-clock gate.
#[test]
fn a_run_fits_the_budget() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (320u32, 400u32);
    let mut seed = 0x2545_f491u32;
    let mut next = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    let idx: Vec<u8> = (0..w * h).map(|_| next()).collect();
    let mut entries = [[0u8; 3]; 256];
    for e in entries.iter_mut() {
        *e = [next() % 64, next() % 64, next() % 64];
    }
    let pal = Palette::from_6bit(&entries);
    let tex = upload(&gpu, w, h, wgpu::TextureFormat::R8Uint, &idx);
    let view = tex.create_view(&Default::default());
    let input = Input {
        index: &view,
        size: (w, h),
        mask: MaskRule::None,
        cutout: false,
    };
    let enhancer = Enhancer::new(&gpu);
    let out = Enhanced::new(&gpu, (w, h));
    assert_eq!(out.mip_levels(), 9);
    let once = || {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enhancer.run(&gpu, &mut enc, &input, &pal, &out);
        let submission = gpu.queue.submit([enc.finish()]);
        gpu.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .expect("device poll failed");
    };
    once();
    let best = (0..5)
        .map(|_| {
            let start = std::time::Instant::now();
            once();
            start.elapsed()
        })
        .min()
        .unwrap();
    let debug = cfg!(debug_assertions);
    let cpu = gpu.adapter_info.device_type == wgpu::DeviceType::Cpu;
    let limit_ms = match (cpu, debug) {
        (true, true) => 100.0,
        (true, false) => 50.0,
        (false, true) => 6.0,
        (false, false) => 3.0,
    };
    let ms = best.as_secs_f64() * 1000.0;
    let profile = if debug { "debug" } else { "release" };
    eprintln!(
        "Enhancer::run 320x400 on {} ({profile}): {ms:.3} ms",
        gpu.adapter_info.name
    );
    if std::env::var_os("CI").is_some() {
        eprintln!("CI is set: limit {limit_ms} ms is reported, not asserted");
        return;
    }
    assert!(ms <= limit_ms, "{ms:.3} ms > {limit_ms} ms");
}
