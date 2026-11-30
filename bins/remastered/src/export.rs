//! Offline export (`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` §3, Output):
//! headless rendering at `t = frame / fps` exactly,
//! piped to ffmpeg as raw RGBA with the music muxed in, or written as PNG frames plus `audio.wav`.
//!
//! - The WAV is rendered first, by [`srr_music::render_wav`]; for a video it is a temporary file
//!   next to the output, removed afterwards.
//! - Frames come back through [`Readback`] from the same [`RgbaOut`] the goldens use, so an
//!   exported frame is the golden path's pixels exactly.
//! - A writer thread takes frames over a bounded channel of 4 and writes them to ffmpeg's stdin
//!   (or to PNGs), so the GPU, the readback ring and the encoder overlap. Nothing spins: the ring
//!   blocks on the device, the channel blocks on the writer. Written frames' buffers go back to
//!   the ring to be refilled, and the pipe to ffmpeg is widened to 1 MiB on Linux (spec
//!   `2026-11-29-demo-sequence-design.md` §7: 32 to about 80 fps at 4K).
//! - `--dither` applies only when given, so a plain export's frames are the goldens'; temporal
//!   dither is keyed on the frame index, so an export is the same on every run.
//! - At the end a line says where the time went (render, GPU wait, unpack, hand-off, writer).
//! - ffmpeg's stderr is read on its own thread into a ring of its last 20 lines, quoted in any
//!   error.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail, ensure};
use srr_core::{Effect, Framing, Style, Time, tick_seconds};
use srr_gpu::{Dither, Gpu, Readback, RgbaOut, SAMPLES, Target};

use crate::assets;
use crate::registry::{self, EffectEntry};
use crate::sequence::Sequence;

/// Why an export of the demo refuses `--at`.
pub const AT_NEEDS_PART: &str = "--at needs --part (it is a tick of one part)";

/// The message for an ffmpeg that cannot be started.
pub const FFMPEG_NOT_FOUND: &str =
    "ffmpeg not found on PATH (needed for --export; use --frames to write PNGs instead)";

/// `-cq` / `-crf` when `--crf` is not given.
const DEFAULT_QUALITY: u32 = 18;
/// Frames queued between the render loop and the writer.
const CHANNEL_DEPTH: usize = 4;
/// ffmpeg stderr lines kept for error messages.
const STDERR_LINES: usize = 20;

/// `--dither`: the noise added before the 8 bits of the window or an export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum DitherMode {
    /// None: slow gradients show as bands.
    Off,
    /// A fixed noise pattern.
    Static,
    /// A pattern that changes every frame, so the eye averages it away.
    Temporal,
}

impl DitherMode {
    /// What `--style` gets in the window when `--dither` is not given: smooth hides the bands,
    /// classic keeps its pixels as they are. (An export is off unless asked: [`Job::dither`].)
    pub fn default_for(style: Style) -> DitherMode {
        match style {
            Style::Smooth => DitherMode::Temporal,
            Style::Classic => DitherMode::Off,
        }
    }

    /// The tonemap's dither for frame number `frame` (presented, or exported).
    pub fn at(self, frame: u64) -> Dither {
        match self {
            DitherMode::Off => Dither::Off,
            DitherMode::Static => Dither::On { phase: 0 },
            DitherMode::Temporal => Dither::On {
                phase: (frame % u64::from(srr_gpu::DITHER_PHASES)) as u32,
            },
        }
    }
}

/// `--pix-fmt`: the video's pixel format.
///
/// The frames are 8-bit RGB either way; 10 bits keep what the encoder does to a dithered
/// gradient's noise from turning it back into bands (spec `2026-11-29-demo-sequence-design.md`
/// §7: the grey plasma's bands, dithered, were 29-53 px wide after 8-bit encodes and 5-9 px
/// after 10-bit ones, the source's 5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum PixFmt {
    /// 8-bit 4:2:0, which every player shows.
    #[default]
    #[value(name = "yuv420p")]
    Yuv420p,
    /// 10-bit 4:2:0 (HEVC Main 10; `p010le` for NVENC, which has no H.264 10-bit).
    #[value(name = "yuv420p10le")]
    Yuv420p10le,
}

impl PixFmt {
    /// The format the scale filter converts to.
    fn filter(self) -> &'static str {
        match self {
            PixFmt::Yuv420p => "yuv420p",
            PixFmt::Yuv420p10le => "yuv420p10le",
        }
    }

    /// The format the encoder is given: NVENC takes 10 bits as `p010le`.
    fn encoder(self, codec: &str) -> &'static str {
        match self {
            PixFmt::Yuv420p10le if codec.contains("nvenc") => "p010le",
            other => other.filter(),
        }
    }
}

/// Where the frames go.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// A video file, encoded by ffmpeg with the music.
    Video(PathBuf),
    /// A directory of `NNNNNN.png` frames plus `audio.wav`.
    Frames(PathBuf),
}

/// One export.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub size: (u32, u32),
    pub fps: u32,
    pub style: Style,
    /// The ffmpeg video encoder; by default `hevc_nvenc` when ffmpeg lists it and it opens on this
    /// machine (probed), else `libx264`.
    pub codec: Option<String>,
    /// `-cq` (NVENC) or `-crf` (anything else); default 18.
    pub crf: Option<u32>,
    pub out: Output,
    /// Caps the length (seconds) below the effect's duration: `SRR_EXPORT_LIMIT` or `--limit`.
    pub limit_seconds: Option<f64>,
    /// `--at`: the effect tick the first frame shows (0 when `None`); the frames and the music
    /// start there and the length counts from there.
    pub at_tick: Option<u64>,
    /// `--dither` for an export: [`DitherMode::Off`] (the plain frames, as goldens have them)
    /// unless asked; temporal is keyed on the export's frame index, so runs are reproducible.
    pub dither: DitherMode,
    /// `--pix-fmt`: 8-bit unless asked.
    pub pix_fmt: PixFmt,
}

/// The time of frame `i` of `job`: the time of the `--at` tick plus `i / fps` (`i / fps` exactly
/// without `--at`).
pub fn frame_seconds(job: &Job, i: u64) -> f64 {
    let frame = i as f64 / f64::from(job.fps);
    match job.at_tick {
        None | Some(0) => frame,
        Some(tick) => tick_seconds(tick as i64) + frame,
    }
}

/// Frames needed to cover `duration_s` at `fps`: `ceil(duration * fps)`.
pub fn frame_count(duration_s: f64, fps: u32) -> u64 {
    let n = duration_s * f64::from(fps);
    // Absorb the representation error of products such as 0.1 * 30 = 3.0000000000000004.
    (n - 1e-9).ceil().max(0.0) as u64
}

/// The video encoder an export uses.
#[derive(Debug, Clone, PartialEq)]
pub struct Codec {
    pub name: String,
    /// Chosen by [`choose_codec`] rather than given with `--codec`.
    pub auto: bool,
}

impl Codec {
    /// A line to add to an ffmpeg failure: an automatically chosen NVENC may still fail.
    pub fn hint(&self) -> Option<&'static str> {
        (self.auto && self.name == "hevc_nvenc")
            .then_some("hevc_nvenc was chosen automatically; try `--codec libx264`")
    }
}

/// The encoder: `explicit` if given; else `hevc_nvenc` when `encoders` (the output of
/// `ffmpeg -hide_banner -encoders`) lists it and `nvenc_opens` says it opens here; else
/// `libx264`. Stock ffmpeg builds list NVENC on any hardware, hence the probe, which is only
/// run when NVENC is listed and no codec was given.
pub fn choose_codec(
    explicit: Option<&str>,
    encoders: &str,
    nvenc_opens: impl FnOnce() -> bool,
) -> Codec {
    if let Some(name) = explicit {
        return Codec {
            name: name.into(),
            auto: false,
        };
    }
    let listed = encoders
        .lines()
        .any(|l| l.split_whitespace().nth(1) == Some("hevc_nvenc"));
    let name = if listed && nvenc_opens() {
        "hevc_nvenc"
    } else {
        "libx264"
    };
    Codec {
        name: name.into(),
        auto: true,
    }
}

/// The ffmpeg command line (after the program name) that encodes raw RGBA frames from stdin
/// with `codec`, muxed with `wav`.
pub fn ffmpeg_args(job: &Job, wav: &Path, codec: &Codec) -> anyhow::Result<Vec<String>> {
    let Output::Video(out) = &job.out else {
        bail!("ffmpeg_args needs a video output");
    };
    check_even(job.size)?;
    let codec = &codec.name;
    let quality = job.crf.unwrap_or(DEFAULT_QUALITY).to_string();
    let (w, h) = job.size;
    let filter = format!(
        "scale=out_color_matrix=bt709:out_range=tv,format={},\
         setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
        job.pix_fmt.filter()
    );
    let mut args: Vec<String> = [
        "-hide_banner",
        "-nostats",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &format!("{w}x{h}"),
        "-r",
        &job.fps.to_string(),
        "-i",
        "-",
        "-i",
        &wav.to_string_lossy(),
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        // BT.709 limited range, done in one explicit scale so ffmpeg's default (BT.601) matrix
        // is never used; setparams tags the frames, since some encoders (NVENC) take the
        // primaries and transfer only from the frames, not from the -color_* options.
        "-vf",
        &filter,
        "-c:v",
        codec,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let push = |args: &mut Vec<String>, more: &[&str]| {
        args.extend(more.iter().map(|s| s.to_string()));
    };
    if codec.contains("nvenc") {
        push(&mut args, &["-rc", "vbr", "-cq", &quality, "-b:v", "0"]);
    } else {
        push(&mut args, &["-crf", &quality]);
    }
    push(
        &mut args,
        &[
            "-pix_fmt",
            job.pix_fmt.encoder(codec),
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
        ],
    );
    let ext = out
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "mp4" | "mov" | "m4v") {
        if codec.contains("hevc") || codec.contains("265") {
            // Players (QuickTime, browsers) want HEVC in MP4 tagged hvc1.
            push(&mut args, &["-tag:v", "hvc1"]);
        }
        push(&mut args, &["-movflags", "+faststart"]);
    }
    // No `-shortest`: the WAV is exactly as long as the frames, and `-shortest` makes ffmpeg
    // hold `-shortest_buf_duration` (10 s) of frames, 15 GB at 4K 60 fps in 10 bits.
    push(&mut args, &["-c:a", "aac", "-b:a", "320k"]);
    args.push(out.to_string_lossy().into_owned());
    Ok(args)
}

/// Refuses a `--frames` directory that already holds files, so no stale `NNNNNN.png` from a
/// longer export can survive among the new frames. A missing directory is fine.
fn check_empty(dir: &Path) -> anyhow::Result<()> {
    let mut entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(anyhow::Error::new(e).context(format!("read {}", dir.display()))),
    };
    ensure!(
        entries.next().is_none(),
        "--frames directory {} is not empty; give a new or empty directory",
        dir.display()
    );
    Ok(())
}

/// Refuses odd sizes, which yuv420 cannot hold, suggesting the even size below.
fn check_even((w, h): (u32, u32)) -> anyhow::Result<()> {
    if w % 2 == 0 && h % 2 == 0 {
        return Ok(());
    }
    let even = |v: u32| (v & !1).max(2);
    bail!("yuv420 needs even dimensions; try {}x{}", even(w), even(h))
}

/// Runs `job`, finding ffmpeg on this process's `PATH`. Returns the frames written.
pub fn run(job: &Job, entry: &EffectEntry) -> anyhow::Result<u64> {
    run_with_path(job, entry, std::env::var_os("PATH").as_deref())
}

/// The whole demo, or the stretch of it from `--start`, as `job` asks (spec
/// `2026-11-29-demo-sequence-design.md` §5): the parts switch at `seq`'s times, each made and
/// prepared when the sequence reaches it and dropped when it leaves, over one audio track of the
/// sequence's music runs back to back. `--at` is refused: it is a tick of one part.
pub fn run_sequence(job: &Job, seq: &Sequence) -> anyhow::Result<u64> {
    run_sequence_with_path(job, seq, std::env::var_os("PATH").as_deref())
}

/// [`run_sequence`], with ffmpeg looked up on `path`.
pub fn run_sequence_with_path(
    job: &Job,
    seq: &Sequence,
    path: Option<&OsStr>,
) -> anyhow::Result<u64> {
    ensure!(job.at_tick.is_none(), AT_NEEDS_PART);
    let codec = check_job(job, path)?;
    let (frames, audio_seconds) = plan(job, seq.seconds())?;
    let (w, h) = job.size;
    let gpu = open_gpu(job)?;
    let i = &gpu.adapter_info;
    let first = seq.segments.first().map_or("?", |s| s.name);
    eprintln!(
        "export: {} ({:?}); the demo from {first} ({} parts), {w}x{h} at {} fps, {frames} frames \
         ({audio_seconds:.3} s)",
        i.name,
        i.backend,
        seq.segments.len(),
        job.fps
    );
    let framing = Framing::new(w, h);
    let mut current: Option<(usize, Box<dyn Effect<Gpu>>)> = None;
    let mut render = |i: u64, target: &Target| {
        let seconds = i as f64 / f64::from(job.fps);
        let m = seq
            .at(seconds)
            .expect("every frame is before the sequence's end");
        if current.as_ref().is_none_or(|(at, _)| *at != m.segment) {
            // Drop the part that is leaving before the next one is made.
            current = None;
            let entry = registry::find(m.name).expect("a registered part");
            let mut effect = (entry.make)(job.style);
            effect.prepare(&gpu, &framing);
            eprintln!("export: frame {i}: {}", m.name);
            current = Some((m.segment, effect));
        }
        let (_, effect) = current.as_mut().expect("made above");
        effect.render(&gpu, target, &m.local, &framing);
    };
    let wav = |to: &Path| sequence_wav(seq, audio_seconds, to);
    write_output(job, path, codec, &gpu, frames, &mut render, &wav)
}

/// The sequence's music runs for `seconds` of audio, as `render_runs` writes them and the live
/// playlist plays them: each run's module, `Start` (the exit fade moved onto it) and share
/// ([`Sequence::audio`], given each run's lead, so every run's effect tick 0 is heard at its first
/// part's begin sample; spec §8.1).
pub fn music_runs(
    seq: &Sequence,
    seconds: f64,
) -> anyhow::Result<Vec<srr_music::wav::Run<'static>>> {
    let mut modules = Vec::with_capacity(seq.music.len());
    let mut leads = Vec::with_capacity(seq.music.len());
    for m in &seq.music {
        let module = assets::module(m.start.song)
            .with_context(|| format!("no embedded module {}", m.start.song))?;
        leads.push(srr_music::lead_frames(module, &m.start)?);
        modules.push(module);
    }
    Ok(seq
        .music
        .iter()
        .zip(modules)
        .zip(seq.audio(seconds, &leads))
        .map(|((m, module), a)| srr_music::wav::Run {
            module,
            start: m.start,
            frames: a.frames,
            drop_lead: a.drop_lead,
        })
        .collect())
}

/// The sequence's music runs ([`music_runs`]) back to back for `seconds`, as one WAV.
fn sequence_wav(seq: &Sequence, seconds: f64, to: &Path) -> anyhow::Result<()> {
    let rate = f64::from(srr_music::SAMPLE_RATE);
    let total = (seconds * rate).round() as u64;
    let runs: Vec<_> = music_runs(seq, seconds)?
        .into_iter()
        .filter(|r| r.frames > 0)
        .collect();
    let written = srr_music::wav::render_runs(&runs, to)
        .with_context(|| format!("write {}", to.display()))?;
    ensure!(
        written == total,
        "the audio is {written} frames, not {total}"
    );
    Ok(())
}

/// The frames of an export `full` seconds long, cut to `--limit`, and the audio's length, which is
/// exactly the frames'.
fn plan(job: &Job, full: f64) -> anyhow::Result<(u64, f64)> {
    let duration = job.limit_seconds.map_or(full, |limit| full.min(limit));
    ensure!(
        duration > 0.0,
        "nothing to export: the duration is {duration} s"
    );
    let frames = frame_count(duration, job.fps);
    ensure!(
        frames > 0,
        "nothing to export: {duration} s is less than one frame at {} fps",
        job.fps
    );
    Ok((frames, frames as f64 / f64::from(job.fps)))
}

/// The headless device, refusing a size its textures cannot hold.
fn open_gpu(job: &Job) -> anyhow::Result<Gpu> {
    let gpu = Gpu::headless()?;
    gpu.check_size(job.size)?;
    Ok(gpu)
}

/// Refuses what can be refused before any rendering; the codec for a video.
fn check_job(job: &Job, path: Option<&OsStr>) -> anyhow::Result<Option<Codec>> {
    let (w, h) = job.size;
    ensure!(
        w > 0 && h > 0 && job.fps > 0,
        "export needs a size and an fps"
    );
    match &job.out {
        Output::Video(_) => {
            check_even(job.size)?;
            let encoders = ffmpeg_encoders(path)?;
            let codec = choose_codec(job.codec.as_deref(), &encoders, || nvenc_opens(path));
            if codec.auto {
                eprintln!("export: codec {}", codec.name);
            }
            Ok(Some(codec))
        }
        Output::Frames(dir) => {
            check_empty(dir)?;
            Ok(None)
        }
    }
}

/// Writes the WAV and the frames where `job` says: a `--frames` directory with `audio.wav`, or a
/// video through ffmpeg with a temporary WAV.
fn write_output(
    job: &Job,
    path: Option<&OsStr>,
    codec: Option<Codec>,
    gpu: &Gpu,
    frames: u64,
    render: &mut dyn FnMut(u64, &Target),
    wav: &dyn Fn(&Path) -> anyhow::Result<()>,
) -> anyhow::Result<u64> {
    let (w, h) = job.size;
    match &job.out {
        Output::Frames(dir) => {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
            wav(&dir.join("audio.wav"))?;
            render_frames(gpu, job.size, job.dither, frames, render, |i, px| {
                write_png(&dir.join(format!("{i:06}.png")), w, h, px)
            })
        }
        Output::Video(out) => {
            if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("create {}", parent.display()))?;
            }
            let temp = TempFile(temp_wav_path(out));
            wav(&temp.0)?;
            let codec = codec.expect("chosen for a video");
            let args = ffmpeg_args(job, &temp.0, &codec)?;
            eprintln!("export: ffmpeg {}", args.join(" "));
            let mut ffmpeg = Ffmpeg::spawn(&args, path)?;
            let mut stdin = ffmpeg.child.stdin.take().expect("piped stdin");
            widen_pipe(&stdin);
            let written = render_frames(gpu, job.size, job.dither, frames, render, move |_, px| {
                // Moved in, so ffmpeg sees EOF as soon as the writer ends.
                stdin.write_all(px).context("write a frame to ffmpeg")
            });
            ffmpeg.finish(written, codec.hint())
        }
    }
}

/// [`run`], with ffmpeg looked up on `path` (the child's `PATH`) instead of this process's.
pub fn run_with_path(job: &Job, entry: &EffectEntry, path: Option<&OsStr>) -> anyhow::Result<u64> {
    // Everything that can be refused is refused before any rendering.
    let codec = check_job(job, path)?;
    let (w, h) = job.size;
    let mut effect = (entry.make)(job.style);
    let start = frame_seconds(job, 0);
    let rest = effect.duration().seconds - start;
    ensure!(
        rest > 0.0,
        "--at {} is at or past the end of {} ({:.0} ticks)",
        job.at_tick.unwrap_or(0),
        entry.name,
        effect.duration().ticks()
    );
    let (frames, audio_seconds) = plan(job, rest)?;
    let module = assets::module(entry.music.song)
        .with_context(|| format!("no embedded module {}", entry.music.song))?;

    let gpu = open_gpu(job)?;
    let i = &gpu.adapter_info;
    eprintln!(
        "export: {} ({:?}); {} {w}x{h} at {} fps, {frames} frames ({audio_seconds:.3} s)",
        i.name, i.backend, entry.name, job.fps
    );
    let framing = Framing::new(w, h);
    effect.prepare(&gpu, &framing);
    let mut render = |i: u64, target: &Target| {
        let t = Time {
            seconds: frame_seconds(job, i),
        };
        effect.render(&gpu, target, &t, &framing);
    };
    let wav = |to: &Path| {
        srr_music::render_wav_from(module, &entry.music, start, audio_seconds, to)
            .map(|_| ())
            .with_context(|| format!("write {}", to.display()))
    };
    write_output(job, path, codec, &gpu, frames, &mut render, &wav)
}

/// Renders frames `0..frames` through `render`, tonemaps them with `dither` (frame `i` with
/// `dither.at(i)`), reads them back and hands them, in order, to
/// `write` on a writer thread. Returns the frames written.
fn render_frames(
    gpu: &Gpu,
    (w, h): (u32, u32),
    dither: DitherMode,
    frames: u64,
    render: &mut dyn FnMut(u64, &Target),
    mut write: impl FnMut(u64, &[u8]) -> anyhow::Result<()> + Send,
) -> anyhow::Result<u64> {
    let target = Target::new(gpu, w, h, SAMPLES);
    let out = RgbaOut::new(gpu, w, h);
    let mut ring = Readback::new(gpu, w, h);
    let mut progress = Progress::new(frames);
    let mut spent = Spent::default();
    thread::scope(|s| {
        let (tx, rx) = sync_channel::<(u64, Vec<u8>)>(CHANNEL_DEPTH);
        // Written frames' buffers go back to the ring to be filled again.
        let (back, returned) = channel::<Vec<u8>>();
        let writer = s.spawn(move || -> anyhow::Result<(u64, Duration)> {
            let mut written = 0;
            let mut writing = Duration::ZERO;
            for (i, px) in rx {
                debug_assert_eq!(i, written, "frames arrive in order");
                let t = Instant::now();
                write(i, &px)?;
                writing += t.elapsed();
                written += 1;
                // The render loop may be gone already; the buffer is then simply dropped.
                let _ = back.send(px);
            }
            Ok((written, writing))
        });
        // A failed send means the writer has stopped; its error is reported by the join.
        'render: for i in 0..frames {
            let t = Instant::now();
            render(i, &target);
            let mut enc = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("export frame"),
                });
            out.tonemap_dithered(gpu, &mut enc, &target, dither.at(i));
            spent.recording += t.elapsed();
            for px in returned.try_iter() {
                ring.recycle(px);
            }
            ring.submit(gpu, enc, out.texture(), i);
            // Drain whatever has arrived, so the ring's ready queue never grows.
            while let Some(f) = ring.next_ready(gpu, false) {
                let t = Instant::now();
                let sent = tx.send(f);
                spent.handing += t.elapsed();
                if sent.is_err() {
                    break 'render;
                }
            }
            progress.tick(i + 1);
        }
        while let Some(f) = ring.next_ready(gpu, true) {
            let t = Instant::now();
            let sent = tx.send(f);
            spent.handing += t.elapsed();
            if sent.is_err() {
                break;
            }
        }
        drop(tx);
        let (written, writing) = writer.join().expect("export writer panicked")?;
        progress.done(written);
        spent.writing = writing;
        spent.readback = ring.stats();
        eprintln!("export: {}", spent.line(progress.start.elapsed()));
        ensure!(
            written == frames,
            "wrote {written} of {frames} frames (the writer stopped early)"
        );
        Ok(written)
    })
}

/// Where an export's time went, printed at its end.
#[derive(Debug, Default)]
struct Spent {
    /// Rendering thread: the effects' and the tonemap's CPU side (prepare included).
    recording: Duration,
    /// Rendering thread: blocked handing frames to the writer (the writer is behind).
    handing: Duration,
    /// Rendering thread: the readback ring's waits and copies.
    readback: srr_gpu::ReadbackStats,
    /// Writer thread: in `write` (the pipe to ffmpeg, or PNG encoding).
    writing: Duration,
}

impl Spent {
    fn line(&self, total: Duration) -> String {
        let s = |d: Duration| d.as_secs_f64();
        format!(
            "time {:.1} s: render {:.1}, gpu wait {:.1}, unpack {:.1}, hand-off wait {:.1}; \
             writer {:.1}",
            s(total),
            s(self.recording),
            s(self.readback.waited),
            s(self.readback.unpacked),
            s(self.handing),
            s(self.writing),
        )
    }
}

/// Progress on stderr, at most once a second.
struct Progress {
    total: u64,
    start: Instant,
    last: Instant,
}

impl Progress {
    fn new(total: u64) -> Progress {
        let now = Instant::now();
        Progress {
            total,
            start: now,
            last: now,
        }
    }

    fn rate(&self, done: u64) -> f64 {
        done as f64 / self.start.elapsed().as_secs_f64().max(1e-9)
    }

    fn tick(&mut self, done: u64) {
        if self.last.elapsed() >= Duration::from_secs(1) {
            self.last = Instant::now();
            eprintln!(
                "export: {done}/{} frames, {:.1} fps",
                self.total,
                self.rate(done)
            );
        }
    }

    fn done(&self, written: u64) {
        eprintln!(
            "export: {written} frames in {:.1} s, {:.1} fps",
            self.start.elapsed().as_secs_f64(),
            self.rate(written)
        );
    }
}

fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> anyhow::Result<()> {
    let file = File::create(path).with_context(|| format!("create {}", path.display()))?;
    let mut enc = png::Encoder::new(BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = enc.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(())
}

/// A hidden WAV beside the output, unique to this process.
fn temp_wav_path(out: &Path) -> PathBuf {
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "export".into());
    out.with_file_name(format!(".{name}.{}.wav", std::process::id()))
}

/// Removes its file when dropped, error or not.
struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Grows the pipe to ffmpeg from Linux's 64 KiB to `/proc/sys/fs/pipe-max-size` (1 MiB by
/// default). With 64 KiB, every frame of 33 MB is handed over in 500 wake-ups of ffmpeg's reader
/// and the pipe alone held a 4K export to 32 fps (ffmpeg itself takes 98); with 1 MiB it is
/// about 85. A failure only costs speed, so it is ignored.
#[cfg(target_os = "linux")]
fn widen_pipe(stdin: &std::process::ChildStdin) {
    use std::os::fd::AsRawFd;
    let max = std::fs::read_to_string("/proc/sys/fs/pipe-max-size")
        .ok()
        .and_then(|s| s.trim().parse::<libc::c_int>().ok())
        .unwrap_or(1 << 20);
    // SAFETY: F_SETPIPE_SZ on a pipe descriptor this process owns; no memory is passed.
    unsafe {
        libc::fcntl(stdin.as_raw_fd(), libc::F_SETPIPE_SZ, max);
    }
}

#[cfg(not(target_os = "linux"))]
fn widen_pipe(_: &std::process::ChildStdin) {}

fn ffmpeg_command(path: Option<&OsStr>) -> Command {
    let mut cmd = Command::new("ffmpeg");
    if let Some(path) = path {
        // On the child only: the program is looked up on this PATH too.
        cmd.env("PATH", path);
    }
    cmd
}

fn not_found(e: std::io::Error) -> anyhow::Error {
    if e.kind() == std::io::ErrorKind::NotFound {
        anyhow!(FFMPEG_NOT_FOUND)
    } else {
        anyhow::Error::new(e).context("start ffmpeg")
    }
}

/// `ffmpeg -hide_banner -encoders`, or [`FFMPEG_NOT_FOUND`].
fn ffmpeg_encoders(path: Option<&OsStr>) -> anyhow::Result<String> {
    let out = ffmpeg_command(path)
        .args(["-hide_banner", "-encoders"])
        .stdin(Stdio::null())
        .output()
        .map_err(not_found)?;
    ensure!(
        out.status.success(),
        "ffmpeg -encoders failed ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Whether `hevc_nvenc` opens on this machine: one tiny frame encoded to nowhere.
fn nvenc_opens(path: Option<&OsStr>) -> bool {
    ffmpeg_command(path)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=s=256x256:d=0.1",
            "-frames:v",
            "1",
            "-c:v",
            "hevc_nvenc",
            "-f",
            "null",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// A running encoder, with its stderr tail collected on a thread so the pipe never fills.
struct Ffmpeg {
    child: Child,
    stderr: Option<thread::JoinHandle<VecDeque<String>>>,
}

impl Ffmpeg {
    fn spawn(args: &[String], path: Option<&OsStr>) -> anyhow::Result<Ffmpeg> {
        let mut child = ffmpeg_command(path)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(not_found)?;
        let stderr = child.stderr.take().expect("piped stderr");
        Ok(Ffmpeg {
            child,
            stderr: Some(thread::spawn(move || tail(stderr))),
        })
    }

    /// Waits for ffmpeg (its stdin must already be closed) and turns a non-zero exit or a failed
    /// write into an error quoting its last stderr lines, plus `hint` if given. A non-zero exit
    /// is the cause: the broken pipe the writer then saw is a consequence, and is not reported.
    fn finish(mut self, written: anyhow::Result<u64>, hint: Option<&str>) -> anyhow::Result<u64> {
        let status = self.child.wait().context("wait for ffmpeg")?;
        let lines = self
            .stderr
            .take()
            .map(|h| h.join().unwrap_or_default())
            .unwrap_or_default();
        let quoted = || {
            let mut s = String::from("ffmpeg said:");
            for l in &lines {
                s.push_str("\n  ");
                s.push_str(l);
            }
            if let Some(hint) = hint {
                s.push('\n');
                s.push_str(hint);
            }
            s
        };
        if !status.success() {
            bail!("ffmpeg exited with {status}\n{}", quoted());
        }
        written.map_err(|e| e.context(format!("ffmpeg ({status})\n{}", quoted())))
    }
}

impl Drop for Ffmpeg {
    fn drop(&mut self) {
        // Only reached without `finish` on an early error: do not leave ffmpeg running.
        if self.stderr.is_some() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// The last [`STDERR_LINES`] non-empty lines of `stderr`, read to its end.
fn tail(stderr: impl std::io::Read) -> VecDeque<String> {
    let mut reader = BufReader::new(stderr);
    let mut lines = VecDeque::with_capacity(STDERR_LINES);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf).trim_end().to_string();
                if line.is_empty() {
                    continue;
                }
                if lines.len() == STDERR_LINES {
                    lines.pop_front();
                }
                lines.push_back(line);
            }
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    const WITH_NVENC: &str = " V....D libx264              libx264 H.264\n V....D hevc_nvenc           NVIDIA NVENC hevc encoder (codec hevc)\n";
    const WITHOUT_NVENC: &str = " V....D libx264              libx264 H.264\n V....D libx265              libx265 H.265 / HEVC (codec hevc)\n";

    fn job(size: (u32, u32)) -> Job {
        Job {
            size,
            fps: 120,
            style: Style::Smooth,
            codec: None,
            crf: None,
            out: Output::Video(PathBuf::from("out/plz.mp4")),
            limit_seconds: None,
            at_tick: None,
            dither: DitherMode::Off,
            pix_fmt: PixFmt::Yuv420p,
        }
    }

    fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).map(String::as_str)
    }

    /// The codec for `job` given `encoders` and an NVENC probe that answers `works`, asserting
    /// whether the probe was run.
    fn chosen(job: &Job, encoders: &str, works: bool, probed: bool) -> Codec {
        let mut ran = false;
        let codec = choose_codec(job.codec.as_deref(), encoders, || {
            ran = true;
            works
        });
        assert_eq!(ran, probed, "probe run");
        codec
    }

    fn args_for(job: &Job, encoders: &str) -> anyhow::Result<Vec<String>> {
        let codec = chosen(
            job,
            encoders,
            true,
            job.codec.is_none() && encoders == WITH_NVENC,
        );
        ffmpeg_args(job, Path::new("a.wav"), &codec)
    }

    #[test]
    fn nvenc_is_chosen_when_listed_and_the_probe_opens_it() {
        let c = chosen(&job((3840, 2160)), WITH_NVENC, true, true);
        assert_eq!(
            c,
            Codec {
                name: "hevc_nvenc".into(),
                auto: true
            }
        );
        assert!(c.hint().unwrap().contains("try `--codec libx264`"));
    }

    #[test]
    fn a_listed_nvenc_that_fails_its_probe_falls_back_to_x264() {
        let c = chosen(&job((3840, 2160)), WITH_NVENC, false, true);
        assert_eq!(c.name, "libx264");
        assert!(c.auto);
        assert_eq!(c.hint(), None);
    }

    #[test]
    fn an_unlisted_nvenc_is_not_probed() {
        let c = chosen(&job((3840, 2160)), WITHOUT_NVENC, true, false);
        assert_eq!(c.name, "libx264");
    }

    #[test]
    fn an_explicit_codec_is_not_probed_and_gets_no_hint() {
        let mut j = job((3840, 2160));
        j.codec = Some("hevc_nvenc".into());
        let c = chosen(&j, WITH_NVENC, false, false);
        assert_eq!(
            c,
            Codec {
                name: "hevc_nvenc".into(),
                auto: false
            }
        );
        assert_eq!(c.hint(), None);
    }

    #[test]
    fn nvenc_args() {
        let args = args_for(&job((3840, 2160)), WITH_NVENC).unwrap();
        assert_eq!(after(&args, "-c:v"), Some("hevc_nvenc"));
        assert_eq!(after(&args, "-cq"), Some("18"));
        assert_eq!(after(&args, "-crf"), None);
        // The raw input, then the WAV, then the output.
        let input = [
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            "3840x2160",
            "-r",
            "120",
            "-i",
            "-",
        ];
        assert!(args.windows(input.len()).any(|w| w == input), "{args:?}");
        assert_eq!(
            after(&args[args.iter().position(|a| a == "-").unwrap()..], "-i"),
            Some("a.wav")
        );
        assert!(
            args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p"]),
            "{args:?}"
        );
        // The streams are equally long by construction; `-shortest` would buffer 10 s of frames.
        assert!(!args.iter().any(|a| a == "-shortest"));
        assert_eq!(args.last().map(String::as_str), Some("out/plz.mp4"));
    }

    #[test]
    fn x264_otherwise() {
        let args = args_for(&job((3840, 2160)), WITHOUT_NVENC).unwrap();
        assert_eq!(after(&args, "-c:v"), Some("libx264"));
        assert_eq!(after(&args, "-crf"), Some("18"));
        assert_eq!(after(&args, "-cq"), None);
    }

    #[test]
    fn an_explicit_codec_wins() {
        let mut j = job((3840, 2160));
        j.codec = Some("libx265".into());
        j.crf = Some(22);
        let args = args_for(&j, WITH_NVENC).unwrap();
        assert_eq!(after(&args, "-c:v"), Some("libx265"));
        assert_eq!(after(&args, "-crf"), Some("22"));
        j.codec = Some("h264_nvenc".into());
        let args = args_for(&j, WITHOUT_NVENC).unwrap();
        assert_eq!(after(&args, "-c:v"), Some("h264_nvenc"));
        assert_eq!(after(&args, "-cq"), Some("22"));
    }

    #[test]
    fn ten_bit_converts_to_10_bits_and_nvenc_takes_p010() {
        let mut j = job((3840, 2160));
        // 8-bit unless asked.
        let args = args_for(&j, WITH_NVENC).unwrap();
        assert_eq!(after(&args, "-pix_fmt"), Some("rgba"));
        assert!(args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p"]));
        assert!(after(&args, "-vf").unwrap().contains("format=yuv420p,"));
        j.pix_fmt = PixFmt::Yuv420p10le;
        let args = args_for(&j, WITH_NVENC).unwrap();
        assert_eq!(after(&args, "-c:v"), Some("hevc_nvenc"));
        assert!(after(&args, "-vf").unwrap().contains("format=yuv420p10le,"));
        assert!(
            args.windows(2).any(|w| w == ["-pix_fmt", "p010le"]),
            "{args:?}"
        );
        assert!(!args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p"]));
        for codec in ["libx265", "libx264"] {
            j.codec = Some(codec.into());
            let args = args_for(&j, WITH_NVENC).unwrap();
            assert!(
                args.windows(2).any(|w| w == ["-pix_fmt", "yuv420p10le"]),
                "{codec}: {args:?}"
            );
        }
    }

    #[test]
    fn odd_sizes_are_refused_for_yuv420() {
        let e = args_for(&job((1081, 1921)), WITH_NVENC).unwrap_err();
        assert_eq!(e.to_string(), "yuv420 needs even dimensions; try 1080x1920");
        let e = args_for(&job((1920, 1081)), WITH_NVENC).unwrap_err();
        assert!(e.to_string().ends_with("try 1920x1080"), "{e}");
        assert!(args_for(&job((1080, 1920)), WITH_NVENC).is_ok());
    }

    #[test]
    fn the_stderr_tail_keeps_the_last_20_lines() {
        let text: String = (1..=30).map(|i| format!("line {i}\r\n\n")).collect();
        let lines = tail(std::io::Cursor::new(text));
        assert_eq!(lines.len(), 20);
        assert_eq!(lines.front().map(String::as_str), Some("line 11"));
        assert_eq!(lines.back().map(String::as_str), Some("line 30"));
    }

    #[test]
    fn frames_start_at_the_tick() {
        let mut j = job((320, 180));
        j.fps = 30;
        assert_eq!(frame_seconds(&j, 7), 7.0 / 30.0);
        j.at_tick = Some(0);
        assert_eq!(frame_seconds(&j, 7), 7.0 / 30.0);
        j.at_tick = Some(4656);
        assert_eq!(frame_seconds(&j, 0), tick_seconds(4656));
        assert_eq!(frame_seconds(&j, 3), tick_seconds(4656) + 0.1);
    }

    #[test]
    fn the_dither_phase_follows_the_frame_only_when_temporal() {
        for frame in [0, 1, 63, 64, 1000, u64::MAX] {
            assert_eq!(DitherMode::Off.at(frame), srr_gpu::Dither::Off);
            assert_eq!(
                DitherMode::Static.at(frame),
                srr_gpu::Dither::On { phase: 0 }
            );
        }
        assert_eq!(DitherMode::Temporal.at(0), srr_gpu::Dither::On { phase: 0 });
        assert_eq!(DitherMode::Temporal.at(1), srr_gpu::Dither::On { phase: 1 });
        assert_eq!(
            DitherMode::Temporal.at(63),
            srr_gpu::Dither::On { phase: 63 }
        );
        assert_eq!(
            DitherMode::Temporal.at(64),
            srr_gpu::Dither::On { phase: 0 }
        );
        assert_eq!(
            DitherMode::Temporal.at((1 << 32) + 5),
            srr_gpu::Dither::On { phase: 5 }
        );
    }

    #[test]
    fn frame_count_rounds_up() {
        assert_eq!(frame_count(66.24, 120), 7949);
        assert_eq!(frame_count(2.0, 30), 60);
        assert_eq!(frame_count(0.1, 30), 3);
        assert_eq!(frame_count(1.0 / 120.0, 120), 1);
    }

    /// The runs' audio lengths add up to the export's audio for any frame rate and limit: the
    /// last frame ends after the demo's last tick (985.5 s at 30 fps against 985.475 s), and the
    /// last song plays on under it; a limit cuts the runs; each boundary is its tick's sample,
    /// less the new song's lead (U2E's pre-roll), and only the first run drops its lead.
    #[test]
    fn the_runs_audio_fills_the_export() {
        use crate::sequence::{FIRST, Sequence};
        for start in [FIRST, "glenz", "jplogo", "endscrl", "ddstars"] {
            let seq = Sequence::from_start(start).unwrap();
            for fps in [10, 24, 30, 60, 120] {
                for limit in [None, Some(1.0), Some(200.0), Some(500.5)] {
                    let duration = limit.map_or(seq.seconds(), |l: f64| l.min(seq.seconds()));
                    let seconds = frame_count(duration, fps) as f64 / f64::from(fps);
                    let total = (seconds * 48_000.0).round() as u64;
                    let runs = music_runs(&seq, seconds).unwrap();
                    assert_eq!(runs.len(), seq.music.len());
                    let sum: u64 = runs.iter().map(|r| r.frames).sum();
                    assert_eq!(sum, total, "{start} {fps} {limit:?}");
                    let mut at = 0;
                    for (k, (m, r)) in seq.music.iter().zip(&runs).enumerate() {
                        assert_eq!(r.drop_lead, k == 0);
                        let lead = match k {
                            0 => 0,
                            _ => srr_music::lead_frames(r.module, &m.start).unwrap(),
                        };
                        let b = (tick_seconds(m.begin) * 48_000.0).round() as u64;
                        assert_eq!(
                            at,
                            (b - lead).min(total),
                            "{start} run {k} starts at its sample"
                        );
                        at += r.frames;
                    }
                }
            }
        }
    }

    fn left_samples(path: &Path) -> Vec<i16> {
        std::fs::read(path).unwrap()[44..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]))
            .collect()
    }

    /// Where, within `slack` frames of `near`, `own` (a part's `--part` audio) sits in `run`
    /// sample for sample.
    fn sits_at(run: &[i16], own: &[i16], near: usize, slack: usize) -> Option<usize> {
        (near - slack..=near + slack).find(|&o| run.get(o..o + own.len()) == Some(own))
    }

    fn own_audio(name: &str, seconds: f64, dir: &Path) -> Vec<i16> {
        let entry = registry::find(name).unwrap();
        let path = dir.join(format!("{name}.wav"));
        let module = assets::module(entry.music.song).unwrap();
        srr_music::render_wav(module, &entry.music, seconds, &path).unwrap();
        left_samples(&path)
    }

    fn begin_sample(seq: &crate::sequence::Sequence, name: &str) -> usize {
        let s = seq.segments.iter().find(|s| s.name == name).unwrap();
        (tick_seconds(s.begin) * 48_000.0).round() as usize
    }

    /// The run from JPLOGO: U2E's song is led in under JPLOGO's last ticks, so ENDLOGO's and
    /// CRED's own `--part` audio sit at their begin samples in the run's (not 6,849 frames
    /// late); and the run ends as `--part endscrl` does, fading over ENDSCRL's ticks
    /// 22,968-23,031 and silent over its last 20.
    #[test]
    fn stretch_three_hears_its_parts_on_their_ticks_and_fades_out() {
        use crate::sequence::Sequence;
        let dir = std::env::temp_dir().join(format!("srr-export-s3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let seq = Sequence::from_start("jplogo").unwrap();
        let path = dir.join("run.wav");
        sequence_wav(&seq, seq.seconds(), &path).unwrap();
        let run = left_samples(&path);
        assert_eq!(run.len() as u64, (seq.seconds() * 48_000.0).round() as u64);
        for name in ["endlogo", "cred"] {
            let own = own_audio(name, 0.5, &dir);
            let b = begin_sample(&seq, name);
            // Within two frames: the song's polls are 684 or 685 frames, the ticks' samples
            // rounded (U2A sits 2 frames off ALKU's begin the same way).
            let lag = sits_at(&run, &own, b, 6).map(|o| o as i64 - b as i64);
            assert!(lag.is_some_and(|l| l.abs() <= 2), "{name}: {lag:?}");
        }
        // The lead replaced the last frames of JPLOGO's song, which are silent.
        let u2e = begin_sample(&seq, "u2e");
        let lead = srr_music::lead_frames(assets::MUSIC0, &seq.music[1].start).unwrap() as usize;
        assert_eq!(lead, 6849);
        let mut jplogo = music_runs(&seq, 20.0).unwrap()[0];
        jplogo.frames = u2e as u64;
        let alone = dir.join("jplogo-alone.wav");
        srr_music::wav::render_runs(&[jplogo], &alone).unwrap();
        let alone = left_samples(&alone);
        assert!(
            alone[u2e - lead..].iter().all(|&v| v == 0),
            "JPLOGO's last frames"
        );
        assert_eq!(&alone[..u2e - lead], &run[..u2e - lead]);
        let rms = |from: usize, to: usize| {
            let n = (to - from) as f64;
            (run[from..to]
                .iter()
                .map(|&v| f64::from(v).powi(2))
                .sum::<f64>()
                / n)
                .sqrt()
        };
        let endscrl = seq.segments.last().unwrap().begin;
        let at = |tick: i64| (tick_seconds(endscrl + tick) * 48_000.0).round() as usize;
        let loud = rms(at(22_900), at(22_968));
        let (early, late) = (rms(at(22_968), at(22_984)), rms(at(23_016), at(23_031)));
        assert!(loud > 3_000.0, "{loud}");
        assert!(early > late && late > 0.0, "{loud} {early} {late}");
        assert!(late < loud / 4.0, "{loud} {late}");
        assert!(
            run[at(23_032)..].iter().all(|&v| v == 0),
            "the last 20 ticks are silent"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The lag, within `slack` frames, at which `own` best matches `run` around `near` (least
    /// squared difference over `own`).
    fn best_lag(run: &[i16], own: &[i16], near: usize, slack: usize) -> i64 {
        let err = |o: usize| -> i64 {
            own.iter()
                .zip(&run[o..])
                .map(|(&a, &b)| (i64::from(a) - i64::from(b)).pow(2))
                .sum()
        };
        (near - slack..=near + slack)
            .min_by_key(|&o| err(o))
            .unwrap() as i64
            - near as i64
    }

    /// A start at a pre-rolled part (TECHNO, its lead capped by the ring) drops the lead, so the
    /// part after it hears the song on its ticks: PANICEND's own audio (GLENZ's song continued,
    /// so not TECHNO's samples) lines up best at its begin sample.
    #[test]
    fn a_start_at_a_pre_rolled_part_keeps_the_next_parts_in_step() {
        use crate::sequence::Sequence;
        let dir = std::env::temp_dir().join(format!("srr-export-techno-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let seq = Sequence::from_start("techno").unwrap();
        let b = begin_sample(&seq, "panicend");
        let path = dir.join("run.wav");
        sequence_wav(&seq, b as f64 / 48_000.0 + 3.0, &path).unwrap();
        let run = left_samples(&path);
        let own = own_audio("panicend", 2.6, &dir);
        // Tenths of a second over its first 2.5 s line up within a poll (684-685 frames): the
        // songs are separate `play_song`s, so TECHNO's rows may change a poll before GLENZ's
        // continued (measured: 0-2 frames for 5 windows, one poll early for 5, a repeat of the
        // pattern for 1).
        let lags: Vec<i64> = (0..11)
            .map(|k| best_lag(&run, &own[k * 12_000..][..4_800], b + k * 12_000, 11_000))
            .collect();
        let near = lags.iter().filter(|l| l.abs() <= 690).count();
        let exact = lags.iter().filter(|l| l.abs() <= 2).count();
        assert!(
            near >= 9 && exact >= 4,
            "PANICEND's song is off its ticks: lags {lags:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
