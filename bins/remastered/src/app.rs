//! The windowed player: a winit `ApplicationHandler` that plays the demo (or a stretch of it, or
//! one part), or shows the menu ([`Flow`] decides which; spec
//! `2026-11-29-demo-sequence-design.md` §6).
//!
//! - A demo run is one audio stream over the run's songs ([`Live::start_runs`]); its time picks
//!   the part on screen and its local time ([`Sequence::at`]). The next part is made ready on
//!   the [`Preloader`]'s worker while the current one plays and swapped in at its boundary; if it
//!   is late, the current part's last frame holds until it arrives. The finished part is dropped
//!   on the worker.
//! - A `--part` run is one effect over its own music, as before.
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
//! - At a `--part` effect's end the clock clamps to its duration, so the last frame holds;
//!   redraws then stop until the window needs one. At a demo run's end the menu shows.
//! - ESC while playing shows the menu; ESC in the menu quits. Enter plays the demo from the
//!   selected item on. Closing the window quits.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use anyhow::Context;
use remastered::preload::{self, BoxedEffect, Preloader, Ready, Request};
use remastered::sequence::Sequence;
use srr_core::{Effect, Framing, Style, Time, tick_seconds};
use srr_gpu::{Gpu, SAMPLES, Target, Tonemap};
use srr_music::{Live, Music, Playlist};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::assets;
use crate::cli::{BitDepth, DitherMode};
use crate::flow::{Command, Flow};
use crate::menu::{self, MenuBlit, MenuState};
use crate::registry::{EFFECTS, EffectEntry};

/// What the player plays first.
#[derive(Clone, Copy)]
pub enum Begin {
    /// `--part`: this part only.
    Part(&'static EffectEntry),
    /// The demo from this part on (`--start`, else the first part).
    Demo(&'static EffectEntry),
}

/// What the player was asked to do.
pub struct Options {
    pub begin: Begin,
    /// `--aspect`, if given: the window's shape ([`DEFAULT_ASPECT`] without it), and with
    /// `fullscreen` the shape of the picture inside the display ([`picture_rect`]).
    pub aspect: Option<(u32, u32)>,
    pub fullscreen: bool,
    pub style: Style,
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
    /// `Lost` straight after a recreate, or a validation error: give up rather than loop.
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
            Acquired::Timeout => SurfaceAction::Retry,
            Acquired::Validation => SurfaceAction::Fail,
            Acquired::Occluded => SurfaceAction::Wait,
            Acquired::Outdated => SurfaceAction::Reconfigure,
            Acquired::Lost if lost_before => SurfaceAction::Fail,
            Acquired::Lost => SurfaceAction::Recreate,
        }
    }
}

/// The first GPU error of the window's device: an uncaptured validation or out-of-memory error
/// (from this thread or the preload worker), or the device lost. Kept for the next redraw to fail
/// with, where wgpu's default handler would panic.
#[derive(Clone, Default)]
struct GpuFault(Arc<Mutex<Option<String>>>);

impl GpuFault {
    fn watch(device: &wgpu::Device) -> GpuFault {
        let fault = GpuFault::default();
        let f = fault.clone();
        device.on_uncaptured_error(Arc::new(move |e| f.set(format!("GPU error: {e}"))));
        let f = fault.clone();
        device.set_device_lost_callback(move |reason, message| {
            f.set(format!("GPU device lost ({reason:?}): {message}"));
        });
        fault
    }

    fn set(&self, what: String) {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        slot.get_or_insert(what);
    }

    fn take(&self) -> Option<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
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
    let flow = match options.begin {
        Begin::Part(entry) => Flow::part(item_of(entry.name)),
        Begin::Demo(entry) => Flow::demo(item_of(entry.name)),
    };
    let mut app = App {
        options,
        gfx: None,
        flow,
        scene: None,
        runs: 0,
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

/// The menu item (index into [`EFFECTS`]) of a registered part.
fn item_of(name: &str) -> usize {
    EFFECTS
        .iter()
        .position(|e| e.name == name)
        .expect("a registered part")
}

struct App {
    options: Options,
    gfx: Option<Gfx>,
    flow: Flow,
    scene: Option<Scene>,
    /// Runs started so far: the number the preloads of the current one carry.
    runs: u64,
    error: Option<anyhow::Error>,
}

/// Window, surface and the device that presents to it. `preloader` is declared first, so its
/// worker is joined before anything else goes; `surface` before `window`.
struct Gfx {
    preloader: Preloader,
    surface: wgpu::Surface<'static>,
    window: Arc<Window>,
    gpu: Arc<Gpu>,
    config: wgpu::SurfaceConfiguration,
    /// The view format every pass writes through (from [`choose_format`]).
    view_format: wgpu::TextureFormat,
    health: SurfaceHealth,
    fault: GpuFault,
    tonemap: Tonemap,
    menu: MenuBlit,
}

enum Scene {
    /// The menu; its selection is the flow's.
    Menu {
        /// The selection and window size the uploaded image was drawn for.
        drawn: Option<(usize, (u32, u32))>,
    },
    Playing(Box<Playing>),
}

struct Playing {
    effect: BoxedEffect,
    /// Owns the audio stream (not `Send`), so it lives here on the main thread.
    live: Live,
    target: Target,
    /// A demo run's sequence and preloads; `None` for `--part`.
    demo: Option<Demo>,
    /// What the report calls the run.
    name: String,
    /// Frames presented and when the clock started, for the line printed at the end.
    frames: u64,
    started: Instant,
    reported: bool,
    pacing: Pacing,
}

/// A demo run: which segment is on screen and the next one's preload.
struct Demo {
    run: u64,
    seq: Sequence,
    /// The segment `Playing::effect` is.
    segment: usize,
    /// The segment last asked of the preloader and the size it was asked at, and what came
    /// back for it.
    asked: Option<(usize, (u32, u32))>,
    next: Option<Ready>,
}

impl Demo {
    /// Keeps a finished part if it is the one asked for, at the size asked; anything else (a
    /// run left for the menu, a part asked again at another size) goes to the worker to drop.
    fn receive(&mut self, ready: Ready, preloader: &Preloader) {
        let size = (ready.target.width(), ready.target.height());
        if ready.run == self.run && self.asked == Some((ready.segment, size)) && self.next.is_none()
        {
            self.next = Some(ready);
        } else {
            preloader.discard((ready.effect, ready.target));
        }
    }
}

/// The intervals between presented frames: the longest, and the longest of the few frames
/// around each part change (the change's frame and the two after it).
#[derive(Debug, Default)]
struct Pacing {
    last: Option<Instant>,
    longest: f64,
    at_changes: f64,
    /// Frames still counted as "at a change".
    watch: u32,
}

impl Pacing {
    fn presented(&mut self, now: Instant) {
        if let Some(last) = self.last {
            let dt = now.duration_since(last).as_secs_f64();
            self.longest = self.longest.max(dt);
            if self.watch > 0 {
                self.at_changes = self.at_changes.max(dt);
            }
        }
        self.watch = self.watch.saturating_sub(1);
        self.last = Some(now);
    }

    fn changed(&mut self) {
        self.watch = 3;
    }
}

impl Playing {
    /// One stderr line: frames presented, their mean rate (a quick check of vsync pacing) and
    /// the longest interval between two, overall and at part changes.
    fn report(&mut self, how: &str) {
        if !self.reported {
            self.reported = true;
            let secs = self.started.elapsed().as_secs_f64();
            let changes = match &self.demo {
                Some(_) => format!(", {:.1} ms at part changes", self.pacing.at_changes * 1e3),
                None => String::new(),
            };
            eprintln!(
                "remastered: {} {how}: {} frames in {secs:.1} s ({:.1}/s), longest frame \
                 {:.1} ms{changes}, audio {}",
                self.name,
                self.frames,
                self.frames as f64 / secs.max(1e-9),
                self.pacing.longest * 1e3,
                if self.live.has_audio() { "on" } else { "off" },
            );
        }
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
            // Made at the monitor's size: under X11 the fullscreen comes only once the window is
            // mapped, and the first part is prepared at the surface's first size (spec §8.3).
            if let Some(m) = &monitor {
                attrs = attrs.with_inner_size(m.size());
            }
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
        let fault = GpuFault::watch(&gpu.device);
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
        let gpu = Arc::new(gpu);
        Ok(Gfx {
            preloader: Preloader::new(gpu.clone()).context("starting the preload thread")?,
            tonemap: Tonemap::with_dither_step(&gpu, view_format, step),
            menu: MenuBlit::new(&gpu, view_format),
            surface,
            window,
            gpu,
            config,
            view_format,
            health: SurfaceHealth::default(),
            fault,
        })
    }

    /// The picture's size in the surface as it is now configured.
    fn picture_size(&self, gfx: &Gfx) -> (u32, u32) {
        let display = (gfx.config.width.max(1), gfx.config.height.max(1));
        picture_rect(display, self.options.letterbox()).size()
    }

    /// `--part`: `entry` alone, over its own music, exactly as before.
    fn play_part(&mut self, entry: &'static EffectEntry) {
        let Some(gfx) = &self.gfx else { return };
        let mut effect = (entry.make)(self.options.style);
        let (w, h) = self.picture_size(gfx);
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
            demo: None,
            name: entry.name.to_string(),
            frames: 0,
            started: Instant::now(),
            reported: false,
            pacing: Pacing::default(),
        })));
        gfx.window.request_redraw();
    }

    /// The demo from item `from` on (DDSTARS alone): one audio stream over its songs, its
    /// first part made here, the next asked of the preloader.
    fn play_demo(&mut self, from: usize) {
        let Some(gfx) = &self.gfx else { return };
        let seq = Sequence::from_start(EFFECTS[from].name).expect("every item starts a run");
        let first = seq.segments[0].name;
        self.runs += 1;
        let size = self.picture_size(gfx);
        let request = |segment: usize, spare| Request {
            run: self.runs,
            segment,
            entry: crate::registry::find(seq.segments[segment].name).expect("registered"),
            style: self.options.style,
            size,
            first: Time { seconds: 0.0 },
            spare,
        };
        let (effect, target) = preload::make_ready(&gfx.gpu, request(0, None));
        // The second target, made here before the clock starts; the run's parts pass the two
        // back and forth (`Request::spare`).
        let asked = (seq.segments.len() > 1).then(|| {
            let spare = Target::new(&gfx.gpu, size.0, size.1, SAMPLES);
            gfx.preloader.request(request(1, Some(spare)));
            (1, size)
        });
        // Every run's song is made before the stream starts (spec §6.2); the clock starts last.
        let duration = seq.seconds();
        let live = if self.options.no_audio {
            Live::silent(duration)
        } else {
            match demo_playlist(&seq) {
                Ok(playlist) => Live::start_runs(playlist, duration),
                Err(e) => {
                    eprintln!("audio: {e:#}; running silent");
                    Live::silent(duration)
                }
            }
        };
        let name = match seq.segments.len() {
            1 => first.to_string(),
            _ => format!("the demo from {first}"),
        };
        self.scene = Some(Scene::Playing(Box::new(Playing {
            effect,
            live,
            target,
            demo: Some(Demo {
                run: self.runs,
                seq,
                segment: 0,
                asked,
                next: None,
            }),
            name,
            frames: 0,
            started: Instant::now(),
            reported: false,
            pacing: Pacing::default(),
        })));
        gfx.window.request_redraw();
    }

    /// Stops what plays (its effects dropped on the worker) and shows the flow's menu.
    fn show_menu(&mut self) {
        if !matches!(self.flow, Flow::Menu(_)) {
            return;
        }
        self.leave_playing();
        self.scene = Some(Scene::Menu { drawn: None });
        if let Some(gfx) = &self.gfx {
            gfx.window.request_redraw();
        }
    }

    /// Ends the scene if it is a run: the report, the music stopped, the effects to the worker.
    fn leave_playing(&mut self) {
        if let Some(Scene::Playing(p)) = self.scene.take() {
            let mut p = *p;
            p.report("left");
            let Playing {
                effect,
                target,
                demo,
                ..
            } = p;
            if let Some(gfx) = &self.gfx {
                gfx.preloader.discard((effect, target));
                if let Some(next) = demo.and_then(|d| d.next) {
                    gfx.preloader.discard((next.effect, next.target));
                }
            }
        }
    }

    /// Carries out what the flow decided.
    fn obey(&mut self, event_loop: &ActiveEventLoop, command: Command) {
        match command {
            Command::Stay => {}
            Command::Play { from } => self.play_demo(from),
            Command::ShowMenu => self.show_menu(),
            Command::Quit => {
                self.leave_playing();
                event_loop.exit();
            }
        }
    }

    fn key(&mut self, event_loop: &ActiveEventLoop, key: &Key) {
        let command = match key {
            Key::Named(NamedKey::Escape) => self.flow.escape(EFFECTS.len()),
            Key::Named(NamedKey::Enter) => self.flow.enter(),
            Key::Named(
                NamedKey::ArrowDown
                | NamedKey::ArrowUp
                | NamedKey::ArrowLeft
                | NamedKey::ArrowRight,
            ) => {
                let rows = self.gfx.as_ref().map(|gfx| {
                    let size = gfx.window.inner_size();
                    let rect = picture_rect((size.width, size.height), self.options.letterbox());
                    let titles: Vec<_> = EFFECTS.iter().map(|e| e.title).collect();
                    menu::layout(&titles, rect.size()).rows as usize
                });
                let Some(state) = self.flow.menu_mut() else {
                    return;
                };
                match key {
                    Key::Named(NamedKey::ArrowDown) => state.down(),
                    Key::Named(NamedKey::ArrowUp) => state.up(),
                    Key::Named(NamedKey::ArrowLeft) => state.left(rows.unwrap_or(1)),
                    _ => state.right(rows.unwrap_or(1)),
                }
                if let Some(gfx) = &self.gfx {
                    gfx.window.request_redraw();
                }
                return;
            }
            _ => return,
        };
        self.obey(event_loop, command);
    }

    /// Draws and presents one frame; returns what the flow decided if the run ended.
    fn redraw(&mut self) -> anyhow::Result<Command> {
        let (Some(gfx), Some(scene)) = (&mut self.gfx, &mut self.scene) else {
            return Ok(Command::Stay);
        };
        if let Some(e) = gfx.fault.take() {
            anyhow::bail!(e);
        }
        let size = gfx.window.inner_size();
        // A minimised or zero-sized window: skip; a Resized event brings the next redraw.
        let Some((w, h)) = surface_config_for(size.width, size.height) else {
            return Ok(Command::Stay);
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
                return Ok(Command::Stay);
            }
            // Hidden: wait for `Occluded(false)` rather than spinning.
            (SurfaceAction::Wait, _) => return Ok(Command::Stay),
            (SurfaceAction::Reconfigure, _) => {
                gfx.surface.configure(&gfx.gpu.device, &gfx.config);
                gfx.health.configured();
                gfx.window.request_redraw();
                return Ok(Command::Stay);
            }
            (SurfaceAction::Recreate, _) => {
                gfx.surface = srr_gpu::instance()
                    .create_surface(gfx.window.clone())
                    .context("recreating the lost surface")?;
                gfx.surface.configure(&gfx.gpu.device, &gfx.config);
                gfx.health.configured();
                gfx.window.request_redraw();
                return Ok(Command::Stay);
            }
            (SurfaceAction::Fail, _) => {
                let why = gfx.fault.take().unwrap_or_else(|| {
                    "the surface was lost again right after it was recreated".into()
                });
                anyhow::bail!(why)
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
        let mut ended = false;
        // The picture's rectangle of the surface: all of it, or the `--aspect` shape centred in
        // a fullscreen display with black bars (every pass below clears the whole surface).
        let rect = picture_rect((w, h), self.options.letterbox());
        let display = (w, h);
        match scene {
            Scene::Playing(p) => {
                let p = &mut **p;
                let (t, changed) = match p.demo.is_some() {
                    // `--part`: the clock is the part's time, as before.
                    false => (
                        Time {
                            seconds: p.live.time(),
                        },
                        None,
                    ),
                    true => {
                        let size = rect.size();
                        let seconds = p.live.time();
                        match step_demo(p, &gfx.preloader, self.options.style, size, seconds) {
                            Step::Show(t, changed) => (t, changed),
                            Step::Ended(t) => {
                                ended = true;
                                (t, None)
                            }
                        }
                    }
                };
                if let Some(name) = changed {
                    self.flow.part_changed(item_of(name));
                    p.pacing.changed();
                }
                // The presented-frame count moves the noise; the menu is an 8-bit image blitted
                // as it is, so it has nothing to dither.
                let dither = self.options.dither.at(p.frames);
                let into = Placement {
                    view: &view,
                    display,
                    rect,
                };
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
                if ended {
                    p.report("ended");
                } else if p.demo.is_none() && t.seconds >= p.effect.duration().seconds {
                    // The clock holds at the end: this frame stays on screen, redrawn only when
                    // the window asks (resize, expose).
                    p.report("ended");
                } else {
                    again = true;
                }
            }
            Scene::Menu { drawn } => {
                let into = Placement {
                    view: &view,
                    display,
                    rect,
                };
                let state = match &self.flow {
                    Flow::Menu(state) => *state,
                    _ => MenuState::new(EFFECTS.len()),
                };
                draw_menu(gpu, &mut enc, &mut gfx.menu, &state, drawn, into);
            }
        }
        gpu.queue.submit([enc.finish()]);
        gfx.window.pre_present_notify();
        gpu.queue.present(frame);
        if action == SurfaceAction::DrawThenReconfigure {
            // Not `health.configured()`: if it stays suboptimal, it is not reconfigured again.
            gfx.surface.configure(&gpu.device, &gfx.config);
        }
        if let Scene::Playing(p) = scene {
            p.pacing.presented(Instant::now());
        }
        if again {
            gfx.window.request_redraw();
        }
        Ok(if ended {
            self.flow.ended(EFFECTS.len())
        } else {
            Command::Stay
        })
    }
}

/// The music of a demo run as one playlist: its runs back to back, each for the frames the
/// export gives it and dropping its lead where the export does, the last playing on (spec §6.2,
/// §8.1).
fn demo_playlist(seq: &Sequence) -> anyhow::Result<Playlist> {
    let runs = remastered::export::music_runs(seq, seq.seconds())?;
    let last = runs.len().saturating_sub(1);
    let mut playlist = Vec::with_capacity(runs.len());
    for (k, run) in runs.into_iter().enumerate() {
        let mut music = Music::new(run.module, &run.start)?;
        if run.drop_lead {
            music.discard_pending();
        }
        playlist.push((music, (k != last).then_some(run.frames)));
    }
    Ok(Playlist::new(playlist))
}

/// The keys a held press does not repeat: ESC and Enter change what plays.
fn is_once_key(key: &Key) -> bool {
    matches!(key, Key::Named(NamedKey::Escape | NamedKey::Enter))
}

/// What a demo run shows this frame.
enum Step {
    /// The effect on screen at this local time; the part's name if it just came on.
    Show(Time, Option<&'static str>),
    /// The run is over: its last frame, at this local time.
    Ended(Time),
}

/// The local time of segment `segment`'s last frame in the run (where it is cut, or its own
/// last tick when it is held).
fn last_local(seq: &Sequence, segment: usize) -> Time {
    let end = seq.segments[segment].end;
    let at = tick_seconds(end).next_down();
    seq.at(at)
        .filter(|m| m.segment == segment)
        .map_or(Time { seconds: 0.0 }, |m| m.local)
}

/// Advances a demo run to `seconds`, the audio's time: takes what the worker finished, swaps in
/// the next part at its boundary (the finished one to the worker), asks for the one after, and
/// gives the time to draw at. A part that is not ready yet leaves the current one on its last
/// frame. A part made, or being made, at another size than the picture's `size` (a resize, or a
/// fullscreen that came after the run started) is asked again at `size` (spec §8.3).
fn step_demo(
    p: &mut Playing,
    preloader: &Preloader,
    style: Style,
    size: (u32, u32),
    seconds: f64,
) -> Step {
    let d = p.demo.as_mut().expect("a demo run");
    while let Some(ready) = preloader.try_take() {
        d.receive(ready, preloader);
    }
    advance_demo(p, preloader, style, size, seconds)
}

/// [`step_demo`] after taking what the worker finished (the tests hand results in themselves).
fn advance_demo(
    p: &mut Playing,
    preloader: &Preloader,
    style: Style,
    size: (u32, u32),
    seconds: f64,
) -> Step {
    let d = p.demo.as_mut().expect("a demo run");
    let ask = |d: &mut Demo, segment: usize, spare: Option<Target>| {
        let entry = crate::registry::find(d.seq.segments[segment].name).expect("registered");
        preloader.request(Request {
            run: d.run,
            segment,
            entry,
            style,
            size,
            first: Time { seconds: 0.0 },
            spare,
        });
        d.asked = Some((segment, size));
    };
    if let Some(next) = d
        .next
        .take_if(|n| (n.target.width(), n.target.height()) != size)
    {
        preloader.discard(next.effect);
        ask(d, next.segment, Some(next.target));
    } else if let Some((segment, asked)) = d.asked
        && d.next.is_none()
        && asked != size
    {
        // Still being made at the old size: what comes back for it is thrown away.
        ask(d, segment, None);
    }
    let Some(m) = d.seq.at(seconds) else {
        return Step::Ended(last_local(&d.seq, d.segment));
    };
    let mut changed = None;
    if m.segment != d.segment {
        match d.next.take() {
            Some(ready) if ready.segment == m.segment => {
                // The part that leaves is dropped on the worker; its target is the next part's.
                let effect = std::mem::replace(&mut p.effect, ready.effect);
                let target = std::mem::replace(&mut p.target, ready.target);
                preloader.discard(effect);
                d.segment = m.segment;
                d.asked = None;
                let begin = tick_seconds(d.seq.segments[m.segment].begin);
                let late = seconds - begin;
                let late = if late * 1e3 > 20.0 {
                    format!(", {:.0} ms late", late * 1e3)
                } else {
                    String::new()
                };
                eprintln!(
                    "remastered: {} at {seconds:.2} s (made ready in {:.0} ms{late})",
                    m.name,
                    ready.took.as_secs_f64() * 1e3
                );
                changed = Some(m.name);
                if m.segment + 1 < d.seq.segments.len() {
                    ask(d, m.segment + 1, Some(target));
                } else {
                    preloader.discard(target);
                }
            }
            Some(stale) => {
                // The run is past the part it was made for (the window was hidden a while).
                preloader.discard(stale.effect);
                ask(d, m.segment, Some(stale.target));
            }
            None => {
                if d.asked.is_none_or(|(a, _)| a < m.segment) {
                    ask(d, m.segment, None);
                }
            }
        }
    }
    let local = if d.segment == m.segment {
        m.local
    } else {
        last_local(&d.seq, d.segment)
    };
    Step::Show(local, changed)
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
        match self.options.begin {
            Begin::Part(entry) => self.play_part(entry),
            Begin::Demo(entry) => self.play_demo(item_of(entry.name)),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                let command = self.flow.close();
                self.obey(event_loop, command);
            }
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
                        repeat,
                        ..
                    },
                ..
            } => {
                // A held ESC must not go on to quit from the menu it opened (nor a held Enter
                // restart the run); held arrows keep moving.
                if !(repeat && is_once_key(&logical_key)) {
                    self.key(event_loop, &logical_key);
                }
            }
            WindowEvent::RedrawRequested => match self.redraw() {
                Ok(command) => self.obey(event_loop, command),
                Err(e) => self.fail(event_loop, e),
            },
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
            begin: Begin::Demo(&EFFECTS[0]),
            aspect,
            fullscreen,
            style: Style::Smooth,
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
                let mut effect = (entry.make)(style);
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

    /// A demo run's live music is the export's audio, sample for sample: from BEGLOGO (MUSIC0
    /// to MUSIC1 after 172 ticks) and from JPLOGO (its pre-roll's lead dropped; MUSIC1 to MUSIC0
    /// order 18 after 785, U2E's lead under JPLOGO's last ticks), the
    /// playlist's first seconds equal `render_runs` of the sequence's runs, so the song changes on the same
    /// sample and nothing restarts inside a stretch.
    #[test]
    fn a_demo_runs_live_music_is_its_exports() {
        use std::sync::atomic::AtomicBool;
        let dir = std::env::temp_dir().join(format!("srr-app-playlist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (start, seconds) in [("beglogo", 5.0), ("jplogo", 13.0)] {
            let seq = Sequence::from_start(start).unwrap();
            let path = dir.join(format!("{start}.wav"));
            let runs = remastered::export::music_runs(&seq, seconds).unwrap();
            assert!(runs.len() >= 2 && runs[0].frames > 0 && runs[1].frames > 0);
            srr_music::wav::render_runs(&runs, &path).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let want: Vec<i16> = bytes[44..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| i16::from_le_bytes(b))
                .collect();
            let mut playlist = demo_playlist(&seq).unwrap();
            let mut got = std::collections::VecDeque::new();
            let stop = AtomicBool::new(false);
            while got.len() < want.len() {
                let more = got.len() + 4096;
                playlist.fill(&mut got, more, &stop);
            }
            assert!(
                got.iter().take(want.len()).eq(want.iter()),
                "{start}: the live music differs from the export's"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// While the next part is late, the part on screen holds the frame it would have left on:
    /// its last tick before the cut, or its own last tick when the song holds it.
    #[test]
    fn a_late_part_leaves_the_last_frame_up() {
        let seq = Sequence::from_start("alku").unwrap();
        let at = |name| seq.segments.iter().position(|s| s.name == name).unwrap();
        for (name, tick) in [("panicend", 444), ("mntscrl", 2030), ("tunneli", 1060)] {
            let i = at(name);
            assert_eq!(last_local(&seq, i).whole_tick(), tick, "{name}");
            assert!(last_local(&seq, i).seconds < tick_seconds(tick + 1));
        }
        let last = seq.segments.len() - 1;
        assert_eq!(last_local(&seq, last).whole_tick(), 23051);
    }

    /// The live part-change machine with a real worker, results handed in one at a time: the
    /// swap at a part's begin, the hold while the next part is late, a result of an older run
    /// thrown away, a jump past a ready part asking again, a size change asking again (both for
    /// a ready part and one still being made), and the run's end.
    #[test]
    fn the_demo_steps_through_its_parts() {
        use remastered::sequence::{MusicRun, Segment};
        let Some(gpu) = srr_gpu::require_adapter() else {
            return;
        };
        let gpu = Arc::new(gpu);
        let preloader = Preloader::new(gpu.clone()).unwrap();
        let names = ["tunneli", "pam", "tunneli", "pam", "tunneli"];
        let seq = Sequence {
            segments: (0..5)
                .map(|i| Segment {
                    name: names[i],
                    begin: i as i64 * 10,
                    end: (i as i64 + 1) * 10,
                    ticks: 10,
                    music: 0,
                })
                .collect(),
            music: vec![MusicRun {
                start: srr_music::TUNNELI_START,
                begin: 0,
                end: 50,
            }],
        };
        let (small, big) = ((32, 18), (48, 27));
        let request = |run, segment: usize, size| Request {
            run,
            segment,
            entry: crate::registry::find(names[segment]).unwrap(),
            style: Style::Classic,
            size,
            first: Time { seconds: 0.0 },
            spare: None,
        };
        let (effect, target) = preload::make_ready(&gpu, request(1, 0, small));
        preloader.request(request(1, 1, small));
        let mut p = Playing {
            effect,
            live: Live::silent(1.0),
            target,
            demo: Some(Demo {
                run: 1,
                seq,
                segment: 0,
                asked: Some((1, small)),
                next: None,
            }),
            name: "test".into(),
            frames: 0,
            started: Instant::now(),
            reported: true,
            pacing: Pacing::default(),
        };
        let take = |p: &mut Playing| {
            let ready = preloader
                .wait(std::time::Duration::from_secs(120))
                .expect("the worker answers");
            p.demo.as_mut().unwrap().receive(ready, &preloader);
        };
        let at = |p: &mut Playing, tick: i64, size| {
            let seconds = tick_seconds(tick) + 0.002;
            match advance_demo(p, &preloader, Style::Classic, size, seconds) {
                Step::Show(t, changed) => (t.whole_tick(), changed),
                Step::Ended(t) => (-1 - t.whole_tick(), None),
            }
        };
        let state = |p: &Playing| {
            let d = p.demo.as_ref().unwrap();
            let next = d
                .next
                .as_ref()
                .map(|n| (n.segment, (n.target.width(), n.target.height())));
            (d.segment, d.asked, next)
        };
        let target = |p: &Playing| (p.target.width(), p.target.height());

        take(&mut p);
        assert_eq!(state(&p), (0, Some((1, small)), Some((1, small))));
        assert_eq!(at(&mut p, 5, small), (5, None));
        // The swap at PAM's begin, and the part after it asked.
        assert_eq!(at(&mut p, 10, small), (0, Some("pam")));
        assert_eq!(state(&p), (1, Some((2, small)), None));
        // Late: PAM holds its last frame (its tick 9) past its end.
        assert_eq!(at(&mut p, 21, small), (9, None));
        assert_eq!(state(&p), (1, Some((2, small)), None));
        take(&mut p);
        assert_eq!(at(&mut p, 22, small), (2, Some("tunneli")));
        assert_eq!(state(&p), (2, Some((3, small)), None));
        // A ready part at the old size is asked again at the new one.
        take(&mut p);
        assert_eq!(state(&p).2, Some((3, small)));
        assert_eq!(at(&mut p, 25, big), (5, None));
        assert_eq!(state(&p), (2, Some((3, big)), None));
        // And one still being made: what comes back at the old size is thrown away.
        assert_eq!(at(&mut p, 26, small), (6, None));
        assert_eq!(state(&p), (2, Some((3, small)), None));
        take(&mut p);
        assert_eq!(
            state(&p).2,
            None,
            "the part made at the old size is dropped"
        );
        take(&mut p);
        assert_eq!(state(&p), (2, Some((3, small)), Some((3, small))));
        // A result of an older run (left for the menu) is thrown away; then a jump past the
        // ready part (the window hidden a while) asks for the part now due.
        preloader.request(request(0, 4, small));
        assert_eq!(at(&mut p, 41, small), (9, None));
        assert_eq!(state(&p), (2, Some((4, small)), None));
        take(&mut p);
        assert_eq!(
            state(&p),
            (2, Some((4, small)), None),
            "the old run's part is dropped"
        );
        take(&mut p);
        assert_eq!(at(&mut p, 42, small), (2, Some("tunneli")));
        assert_eq!(state(&p), (4, None, None), "nothing after the last part");
        assert_eq!(target(&p), small);
        // The end: the last part's last frame, and the flow's end of run.
        assert_eq!(at(&mut p, 50, small), (-1 - 9, None));
    }

    /// A held ESC or Enter acts once; held arrows repeat.
    #[test]
    fn only_esc_and_enter_ignore_key_repeat() {
        assert!(is_once_key(&Key::Named(NamedKey::Escape)));
        assert!(is_once_key(&Key::Named(NamedKey::Enter)));
        for k in [
            NamedKey::ArrowUp,
            NamedKey::ArrowDown,
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
        ] {
            assert!(!is_once_key(&Key::Named(k)));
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
        assert_eq!(h.on(Acquired::Validation), SurfaceAction::Fail);
    }

    /// A GPU error on the window's device is kept for the next redraw to fail with, instead of
    /// wgpu's default handler panicking inside the event loop.
    #[test]
    fn a_gpu_error_is_kept_for_the_redraw_to_report() {
        let Some(gpu) = srr_gpu::require_adapter() else {
            return;
        };
        let fault = GpuFault::watch(&gpu.device);
        assert_eq!(fault.take(), None);
        // Mappable for reading and writing at once is invalid without a feature.
        let _ = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::MAP_WRITE,
            mapped_at_creation: false,
        });
        let e = fault.take().expect("the error is kept");
        assert!(e.starts_with("GPU error"), "{e}");
        assert_eq!(fault.take(), None);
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
