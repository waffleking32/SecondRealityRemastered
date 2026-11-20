//! The credit pictures as high-resolution stills of the remaster (review round 4, ruling R4-C1).
//!
//! `cargo run -p cred-stills --release` renders, for each [`table::SLOTS`] entry, its part at its
//! tick in the default smooth look, 4:3 at [`RENDER`] (twice the still across, 2.4 times down),
//! clamps it to the display range, reduces it by area in linear light to [`STILL`] (a picture
//! row is 1.2 units tall, so 2560 × 1920 maps onto 1280 × 800 and circles stay round on
//! screen), applies the slot's [`table::Mask`], and writes `assets/art/cred-NN.png`: 8-bit,
//! straight alpha (the art slot premultiplies on load), RGB when opaque. The recursive slot 20
//! is rendered last, [`RECURSION_PASSES`] times, each pass showing the previous one's still.
//!
//! The stills are snapshots: when a part's smooth look changes, run the tool again and commit
//! the files. On one adapter a re-run writes the same bytes; another adapter's float rounding
//! can move a value by a step here and there.

pub mod table;

use anyhow::{Context, ensure};
use srr_gpu::srgb;

pub use table::{Mask, SLOTS, Slot};

/// The size of each still: 8 × the 160 × 100 picture, the largest the art slot takes.
pub const STILL: (usize, usize) = (1280, 800);
/// The 4:3 render each still is reduced from.
pub const RENDER: (usize, usize) = (2560, 1920);
/// The 4:3 frame in units (a row of the picture is 1.2 of them).
pub const FRAME_UNITS: (f64, f64) = (320.0, 240.0);
/// Near-black for [`Mask::EdgeBlack`]: every channel at most this, as an 8-bit display value.
pub const NEAR_BLACK: f32 = 6.0;
/// How far a cut-out's transparent share may be from the original picture's background share.
pub const SHARE_TOLERANCE: f64 = 0.12;
/// [`Mask::Sky`]: how far (the largest channel's difference, 8-bit display units) a row's
/// sky may be from the row above's to be followed down.
pub const SKY_STEP: f32 = 6.0;
/// The passes of the recursive slot: its cut-out share settles by about the sixth (0, 8, 25,
/// 21, 23, 22 %).
pub const RECURSION_PASSES: usize = 6;

/// A linear RGBA image (premultiplied when it has alpha), row-major.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub w: usize,
    pub h: usize,
    pub px: Vec<[f32; 4]>,
}

impl Image {
    /// A rendered frame's `Rgba16Float` read-back (`w × h × 4` values), clamped to the display
    /// range as the tonemap does, alpha 1.
    pub fn from_frame(w: usize, h: usize, values: &[f32]) -> Image {
        assert_eq!(values.len(), w * h * 4);
        let px = values
            .as_chunks::<4>()
            .0
            .iter()
            .map(|v| [v[0], v[1], v[2]].map(|c| c.clamp(0.0, 1.0)))
            .map(|[r, g, b]| [r, g, b, 1.0])
            .collect();
        Image { w, h, px }
    }

    /// `self` times the coverage `mask` (one value a pixel): premultiplied.
    pub fn masked(&self, mask: &[f32]) -> Image {
        assert_eq!(mask.len(), self.px.len());
        let px = self
            .px
            .iter()
            .zip(mask)
            .map(|(p, &m)| p.map(|v| v * m))
            .collect();
        Image { px, ..*self }
    }

    /// The image reduced by area to `w × h`: each destination pixel the mean of the source
    /// area it covers, fractional pixels weighted by their share.
    pub fn reduce(&self, w: usize, h: usize) -> Image {
        let across = reduce_axis(&self.px, self.w, self.h, w, true);
        let px = reduce_axis(&across, w, self.h, h, false);
        Image { w, h, px }
    }

    /// The share of fully transparent coverage, `mean(1 - alpha)`.
    pub fn transparent_share(&self) -> f64 {
        self.px.iter().map(|p| 1.0 - f64::from(p[3])).sum::<f64>() / self.px.len() as f64
    }

    /// The 8-bit PNG: RGB when every pixel is opaque, else RGBA with straight alpha (colour
    /// divided by alpha; black where alpha is 0).
    pub fn png(&self) -> anyhow::Result<Vec<u8>> {
        let opaque = self.px.iter().all(|p| p[3] >= 1.0);
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut data = Vec::with_capacity(self.px.len() * 4);
        for p in &self.px {
            let a = p[3].clamp(0.0, 1.0);
            let a8 = byte(a);
            let colour = if a8 == 0 {
                [0; 3]
            } else {
                [p[0], p[1], p[2]].map(|c| byte(srgb::encode((c / a).clamp(0.0, 1.0))))
            };
            data.extend_from_slice(&colour);
            if !opaque {
                data.push(a8);
            }
        }
        let mut out = Vec::new();
        let mut enc = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
        enc.set_color(if opaque {
            png::ColorType::Rgb
        } else {
            png::ColorType::Rgba
        });
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = enc.write_header()?;
        writer.write_image_data(&data)?;
        writer.finish()?;
        Ok(out)
    }
}

/// One axis of [`Image::reduce`]: `src` (`sw × sh`) to `dn` pixels along x (`across`) or y.
fn reduce_axis(src: &[[f32; 4]], sw: usize, sh: usize, dn: usize, across: bool) -> Vec<[f32; 4]> {
    let sn = if across { sw } else { sh };
    assert!(dn <= sn && dn > 0, "a reduction, {sn} to {dn}");
    let ratio = sn as f64 / dn as f64;
    // Each destination pixel's taps: (source index, weight), the weights summing to 1.
    let taps: Vec<Vec<(usize, f32)>> = (0..dn)
        .map(|d| {
            let (lo, hi) = (d as f64 * ratio, (d + 1) as f64 * ratio);
            (lo.floor() as usize..(hi.ceil() as usize).min(sn))
                .map(|s| {
                    let w = (hi.min(s as f64 + 1.0) - lo.max(s as f64)) / ratio;
                    (s, w as f32)
                })
                .filter(|&(_, w)| w > 0.0)
                .collect()
        })
        .collect();
    let (w, h) = if across { (dn, sh) } else { (sw, dn) };
    let mut out = vec![[0.0f32; 4]; w * h];
    for y in 0..h {
        for x in 0..w {
            let (d, fixed) = if across { (x, y) } else { (y, x) };
            let mut sum = [0.0f32; 4];
            for &(s, wt) in &taps[d] {
                let p = if across {
                    src[fixed * sw + s]
                } else {
                    src[s * sw + fixed]
                };
                (0..4).for_each(|c| sum[c] += wt * p[c]);
            }
            out[y * w + x] = sum;
        }
    }
    out
}

/// `v` (row-major, `w × h`) blurred by three passes of a box of radius `r` across and down:
/// close to a Gaussian of σ ≈ r, by prefix sums, clamped at the edges.
fn soft_blur(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let pass = |src: &[f32], across: bool| -> Vec<f32> {
        let (n, lines) = if across { (w, h) } else { (h, w) };
        let mut out = vec![0.0f32; w * h];
        let mut sum = vec![0.0f64; n + 1];
        for line in 0..lines {
            let at = |k: usize| if across { line * w + k } else { k * w + line };
            for k in 0..n {
                sum[k + 1] = sum[k] + f64::from(src[at(k)]);
            }
            for k in 0..n {
                let (lo, hi) = (k.saturating_sub(r), (k + r + 1).min(n));
                out[at(k)] = ((sum[hi] - sum[lo]) / (hi - lo) as f64) as f32;
            }
        }
        out
    };
    let mut out = v.to_vec();
    for _ in 0..3 {
        out = pass(&pass(&out, true), false);
    }
    out
}

/// The density of artwork, blurred, at which [`edge_black`]'s soft closing starts and ends.
const DENSITY: (f32, f32) = (0.02, 0.045);

/// [`Mask::EdgeBlack`]'s coverage at the frame's own size: 0 on the near-black pixels
/// 4-connected to the frame's edge, 1 elsewhere. With `close` > 0 it is also, softly, the
/// share of artwork around a pixel (blurred over about `close` pixels, from
/// [`DENSITY`]`.0` to `.1`): where dots are dense, as in a dot tunnel, the black between them
/// stays opaque as the 160 × 100 original's did, fading out to sparse dots, which keep no
/// halo to speak of.
pub fn edge_black(frame: &Image, close: usize) -> Vec<f32> {
    let (w, h) = (frame.w, frame.h);
    let limit = NEAR_BLACK / 255.0;
    let art: Vec<bool> = frame
        .px
        .iter()
        .map(|p| p[..3].iter().any(|&c| srgb::encode(c) > limit))
        .collect();
    let dark = |i: usize| !art[i];
    let mut mask = vec![1.0f32; w * h];
    let mut stack: Vec<usize> = (0..w * h)
        .filter(|&i| {
            let (x, y) = (i % w, i / w);
            (x == 0 || x == w - 1 || y == 0 || y == h - 1) && dark(i)
        })
        .collect();
    while let Some(i) = stack.pop() {
        if mask[i] == 0.0 {
            continue;
        }
        mask[i] = 0.0;
        let (x, y) = (i % w, i / w);
        let next = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ];
        stack.extend(
            next.into_iter()
                .flatten()
                .filter(|&j| mask[j] != 0.0 && dark(j)),
        );
    }
    if close > 0 {
        let density: Vec<f32> = art.iter().map(|&a| f32::from(u8::from(a))).collect();
        let soft = soft_blur(&density, w, h, close);
        for (m, d) in mask.iter_mut().zip(soft) {
            let t = ((d - DENSITY.0) / (DENSITY.1 - DENSITY.0)).clamp(0.0, 1.0);
            *m = m.max(t * t * (3.0 - 2.0 * t));
        }
    }
    mask
}

/// [`Mask::Glow`]'s coverage: a smoothstep of each pixel's brightest channel (display value,
/// 8-bit units) from `lo` to `hi`.
pub fn glow(frame: &Image, lo: f32, hi: f32) -> Vec<f32> {
    frame
        .px
        .iter()
        .map(|p| {
            let v = 255.0 * srgb::encode(p[0].max(p[1]).max(p[2]));
            smoothstep(lo, hi, v)
        })
        .collect()
}

fn smoothstep(lo: f32, hi: f32, v: f32) -> f32 {
    let t = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// [`Mask::Sky`]: the frame with its sky cut out, premultiplied. Each row's sky colour is
/// followed down from the top row (all sky): the mean of the row's pixels within [`SKY_STEP`]
/// of the row above's sky, or that sky again where the row has none. A pixel's difference from
/// its row's sky is the sum of its channels' (display values, 8-bit units). Down each column
/// from the top, alpha is a smoothstep of the difference from `lo` to `hi` that never falls
/// (artwork seen against a sky, a landscape's, has only sky above it), with the sky's share
/// taken out of the colour, so an edge pixel half sky keeps only its artwork. Below the first
/// artwork in a column everything stays opaque: a dark crest, or a streak or pool of sky colour
/// within the artwork, too.
pub fn sky(frame: &Image, lo: f32, hi: f32) -> Image {
    let (w, h) = (frame.w, frame.h);
    let display = |p: &[f32; 4]| [p[0], p[1], p[2]].map(|c| 255.0 * srgb::encode(c));
    let shown: Vec<[f32; 3]> = frame.px.iter().map(display).collect();
    // Each row's sky, display and linear.
    let mut row_sky: Vec<[f32; 3]> = Vec::with_capacity(h);
    let mut above = {
        let mut row: Vec<[f32; 3]> = shown[..w].to_vec();
        std::array::from_fn(|c| {
            row.sort_by(|a, b| a[c].total_cmp(&b[c]));
            row[w / 2][c]
        })
    };
    for y in 0..h {
        let near: Vec<&[f32; 3]> = shown[y * w..(y + 1) * w]
            .iter()
            .filter(|p| (0..3).all(|c| (p[c] - above[c]).abs() <= SKY_STEP))
            .collect();
        if !near.is_empty() {
            above =
                std::array::from_fn(|c| near.iter().map(|p| p[c]).sum::<f32>() / near.len() as f32);
        }
        row_sky.push(above);
    }
    let diff: Vec<f32> = shown
        .iter()
        .enumerate()
        .map(|(i, p)| (0..3).map(|c| (p[c] - row_sky[i / w][c]).abs()).sum())
        .collect();
    // Down each column from the top, alpha is the smoothstep of the difference and never
    // falls: below artwork nothing is sky.
    let mut alpha = vec![0.0f32; w * h];
    for x in 0..w {
        let mut a = 0.0f32;
        for y in 0..h {
            let i = y * w + x;
            a = a.max(smoothstep(lo, hi, diff[i]));
            alpha[i] = a;
        }
    }
    let px = frame
        .px
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let a = alpha[i];
            if a >= 1.0 {
                return *p;
            }
            let s = row_sky[i / w].map(|v| srgb::decode(v / 255.0));
            let [r, g, b] = std::array::from_fn(|c| (p[c] - (1.0 - a) * s[c]).max(0.0));
            [r, g, b, a]
        })
        .collect();
    Image { w, h, px }
}

/// [`Mask::Rect`]'s coverage of each pixel of a `w × h` frame: the share of its area (in the
/// 4:3 frame's units) inside the rectangle.
pub fn rect(w: usize, h: usize, x0: f64, x1: f64, y0: f64, y1: f64) -> Vec<f32> {
    let (ux, uy) = (FRAME_UNITS.0 / w as f64, FRAME_UNITS.1 / h as f64);
    let cover = |i: usize, unit: f64, lo: f64, hi: f64| {
        let (a, b) = (i as f64 * unit, (i + 1) as f64 * unit);
        ((b.min(hi) - a.max(lo)) / unit).clamp(0.0, 1.0)
    };
    (0..w * h)
        .map(|i| (cover(i % w, ux, x0, x1) * cover(i / w, uy, y0, y1)) as f32)
        .collect()
}

/// The still of `slot` from its rendered 4:3 `frame` ([`RENDER`]): masked, reduced to [`STILL`].
pub fn still(slot: &Slot, frame: &Image) -> Image {
    let mask = match slot.mask {
        Mask::Opaque => None,
        Mask::EdgeBlack { close } => Some(edge_black(frame, close)),
        Mask::Rect { x0, x1, y0, y1 } => Some(rect(frame.w, frame.h, x0, x1, y0, y1)),
        Mask::Glow { lo, hi } => Some(glow(frame, lo, hi)),
        Mask::Sky { .. } => None,
    };
    let masked = match (&mask, slot.mask) {
        (Some(m), _) => frame.masked(m),
        (None, Mask::Sky { lo, hi }) => sky(frame, lo, hi),
        (None, _) => frame.clone(),
    };
    masked.reduce(STILL.0, STILL.1)
}

/// Checks a cut-out's transparent share against `original` (the original picture's
/// edge-connected black share) within [`SHARE_TOLERANCE`]. The recursive slot is exempt: it
/// shows the remaster's own credits screen, whose composition is not the original's.
pub fn check_share(slot: &Slot, still: &Image, original: f64) -> anyhow::Result<f64> {
    let share = still.transparent_share();
    // The recursive slot's composition is the remaster's own screen, not the original's.
    if matches!(slot.mask, Mask::EdgeBlack { .. }) && slot.screen != table::RECURSIVE {
        ensure!(
            (share - original).abs() <= SHARE_TOLERANCE,
            "cred-{:02}: {:.0}% transparent, the original's background is {:.0}%",
            slot.screen,
            share * 100.0,
            original * 100.0
        );
    }
    Ok(share)
}

/// The original picture's share of background (its black connected to its edge).
pub fn original_share(credits: &credscrl::cred::Credits, screen: usize) -> anyhow::Result<f64> {
    let s = credits.screens.get(screen).context("no such screen")?;
    let bg = credscrl::backdrop::background(s);
    Ok(bg.iter().filter(|&&b| b).count() as f64 / bg.len() as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(w: usize, h: usize, v: f32) -> Image {
        Image {
            w,
            h,
            px: vec![[v, v, v, 1.0]; w * h],
        }
    }

    #[test]
    fn the_reduction_keeps_area_means() {
        // A constant stays constant at the fractional 2.4:1.
        let r = flat(10, 12, 0.3).reduce(5, 5);
        assert!(
            r.px.iter()
                .all(|p| (p[0] - 0.3).abs() < 1e-6 && (p[3] - 1.0).abs() < 1e-6)
        );
        // A column ramp: each output pixel is the mean of what it covers; the total is kept.
        let mut img = flat(12, 1, 0.0);
        for (i, p) in img.px.iter_mut().enumerate() {
            p[0] = i as f32;
        }
        let r = img.reduce(5, 1);
        // Destination 0 covers sources [0, 2.4): (0 + 1 + 0.4·2) / 2.4.
        assert!((r.px[0][0] - (1.0 + 0.8) / 2.4).abs() < 1e-5);
        let total: f32 = r.px.iter().map(|p| p[0] * 2.4).sum();
        assert!((total - 66.0).abs() < 1e-3);
    }

    #[test]
    fn edge_black_cuts_only_the_black_that_touches_the_edge() {
        // 6 × 5 black with a white ring enclosing a black centre.
        let mut img = flat(6, 5, 0.0);
        for (x, y) in [
            (1, 1),
            (2, 1),
            (3, 1),
            (1, 2),
            (3, 2),
            (1, 3),
            (2, 3),
            (3, 3),
        ] {
            img.px[y * 6 + x] = [1.0, 1.0, 1.0, 1.0];
        }
        let m = edge_black(&img, 0);
        assert_eq!(m[2 * 6 + 2], 1.0, "the enclosed black stays");
        assert_eq!(m[0], 0.0);
        assert_eq!(m[2 * 6 + 5], 0.0);
        assert_eq!(m.iter().filter(|&&v| v == 1.0).count(), 9);
    }

    #[test]
    fn the_soft_closing_keeps_dense_black() {
        // A 60 × 60 black frame: dots every 3 pixels in its left half, one dot at the right.
        let mut img = flat(60, 60, 0.0);
        for y in (0..60).step_by(3) {
            for x in (0..30).step_by(3) {
                img.px[y * 60 + x] = [1.0; 4];
            }
        }
        img.px[30 * 60 + 50] = [1.0; 4];
        let open = edge_black(&img, 0);
        assert_eq!(open[10 * 60 + 13], 0.0, "between dots, cut without closing");
        let closed = edge_black(&img, 4);
        assert_eq!(closed[30 * 60 + 13], 1.0, "between dense dots, kept");
        assert_eq!(closed[30 * 60 + 50], 1.0, "a dot is kept");
        assert!(closed[30 * 60 + 52] < 0.1, "a lone dot keeps no halo");
        assert_eq!(closed[30 * 60 + 58], 0.0);
    }

    #[test]
    fn glow_fades_with_brightness() {
        let mut img = flat(3, 1, 0.0);
        img.px[1] = [srgb::decode(13.0 / 255.0); 4];
        img.px[2] = [1.0; 4];
        let m = glow(&img, 2.0, 24.0);
        assert_eq!(m[0], 0.0);
        assert!((m[1] - 0.5).abs() < 0.01, "{}", m[1]);
        assert_eq!(m[2], 1.0);
    }

    /// A 40 × 30 frame: a sky darkening upward to a band brighter than the old glow's
    /// opaque end (blue 40/255) at the horizon, a bright field below a slanted ridge, a dark
    /// purple crest on the field touching the sky, and a sky-coloured pool inside the field.
    fn sky_scene() -> Image {
        let lin = |c: [f32; 3]| c.map(|v| srgb::decode(v / 255.0));
        let mut img = flat(40, 30, 0.0);
        for y in 0..30 {
            for x in 0..40 {
                let sky = [0.2 * y as f32, 0.3 * y as f32, (2.5 * y as f32).min(40.0)];
                let ridge = 18 + x / 8;
                let c = if y < ridge {
                    sky
                } else if (x, y) == (20, 26) {
                    [0.2 * 26.0, 0.3 * 26.0, 40.0]
                } else if x < 8 && y < ridge + 2 {
                    [9.0, 0.0, 18.0]
                } else {
                    [0.0, 90.0, 200.0]
                };
                let [r, g, b] = lin(c);
                img.px[y * 40 + x] = [r, g, b, 1.0];
            }
        }
        img
    }

    #[test]
    fn the_sky_is_cut_to_the_horizon() {
        let img = sky_scene();
        let out = sky(&img, 3.0, 24.0);
        let a = |x: usize, y: usize| out.px[y * 40 + x][3];
        // All the sky is transparent, its bright band at the horizon too.
        for y in 0..18 {
            for x in 0..40 {
                assert_eq!(a(x, y), 0.0, "sky at {x} {y}");
            }
        }
        assert_eq!(a(39, 21), 0.0, "the horizon band");
        // The field, the dark crest and the enclosed sky-coloured pool stay.
        assert_eq!(a(30, 29), 1.0);
        assert!(a(3, 19) > 0.95, "the crest: {}", a(3, 19));
        assert_eq!(a(20, 26), 1.0, "the pool is not the sky");
        // Opaque pixels keep their colour.
        assert_eq!(out.px[29 * 40 + 30], img.px[29 * 40 + 30]);
    }

    /// A streak of sky colour inside the dark crest, reaching its top edge through a pixel
    /// half sky: no hole through the artwork, alpha never falls going down a column.
    #[test]
    fn the_sky_leaks_into_no_artwork() {
        let mut img = sky_scene();
        let (s, c) = (img.px[17 * 40 + 4], img.px[18 * 40 + 3]);
        img.px[18 * 40 + 4] = std::array::from_fn(|k| 0.5 * s[k] + 0.5 * c[k]);
        img.px[19 * 40 + 4] = img.px[19 * 40 + 20];
        let out = sky(&img, 3.0, 24.0);
        let (edge, below) = (out.px[18 * 40 + 4][3], out.px[19 * 40 + 4][3]);
        assert!(edge > 0.3 && below >= edge, "edge {edge}, below {below}");
        for x in 0..40 {
            let mut last = 0.0;
            for y in 0..30 {
                let a = out.px[y * 40 + x][3];
                assert!(a >= last, "{x} {y}: {a} < {last}");
                last = a;
            }
        }
    }

    #[test]
    fn the_sky_is_unmixed_from_its_edge() {
        // A pixel half sky, half field: its alpha partial, the sky's share taken out.
        let mut img = sky_scene();
        let (s, f) = (img.px[17 * 40], img.px[29 * 40 + 30]);
        let mixed: [f32; 4] = std::array::from_fn(|c| 0.5 * s[c] + 0.5 * f[c]);
        img.px[17 * 40] = mixed;
        let out = sky(&img, 3.0, 24.0);
        let p = out.px[17 * 40];
        assert!(p[3] > 0.4, "{p:?}");
        for c in 0..3 {
            let want = (mixed[c] - (1.0 - p[3]) * s[c]).max(0.0);
            assert!((p[c] - want).abs() < 1e-6, "{c}: {p:?}");
        }
    }

    #[test]
    fn a_rect_covers_by_area() {
        // 4 pixels across 320 units: 80 units a pixel; [40, 200) covers ½, 1, ½, 0.
        let m = rect(4, 1, 40.0, 200.0, 0.0, 240.0);
        assert_eq!(m, vec![0.5, 1.0, 0.5, 0.0]);
    }

    #[test]
    fn the_png_is_straight_alpha_and_rgb_when_opaque() {
        let opaque = flat(16, 10, 0.5).png().unwrap();
        let mut dec = png::Decoder::new(std::io::Cursor::new(&opaque))
            .read_info()
            .unwrap();
        assert_eq!(dec.info().color_type, png::ColorType::Rgb);
        let mut buf = vec![0; dec.output_buffer_size().unwrap()];
        dec.next_frame(&mut buf).unwrap();
        assert_eq!(buf[0], 188, "linear 0.5 encodes to 188");
        let half = flat(16, 8, 0.5).masked(&[0.5; 128]).png().unwrap();
        let art = srr_picture::validate_art(&half, (2, 1), true, &[8]).unwrap();
        assert!((art.texels[0][3] - 0.5).abs() < 0.003);
        assert!(
            (art.texels[0][0] - 0.25).abs() < 0.003,
            "premultiplied on load"
        );
        assert_eq!(flat(16, 10, 0.5).png().unwrap(), opaque, "deterministic");
    }
}
