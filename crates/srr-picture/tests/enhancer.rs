//! The enhancer on the GPU: pass 1 (classify, de-band), pass 2 (upscale and blend), the mips and
//! the time budget.

mod common;

use common::{enhance, enhance_tuned, grey_palette, upload};
use srr_gpu::{read_f16, require_adapter, srgb};
use srr_picture::mips::mip_chain;
use srr_picture::{Enhanced, Enhancer, Input, MaskRule, Tuning};

const TOL: f32 = 1.0 / 1024.0;

fn lin(v6: f32) -> f32 {
    srgb::decode(v6 / 63.0)
}

#[test]
fn a_one_colour_picture_has_no_edges_and_keeps_its_colour() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[0.0, 0.0, 0.0, 40.0]);
    let r = enhance(&gpu, 8, 8, &[3; 64], None, &pal, MaskRule::None, false, 4);
    assert!(r.e.iter().all(|&e| e == 0.0), "e: {:?}", r.e);
    for t in &r.s {
        for c in 0..3 {
            assert!((t[c] - lin(40.0)).abs() <= TOL, "{t:?}");
        }
        assert_eq!(t[3], 1.0);
    }
}

fn halves(w: u32, h: u32, left: u8, right: u8) -> Vec<u8> {
    (0..w * h)
        .map(|i| if i % w < w / 2 { left } else { right })
        .collect()
}

#[test]
fn a_sharp_edge_is_an_edge() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[10.0, 50.0]);
    let r = enhance(
        &gpu,
        8,
        8,
        &halves(8, 8, 0, 1),
        None,
        &pal,
        MaskRule::None,
        false,
        4,
    );
    for y in 0..8 {
        for x in 0..8 {
            let e = r.e[y * 8 + x];
            if (3..=4).contains(&x) {
                assert_eq!(e, 1.0, "({x},{y})");
            } else if x <= 1 || x >= 6 {
                assert_eq!(e, 0.0, "({x},{y})");
            }
        }
    }
}

#[test]
fn one_palette_step_is_not_an_edge() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0, 32.0]);
    let r = enhance(
        &gpu,
        8,
        8,
        &halves(8, 8, 0, 1),
        None,
        &pal,
        MaskRule::None,
        false,
        4,
    );
    assert!(r.e.iter().all(|&e| e == 0.0), "e: {:?}", r.e);
}

#[test]
fn with_tuning_changes_the_edge_threshold() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0, 32.0]);
    let run = |t: &Tuning| {
        enhance_tuned(
            &gpu,
            8,
            8,
            &halves(8, 8, 0, 1),
            None,
            &pal,
            MaskRule::None,
            false,
            4,
            t,
        )
    };
    let default = run(&Tuning::default());
    assert!(default.e.iter().all(|&e| e == 0.0));
    let low = run(&Tuning {
        t_lo: 0.01,
        t_hi: 0.02,
        ..Default::default()
    });
    assert!(low.e.contains(&1.0), "e: {:?}", low.e);
}

#[test]
fn a_checker_of_near_colours_averages() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0, 32.0]);
    let idx: Vec<u8> = (0..64).map(|i| ((i % 8 + i / 8) % 2) as u8).collect();
    let r = enhance(&gpu, 8, 8, &idx, None, &pal, MaskRule::None, false, 4);
    let mean = (lin(30.0) + lin(32.0)) / 2.0;
    for y in 2..6 {
        for x in 2..6 {
            let s = r.s[y * 8 + x][0];
            assert!((s - mean).abs() <= 0.02 * mean, "({x},{y}) {s} vs {mean}");
        }
    }
}

#[test]
fn a_contour_is_not_smeared() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[10.0, 50.0]);
    let r = enhance(
        &gpu,
        8,
        8,
        &halves(8, 8, 0, 1),
        None,
        &pal,
        MaskRule::None,
        false,
        4,
    );
    for y in 0..8 {
        assert!((r.s[y * 8 + 3][0] - lin(10.0)).abs() <= TOL);
        assert!((r.s[y * 8 + 4][0] - lin(50.0)).abs() <= TOL);
    }
}

#[test]
fn the_mask_takes_part_in_the_distance() {
    let Some(gpu) = require_adapter() else { return };
    let mut greys = vec![0.0; 8];
    greys[3] = 30.0;
    greys[7] = 30.0;
    let pal = grey_palette(&greys);
    let idx = halves(8, 8, 3, 7);
    let keep = enhance(
        &gpu,
        8,
        8,
        &idx,
        None,
        &pal,
        MaskRule::IndexIsNot(7),
        false,
        4,
    );
    let cut = enhance(
        &gpu,
        8,
        8,
        &idx,
        None,
        &pal,
        MaskRule::IndexIsNot(7),
        true,
        4,
    );
    for y in 0..8 {
        for x in 0..8 {
            let i = y * 8 + x;
            let e = keep.e[i];
            if (3..=4).contains(&x) {
                assert_eq!(e, 1.0, "({x},{y})");
            } else if x <= 1 || x >= 6 {
                assert_eq!(e, 0.0, "({x},{y})");
            }
            let a = if x < 4 { 1.0 } else { 0.0 };
            assert_eq!(keep.s[i][3], a);
            assert!((keep.s[i][0] - lin(30.0)).abs() <= TOL, "keep ({x},{y})");
            let want = lin(30.0) * a;
            assert!((cut.s[i][0] - want).abs() <= TOL, "cut ({x},{y})");
        }
    }
}

#[test]
fn mips_box_down_to_one_texel() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[5.0, 20.0, 35.0, 60.0]);
    let idx: Vec<u8> = (0..64u32).map(|i| ((i * 7 + i / 8) % 4) as u8).collect();
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("idx"),
        size: wgpu::Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        tex.as_image_copy(),
        &idx,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(8),
            rows_per_image: Some(8),
        },
        wgpu::Extent3d {
            width: 8,
            height: 8,
            depth_or_array_layers: 1,
        },
    );
    let view = tex.create_view(&Default::default());
    let out = Enhanced::new(&gpu, (8, 8), 4);
    assert_eq!(out.mip_levels(), 6);
    let enhancer = Enhancer::new(&gpu);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enhancer.run(
        &gpu,
        &mut enc,
        &Input {
            index: &view,
            size: (8, 8),
            mask: MaskRule::None,
            cutout: false,
        },
        &pal,
        &out,
    );
    gpu.queue.submit([enc.finish()]);
    let (_, _, l0) = read_f16(&gpu, out.texture(), 0);
    let (w5, h5, l5) = read_f16(&gpu, out.texture(), 5);
    assert_eq!((w5, h5), (1, 1));
    for c in 0..4 {
        let mean = l0.as_chunks::<4>().0.iter().map(|t| t[c]).sum::<f32>() / 1024.0;
        assert!(
            (l5[c] - mean).abs() <= 1.0 / 256.0,
            "c{c}: {} vs {mean}",
            l5[c]
        );
    }
}

#[test]
fn mips_fold_the_odd_edge_like_the_cpu_chain() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[0.0, 10.0, 20.0, 30.0, 40.0, 50.0, 60.0, 63.0]);
    let idx: Vec<u8> = (0..15u8).map(|i| (i * 3) % 8).collect();
    let r = enhance_levels(&gpu, 5, 3, &idx, &pal);
    let (l0, levels) = r;
    let want = mip_chain(&l0, 5, 3);
    assert_eq!(levels.len(), want.len());
    assert_eq!(want.len(), 3);
    for (level, (got, want)) in levels.iter().zip(&want).enumerate() {
        assert_eq!(got.len(), want.len(), "level {level}");
        for (g, w) in got.iter().zip(want) {
            for c in 0..4 {
                assert!((g[c] - w[c]).abs() <= TOL, "level {level}: {g:?} vs {w:?}");
            }
        }
    }
}

/// Runs the enhancer on an `R8Uint` picture at scale 1; returns level 0 and every level read back.
fn enhance_levels(
    gpu: &srr_gpu::Gpu,
    w: u32,
    h: u32,
    idx: &[u8],
    pal: &srr_picture::Palette,
) -> (Vec<[f32; 4]>, Vec<Vec<[f32; 4]>>) {
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("idx"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        tex.as_image_copy(),
        idx,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    let view = tex.create_view(&Default::default());
    let out = Enhanced::new(gpu, (w, h), 1);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    Enhancer::new(gpu).run(
        gpu,
        &mut enc,
        &Input {
            index: &view,
            size: (w, h),
            mask: MaskRule::None,
            cutout: false,
        },
        pal,
        &out,
    );
    gpu.queue.submit([enc.finish()]);
    let levels: Vec<Vec<[f32; 4]>> = (0..out.mip_levels())
        .map(|l| {
            read_f16(gpu, out.texture(), l)
                .2
                .as_chunks::<4>()
                .0
                .to_vec()
        })
        .collect();
    (levels[0].clone(), levels)
}

#[test]
fn the_green_mask_follows_the_flag() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0]);
    let green: Vec<u8> = (0..64u32).map(|i| u8::from(i % 8 < 4)).collect();
    let keep = enhance(
        &gpu,
        8,
        8,
        &[0; 64],
        Some(&green),
        &pal,
        MaskRule::Green,
        false,
        4,
    );
    let cut = enhance(
        &gpu,
        8,
        8,
        &[0; 64],
        Some(&green),
        &pal,
        MaskRule::Green,
        true,
        4,
    );
    for y in 0..8 {
        for x in 0..8 {
            let i = y * 8 + x;
            let a = green[i] as f32;
            if (3..=4).contains(&x) {
                assert_eq!(keep.e[i], 1.0, "({x},{y})");
            } else if x <= 1 || x >= 6 {
                assert_eq!(keep.e[i], 0.0, "({x},{y})");
            }
            assert_eq!(keep.s[i][3], a);
            assert!((keep.s[i][0] - lin(30.0)).abs() <= TOL);
            assert!((cut.s[i][0] - lin(30.0) * a).abs() <= TOL, "cut ({x},{y})");
        }
    }
}

#[test]
fn index_at_least_masks_the_high_indices() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0; 8]);
    let idx: Vec<u8> = (0..64u32).map(|i| (i % 8) as u8).collect();
    let r = enhance(
        &gpu,
        8,
        8,
        &idx,
        None,
        &pal,
        MaskRule::IndexAtLeast(4),
        true,
        4,
    );
    for y in 0..8 {
        for x in 0..8 {
            let i = y * 8 + x;
            assert_eq!(r.s[i][3], if x >= 4 { 1.0 } else { 0.0 }, "({x},{y})");
            if (3..=4).contains(&x) {
                assert_eq!(r.e[i], 1.0, "({x},{y})");
            } else if x <= 1 || x >= 6 {
                assert_eq!(r.e[i], 0.0, "({x},{y})");
            }
        }
    }
}

/// Output row `y` of `r`, channel `c`.
fn row(r: &common::Run, y: u32, c: usize) -> Vec<f32> {
    let w = r.size.0;
    (0..w).map(|x| r.out[(y * w + x) as usize][c]).collect()
}

/// How far each value lies from `a` towards `b` (0 at a, 1 at b).
fn fractions(values: &[f32], a: f32, b: f32) -> Vec<f32> {
    values.iter().map(|v| (v - a) / (b - a)).collect()
}

/// The number of values strictly between 10 % and 90 %.
fn transition_width(f: &[f32]) -> usize {
    f.iter().filter(|&&v| v > 0.1 && v < 0.9).count()
}

/// Where `f` first crosses 0.5 going up, in output coordinates (pixel x has its centre at x + 0.5),
/// interpolating linearly between neighbouring pixels.
fn crossing(f: &[f32]) -> f32 {
    let x = f
        .windows(2)
        .position(|w| w[0] < 0.5 && w[1] >= 0.5)
        .unwrap_or_else(|| panic!("no crossing: {f:?}"));
    x as f32 + 0.5 + (0.5 - f[x]) / (f[x + 1] - f[x])
}

#[test]
fn a_ramp_is_monotone_with_no_flat_runs() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[20.0, 22.0, 24.0, 26.0, 28.0, 30.0]);
    let idx: Vec<u8> = (0..48u32).map(|i| (i % 12 / 2) as u8).collect();
    let r = enhance(&gpu, 12, 4, &idx, None, &pal, MaskRule::None, false, 4);
    let v = row(&r, 8, 0);
    let eps = 1.0 / 2048.0;
    let mut run = 1;
    for x in 1..v.len() {
        assert!(v[x] >= v[x - 1] - eps, "decreases at {x}: {v:?}");
        run = if (v[x] - v[x - 1]).abs() <= eps {
            run + 1
        } else {
            1
        };
        assert!(run <= 4, "a flat run of {run} ending at {x}: {v:?}");
    }
}

/// An 8×8 stair: index 0 where y > x, else index 1.
fn stair() -> Vec<u8> {
    (0..64u32).map(|i| u8::from(i / 8 <= i % 8)).collect()
}

#[test]
fn a_sharp_stair_becomes_a_straight_edge() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[10.0, 50.0]);
    let r = enhance(&gpu, 8, 8, &stair(), None, &pal, MaskRule::None, false, 4);
    for k in 0..8 {
        assert_eq!(r.e[k * 8 + k], 1.0, "e on the diagonal at {k}");
    }
    // The staircase's midline is source y = x + 1/2, output Y = X + 2: row 14 (centre 14.5) at
    // x = 12.5, row 22 at x = 20.5; rows 13 and 21 (11.5, 19.5) are the other half of each texel
    // row, so the y-flipped quadrant is exercised too.
    for (y, line) in [(13, 11.5), (14, 12.5), (21, 19.5), (22, 20.5)] {
        let f = fractions(&row(&r, y, 0), lin(10.0), lin(50.0));
        assert!(transition_width(&f) <= 2, "row {y}: {f:?}");
        let mid = crossing(&f);
        assert!((mid - line).abs() <= 1.0, "row {y}: midpoint {mid}, {f:?}");
    }
    // The stair's inner corner (texel (3,3)'s bottom-left) takes the neighbour's colour.
    let corner = r.out[15 * 32 + 12][0];
    assert!(
        (corner - lin(10.0)).abs() <= 0.1 * lin(10.0),
        "corner {corner} vs {}",
        lin(10.0)
    );
}

#[test]
fn a_soft_stair_is_left_to_the_smooth_path() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0, 32.0]);
    let r = enhance(&gpu, 8, 8, &stair(), None, &pal, MaskRule::None, false, 4);
    assert!(r.e.iter().all(|&e| e == 0.0), "e: {:?}", r.e);
    let f = fractions(&row(&r, 14, 0), lin(30.0), lin(32.0));
    assert!(transition_width(&f) >= 3, "{f:?}");
}

#[test]
fn a_near_checker_flattens() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0, 32.0]);
    let idx: Vec<u8> = (0..64).map(|i| ((i % 8 + i / 8) % 2) as u8).collect();
    let r = enhance(&gpu, 8, 8, &idx, None, &pal, MaskRule::None, false, 4);
    let mean = (lin(30.0) + lin(32.0)) / 2.0;
    for y in 8..24 {
        for x in 8..24 {
            let v = r.out[y * 32 + x][0];
            assert!((v - mean).abs() <= 0.02 * mean, "({x},{y}) {v} vs {mean}");
        }
    }
}

#[test]
fn a_mask_edge_is_crisp_and_premultiplied() {
    let Some(gpu) = require_adapter() else { return };
    let mut greys = vec![0.0; 8];
    greys[3] = 30.0;
    greys[7] = 30.0;
    let pal = grey_palette(&greys);
    let r = enhance(
        &gpu,
        8,
        8,
        &halves(8, 8, 3, 7),
        None,
        &pal,
        MaskRule::IndexIsNot(7),
        true,
        4,
    );
    let alpha = row(&r, 16, 3);
    let mid = crossing(&fractions(&alpha, 1.0, 0.0));
    assert!(
        (15.0..=17.0).contains(&mid),
        "α crosses at {mid}: {alpha:?}"
    );
    for t in &r.out {
        for c in 0..3 {
            assert!(t[c] <= t[3] + TOL, "{t:?}");
        }
    }
}

#[test]
fn one_colour_is_the_identity() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[0.0, 0.0, 0.0, 40.0]);
    let r = enhance(&gpu, 8, 8, &[3; 64], None, &pal, MaskRule::None, false, 4);
    for t in &r.out {
        for c in 0..3 {
            assert!((t[c] - lin(40.0)).abs() <= TOL, "{t:?}");
        }
        assert!((t[3] - 1.0).abs() <= TOL, "{t:?}");
    }
}

#[test]
fn a_one_texel_picture_scales_to_a_block() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[40.0]);
    let r = enhance(&gpu, 1, 1, &[0], None, &pal, MaskRule::None, false, 4);
    assert_eq!(r.size, (4, 4));
    assert_eq!(Enhanced::new(&gpu, (1, 1), 4).mip_levels(), 3);
    for t in &r.out {
        for c in 0..3 {
            assert!((t[c] - lin(40.0)).abs() <= TOL, "{t:?}");
        }
        assert!((t[3] - 1.0).abs() <= TOL, "{t:?}");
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
    let enhancer = Enhancer::new(&gpu);
    let a = Enhanced::new(&gpu, (4, 4), 4);
    let b = Enhanced::new(&gpu, (4, 4), 4);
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

/// Wall-clock of one `Enhancer::run` (320×400 at 4×), command encoding included: 12 render passes
/// (classify, upscale, 10 mips), whose per-pass encoding cost dominates on WSL2/Dozen and in debug
/// builds. Hence 3 ms release / 6 ms debug rather than spec §7.4's 2 ms, and 50 / 100 ms when the
/// adapter is a CPU rasteriser (`DeviceType::Cpu`: llvmpipe, WARP, SwiftShader). When the
/// environment variable `CI` is set (GitHub Actions sets `CI=true`) the timing and limit are
/// printed but not asserted, since shared runners are too noisy for a wall-clock gate;
/// the binding performance gate is §7.4's export-fps check of MNTSCRL and PAM.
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
    let pal = srr_picture::Palette::from_6bit(&entries);
    let tex = upload(&gpu, w, h, wgpu::TextureFormat::R8Uint, &idx);
    let view = tex.create_view(&Default::default());
    let input = Input {
        index: &view,
        size: (w, h),
        mask: MaskRule::None,
        cutout: false,
    };
    let enhancer = Enhancer::new(&gpu);
    let out = Enhanced::new(&gpu, (w, h), 4);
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
        "Enhancer::run 320x400 at 4x on {} ({profile}): {ms:.3} ms",
        gpu.adapter_info.name
    );
    if std::env::var_os("CI").is_some() {
        eprintln!("CI is set: limit {limit_ms} ms is reported, not asserted");
        return;
    }
    assert!(ms <= limit_ms, "{ms:.3} ms > {limit_ms} ms");
}

#[test]
fn a_band_step_is_still_smoothed() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0, 32.0]);
    let r = enhance(
        &gpu,
        8,
        8,
        &halves(8, 8, 0, 1),
        None,
        &pal,
        MaskRule::None,
        false,
        4,
    );
    for y in 0..8 {
        let (a, b) = (r.s[y * 8 + 3][0], r.s[y * 8 + 4][0]);
        assert!((a - lin(30.0)).abs() > TOL, "({y}) {a}");
        assert!((b - lin(32.0)).abs() > TOL, "({y}) {b}");
        assert!(a < b);
    }
}

/// A diagonal pattern over six greys one step apart, with at least four colours in every interior 3x3.
fn texture_pattern() -> Vec<u8> {
    let idx: Vec<u8> = (0..64u32)
        .map(|i| {
            let (x, y) = (i % 8, i / 8);
            ((x + 2 * y) % 6) as u8
        })
        .collect();
    for y in 1..7usize {
        for x in 1..7usize {
            let mut seen = std::collections::BTreeSet::new();
            for j in y - 1..=y + 1 {
                for i in x - 1..=x + 1 {
                    seen.insert(idx[j * 8 + i]);
                }
            }
            assert!(seen.len() >= 4, "({x},{y}) has {} colours", seen.len());
        }
    }
    idx
}

#[test]
fn texture_is_kept() {
    let Some(gpu) = require_adapter() else { return };
    let greys: Vec<f32> = (30..36).map(|v| v as f32).collect();
    let pal = grey_palette(&greys);
    let idx = texture_pattern();
    let r = enhance(&gpu, 8, 8, &idx, None, &pal, MaskRule::None, false, 4);
    for y in 1..7 {
        for x in 1..7 {
            let want = lin(greys[idx[y * 8 + x] as usize]);
            assert!((r.s[y * 8 + x][0] - want).abs() <= TOL, "({x},{y})");
        }
    }
}

#[test]
fn three_colours_mix_half() {
    let Some(gpu) = require_adapter() else { return };
    let pal = grey_palette(&[30.0, 32.0, 36.0]);
    let idx: Vec<u8> = (0..64u32)
        .map(|i| match i % 8 {
            0..=3 => 0,
            4 => 1,
            _ => 2,
        })
        .collect();
    let run = |t: Tuning| enhance_tuned(&gpu, 8, 8, &idx, None, &pal, MaskRule::None, false, 4, &t);
    // The 3x3 window with the gate from 2 to 4 colours: the stripe sees three, so k is a half.
    let base = Tuning {
        n_radius: 1,
        n_texture: 4.0,
        ..Tuning::default()
    };
    let gated = run(base);
    let full = run(Tuning {
        n_band: 100.0,
        n_texture: 101.0,
        ..base
    });
    let original = run(Tuning {
        n_band: 0.0,
        n_texture: 0.5,
        ..base
    });
    for y in 2..6 {
        let i = y * 8 + 4;
        let (g, f, o) = (gated.s[i][0], full.s[i][0], original.s[i][0]);
        assert!((o - lin(32.0)).abs() <= TOL);
        assert!((f - o).abs() > 3.0 * TOL, "full {f} original {o}");
        assert!(
            (g - (o + f) / 2.0).abs() <= 1.0 / 512.0,
            "gated {g} original {o} full {f}"
        );
    }
}

#[test]
fn a_wider_window_sees_more_colours() {
    let Some(gpu) = require_adapter() else { return };
    let wide = Tuning {
        n_radius: 2,
        ..Tuning::default()
    };
    // The texture still has at least four colours in a 5x5, so it is kept.
    let greys: Vec<f32> = (30..36).map(|v| v as f32).collect();
    let pal = grey_palette(&greys);
    let idx = texture_pattern();
    let r = enhance_tuned(
        &gpu,
        8,
        8,
        &idx,
        None,
        &pal,
        MaskRule::None,
        false,
        4,
        &wide,
    );
    for y in 2..6 {
        for x in 2..6 {
            let want = lin(greys[idx[y * 8 + x] as usize]);
            assert!((r.s[y * 8 + x][0] - want).abs() <= TOL, "texture ({x},{y})");
        }
    }
    // Two colours in a 5x5 are still a band, so the step is smoothed.
    let pal = grey_palette(&[30.0, 32.0]);
    let r = enhance_tuned(
        &gpu,
        8,
        8,
        &halves(8, 8, 0, 1),
        None,
        &pal,
        MaskRule::None,
        false,
        4,
        &wide,
    );
    for y in 0..8 {
        assert!((r.s[y * 8 + 3][0] - lin(30.0)).abs() > TOL, "row {y}");
        assert!((r.s[y * 8 + 4][0] - lin(32.0)).abs() > TOL, "row {y}");
    }
}
