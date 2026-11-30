//! The cube shader pass (spec §4 "The cube"): six textured quads drawn with a
//! depth buffer into the target's MSAA view and resolved into its `view`.
//!
//! Adapted from the port's `bins/secondreality/src/parts/plzpart/cube.rs`
//! (`initvect`'s `sini`, `kuva1..3` and `dist1`, `PLZFILL.C:25-68`) and
//! `raster.rs` (`TEXTURE_POINTS`, `do_poly`'s `dd = (frames + 1) & 63` and
//! `texture_sample`'s unsigned `bx + dist1` add, `PLZA.ASM:130-166`).
//!
//! # Texture
//!
//! `initvect` fills `kuva[y][x] = sini[(4y + sini[2x]) & 511]/4 + 32` with
//! `sini[i] = ⌊127 sin(2πi/512)⌋` (truncated toward zero; [`sini`]), and
//! `dist1[row] = sini[8·row]/3`. A face maps its four corners to the texture
//! points [`TEXTURE_POINTS`] (x 64–190, y 4–60, the port's, not 0–64). The
//! ripple reads `dist1` at `row = ty + dd` and adds it to the texel address
//! as an unsigned byte: a negative `d` lands `256 + d` further on, so it
//! steps one texel row as well as `d` texels left.
//!
//! # Projection
//!
//! The port's `x·256/z + 160` over its 320-pixel width is a horizontal
//! half-angle of `tan = 160/256` ([`TAN_X`]). The remaster takes a
//! symmetric frustum with square pixels: the 4:3 frame is `0.625 × 0.46875`
//! in tangent units, and the output shows `fit_inside(4, 3)` of it. Screen y
//! grows downward as the port's row does, so clip y is `−y`.

use std::f64::consts::TAU;

use bytemuck::{Pod, Zeroable};

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, DEPTH_FORMAT, Gpu, Target};

use crate::cube_model::{CubeState, FACES, TAN_X, VERTICES, bands, rotation};

/// `raster.rs` `TEXTURE_POINTS`: each face corner's texture (x, y).
pub const TEXTURE_POINTS: [[f64; 2]; 4] = [[64.0, 4.0], [190.0, 4.0], [190.0, 60.0], [64.0, 60.0]];

/// The near and far planes, in object units. Over the whole path the cube's
/// corners stay between them (see the tests).
pub const NEAR: f64 = 16.0;
pub const FAR: f64 = 65_536.0;

/// `initvect`'s `sini`, analytic: `⌊127 sin(2πi/512)⌋` toward zero. The port
/// fills 1,524 entries of `sin(i/1024 · 4π) · 127`; its period is 512.
pub fn sini(i: i32) -> i32 {
    (127.0 * (TAU * f64::from(i.rem_euclid(512)) / 512.0).sin()) as i32
}

/// The 512 integer `sini` entries Classic reads.
pub fn sini_table() -> [i32; 512] {
    core::array::from_fn(|i| sini(i as i32))
}

/// Classic's texel at texture point (`tx`, `ty`) with the ripple's row offset
/// `dd`: the port's `kuva[(ty·256 + tx) + (u8)dist1[ty + dd]]`, 1–63. The
/// shader's integer path is this function.
pub fn classic_texel(tx: i32, ty: i32, dd: i32) -> i32 {
    let d = sini(8 * (ty + dd)) / 3;
    let x = tx + d;
    let y = ty + i32::from(d < 0);
    sini(4 * y + sini(2 * x)) / 4 + 32
}

/// The tangent half-extents `(tan_x, tan_y)` the output shows: the 4:3
/// frame's `fit_inside` at the output's aspect.
pub fn view_tangents(frame: &Framing) -> (f64, f64) {
    let (ew, eh) = frame.fit_inside(4.0, 3.0);
    (TAN_X * ew / 4.0, TAN_X * eh / 4.0)
}

/// The uniform block (`cube.wgsl`'s `Params`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct CubeParams {
    /// Camera-space corners, face-major (face f's corners at 4f..4f+3), w 1.
    pub verts: [[f32; 4]; 24],
    /// Each face's band (0–2) and shade s (0–64).
    pub faces: [[f32; 4]; 6],
    /// Each corner's texture point.
    pub uv: [[f32; 4]; 4],
    /// 1/tan_x, 1/tan_y, near, far.
    pub proj: [f32; 4],
    /// The ripple's row offset dd, 1 = classic.
    pub misc: [f32; 4],
}

/// Each vertex's camera-space position, `R·v + offset`.
pub fn camera_space(state: &CubeState) -> [[f64; 3]; 8] {
    let r = rotation(state.camera.rot);
    VERTICES.map(|v| {
        core::array::from_fn(|row| {
            (0..3).map(|i| r[row][i] * v[i]).sum::<f64>() + state.camera.offset[row]
        })
    })
}

/// The cube's uniforms for `state` on `frame` in `style`.
pub fn params(state: &CubeState, frame: &Framing, style: Style) -> CubeParams {
    let classic = style == Style::Classic;
    let corners = camera_space(state);
    let (tan_x, tan_y) = view_tangents(frame);
    CubeParams {
        verts: core::array::from_fn(|i| {
            let p = corners[FACES[i / 4].corners[i % 4]];
            [p[0] as f32, p[1] as f32, p[2] as f32, 1.0]
        }),
        faces: core::array::from_fn(|f| {
            let s = state.shades[f];
            // The port's shade is an integer, truncated toward zero about 32.
            let s = if classic {
                ((s - 32.0).trunc() + 32.0).clamp(0.0, 64.0)
            } else {
                s
            };
            [FACES[f].band as f32, s as f32, 0.0, 0.0]
        }),
        uv: TEXTURE_POINTS.map(|[u, v]| [u as f32, v as f32, 0.0, 0.0]),
        proj: [
            (1.0 / tan_x) as f32,
            (1.0 / tan_y) as f32,
            NEAR as f32,
            FAR as f32,
        ],
        misc: [
            state.ripple_row as f32,
            if classic { 1.0 } else { 0.0 },
            0.0,
            0.0,
        ],
    }
}

/// The three bands as 192 `vec4`s of display (sRGB-encoded) values, the
/// VGA's six bits over 63. The shader
/// shades them as `shadepal` scales the DAC values, `band · s/64`, and then
/// decodes to linear, as the plasma decodes its faded palette.
fn display_bands() -> Vec<[f32; 4]> {
    bands()
        .iter()
        .flatten()
        .map(|c| [c[0], c[1], c[2], 1.0])
        .collect()
}

/// The cube's pipeline and buffers, for one sample count.
pub struct CubePass {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    samples: u32,
}

impl CubePass {
    /// A pass for targets with `samples` samples ([`srr_gpu::SAMPLES`] in the effect).
    pub fn new(gpu: &Gpu, samples: u32) -> CubePass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("plzpart cube"),
            source: wgpu::ShaderSource::Wgsl(srr_gpu::with_wgsl(include_str!("cube.wgsl")).into()),
        });
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = buffer(
            "plzpart cube params",
            std::mem::size_of::<CubeParams>() as u64,
            wgpu::BufferUsages::UNIFORM,
        );
        let band_data = display_bands();
        let bands = buffer(
            "plzpart cube bands",
            (band_data.len() * 16) as u64,
            wgpu::BufferUsages::STORAGE,
        );
        gpu.queue
            .write_buffer(&bands, 0, bytemuck::cast_slice(&band_data));
        let sini_data = sini_table();
        let sini = buffer(
            "plzpart cube sini",
            (sini_data.len() * 4) as u64,
            wgpu::BufferUsages::STORAGE,
        );
        gpu.queue
            .write_buffer(&sini, 0, bytemuck::cast_slice(&sini_data));
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let read_only = wgpu::BufferBindingType::Storage { read_only: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("plzpart cube"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, read_only),
                entry(2, read_only),
            ],
        });
        let bind_group = srr_gpu::bind_group(
            device,
            "plzpart cube",
            &layout,
            &[
                params.as_entire_binding(),
                bands.as_entire_binding(),
                sini.as_entire_binding(),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("plzpart cube"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("plzpart cube"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(COLOR_FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache: None,
        });
        CubePass {
            pipeline,
            params,
            bind_group,
            samples,
        }
    }

    /// The sample count this pass's pipeline draws with.
    pub fn samples(&self) -> u32 {
        self.samples
    }

    /// Clears `target` to black and draws the cube: into `msaa_view`,
    /// resolved into `view`, when the target is multisampled; else into
    /// `view`. The target's sample count must be [`CubePass::samples`].
    ///
    /// The parameters are written with `queue.write_buffer`, so draw at most
    /// once per submitted encoder.
    pub fn draw(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &CubeState,
        frame: &Framing,
        style: Style,
    ) {
        assert_eq!(target.samples(), self.samples, "cube pass sample count");
        let params = params(state, frame, style);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        let (view, resolve_target, store) = match &target.msaa_view {
            Some(msaa) => (msaa, Some(&target.view), wgpu::StoreOp::Discard),
            None => (&target.view, None, wgpu::StoreOp::Store),
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("plzpart cube"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..36, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cube_model::cube_at;
    use crate::timeline::{CUBE_LAST, CUBE_START};

    /// The port's `initvect` `sini` (`cube.rs:88-92`), 1,524 entries.
    fn port_sini() -> Vec<i16> {
        (0..1524)
            .map(|index| {
                let angle = index as f64 / 1024.0 * std::f64::consts::PI * 4.0;
                (angle.sin() * 127.0) as i16
            })
            .collect()
    }

    #[test]
    fn the_analytic_sini_is_the_ports_table() {
        let port = port_sini();
        for (i, &want) in port.iter().enumerate() {
            assert_eq!(sini(i as i32), i32::from(want), "sini[{i}]");
        }
    }

    /// The port's texture path: `kuva1` and `dist1` as `initvect` fills them,
    /// read as `texture_sample` does (`raster.rs:163-182`).
    #[test]
    fn classic_texels_are_the_ports_kuva_with_dist1() {
        let sini = port_sini();
        let mut kuva = vec![0u8; 16_384];
        for y in 0..64usize {
            for x in 0..256usize {
                let index = ((y as i32 * 4 + sini[x * 2] as i32) & 511) as usize;
                kuva[y * 256 + x] = (sini[index] / 4 + 32) as u8;
            }
        }
        let dist1: Vec<u8> = (0..128usize)
            .map(|y| (sini[y * 8] as i32 / 3) as i8 as u8)
            .collect();
        let mut checked = 0;
        for dd in 0..64i32 {
            for ty in 4..=60i32 {
                for tx in 64..=190i32 {
                    let bx = (ty * 256 + tx) as u16;
                    let dist = dist1[(dd + ty) as usize];
                    let want = kuva[bx.wrapping_add(u16::from(dist)) as usize];
                    let got = classic_texel(tx, ty, dd);
                    assert_eq!(got, i32::from(want), "tx {tx} ty {ty} dd {dd}");
                    assert!((1..=63).contains(&got));
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 64 * 57 * 127);
    }

    /// At 4:3 the projection is the port's `x·256/z + 160` on 320 pixels.
    #[test]
    fn at_4_3_the_projection_is_the_ports() {
        let frame = Framing::new(320, 240);
        let (tan_x, tan_y) = view_tangents(&frame);
        assert!((tan_x - 0.625).abs() < 1e-12);
        assert!((tan_y - 0.46875).abs() < 1e-12);
        let (x, y, z) = (100.0, -40.0, 900.0);
        let px = 160.0 + x / (z * tan_x) * 160.0;
        assert!((px - (x * 256.0 / z + 160.0)).abs() < 1e-9);
        // The port's vertical is `y·142/z + 66` on its 134-row screen, a row 1.5 of the
        // 4:3 frame's 200 lines: 142 rows per unit tangent is 255.6 pixels of a 240-high
        // frame; ours is 256, so square pixels.
        let py = 120.0 + y / (z * tan_y) * 120.0;
        let port_py = (y * 142.0 / z) * 1.5 * 240.0 / 200.0 + 120.0;
        assert!((py - port_py).abs() < 0.1, "{py} {port_py}");
    }

    /// Widescreen widens, portrait heightens; the 4:3 frame always fits.
    #[test]
    fn the_frame_fits_inside_every_shape() {
        for (w, h) in [(320, 180), (180, 320), (1920, 1080), (1080, 1920)] {
            let (tan_x, tan_y) = view_tangents(&Framing::new(w, h));
            assert!(tan_x >= 0.625 - 1e-12 && tan_y >= 0.46875 - 1e-12);
            assert!((tan_x / tan_y - w as f64 / h as f64).abs() < 1e-9);
        }
    }

    /// Every corner stays between the near and far planes over the whole path.
    #[test]
    fn the_cube_stays_inside_the_frustums_depth() {
        let mut nearest = f64::MAX;
        let mut farthest = 0.0f64;
        for step in 0..=((CUBE_LAST - CUBE_START - 1) * 4) {
            let ticks = (CUBE_START + 1) as f64 + step as f64 / 4.0;
            let state = cube_at(ticks).unwrap();
            for p in camera_space(&state) {
                nearest = nearest.min(p[2]);
                farthest = farthest.max(p[2]);
            }
        }
        assert!(nearest > NEAR && farthest < FAR, "{nearest} {farthest}");
    }

    /// Classic's shades are the port's integers, truncated toward zero about 32; smooth's are
    /// continuous.
    #[test]
    fn classic_shades_are_whole_numbers() {
        let state = cube_at(3000.5).unwrap();
        let frame = Framing::new(320, 180);
        let classic = params(&state, &frame, Style::Classic);
        let smooth = params(&state, &frame, Style::Smooth);
        for f in 0..6 {
            let s = state.shades[f];
            let c = f64::from(classic.faces[f][1]);
            assert_eq!(c.fract(), 0.0, "face {f}: {c}");
            assert!(
                (c - s).abs() < 1.0 && (c - 32.0).abs() <= (s - 32.0).abs(),
                "{c} {s}"
            );
            assert_eq!(smooth.faces[f][1], s as f32);
        }
        assert!(state.shades.iter().any(|s| s.fract() != 0.0));
    }
}
