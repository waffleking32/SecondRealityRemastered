//! The decode (sharp-pixels spec §3.1): the picture as it is, in linear light, with its mips; two
//! runs in one encoder; the time budget (ignored: it measures wall-clock time).

mod common;

use common::{decode, grey_palette, upload};
use srr_gpu::{read_f16, require_adapter, srgb};
use srr_picture::mips::mip_chain;
use srr_picture::{Input, MaskRule, Palette, PictureDecoder, PictureTexture};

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
    let rules = [
        MaskRule::None,
        MaskRule::Green,
        MaskRule::IndexAtLeast(2),
        MaskRule::IndexIsNot(1),
    ];
    for rule in rules {
        let plane = (rule == MaskRule::Green).then_some(green.as_slice());
        for cutout in [false, true] {
            let (_, out) = decode(&gpu, 4, 4, &idx, plane, &pal, rule, cutout);
            for (i, t) in out.iter().enumerate() {
                let mask = if rule.covers(idx[i], green[i]) {
                    1.0
                } else {
                    0.0
                };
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
    let decoder = PictureDecoder::new(&gpu);
    let a = PictureTexture::new(&gpu, (4, 4));
    let b = PictureTexture::new(&gpu, (4, 4));
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    decoder.run(&gpu, &mut enc, &input, &grey_palette(&[10.0]), &a);
    decoder.run(&gpu, &mut enc, &input, &grey_palette(&[50.0]), &b);
    gpu.queue.submit([enc.finish()]);
    for (out, grey) in [(&a, 10.0), (&b, 50.0)] {
        let (_, _, l0) = read_f16(&gpu, out.texture(), 0);
        for t in l0.as_chunks::<4>().0 {
            assert!((t[0] - lin(grey)).abs() <= TOL, "grey {grey}: {t:?}");
        }
    }
}

/// Wall-clock of one `PictureDecoder::run` (320×400), command encoding included: 9 render passes
/// (one decode, eight mips), whose per-pass encoding cost dominates on WSL2/Dozen and in debug
/// builds. The budget is 3 ms in release and 6 ms in debug (50 and 100 ms on a CPU rasteriser,
/// `DeviceType::Cpu`: llvmpipe, WARP, SwiftShader).
#[test]
#[ignore = "measures wall-clock time"]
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
    let decoder = PictureDecoder::new(&gpu);
    let out = PictureTexture::new(&gpu, (w, h));
    assert_eq!(out.mip_levels(), 9);
    let once = || {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        decoder.run(&gpu, &mut enc, &input, &pal, &out);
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
        "PictureDecoder::run 320x400 on {} ({profile}): {ms:.3} ms",
        gpu.adapter_info.name
    );
    assert!(ms <= limit_ms, "{ms:.3} ms > {limit_ms} ms");
}
