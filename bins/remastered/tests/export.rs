//! End-to-end export: PNG frames with the audio, a missing ffmpeg, and a playable video.

use std::path::{Path, PathBuf};
use std::process::Command;

use remastered::export::{self, DitherMode, Job, Output};
use remastered::registry;
use remastered::sequence::Sequence;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{SAMPLES, render_to_rgba_samples, require_adapter};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("srr-export-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn job(size: (u32, u32), fps: u32, seconds: f64, out: Output) -> Job {
    Job {
        size,
        fps,
        style: Style::Smooth,
        codec: None,
        crf: None,
        out,
        limit_seconds: Some(seconds),
        at_tick: None,
        dither: DitherMode::Off,
        pix_fmt: export::PixFmt::Yuv420p,
    }
}

fn read_png(path: &Path) -> (u32, u32, Vec<u8>) {
    let dec = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = dec.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    buf.truncate(info.buffer_size());
    (info.width, info.height, buf)
}

fn has(program: &str) -> bool {
    Command::new(program).arg("-version").output().is_ok()
}

#[test]
fn exporting_frames_writes_every_frame_and_the_audio() {
    let Some(gpu) = require_adapter() else { return };
    let dir = scratch("frames");
    let entry = registry::find("plzpart").unwrap();
    let written =
        export::run(&job((160, 90), 30, 2.0, Output::Frames(dir.clone())), entry).unwrap();
    assert_eq!(written, 60);
    let mut pngs: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".png"))
        .collect();
    pngs.sort();
    let expected: Vec<_> = (0..60).map(|i| format!("{i:06}.png")).collect();
    assert_eq!(pngs, expected);
    for name in &pngs {
        let (w, h, _) = read_png(&dir.join(name));
        assert_eq!((w, h), (160, 90), "{name}");
    }
    let wav = std::fs::metadata(dir.join("audio.wav")).unwrap().len();
    assert_eq!(wav, 44 + 96_000 * 4);

    // Export goes through the same tonemap and readback as the goldens, so its frames are those
    // pixels exactly.
    let frame = Framing {
        width: 160,
        height: 90,
    };
    for i in [0u64, 30, 59] {
        let mut effect = (entry.make)(Style::Smooth);
        effect.prepare(&gpu, &frame);
        let t = Time {
            seconds: i as f64 / 30.0,
        };
        let expected = render_to_rgba_samples(&gpu, 160, 90, SAMPLES, |_, target| {
            effect.render(&gpu, target, &t, &frame)
        });
        let (_, _, got) = read_png(&dir.join(format!("{i:06}.png")));
        assert!(got == expected, "frame {i} differs from the readback path");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two one-second exports of ALKU (as `SRR_EXPORT_LIMIT=1` asks) write the same frames and the
/// same one-second WAV, byte for byte.
#[test]
fn alku_exports_are_deterministic() {
    let Some(_gpu) = require_adapter() else {
        return;
    };
    let entry = registry::find("alku").unwrap();
    let mut runs = Vec::new();
    for name in ["alku-a", "alku-b"] {
        let dir = scratch(name);
        let written =
            export::run(&job((160, 90), 30, 1.0, Output::Frames(dir.clone())), entry).unwrap();
        assert_eq!(written, 30);
        let wav = std::fs::read(dir.join("audio.wav")).unwrap();
        assert_eq!(wav.len(), 44 + 48_000 * 4);
        let frames: Vec<_> = (0..30)
            .map(|i| read_png(&dir.join(format!("{i:06}.png"))))
            .collect();
        runs.push((frames, wav));
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(runs[0].0 == runs[1].0, "the two exports' frames differ");
    assert!(runs[0].1 == runs[1].1, "the two exports' WAVs differ");
}

/// `--dither` reaches exports (ruling DS11): static adds the phase-0 pattern to every frame,
/// temporal moves it with the export's frame index (so its frame 0 is static's), off is the
/// plain frame; the noise is at most a step or two; and a temporal export is the same on every
/// run. The grey plasma, whose slow gradient bands without it.
#[test]
fn a_dithered_export_is_keyed_on_the_frame_index() {
    let Some(_gpu) = require_adapter() else {
        return;
    };
    let entry = registry::find("plzpart").unwrap();
    let frames = |name: &str, dither: DitherMode| -> Vec<Vec<u8>> {
        let dir = scratch(name);
        let mut j = job((320, 180), 60, 3.0 / 60.0, Output::Frames(dir.clone()));
        j.at_tick = Some(2150);
        j.dither = dither;
        assert_eq!(export::run(&j, entry).unwrap(), 3);
        let f = (0..3)
            .map(|i| read_png(&dir.join(format!("{i:06}.png"))).2)
            .collect();
        let _ = std::fs::remove_dir_all(&dir);
        f
    };
    let off = frames("dither-off", DitherMode::Off);
    let fixed = frames("dither-static", DitherMode::Static);
    let moving = frames("dither-temporal-a", DitherMode::Temporal);
    assert!(
        moving == frames("dither-temporal-b", DitherMode::Temporal),
        "two temporal exports differ"
    );
    assert!(moving[0] == fixed[0], "temporal frame 0 is not phase 0");
    for i in 0..3 {
        assert!(fixed[i] != off[i], "static frame {i} is not dithered");
        if i > 0 {
            assert!(moving[i] != fixed[i], "temporal frame {i} did not move");
        }
        for dithered in [&fixed[i], &moving[i]] {
            let worst = dithered
                .iter()
                .zip(&off[i])
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            assert!(worst <= 2, "frame {i}: the noise is {worst} steps");
        }
    }
}

/// Ruling R7-E1: an ENDLOGO export draws the nuts in smooth (the frames of
/// `logos::Logo::endlogo(Style::Smooth)`, which draws them) and the picture in classic, so a
/// frame of the hold differs between the two styles.
#[test]
fn an_endlogo_export_draws_the_nuts_in_smooth() {
    let Some(gpu) = require_adapter() else { return };
    let entry = registry::find("endlogo").unwrap();
    let (w, h) = (32, 18);
    let mut frames = Vec::new();
    for style in [Style::Smooth, Style::Classic] {
        let dir = scratch(&format!("endlogo-{style:?}"));
        let mut job = job((w, h), 1, 5.0, Output::Frames(dir.clone()));
        job.style = style;
        assert_eq!(export::run(&job, entry).unwrap(), 5);
        // Frame 4 is tick 280, in the hold.
        frames.push(read_png(&dir.join("000004.png")).2);
        let _ = std::fs::remove_dir_all(&dir);
    }
    let mut nuts = logos::Logo::endlogo(Style::Smooth);
    assert!(nuts.draws_nuts());
    let frame = Framing {
        width: w,
        height: h,
    };
    nuts.prepare(&gpu, &frame);
    let t = Time { seconds: 4.0 };
    let expected = render_to_rgba_samples(&gpu, w, h, SAMPLES, |_, target| {
        nuts.render(&gpu, target, &t, &frame)
    });
    assert!(frames[0] == expected, "the smooth export is not the nuts");
    assert!(frames[0] != frames[1], "classic draws the nuts too");
}

/// `--at`: frames from a tick of the part are the frames of a plain export at the same times,
/// the music is that stretch of the plain export's, and a tick past the end is refused.
#[test]
fn an_export_starts_at_a_tick() {
    let Some(gpu) = require_adapter() else { return };
    let entry = registry::find("plzpart").unwrap();
    let dir = scratch("at");
    // Tick 140 is 2 s at 70 fps (frame 140 of a plain 70 fps export, up to the tick rounding).
    let mut at = job((64, 36), 10, 0.5, Output::Frames(dir.clone()));
    at.at_tick = Some(140);
    assert_eq!(export::run(&at, entry).unwrap(), 5);
    let frame = Framing {
        width: 64,
        height: 36,
    };
    for i in 0..5u64 {
        let mut effect = (entry.make)(Style::Smooth);
        effect.prepare(&gpu, &frame);
        let t = Time {
            seconds: srr_core::tick_seconds(140) + i as f64 / 10.0,
        };
        let expected = render_to_rgba_samples(&gpu, 64, 36, SAMPLES, |_, target| {
            effect.render(&gpu, target, &t, &frame)
        });
        let (_, _, got) = read_png(&dir.join(format!("{i:06}.png")));
        assert!(got == expected, "frame {i}");
    }
    let wav = std::fs::read(dir.join("audio.wav")).unwrap();
    assert_eq!(wav.len(), 44 + 24_000 * 4);
    let plain_dir = scratch("at-plain");
    export::run(
        &job((16, 10), 10, 2.6, Output::Frames(plain_dir.clone())),
        entry,
    )
    .unwrap();
    let plain = std::fs::read(plain_dir.join("audio.wav")).unwrap();
    let skip = (srr_core::tick_seconds(140) * 48_000.0).round() as usize;
    assert_eq!(&wav[44..], &plain[44 + skip * 4..][..24_000 * 4]);

    let past = scratch("at-past");
    let mut late = job((16, 10), 10, 1.0, Output::Frames(past.clone()));
    late.at_tick = Some(1_000_000);
    let e = export::run(&late, entry).unwrap_err().to_string();
    assert!(e.contains("past the end of plzpart"), "{e}");
    for d in [dir, plain_dir, past] {
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[test]
fn a_missing_ffmpeg_is_reported() {
    let dir = scratch("noffmpeg");
    let empty = dir.join("empty-path");
    std::fs::create_dir_all(&empty).unwrap();
    let entry = registry::find("plzpart").unwrap();
    let job = job((320, 180), 30, 1.0, Output::Video(dir.join("out.mp4")));
    let err = export::run_with_path(&job, entry, Some(empty.as_os_str())).unwrap_err();
    assert_eq!(
        format!("{err:#}"),
        "ffmpeg not found on PATH (needed for --export; use --frames to write PNGs instead)"
    );
    assert!(!dir.join("out.mp4").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_non_empty_frames_directory_is_refused() {
    let dir = scratch("nonempty");
    std::fs::write(dir.join("000099.png"), b"stale").unwrap();
    let entry = registry::find("plzpart").unwrap();
    let err =
        export::run(&job((160, 90), 30, 1.0, Output::Frames(dir.clone())), entry).unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("is not empty"), "{msg}");
    assert!(msg.contains(&dir.display().to_string()), "{msg}");
    // Nothing was written.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An ffmpeg that lists NVENC, fails the NVENC probe, and then exits early (as a real one does
/// when its encoder will not open) without reading the frames.
#[cfg(unix)]
#[test]
fn an_ffmpeg_that_exits_early_is_reported_with_its_stderr() {
    use std::os::unix::fs::PermissionsExt;

    let Some(_gpu) = require_adapter() else {
        return;
    };
    let dir = scratch("earlyexit");
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let script = bin.join("ffmpeg");
    std::fs::write(
        &script,
        "#!/bin/sh\n\
         case \"$*\" in *-encoders*) echo ' V....D libx264   libx264 H.264'; \
         echo ' V....D hevc_nvenc  NVIDIA NVENC hevc encoder'; exit 0;; esac\n\
         echo '[enc @ 0x1] OpenEncodeSessionEx failed: unsupported device (2)' >&2\n\
         echo 'Error while opening encoder - maybe incorrect parameters' >&2\n\
         exit 187\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let entry = registry::find("plzpart").unwrap();
    let job = job((320, 180), 30, 1.0, Output::Video(dir.join("out.mp4")));
    let err = export::run_with_path(&job, entry, Some(bin.as_os_str())).unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("ffmpeg exited with"), "{msg}");
    assert!(msg.contains("187"), "{msg}");
    assert!(
        msg.contains("Error while opening encoder - maybe incorrect parameters"),
        "{msg}"
    );
    // The broken pipe is a consequence of the exit, not reported as the cause.
    assert!(!msg.to_lowercase().contains("broken pipe"), "{msg}");
    // The failed probe fell back to libx264, so there is no NVENC hint.
    assert!(!msg.contains("chosen automatically"), "{msg}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_video_export_produces_a_playable_file() {
    if !has("ffmpeg") || !has("ffprobe") {
        eprintln!("skipped: no ffmpeg/ffprobe on PATH");
        return;
    }
    let Some(_gpu) = require_adapter() else {
        return;
    };
    let dir = scratch("video");
    let out = dir.join("out.mp4");
    let mut job = job((320, 180), 30, 1.0, Output::Video(out.clone()));
    // libx264 everywhere, so the test does not depend on an NVENC device.
    job.codec = Some("libx264".into());
    let entry = registry::find("plzpart").unwrap();
    assert_eq!(export::run(&job, entry).unwrap(), 30);

    let probe = |args: &[&str]| {
        let o = Command::new("ffprobe")
            .args(["-v", "error"])
            .args(args)
            .arg(&out)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    let frames = probe(&[
        "-select_streams",
        "v:0",
        "-count_frames",
        "-show_entries",
        "stream=nb_read_frames,width,height",
        "-of",
        "csv=p=0",
    ]);
    assert_eq!(frames.trim(), "320,180,30");
    let audio = probe(&[
        "-select_streams",
        "a",
        "-show_entries",
        "stream=index",
        "-of",
        "csv=p=0",
    ]);
    assert_eq!(audio.lines().count(), 1, "audio streams: {audio:?}");
    // The temporary WAV next to the output is cleaned up.
    let left: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, vec![std::ffi::OsString::from("out.mp4")]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The WAV a `--part` export writes is the one the player before the whole-demo export wrote,
/// byte for byte (pinned from `round11/bin/remastered --part P --frames D --size 16x10 --fps 10
/// --limit 1.5`): the part path is unchanged. Its frames are the direct render's (above).
#[test]
fn a_part_exports_audio_is_unchanged() {
    let Some(_gpu) = require_adapter() else {
        return;
    };
    for (name, want) in [
        (
            "techno",
            "b16e22c5721da75e5297d1d8fccef94eb170e56a6521694d3da289cf76cbc791",
        ),
        (
            "ddstars",
            "719aed51e1999fdfd2989d5e201e2d368b25f24990769e9a16ad26103416c388",
        ),
    ] {
        let dir = scratch(&format!("pin-{name}"));
        let entry = registry::find(name).unwrap();
        let written =
            export::run(&job((16, 10), 10, 1.5, Output::Frames(dir.clone())), entry).unwrap();
        assert_eq!(written, 15);
        let wav = std::fs::read(dir.join("audio.wav")).unwrap();
        assert_eq!(sha256_hex(&wav), want, "{name}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// The song's samples from `start` for `polls` polls after its tick 0's (what a WAV of it holds
/// before that song position), in stereo frames.
fn frames_before(start: &srr_music::Start, polls: u32) -> usize {
    let module = remastered::assets::module(start.song).unwrap();
    let mut m = srr_music::Music::new(module, start).unwrap();
    let mut out = Vec::new();
    m.drain(&mut out);
    for _ in 0..polls {
        m.poll();
        m.drain(&mut out);
    }
    out.len() / 2
}

fn render_at(gpu: &srr_gpu::Gpu, name: &str, t: Time, (w, h): (u32, u32)) -> Vec<u8> {
    let entry = registry::find(name).unwrap();
    let mut effect = (entry.make)(Style::Smooth);
    let frame = Framing {
        width: w,
        height: h,
    };
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &t, &frame)
    })
}

/// A demo export from PAM across PAM -> BEGLOGO (one song): the frames switch at the sequence's
/// time, the frame before and after the boundary are each part's own frames at those local
/// times, and the audio is the song straight through, with BEGLOGO's own export audio at its
/// song position, sample for sample.
#[test]
fn a_demo_export_crosses_a_part_boundary_inside_a_song() {
    let Some(gpu) = require_adapter() else { return };
    let seq = Sequence::from_start("pam").unwrap();
    let dir = scratch("demo-pam");
    let size = (32, 18);
    assert_eq!(
        export::run_sequence(&job(size, 10, 6.0, Output::Frames(dir.clone())), &seq).unwrap(),
        60
    );
    // PAM is 377 ticks (5.379 s): frame 53 is PAM's last, frame 54 BEGLOGO's first.
    let at = |i: u64| seq.at(i as f64 / 10.0).unwrap();
    assert_eq!((at(53).name, at(54).name), ("pam", "beglogo"));
    assert!((at(53).local.seconds - 5.3).abs() < 1e-9);
    assert!((at(54).local.seconds - (5.4 - 377.0 / srr_core::TICK_HZ)).abs() < 1e-6);
    for i in [0u64, 53, 54, 59] {
        let m = at(i);
        let want = render_at(&gpu, m.name, m.local, size);
        let (_, _, got) = read_png(&dir.join(format!("{i:06}.png")));
        assert!(got == want, "frame {i} ({}) is not its own frame", m.name);
    }

    let wav = std::fs::read(dir.join("audio.wav")).unwrap();
    assert_eq!(wav.len(), 44 + 6 * 48_000 * 4);
    let straight = dir.join("straight.wav");
    let pam = registry::find("pam").unwrap().music;
    srr_music::render_wav(remastered::assets::MUSIC0, &pam, 6.0, &straight).unwrap();
    let straight = std::fs::read(&straight).unwrap();
    assert!(
        wav == straight,
        "the demo's audio is not the song straight through"
    );

    let beg = registry::find("beglogo").unwrap().music;
    let own = dir.join("beglogo.wav");
    srr_music::render_wav(remastered::assets::MUSIC0, &beg, 0.5, &own).unwrap();
    let own = std::fs::read(&own).unwrap();
    let s = frames_before(&pam, 377);
    // The song position is within a sample of the frame time.
    let t = (srr_core::tick_seconds(377) * 48_000.0).round() as i64;
    assert!((s as i64 - t).abs() <= 1, "{s} against {t}");
    assert_eq!(&wav[44 + s * 4..][..24_000 * 4], &own[44..]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A demo export from BEGLOGO across BEGLOGO -> GLENZ (the song changes): BEGLOGO's own audio up
/// to the boundary's sample, then GLENZ's own export audio from its sample 0; the frames on either
/// side are the parts' own.
#[test]
fn a_demo_export_starts_the_next_song_at_a_stretch_boundary() {
    let Some(gpu) = require_adapter() else { return };
    let seq = Sequence::from_start("beglogo").unwrap();
    let dir = scratch("demo-beg");
    let size = (32, 18);
    assert_eq!(
        export::run_sequence(&job(size, 10, 3.0, Output::Frames(dir.clone())), &seq).unwrap(),
        30
    );
    // BEGLOGO is 172 ticks (2.454 s).
    let at = |i: u64| seq.at(i as f64 / 10.0).unwrap();
    assert_eq!((at(24).name, at(25).name), ("beglogo", "glenz"));
    for i in [24u64, 25] {
        let m = at(i);
        let want = render_at(&gpu, m.name, m.local, size);
        let (_, _, got) = read_png(&dir.join(format!("{i:06}.png")));
        assert!(got == want, "frame {i} ({}) is not its own frame", m.name);
    }
    let wav = std::fs::read(dir.join("audio.wav")).unwrap();
    assert_eq!(wav.len(), 44 + 3 * 48_000 * 4);
    let b = (srr_core::tick_seconds(172) * 48_000.0).round() as usize;
    let own = |name: &str, seconds: f64| {
        let entry = registry::find(name).unwrap();
        let path = dir.join(format!("{name}.wav"));
        let module = remastered::assets::module(entry.music.song).unwrap();
        srr_music::render_wav(module, &entry.music, seconds, &path).unwrap();
        std::fs::read(&path).unwrap()
    };
    let beg = own("beglogo", 3.0);
    let glenz = own("glenz", 1.0);
    assert_eq!(&wav[44..44 + b * 4], &beg[44..44 + b * 4]);
    assert_eq!(&wav[44 + b * 4..], &glenz[44..][..(3 * 48_000 - b) * 4]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The muxed track of a demo video is the sequence's music in step with the frames: AAC at
/// 48 kHz stereo, both streams starting at 0 and as long as the frames, and the decoded sound
/// lines up with the `--frames` WAV (the sequencer's runs, tested sample for sample above) with
/// no lag, so the encoder's priming is trimmed and nothing drifts.
#[test]
fn a_demo_videos_sound_is_in_step_with_its_frames() {
    if !has("ffmpeg") || !has("ffprobe") {
        eprintln!("skipped: no ffmpeg/ffprobe on PATH");
        return;
    }
    let Some(_gpu) = require_adapter() else {
        return;
    };
    let seq = Sequence::from_start("beglogo").unwrap();
    let dir = scratch("demo-av");
    let out = dir.join("demo.mp4");
    let mut j = job((32, 18), 10, 3.0, Output::Video(out.clone()));
    j.codec = Some("libx264".into());
    assert_eq!(export::run_sequence(&j, &seq).unwrap(), 30);
    let frames = dir.join("frames");
    j.out = Output::Frames(frames.clone());
    assert_eq!(export::run_sequence(&j, &seq).unwrap(), 30);

    let o = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,sample_rate,channels,start_time,duration",
            "-of",
            "csv=p=0",
        ])
        .arg(&out)
        .output()
        .unwrap();
    let streams = String::from_utf8(o.stdout).unwrap();
    let lines: Vec<&str> = streams.lines().collect();
    assert_eq!(
        lines,
        [
            "h264,video,0.000000,3.000000",
            "aac,audio,48000,2,0.000000,3.000000"
        ],
        "{streams}"
    );

    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&out)
        .args(["-map", "0:a", "-f", "s16le", "-ac", "2", "-"])
        .output()
        .unwrap()
        .stdout;
    let left = |bytes: &[u8]| -> Vec<i32> {
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| i32::from(i16::from_le_bytes([c[0], c[1]])))
            .collect()
    };
    let wav = left(&std::fs::read(frames.join("audio.wav")).unwrap()[44..]);
    let got = left(&decoded);
    assert!(
        got.len() >= wav.len(),
        "{} of {} samples",
        got.len(),
        wav.len()
    );
    // The lag that best matches a tenth of a second of BEGLOGO's music, 1 s in.
    let (from, n) = (48_000usize, 4_800usize);
    let want = &wav[from..from + n];
    assert!(
        want.iter().any(|&v| v.abs() > 1_000),
        "the window is not silent"
    );
    let err = |lag: i64| -> i64 {
        let at = (from as i64 + lag) as usize;
        want.iter()
            .zip(&got[at..at + n])
            .map(|(a, b)| i64::from(a - b).pow(2))
            .sum()
    };
    let best = (-2048..=2048).min_by_key(|&lag| err(lag)).unwrap();
    assert_eq!(best, 0, "the sound is {best} samples off the frames");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_demo_export_refuses_at() {
    let seq = Sequence::from_start(remastered::sequence::FIRST).unwrap();
    let mut j = job((16, 10), 10, 1.0, Output::Frames(scratch("demo-at")));
    j.at_tick = Some(5);
    let e = export::run_sequence(&j, &seq).unwrap_err().to_string();
    assert!(e.contains("--at needs --part"), "{e}");
}

/// A size larger than the GPU's textures is refused before anything is written, for a part and
/// for the demo, instead of a wgpu validation panic after `audio.wav`.
#[test]
fn a_size_beyond_the_gpus_textures_is_refused_before_anything_is_written() {
    let Some(gpu) = require_adapter() else { return };
    let side = gpu.device.limits().max_texture_dimension_2d + 1;
    let entry = registry::find("plzpart").unwrap();
    let dir = scratch("too-large");
    let err = export::run(
        &job((side, 64), 10, 0.1, Output::Frames(dir.clone())),
        entry,
    )
    .unwrap_err();
    let msg = format!("{err:#}");
    assert!(msg.contains("larger than"), "{msg}");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "nothing written"
    );
    let seq = Sequence::from_start(remastered::sequence::FIRST).unwrap();
    let j = job((64, side), 10, 0.1, Output::Frames(dir.clone()));
    let msg = format!("{:#}", export::run_sequence(&j, &seq).unwrap_err());
    assert!(msg.contains("larger than"), "{msg}");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "nothing written"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A limit shorter than one frame is refused before anything is written, for a part and for the
/// demo, instead of an export of 0 frames that reports success.
#[test]
fn a_limit_shorter_than_a_frame_is_refused() {
    let entry = registry::find("glenz").unwrap();
    let dir = scratch("tiny");
    let j = job((16, 10), 10, 1e-10, Output::Frames(dir.clone()));
    let msg = format!("{:#}", export::run(&j, entry).unwrap_err());
    assert!(msg.contains("less than one frame"), "{msg}");
    let seq = Sequence::from_start(remastered::sequence::FIRST).unwrap();
    let msg = format!("{:#}", export::run_sequence(&j, &seq).unwrap_err());
    assert!(msg.contains("less than one frame"), "{msg}");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "nothing written"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
