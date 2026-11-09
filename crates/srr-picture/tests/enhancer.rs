//! The enhancer's pass 1 (classify, de-band) and the mip pass on the GPU.

mod common;

use common::{enhance, grey_palette};
use srr_gpu::{read_f16, require_adapter, srgb};
use srr_picture::mips::mip_chain;
use srr_picture::{Enhanced, Enhancer, Input, MaskRule};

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
