//! Command-line options (spec §3, CLI).

use std::path::PathBuf;

use clap::Parser;
use remastered::export::{Job, Output, PixFmt};
use remastered::registry::{self, EffectEntry};
use remastered::sequence::{self, Sequence};
use srr_core::Style;

pub use remastered::export::DitherMode;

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
#[command(group(clap::ArgGroup::new("output").args(["export", "frames"])))]
pub struct Cli {
    /// Play or export this part only (its own music; in the window its last frame holds at
    /// the end). Without it the whole demo plays (from --start), and --export and --frames
    /// render the whole demo.
    #[arg(long)]
    pub part: Option<String>,

    /// Start the demo at this part and play on to the end, the music running on from that
    /// part's place in its song (default: the first part, alku), as choosing it in the menu
    /// does. `ddstars`, the hidden part, plays alone.
    #[arg(long, value_name = "NAME", conflicts_with = "part")]
    pub start: Option<String>,

    /// Picture shape: 16:9, 9:16, 4:3 or any W:H. In fullscreen (the default), the largest W:H
    /// rectangle that fits the display, centred, with black bars around it, so the parts lay
    /// out for that shape (9:16 on a landscape monitor is the portrait demo); without it,
    /// fullscreen fills the display in its own shape. With --windowed, the window's shape
    /// (default 16:9).
    #[arg(long, value_parser = parse_aspect)]
    pub aspect: Option<(u32, u32)>,

    /// Play in a window instead of borderless fullscreen on the current monitor.
    #[arg(long)]
    pub windowed: bool,

    /// Fullscreen, the default; accepted for old scripts and does nothing.
    #[arg(long, hide = true)]
    pub fullscreen: bool,

    /// Rendering style: smooth or classic.
    #[arg(long, default_value = "smooth")]
    pub style: Style,

    /// Dither against 8-bit banding: off, static or temporal. In the window the default is
    /// temporal with --style smooth, off with --style classic. --export and --frames are not
    /// dithered unless this is given; their temporal pattern follows the frame number, so an
    /// export is the same on every run (for a video upload: --dither static with --pix-fmt
    /// yuv420p10le).
    #[arg(long, value_enum)]
    pub dither: Option<DitherMode>,

    /// Bits per channel of the window's surface: auto (10 where the surface offers them, else
    /// 8, with a dither of one 8-bit step unless the display reports 10 bits), 8, or 10 (a
    /// display known to show 10 bits: a dither of one 10-bit step; bands there mean it does
    /// not). Exported frames are 8-bit (see --pix-fmt for the video).
    #[arg(long, value_enum, default_value = "auto")]
    pub bit_depth: BitDepth,

    /// Play without sound (time from the system clock).
    #[arg(long)]
    pub no_audio: bool,

    /// Render to a video file instead of a window.
    #[arg(long, conflicts_with = "frames")]
    pub export: Option<PathBuf>,

    /// Export size, WxH.
    #[arg(long, default_value = "3840x2160", value_parser = parse_size, requires = "output")]
    pub size: (u32, u32),

    /// Export frame rate.
    #[arg(
        long,
        default_value_t = 120,
        value_parser = clap::value_parser!(u32).range(1..),
        requires = "output"
    )]
    pub fps: u32,

    /// Export video codec (default: hevc_nvenc when ffmpeg has it and it opens, else libx264).
    #[arg(long, requires = "output")]
    pub codec: Option<String>,

    /// Export constant rate factor.
    #[arg(long, requires = "output")]
    pub crf: Option<u32>,

    /// Export video pixel format: yuv420p (8-bit, default) or yuv420p10le (10-bit; with --dither, it
    /// keeps the dither through the encoder, where 8 bits lets slow gradients band again).
    #[arg(long, value_enum, default_value = "yuv420p", requires = "output")]
    pub pix_fmt: PixFmt,

    /// Write PNG frames into this directory instead of a video.
    #[arg(long)]
    pub frames: Option<PathBuf>,

    /// Export at most this many seconds (tests; also `SRR_EXPORT_LIMIT`).
    #[arg(long, hide = true, requires = "output")]
    pub limit: Option<f64>,

    /// Export from this tick of the part (70.086 a second) instead of its start: the first
    /// frame shows that tick, and the music starts there too. Needs --part.
    #[arg(long, value_name = "TICK", requires = "output")]
    pub at: Option<u64>,
}

/// What an export renders.
pub enum Export {
    /// `--part`: that part only, as before.
    Part(&'static EffectEntry),
    /// No `--part`: the demo from `--start` (or its first part) to the end.
    Demo(Sequence),
}

impl std::fmt::Debug for Export {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Export::Part(e) => write!(f, "Part({})", e.name),
            Export::Demo(seq) => write!(f, "Demo({:?})", seq.segments.first().map(|s| s.name)),
        }
    }
}

impl Cli {
    /// What `--export` / `--frames` render: `--part` alone, else the demo from `--start`.
    /// `--at` needs `--part`.
    pub fn export_source(&self) -> Result<Export, String> {
        if let Some(name) = self.part.as_deref() {
            return registry::find(name).map(Export::Part);
        }
        if self.at.is_some() {
            return Err("--at needs --part (it is a tick of one part)".into());
        }
        let start = self.start.as_deref().unwrap_or(sequence::FIRST);
        Sequence::from_start(start).map(Export::Demo)
    }

    /// Whether any export option asks for headless output.
    pub fn wants_export(&self) -> bool {
        self.export.is_some() || self.frames.is_some()
    }

    /// Whether the live player goes fullscreen: unless `--windowed` (`--fullscreen` changes
    /// nothing).
    pub fn wants_fullscreen(&self) -> bool {
        !self.windowed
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
            codec: self.codec.clone(),
            crf: self.crf,
            out,
            limit_seconds,
            at_tick: self.at,
            // Off unless asked for: unlike the window, an export only dithers on request.
            dither: self.dither.unwrap_or(DitherMode::Off),
            pix_fmt: self.pix_fmt,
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
    use srr_gpu::Dither;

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
        assert!(cli.wants_fullscreen(), "fullscreen is the default");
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
        assert!(cli.no_audio && cli.wants_fullscreen());
        // `--fullscreen` is still accepted and changes nothing; `--windowed` gives a window.
        let cli = Cli::try_parse_from(["remastered", "--fullscreen"]).unwrap();
        assert_eq!((cli.aspect, cli.wants_fullscreen()), (None, true));
        let cli = Cli::try_parse_from(["remastered", "--windowed", "--aspect", "9:16"]).unwrap();
        assert_eq!((cli.aspect, cli.wants_fullscreen()), (Some((9, 16)), false));
        let cli = Cli::try_parse_from(["remastered", "--windowed", "--fullscreen"]).unwrap();
        assert!(!cli.wants_fullscreen());
        assert!(Cli::try_parse_from(["remastered", "--aspect", "0:9"]).is_err());
        let help = <Cli as clap::CommandFactory>::command()
            .render_long_help()
            .to_string();
        assert!(help.contains("black bars"), "{help}");
        assert!(help.contains("--windowed"), "{help}");
        assert!(!help.contains("--fullscreen"), "{help}");

        assert!(Cli::try_parse_from(["remastered", "--size", "0x10"]).is_err());
        assert!(Cli::try_parse_from(["remastered", "--style", "neon"]).is_err());
        let cli = Cli::try_parse_from(["remastered", "--frames", "out"]).unwrap();
        assert!(cli.wants_export());
        assert!(Cli::try_parse_from(["remastered", "--frames", "a", "--export", "b.mp4"]).is_err());
    }

    /// Ruling R7-E1: `endlogo-3d`, the last experiment, is smooth ENDLOGO's default, and the
    /// `--experiment` switch is gone with it (as `lnszoom-tilt` went in review round 5).
    #[test]
    fn there_is_no_experiment_switch() {
        for args in [
            &["remastered", "--experiment", "endlogo-3d"][..],
            &["remastered", "--experiment", "lnszoom-tilt"],
            &["remastered", "--experiment"],
        ] {
            let e = Cli::try_parse_from(args).unwrap_err();
            assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument, "{e}");
        }
        let help = <Cli as clap::CommandFactory>::command()
            .render_long_help()
            .to_string();
        assert!(!help.to_lowercase().contains("experiment"), "{help}");
        assert!(!help.contains("endlogo-3d"), "{help}");
    }

    /// The export options need --export or --frames, so the window never ignores one silently.
    #[test]
    fn export_options_without_an_export_are_refused() {
        for more in [
            &["--at", "2150"][..],
            &["--size", "640x360"],
            &["--fps", "60"],
            &["--codec", "libx264"],
            &["--crf", "20"],
            &["--pix-fmt", "yuv420p10le"],
            &["--limit", "1"],
        ] {
            let mut args = vec!["remastered", "--part", "plzpart"];
            args.extend_from_slice(more);
            let e = Cli::try_parse_from(&args).unwrap_err();
            assert_eq!(
                e.kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "{more:?}"
            );
            args.extend_from_slice(&["--frames", "f"]);
            assert!(Cli::try_parse_from(&args).is_ok(), "{more:?}");
        }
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

    /// `--part` exports one part; without it the demo from `--start` (default alku); `--start`
    /// and `--part` conflict; `--at` needs `--part`; unknown names list the valid ones.
    #[test]
    fn an_export_without_a_part_is_the_demo_from_start() {
        let source = |args: &[&str]| {
            let mut all = vec!["remastered", "--frames", "f"];
            all.extend_from_slice(args);
            Cli::try_parse_from(all).unwrap().export_source()
        };
        match source(&["--part", "techno"]).unwrap() {
            Export::Part(e) => assert_eq!(e.name, "techno"),
            other => panic!("{other:?}"),
        }
        match source(&[]).unwrap() {
            Export::Demo(seq) => {
                assert_eq!(seq.segments[0].name, "alku");
                assert_eq!(seq.segments.len(), 19);
            }
            other => panic!("{other:?}"),
        }
        match source(&["--start", "lnszoom"]).unwrap() {
            Export::Demo(seq) => {
                let names: Vec<_> = seq.segments.iter().map(|s| s.name).collect();
                assert_eq!(names[..2], ["lnszoom", "plzpart"]);
                assert_eq!(names.last(), Some(&"endscrl"));
            }
            other => panic!("{other:?}"),
        }
        match source(&["--start", "ddstars"]).unwrap() {
            Export::Demo(seq) => assert_eq!(seq.segments.len(), 1),
            other => panic!("{other:?}"),
        }
        assert!(
            source(&["--start", "nosuch"])
                .unwrap_err()
                .contains("valid:")
        );
        assert!(
            source(&["--part", "nosuch"])
                .unwrap_err()
                .contains("valid:")
        );
        assert!(
            source(&["--at", "5"])
                .unwrap_err()
                .contains("--at needs --part")
        );
        assert!(source(&["--part", "glenz", "--at", "5"]).is_ok());
        let both = Cli::try_parse_from(["remastered", "--part", "glenz", "--start", "glenz"]);
        assert_eq!(
            both.unwrap_err().kind(),
            clap::error::ErrorKind::ArgumentConflict
        );
        let help = <Cli as clap::CommandFactory>::command()
            .render_long_help()
            .to_string();
        assert!(help.contains("--start <NAME>"), "{help}");
        assert!(help.contains("render the whole demo"), "{help}");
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
    fn the_pix_fmt_is_8_bit_unless_asked() {
        let job = |more: &[&str]| {
            let mut all = vec!["remastered", "--export", "a.mp4"];
            all.extend_from_slice(more);
            Cli::try_parse_from(all).map(|c| c.export_job(None).unwrap().pix_fmt)
        };
        assert_eq!(job(&[]).unwrap(), PixFmt::Yuv420p);
        assert_eq!(job(&["--pix-fmt", "yuv420p"]).unwrap(), PixFmt::Yuv420p);
        assert_eq!(
            job(&["--pix-fmt", "yuv420p10le"]).unwrap(),
            PixFmt::Yuv420p10le
        );
        assert!(job(&["--pix-fmt", "p010le"]).is_err());
    }

    #[test]
    fn an_export_is_undithered_unless_the_flag_asks() {
        let job = |more: &[&str]| {
            let mut all = vec!["remastered", "--frames", "f"];
            all.extend_from_slice(more);
            Cli::try_parse_from(all).unwrap().export_job(None).unwrap()
        };
        // Not the window's style default: a smooth export stays plain.
        assert_eq!(job(&[]).dither, DitherMode::Off);
        assert_eq!(job(&["--style", "smooth"]).dither, DitherMode::Off);
        for (name, want) in [
            ("off", DitherMode::Off),
            ("static", DitherMode::Static),
            ("temporal", DitherMode::Temporal),
        ] {
            assert_eq!(job(&["--dither", name]).dither, want);
            assert_eq!(job(&["--style", "classic", "--dither", name]).dither, want);
        }
    }
}
