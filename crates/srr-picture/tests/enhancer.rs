//! The enhancer's pass 1 (classify, de-band) and the mip pass on the GPU.

mod common;

use common::{enhance, grey_palette};
use srr_gpu::{read_f16, require_adapter, srgb};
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
