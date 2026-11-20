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
        experiments: cli.experiments(),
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

/// `--export` / `--frames`: headless, no window.
fn export(cli: &cli::Cli) -> ExitCode {
    let Some(name) = cli.part.as_deref() else {
        eprintln!("remastered: --export and --frames need --part <name>");
        return ExitCode::from(2);
    };
    let entry = match registry::find(name) {
        Ok(entry) => entry,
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
    match export::run(&job, entry) {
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
