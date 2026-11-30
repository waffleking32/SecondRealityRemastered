//! Golden-image comparison against PNGs in the workspace's `tests/golden/`.
//!
//! `SRR_BLESS=1` (re)writes the golden. Otherwise a frame passes when at most 0.5% of its pixels
//! differ by more than 3/255 in any channel. Also the small helpers the effects' tests share.

use std::fs::File;
use std::path::{Path, PathBuf};

use srr_core::{Effect, Framing, Style, Time};

use crate::{Gpu, SAMPLES, render_to_rgba_samples, srgb};

/// Channel difference above which a pixel counts as different.
pub const CHANNEL_TOLERANCE: u8 = 3;
/// Allowed share of differing pixels, in thousandths (5 = 0.5%).
pub const PIXEL_SHARE_PER_MILLE: usize = 5;

/// The frame sizes the effects' tests render: one landscape and one portrait 16:9 frame.
pub const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

/// The workspace's `tests/golden/`, fixed at compile time so it does not depend on the cwd.
pub fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

/// Checks `rgba` (tightly packed, `w * h * 4` bytes) against `tests/golden/<name>.png`.
///
/// Panics with the share of differing pixels on a mismatch, writing the actual frame to the
/// system temp directory for inspection.
pub fn check(name: &str, w: u32, h: u32, rgba: &[u8]) {
    let bless = std::env::var("SRR_BLESS").as_deref() == Ok("1");
    check_in(&golden_dir(), name, w, h, rgba, bless);
}

/// [`check`] against an explicit directory, with blessing decided by the caller.
pub fn check_in(dir: &Path, name: &str, w: u32, h: u32, rgba: &[u8], bless: bool) {
    assert_eq!(
        rgba.len(),
        (w * h * 4) as usize,
        "{name}: buffer is not {w}x{h} RGBA8"
    );
    let path = dir.join(format!("{name}.png"));
    if bless {
        std::fs::create_dir_all(dir).expect("create golden dir");
        crate::image::write_png(&path, w, h, rgba).expect("write png");
        eprintln!("blessed {}", path.display());
        return;
    }
    let Some((gw, gh, golden)) = read_png(&path) else {
        panic!(
            "{name}: no golden at {} (run with SRR_BLESS=1 to create it)",
            path.display()
        );
    };
    assert_eq!(
        (gw, gh),
        (w, h),
        "{name}: golden is {gw}x{gh}, frame is {w}x{h}"
    );
    let differing = differing_pixels(&golden, rgba);
    let total = (w * h) as usize;
    if differing * 1000 > total * PIXEL_SHARE_PER_MILLE {
        let actual = std::env::temp_dir().join(format!("srr-{name}.actual.png"));
        crate::image::write_png(&actual, w, h, rgba).expect("write png");
        panic!(
            "{name}: {:.3}% of pixels differ by more than {CHANNEL_TOLERANCE}/255 \
             ({differing} of {total}; limit {}%); actual written to {}",
            differing as f64 * 100.0 / total as f64,
            PIXEL_SHARE_PER_MILLE as f64 / 10.0,
            actual.display()
        );
    }
}

/// Pixels where any channel differs by more than [`CHANNEL_TOLERANCE`].
pub fn differing_pixels(a: &[u8], b: &[u8]) -> usize {
    differing_by(a, b, CHANNEL_TOLERANCE)
}

/// Pixels where any channel (alpha included) differs by more than `step`.
pub fn differing_by(a: &[u8], b: &[u8], step: u8) -> usize {
    assert_eq!(a.len(), b.len());
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .filter(|(p, q)| p.iter().zip(*q).any(|(x, y)| x.abs_diff(*y) > step))
        .count()
}

/// The share of the pixels `keep` keeps (by pixel index) whose channels differ by more than `tol`
/// in any channel, and the largest channel difference among them.
pub fn differ(a: &[u8], b: &[u8], tol: u8, keep: impl Fn(usize) -> bool) -> (f64, u8) {
    assert_eq!(a.len(), b.len());
    let (mut off, mut kept, mut worst) = (0usize, 0usize, 0u8);
    for (i, (p, q)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        if !keep(i) {
            continue;
        }
        let d = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap();
        worst = worst.max(d);
        off += usize::from(d > tol);
        kept += 1;
    }
    (off as f64 / kept.max(1) as f64, worst)
}

/// The SHA-256 of `bytes` as lower-case hex: how the tests pin a frame to the port's hashes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `effect` at `ticks`, prepared for and rendered into a `w`×`h` target with the player's sample
/// count, read back as RGBA8.
pub fn render_effect(
    gpu: &Gpu,
    effect: &mut dyn Effect<Gpu>,
    ticks: f64,
    w: u32,
    h: u32,
) -> Vec<u8> {
    render_effect_at(gpu, effect, Time::from_ticks(ticks), w, h)
}

/// [`render_effect`] at a [`Time`], as the exporter renders a frame time.
pub fn render_effect_at(
    gpu: &Gpu,
    effect: &mut dyn Effect<Gpu>,
    t: Time,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let frame = Framing::new(w, h);
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &t, &frame)
    })
}

/// In both styles and both [`SHAPES`]: the effect `make` builds, rendered fresh at tick `at`, is
/// not [flat](is_flat) and equals one that first rendered each tick of `before`, so no history
/// (uniforms, buffers, cached targets) carries from frame to frame.
pub fn assert_pure_function_of_time<E: Effect<Gpu>>(
    gpu: &Gpu,
    make: impl Fn(Style) -> E,
    at: f64,
    before: &[f64],
) {
    for style in Style::ALL {
        for (w, h) in SHAPES {
            let mut fresh = make(style);
            let direct = render_effect(gpu, &mut fresh, at, w, h);
            let mut used = make(style);
            for &tick in before {
                render_effect(gpu, &mut used, tick, w, h);
            }
            let after = render_effect(gpu, &mut used, at, w, h);
            let name = fresh.name();
            assert!(
                !is_flat(&direct),
                "{name} {style} {w}x{h} tick {at}: a flat frame"
            );
            assert!(
                direct == after,
                "{name} {style} {w}x{h} tick {at}: frames differ"
            );
        }
    }
}

/// In both styles and both [`SHAPES`]: the frame the effect `make` builds renders at tick `last`
/// is the one it renders at every tick of `later` (past the part's end), and passes `check_last`.
pub fn assert_end_holds<E: Effect<Gpu>>(
    gpu: &Gpu,
    make: impl Fn(Style) -> E,
    last: f64,
    later: &[f64],
    check_last: impl Fn(Style, u32, u32, &[u8]),
) {
    for style in Style::ALL {
        for (w, h) in SHAPES {
            let mut effect = make(style);
            let frame = render_effect(gpu, &mut effect, last, w, h);
            check_last(style, w, h, &frame);
            for &tick in later {
                let held = render_effect(gpu, &mut effect, tick, w, h);
                let name = effect.name();
                assert!(
                    held == frame,
                    "{name} {style} {w}x{h}: tick {tick} differs from {last}"
                );
            }
        }
    }
}

/// Whether every pixel of an RGBA frame has the first pixel's colour (alpha is not looked at).
pub fn is_flat(rgba: &[u8]) -> bool {
    rgba.chunks(4).all(|p| p[..3] == rgba[..3])
}

/// The Rec. 709 luminance of an RGBA8 pixel in linear light.
pub fn linear_luminance(p: &[u8]) -> f64 {
    let lin = |c: u8| f64::from(srgb::decode(f32::from(c) / 255.0));
    0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2])
}

/// Whether an RGBA pixel's colour is black (alpha is not looked at).
pub fn is_black(p: &[u8]) -> bool {
    p[..3] == [0, 0, 0]
}

/// The colour of pixel `(x, y)` of a `w`-wide RGBA frame.
pub fn pixel(rgba: &[u8], w: u32, x: usize, y: usize) -> [u8; 3] {
    let at = (y * w as usize + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

/// The longest run of whole rows, and of whole columns, of a `w`×`h` RGBA frame whose every
/// channel is below 4/255: how the smooth parts' tests find a dark bar.
pub fn dark_bands(rgba: &[u8], w: u32, h: u32) -> (usize, usize) {
    let (w, h) = (w as usize, h as usize);
    let dark = |x: usize, y: usize| rgba[(y * w + x) * 4..][..3].iter().all(|&c| c < 4);
    let longest = |n: usize, line_is_dark: &dyn Fn(usize) -> bool| {
        let (mut best, mut run) = (0, 0);
        for i in 0..n {
            run = if line_is_dark(i) { run + 1 } else { 0 };
            best = best.max(run);
        }
        best
    };
    (
        longest(h, &|y| (0..w).all(|x| dark(x, y))),
        longest(w, &|x| (0..h).all(|y| dark(x, y))),
    )
}

/// `rgba` (`w`×`h`) averaged over `kx`×`ky` blocks.
pub fn reduce(rgba: &[u8], w: u32, h: u32, kx: u32, ky: u32) -> Vec<u8> {
    let (rw, rh) = (w / kx, h / ky);
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    for y in 0..rh {
        for x in 0..rw {
            let mut sum = [0u32; 4];
            for dy in 0..ky {
                for dx in 0..kx {
                    let at = (((y * ky + dy) * w + x * kx + dx) * 4) as usize;
                    for (c, v) in sum.iter_mut().enumerate() {
                        *v += u32::from(rgba[at + c]);
                    }
                }
            }
            out.extend(sum.map(|v| (v as f32 / (kx * ky) as f32).round() as u8));
        }
    }
    out
}

/// The display byte (0–255, as a float) a 6-bit DAC value shows as after the linear target and
/// the tonemap's sRGB encode.
pub fn display6(v: f32) -> f32 {
    (255.0 * srgb::encode(srgb::decode(v / 63.0))).round()
}

/// A 6-bit DAC entry as the display bytes the readback gives ([`display6`] per channel).
pub fn display8(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| display6(f32::from(v)) as u8)
}

/// Each display byte's nearest 6-bit value, the inverse of [`display6`]: for reading an index
/// palette back.
pub fn nearest6() -> [u8; 256] {
    std::array::from_fn(|byte| {
        (0..64u8)
            .min_by_key(|&v| (display6(f32::from(v)) as u8).abs_diff(byte as u8))
            .unwrap()
    })
}

/// Asserts that each channel of `got` is within 1 of the display byte of the 6-bit `want`.
pub fn assert_colour(got: [u8; 3], want: [u8; 3], what: &str) {
    for c in 0..3 {
        let w = display6(f32::from(want[c]));
        assert!(
            (f32::from(got[c]) - w).abs() <= 1.0,
            "{what}: {got:?}, want 6-bit {want:?} ({w} in channel {c})"
        );
    }
}

fn read_png(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let file = File::open(path).ok()?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = dec.read_info().expect("png info");
    let mut buf = vec![0; reader.output_buffer_size().expect("png size")];
    let info = reader.next_frame(&mut buf).expect("png frame");
    assert_eq!(
        info.color_type,
        png::ColorType::Rgba,
        "{}: not RGBA",
        path.display()
    );
    assert_eq!(
        info.bit_depth,
        png::BitDepth::Eight,
        "{}: not 8-bit",
        path.display()
    );
    buf.truncate(info.buffer_size());
    Some((info.width, info.height, buf))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("srr-golden-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn the_golden_dir_is_the_workspace_tests_golden() {
        let d = golden_dir().canonicalize().expect("tests/golden exists");
        assert!(d.ends_with("tests/golden"));
        assert!(
            d.parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("Cargo.lock")
                .exists()
        );
    }

    #[test]
    fn differ_counts_only_the_kept_pixels() {
        let a = [0u8; 12];
        let b = [5, 0, 0, 255, 0, 2, 0, 255, 0, 0, 9, 255];
        assert_eq!(differ(&a, &b, 3, |_| true), (2.0 / 3.0, 9));
        assert_eq!(differ(&a, &b, 3, |i| i < 2), (0.5, 5));
    }

    #[test]
    fn small_differences_are_tolerated() {
        let a = [10, 20, 30, 255, 0, 0, 0, 0];
        assert_eq!(differing_pixels(&a, &[13, 17, 30, 255, 0, 0, 0, 0]), 0);
        assert_eq!(differing_pixels(&a, &[14, 20, 30, 255, 0, 0, 0, 4]), 2);
    }

    #[test]
    fn bless_then_check_round_trips_and_tolerates_half_a_percent() {
        let dir = scratch("roundtrip");
        let (w, h) = (20, 10); // 200 pixels: one may differ, two may not
        let img: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
        check_in(&dir, "img", w, h, &img, true);
        check_in(&dir, "img", w, h, &img, false);
        let mut one = img.clone();
        one[0] ^= 0x80;
        check_in(&dir, "img", w, h, &one, false);
        let mut two = one.clone();
        two[4] ^= 0x80;
        let err = std::panic::catch_unwind(|| check_in(&dir, "img", w, h, &two, false))
            .expect_err("two of 200 pixels is over 0.5%");
        let msg = err.downcast_ref::<String>().unwrap();
        assert!(msg.contains("1.000% of pixels"), "{msg}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_golden_says_how_to_bless() {
        let dir = scratch("missing");
        let err = std::panic::catch_unwind(|| check_in(&dir, "nope", 1, 1, &[0; 4], false))
            .expect_err("missing golden");
        assert!(
            err.downcast_ref::<String>()
                .unwrap()
                .contains("SRR_BLESS=1")
        );
    }
}
