//! The effect menu: a list of titles drawn with `font8x8` into a CPU RGBA image, uploaded to a
//! texture and drawn scaled (nearest) over the window.

use font8x8::legacy::BASIC_LEGACY;
use srr_gpu::Gpu;

/// Which item is selected; Up and Down wrap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuState {
    pub selected: usize,
    pub len: usize,
}

impl MenuState {
    pub fn new(len: usize) -> MenuState {
        MenuState { selected: 0, len }
    }

    pub fn down(&mut self) {
        if self.len > 0 {
            self.selected = (self.selected + 1) % self.len;
        }
    }

    pub fn up(&mut self) {
        if self.len > 0 {
            self.selected = (self.selected + self.len - 1) % self.len;
        }
    }
}

/// Width of the menu image in pixels: 40 columns of 8.
pub const IMAGE_WIDTH: u32 = 320;

const BACKGROUND: [u8; 4] = [0, 0, 0, 255];
const HEADING: [u8; 4] = [255, 255, 255, 255];
const ITEM: [u8; 4] = [150, 150, 170, 255];
const SELECTED: [u8; 4] = [255, 210, 80, 255];
const HINT: [u8; 4] = [90, 90, 100, 255];

/// The image size for a window: [`IMAGE_WIDTH`] wide, with the window's aspect, so pixels stay
/// square when scaled.
pub fn image_size(window: (u32, u32)) -> (u32, u32) {
    let h = (IMAGE_WIDTH as u64 * window.1 as u64 + window.0 as u64 / 2) / window.0.max(1) as u64;
    (IMAGE_WIDTH, h.clamp(8, 4096) as u32)
}

/// Draws the menu as tightly packed RGBA8 (sRGB-encoded) of `size`.
pub fn render_image(titles: &[&str], state: &MenuState, size: (u32, u32)) -> Vec<u8> {
    let mut img = Image::new(size);
    img.text(2, 2, "SECOND REALITY REMASTERED", HEADING);
    for (i, title) in titles.iter().enumerate() {
        let row = 5 + 2 * i as u32;
        if i == state.selected {
            img.text(2, row, ">", SELECTED);
            img.text(4, row, title, SELECTED);
        } else {
            img.text(4, row, title, ITEM);
        }
    }
    let bottom = size.1 / 8;
    img.text(
        2,
        bottom.saturating_sub(2),
        "UP/DOWN  ENTER PLAY  ESC QUIT",
        HINT,
    );
    img.pixels
}

struct Image {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Image {
    fn new((width, height): (u32, u32)) -> Image {
        Image {
            width,
            height,
            pixels: BACKGROUND.repeat((width * height) as usize),
        }
    }

    /// Writes `s` (ASCII; other characters as `?`) at text cell (`col`, `row`), clipped.
    fn text(&mut self, col: u32, row: u32, s: &str, color: [u8; 4]) {
        for (i, ch) in s.chars().enumerate() {
            let code = if ch.is_ascii() {
                ch as usize
            } else {
                b'?' as usize
            };
            let glyph = BASIC_LEGACY[code];
            let x0 = (col + i as u32) * 8;
            let y0 = row * 8;
            for (dy, bits) in glyph.iter().enumerate() {
                for dx in 0..8 {
                    if bits >> dx & 1 == 1 {
                        self.put(x0 + dx, y0 + dy as u32, color);
                    }
                }
            }
        }
    }

    fn put(&mut self, x: u32, y: u32, color: [u8; 4]) {
        if x < self.width && y < self.height {
            let i = ((y * self.width + x) * 4) as usize;
            self.pixels[i..i + 4].copy_from_slice(&color);
        }
    }
}

/// The menu texture's format for a destination view of `out`: the image holds sRGB-encoded
/// bytes, so they pass through unchanged onto a non-sRGB view, and are decoded (then re-encoded
/// by the destination) for an sRGB one.
pub fn texture_format(out: wgpu::TextureFormat) -> wgpu::TextureFormat {
    if out.is_srgb() {
        wgpu::TextureFormat::Rgba8UnormSrgb
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    }
}

/// The GPU side: one texture of the current image, drawn over the window.
pub struct MenuBlit {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    current: Option<(wgpu::BindGroup, (u32, u32))>,
    texture_format: wgpu::TextureFormat,
}

impl MenuBlit {
    /// A blit onto views of `out_format` (the swapchain's shader-encode view format).
    pub fn new(gpu: &Gpu, out_format: wgpu::TextureFormat) -> MenuBlit {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::include_wgsl!("menu.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("menu"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("menu"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("menu"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: out_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("menu"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        MenuBlit {
            pipeline,
            layout,
            sampler,
            current: None,
            texture_format: texture_format(out_format),
        }
    }

    /// Uploads a new image (RGBA8 of `size`), replacing the texture when the size changes.
    pub fn upload(&mut self, gpu: &Gpu, rgba: &[u8], size: (u32, u32)) {
        let extent = wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("menu"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.texture_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            texture.as_image_copy(),
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * 4),
                rows_per_image: Some(size.1),
            },
            extent,
        );
        let view = texture.create_view(&Default::default());
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("menu"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        self.current = Some((bind, size));
    }

    /// Records the scaled draw of the last uploaded image onto `dst` (black before any upload).
    pub fn draw(&self, enc: &mut wgpu::CommandEncoder, dst: &wgpu::TextureView) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("menu"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst,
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
        if let Some((bind, _)) = &self.current {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_moves_and_wraps() {
        let mut m = MenuState::new(3);
        m.down();
        assert_eq!(m.selected, 1);
        m.down();
        m.down();
        assert_eq!(m.selected, 0, "down from the last item goes to the first");
        m.up();
        assert_eq!(m.selected, 2, "up from the first item goes to the last");
        let mut one = MenuState::new(1);
        one.down();
        one.up();
        assert_eq!(one.selected, 0);
    }

    #[test]
    fn the_menu_bytes_are_encoded_once() {
        use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba8Unorm, Rgba8UnormSrgb};
        assert_eq!(texture_format(Bgra8Unorm), Rgba8Unorm);
        assert_eq!(texture_format(Bgra8UnormSrgb), Rgba8UnormSrgb);
    }

    #[test]
    fn the_image_keeps_the_window_aspect_and_marks_the_selection() {
        assert_eq!(image_size((1920, 1080)), (320, 180));
        assert_eq!(image_size((1080, 1920)), (320, 569));
        let size = (320, 180);
        let state = MenuState {
            selected: 1,
            len: 2,
        };
        let img = render_image(&["ONE", "TWO"], &state, size);
        assert_eq!(img.len(), 320 * 180 * 4);
        let row_has = |row: u32, color: [u8; 4]| {
            (row * 8..row * 8 + 8).any(|y| {
                (0..320).any(|x| {
                    let i = ((y * 320 + x) * 4) as usize;
                    img[i..i + 4] == color
                })
            })
        };
        assert!(row_has(5, ITEM) && !row_has(5, SELECTED));
        assert!(row_has(7, SELECTED));
    }
}
