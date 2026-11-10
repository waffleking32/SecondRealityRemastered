//! Dumps before/after images of the nine pictures at 4x for the tuning review.
//!
//! `cargo run -p picture-review --release -- OUT_DIR` writes `src`, `before`, `after`, `edge`,
//! `pairs` and `crops` folders under `OUT_DIR`.

mod image;
mod sources;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use image::Rgb;
use sources::Source;
use srr_gpu::{Gpu, read_f16, srgb};
use srr_picture::{Enhanced, Enhancer, Input, MaskRule, Tuning};

const SCALE: u32 = 4;

/// `(picture, label, x, y, w, h)` in 4x pixels.
const CROPS: [(&str, &str, usize, usize, usize, usize); 9] = [
    ("beglogo", "title", 0, 0, 1280, 560),
    ("beglogo", "shade", 200, 640, 640, 640),
    ("troll", "face", 320, 320, 640, 640),
    ("lens", "cheek", 480, 240, 640, 480),
    ("hoi", "trees", 960, 0, 640, 600),
    ("cred-01", "full", 0, 0, 640, 400),
    ("jplogo", "cube", 280, 400, 736, 640),
    ("hillback", "leaves", 0, 0, 640, 640),
    ("pam-20", "full", 0, 0, 1280, 800),
];

fn main() {
    if let Err(e) = run() {
        eprintln!("picture-review: {e:#}");
        std::process::exit(1);
    }
}

/// A requested crop of the 4x images, zoomed by `zoom`.
struct Crop {
    name: String,
    rect: [usize; 4],
    zoom: usize,
}

struct Args {
    out: PathBuf,
    tuning: Tuning,
    crops: Vec<Crop>,
}

const USAGE: &str = "usage: picture-review [--tuning T_LO,T_HI,SIGMA_C,SIGMA_S[,N_BAND,N_TEXTURE[,N_RADIUS]]] \
[--crop NAME:X,Y,W,H:ZOOM]... OUT_DIR";

fn numbers<T: std::str::FromStr>(s: &str, n: usize) -> Result<Vec<T>> {
    let v: Vec<T> = s
        .split(',')
        .map(|v| v.trim().parse().ok())
        .collect::<Option<_>>()
        .context(USAGE)?;
    anyhow::ensure!(v.len() == n, "{USAGE}");
    Ok(v)
}

fn parse_args() -> Result<Args> {
    let mut args = std::env::args().skip(1);
    let (mut out, mut tuning, mut crops) = (None, Tuning::default(), Vec::new());
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tuning" => {
                let text = args.next().context(USAGE)?;
                let n = text.split(',').count();
                anyhow::ensure!(matches!(n, 4 | 6 | 7), "{USAGE}");
                let v: Vec<f32> = numbers(&text, n)?;
                tuning = Tuning {
                    t_lo: v[0],
                    t_hi: v[1],
                    sigma_c: v[2],
                    sigma_s: v[3],
                    n_band: v.get(4).copied().unwrap_or(tuning.n_band),
                    n_texture: v.get(5).copied().unwrap_or(tuning.n_texture),
                    n_radius: v.get(6).map_or(tuning.n_radius, |&r| r as i32),
                    ..tuning
                };
            }
            "--crop" => {
                let spec = args.next().context(USAGE)?;
                let parts: Vec<&str> = spec.split(':').collect();
                anyhow::ensure!(parts.len() == 3, "{USAGE}");
                let r: Vec<usize> = numbers(parts[1], 4)?;
                let zoom: Vec<usize> = numbers(parts[2], 1)?;
                anyhow::ensure!(zoom[0] >= 1, "zoom must be at least 1");
                crops.push(Crop {
                    name: parts[0].to_string(),
                    rect: [r[0], r[1], r[2], r[3]],
                    zoom: zoom[0],
                });
            }
            _ if out.is_none() => out = Some(PathBuf::from(a)),
            _ => bail!("{USAGE}"),
        }
    }
    Ok(Args {
        out: out.context(USAGE)?,
        tuning,
        crops,
    })
}

fn run() -> Result<()> {
    let Args { out, tuning, crops } = parse_args()?;
    let t = &tuning;
    eprintln!(
        "tuning: T_LO={} T_HI={} SIGMA_C={} SIGMA_S={} LV2={} N_BAND={} N_TEXTURE={} N_RADIUS={}",
        t.t_lo, t.t_hi, t.sigma_c, t.sigma_s, t.lv2_coefficient, t.n_band, t.n_texture, t.n_radius
    );
    for dir in ["src", "before", "after", "edge", "pairs", "crops"] {
        std::fs::create_dir_all(out.join(dir))?;
    }
    let gpu = Gpu::headless().context("no GPU adapter")?;
    let enhancer = Enhancer::with_tuning(&gpu, &tuning);
    let started = std::time::Instant::now();
    let mut failed = Vec::new();
    for source in sources::all()? {
        if !crops.is_empty() && !crops.iter().any(|c| c.name == source.name) {
            continue;
        }
        let t = std::time::Instant::now();
        match dump(&gpu, &enhancer, &source, &out, &crops) {
            Ok(()) => eprintln!("{}: ok ({:.1}s)", source.name, t.elapsed().as_secs_f32()),
            Err(e) => {
                eprintln!("{}: FAILED: {e:#}", source.name);
                failed.push(source.name);
            }
        }
    }
    eprintln!("total {:.1}s", started.elapsed().as_secs_f32());
    if !failed.is_empty() {
        bail!("failed: {}", failed.join(", "));
    }
    Ok(())
}

fn dump(gpu: &Gpu, enhancer: &Enhancer, s: &Source, out: &Path, crops: &[Crop]) -> Result<()> {
    let (w, h) = (s.size.0 as usize, s.size.1 as usize);
    let file = |dir: &str| out.join(dir).join(format!("{}.png", s.name));

    // 1x source in palette colours.
    let colour = |i: u8| s.palette.0[usize::from(i)];
    let to8 = |v: f32| (v / 63.0 * 255.0).round() as u8;
    let src = Rgb {
        w,
        h,
        data: s
            .index
            .iter()
            .flat_map(|&i| colour(i)[..3].iter().map(|&v| to8(v)).collect::<Vec<_>>())
            .collect(),
    };
    src.write(&file("src"))?;

    // CPU reference: Catmull-Rom in linear light, premultiplied by the mask when cutting out.
    let linear: Vec<[f32; 4]> = s
        .index
        .iter()
        .enumerate()
        .map(|(n, &i)| {
            let c = colour(i);
            let a = if s.cutout && !s.opaque(n) { 0.0 } else { 1.0 };
            [0, 1, 2]
                .map(|k| srgb::decode(c[k] / 63.0) * a)
                .into_iter()
                .chain([a])
                .collect::<Vec<_>>()
                .try_into()
                .unwrap()
        })
        .collect();
    let scale = SCALE as usize;
    let big = image::catmull_rom(&linear, w, h, scale);
    let before = Rgb {
        w: w * scale,
        h: h * scale,
        data: big
            .iter()
            .flat_map(|p| [0, 1, 2].map(|k| encode8(p[k])))
            .collect(),
    };
    before.write(&file("before"))?;

    // The enhancer.
    let tex = upload(gpu, s);
    let view = tex.create_view(&Default::default());
    let enhanced = Enhanced::new(gpu, s.size, SCALE);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enhancer.run(
        gpu,
        &mut enc,
        &Input {
            index: &view,
            size: s.size,
            mask: s.mask,
            cutout: s.cutout,
        },
        &s.palette,
        &enhanced,
    );
    gpu.queue.submit([enc.finish()]);
    let (ow, oh, px) = read_f16(gpu, enhanced.texture(), 0);
    anyhow::ensure!(
        (ow as usize, oh as usize) == (w * scale, h * scale),
        "output is {ow}x{oh}"
    );
    let after = Rgb {
        w: ow as usize,
        h: oh as usize,
        data: px
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [0, 1, 2].map(|k| encode8(p[k])))
            .collect(),
    };
    after.write(&file("after"))?;

    let edge_tex = enhanced.edge_texture().context("no edge texture")?;
    let (ew, eh, e) = read_f16(gpu, edge_tex, 0);
    let grey: Vec<u8> = e
        .iter()
        .map(|&v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();
    anyhow::ensure!(
        grey.len() == (ew * eh) as usize,
        "edge map has {} values",
        grey.len()
    );
    image::write_grey(&file("edge"), ew as usize, eh as usize, &grey)?;

    if crops.is_empty() {
        before.beside(&after).write(&file("pairs"))?;
        for (_, label, x, y, cw, ch) in CROPS.iter().filter(|c| c.0 == s.name) {
            let path = out.join("crops").join(format!("{}-{label}.png", s.name));
            before
                .crop(*x, *y, *cw, *ch)
                .beside(&after.crop(*x, *y, *cw, *ch))
                .write(&path)?;
        }
    }
    for c in crops.iter().filter(|c| c.name == s.name) {
        let [x, y, cw, ch] = c.rect;
        anyhow::ensure!(
            cw > 0 && ch > 0 && x < before.w && y < before.h,
            "crop {x},{y},{cw},{ch} of {} is outside the {}x{} 4x picture",
            s.name,
            before.w,
            before.h
        );
        let path = out
            .join("crops")
            .join(format!("{}-{x}x{y}-{cw}x{ch}-z{}.png", s.name, c.zoom));
        let (b, a) = (before.crop(x, y, cw, ch), after.crop(x, y, cw, ch));
        b.zoom(c.zoom).beside(&a.zoom(c.zoom)).write(&path)?;
    }
    Ok(())
}

/// Linear (premultiplied) to 8-bit sRGB over black.
fn encode8(v: f32) -> u8 {
    (srgb::encode(v.clamp(0.0, 1.0)) * 255.0).round() as u8
}

/// The index picture as `R8Uint`, or `Rg8Uint` with the green flags when the mask rule reads them.
fn upload(gpu: &Gpu, s: &Source) -> wgpu::Texture {
    let (format, data): (_, Vec<u8>) = match (&s.green, s.mask) {
        (Some(g), MaskRule::Green) => (
            wgpu::TextureFormat::Rg8Uint,
            s.index.iter().zip(g).flat_map(|(&i, &g)| [i, g]).collect(),
        ),
        _ => (wgpu::TextureFormat::R8Uint, s.index.clone()),
    };
    let bpp = data.len() as u32 / (s.size.0 * s.size.1);
    let extent = wgpu::Extent3d {
        width: s.size.0,
        height: s.size.1,
        depth_or_array_layers: 1,
    };
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("picture-review index"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        tex.as_image_copy(),
        &data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(s.size.0 * bpp),
            rows_per_image: Some(s.size.1),
        },
        extent,
    );
    tex
}
