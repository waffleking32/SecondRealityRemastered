//! `cred-stills`: writes `assets/art/cred-NN.png`, the 21 credit pictures as stills of the
//! remaster (see the library's docs, `assets/art/README.md` and ruling R4-C1).
//!
//! `cargo run -p cred-stills --release -- [--out DIR] [--only N,N,...] [--frames DIR]`
//! - `--out`: where the stills go (default: the repo's `assets/art`);
//! - `--only`: just these screens (the recursive 20 always starts from the original picture
//!   and renders its passes in turn);
//! - `--frames`: also write each slot's full 4:3 render, reduced to 1280 × 960, for review.

use std::borrow::Cow;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, bail};
use cred_stills::{Image, RECURSION_PASSES, RENDER, SLOTS, Slot, table::RECURSIVE};
use credscrl::pass::ArtBytes;
use remastered::export::tick_seconds;
use remastered::registry;
use srr_core::{Effect, Experiments, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, Target, read_f16};

const USAGE: &str = "usage: cred-stills [--out DIR] [--only N,N,...] [--frames DIR]";

struct Args {
    out: PathBuf,
    only: Option<Vec<usize>>,
    frames: Option<PathBuf>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args> {
    let mut parsed = Args {
        out: PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/art")),
        only: None,
        frames: None,
    };
    while let Some(a) = args.next() {
        match a.as_str() {
            "--out" => parsed.out = PathBuf::from(args.next().context(USAGE)?),
            "--frames" => parsed.frames = Some(PathBuf::from(args.next().context(USAGE)?)),
            "--only" => {
                let list = args.next().context(USAGE)?;
                let screens = list
                    .split(',')
                    .map(|v| v.trim().parse::<usize>().ok().filter(|&s| s < SLOTS.len()))
                    .collect::<Option<Vec<_>>>()
                    .with_context(|| format!("--only takes screens 0-20: {list}"))?;
                parsed.only = Some(screens);
            }
            _ => bail!("{USAGE}"),
        }
    }
    Ok(parsed)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("cred-stills: {e:#}");
        std::process::exit(1);
    }
}

/// Renders `effect` at `tick` at [`RENDER`], 4:3, and reads the frame back in linear light.
fn render(gpu: &Gpu, effect: &mut dyn Effect<Gpu>, tick: u64) -> Image {
    let (w, h) = RENDER;
    let frame = Framing {
        width: w as u32,
        height: h as u32,
    };
    effect.prepare(gpu, &frame);
    let target = Target::new(gpu, frame.width, frame.height, SAMPLES);
    let t = Time {
        seconds: tick_seconds(tick),
    };
    effect.render(gpu, &target, &t, &frame);
    let (rw, rh, values) = read_f16(gpu, &target.texture, 0);
    assert_eq!((rw as usize, rh as usize), RENDER);
    Image::from_frame(w, h, &values)
}

fn run() -> Result<()> {
    let args = parse_args(std::env::args().skip(1))?;
    std::fs::create_dir_all(&args.out)?;
    if let Some(dir) = &args.frames {
        std::fs::create_dir_all(dir)?;
    }
    let gpu = Gpu::headless().context("no GPU adapter")?;
    let info = &gpu.adapter_info;
    eprintln!("adapter: {} ({:?})", info.name, info.backend);
    let credits = credscrl::cred::Credits::new()?;
    let wanted = |s: usize| args.only.as_ref().is_none_or(|l| l.contains(&s));
    let started = Instant::now();
    let mut failed = Vec::new();
    for slot in SLOTS.iter().filter(|s| wanted(s.screen)) {
        let t = Instant::now();
        let result = if slot.screen == RECURSIVE {
            recursive(&gpu, slot, &args)
        } else {
            let entry = registry::find(slot.part).map_err(anyhow::Error::msg)?;
            let mut effect = (entry.make)(Style::Smooth, Experiments::NONE);
            let frame = render(&gpu, effect.as_mut(), slot.tick);
            finish(slot, &frame, &credits, &args).map(|_| ())
        };
        match result {
            Ok(()) => eprintln!(
                "cred-{:02} {} {}: {:.1}s",
                slot.screen,
                slot.part,
                slot.tick,
                t.elapsed().as_secs_f32()
            ),
            Err(e) => {
                eprintln!("cred-{:02}: FAILED: {e:#}", slot.screen);
                failed.push(slot.screen);
            }
        }
    }
    eprintln!("total {:.1}s", started.elapsed().as_secs_f32());
    if !failed.is_empty() {
        bail!("failed: {failed:?}");
    }
    Ok(())
}

/// The recursive slot: CRED's screen at the slot's tick, its picture first the original's
/// own (no art), then each pass's still.
fn recursive(gpu: &Gpu, slot: &Slot, args: &Args) -> Result<()> {
    let credits = credscrl::cred::Credits::new()?;
    let mut own: ArtBytes = None;
    for pass in 0..RECURSION_PASSES {
        let mut art = credscrl::pass::bundled_art();
        art[slot.screen] = own.take();
        let mut effect = credscrl::Cred::with_art(Style::Smooth, art);
        let frame = render(gpu, &mut effect, slot.tick);
        let png = finish(slot, &frame, &credits, args)?;
        eprintln!(
            "cred-{:02}: pass {} of {RECURSION_PASSES}",
            slot.screen,
            pass + 1
        );
        own = Some(Cow::Owned(png));
    }
    Ok(())
}

/// Masks, reduces, checks and writes `slot`'s still from its `frame`; returns the PNG.
fn finish(
    slot: &Slot,
    frame: &Image,
    credits: &credscrl::cred::Credits,
    args: &Args,
) -> Result<Vec<u8>> {
    if let Some(dir) = &args.frames {
        let review = frame.reduce(1280, 960).png()?;
        std::fs::write(dir.join(format!("frame-{:02}.png", slot.screen)), review)?;
    }
    let still = cred_stills::still(slot, frame);
    let original = cred_stills::original_share(credits, slot.screen)?;
    let share = cred_stills::check_share(slot, &still, original)?;
    let png = still.png()?;
    let path = args.out.join(format!("cred-{:02}.png", slot.screen));
    std::fs::write(&path, &png).with_context(|| format!("write {}", path.display()))?;
    eprintln!(
        "cred-{:02}: {} bytes, {:.1}% transparent (original background {:.1}%)",
        slot.screen,
        png.len(),
        share * 100.0,
        original * 100.0
    );
    Ok(png)
}
