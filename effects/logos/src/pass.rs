//! The three parts' GPU side (spec §4.1, §4.2, §4.6): one full-screen pass,
//! drawn single-sample into the target's resolved `view`, with a mode branch
//! (picture or jelly).
//!
//! A pass draws one part in one style. Its resources: a uniform block written
//! per draw; a storage buffer with the 256-entry 6-bit palette (classic
//! BEGLOGO and ENDLOGO: the tick's DAC, written per draw; JPLOGO classic: the
//! strip's own, written once); the picture's `R8Uint` indices (320×400, or
//! JPLOGO's 185×400 strip); for JPLOGO classic's doit ticks the 560 row
//! entries −160..399, written per draw; JPLOGO smooth's ambient backdrop
//! ([`crate::backdrop`]) with its linear sampler; and BEGLOGO's and JPLOGO's
//! smooth picture (`SmoothPicture`). ENDLOGO's pass is classic only: smooth
//! ENDLOGO draws the nuts ([`crate::nuts_pass`]).
//!
//! JPLOGO's pass also draws its picture under U2E's fade-in
//! ([`LogoPass::draw_whitened`], for [`crate::JellyPicture`]): classic through the
//! whitened DAC, smooth through the whitened palette (or art plus the same
//! addition) over a backdrop fading to black.
//!
//! The view is [`Framing::pixel_to_units`]; ENDLOGO's narrow frames slide with
//! [`slide_centre`].

use srr_core::{Framing, ROW_400, SCREEN_H, SCREEN_W, Style, slide_centre};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};
use srr_picture::{
    Input, MaskRule, Palette as PicPalette, PictureDecoder, PictureTexture, art, stage,
};
use wgpu::util::DeviceExt;

use crate::backdrop;
use crate::fade::{self, FadeC, Kind as FadeKind};
use crate::jelly::{REST_WIDTH, ROW_MIN, ROWS};
use crate::picture::{self, CROP_LEFT, HEIGHT, Picture, STRIP_BORDER, STRIP_WIDTH, WIDTH};
use crate::timeline::{JellyState, Kind, LogoState, PictureFade};

/// ENDLOGO's painted columns 12–305: units [12, 306), fitted 294 wide.
const END_PAINTED: (f64, f64) = (12.0, 306.0);
/// JPLOGO's fit: 240 × 240 units, enough for the widest jelly (224).
const JP_FIT: f64 = 240.0;
/// The jelly's centre at rest (`logos.wgsl`'s `CENTRE_X`): the settled picture spans
/// units `CENTRE_X ± (REST_WIDTH + 1)/2` = [68, 253), classic's columns 68–252.
pub const CENTRE_X: f64 = 160.5;

/// The uniform block's `vec4<f32>` slots (see `logos.wgsl`'s `U`).
const VIEW: usize = 0;
const MISC: usize = 1;
const FADE: usize = 2;
const JELLY: usize = 3;
const SIZE: usize = 4;
const BORDER: usize = 5;
const WHITEN: usize = 6;
const SLOTS: usize = 7;

/// `misc.x`: the mode.
const PICTURE: f32 = 0.0;
const JELLY_MODE: f32 = 1.0;
/// `misc.w` in jelly classic: the entry (analytic rows) or the row table.
const ENTRY: f32 = 0.0;
const TABLE: f32 = 1.0;

type Uniforms = [[f32; 4]; SLOTS];

/// `logos.wgsl`'s constants that the CPU side defines.
fn shader_prelude() -> String {
    format!(
        "const ROW_UNITS: f32 = {:?};\nconst ROW_MIN: i32 = {ROW_MIN};\nconst ROWS: i32 = {ROWS};\n\
         const REST_WIDTH: i32 = {REST_WIDTH};\nconst STRIP_WIDTH: i32 = {STRIP_WIDTH};\n\
         const STRIP_BYTES: f32 = {STRIP_WIDTH}.0;\nconst STRIP_HEIGHT: f32 = {HEIGHT}.0;\n\
         const STRIP_LEFT: f32 = {CROP_LEFT}.0;\n\
         const PICTURE_SIZE: vec2<f32> = vec2<f32>({WIDTH}.0, {HEIGHT}.0);\n",
        ROW_400 as f32,
    )
}

/// JPLOGO's frame in units: its fitted extent `(ew, eh)` and the unit at the
/// output's top edge (spec §4.1).
///
/// - Classic: the output's bottom edge is unit 240 (row 400, the floor), as
///   the original stands the picture on the screen's bottom.
/// - Smooth: the picture at rest, units 0–240, is centred
///   between the top and bottom edges. In a frame no taller than it is wide
///   the fit is 240 units tall and the two are the same frame; in a portrait
///   frame the floor is mid-frame, as much stage below it as above the
///   settled picture.
fn jp_frame(frame: &Framing, style: Style) -> (f64, f64, f64) {
    let (ew, eh) = frame.fit_inside(JP_FIT, JP_FIT);
    let top = match style {
        Style::Classic => SCREEN_H - eh,
        Style::Smooth => SCREEN_H / 2.0 - eh / 2.0,
    };
    (ew, eh, top)
}

/// `[kx, ky, cx, cy]`: an output pixel position (pixels, y down) to units
/// `(x, 0.6·row)` of the 320×400 screen, `units = p·k + c` (spec §4.1):
///
/// - BEGLOGO: `fit_inside(320, 240)` centred on (160, 120);
/// - ENDLOGO: `fit_inside(294, 240)` over the painted columns 12–305,
///   centred on x 160 where the output covers them and sliding toward their
///   centre 159 where it does not ([`slide_centre`]), y centred;
/// - JPLOGO: `fit_inside(240, 240)` centred on x 160; vertically
///   `jp_frame`: classic's bottom edge at the floor, smooth's settled
///   picture centred.
///
/// Only JPLOGO's depends on `style`.
pub fn transform(kind: Kind, frame: &Framing, style: Style) -> [f32; 4] {
    let (fit_w, fit_h) = match kind {
        Kind::Beg => (SCREEN_W, SCREEN_H),
        Kind::End => (END_PAINTED.1 - END_PAINTED.0, SCREEN_H),
        Kind::Jp => (JP_FIT, JP_FIT),
    };
    let (ew, eh) = frame.fit_inside(fit_w, fit_h);
    let cx = match kind {
        Kind::End => slide_centre(SCREEN_W / 2.0, END_PAINTED, ew),
        _ => SCREEN_W / 2.0,
    };
    let top = match kind {
        Kind::Jp => jp_frame(frame, style).2,
        _ => SCREEN_H / 2.0 - eh / 2.0,
    };
    frame.pixel_to_units((ew, eh), cx - ew / 2.0, top)
}

/// JPLOGO's entry scale `k = max(1, rows / 400)`, `rows` the rows from the
/// output's top edge down to the floor: the falling picture
/// starts just above the output and lands on the floor at tick 83 in every
/// shape. Classic's floor is the bottom edge, so `rows` is the output's
/// height in rows; smooth's centred frame has `(height + 400) / 2`.
pub fn entry_scale(frame: &Framing, style: Style) -> f64 {
    let (_, _, top) = jp_frame(frame, style);
    ((SCREEN_H - top) / ROW_400 / HEIGHT as f64).max(1.0)
}

/// JPLOGO's settled picture's rectangle in output pixels, `[x0, y0, x1, y1]` (y down): units
/// `CENTRE_X ± (REST_WIDTH + 1)/2` across and rows 0–400 down, through [`transform`]. Its
/// edges may fall between pixels and outside the output.
pub fn jelly_rect(frame: &Framing, style: Style) -> [f64; 4] {
    let [kx, ky, cx, cy] = transform(Kind::Jp, frame, style).map(f64::from);
    let half = f64::from(REST_WIDTH + 1) / 2.0;
    let px = |u: f64| (u - cx) / kx;
    let py = |u: f64| (u - cy) / ky;
    [
        px(CENTRE_X - half),
        py(0.0),
        px(CENTRE_X + half),
        py(SCREEN_H),
    ]
}

/// What `uniforms` needs beyond the state: the picture's own palette and
/// background, whether the smooth picture is hand-made art, and U2E's
/// whitening step.
struct Look<'a> {
    background: u8,
    palette: &'a [[u8; 3]; 256],
    is_art: bool,
    /// The smooth picture's scale (1: its own pixels; more for art).
    scale: u32,
    /// U2E's fade-in step over JPLOGO's picture (0: none; [`LogoPass::draw_whitened`]).
    whiten: f64,
}

/// A 6-bit palette entry in linear light.
fn linear(e: [f32; 3]) -> [f32; 3] {
    e.map(|v| srgb::decode((v / 63.0).clamp(0.0, 1.0)))
}

/// The uniform block for `state`.
fn uniforms(
    kind: Kind,
    state: &LogoState<'_>,
    frame: &Framing,
    style: Style,
    look: &Look<'_>,
) -> Uniforms {
    let mut u: Uniforms = [[0.0; 4]; SLOTS];
    u[VIEW] = transform(kind, frame, style);
    // Picture rows per output pixel, times the texture's scale. Rows are the
    // denser axis of a 320×400 picture under the isotropic fit (0.6 units a
    // row against 1 a column), so this is the footprint's larger axis
    // (sharp-pixels spec §2.3, §4) without a `max`.
    let lod = (f64::from(look.scale) * f64::from(u[VIEW][1]) / ROW_400)
        .log2()
        .max(0.0) as f32;
    let bg = look.palette[usize::from(look.background)].map(f32::from);
    let mut art_fade = (0.0, 1.0);
    let (mode, classic, phase) = match state {
        LogoState::Picture { fade } => match fade {
            PictureFade::Classic(_) => (PICTURE, 1.0, 0.0),
            PictureFade::Smooth(f) => {
                let faded = bg.map(|v| fade::apply(f.kind, f.c, f64::from(v)) as f32);
                let [r, g, b] = linear(faded);
                u[FADE] = [r, g, b, 0.0];
                if look.is_art {
                    art_fade = fade::art_fade(f.kind, f.c);
                }
                (PICTURE, 0.0, 0.0)
            }
        },
        LogoState::Jelly { jelly } => {
            let k = entry_scale(frame, style);
            match jelly {
                JellyState::Entry { s } => {
                    let off = crate::jelly::scaled_offset(*s, k);
                    u[JELLY] = [0.0, 0.0, off as f32, 0.0];
                    (JELLY_MODE, 1.0, ENTRY)
                }
                JellyState::Rows(_) => (JELLY_MODE, 1.0, TABLE),
                JellyState::Smooth(sm) => {
                    // The entry's offset moves the whole (rest) jelly up by
                    // s·k rows; xsc follows the spring's height.
                    let off = sm.s * k;
                    let xsc = (f64::from(HEIGHT as i32) - (sm.y2 - sm.y1)) / 8.0;
                    u[JELLY] = [
                        (sm.y1 - off) as f32,
                        (sm.y2 - off) as f32,
                        off as f32,
                        xsc as f32,
                    ];
                    (JELLY_MODE, 0.0, 0.0)
                }
            }
        }
    };
    u[FADE][3] = lod;
    u[MISC] = [mode, classic, f32::from(look.background), phase];
    u[SIZE] = [
        frame.width as f32,
        frame.height as f32,
        art_fade.0 as f32,
        art_fade.1 as f32,
    ];
    if kind == Kind::Jp {
        let border = look.palette[usize::from(STRIP_BORDER)].map(|v| {
            if look.whiten > 0.0 {
                fade::apply(FadeKind::Whiten, look.whiten, f64::from(v)) as f32
            } else {
                f32::from(v)
            }
        });
        let [r, g, b] = linear(border);
        u[BORDER] = [r, g, b, 0.0];
    }
    // U2E's fade-in: x, what art adds to its display value (the palette decode carries
    // it otherwise); y, the backdrop's share, which fades to black by step 32 as the
    // picture whitens (entry 0, the stage, stays black: U2E ruling U17).
    let add = if look.is_art {
        fade::art_add(FadeKind::Whiten, look.whiten)
    } else {
        0.0
    };
    let keep = 1.0 - (look.whiten / f64::from(fade::WHITEN_STEPS - 1)).clamp(0.0, 1.0);
    u[WHITEN] = [add as f32, keep as f32, 0.0, 0.0];
    u
}

/// The palette buffer's layout: one `vec4<u32>` an entry.
type Palette = [[u32; 4]; 256];

fn palette_entries(out: &mut Palette, palette: &[[u8; 3]; 256]) {
    for (o, c) in out.iter_mut().zip(palette) {
        *o = [u32::from(c[0]), u32::from(c[1]), u32::from(c[2]), 0];
    }
}

/// BEGLOGO's and JPLOGO's smooth picture: the whole 320×400 painting through
/// the enhancer, decoded at its own size, or hand-made art.
struct SmoothPicture {
    enhancer: PictureDecoder,
    picture: PictureTexture,
    /// The whole 320×400 painting (JPLOGO: with the strip's palette).
    whole: Picture,
    /// The whole picture's indices, the enhancer's input.
    index_view: wgpu::TextureView,
    /// The fade `picture` was last decoded under.
    last_fade: FadeC,
    is_art: bool,
}

impl SmoothPicture {
    /// Decodes `kind`'s whole painting (BEGLOGO's is `picture` itself) under the held fade,
    /// or loads `art`, its replacement art.
    fn new(gpu: &Gpu, kind: Kind, picture: &Picture, art: Option<&[u8]>) -> SmoothPicture {
        let name = kind.name();
        let whole = match kind {
            Kind::Jp => picture::jplogo().expect("JPLOGO's painting is embedded and decodes"),
            _ => picture.clone(),
        };
        let size = (WIDTH as u32, HEIGHT as u32);
        let art = art.map(|png| {
            PictureTexture::from_art(gpu, png, size, false, art::allowed_scales(name))
                .unwrap_or_else(|e| panic!("{name}'s replacement art is unusable: {e:#}"))
        });
        let smooth = SmoothPicture {
            enhancer: PictureDecoder::new(gpu),
            is_art: art.is_some(),
            picture: art.unwrap_or_else(|| PictureTexture::new(gpu, size)),
            index_view: index_texture(gpu, &format!("logos {name} whole"), &whole),
            whole,
            last_fade: held(),
        };
        if !smooth.is_art {
            gpu.submit("logos decode", |enc| {
                smooth.decode(gpu, enc, &PicPalette::from_6bit(&smooth.whole.palette))
            });
        }
        smooth
    }

    fn decode(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, palette: &PicPalette) {
        self.enhancer.run(
            gpu,
            enc,
            &Input {
                index: &self.index_view,
                size: (WIDTH as u32, HEIGHT as u32),
                mask: MaskRule::None,
                cutout: false,
            },
            palette,
            &self.picture,
        );
    }
}

/// The fade the smooth picture is first decoded under: the picture's own palette.
fn held() -> FadeC {
    FadeC {
        kind: FadeKind::Held,
        c: 128.0,
    }
}

/// The pass: its pipeline, uniform buffer, buffers and texture.
pub struct LogoPass {
    kind: Kind,
    style: Style,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    /// The picture's own palette; classic BEGLOGO and ENDLOGO write each
    /// tick's DAC over it.
    palette: wgpu::Buffer,
    rows: wgpu::Buffer,
    /// Per-draw scratch: classic's DAC and JPLOGO classic's row entries.
    dac: Palette,
    row_entries: Vec<[i32; 2]>,
    background: u8,
    /// The picture's own palette (JPLOGO: the strip's, which is the whole
    /// painting's too).
    own_palette: [[u8; 3]; 256],
    /// The smooth picture: BEGLOGO and JPLOGO in smooth only.
    smooth: Option<SmoothPicture>,
    runs: u32,
    /// The whitening step the palette buffer holds (classic JPLOGO; 0: its own palette).
    palette_whiten: u32,
}

impl LogoPass {
    /// Builds the pipeline and uploads `picture` (the part's 320×400
    /// picture, or JPLOGO's 185×400 strip) as an `R8Uint` texture, for
    /// drawing in `style`. Smooth BEGLOGO and JPLOGO also decode their smooth
    /// picture (JPLOGO's is the whole painting, [`picture::jplogo`]), or load
    /// `art` (a PNG replacing it; the player passes the bundled art,
    /// [`art::lookup`]), and smooth JPLOGO builds its backdrop; elsewhere the
    /// pass binds 1×1 stand-ins it never reads. ENDLOGO's pass draws in
    /// classic only: smooth ENDLOGO is the nuts ([`crate::nuts_pass`]).
    pub fn new(
        gpu: &Gpu,
        kind: Kind,
        picture: &Picture,
        style: Style,
        art: Option<&[u8]>,
    ) -> LogoPass {
        assert!(
            !(kind == Kind::End && style == Style::Smooth),
            "smooth ENDLOGO is drawn by NutsPass"
        );
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("logos"),
            source: wgpu::ShaderSource::Wgsl(
                srr_picture::shader_source(&(shader_prelude() + include_str!("logos.wgsl"))).into(),
            ),
        });
        let params =
            srr_gpu::uniform_buffer(gpu, "logos params", std::mem::size_of::<Uniforms>() as u64);
        let mut own: Palette = [[0; 4]; 256];
        palette_entries(&mut own, &picture.palette);
        let storage = |label: &str, contents: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            })
        };
        let palette = storage("logos palette", bytemuck::cast_slice(&own));
        let rows = storage("logos rows", bytemuck::cast_slice(&vec![[-1i32, 0]; ROWS]));
        let view = index_texture(gpu, "logos picture", picture);
        let smooth = (style == Style::Smooth).then(|| SmoothPicture::new(gpu, kind, picture, art));
        let runs = u32::from(smooth.as_ref().is_some_and(|s| !s.is_art));
        let backdrop = match (kind, style) {
            (Kind::Jp, Style::Smooth) => backdrop::build(picture),
            _ => stage::build(1, 1, |_, _| [0.0; 3]),
        }
        .upload(gpu, "logos backdrop");
        let sampler = stage::sampler(gpu, "logos backdrop");
        let picture_sampler = srr_picture::picture_sampler(gpu, "logos picture");
        let stand_in;
        let smooth_view = match &smooth {
            Some(s) => s.picture.view(),
            None => {
                stand_in = PictureTexture::new(gpu, (1, 1));
                stand_in.view()
            }
        };

        let read_only =
            srr_gpu::buffer_binding(wgpu::BufferBindingType::Storage { read_only: true });
        let filterable = srr_gpu::texture_2d(wgpu::TextureSampleType::Float { filterable: true });
        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let layout = srr_gpu::bind_group_layout(
            device,
            "logos",
            wgpu::ShaderStages::FRAGMENT,
            &[
                srr_gpu::buffer_binding(wgpu::BufferBindingType::Uniform),
                read_only,
                read_only,
                srr_gpu::texture_2d(wgpu::TextureSampleType::Uint),
                filterable,
                filtering,
                filterable,
                filtering,
            ],
        );
        let bind_group = srr_gpu::bind_group(
            device,
            "logos",
            &layout,
            &[
                params.as_entire_binding(),
                palette.as_entire_binding(),
                rows.as_entire_binding(),
                wgpu::BindingResource::TextureView(&view),
                wgpu::BindingResource::TextureView(&backdrop),
                wgpu::BindingResource::Sampler(&sampler),
                wgpu::BindingResource::TextureView(smooth_view),
                wgpu::BindingResource::Sampler(&picture_sampler),
            ],
        );
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("logos"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = srr_gpu::fullscreen_pipeline_in(
            device,
            "logos",
            Some(&pipeline_layout),
            &shader,
            "fs",
            COLOR_FORMAT.into(),
        );
        LogoPass {
            kind,
            style,
            pipeline,
            bind_group,
            params,
            palette,
            rows,
            dac: [[0; 4]; 256],
            row_entries: Vec::with_capacity(ROWS),
            background: picture.background,
            own_palette: picture.palette,
            smooth,
            runs,
            palette_whiten: 0,
        }
    }

    /// How many times the picture enhancer has run (construction included).
    pub fn runs(&self) -> u32 {
        self.runs
    }

    /// Draws `state` over the whole of `target.view` (single-sample). `state`
    /// comes from [`Timeline::at`](crate::timeline::Timeline::at) in the
    /// pass's own style.
    ///
    /// The uniforms, palette and rows are written with `queue.write_buffer`,
    /// so draw at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &LogoState<'_>,
        frame: &Framing,
    ) {
        self.draw_whitened(gpu, enc, target, state, frame, 0.0);
    }

    /// Draws JPLOGO's jelly `state` as [`LogoPass::draw`] does, whitened by U2E's fade-in at step
    /// `n` (0 to 33, real; [`fade::Kind::Whiten`]): classic through the DAC
    /// [`fade::whiten_classic`] at step ⌊n⌋ (entries 1–253; the stage, entry 0, stays black);
    /// smooth through the whitened palette, or for art `min(1, v + 2n/63)` on the display
    /// value, with the border whitened and the backdrop scaled to black by step 32. At n 0 it
    /// is exactly [`LogoPass::draw`].
    ///
    /// # Panics
    /// On a whitened picture state (n > 0 is JPLOGO's only).
    pub fn draw_whitened(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &LogoState<'_>,
        frame: &Framing,
        n: f64,
    ) {
        let n = if n.is_nan() {
            0.0
        } else {
            n.clamp(0.0, f64::from(fade::WHITEN_STEPS))
        };
        if n > 0.0 {
            assert!(
                matches!(state, LogoState::Jelly { .. }),
                "only JPLOGO's jelly whitens"
            );
        }
        if let (LogoState::Jelly { .. }, Style::Classic) = (state, self.style) {
            let step = n.floor() as u32;
            if step != self.palette_whiten {
                palette_entries(
                    &mut self.dac,
                    &fade::whiten_classic(&self.own_palette, step),
                );
                gpu.queue
                    .write_buffer(&self.palette, 0, bytemuck::cast_slice(&self.dac));
                self.palette_whiten = step;
            }
        }
        if let (LogoState::Jelly { .. }, Some(smooth)) = (state, self.smooth.as_mut()) {
            // The held picture is JPLOGO's own decode; a whitened one is decoded again
            // through the whitened palette, as BEGLOGO's fades are.
            let f = if n > 0.0 {
                FadeC {
                    kind: FadeKind::Whiten,
                    c: n,
                }
            } else {
                held()
            };
            if !smooth.is_art && f != smooth.last_fade {
                let pal = fade::smooth_palette(&smooth.whole, f);
                smooth.decode(gpu, enc, &PicPalette::from_6bit_f32(&pal));
                smooth.last_fade = f;
                self.runs += 1;
            }
        }
        match state {
            LogoState::Picture {
                fade: PictureFade::Classic(dac),
            } => {
                palette_entries(&mut self.dac, dac);
                gpu.queue
                    .write_buffer(&self.palette, 0, bytemuck::cast_slice(&self.dac));
            }
            LogoState::Jelly {
                jelly: JellyState::Rows(rows),
            } => {
                self.row_entries.clear();
                self.row_entries
                    .extend(rows.iter().map(|e| [i32::from(e[0]), i32::from(e[1])]));
                gpu.queue
                    .write_buffer(&self.rows, 0, bytemuck::cast_slice(&self.row_entries));
            }
            LogoState::Picture {
                fade: PictureFade::Smooth(f),
            } => {
                let smooth = self
                    .smooth
                    .as_mut()
                    .expect("a smooth picture state needs a pass built for Style::Smooth");
                // Only BEGLOGO's picture fades: JPLOGO's state is the jelly.
                if !smooth.is_art && *f != smooth.last_fade {
                    let pal = fade::smooth_palette(&smooth.whole, *f);
                    smooth.decode(gpu, enc, &PicPalette::from_6bit_f32(&pal));
                    smooth.last_fade = *f;
                    self.runs += 1;
                }
            }
            _ => {}
        }
        let look = Look {
            background: self.background,
            palette: &self.own_palette,
            is_art: self.smooth.as_ref().is_some_and(|s| s.is_art),
            scale: self.smooth.as_ref().map_or(1, |s| s.picture.scale()),
            whiten: n,
        };
        let u = uniforms(self.kind, state, frame, self.style, &look);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u));
        let mut pass = srr_gpu::clear_pass(enc, "logos", &target.view);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// `picture`'s indices as an `R8Uint` texture view.
fn index_texture(gpu: &Gpu, label: &str, picture: &Picture) -> wgpu::TextureView {
    let size = srr_gpu::extent(picture.width as u32, picture.height as u32);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &picture.pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    texture.create_view(&Default::default())
}
