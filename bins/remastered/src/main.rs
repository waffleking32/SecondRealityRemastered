//! Second Reality Remastered: the live player (window, menu, CLI).

mod app;
mod cli;
mod flow;
mod menu;

use remastered::{assets, export, registry, sequence};

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    if cli.wants_export() {
        return export(&cli);
    }
    let begin = match (cli.part.as_deref(), cli.start.as_deref()) {
        (Some(name), _) => registry::find(name).map(app::Begin::Part),
        (None, start) => {
            let name = start.unwrap_or(sequence::FIRST);
            sequence::Sequence::from_start(name)
                .and_then(|_| registry::find(name))
                .map(app::Begin::Demo)
        }
    };
    let begin = match begin {
        Ok(begin) => begin,
        Err(e) => {
            eprintln!("remastered: {e}");
            return ExitCode::from(2);
        }
    };
    let options = app::Options {
        begin,
        aspect: cli.aspect,
        fullscreen: cli.wants_fullscreen(),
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
fn export(cli: &cli::Cli) -> ExitCode {
    let source = match cli.export_source() {
        Ok(source) => source,
        Err(e) => {
            eprintln!("remastered: {e}");
            return ExitCode::from(2);
        }
    };
    let env_limit = std::env::var("SRR_EXPORT_LIMIT").ok();
    let job = match cli.export_job(env_limit.as_deref()) {
        Ok(job) => job,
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
