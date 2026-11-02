//! Offline export (spec §3, Output/Export): headless rendering at `t = frame / fps` exactly,
//! piped to ffmpeg as raw RGBA with the music muxed in, or written as PNG frames plus `audio.wav`.
//!
//! - The WAV is rendered first, by [`srr_music::render_wav`]; for a video it is a temporary file
//!   next to the output, removed afterwards.
//! - Frames come back through [`Readback`] from the same [`RgbaOut`] the goldens use, so an
//!   exported frame is the golden path's pixels exactly.
//! - A writer thread takes frames over a bounded channel of 4 and writes them to ffmpeg's stdin
//!   (or to PNGs), so the GPU, the readback ring and the encoder overlap. Nothing spins: the ring
//!   blocks on the device, the channel blocks on the writer.
//! - ffmpeg's stderr is read on its own thread into a ring of its last 20 lines, quoted in any
//!   error.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::sync_channel;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail, ensure};
use srr_core::{Framing, Style, Time};
use srr_gpu::{Gpu, Readback, RgbaOut, Target};

use crate::assets;
use crate::registry::EffectEntry;

/// The message for an ffmpeg that cannot be started.
pub const FFMPEG_NOT_FOUND: &str =
    "ffmpeg not found on PATH (needed for --export; use --frames to write PNGs instead)";

/// `-cq` / `-crf` when `--crf` is not given.
const DEFAULT_QUALITY: u32 = 18;
/// Frames queued between the render loop and the writer.
const CHANNEL_DEPTH: usize = 4;
/// ffmpeg stderr lines kept for error messages.
const STDERR_LINES: usize = 20;
/// The 4x MSAA the effects draw with.
const SAMPLES: u32 = 4;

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
    /// The ffmpeg video encoder; by default `hevc_nvenc` when ffmpeg lists it, else `libx264`.
    pub codec: Option<String>,
    /// `-cq` (NVENC) or `-crf` (anything else); default 18.
    pub crf: Option<u32>,
    pub out: Output,
    /// Caps the length (seconds) below the effect's duration: `SRR_EXPORT_LIMIT` or `--limit`.
    pub limit_seconds: Option<f64>,
}

/// Frames needed to cover `duration_s` at `fps`: `ceil(duration * fps)`.
pub fn frame_count(duration_s: f64, fps: u32) -> u64 {
    let n = duration_s * f64::from(fps);
    // Absorb the representation error of products such as 0.1 * 30 = 3.0000000000000004.
    (n - 1e-9).ceil().max(0.0) as u64
}

/// The ffmpeg command line (after the program name) that encodes raw RGBA frames from stdin,
/// muxed with `wav`. `encoders` is the output of `ffmpeg -hide_banner -encoders`.
pub fn ffmpeg_args(job: &Job, wav: &Path, encoders: &str) -> anyhow::Result<Vec<String>> {
    let Output::Video(out) = &job.out else {
        bail!("ffmpeg_args needs a video output");
    };
    check_even(job.size)?;
    let codec = choose_codec(job, encoders);
    let quality = job.crf.unwrap_or(DEFAULT_QUALITY).to_string();
    let (w, h) = job.size;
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
        "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,\
         setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv",
        "-c:v",
        &codec,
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
            "yuv420p",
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
    push(&mut args, &["-c:a", "aac", "-b:a", "320k", "-shortest"]);
    args.push(out.to_string_lossy().into_owned());
    Ok(args)
}

/// Refuses odd sizes, which yuv420 cannot hold, suggesting the even size below.
fn check_even((w, h): (u32, u32)) -> anyhow::Result<()> {
    if w % 2 == 0 && h % 2 == 0 {
        return Ok(());
    }
    let even = |v: u32| (v & !1).max(2);
    bail!("yuv420 needs even dimensions; try {}x{}", even(w), even(h))
}

fn choose_codec(job: &Job, encoders: &str) -> String {
    if let Some(codec) = &job.codec {
        return codec.clone();
    }
    let listed = |name: &str| {
        encoders
            .lines()
            .any(|l| l.split_whitespace().nth(1) == Some(name))
    };
    if listed("hevc_nvenc") {
        "hevc_nvenc".into()
    } else {
        "libx264".into()
    }
}

/// Runs `job`, finding ffmpeg on this process's `PATH`. Returns the frames written.
pub fn run(job: &Job, entry: &EffectEntry) -> anyhow::Result<u64> {
    run_with_path(job, entry, std::env::var_os("PATH").as_deref())
}

/// [`run`], with ffmpeg looked up on `path` (the child's `PATH`) instead of this process's.
pub fn run_with_path(job: &Job, entry: &EffectEntry, path: Option<&OsStr>) -> anyhow::Result<u64> {
    let (w, h) = job.size;
    ensure!(
        w > 0 && h > 0 && job.fps > 0,
        "export needs a size and an fps"
    );
    // Everything that can be refused is refused before any rendering.
    let encoders = match &job.out {
        Output::Video(_) => {
            check_even(job.size)?;
            Some(ffmpeg_encoders(path)?)
        }
        Output::Frames(_) => None,
    };
    let mut effect = (entry.make)(job.style);
    let mut duration = effect.duration().seconds;
    if let Some(limit) = job.limit_seconds {
        duration = duration.min(limit);
    }
    ensure!(
        duration > 0.0,
        "nothing to export: the duration is {duration} s"
    );
    let frames = frame_count(duration, job.fps);
    // The audio covers every frame, so `-shortest` never cuts the last one.
    let audio_seconds = frames as f64 / f64::from(job.fps);
    let module = assets::module(entry.music.song)
        .with_context(|| format!("no embedded module {}", entry.music.song))?;

    let gpu = Gpu::headless()?;
    let i = &gpu.adapter_info;
    eprintln!(
        "export: {} ({:?}); {} {w}x{h} at {} fps, {frames} frames ({audio_seconds:.3} s)",
        i.name, i.backend, entry.name, job.fps
    );
    let framing = Framing {
        width: w,
        height: h,
    };
    effect.prepare(&gpu, &framing);
    let mut render = |i: u64, target: &Target| {
        let t = Time {
            seconds: i as f64 / f64::from(job.fps),
        };
        effect.render(&gpu, target, &t, &framing);
    };

    match &job.out {
        Output::Frames(dir) => {
            std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
            let wav = dir.join("audio.wav");
            srr_music::render_wav(module, &entry.music, audio_seconds, &wav)
                .with_context(|| format!("write {}", wav.display()))?;
            let written = render_frames(&gpu, job.size, frames, &mut render, |i, px| {
                write_png(&dir.join(format!("{i:06}.png")), w, h, px)
            })?;
            Ok(written)
        }
        Output::Video(out) => {
            if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("create {}", parent.display()))?;
            }
            let wav = TempFile(temp_wav_path(out));
            srr_music::render_wav(module, &entry.music, audio_seconds, &wav.0)
                .with_context(|| format!("write {}", wav.0.display()))?;
            let args = ffmpeg_args(job, &wav.0, encoders.as_deref().unwrap_or(""))?;
            eprintln!("export: ffmpeg {}", args.join(" "));
            let mut ffmpeg = Ffmpeg::spawn(&args, path)?;
            let mut stdin = ffmpeg.child.stdin.take().expect("piped stdin");
            let written = render_frames(&gpu, job.size, frames, &mut render, move |_, px| {
                // Moved in, so ffmpeg sees EOF as soon as the writer ends.
                stdin.write_all(px).context("write a frame to ffmpeg")
            });
            ffmpeg.finish(written)
        }
    }
}

/// Renders frames `0..frames` through `render`, reads them back and hands them, in order, to
/// `write` on a writer thread. Returns the frames written.
fn render_frames(
    gpu: &Gpu,
    (w, h): (u32, u32),
    frames: u64,
    render: &mut dyn FnMut(u64, &Target),
    mut write: impl FnMut(u64, &[u8]) -> anyhow::Result<()> + Send,
) -> anyhow::Result<u64> {
    let target = Target::new(gpu, w, h, SAMPLES);
    let out = RgbaOut::new(gpu, w, h);
    let mut ring = Readback::new(gpu, w, h);
    let mut progress = Progress::new(frames);
    thread::scope(|s| {
        let (tx, rx) = sync_channel::<(u64, Vec<u8>)>(CHANNEL_DEPTH);
        let writer = s.spawn(move || -> anyhow::Result<u64> {
            let mut written = 0;
            for (i, px) in rx {
                debug_assert_eq!(i, written, "frames arrive in order");
                write(i, &px)?;
                written += 1;
            }
            Ok(written)
        });
        // A failed send means the writer has stopped; its error is reported by the join.
        'render: for i in 0..frames {
            render(i, &target);
            let mut enc = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("export frame"),
                });
            out.tonemap(gpu, &mut enc, &target);
            ring.submit(gpu, enc, out.texture(), i);
            // Drain whatever has arrived, so the ring's ready queue never grows.
            while let Some(f) = ring.next_ready(gpu, false) {
                if tx.send(f).is_err() {
                    break 'render;
                }
            }
            progress.tick(i + 1);
        }
        while let Some(f) = ring.next_ready(gpu, true) {
            if tx.send(f).is_err() {
                break;
            }
        }
        drop(tx);
        let written = writer.join().expect("export writer panicked")?;
        progress.done(written);
        ensure!(
            written == frames,
            "wrote {written} of {frames} frames (the writer stopped early)"
        );
        Ok(written)
    })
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

    /// Waits for ffmpeg (its stdin must already be closed) and turns a failed write or a
    /// non-zero exit into an error quoting its last stderr lines.
    fn finish(mut self, written: anyhow::Result<u64>) -> anyhow::Result<u64> {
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
            s
        };
        match written {
            Err(e) => Err(e.context(format!("ffmpeg ({status})\n{}", quoted()))),
            Ok(_) if !status.success() => Err(anyhow!("ffmpeg exited with {status}\n{}", quoted())),
            Ok(n) => Ok(n),
        }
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
        }
    }

    fn after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).map(String::as_str)
    }

    #[test]
    fn nvenc_is_chosen_when_listed() {
        let args = ffmpeg_args(&job((3840, 2160)), Path::new("a.wav"), WITH_NVENC).unwrap();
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
        assert!(args.iter().any(|a| a == "-shortest"));
        assert_eq!(args.last().map(String::as_str), Some("out/plz.mp4"));
    }

    #[test]
    fn x264_otherwise() {
        let args = ffmpeg_args(&job((3840, 2160)), Path::new("a.wav"), WITHOUT_NVENC).unwrap();
        assert_eq!(after(&args, "-c:v"), Some("libx264"));
        assert_eq!(after(&args, "-crf"), Some("18"));
        assert_eq!(after(&args, "-cq"), None);
    }

    #[test]
    fn an_explicit_codec_wins() {
        let mut j = job((3840, 2160));
        j.codec = Some("libx265".into());
        j.crf = Some(22);
        let args = ffmpeg_args(&j, Path::new("a.wav"), WITH_NVENC).unwrap();
        assert_eq!(after(&args, "-c:v"), Some("libx265"));
        assert_eq!(after(&args, "-crf"), Some("22"));
        j.codec = Some("h264_nvenc".into());
        let args = ffmpeg_args(&j, Path::new("a.wav"), WITHOUT_NVENC).unwrap();
        assert_eq!(after(&args, "-c:v"), Some("h264_nvenc"));
        assert_eq!(after(&args, "-cq"), Some("22"));
    }

    #[test]
    fn odd_sizes_are_refused_for_yuv420() {
        let e = ffmpeg_args(&job((1081, 1921)), Path::new("a.wav"), WITH_NVENC).unwrap_err();
        assert_eq!(e.to_string(), "yuv420 needs even dimensions; try 1080x1920");
        let e = ffmpeg_args(&job((1920, 1081)), Path::new("a.wav"), WITH_NVENC).unwrap_err();
        assert!(e.to_string().ends_with("try 1920x1080"), "{e}");
        assert!(ffmpeg_args(&job((1080, 1920)), Path::new("a.wav"), WITH_NVENC).is_ok());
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
    fn frame_count_rounds_up() {
        assert_eq!(frame_count(66.24, 120), 7949);
        assert_eq!(frame_count(2.0, 30), 60);
        assert_eq!(frame_count(0.1, 30), 3);
        assert_eq!(frame_count(1.0 / 120.0, 120), 1);
    }
}
