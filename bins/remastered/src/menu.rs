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

    /// One column right (`rows` items on), if that item exists.
    pub fn right(&mut self, rows: usize) {
        if self.selected + rows < self.len {
            self.selected += rows;
        }
    }

    /// One column left (`rows` items back), if there is one.
    pub fn left(&mut self, rows: usize) {
        if self.selected >= rows {
            self.selected -= rows;
        }
    }
}

const BACKGROUND: [u8; 4] = [0, 0, 0, 255];
const HEADING: [u8; 4] = [255, 255, 255, 255];
const ITEM: [u8; 4] = [150, 150, 170, 255];
const SELECTED: [u8; 4] = [255, 210, 80, 255];
const HINT: [u8; 4] = [90, 90, 100, 255];

const HEADING_TEXT: &str = "SECOND REALITY REMASTERED";
const HINT_TEXT: &str = "ARROWS  ENTER PLAY FROM HERE  ESC QUIT";
/// Text cells around the block on every side.
const MARGIN: u32 = 2;
/// Text cells between columns.
const GAP: u32 = 3;
/// The largest image side; a tiny window still gets the whole menu, just smaller.
const MAX_SIDE: u32 = 4096;

/// Where the menu goes for one window: the image size (the window's aspect, square pixels,
/// usually an exact divisor of the window so the 8×8 font scales by a whole number), and the
/// item grid. Items run down each column, then on to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    pub size: (u32, u32),
    pub columns: u32,
    pub rows: u32,
    /// Text cells from one column's start to the next.
    pitch: u32,
    /// The block's top-left text cell.
    left: u32,
    top: u32,
    /// Text rows from the heading to the hint, inclusive of the margins.
    height: u32,
}

/// The layout that shows every title at the largest scale: it tries 1, 2, … columns and keeps
/// the one whose block scales up most in `window`; fewer columns win ties.
pub fn layout(titles: &[&str], window: (u32, u32)) -> Layout {
    let (ww, wh) = (window.0.max(1), window.1.max(1));
    let n = (titles.len() as u32).max(1);
    let longest = titles
        .iter()
        .map(|t| t.chars().count() as u32)
        .max()
        .unwrap_or(0);
    let item = 2 + longest; // "> " and the title
    let banner = HEADING_TEXT.len().max(HINT_TEXT.len()) as u32;
    let mut best: Option<(f64, u32, u32, u32, u32)> = None;
    for columns in 1..=n {
        let rows = n.div_ceil(columns);
        // A whole number of rows per column; more columns only help if they shorten them.
        if columns > 1 && n.div_ceil(columns - 1) == rows {
            continue;
        }
        let block_w = (columns * item + (columns - 1) * GAP).max(banner);
        // Heading, a blank row, the items on every other row, a blank row, the hint.
        let block_h = 2 + 2 * rows + 1;
        let (cells_w, cells_h) = (block_w + 2 * MARGIN, block_h + 2 * MARGIN);
        let scale = (ww as f64 / (cells_w * 8) as f64).min(wh as f64 / (cells_h * 8) as f64);
        if best.is_none_or(|(s, ..)| scale > s) {
            best = Some((scale, columns, rows, block_w, block_h));
        }
    }
    let (scale, columns, rows, block_w, block_h) = best.expect("at least one column");
    // Two or more window pixels per image pixel: round down to a whole number so every font
    // pixel is the same size. Below that, rounding down would halve the text, so the image just
    // fits the block and the scale stays fractional.
    let size = if scale >= 2.0 {
        let k = scale.floor() as u32;
        (ww / k, wh / k)
    } else {
        // The image keeps the window's aspect and is just big enough for the block.
        let need_w = (block_w + 2 * MARGIN) * 8;
        let need_h = (block_h + 2 * MARGIN) * 8;
        let h = (need_h as u64).max((need_w as u64 * wh as u64).div_ceil(ww as u64));
        let w = (h * ww as u64).div_ceil(wh as u64);
        (w.min(MAX_SIDE as u64) as u32, h.min(MAX_SIDE as u64) as u32)
    };
    let (cols_avail, rows_avail) = (size.0 / 8, size.1 / 8);
    Layout {
        size,
        columns,
        rows,
        pitch: item + GAP,
        left: cols_avail.saturating_sub(block_w) / 2,
        top: rows_avail.saturating_sub(block_h) / 2,
        height: block_h,
    }
}

impl Layout {
    /// The text cell of item `i`'s marker.
    fn cell(&self, i: u32) -> (u32, u32) {
        let (c, r) = (i / self.rows, i % self.rows);
        (self.left + c * self.pitch, self.top + 2 + 2 * r)
    }
}

/// Draws the menu as tightly packed RGBA8 (sRGB-encoded) of `layout.size`.
pub fn render_image(titles: &[&str], state: &MenuState, layout: &Layout) -> Vec<u8> {
    let mut img = Image::new(layout.size);
    img.text(layout.left, layout.top, HEADING_TEXT, HEADING);
    for (i, title) in titles.iter().enumerate() {
        let (col, row) = layout.cell(i as u32);
        if i == state.selected {
            img.text(col, row, ">", SELECTED);
            img.text(col + 2, row, title, SELECTED);
        } else {
            img.text(col + 2, row, title, ITEM);
        }
    }
    img.text(layout.left, layout.top + layout.height - 1, HINT_TEXT, HINT);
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

    /// Records the scaled draw of the last uploaded image into `rect` of a `dst_size`
    /// destination (black before any upload). The whole destination is cleared to black and
    /// the image fills the rectangle: all of the destination, or the letterbox of
    /// `--fullscreen --aspect`. The image is laid out at the rectangle's size, so it is drawn
    /// one to one.
    pub fn draw_in(
        &self,
        enc: &mut wgpu::CommandEncoder,
        dst: &wgpu::TextureView,
        dst_size: (u32, u32),
        rect: crate::app::Rect,
    ) {
        assert!(
            u64::from(rect.x) + u64::from(rect.width) <= u64::from(dst_size.0)
                && u64::from(rect.y) + u64::from(rect.height) <= u64::from(dst_size.1),
            "menu: {rect:?} does not fit a {dst_size:?} destination"
        );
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
        let r = rect;
        let (x, y, w, h) = (r.x as f32, r.y as f32, r.width as f32, r.height as f32);
        pass.set_viewport(x, y, w, h, 0.0, 1.0);
        pass.set_scissor_rect(r.x, r.y, r.width, r.height);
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

    /// The registry's titles, in the menu's order (the demo's, then DDSTARS).
    fn titles() -> Vec<&'static str> {
        crate::registry::EFFECTS.iter().map(|e| e.title).collect()
    }

    /// The menu reads as the demo runs: the parts in their running order, each title its part's
    /// name first, and the hidden part last and marked as playing alone.
    #[test]
    fn the_titles_are_in_demo_order_and_mark_the_hidden_part() {
        let titles = titles();
        let names: Vec<_> = crate::registry::EFFECTS.iter().map(|e| e.name).collect();
        let run: Vec<_> = remastered::sequence::RUN.iter().map(|s| s.name).collect();
        assert_eq!(names[..19], run[..]);
        assert_eq!(names[19], "ddstars");
        for (title, name) in titles.iter().zip(&names) {
            let head = title
                .split(" - ")
                .next()
                .unwrap()
                .to_lowercase()
                .replace('&', "");
            assert_eq!(head, *name, "{title}");
            assert!(title.is_ascii(), "{title}: the font is ASCII");
        }
        assert_eq!(titles[19], "DDSTARS - hidden stars (plays alone)");
        assert!(titles[..19].iter().all(|t| !t.contains("hidden")));
    }

    /// Every glyph of every title lies inside the image, and none overlap.
    fn assert_all_fit(window: (u32, u32)) -> Layout {
        let titles = titles();
        let l = layout(&titles, window);
        let (cols, rows) = (l.size.0 / 8, l.size.1 / 8);
        let mut seen = std::collections::HashSet::new();
        for (i, t) in titles.iter().enumerate() {
            let (c, r) = l.cell(i as u32);
            assert!(
                c + 2 + t.len() as u32 <= cols && r < rows,
                "{window:?}: item {i} at ({c},{r}) outside {cols}x{rows} cells"
            );
            assert!(seen.insert((c, r)), "{window:?}: item {i} overlaps another");
        }
        assert!(
            l.top + l.height <= rows,
            "{window:?}: the hint is off the bottom"
        );
        assert!(l.left + HINT_TEXT.len() as u32 <= cols);
        // The image keeps the window's aspect within a pixel.
        let aspect = window.0 as f64 / window.1 as f64;
        let got = l.size.0 as f64 / l.size.1 as f64;
        assert!(
            (got - aspect).abs() * l.size.1 as f64 <= 1.0,
            "{window:?}: {got} vs {aspect}"
        );
        l
    }

    #[test]
    fn every_item_fits_in_every_shape() {
        for window in [
            (1920, 1080),
            (3840, 2160),
            (1280, 720),
            (2560, 1080),
            (1080, 1920),
            (2160, 3840),
            (1024, 768),
            (800, 600),
            (640, 360),
            (320, 180),
            (200, 100),
            (100, 400),
            (1, 1),
        ] {
            assert_all_fit(window);
        }
    }

    #[test]
    fn wide_windows_use_columns_and_scale_by_whole_pixels() {
        let hd = assert_all_fit((1920, 1080));
        assert_eq!(1920 % hd.size.0, 0, "1080p scales by a whole number");
        assert_eq!(1080 / hd.size.1, 1920 / hd.size.0);
        assert!(1920 / hd.size.0 >= 2, "at least twice the font size");
        let ultrawide = assert_all_fit((2560, 1080));
        assert_eq!(ultrawide.columns, 2, "21:9 splits the list in two");
        let tall = assert_all_fit((1080, 1920));
        assert_eq!(tall.columns, 1, "9:16 keeps one column");
        assert!(1080 / tall.size.0 >= 3);
        let small = assert_all_fit((1280, 720));
        assert!(small.size.1 < 720, "720p still scales up, fractionally");
    }

    #[test]
    fn left_and_right_move_by_a_column() {
        let mut m = MenuState::new(20);
        m.right(10);
        assert_eq!(m.selected, 10);
        m.right(10);
        assert_eq!(m.selected, 10, "no third column");
        m.left(10);
        assert_eq!(m.selected, 0);
        m.left(10);
        assert_eq!(m.selected, 0);
        let mut odd = MenuState {
            selected: 9,
            len: 19,
        };
        odd.right(10);
        assert_eq!(odd.selected, 9, "the second column is one short");
    }

    #[test]
    fn the_image_marks_the_selection() {
        let state = MenuState {
            selected: 1,
            len: 2,
        };
        let l = layout(&["ONE", "TWO"], (1920, 1080));
        let img = render_image(&["ONE", "TWO"], &state, &l);
        let (w, h) = l.size;
        assert_eq!(img.len(), (w * h * 4) as usize);
        let row_has = |row: u32, color: [u8; 4]| {
            (row * 8..row * 8 + 8).any(|y| {
                (0..w).any(|x| {
                    let i = ((y * w + x) * 4) as usize;
                    img[i..i + 4] == color
                })
            })
        };
        let (_, r0) = l.cell(0);
        let (_, r1) = l.cell(1);
        assert!(row_has(r0, ITEM) && !row_has(r0, SELECTED));
        assert!(row_has(r1, SELECTED));
    }
}
