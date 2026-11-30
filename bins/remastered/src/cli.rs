//! Command-line options.

use std::path::PathBuf;

use clap::Parser;
use remastered::export::{DitherMode, Job, Output, PixFmt};
use remastered::registry::{self, EffectEntry};
use remastered::sequence::{self, Sequence};
use srr_core::Style;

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

/// The names `--part` and `--start` take, which `--help` and a wrong name's error list.
fn part_names() -> clap::builder::PossibleValuesParser {
    registry::EFFECTS.iter().map(|e| e.name).into()
}

/// The keys and a few examples, after the options in `--help`.
const HELP_KEYS: &str = "\
Keys: ESC stops the demo and shows the menu; ESC in the menu quits. In the menu the arrows move
and Enter plays the demo from the selected part.

Examples:
  remastered --windowed
  remastered --part plzpart
  remastered --export demo.mp4 --size 3840x2160 --fps 60";

/// Second Reality Remastered: the 1993 Future Crew demo, rendered on the GPU at any size and
/// refresh rate.
#[derive(Debug, Parser)]
#[command(name = "remastered", version, after_help = HELP_KEYS)]
#[command(group(clap::ArgGroup::new("output").args(["export", "frames"])))]
pub struct Cli {
    /// Play or export this part only (its own music; in the window its last frame holds at
    /// the end). Without it the whole demo plays (from --start), and --export and --frames
    /// render the whole demo.
    #[arg(long, value_name = "NAME", value_parser = part_names())]
    pub part: Option<String>,

    /// Start the demo at this part and play on to the end, the music running on from that
    /// part's place in its song (default: the first part, alku), as choosing it in the menu
    /// does. `ddstars`, the hidden part, plays alone.
    #[arg(long, value_name = "NAME", value_parser = part_names(), conflicts_with = "part")]
    pub start: Option<String>,

    /// Picture shape: 16:9, 9:16, 4:3 or any W:H. In fullscreen (the default), the largest W:H
    /// rectangle that fits the display, centred, with black bars around it, so the parts lay
    /// out for that shape (9:16 on a landscape monitor is the portrait demo); without it,
    /// fullscreen fills the display in its own shape. With --windowed, the window's shape
    /// (default 16:9).
    #[arg(long, value_parser = parse_aspect, conflicts_with = "output")]
    pub aspect: Option<(u32, u32)>,

    /// Play in a window instead of borderless fullscreen on the current monitor.
    #[arg(long, conflicts_with = "output")]
    pub windowed: bool,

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
    #[arg(long, value_enum, default_value = "auto", conflicts_with = "output")]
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

    /// Export quality: the constant rate factor (libx264/libx265 -crf, NVENC -cq; default 18;
    /// lower is better).
    #[arg(long, requires = "output")]
    pub crf: Option<u32>,

    /// Export video pixel format: yuv420p (8-bit, default) or yuv420p10le (10-bit; with
    /// --dither, it keeps the dither through the encoder, where 8 bits lets slow gradients band
    /// again).
    #[arg(long, value_enum, default_value = "yuv420p", requires = "output")]
    pub pix_fmt: PixFmt,

    /// Write PNG frames into this directory instead of a video.
    #[arg(long)]
    pub frames: Option<PathBuf>,

    /// Export only the first SECONDS seconds.
    #[arg(long, value_name = "SECONDS", requires = "output")]
    pub limit: Option<f64>,

    /// Export from this tick of the part (70.086 a second) instead of its start: the first
    /// frame shows that tick, and the music starts there too. Needs --part.
    #[arg(long, value_name = "TICK", requires = "output")]
    pub at: Option<u32>,
}

/// What an export renders.
pub enum Export {
    /// `--part`: that part only.
    Part(&'static EffectEntry),
    /// No `--part`: the demo from `--start` (or its first part) to the end.
    Demo(Sequence),
}

impl Cli {
    /// What `--export` / `--frames` render: `--part` alone, else the demo from `--start`.
    /// `--at` needs `--part`.
    pub fn export_source(&self) -> Result<Export, String> {
        if let Some(name) = self.part.as_deref() {
            return registry::find(name).map(Export::Part);
        }
        if self.at.is_some() {
            return Err(remastered::export::AT_NEEDS_PART.into());
        }
        let start = self.start.as_deref().unwrap_or(sequence::FIRST);
        Sequence::from_start(start).map(Export::Demo)
    }

    /// Whether any export option asks for headless output.
    pub fn wants_export(&self) -> bool {
        self.export.is_some() || self.frames.is_some()
    }

    /// The live player's dither: `--dither` when given, else the style's: smooth hides the
    /// bands, classic keeps its pixels as they are. (An export is undithered unless asked.)
    pub fn dither_mode(&self) -> DitherMode {
        self.dither.unwrap_or(match self.style {
            Style::Smooth => DitherMode::Temporal,
            Style::Classic => DitherMode::Off,
        })
    }

    /// The export these options ask for.
    pub fn export_job(&self) -> Result<Job, String> {
        let out = match (&self.export, &self.frames) {
            (Some(file), _) => Output::Video(file.clone()),
            (None, Some(dir)) => Output::Frames(dir.clone()),
            (None, None) => return Err("no --export or --frames".into()),
        };
        let limit_seconds = self.limit;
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
            // Unlike the window, an export only dithers on request.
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
        assert!(!cli.windowed, "fullscreen is the default");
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
        ])
        .unwrap();
        assert_eq!(cli.part.as_deref(), Some("plzpart"));
        assert_eq!(cli.aspect, Some((9, 16)));
        assert_eq!(cli.style, Style::Classic);
        assert!(cli.no_audio && !cli.windowed);
        let cli = Cli::try_parse_from(["remastered", "--windowed", "--aspect", "9:16"]).unwrap();
        assert_eq!((cli.aspect, cli.windowed), (Some((9, 16)), true));
        assert!(Cli::try_parse_from(["remastered", "--aspect", "0:9"]).is_err());

        assert!(Cli::try_parse_from(["remastered", "--size", "0x10"]).is_err());
        assert!(Cli::try_parse_from(["remastered", "--style", "neon"]).is_err());
        let cli = Cli::try_parse_from(["remastered", "--frames", "out"]).unwrap();
        assert!(cli.wants_export());
        assert!(Cli::try_parse_from(["remastered", "--frames", "a", "--export", "b.mp4"]).is_err());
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

    /// The window's options mean nothing to an export, so it refuses them too.
    #[test]
    fn window_options_with_an_export_are_refused() {
        for more in [
            &["--aspect", "9:16"][..],
            &["--windowed"],
            &["--bit-depth", "10"],
        ] {
            let mut args = vec!["remastered", "--part", "plzpart"];
            args.extend_from_slice(more);
            assert!(Cli::try_parse_from(&args).is_ok(), "{more:?}");
            for output in ["--frames", "--export"] {
                let mut args = args.clone();
                args.extend_from_slice(&[output, "f"]);
                let e = Cli::try_parse_from(&args).unwrap_err();
                assert_eq!(
                    e.kind(),
                    clap::error::ErrorKind::ArgumentConflict,
                    "{args:?}"
                );
            }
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
        let job = cli.export_job().unwrap();
        assert_eq!(job.out, Output::Video("out/plz.mp4".into()));
        assert_eq!((job.size, job.fps, job.crf), ((2160, 3840), 60, Some(20)));
        assert_eq!(job.codec.as_deref(), Some("libx264"));
        assert_eq!(job.limit_seconds, None);

        assert_eq!(job.at_tick, None);
        let at = Cli::try_parse_from(["remastered", "--frames", "f", "--at", "4656"]).unwrap();
        assert_eq!(at.export_job().unwrap().at_tick, Some(4656));
        assert!(Cli::try_parse_from(["remastered", "--frames", "f", "--at", "-3"]).is_err());
        // Far past any part, and never wrapped to a negative tick.
        for huge in ["4294967296", "9223372036854775808", "18446744073709551615"] {
            assert!(Cli::try_parse_from(["remastered", "--frames", "f", "--at", huge]).is_err());
        }
        let cli = Cli::try_parse_from(["remastered", "--frames", "f", "--limit", "2.5"]).unwrap();
        let job = cli.export_job().unwrap();
        assert_eq!(job.out, Output::Frames("f".into()));
        assert_eq!(job.limit_seconds, Some(2.5));
        let zero = Cli::try_parse_from(["remastered", "--frames", "f", "--limit", "0"]).unwrap();
        assert!(zero.export_job().is_err());
        assert!(Cli::try_parse_from(["remastered", "--frames", "f", "--limit", "five"]).is_err());
    }

    /// `--part` exports one part; without it the demo from `--start` (default alku); `--start`
    /// and `--part` conflict; `--at` needs `--part`; clap refuses unknown names.
    #[test]
    fn an_export_without_a_part_is_the_demo_from_start() {
        let source = |args: &[&str]| {
            let mut all = vec!["remastered", "--frames", "f"];
            all.extend_from_slice(args);
            Cli::try_parse_from(all).unwrap().export_source()
        };
        let demo = |args: &[&str]| match source(args).unwrap() {
            Export::Demo(seq) => seq.segments.iter().map(|s| s.name).collect::<Vec<_>>(),
            Export::Part(e) => panic!("{} is not the demo", e.name),
        };
        let Export::Part(e) = source(&["--part", "techno"]).unwrap() else {
            panic!("not a part")
        };
        assert_eq!(e.name, "techno");
        let all = demo(&[]);
        assert_eq!((all[0], all.len()), ("alku", 19));
        let names = demo(&["--start", "lnszoom"]);
        assert_eq!(names[..2], ["lnszoom", "plzpart"]);
        assert_eq!(names.last(), Some(&"endscrl"));
        assert_eq!(demo(&["--start", "ddstars"]), ["ddstars"]);
        let refused = |args: &[&str]| source(args).err().expect("refused");
        for flag in ["--start", "--part"] {
            let unknown = Cli::try_parse_from(["remastered", flag, "nosuch"]).unwrap_err();
            assert_eq!(unknown.kind(), clap::error::ErrorKind::InvalidValue);
        }
        assert!(refused(&["--at", "5"]).contains("--at needs --part"));
        assert!(source(&["--part", "glenz", "--at", "5"]).is_ok());
        let both = Cli::try_parse_from(["remastered", "--part", "glenz", "--start", "glenz"]);
        assert_eq!(
            both.unwrap_err().kind(),
            clap::error::ErrorKind::ArgumentConflict
        );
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
    }

    #[test]
    fn the_pix_fmt_is_8_bit_unless_asked() {
        let job = |more: &[&str]| {
            let mut all = vec!["remastered", "--export", "a.mp4"];
            all.extend_from_slice(more);
            Cli::try_parse_from(all).map(|c| c.export_job().unwrap().pix_fmt)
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
            Cli::try_parse_from(all).unwrap().export_job().unwrap()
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
