# Second Reality Remastered

*Second Reality* by Future Crew (1993), remastered for today's GPUs. Every part of the demo is
re-rendered with wgpu at any resolution, at your display's refresh rate, and in any picture
shape: 16:9, ultrawide or a 9:16 phone screen. It keeps the original's timing and music. The
original look is kept too, as a second style. The remaster is built on a faithful Rust port of
the demo by the same author,
[SecondRealityRust](https://github.com/waffleking32/SecondRealityRust), which supplies the music
player and the data and is the reference every part is checked against.

**[Watch the whole demo on YouTube](https://www.youtube.com/watch?v=BMiK_73BTAI)**: 16 minutes,
rendered at 3840x2160 and 60 frames a second by the remaster's own exporter.

![The LNS&ZOOM rotozoomer in the smooth style: the demon face tiled across a floor that tilts away to a horizon](docs/images/hero.jpg)

## What you get

- The whole demo, fullscreen, with its music: the parts in the original order, 16 minutes 25 seconds, ending in the menu.
- Two styles: `smooth` (the default), the remaster; `classic`, the original's pixels.
- Any picture shape. Each part lays itself out for the shape it is given, so `--aspect 9:16` is a portrait demo, not a squeezed landscape one.
- A menu to start the demo at any part, or to play the hidden part (DDSTARS) that the original shows only when started as `SECOND U`.
- Video export at any size and frame rate, with the music, through ffmpeg.

## Gallery

The first four pictures compare the styles, classic on the left and smooth on the right: the
first three are crops of 1920x1080 frames at full size, ENDLOGO the whole frames. The rest are
smooth.

![PLZPART's plasma: the original's checkered two-plasma pattern on the left, smooth's continuous gradient on the right](docs/images/plasma-classic-smooth.png)

![TUNNELI's dot tunnel: square original pixels on the left, fine anti-aliased points on the right](docs/images/tunnel-classic-smooth.png)

![ALKU's opening credits over the stars: blocky original text and stars on the left, sharp text and round stars on the right (smooth draws its own star field, so the stars sit elsewhere)](docs/images/alku-classic-smooth.png)

![ENDLOGO: the original painting of two hex nuts on the left, the nuts rebuilt as ray-marched 3D geometry on the right](docs/images/endlogo-classic-smooth.jpg)

![RAYSCRL: the sword scrolls over a pool of rippled water, reflected in two ray-traced mirror spheres](docs/images/rayscrl.jpg)

![U2E: the camera ends its city flight on the 3D Future Crew lettering](docs/images/u2e.jpg)

<img src="docs/images/alku-portrait.jpg" width="270" alt="ALKU in 9:16: the credits under a tall starry sky over the landscape">

ALKU at 9:16: the extra height becomes starry sky above the band and ice plain below it.

## Getting it

Packaged builds (Linux x64, Windows x64, macOS arm64) are made by the repository's GitHub Actions
workflow on every push to `main`: open a run of the *Build* workflow on the Actions tab and
download its artifacts (kept for 30 days). A tag `v*` publishes the same packages as a GitHub
Release. Each package holds the `remastered` executable, with the data, the music and the art
compiled in, plus this README, `LICENSE`, `PROVENANCE.md` and `THIRD-PARTY-LICENSES.txt`.

To build from source, you need:

- Rust from [rustup](https://rustup.rs). `rust-toolchain.toml` pins the version (1.99); `rustup toolchain install` in the repository installs it.
- A GPU and driver with Vulkan, Direct3D 12 or Metal.
- On Linux: `pkg-config`, the ALSA headers and a Vulkan driver. On Debian and Ubuntu that is `libasound2-dev` and `mesa-vulkan-drivers` (or your GPU vendor's driver).
- `ffmpeg` on `PATH`, only to export video.

```sh
git clone https://github.com/waffleking32/SecondRealityRemastered
cd SecondRealityRemastered
cargo build --release -p remastered
```

The player is `target/release/remastered` (`remastered.exe` on Windows). The data, the music and
the art are compiled into it, so it runs from anywhere.

## Using it

From an unpacked package run `./remastered` (`remastered.exe` on Windows); from a source
checkout, `target/release/remastered` or `cargo run --release -p remastered -- ARGS`. The
examples below write it as `remastered`.

```sh
remastered                              # the whole demo, fullscreen
remastered --part rayscrl --windowed    # one part, in a window
remastered --windowed --aspect 9:16     # the portrait demo in a tall window
remastered --style classic --start glenz  # the original look, from GLENZ on
```

Keys: **Esc** stops the demo and shows the menu; Esc in the menu quits. In the menu the arrow
keys move and **Enter** plays the demo from the selected part. Closing the window quits.

| option | what it does |
|---|---|
| `--part NAME` | play or export one part only, over its own music |
| `--start NAME` | start the demo at this part and play on to the end (default `alku`) |
| `--windowed` | a window instead of borderless fullscreen on the current monitor |
| `--aspect W:H` | picture shape, such as `16:9`, `9:16` or `4:3`; fullscreen without it fills the display in its own shape, a window is 16:9 |
| `--style smooth\|classic` | the remaster or the original look (default `smooth`) |
| `--dither off\|static\|temporal` | noise against banding; in the window `temporal` for smooth, `off` for classic |
| `--bit-depth auto\|8\|10` | the window's bits per channel (default `auto`) |
| `--no-audio` | play without sound |

Part names, in the demo's order: `alku`, `u2a`, `pam`, `beglogo`, `glenz`, `tunneli`, `techno`,
`panicend`, `mntscrl`, `lnszoom`, `plzpart`, `minvball`, `rayscrl`, `3dsinfld`, `jplogo`, `u2e`,
`endlogo`, `cred`, `endscrl`, and the hidden `ddstars`. `remastered --help` lists everything.

## Exporting video

`--export FILE` renders to a video file instead of a window, without showing anything:
`--size WxH` (default `3840x2160`), `--fps N` (default `120`), `--limit SECONDS` for a first
stretch only, and `--part NAME --at TICK` to start inside a part (70.086 ticks a second). For an
upload, the whole demo in both shapes:

```sh
remastered --export second-reality-16x9.mp4 --size 3840x2160 --fps 60 --codec hevc_nvenc --pix-fmt yuv420p10le --dither static
remastered --export second-reality-9x16.mp4 --size 2160x3840 --fps 60 --codec hevc_nvenc --pix-fmt yuv420p10le --dither static
```

The dither and the 10 bits together keep slow gradients, such as the grey plasma, free of bands
after encoding; either alone does not. Each file is 59,129 frames; on an RTX 3090 each took
about 16 minutes and came to 1.72 GB (16:9) and 2.06 GB (9:16)
([demo sequence spec §7](docs/superpowers/specs/2026-11-29-demo-sequence-design.md) has the
measurements). Without an NVIDIA encoder, use `--codec libx265` in those commands (slower), or
make a plain 8-bit H.264 file:

```sh
remastered --export demo.mp4 --size 1920x1080 --fps 60 --codec libx264
```

`--codec` defaults to `hevc_nvenc` when ffmpeg has it and it opens, else `libx264`; `--crf N`
sets the quality (default 18). `--frames DIR` writes numbered PNG frames (`000000.png`, ...) and
the music as `audio.wav` instead of a video.

## How it was done

The [wiki](https://github.com/waffleking32/SecondRealityRemastered/wiki) explains it with
pictures: for each part, what smooth changes, how and why, with classic and smooth side by side;
and the techniques the parts share (sharp pixels, the upscaled pictures, gradients without
bands). Each part also has a design document in
[`docs/superpowers/specs`](docs/superpowers/specs), and
[`docs/README.md`](docs/README.md) explains how they and the recorded decisions are organised.
In short, smooth changes these things:

- **Pictures.** Most hand-drawn pictures were upscaled offline: the tree's leaves with xBRZ,
  and the title picture, the jelly painting, the troll, the demon face, the landscape and the
  mountain sky with the learned upscalers Real-CUGAN and Real-ESRGAN. Where the pixels are the
  look (RAYSCRL's sword), they are shown as the original pixels, crisp blocks with anti-aliased
  edges at any size ([sharp pixels](docs/superpowers/specs/2026-11-13-sharp-pixels-design.md)). Only the images ship; [`assets/art/README.md`](assets/art/README.md) gives
  each recipe.
- **Gradients.** Palettes, tables and fades are computed in real numbers instead of the
  original's 6-bit steps, and a one-step dither is added at the output
  ([PLZPART](docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md),
  [3DSINFLD](docs/superpowers/specs/2026-11-02-remastered-3dsinfld-design.md)).
- **Points and text.** Dots, stars and lettering are drawn as anti-aliased shapes from the
  continuous formulas, at any resolution, with sub-pixel motion
  ([TUNNELI](docs/superpowers/specs/2026-11-02-remastered-tunneli-design.md),
  [ALKU](docs/superpowers/specs/2026-11-02-remastered-alku-design.md),
  [CRED and ENDSCRL](docs/superpowers/specs/2026-11-02-remastered-credscrl-design.md)).
- **3D.** RAYSCRL's scene was rendered offline with POV-Ray in 1993; smooth rebuilds it from the
  original scene files and ray-traces it at every output pixel
  ([RAYSCRL](docs/superpowers/specs/2026-11-02-remastered-rayscrl-design.md)). ENDLOGO's
  painted nuts become ray-marched geometry at the painting's pose
  ([logos](docs/superpowers/specs/2026-11-02-remastered-logos-design.md)). LNS&ZOOM's lens is a
  ray-traced glass sphere, and its rotozoomer tilts into a floor that recedes to a horizon
  ([LNS&ZOOM](docs/superpowers/specs/2026-11-02-remastered-lnszoom-design.md)). The city flight
  and the ships keep the original's models and motion, drawn with a depth buffer and per-pixel
  lighting ([U2E](docs/superpowers/specs/2026-11-02-remastered-u2e-design.md),
  [U2A](docs/superpowers/specs/2026-11-02-remastered-u2a-design.md)).
- **Layout.** Every part is composed for wide and tall frames, with no stretching: each spec says
  what a part shows outside the original's 4:3 frame.
- **Timing and music.** Every event lands on the original's music cue, and the parts follow one
  another on the songs as the original runs them, taken from the original source and the port
  ([demo sequence](docs/superpowers/specs/2026-11-29-demo-sequence-design.md)). Motion is
  continuous between the original's 70 Hz ticks.

Classic draws the original's frames (320x200, or 320x400 in the parts that used that mode),
continued into the margins of wider or taller shapes. Inside the original frame, tests check most
parts against the port's frames at sampled ticks, byte for byte or within 1/255; GLENZ and
PLZPART reuse the port's geometry and data and are checked against golden images.

## For developers

```
bins/remastered   the player: menu, window, command line, sequence, video export
crates/           shared pieces: srr-core (time, effect trait), srr-gpu, srr-music, srr-picture, srr-text
effects/          one crate per part or group of parts (logos: BEGLOGO, JPLOGO, ENDLOGO;
                  credscrl: CRED, ENDSCRL; sinfld: 3DSINFLD); landscape and visu are shared
assets/           the original data and music; assets/art holds the replacement pictures
                  (upscales and the credit stills)
tools/            cred-stills and picture-review, helpers for the pictures
scripts/          the art recipes (scripts/art) and the package's licence collector
tests/golden      golden images for the GPU tests
docs/             design documents, recorded decisions, and this README's pictures (docs/images)
```

Run the tests with `cargo test --workspace`. The GPU tests need an adapter and skip without one;
CI runs them on Mesa's software Vulkan driver (lavapipe), and so can you:

```sh
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json SRR_REQUIRE_GPU=1 cargo test --workspace --no-fail-fast
```

(the paths are Debian's and Ubuntu's). The goldens match Mesa 26, which CI installs from the
kisak-mesa PPA (`sudo add-apt-repository ppa:kisak/kisak-mesa`); Ubuntu 24.04's own Mesa 25.2
fails one MNTSCRL golden. A rendered frame passes when at most 0.5% of its pixels
differ from its golden image in `tests/golden` by more than 3/255. After an intended change of
look, `SRR_BLESS=1 cargo test -p CRATE` rewrites that crate's goldens. [`CLAUDE.md`](CLAUDE.md)
holds the working rules the project's tooling follows: pinned dependencies, the gate before a
commit, and which reference wins when two disagree.

## Credits and licences

*Second Reality* is by Future Crew, first presented at Assembly 1993. Future Crew released its
source and data at [mtuomi/SecondReality](https://github.com/mtuomi/SecondReality) into the
public domain under the Unlicense; the data and music in `assets/` come from that release by way
of the port ([`assets/PROVENANCE.md`](assets/PROVENANCE.md) lists every file with its hash).

The code in this repository (Rust, WGSL and scripts) is under the MIT licence, as are the
pictures in `assets/art/`, which are derived from the original ones; see
[`LICENSE`](LICENSE). Those pictures were made offline with tools that are not part of the
program: xbrz-cli 0.3.0 (GPL-3.0-only), realcugan-ncnn-vulkan with the Real-CUGAN models (both
MIT) and realesrgan-ncnn-vulkan with the Real-ESRGAN models (BSD-3-Clause).

This project is not affiliated with or endorsed by Future Crew.
