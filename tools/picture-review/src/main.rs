//! Dumps the pictures as the smooth style draws them, for a look without running the demo.
//!
//! `cargo run -p picture-review --release -- OUT_DIR` writes, per picture, under `OUT_DIR`:
//! `src/` (the 1× picture in its palette, which `assets/art/README.md`'s recipe starts from),
//! `art-src/` (the 1× sources of the art slots whose source is not one `src/` picture: MNTSCRL's
//! `hillback-leaves`, RGBA, and `hillback-sky`, RGB; review round 4, `scripts/art/make.sh`; and the
//! landscape band without its stars, `hoi`, and the same in PAM's grade, `hoi-pam`, both RGB),
//! `bicubic/` (the filtered picture: the CPU Catmull-Rom, what smooth drew before sharp pixels and
//! what replacement art still gets), `sharp/` (the picture through the real `picture_pixels`), and
//! `pairs/` and `crops/` with the two side by side. `--mag M` is output pixels per source column
//! (default 9, the logos at 4K 16:9); a source row is `M × aspect` output pixels tall.

mod image;
mod sources;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use image::Rgb;
use sources::Source;
use srr_gpu::{COLOR_FORMAT, Gpu, Target, read_f16, srgb};
use srr_picture::{Enhanced, Enhancer, Input, MaskRule};

/// The default `--mag`: a 320-column picture across 2880 pixels, the 4:3 fit of a 4K 16:9 frame.
const MAG: f32 = 9.0;

/// The largest output side: every adapter's 2-D texture limit.
const MAX_SIDE: usize = 8192;

/// `(picture, label, x, y, w, h)` in source pixels.
const CROPS: [(&str, &str, usize, usize, usize, usize); 9] = [
    ("beglogo", "title", 0, 0, 320, 140),
    ("beglogo", "shade", 50, 160, 160, 160),
    ("troll", "face", 80, 80, 160, 160),
    ("lens", "cheek", 120, 60, 160, 120),
    ("hoi", "trees", 240, 0, 160, 150),
    ("cred-01", "full", 0, 0, 160, 100),
    ("jplogo", "cube", 70, 100, 184, 160),
    ("hillback", "leaves", 0, 0, 160, 160),
    ("pam-20", "full", 0, 0, 320, 200),
];

fn main() {
    if let Err(e) = run() {
        eprintln!("picture-review: {e:#}");
        std::process::exit(1);
    }
}

/// A requested crop of the output images, zoomed by `zoom`.
#[derive(Debug, PartialEq)]
struct Crop {
    name: String,
    /// x, y, w, h in output pixels.
    rect: [usize; 4],
    zoom: usize,
}

#[derive(Debug, PartialEq)]
struct Args {
    out: PathBuf,
    mag: f32,
    crops: Vec<Crop>,
}

const USAGE: &str = "usage: picture-review [--mag M] [--crop NAME:X,Y,W,H:ZOOM]... OUT_DIR
  --mag M   output pixels per source column (default 9, at least 1, fractions allowed)
  --crop    a rectangle of NAME's output image in output pixels, enlarged ZOOM times";

fn numbers<T: std::str::FromStr>(s: &str, n: usize) -> Result<Vec<T>> {
    let v: Vec<T> = s
        .split(',')
        .map(|v| v.trim().parse().ok())
        .collect::<Option<_>>()
        .context(USAGE)?;
    anyhow::ensure!(v.len() == n, "{USAGE}");
    Ok(v)
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args> {
    let (mut out, mut mag, mut crops) = (None, MAG, Vec::new());
    while let Some(a) = args.next() {
        match a.as_str() {
            "--mag" => {
                mag = numbers::<f32>(&args.next().context(USAGE)?, 1)?[0];
                anyhow::ensure!(mag.is_finite() && mag >= 1.0, "--mag must be at least 1");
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
            _ if out.is_none() && !a.starts_with("--") => out = Some(PathBuf::from(a)),
            _ => bail!("{USAGE}"),
        }
    }
    Ok(Args {
        out: out.context(USAGE)?,
        mag,
        crops,
    })
}

/// The output size of a `size` picture whose rows are `aspect` columns tall, at `mag` output
/// pixels a column.
fn output_size(size: (u32, u32), aspect: f32, mag: f32) -> (usize, usize) {
    (
        (size.0 as f32 * mag).round() as usize,
        (size.1 as f32 * mag * aspect).round() as usize,
    )
}

fn run() -> Result<()> {
    let Args { out, mag, crops } = parse_args(std::env::args().skip(1))?;
    eprintln!("mag: {mag} output pixels a source column");
    for dir in ["src", "art-src", "bicubic", "sharp", "pairs", "crops"] {
        std::fs::create_dir_all(out.join(dir))?;
    }
    if crops.is_empty() {
        art_sources(&out.join("art-src"))?;
    }
    let gpu = Gpu::headless().context("no GPU adapter")?;
    let review = Review::new(&gpu);
    let started = std::time::Instant::now();
    let mut failed = Vec::new();
    for source in sources::all()? {
        if !crops.is_empty() && !crops.iter().any(|c| c.name == source.name) {
            continue;
        }
        let t = std::time::Instant::now();
        match dump(&gpu, &review, &source, &out, mag, &crops) {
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

/// Writes the 1× sources of the layered art slots (review round 4) into `dir`.
fn art_sources(dir: &Path) -> Result<()> {
    let hill = mntscrl::data::Data::new()?;
    let (w, h) = (mntscrl::data::WIDTH, mntscrl::data::HEIGHT);
    let leaves: Vec<u8> = mntscrl::art::leaves(&hill).into_iter().flatten().collect();
    image::write_rgba(&dir.join("hillback-leaves.png"), w, h, &leaves)?;
    let sky = Rgb {
        w,
        h,
        data: mntscrl::art::sky(&hill).into_iter().flatten().collect(),
    };
    sky.write(&dir.join("hillback-sky.png"))?;
    // The landscape band without the stars the smooth style draws on its own
    // (`landscape::stars`), in HOI's colours and in PAM's grade (`pam::grade`).
    let hoi = landscape::panorama::Panorama::decode()?;
    let starless = landscape::canvas::build(&hoi).smooth.band().to_vec();
    let graded = pam::grade::grade_panorama(&hoi)?;
    for (name, palette) in [("hoi", &hoi.palette), ("hoi-pam", &graded.palette)] {
        let band = Rgb {
            w: landscape::panorama::WIDTH,
            h: landscape::panorama::BAND_ROWS,
            data: starless
                .iter()
                .flat_map(|&i| palette[usize::from(i)].map(to_8bit))
                .collect(),
        };
        band.write(&dir.join(format!("{name}.png")))?;
    }
    eprintln!("art-src: hillback-leaves, hillback-sky, hoi, hoi-pam");
    Ok(())
}

/// A 6-bit palette value to 8 bits, `round(c · 255 / 63)`.
fn to_8bit(c: u8) -> u8 {
    ((f32::from(c) / 63.0 * 255.0).round()) as u8
}

/// The sharp view: the whole picture over the whole target, through `picture_pixels` at level 0.
const SHARP: &str = r"
struct P {
    // xy: the target's size in pixels; zw: the picture's size in pixels.
    sizes: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: P;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    // An output pixel's footprint in source pixels, per axis: (1/M, 1/(M·aspect)).
    let fw = u.sizes.zw / u.sizes.xy;
    return picture_pixels(tex, samp, p.xy / u.sizes.xy, fw, 0.0, u.sizes.zw);
}
";

/// The decode and the sharp view's pipeline.
struct Review {
    enhancer: Enhancer,
    pipe: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

impl Review {
    fn new(gpu: &Gpu) -> Review {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("picture-review sharp"),
            source: wgpu::ShaderSource::Wgsl(srr_picture::with_wgsl(SHARP).into()),
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("picture-review sharp"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(COLOR_FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Review {
            enhancer: Enhancer::new(gpu),
            pipe,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("picture-review linear clamp"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    /// `s` decoded, then drawn over an `ow` x `oh` target with `picture_pixels`; linear RGBA.
    fn sharp(&self, gpu: &Gpu, s: &Source, ow: usize, oh: usize) -> Result<Vec<[f32; 4]>> {
        let device = &gpu.device;
        let index = upload(gpu, s);
        let view = index.create_view(&Default::default());
        let decoded = Enhanced::new(gpu, s.size);
        let sizes = [ow as f32, oh as f32, s.size.0 as f32, s.size.1 as f32];
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture-review sharp"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(
            &buffer,
            0,
            &sizes
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<u8>>(),
        );
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("picture-review sharp"),
            layout: &self.pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(decoded.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let target = Target::new(gpu, ow as u32, oh as u32, 1);
        let mut enc = device.create_command_encoder(&Default::default());
        self.enhancer.run(
            gpu,
            &mut enc,
            &Input {
                index: &view,
                size: s.size,
                mask: s.mask,
                cutout: s.cutout,
            },
            &s.palette,
            &decoded,
        );
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("picture-review sharp"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([enc.finish()]);
        let (w, h, px) = read_f16(gpu, &target.texture, 0);
        anyhow::ensure!(
            (w as usize, h as usize) == (ow, oh),
            "output is {w}x{h}, not {ow}x{oh}"
        );
        Ok(px.as_chunks::<4>().0.to_vec())
    }
}

/// Linear (premultiplied) RGBA to an 8-bit sRGB image over black.
fn encoded(w: usize, h: usize, linear: &[[f32; 4]]) -> Rgb {
    Rgb {
        w,
        h,
        data: linear
            .iter()
            .flat_map(|p| [0, 1, 2].map(|k| encode8(p[k])))
            .collect(),
    }
}

fn dump(
    gpu: &Gpu,
    review: &Review,
    s: &Source,
    out: &Path,
    mag: f32,
    crops: &[Crop],
) -> Result<()> {
    let (w, h) = (s.size.0 as usize, s.size.1 as usize);
    let (ow, oh) = output_size(s.size, s.aspect, mag);
    anyhow::ensure!(
        ow <= MAX_SIDE && oh <= MAX_SIDE,
        "the {ow}x{oh} output is larger than {MAX_SIDE}: lower --mag"
    );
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

    // The filtered picture on the CPU: Catmull-Rom in linear light, premultiplied by the mask when
    // cutting out.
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
    let bicubic = encoded(ow, oh, &image::catmull_rom(&linear, w, h, ow, oh));
    bicubic.write(&file("bicubic"))?;

    // The picture as smooth draws it: decoded, then through `picture_pixels`.
    let sharp = encoded(ow, oh, &review.sharp(gpu, s, ow, oh)?);
    sharp.write(&file("sharp"))?;

    if crops.is_empty() {
        bicubic.beside(&sharp).write(&file("pairs"))?;
        let (kx, ky) = (ow as f32 / w as f32, oh as f32 / h as f32);
        for (_, label, x, y, cw, ch) in CROPS.iter().filter(|c| c.0 == s.name) {
            let path = out.join("crops").join(format!("{}-{label}.png", s.name));
            let px = |v: usize, k: f32| (v as f32 * k).round() as usize;
            let (x, y, cw, ch) = (px(*x, kx), px(*y, ky), px(*cw, kx), px(*ch, ky));
            bicubic
                .crop(x, y, cw, ch)
                .beside(&sharp.crop(x, y, cw, ch))
                .write(&path)?;
        }
    }
    for c in crops.iter().filter(|c| c.name == s.name) {
        let [x, y, cw, ch] = c.rect;
        anyhow::ensure!(
            cw > 0 && ch > 0 && x < ow && y < oh,
            "crop {x},{y},{cw},{ch} of {} is outside the {ow}x{oh} output",
            s.name,
        );
        let path = out
            .join("crops")
            .join(format!("{}-{x}x{y}-{cw}x{ch}-z{}.png", s.name, c.zoom));
        let (b, a) = (bicubic.crop(x, y, cw, ch), sharp.crop(x, y, cw, ch));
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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args> {
        parse_args(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn the_default_magnification_is_the_logos_at_4k() {
        let a = parse(&["out"]).unwrap();
        assert_eq!((a.out, a.mag), (PathBuf::from("out"), 9.0));
        assert!(a.crops.is_empty());
        assert_eq!(output_size((320, 400), 0.6, a.mag), (2880, 2160));
        assert_eq!(output_size((160, 100), 1.2, a.mag), (1440, 1080));
    }

    #[test]
    fn mag_takes_a_fraction_of_at_least_one() {
        let a = parse(&["--mag", "4.6875", "out"]).unwrap();
        assert_eq!(a.mag, 4.6875);
        assert_eq!(output_size((320, 400), 0.6, a.mag), (1500, 1125));
        assert!(parse(&["--mag", "0.5", "out"]).is_err());
        assert!(parse(&["--mag", "x", "out"]).is_err());
        assert!(parse(&["--mag"]).is_err());
    }

    #[test]
    fn a_crop_is_a_name_a_rectangle_and_a_zoom() {
        let a = parse(&["--crop", "troll:10,20,30,40:3", "out"]).unwrap();
        assert_eq!(
            a.crops,
            [Crop {
                name: "troll".to_string(),
                rect: [10, 20, 30, 40],
                zoom: 3
            }]
        );
        assert!(parse(&["--crop", "troll:10,20,30:3", "out"]).is_err());
        assert!(parse(&["--crop", "troll:10,20,30,40:0", "out"]).is_err());
    }

    #[test]
    fn the_removed_tuning_flag_and_a_missing_folder_are_usage_errors() {
        assert!(parse(&["--tuning", "0.06,0.14,0.05,1.4", "out"]).is_err());
        assert!(parse(&[]).is_err());
        assert!(parse(&["a", "b"]).is_err());
    }

    #[test]
    fn the_built_in_crops_lie_inside_their_pictures() {
        let sizes = |n: &str| match n {
            "beglogo" | "troll" | "jplogo" => (320, 400),
            "hoi" => (640, 150),
            "cred-01" => (160, 100),
            _ => (320, 200),
        };
        for (name, label, x, y, w, h) in CROPS {
            let (pw, ph) = sizes(name);
            assert!(x + w <= pw && y + h <= ph, "{name}-{label}");
        }
    }
}
