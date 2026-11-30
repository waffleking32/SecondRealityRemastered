//! Second Reality Remastered: the live player (window, menu, CLI).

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
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("remastered: {e:#}");
            ExitCode::FAILURE
        }
    }
}
