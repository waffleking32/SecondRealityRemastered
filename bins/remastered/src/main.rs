//! Second Reality Remastered: the live player (window, menu, CLI).

mod app;
mod cli;
mod menu;

use remastered::{assets, export, registry};

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    if cli.wants_export() {
        return export(&cli);
    }
    if cli.start.is_some() {
        // The live player's sequence is the next step; until then --start is for exports.
        eprintln!("remastered: --start works with --export and --frames for now");
        return ExitCode::from(2);
    }
    let part = match cli.part.as_deref().map(registry::find).transpose() {
        Ok(part) => part,
        Err(e) => {
            eprintln!("remastered: {e}");
            return ExitCode::from(2);
        }
    };
    let options = app::Options {
        part,
        aspect: cli.aspect,
        fullscreen: cli.fullscreen,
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
