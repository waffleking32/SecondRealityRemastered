//! Command-line options (spec §3, CLI).

use std::path::PathBuf;

use clap::Parser;
use remastered::export::{Job, Output};
use srr_core::{Experiment, Experiments, Style};
use srr_gpu::Dither;

/// `--dither`: the noise the live player adds before the display's 8 or 10 bits.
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
    /// What `--style` gets when `--dither` is not given: smooth hides the bands, classic keeps
    /// its pixels as they are.
    pub fn default_for(style: Style) -> DitherMode {
        match style {
            Style::Smooth => DitherMode::Temporal,
            Style::Classic => DitherMode::Off,
        }
    }

    /// The tonemap's dither for presented frame number `frame`.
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

/// `--bit-depth`: the bits per channel of the window's surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, clap::ValueEnum)]
pub enum BitDepth {
    /// A 10-bit surface where there is one, else 8. The dither stays one 8-bit step unless the
    /// display reports 10 bits.
    #[default]
    Auto,
    /// 8 bits, for a driver that presents 10 wrongly.
    #[value(name = "8")]
    Eight,
    /// As `auto`, for a display known to show 10 bits: the dither is one 10-bit step. A note
    /// when the surface has no 10-bit format.
    #[value(name = "10")]
    Ten,
}

/// Second Reality Remastered: the demo's effects on the GPU, at any size and refresh rate.
#[derive(Debug, Parser)]
#[command(name = "remastered", version)]
pub struct Cli {
    /// The effect to play; with none, a menu of the effects.
    #[arg(long)]
    pub part: Option<String>,

    /// Picture shape: 16:9, 9:16, 4:3 or any W:H. In a window, the window's shape (default
    /// 16:9). With --fullscreen, the largest W:H rectangle that fits the display, centred, with
    /// black bars around it, so the parts lay out for that shape (9:16 on a landscape monitor
    /// is the portrait demo); without it, fullscreen fills the display in its own shape.
    #[arg(long, value_parser = parse_aspect)]
    pub aspect: Option<(u32, u32)>,

    /// Borderless fullscreen on the current monitor (see --aspect for its shape).
    #[arg(long)]
    pub fullscreen: bool,

    /// Rendering style: smooth or classic.
    #[arg(long, default_value = "smooth")]
    pub style: Style,

    /// Dither against 8-bit banding in the window: off, static or temporal (default: temporal
    /// with --style smooth, off with --style classic). Ignored by --export and --frames, whose
    /// output is never dithered.
    #[arg(long, value_enum)]
    pub dither: Option<DitherMode>,

    /// Bits per channel of the window's surface: auto (10 where the surface offers them, else
    /// 8, with a dither of one 8-bit step unless the display reports 10 bits), 8, or 10 (a
    /// display known to show 10 bits: a dither of one 10-bit step; bands there mean it does
    /// not). Exports are always 8-bit.
    #[arg(long, value_enum, default_value = "auto")]
    pub bit_depth: BitDepth,

    /// Switch on an experimental look to try, by name (repeatable): endlogo-3d (ENDLOGO's two
    /// nuts as real 3D geometry with a threaded bore, seen by a slowly orbiting camera, smooth
    /// only). The default looks are unchanged without it. Applies to the window, the menu and
    /// exports.
    #[arg(long = "experiment", value_name = "NAME")]
    pub experiment: Vec<Experiment>,

    /// Play without sound (time from the system clock).
    #[arg(long)]
    pub no_audio: bool,

    /// Render to a video file instead of a window.
    #[arg(long, conflicts_with = "frames")]
    pub export: Option<PathBuf>,

    /// Export size, WxH.
    #[arg(long, default_value = "3840x2160", value_parser = parse_size)]
    pub size: (u32, u32),

    /// Export frame rate.
    #[arg(long, default_value_t = 120, value_parser = clap::value_parser!(u32).range(1..))]
    pub fps: u32,

    /// Export video codec (default: hevc_nvenc when ffmpeg has it and it opens, else libx264).
    #[arg(long)]
    pub codec: Option<String>,

    /// Export constant rate factor.
    #[arg(long)]
    pub crf: Option<u32>,

    /// Write PNG frames into this directory instead of a video.
    #[arg(long)]
    pub frames: Option<PathBuf>,

    /// Export at most this many seconds (tests; also `SRR_EXPORT_LIMIT`).
    #[arg(long, hide = true)]
    pub limit: Option<f64>,

    /// Export from this tick of the part (70.086 a second) instead of its start: the first
    /// frame shows that tick, and the music starts there too.
    #[arg(long, value_name = "TICK")]
    pub at: Option<u64>,
}

impl Cli {
    /// The experiments switched on.
    pub fn experiments(&self) -> Experiments {
        self.experiment.iter().collect()
    }

    /// Whether any export option asks for headless output.
    pub fn wants_export(&self) -> bool {
        self.export.is_some() || self.frames.is_some()
    }

    /// The live player's dither: `--dither` when given, else the style's default.
    pub fn dither_mode(&self) -> DitherMode {
        self.dither
            .unwrap_or_else(|| DitherMode::default_for(self.style))
    }

    /// The export these options ask for. `env_limit` is `SRR_EXPORT_LIMIT`; `--limit` wins
    /// over it.
    pub fn export_job(&self, env_limit: Option<&str>) -> Result<Job, String> {
        let out = match (&self.export, &self.frames) {
            (Some(file), _) => Output::Video(file.clone()),
            (None, Some(dir)) => Output::Frames(dir.clone()),
            (None, None) => return Err("no --export or --frames".into()),
        };
        let limit_seconds = match (self.limit, env_limit) {
            (Some(limit), _) => Some(limit),
            (None, Some(s)) => Some(
                s.trim()
                    .parse::<f64>()
                    .map_err(|_| format!("SRR_EXPORT_LIMIT=`{s}` is not a number of seconds"))?,
            ),
            (None, None) => None,
        };
        if limit_seconds.is_some_and(|l| l.is_nan() || l <= 0.0) {
            return Err("the export limit must be a positive number of seconds".into());
        }
        Ok(Job {
            size: self.size,
            fps: self.fps,
            style: self.style,
            experiments: self.experiments(),
            codec: self.codec.clone(),
            crf: self.crf,
            out,
            limit_seconds,
            at_tick: self.at,
        })
    }
}

/// `WxH` with both sides positive.
pub fn parse_size(s: &str) -> Result<(u32, u32), String> {
    parse_pair(s, 'x', "WxH")
}

/// `W:H` with both sides positive.
pub fn parse_aspect(s: &str) -> Result<(u32, u32), String> {
    parse_pair(s, ':', "W:H")
}

fn parse_pair(s: &str, sep: char, form: &str) -> Result<(u32, u32), String> {
    let bad = || format!("`{s}` is not {form} with both sides positive");
    let (a, b) = s.split_once(sep).ok_or_else(bad)?;
    let a: u32 = a.trim().parse().map_err(|_| bad())?;
    let b: u32 = b.trim().parse().map_err(|_| bad())?;
    if a == 0 || b == 0 {
        return Err(bad());
    }
    Ok((a, b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_sizes_and_aspects() {
        assert_eq!(parse_size("3840x2160"), Ok((3840, 2160)));
        assert_eq!(parse_aspect("9:16"), Ok((9, 16)));
        assert!(parse_size("0x10").is_err());
        assert!(parse_size("10x0").is_err());
        assert!(parse_aspect("16x9").is_err());
        assert!(parse_size("axb").is_err());

        let cli = Cli::try_parse_from(["remastered"]).unwrap();
        // No --aspect: the player's default window shape, or the display's when fullscreen.
        assert_eq!(cli.aspect, None);
        assert!(!cli.fullscreen);
        assert_eq!(cli.style, Style::Smooth);
        assert_eq!(cli.size, (3840, 2160));
        assert_eq!(cli.fps, 120);
        assert!(!cli.wants_export());

        let cli = Cli::try_parse_from([
            "remastered",
            "--part",
            "plzpart",
            "--aspect",
            "9:16",
            "--style",
            "classic",
            "--no-audio",
            "--fullscreen",
        ])
        .unwrap();
        assert_eq!(cli.part.as_deref(), Some("plzpart"));
        assert_eq!(cli.aspect, Some((9, 16)));
        assert_eq!(cli.style, Style::Classic);
        assert!(cli.no_audio && cli.fullscreen);
        let cli = Cli::try_parse_from(["remastered", "--fullscreen"]).unwrap();
        assert_eq!((cli.aspect, cli.fullscreen), (None, true));
        assert!(Cli::try_parse_from(["remastered", "--aspect", "0:9"]).is_err());
        let help = <Cli as clap::CommandFactory>::command()
            .render_long_help()
            .to_string();
        assert!(help.contains("black bars"), "{help}");

        assert!(Cli::try_parse_from(["remastered", "--size", "0x10"]).is_err());
        assert!(Cli::try_parse_from(["remastered", "--style", "neon"]).is_err());
        let cli = Cli::try_parse_from(["remastered", "--frames", "out"]).unwrap();
        assert!(cli.wants_export());
        assert!(Cli::try_parse_from(["remastered", "--frames", "a", "--export", "b.mp4"]).is_err());
    }

    #[test]
    fn experiments_are_named_repeatable_and_reach_the_export() {
        let parse = |args: &[&str]| {
            let mut all = vec!["remastered"];
            all.extend_from_slice(args);
            Cli::try_parse_from(all)
        };
        let cli = parse(&[]).unwrap();
        assert!(cli.experiments().is_empty());
        let cli = parse(&["--experiment", "endlogo-3d"]).unwrap();
        assert_eq!(
            cli.experiments(),
            Experiments::NONE.with(Experiment::Endlogo3d)
        );
        // Review round 5: the tilted floor is LNS&ZOOM's default, no longer an experiment.
        let e = parse(&["--experiment", "lnszoom-tilt"])
            .unwrap_err()
            .to_string();
        assert!(e.contains("lnszoom-tilt"), "{e}");
        let cli = parse(&[
            "--experiment",
            "endlogo-3d",
            "--experiment",
            "endlogo-3d",
            "--frames",
            "f",
        ])
        .unwrap();
        assert_eq!(
            cli.experiments().iter().collect::<Vec<_>>(),
            Experiment::ALL
        );
        assert_eq!(cli.export_job(None).unwrap().experiments, cli.experiments());
        let e = parse(&["--experiment", "wobble"]).unwrap_err().to_string();
        assert!(e.contains("wobble"), "{e}");
        for known in Experiment::ALL {
            assert!(e.contains(known.name()), "{e}");
        }
        assert!(parse(&["--experiment"]).is_err());
        // --help documents the option and every name.
        let help = <Cli as clap::CommandFactory>::command()
            .render_long_help()
            .to_string();
        assert!(help.contains("--experiment <NAME>"), "{help}");
        for known in Experiment::ALL {
            assert!(help.contains(known.name()), "{help}");
        }
        assert!(!help.contains("lnszoom-tilt"), "{help}");
    }

    #[test]
    fn the_export_job_takes_the_options_and_the_limit() {
        let cli = Cli::try_parse_from([
            "remastered",
            "--export",
            "out/plz.mp4",
            "--size",
            "2160x3840",
            "--fps",
            "60",
            "--codec",
            "libx264",
            "--crf",
            "20",
        ])
        .unwrap();
        let job = cli.export_job(None).unwrap();
        assert_eq!(job.out, Output::Video("out/plz.mp4".into()));
        assert_eq!((job.size, job.fps, job.crf), ((2160, 3840), 60, Some(20)));
        assert_eq!(job.codec.as_deref(), Some("libx264"));
        assert_eq!(job.limit_seconds, None);
        assert_eq!(cli.export_job(Some("5")).unwrap().limit_seconds, Some(5.0));
        assert!(cli.export_job(Some("five")).is_err());
        assert!(cli.export_job(Some("0")).is_err());

        assert_eq!(job.at_tick, None);
        let at = Cli::try_parse_from(["remastered", "--frames", "f", "--at", "4656"]).unwrap();
        assert_eq!(at.export_job(None).unwrap().at_tick, Some(4656));
        assert!(Cli::try_parse_from(["remastered", "--frames", "f", "--at", "-3"]).is_err());
        let cli = Cli::try_parse_from(["remastered", "--frames", "f", "--limit", "2.5"]).unwrap();
        let job = cli.export_job(Some("5")).unwrap();
        assert_eq!(job.out, Output::Frames("f".into()));
        assert_eq!(job.limit_seconds, Some(2.5));
    }

    #[test]
    fn dither_defaults_follow_the_style_and_the_flag_wins() {
        let mode = |args: &[&str]| {
            let mut all = vec!["remastered"];
            all.extend(args);
            Cli::try_parse_from(all).map(|cli| cli.dither_mode())
        };
        assert_eq!(mode(&[]).unwrap(), DitherMode::Temporal);
        assert_eq!(mode(&["--style", "smooth"]).unwrap(), DitherMode::Temporal);
        assert_eq!(mode(&["--style", "classic"]).unwrap(), DitherMode::Off);
        for (name, want) in [
            ("off", DitherMode::Off),
            ("static", DitherMode::Static),
            ("temporal", DitherMode::Temporal),
        ] {
            assert_eq!(mode(&["--dither", name]).unwrap(), want);
            assert_eq!(
                mode(&["--style", "classic", "--dither", name]).unwrap(),
                want
            );
            assert_eq!(
                mode(&["--dither", name, "--style", "smooth"]).unwrap(),
                want
            );
        }
        assert!(mode(&["--dither", "bayer"]).is_err());
        assert!(mode(&["--dither"]).is_err());
    }

    #[test]
    fn bit_depth_defaults_to_auto_and_takes_8_or_10() {
        let depth = |args: &[&str]| {
            let mut all = vec!["remastered"];
            all.extend_from_slice(args);
            Cli::try_parse_from(all).map(|cli| cli.bit_depth)
        };
        assert_eq!(depth(&[]).unwrap(), BitDepth::Auto);
        assert_eq!(depth(&["--bit-depth", "auto"]).unwrap(), BitDepth::Auto);
        assert_eq!(depth(&["--bit-depth", "8"]).unwrap(), BitDepth::Eight);
        assert_eq!(depth(&["--bit-depth", "10"]).unwrap(), BitDepth::Ten);
        assert!(depth(&["--bit-depth", "12"]).is_err());
        assert!(depth(&["--bit-depth"]).is_err());
        // Exports are 8-bit whatever is asked.
        assert!(depth(&["--frames", "f", "--bit-depth", "10"]).is_ok());
    }

    #[test]
    fn the_dither_phase_follows_the_frame_only_when_temporal() {
        for frame in [0, 1, 63, 64, 1000, u64::MAX] {
            assert_eq!(DitherMode::Off.at(frame), Dither::Off);
            assert_eq!(DitherMode::Static.at(frame), Dither::On { phase: 0 });
        }
        assert_eq!(DitherMode::Temporal.at(0), Dither::On { phase: 0 });
        assert_eq!(DitherMode::Temporal.at(1), Dither::On { phase: 1 });
        assert_eq!(DitherMode::Temporal.at(63), Dither::On { phase: 63 });
        assert_eq!(DitherMode::Temporal.at(64), Dither::On { phase: 0 });
        assert_eq!(
            DitherMode::Temporal.at((1 << 32) + 5),
            Dither::On { phase: 5 }
        );
    }

    #[test]
    fn export_takes_the_dither_flag_and_ignores_it() {
        // The job has no dither at all: exports go through the plain tonemap whatever is asked.
        let with = Cli::try_parse_from(["remastered", "--frames", "f", "--dither", "temporal"])
            .unwrap()
            .export_job(None)
            .unwrap();
        let without = Cli::try_parse_from(["remastered", "--frames", "f"])
            .unwrap()
            .export_job(None)
            .unwrap();
        assert_eq!(with, without);
    }
}
