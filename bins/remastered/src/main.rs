//! Second Reality Remastered: the player. It plays the 1993 demo in a window, one part or the
//! whole run with its music, or exports it as a video or PNG frames.
//!
//! The binary's modules, from the command line to the screen:
//!
//! - `cli`: the options (clap).
//! - `app`: the winit window, the surface and each redraw.
//! - `flow`: what the player is doing (a run, the menu, quitting), as a pure state machine.
//! - `menu`: the part menu, drawn into a CPU image and blitted.
//!
//! The library half (`remastered`), which the integration tests and `tools/cred-stills` use too:
//!
//! - `registry`: every part by name, and how to make its effect.
//! - `sequence`: the demo's timeline: which part shows when, and the music under it.
//! - `preload`: makes the next part ready on a worker thread.
//! - `export`: offline rendering to ffmpeg or PNGs.
//! - `assets`: the original songs, embedded.
//!
//! The run, the menu and the preload are designed in
//! `docs/superpowers/specs/2026-11-29-demo-sequence-design.md`.

mod app;
mod cli;
mod flow;
mod menu;

use remastered::{export, registry, sequence};

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    if cli.wants_export() {
        return run_export(&cli);
    }
    // clap accepts only registered names for --part and --start.
    let index = |name| registry::index(name).expect("a registered part");
    let begin = match (cli.part.as_deref(), cli.start.as_deref()) {
        (Some(name), _) => flow::Flow::part(index(name)),
        (None, start) => flow::Flow::demo(index(start.unwrap_or(sequence::FIRST))),
    };
    let options = app::Options {
        begin,
        aspect: cli.aspect,
        fullscreen: !cli.windowed,
        style: cli.style,
        dither: cli.dither_mode(),
        bit_depth: cli.bit_depth,
        no_audio: cli.no_audio,
    };
    match app::run(options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("remastered: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// `--export` / `--frames`: headless, no window. `--part` exports that part; without it, the
/// demo from `--start` (spec `2026-11-29-demo-sequence-design.md` §5).
fn run_export(cli: &cli::Cli) -> ExitCode {
    let (source, job) = match cli.export_source().and_then(|s| Ok((s, cli.export_job()?))) {
        Ok(both) => both,
        Err(e) => {
            eprintln!("remastered: {e}");
            return ExitCode::from(2);
        }
    };
    let result = match &source {
        cli::Export::Part(entry) => export::run(&job, entry),
        cli::Export::Demo(seq) => export::run_sequence(&job, seq),
    };
    match result {
        Ok(frames) => {
            let to = match &job.out {
                export::Output::Video(p) | export::Output::Frames(p) => p.display(),
            };
            eprintln!("remastered: wrote {frames} frames to {to}");
            end_finished_export()
        }
        Err(e) => {
            eprintln!("remastered: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// Ends a finished export without the process's exit handlers. Every frame file is closed,
/// ffmpeg has been waited for and every thread of ours joined by now; stderr is unbuffered.
#[cfg(target_os = "linux")]
fn end_finished_export() -> ExitCode {
    use std::io::Write;
    let _ = std::io::stdout().flush();
    // On Dozen over D3D12 (WSL2) some exports died after this point: an exit-time destructor
    // unmaps libd3d12core.so while a thread of the NVIDIA driver still runs in it (SIGSEGV
    // there, or a corrupted heap and abort). `_exit` skips those handlers; `process::exit` runs them.
    // SAFETY: `_exit` only ends the process; nothing of ours is left to flush or close.
    unsafe { libc::_exit(0) }
}

#[cfg(not(target_os = "linux"))]
fn end_finished_export() -> ExitCode {
    ExitCode::SUCCESS
}
