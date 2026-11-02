//! Second Reality Remastered: the live player (window, menu, CLI).

mod app;
mod assets;
mod cli;
mod menu;
mod registry;

use std::process::ExitCode;

use clap::Parser;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    if cli.wants_export() {
        // Task 10 replaces this with the headless exporter.
        let _ = (&cli.size, cli.fps, &cli.codec, cli.crf);
        eprintln!("export: not implemented yet");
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
