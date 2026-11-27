//! The windowed player: a winit `ApplicationHandler` that plays one effect, or shows the menu.
//!
//! - The surface is configured `Fifo` with a maximum frame latency of 2 and, wherever the
//!   surface allows it, drawn through a non-sRGB view ([`choose_format`]), so the tonemap shader
//!   does the sRGB encode exactly as export and the goldens do. (A surface offering only sRGB
//!   formats without view-format support falls back to the hardware encode.) A 10-bit surface
//!   format is preferred where there is one (`--bit-depth`); the tonemap's dither stays one
//!   8-bit step there unless the display is known to show 10 bits ([`dither_step`]).
//! - Each redraw takes `t` from [`Live`], renders the effect into a [`SAMPLES`]-sample MSAA [`Target`] at the
//!   picture's size, tonemaps, presents and asks for the next redraw. Presenting blocks on vsync,
//!   so this never spins. The picture is the whole surface, except with `--fullscreen --aspect`:
//!   then it is the largest rectangle of that shape, centred ([`picture_rect`]), drawn one to one
//!   with the rest of the surface cleared to black every frame.
//! - At the effect's end the clock clamps to its duration, so the last frame holds; redraws then
//!   stop until the window needs one.
//! - ESC ends the effect: back to the menu if it was shown, else quit. Closing the window quits.

use std::sync::Arc;
use std::time::Instant;

use anyhow::Context;
use srr_core::{Effect, Experiments, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, Target, Tonemap};
use srr_music::{Live, Music};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::assets;
use crate::cli::{BitDepth, DitherMode};
use crate::menu::{self, MenuBlit, MenuState};
use crate::registry::{EFFECTS, EffectEntry};

/// What the player was asked to do.
pub struct Options {
    /// Play this effect; with none, show the menu.
    pub part: Option<&'static EffectEntry>,
    /// `--aspect`, if given: the window's shape ([`DEFAULT_ASPECT`] without it), and with
    /// `fullscreen` the shape of the picture inside the display ([`picture_rect`]).
    pub aspect: Option<(u32, u32)>,
    pub fullscreen: bool,
    pub style: Style,
    /// `--experiment`: the experimental looks every effect is made with, from the menu too.
    pub experiments: Experiments,
    /// The noise the tonemap adds before the surface quantises (never in exports).
    pub dither: DitherMode,
    /// The surface's bits per channel (`--bit-depth`).
    pub bit_depth: BitDepth,
    pub no_audio: bool,
}

impl Options {
    /// The shape the picture is held to inside the surface, black bars around it: `--aspect`
    /// with `--fullscreen`. `None` (a window, or fullscreen without `--aspect`) fills the
    /// surface, whatever its shape.
    pub fn letterbox(&self) -> Option<(u32, u32)> {
        self.aspect.filter(|_| self.fullscreen)
    }
}

/// The window's shape without `--aspect`.
pub const DEFAULT_ASPECT: (u32, u32) = (16, 9);

/// A rectangle of the surface, in whole physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn origin(&self) -> (u32, u32) {
        (self.x, self.y)
    }
}

/// Where the picture goes on a `display`-sized surface.
///
/// - `aspect` `None`: the whole surface.
/// - `Some((w, h))`: the largest `w:h` rectangle that fits, centred, in whole pixels: the full
///   height (bars left and right) when the display is wider than `w:h`, else the full width
///   (bars above and below). The other side is the nearest whole pixel to the exact shape, at
///   least 1 and never more than the display; an odd bar total puts the extra pixel on the
///   right or at the bottom.
///
/// The effect is told this rectangle's size and drawn into it one to one, so the picture is
/// never scaled.
pub fn picture_rect(display: (u32, u32), aspect: Option<(u32, u32)>) -> Rect {
    let (dw, dh) = display;
    let full = Rect {
        x: 0,
        y: 0,
        width: dw,
        height: dh,
    };
    let Some((aw, ah)) = aspect else { return full };
    if aw == 0 || ah == 0 || dw == 0 || dh == 0 {
        return full;
    }
    let (dw64, dh64, aw, ah) = (u64::from(dw), u64::from(dh), u64::from(aw), u64::from(ah));
    // Round to nearest: (2·n + d) / (2·d) = floor(n/d + 1/2).
    let near = |n: u64, d: u64| (2 * n + d) / (2 * d);
    let (w, h) = if dw64 * ah >= dh64 * aw {
        (near(dh64 * aw, ah).clamp(1, dw64), dh64)
    } else {
        (dw64, near(dw64 * ah, aw).clamp(1, dh64))
    };
    let (w, h) = (w as u32, h as u32);
    Rect {
        x: (dw - w) / 2,
        y: (dh - h) / 2,
        width: w,
        height: h,
    }
}

/// The largest size at `aspect` within 80% of the monitor's logical size.
pub fn window_size(aspect: (u32, u32), monitor: (u32, u32)) -> (u32, u32) {
    let (aw, ah) = (aspect.0 as u64, aspect.1 as u64);
    let max_w = monitor.0 as u64 * 4 / 5;
    let max_h = monitor.1 as u64 * 4 / 5;
    let w = max_w.min(max_h * aw / ah).max(1);
    let h = (w * ah / aw).clamp(1, max_h.max(1));
    (w as u32, h as u32)
}

/// The surface size to configure, or `None` (skip the frame) for any zero dimension.
pub fn surface_config_for(width: u32, height: u32) -> Option<(u32, u32)> {
    (width > 0 && height > 0).then_some((width, height))
}

/// What `Surface::get_current_texture` returned, without the texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acquired {
    Success,
    Suboptimal,
    Timeout,
    Validation,
    Occluded,
    Outdated,
    Lost,
}

/// What the redraw does about an [`Acquired`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceAction {
    /// Draw and present.
    Draw,
    /// Draw, present, then reconfigure (the first `Suboptimal` since a configure).
    DrawThenReconfigure,
    /// Skip this frame and ask for another (the acquire itself waited).
    Retry,
    /// Skip and wait for the window to say it is visible again.
    Wait,
    /// Reconfigure, then ask for another frame.
    Reconfigure,
    /// Recreate the surface from the window, configure it, ask for another frame.
    Recreate,
    /// `Lost` straight after a recreate: give up rather than loop.
    Fail,
}

/// Decides each acquire's [`SurfaceAction`], remembering just enough not to loop:
/// `Lost` twice in a row fails, and `Suboptimal` reconfigures only once per configure.
#[derive(Debug, Default)]
pub struct SurfaceHealth {
    lost_last: bool,
    suboptimal_handled: bool,
}

impl SurfaceHealth {
    /// The surface was configured for a new size, after `Outdated`, or after a recreate.
    pub fn configured(&mut self) {
        self.suboptimal_handled = false;
    }

    pub fn on(&mut self, acquired: Acquired) -> SurfaceAction {
        let lost_before = std::mem::replace(&mut self.lost_last, acquired == Acquired::Lost);
        match acquired {
            Acquired::Success => SurfaceAction::Draw,
            Acquired::Suboptimal if self.suboptimal_handled => SurfaceAction::Draw,
            Acquired::Suboptimal => {
                self.suboptimal_handled = true;
                SurfaceAction::DrawThenReconfigure
            }
            Acquired::Timeout | Acquired::Validation => SurfaceAction::Retry,
            Acquired::Occluded => SurfaceAction::Wait,
            Acquired::Outdated => SurfaceAction::Reconfigure,
            Acquired::Lost if lost_before => SurfaceAction::Fail,
            Acquired::Lost => SurfaceAction::Recreate,
        }
    }
}

/// Runs the player until it quits.
pub fn run(options: Options) -> anyhow::Result<()> {
    let mut builder = EventLoop::builder();
    #[cfg(target_os = "linux")]
    if under_wsl() {
        // WSLg's compositor drops the connection ("Broken pipe") as soon as winit commits its
        // client-side decorations; its X server works. To try Wayland anyway, run with DISPLAY
        // unset (`env -u DISPLAY remastered ...`): `under_wsl` then says no and winit picks
        // Wayland from WAYLAND_DISPLAY.
        use winit::platform::x11::EventLoopBuilderExtX11;
        builder.with_x11();
    }
    let event_loop = builder.build().context("opening the event loop")?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = App {
        options,
        gfx: None,
        scene: None,
        error: None,
    };
    event_loop.run_app(&mut app).context("event loop")?;
    match app.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Whether this is WSL (whose WSLg sets `WSL_DISTRO_NAME` and serves X11 as well as Wayland).
#[cfg(target_os = "linux")]
fn under_wsl() -> bool {
    std::env::var_os("WSL_DISTRO_NAME").is_some() && std::env::var_os("DISPLAY").is_some()
}

struct App {
    options: Options,
    gfx: Option<Gfx>,
    scene: Option<Scene>,
    error: Option<anyhow::Error>,
}

/// Window, surface and the device that presents to it. `surface` is declared (so dropped)
/// before `window`.
struct Gfx {
    surface: wgpu::Surface<'static>,
    window: Arc<Window>,
    gpu: Gpu,
    config: wgpu::SurfaceConfiguration,
    /// The view format every pass writes through (from [`choose_format`]).
    view_format: wgpu::TextureFormat,
    health: SurfaceHealth,
    tonemap: Tonemap,
    menu: MenuBlit,
}

enum Scene {
    Menu {
        state: MenuState,
        /// The selection and window size the uploaded image was drawn for.
        drawn: Option<(usize, (u32, u32))>,
    },
    Playing(Box<Playing>),
}

struct Playing {
    effect: Box<dyn Effect<Gpu>>,
    /// Owns the audio stream (not `Send`), so it lives here on the main thread.
    live: Live,
    target: Target,
    /// Whether ESC goes back to the menu rather than quitting.
    from_menu: bool,
    name: &'static str,
    /// Frames presented and when the clock started, for the line printed at the end.
    frames: u64,
    started: Instant,
    reported: bool,
}

impl Playing {
    /// One stderr line: frames presented and their mean rate (a quick check of vsync pacing).
    fn report(&mut self, how: &str) {
        if !self.reported {
            self.reported = true;
            let secs = self.started.elapsed().as_secs_f64();
            eprintln!(
                "remastered: {} {how}: {} frames in {secs:.1} s ({:.1}/s), audio {}",
                self.name,
                self.frames,
                self.frames as f64 / secs.max(1e-9),
                if self.live.has_audio() { "on" } else { "off" },
            );
        }
    }
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.report("left");
    }
}

impl App {
    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        self.error = Some(error);
        event_loop.exit();
    }

    fn open(&mut self, event_loop: &ActiveEventLoop) -> anyhow::Result<Gfx> {
        let monitor = event_loop
            .primary_monitor()
            .or_else(|| event_loop.available_monitors().next());
        let logical = monitor.as_ref().map_or((1920, 1080), |m| {
            let s = m.size().to_logical::<f64>(m.scale_factor());
            (s.width.round() as u32, s.height.round() as u32)
        });
        let (w, h) = window_size(self.options.aspect.unwrap_or(DEFAULT_ASPECT), logical);
        let mut attrs = Window::default_attributes()
            .with_title("Second Reality Remastered")
            .with_inner_size(LogicalSize::new(w, h));
        if self.options.fullscreen {
            attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
        }
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .context("creating the window")?,
        );
        let instance = srr_gpu::instance();
        let surface = instance
            .create_surface(window.clone())
            .context("creating the surface")?;
        let gpu = Gpu::for_surface(instance, &surface)?;
        let size = window.inner_size();
        let (config, view_format) = surface_config(
            &gpu,
            &surface,
            size.width,
            size.height,
            self.options.bit_depth,
        )?;
        if surface_config_for(size.width, size.height).is_some() {
            surface.configure(&gpu.device, &config);
        }
        // Asked once, here on the main thread (Metal wants that); only DXGI answers.
        let display_bits = surface.display_hdr_info(&gpu.adapter).bits_per_color;
        let step = dither_step(view_format, self.options.bit_depth, display_bits);
        let i = &gpu.adapter_info;
        eprintln!(
            "remastered: {} ({:?}, {:?}); surface {:?} viewed as {:?}, {}x{} physical; \
             display bits {display_bits:?}, dither step 1/{:.0}",
            i.name,
            i.device_type,
            i.backend,
            config.format,
            view_format,
            size.width,
            size.height,
            1.0 / step
        );
        Ok(Gfx {
            tonemap: Tonemap::with_dither_step(&gpu, view_format, step),
            menu: MenuBlit::new(&gpu, view_format),
            surface,
            window,
            gpu,
            config,
            view_format,
            health: SurfaceHealth::default(),
        })
    }

    fn play(&mut self, entry: &'static EffectEntry, from_menu: bool) {
        let Some(gfx) = &self.gfx else { return };
        let mut effect = (entry.make)(self.options.style, self.options.experiments);
        let display = (gfx.config.width.max(1), gfx.config.height.max(1));
        let (w, h) = picture_rect(display, self.options.letterbox()).size();
        effect.prepare(
            &gfx.gpu,
            &Framing {
                width: w,
                height: h,
            },
        );
        let target = Target::new(&gfx.gpu, w, h, SAMPLES);
        // Start the clock last, so the time spent building pipelines does not count.
        let duration = effect.duration().seconds;
        let live = if self.options.no_audio {
            Live::silent(duration)
        } else {
            let music = assets::module(entry.music.song)
                .with_context(|| format!("no module {}", entry.music.song))
                .and_then(|bytes| Music::new(bytes, &entry.music));
            match music {
                Ok(music) => Live::start(music, duration),
                Err(e) => {
                    eprintln!("audio: {e:#}; running silent");
                    Live::silent(duration)
                }
            }
        };
        self.scene = Some(Scene::Playing(Box::new(Playing {
            effect,
            live,
            target,
            from_menu,
            name: entry.name,
            frames: 0,
            started: Instant::now(),
            reported: false,
        })));
        gfx.window.request_redraw();
    }

    fn show_menu(&mut self, state: MenuState) {
        self.scene = Some(Scene::Menu { state, drawn: None });
        if let Some(gfx) = &self.gfx {
            gfx.window.request_redraw();
        }
    }

    fn key(&mut self, event_loop: &ActiveEventLoop, key: &Key) {
        let Some(scene) = &mut self.scene else { return };
        match scene {
            Scene::Playing(p) => {
                if *key == Key::Named(NamedKey::Escape) {
                    if p.from_menu {
                        // Dropping the scene stops the music.
                        let state = MenuState::new(EFFECTS.len());
                        self.show_menu(state);
                    } else {
                        event_loop.exit();
                    }
                }
            }
            Scene::Menu { state, .. } => match key {
                Key::Named(NamedKey::Escape) => event_loop.exit(),
                Key::Named(NamedKey::ArrowDown) => state.down(),
                Key::Named(NamedKey::ArrowUp) => state.up(),
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight) => {
                    let Some(gfx) = &self.gfx else { return };
                    let size = gfx.window.inner_size();
                    let rect = picture_rect((size.width, size.height), self.options.letterbox());
                    let titles: Vec<_> = EFFECTS.iter().map(|e| e.title).collect();
                    let rows = menu::layout(&titles, rect.size()).rows as usize;
                    if *key == Key::Named(NamedKey::ArrowLeft) {
                        state.left(rows);
                    } else {
                        state.right(rows);
                    }
                }
                Key::Named(NamedKey::Enter) => {
                    let entry = &EFFECTS[state.selected];
                    self.play(entry, true);
                    return;
                }
                _ => return,
            },
        }
        if let Some(gfx) = &self.gfx {
            gfx.window.request_redraw();
        }
    }

    fn redraw(&mut self) -> anyhow::Result<()> {
        let (Some(gfx), Some(scene)) = (&mut self.gfx, &mut self.scene) else {
            return Ok(());
        };
        let size = gfx.window.inner_size();
        // A minimised or zero-sized window: skip; a Resized event brings the next redraw.
        let Some((w, h)) = surface_config_for(size.width, size.height) else {
            return Ok(());
        };
        if (w, h) != (gfx.config.width, gfx.config.height) {
            gfx.config.width = w;
            gfx.config.height = h;
            gfx.surface.configure(&gfx.gpu.device, &gfx.config);
            gfx.health.configured();
        }
        use wgpu::CurrentSurfaceTexture as C;
        let (acquired, frame) = match gfx.surface.get_current_texture() {
            C::Success(t) => (Acquired::Success, Some(t)),
            C::Suboptimal(t) => (Acquired::Suboptimal, Some(t)),
            C::Timeout => (Acquired::Timeout, None),
            C::Validation => (Acquired::Validation, None),
            C::Occluded => (Acquired::Occluded, None),
            C::Outdated => (Acquired::Outdated, None),
            C::Lost => (Acquired::Lost, None),
        };
        let action = gfx.health.on(acquired);
        let frame = match (action, frame) {
            (SurfaceAction::Draw | SurfaceAction::DrawThenReconfigure, Some(frame)) => frame,
            (SurfaceAction::Retry, _) => {
                gfx.window.request_redraw();
                return Ok(());
            }
            // Hidden: wait for `Occluded(false)` rather than spinning.
            (SurfaceAction::Wait, _) => return Ok(()),
            (SurfaceAction::Reconfigure, _) => {
                gfx.surface.configure(&gfx.gpu.device, &gfx.config);
                gfx.health.configured();
                gfx.window.request_redraw();
                return Ok(());
            }
            (SurfaceAction::Recreate, _) => {
                gfx.surface = srr_gpu::instance()
                    .create_surface(gfx.window.clone())
                    .context("recreating the lost surface")?;
                gfx.surface.configure(&gfx.gpu.device, &gfx.config);
                gfx.health.configured();
                gfx.window.request_redraw();
                return Ok(());
            }
            (SurfaceAction::Fail, _) => {
                anyhow::bail!("the surface was lost again right after it was recreated")
            }
            (SurfaceAction::Draw | SurfaceAction::DrawThenReconfigure, None) => {
                unreachable!("only Success and Suboptimal draw, and both carry a texture")
            }
        };
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(gfx.view_format),
            ..Default::default()
        });
        let gpu = &gfx.gpu;
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("remastered frame"),
            });
        let mut again = false;
        // The picture's rectangle of the surface: all of it, or the `--aspect` shape centred in
        // a fullscreen display with black bars (every pass below clears the whole surface).
        let rect = picture_rect((w, h), self.options.letterbox());
        let display = (w, h);
        match scene {
            Scene::Playing(p) => {
                let t = Time {
                    seconds: p.live.time(),
                };
                // The presented-frame count moves the noise; the menu is an 8-bit image blitted
                // as it is, so it has nothing to dither.
                let dither = self.options.dither.at(p.frames);
                let into = Placement {
                    view: &view,
                    display,
                    rect,
                };
                let p = &mut **p;
                draw_effect(
                    gpu,
                    &mut enc,
                    &mut gfx.tonemap,
                    (p.effect.as_mut(), &mut p.target),
                    &t,
                    into,
                    dither,
                );
                p.frames += 1;
                if t.seconds >= p.effect.duration().seconds {
                    // The clock holds at the end: this frame stays on screen, redrawn only when
                    // the window asks (resize, expose).
                    p.report("ended");
                } else {
                    again = true;
                }
            }
            Scene::Menu { state, drawn } => {
                let into = Placement {
                    view: &view,
                    display,
                    rect,
                };
                draw_menu(gpu, &mut enc, &mut gfx.menu, state, drawn, into);
            }
        }
        gpu.queue.submit([enc.finish()]);
        gfx.window.pre_present_notify();
        gpu.queue.present(frame);
        if action == SurfaceAction::DrawThenReconfigure {
            // Not `health.configured()`: if it stays suboptimal, it is not reconfigured again.
            gfx.surface.configure(&gpu.device, &gfx.config);
        }
        if again {
            gfx.window.request_redraw();
        }
        Ok(())
    }
}

/// Where a frame goes: the swapchain view, its size, and the picture's rectangle of it
/// ([`picture_rect`]).
#[derive(Clone, Copy)]
struct Placement<'a> {
    view: &'a wgpu::TextureView,
    display: (u32, u32),
    rect: Rect,
}

/// Renders `effect` at `t` into `target` (remade at the rectangle's size when that changed:
/// the effect is told the rectangle's size, not the display's), then tonemaps it one to one
/// into the rectangle, the rest of the view black.
fn draw_effect(
    gpu: &Gpu,
    enc: &mut wgpu::CommandEncoder,
    tonemap: &mut Tonemap,
    (effect, target): (&mut dyn Effect<Gpu>, &mut Target),
    t: &Time,
    into: Placement,
    dither: srr_gpu::Dither,
) {
    let (w, h) = into.rect.size();
    if (target.width(), target.height()) != (w, h) {
        *target = Target::new(gpu, w, h, SAMPLES);
    }
    let framing = Framing {
        width: w,
        height: h,
    };
    effect.render(gpu, target, t, &framing);
    tonemap.run_at(
        gpu,
        enc,
        target,
        into.view,
        into.display,
        into.rect.origin(),
        dither,
    );
}

/// Lays the menu out for the rectangle's size (uploading a new image when the selection or the
/// size changed since `drawn`) and blits it into the rectangle, the rest of the view black.
fn draw_menu(
    gpu: &Gpu,
    enc: &mut wgpu::CommandEncoder,
    blit: &mut MenuBlit,
    state: &MenuState,
    drawn: &mut Option<(usize, (u32, u32))>,
    into: Placement,
) {
    let size = into.rect.size();
    if *drawn != Some((state.selected, size)) {
        let titles: Vec<_> = EFFECTS.iter().map(|e| e.title).collect();
        let layout = menu::layout(&titles, size);
        let rgba = menu::render_image(&titles, state, &layout);
        blit.upload(gpu, &rgba, layout.size);
        *drawn = Some((state.selected, size));
    }
    blit.draw_in(enc, into.view, into.display, into.rect);
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gfx.is_some() {
            return;
        }
        match self.open(event_loop) {
            Ok(gfx) => self.gfx = Some(gfx),
            Err(e) => return self.fail(event_loop, e),
        }
        match self.options.part {
            Some(entry) => self.play(entry, false),
            None => self.show_menu(MenuState::new(EFFECTS.len())),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Occluded(false) => {
                if let Some(gfx) = &self.gfx {
                    gfx.window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => self.key(event_loop, &logical_key),
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw() {
                    self.fail(event_loop, e);
                }
            }
            _ => {}
        }
    }
}

/// The swapchain format and the view format to render through, from the surface's `formats`.
///
/// The view format never has the sRGB suffix, so the tonemap shader always does the encode.
///
/// - `Auto` and `Ten` take `Rgb10a2Unorm` when the surface offers it. It has no sRGB twin, so it
///   is its own view; the presentation engine shows its values as sRGB-encoded, as it does an
///   8-bit non-sRGB format's.
/// - Otherwise, and with `Eight` (which looks at the 10-bit format only when nothing else is
///   offered): an sRGB format viewed through its non-sRGB twin when `view_formats_ok`
///   (`DownlevelFlags::SURFACE_VIEW_FORMATS`), else a non-sRGB 8- or 10-bit format directly.
pub fn choose_format(
    formats: &[wgpu::TextureFormat],
    view_formats_ok: bool,
    depth: BitDepth,
) -> Option<(wgpu::TextureFormat, wgpu::TextureFormat)> {
    use wgpu::TextureFormat as F;
    let ten = (F::Rgb10a2Unorm, F::Rgb10a2Unorm);
    let has_ten = formats.contains(&F::Rgb10a2Unorm);
    if depth == BitDepth::Eight {
        let rest: Vec<F> = formats
            .iter()
            .copied()
            .filter(|f| *f != F::Rgb10a2Unorm)
            .collect();
        return choose_eight_bit(&rest, view_formats_ok).or(has_ten.then_some(ten));
    }
    if has_ten {
        return Some(ten);
    }
    choose_eight_bit(formats, view_formats_ok)
}

/// The size of the tonemap's dither for a swapchain viewed as `view_format`.
///
/// A surface that lists `Rgb10a2Unorm` need not be shown in 10 bits: DX12 lists it always, Metal
/// wherever it can be rendered to, and the desktop or the panel link may then reduce the picture
/// to 8 bits. Noise of one 10-bit step does not survive that reduction and the bands return, so
/// the 10-bit buffer gets noise of one 8-bit step unless the display is known to show 10 bits:
/// it reports `display_bits >= 10` (`Surface::display_hdr_info`, DXGI only), or the user passes
/// `--bit-depth 10`. On a true 10-bit display the 8-bit noise costs about four 10-bit steps.
pub fn dither_step(
    view_format: wgpu::TextureFormat,
    depth: BitDepth,
    display_bits: Option<u8>,
) -> f32 {
    let eight = srr_gpu::output_step(wgpu::TextureFormat::Bgra8Unorm);
    let own = srr_gpu::output_step(view_format);
    let shows_ten = match depth {
        BitDepth::Ten => true,
        BitDepth::Auto => display_bits.is_some_and(|bits| bits >= 10),
        BitDepth::Eight => false,
    };
    if shows_ten { own } else { own.max(eight) }
}

/// [`choose_format`] with no preference for 10 bits.
fn choose_eight_bit(
    formats: &[wgpu::TextureFormat],
    view_formats_ok: bool,
) -> Option<(wgpu::TextureFormat, wgpu::TextureFormat)> {
    use wgpu::TextureFormat as F;
    let display = |f: F| {
        matches!(
            f.remove_srgb_suffix(),
            F::Bgra8Unorm | F::Rgba8Unorm | F::Rgb10a2Unorm
        )
    };
    let shader_encoded = |f: &F| srr_gpu::shader_encode_format(*f);
    let srgb_viewed = formats
        .iter()
        .filter(|_| view_formats_ok)
        .find(|f| f.is_srgb() && display(**f) && shader_encoded(f) != **f)
        .map(|f| (*f, shader_encoded(f)));
    let plain = || {
        formats
            .iter()
            .find(|f| !f.is_srgb() && display(**f))
            .map(|f| (*f, *f))
    };
    // Last resort: whatever comes first (an sRGB-only surface without view formats then gets
    // the fixed-function encode the tonemap supports for sRGB destinations).
    let any = || formats.first().map(|f| (*f, *f));
    srgb_viewed.or_else(plain).or_else(any)
}

/// The swapchain configuration: the format from [`choose_format`], `Fifo`, frame latency 2.
/// Returns it with the view format to render through.
fn surface_config(
    gpu: &Gpu,
    surface: &wgpu::Surface,
    width: u32,
    height: u32,
    depth: BitDepth,
) -> anyhow::Result<(wgpu::SurfaceConfiguration, wgpu::TextureFormat)> {
    let caps = surface.get_capabilities(&gpu.adapter);
    let view_formats_ok = gpu
        .adapter
        .get_downlevel_capabilities()
        .flags
        .contains(wgpu::DownlevelFlags::SURFACE_VIEW_FORMATS);
    let (format, view_format) = choose_format(&caps.formats, view_formats_ok, depth)
        .context("the surface offers no formats")?;
    if depth == BitDepth::Ten && format != wgpu::TextureFormat::Rgb10a2Unorm {
        eprintln!(
            "remastered: --bit-depth 10: the surface offers no 10-bit format ({:?}); using {format:?}",
            caps.formats
        );
    }
    let view_formats = if view_format != format {
        vec![view_format]
    } else {
        vec![]
    };
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        color_space: wgpu::SurfaceColorSpace::Auto,
        width: width.max(1),
        height: height.max(1),
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        alpha_mode: wgpu::CompositeAlphaMode::Auto,
        view_formats,
    };
    Ok((config, view_format))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn without_an_aspect_the_picture_fills_the_display() {
        for d in [(3840, 2160), (2160, 3840), (1, 1), (1081, 7), (2560, 1080)] {
            assert_eq!(picture_rect(d, None), rect(0, 0, d.0, d.1));
        }
    }

    #[test]
    fn the_picture_is_the_largest_centred_rectangle_of_its_aspect() {
        // The display's own shape: all of it.
        assert_eq!(
            picture_rect((3840, 2160), Some((16, 9))),
            rect(0, 0, 3840, 2160)
        );
        assert_eq!(
            picture_rect((1920, 1080), Some((32, 18))),
            rect(0, 0, 1920, 1080)
        );
        // Portrait on a landscape 4K monitor: full height, 2160·9/16 = 1215 wide, centred with
        // the odd pixel of the 2625 bar total on the right.
        assert_eq!(
            picture_rect((3840, 2160), Some((9, 16))),
            rect(1312, 0, 1215, 2160)
        );
        // 4:3 on 1440p: 1920 wide, 320 each side.
        assert_eq!(
            picture_rect((2560, 1440), Some((4, 3))),
            rect(320, 0, 1920, 1440)
        );
        // 21:9 on 16:9: full width, bars above and below (3840·9/21 = 1645.7 -> 1646).
        assert_eq!(
            picture_rect((3840, 2160), Some((21, 9))),
            rect(0, 257, 3840, 1646)
        );
        // 16:9 on an ultrawide: bars left and right (1080·16/9 = 1920).
        assert_eq!(
            picture_rect((2560, 1080), Some((16, 9))),
            rect(320, 0, 1920, 1080)
        );
        // Landscape on a portrait display: bars above and below.
        assert_eq!(
            picture_rect((2160, 3840), Some((16, 9))),
            rect(0, 1312, 2160, 1215)
        );
        // 1:1.
        assert_eq!(
            picture_rect((1920, 1080), Some((1, 1))),
            rect(420, 0, 1080, 1080)
        );
    }

    #[test]
    fn odd_sizes_round_to_the_nearest_pixel_and_never_exceed_the_display() {
        // 1001·9/16 = 563.06 -> 563 wide; (1003 - 563) / 2 = 220.
        assert_eq!(
            picture_rect((1003, 1001), Some((9, 16))),
            rect(220, 0, 563, 1001)
        );
        // A 1-pixel bar total goes right, or to the bottom.
        assert_eq!(
            picture_rect((1921, 1080), Some((16, 9))),
            rect(0, 0, 1920, 1080)
        );
        assert_eq!(
            picture_rect((1920, 1081), Some((16, 9))),
            rect(0, 0, 1920, 1080)
        );
        // Extreme shapes still get a pixel.
        assert_eq!(
            picture_rect((100, 100), Some((1000, 1))),
            rect(0, 49, 100, 1)
        );
        assert_eq!(picture_rect((1, 1), Some((9, 16))), rect(0, 0, 1, 1));
        for d in [
            (1, 1),
            (7, 3),
            (3, 7),
            (1366, 768),
            (3440, 1440),
            (2160, 3840),
        ] {
            for a in [
                (16, 9),
                (9, 16),
                (4, 3),
                (1, 1),
                (21, 9),
                (64, 27),
                (3, 1000),
            ] {
                let r = picture_rect(d, Some(a));
                let what = format!("{a:?} in {d:?}: {r:?}");
                assert!(r.width >= 1 && r.height >= 1, "{what}");
                assert!(r.x + r.width <= d.0 && r.y + r.height <= d.1, "{what}");
                // One side is the display's, and the bars on the other are centred.
                assert!(r.width == d.0 || r.height == d.1, "{what}");
                assert_eq!(r.x, (d.0 - r.width) / 2, "{what}");
                assert_eq!(r.y, (d.1 - r.height) / 2, "{what}");
                // As near the asked shape as whole pixels allow: within half a pixel on the
                // side that was rounded (unless clamped to 1 or to the display).
                let (aw, ah) = (f64::from(a.0), f64::from(a.1));
                if r.height == d.1 {
                    let exact = f64::from(d.1) * aw / ah;
                    let w = f64::from(r.width);
                    assert!(
                        (w - exact).abs() <= 0.5 || w == 1.0 || r.width == d.0,
                        "{what}"
                    );
                } else {
                    let exact = f64::from(d.0) * ah / aw;
                    let h = f64::from(r.height);
                    assert!((h - exact).abs() <= 0.5 || h == 1.0, "{what}");
                }
            }
        }
    }

    #[test]
    fn only_fullscreen_with_an_aspect_letterboxes() {
        let options = |aspect, fullscreen| Options {
            part: None,
            aspect,
            fullscreen,
            style: Style::Smooth,
            experiments: Experiments::NONE,
            dither: DitherMode::Temporal,
            bit_depth: BitDepth::Auto,
            no_audio: true,
        };
        assert_eq!(options(None, false).letterbox(), None);
        assert_eq!(options(Some((9, 16)), false).letterbox(), None);
        assert_eq!(options(None, true).letterbox(), None);
        assert_eq!(options(Some((9, 16)), true).letterbox(), Some((9, 16)));
    }

    /// An 8-bit, shader-encoded destination of `size` (the player's swapchain view format).
    fn surface(gpu: &Gpu, size: (u32, u32)) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test surface"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SURFACE,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    const SURFACE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    /// Submits `enc` with a copy of `texture` and returns its pixels.
    fn read(gpu: &Gpu, enc: wgpu::CommandEncoder, texture: &wgpu::Texture) -> Vec<u8> {
        let mut ring = srr_gpu::Readback::new(gpu, texture.width(), texture.height());
        ring.submit(gpu, enc, texture, 0);
        ring.next_ready(gpu, true).expect("frame").1
    }

    /// Checks that `got` (a `display` frame) holds `want` (a `rect`-sized frame) at `rect` and
    /// opaque black everywhere else.
    fn assert_placed(got: &[u8], display: (u32, u32), want: &[u8], rect: Rect, what: &str) {
        assert_eq!(got.len(), (display.0 * display.1 * 4) as usize, "{what}");
        assert_eq!(
            want.len(),
            (rect.width * rect.height * 4) as usize,
            "{what}"
        );
        let row = (rect.width * 4) as usize;
        let mut bar_pixels = 0;
        for y in 0..display.1 {
            let line = &got[(y * display.0 * 4) as usize..((y + 1) * display.0 * 4) as usize];
            let (l, r) = ((rect.x * 4) as usize, ((rect.x + rect.width) * 4) as usize);
            let (bars, inside): (Vec<&[u8]>, Option<&[u8]>) =
                if y >= rect.y && y < rect.y + rect.height {
                    (vec![&line[..l], &line[r..]], Some(&line[l..r]))
                } else {
                    (vec![line], None)
                };
            if let Some(inside) = inside {
                let wy = (y - rect.y) as usize;
                assert!(
                    inside == &want[wy * row..(wy + 1) * row],
                    "{what}: row {y} inside the picture differs from the plain render"
                );
            }
            for bar in bars {
                for p in bar.chunks(4) {
                    assert_eq!(p, [0, 0, 0, 255], "{what}: a bar pixel in row {y}");
                    bar_pixels += 1;
                }
            }
        }
        let area = |w: u32, h: u32| u64::from(w) * u64::from(h);
        assert_eq!(
            bar_pixels as u64,
            area(display.0, display.1) - area(rect.width, rect.height),
            "{what}"
        );
    }

    /// The letterbox, headless: each part is drawn as the player draws it into a display with
    /// `--fullscreen --aspect` (`draw_effect` into `picture_rect`), and the picture inside the
    /// rectangle equals a plain render of the part at the rectangle's size (dithered or not),
    /// and the bars are exactly black.
    #[test]
    fn the_letterboxed_picture_is_the_part_rendered_at_the_rectangles_size() {
        let Some(gpu) = srr_gpu::require_adapter() else {
            return;
        };
        let find = |name| crate::registry::find(name).unwrap();
        // (part, style, seconds): smooth and classic, a 3D part and a pixel-art one.
        let parts = [
            (find("glenz"), Style::Smooth, 20.0),
            (find("rayscrl"), Style::Classic, 3.0),
            (find("tunneli"), Style::Smooth, 4.0),
        ];
        let display = (320, 180);
        for (entry, style, seconds) in parts {
            let render = |size: (u32, u32), into: Option<(u32, u32)>, aspect, dither| {
                let rect = match into {
                    Some(display) => picture_rect(display, aspect),
                    None => picture_rect(size, None),
                };
                let out = into.unwrap_or(size);
                let mut effect = (entry.make)(style, Experiments::NONE);
                let framing = Framing {
                    width: rect.width,
                    height: rect.height,
                };
                effect.prepare(&gpu, &framing);
                let mut target = Target::new(&gpu, rect.width, rect.height, SAMPLES);
                let mut tonemap = Tonemap::with_dither_step(&gpu, SURFACE, 1.0 / 255.0);
                let (texture, view) = surface(&gpu, out);
                let mut enc = gpu.device.create_command_encoder(&Default::default());
                let placement = Placement {
                    view: &view,
                    display: out,
                    rect,
                };
                draw_effect(
                    &gpu,
                    &mut enc,
                    &mut tonemap,
                    (effect.as_mut(), &mut target),
                    &Time { seconds },
                    placement,
                    dither,
                );
                (read(&gpu, enc, &texture), rect)
            };
            for aspect in [(9, 16), (21, 9), (4, 3), (16, 9)] {
                for dither in [srr_gpu::Dither::Off, srr_gpu::Dither::On { phase: 5 }] {
                    let what = format!("{} {style:?} {aspect:?} {dither:?}", entry.name);
                    let (got, rect) = render(display, Some(display), Some(aspect), dither);
                    let (want, _) = render(rect.size(), None, None, dither);
                    // A frame with a picture in it, so the comparison means something.
                    let lit = want.chunks(4).filter(|p| p[..3] != [0, 0, 0]).count();
                    assert!(lit * 20 > want.len() / 4, "{what}: only {lit} lit pixels");
                    assert_placed(&got, display, &want, rect, &what);
                }
            }
        }
    }

    /// The menu in the letterbox: laid out for the rectangle, blitted one to one, bars black.
    #[test]
    fn the_letterboxed_menu_is_the_menu_at_the_rectangles_size() {
        let Some(gpu) = srr_gpu::require_adapter() else {
            return;
        };
        let draw = |out: (u32, u32), rect: Rect| {
            let mut blit = MenuBlit::new(&gpu, SURFACE);
            let mut state = MenuState::new(EFFECTS.len());
            state.down();
            let mut drawn = None;
            let (texture, view) = surface(&gpu, out);
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            let placement = Placement {
                view: &view,
                display: out,
                rect,
            };
            draw_menu(&gpu, &mut enc, &mut blit, &state, &mut drawn, placement);
            assert_eq!(drawn, Some((1, rect.size())));
            read(&gpu, enc, &texture)
        };
        for (display, aspect) in [
            ((640, 360), (9, 16)),
            ((640, 360), (21, 9)),
            ((360, 640), (16, 9)),
            ((641, 359), (4, 3)),
        ] {
            let rect = picture_rect(display, Some(aspect));
            let got = draw(display, rect);
            let want = draw(rect.size(), picture_rect(rect.size(), None));
            assert_placed(
                &got,
                display,
                &want,
                rect,
                &format!("menu {aspect:?} in {display:?}"),
            );
        }
    }

    #[test]
    fn window_size_keeps_aspect_within_the_monitor() {
        assert_eq!(window_size((16, 9), (1920, 1080)), (1536, 864));
        assert_eq!(window_size((9, 16), (1920, 1080)), (486, 864));
        assert_eq!(window_size((4, 3), (1080, 1920)), (864, 648));
    }

    #[test]
    fn the_swapchain_is_always_shader_encoded() {
        use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgba16Float};
        // Today's 8-bit choices, which `--bit-depth 8` keeps and `auto` falls back to.
        for depth in [BitDepth::Auto, BitDepth::Eight, BitDepth::Ten] {
            // sRGB storage viewed as its non-sRGB twin, where views are allowed.
            let both = [Bgra8UnormSrgb, Bgra8Unorm];
            assert_eq!(
                choose_format(&both, true, depth),
                Some((Bgra8UnormSrgb, Bgra8Unorm))
            );
            // Without SURFACE_VIEW_FORMATS (Dozen): the non-sRGB format itself.
            assert_eq!(
                choose_format(&both, false, depth),
                Some((Bgra8Unorm, Bgra8Unorm))
            );
            // A float swapchain is not encoded by the presentation engine; prefer 8-bit.
            assert_eq!(
                choose_format(&[Rgba16Float, Bgra8Unorm], false, depth),
                Some((Bgra8Unorm, Bgra8Unorm))
            );
            assert_eq!(choose_format(&[], true, depth), None);
        }
    }

    #[test]
    fn ten_bits_are_preferred_where_the_surface_offers_them() {
        use wgpu::TextureFormat::{Bgra8Unorm, Bgra8UnormSrgb, Rgb10a2Unorm, Rgba16Float};
        let ten = Some((Rgb10a2Unorm, Rgb10a2Unorm));
        // What Vulkan and DX12 surfaces list, 10-bit last.
        let surface = [Bgra8UnormSrgb, Bgra8Unorm, Rgba16Float, Rgb10a2Unorm];
        for views in [true, false] {
            // The 10-bit format has no sRGB twin: it is its own view, and the shader encodes.
            assert_eq!(choose_format(&surface, views, BitDepth::Auto), ten);
            assert_eq!(choose_format(&surface, views, BitDepth::Ten), ten);
        }
        // `--bit-depth 8`: as before 10-bit was preferred.
        assert_eq!(
            choose_format(&surface, true, BitDepth::Eight),
            Some((Bgra8UnormSrgb, Bgra8Unorm))
        );
        assert_eq!(
            choose_format(&surface, false, BitDepth::Eight),
            Some((Bgra8Unorm, Bgra8Unorm))
        );
        // 8 keeps off the 10-bit format even where only a hardware-encoded 8-bit one is left,
        // and takes it only when there is nothing else.
        assert_eq!(
            choose_format(&[Bgra8UnormSrgb, Rgb10a2Unorm], false, BitDepth::Eight),
            Some((Bgra8UnormSrgb, Bgra8UnormSrgb))
        );
        assert_eq!(
            choose_format(&[Bgra8UnormSrgb, Rgb10a2Unorm], false, BitDepth::Auto),
            ten
        );
        assert_eq!(choose_format(&[Rgb10a2Unorm], false, BitDepth::Eight), ten);
        assert_eq!(srr_gpu::output_step(Rgb10a2Unorm), 1.0 / 1023.0);
        assert_eq!(srr_gpu::shader_encode_format(Rgb10a2Unorm), Rgb10a2Unorm);
    }

    #[test]
    fn the_dither_is_an_eight_bit_step_unless_the_display_is_known_to_show_ten() {
        use wgpu::TextureFormat::{Bgra8Unorm, Rgb10a2Unorm, Rgba8Unorm};
        let (eight, ten) = (1.0 / 255.0, 1.0 / 1023.0);
        // A surface listing the 10-bit format says nothing of the display (DX12 and Metal list
        // it always): `auto` keeps the noise that survives a later reduction to 8 bits.
        assert_eq!(dither_step(Rgb10a2Unorm, BitDepth::Auto, None), eight);
        assert_eq!(dither_step(Rgb10a2Unorm, BitDepth::Auto, Some(8)), eight);
        assert_eq!(dither_step(Rgb10a2Unorm, BitDepth::Auto, Some(6)), eight);
        // The display reports 10 bits or more (DXGI), or the user says so.
        assert_eq!(dither_step(Rgb10a2Unorm, BitDepth::Auto, Some(10)), ten);
        assert_eq!(dither_step(Rgb10a2Unorm, BitDepth::Auto, Some(12)), ten);
        for bits in [None, Some(8), Some(10)] {
            assert_eq!(dither_step(Rgb10a2Unorm, BitDepth::Ten, bits), ten);
            // `8` on a surface with nothing but the 10-bit format is still for 8 bits.
            assert_eq!(dither_step(Rgb10a2Unorm, BitDepth::Eight, bits), eight);
            // An 8-bit surface has 8-bit noise whatever is asked or reported.
            for depth in [BitDepth::Auto, BitDepth::Eight, BitDepth::Ten] {
                assert_eq!(dither_step(Bgra8Unorm, depth, bits), eight);
                assert_eq!(dither_step(Rgba8Unorm, depth, bits), eight);
            }
        }
    }

    #[test]
    fn a_lost_surface_is_recreated_once_then_fails() {
        let mut h = SurfaceHealth::default();
        assert_eq!(h.on(Acquired::Lost), SurfaceAction::Recreate);
        h.configured();
        assert_eq!(h.on(Acquired::Lost), SurfaceAction::Fail);
        let mut h = SurfaceHealth::default();
        assert_eq!(h.on(Acquired::Lost), SurfaceAction::Recreate);
        h.configured();
        assert_eq!(h.on(Acquired::Success), SurfaceAction::Draw);
        assert_eq!(
            h.on(Acquired::Lost),
            SurfaceAction::Recreate,
            "not in a row"
        );
        assert_eq!(h.on(Acquired::Outdated), SurfaceAction::Reconfigure);
        assert_eq!(h.on(Acquired::Occluded), SurfaceAction::Wait);
        assert_eq!(h.on(Acquired::Timeout), SurfaceAction::Retry);
        assert_eq!(h.on(Acquired::Validation), SurfaceAction::Retry);
    }

    #[test]
    fn suboptimal_reconfigures_once_per_configure() {
        let mut h = SurfaceHealth::default();
        assert_eq!(
            h.on(Acquired::Suboptimal),
            SurfaceAction::DrawThenReconfigure
        );
        assert_eq!(h.on(Acquired::Suboptimal), SurfaceAction::Draw);
        assert_eq!(h.on(Acquired::Success), SurfaceAction::Draw);
        assert_eq!(h.on(Acquired::Suboptimal), SurfaceAction::Draw);
        h.configured();
        assert_eq!(
            h.on(Acquired::Suboptimal),
            SurfaceAction::DrawThenReconfigure
        );
    }

    #[test]
    fn a_zero_sized_surface_is_skipped() {
        assert_eq!(surface_config_for(0, 720), None);
        assert_eq!(surface_config_for(1280, 0), None);
        assert_eq!(surface_config_for(1280, 720), Some((1280, 720)));
    }
}
