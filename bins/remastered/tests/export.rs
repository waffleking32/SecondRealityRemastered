//! End-to-end export: PNG frames with the audio, a missing ffmpeg, and a playable video.

use std::path::{Path, PathBuf};
use std::process::Command;

use remastered::export::{self, Job, Output};
use remastered::registry;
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
            seconds: export::tick_seconds(140) + i as f64 / 10.0,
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
    let skip = (export::tick_seconds(140) * 48_000.0).round() as usize;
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
