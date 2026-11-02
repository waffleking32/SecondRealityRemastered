//! The plasma shader pass (spec §4 "The plasma"): a full-screen triangle that
//! evaluates `plzline`'s formula with the analytic tables per output pixel.
//!
//! The formula and the k/l checkerboard follow the port's
//! `bins/secondreality/src/parts/plzpart/plasma.rs` (`plasma_line`,
//! `draw_plasma`'s four plane passes) and `tables.rs` (`plasma_value`).
//!
//! # Framing
//!
//! The original plasma is 320 pixels by 400 lines on a 4:3 display, so a
//! pixel is 4/320 of the width and a line 3/400 of the height. In units of a
//! pixel's width, a line is `(3/400) / (4/320)` = [`LINE_ASPECT`] = 0.6 tall
//! (a 320×200 pixel is 1.2 tall, and a line is half of one). The visible
//! plasma, 320 pixels by 280 lines (screen lines 60–340), is therefore
//! 320 × 168 square units. Ruling R11 ("recompose, no crop"): with
//! `(ew, eh) = fit_inside(320, 280 · 0.6)` in square units, the whole band is
//! always visible and the field extends beyond it on the longer axis. The
//! output shows `ew` pixels by `eh / 0.6` lines, centred on the band's centre
//! (pixel 160, plasma line 140 at rest):
//!
//! ```text
//!   x_orig = 160 + (px / W − 1/2) · ew               (original pixels)
//!   line   = 140 + (py / H − 1/2) · eh / 0.6 − shift (plasma lines)
//! ```
//!
//! with `(px, py)` the output pixel's centre. Byte column `r = x_orig / 4`.
//! 16:9 and portrait keep the 320 pixels and show more lines above and below
//! the band; only outputs wider than 320:168 (≈1.9:1) show more pixels.
//!
//! # Drops
//!
//! `top_line` is the original line compare: 60 at rest, so the plasma's
//! top is `top_line − 60` lines below the band's top. The remaster scales
//! that by the output's height in lines over the band's 280: the falling
//! edge starts at the output's top at rest (the field above the band shows
//! then) and reaches the output's bottom, with the whole band gone, at
//! `top_line` = 340, where the plasma left the original view. The field
//! moves rigidly with the edge; the rows above it are black.
//!
//! Ruling R10: the original's 60/61 split jitter and 4/0 pan are not
//! reproduced; only their k/l parity swap (`swap_phase`) is, in `Classic`.

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, Target};

use crate::timeline::{PlasmaState, REST_LINE};

/// A line's height over a pixel's width on the original's 320×400, 4:3 screen.
pub const LINE_ASPECT: f64 = (3.0 / 400.0) / (4.0 / 320.0);
/// The original's visible plasma view: 320 pixels by 280 lines.
pub const VIEW_PIXELS: f64 = 320.0;
pub const VIEW_LINES: f64 = 280.0;

/// The output-pixel → original-coordinate map the shader uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlasmaMap {
    /// `x_orig = x0 + px · sx`, with `px` the output column's centre (`x + 0.5`).
    pub x0: f64,
    pub sx: f64,
    /// `line = y0 + py · sy`, with `py` the output row's centre.
    pub y0: f64,
    pub sy: f64,
    /// Output rows with a centre above this are black (the drop's edge).
    pub edge: f64,
}

impl PlasmaMap {
    pub fn new(frame: &Framing, top_line: f64) -> PlasmaMap {
        let (ew, eh) = frame.fit_inside(VIEW_PIXELS, VIEW_LINES * LINE_ASPECT);
        let lines = eh / LINE_ASPECT;
        let (w, h) = (frame.width as f64, frame.height as f64);
        // The drop, as a share of the band's height.
        let fall = (top_line - REST_LINE).max(0.0) / VIEW_LINES;
        PlasmaMap {
            x0: VIEW_PIXELS / 2.0 - ew / 2.0,
            sx: ew / w,
            y0: VIEW_LINES / 2.0 - lines / 2.0 - fall * lines,
            sy: lines / h,
            edge: fall * h,
        }
    }

    pub fn x_orig(&self, px: f64) -> f64 {
        self.x0 + px * self.sx
    }

    pub fn line(&self, py: f64) -> f64 {
        self.y0 + py * self.sy
    }
}

/// The plasma's pipeline and buffers.
pub struct PlasmaPass {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    palette: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

const PARAMS_SIZE: u64 = 16 * 4;
const PALETTE_SIZE: u64 = 256 * 16;

/// sRGB-encoded display value (0–1) to linear.
fn decode(s: f32) -> f32 {
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

impl PlasmaPass {
    pub fn new(gpu: &Gpu) -> PlasmaPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("plzpart plasma"),
            source: wgpu::ShaderSource::Wgsl(include_str!("plasma.wgsl").into()),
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
            "plzpart plasma params",
            PARAMS_SIZE,
            wgpu::BufferUsages::UNIFORM,
        );
        let palette = buffer(
            "plzpart plasma palette",
            PALETTE_SIZE,
            wgpu::BufferUsages::STORAGE,
        );
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("plzpart plasma"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
            ],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("plzpart plasma"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: palette.as_entire_binding(),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("plzpart plasma"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("plzpart plasma"),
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
                targets: &[Some(wgpu::TextureFormat::Rgba16Float.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        PlasmaPass {
            pipeline,
            params,
            palette,
            bind_group,
        }
    }

    /// Draws `state` over the whole of `target.view` (single-sample).
    ///
    /// The parameters are written with `queue.write_buffer`, so draw at most
    /// once per submitted encoder.
    pub fn draw(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &PlasmaState,
        frame: &Framing,
        style: Style,
    ) {
        let map = PlasmaMap::new(frame, state.top_line);
        // The shader's fragment position is the pixel centre, as `PlasmaMap` expects.
        let k = state.k.map(|v| v as f32);
        let l = state.l.map(|v| v as f32);
        let classic = if style == Style::Classic { 1.0 } else { 0.0 };
        let params: [f32; 16] = [
            k[0],
            k[1],
            k[2],
            k[3],
            l[0],
            l[1],
            l[2],
            l[3],
            map.x0 as f32,
            map.sx as f32,
            map.y0 as f32,
            map.sy as f32,
            map.edge as f32,
            state.swap_phase as f32,
            classic,
            0.0,
        ];
        let palette: Vec<[f32; 4]> = state
            .palette
            .iter()
            .map(|c| [decode(c[0]), decode(c[1]), decode(c[2]), 1.0])
            .collect();
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
        gpu.queue
            .write_buffer(&self.palette, 0, bytemuck::cast_slice(&palette));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("plzpart plasma"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(w: u32, h: u32, top_line: f64) -> PlasmaMap {
        PlasmaMap::new(
            &Framing {
                width: w,
                height: h,
            },
            top_line,
        )
    }

    #[test]
    fn a_line_is_six_tenths_of_a_pixel_wide() {
        assert!((LINE_ASPECT - 0.6).abs() < 1e-12);
    }

    #[test]
    fn landscape_shows_the_whole_band_centred_and_square() {
        let m = map(1920, 1080, REST_LINE);
        // 16:9 is narrower than 320:168, so the 320 pixels fit and more
        // lines show above and below the band.
        assert!(m.x_orig(0.0).abs() < 1e-9 && (m.x_orig(1920.0) - 320.0).abs() < 1e-9);
        assert!((m.line(540.0) - 140.0).abs() < 1e-9);
        assert!(m.line(0.0) < 0.0 && m.line(1080.0) > 280.0);
        // Square output pixels: an output pixel spans sx original pixels
        // and sy lines, and sy lines are sy · 0.6 pixel widths tall.
        assert!((m.sx - m.sy * LINE_ASPECT).abs() < 1e-12);
        assert_eq!(m.edge, 0.0);
        // The original's own aspect shows exactly the 320 × 280 band.
        let o = map(320 * 5, 168 * 5, REST_LINE);
        assert!(o.x_orig(0.0).abs() < 1e-9 && (o.x_orig(1600.0) - 320.0).abs() < 1e-9);
        assert!(o.line(0.0).abs() < 1e-9 && (o.line(840.0) - 280.0).abs() < 1e-9);
        // Wider than the band: all 280 lines, more pixels at the sides.
        let u = map(2560, 1080, REST_LINE);
        assert!(u.line(0.0).abs() < 1e-9 && (u.line(1080.0) - 280.0).abs() < 1e-9);
        assert!(u.x_orig(0.0) < 0.0 && u.x_orig(2560.0) > 320.0);
    }

    #[test]
    fn portrait_shows_the_320_pixels_and_more_lines() {
        let m = map(1080, 1920, REST_LINE);
        assert!(m.x_orig(0.0).abs() < 1e-9 && (m.x_orig(1080.0) - 320.0).abs() < 1e-9);
        assert!((m.line(960.0) - 140.0).abs() < 1e-9);
        assert!(m.line(0.0) < -300.0 && m.line(1920.0) > 580.0);
        assert!((m.sx - m.sy * LINE_ASPECT).abs() < 1e-12);
    }

    #[test]
    fn the_drop_moves_the_plasma_down_and_leaves_at_line_340() {
        for (w, h) in [(320, 180), (180, 320), (1600, 840)] {
            let rest = map(w, h, REST_LINE);
            assert_eq!(rest.edge, 0.0);
            // The edge reaches the bottom, the band's last line with it, at 340.
            let gone = map(w, h, 340.0);
            assert!((gone.edge - h as f64).abs() < 1e-9);
            assert!(gone.line(h as f64) <= 0.0);
            // The field moves rigidly with the edge, and moves down.
            let d = map(w, h, 200.0);
            assert!(d.edge > 0.0 && d.edge < h as f64);
            assert!((rest.line(rest.edge) - d.line(d.edge)).abs() < 1e-9);
            assert!(d.line(h as f64 / 2.0) < rest.line(h as f64 / 2.0));
        }
        // At the original's aspect, one line of drop is one plasma line.
        let o = map(1600, 840, REST_LINE + 56.0);
        assert!((o.edge - 56.0 * 3.0).abs() < 1e-9);
        assert!(o.line(o.edge).abs() < 1e-9);
    }
}
