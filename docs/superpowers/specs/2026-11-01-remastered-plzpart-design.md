# Second Reality Remastered: foundation and PLZPART

Date: 2026-11-01. Status: implemented.

## 1. Intent

A "remastered" version of Future Crew's 1993 demo Second Reality. Effects are re-rendered
natively at up to 4K and at the display's refresh rate (≥ 120 fps), in widescreen (16:9) and
portrait (9:16, for Shorts) shapes, on Windows, Linux and macOS. The music is the 48 kHz
"enhanced" renderer of the faithful port, unchanged.

What the reviewer said:

- New git repository; any libraries allowed; all three platforms.
- Start with the algorithmic effects; skip the artwork-heavy parts for now.
- Each remastered effect should resemble its original; creative liberties are allowed, and a
  straight higher-resolution, higher-frame-rate version is also fine.
- Answers in brainstorming:
  - **Purpose:** a real-time program and an offline video export, from the same renderer.
  - **Structure:** an effect player (menu or `--part`), not the full demo timeline yet. (The
    whole demo plays since 2026-11-29: the demo-sequence spec.)
  - **Look:** decided per effect, through named styles.
  - **Aspect:** each effect recomposes natively for the target shape; no bars, no crop.
  - **First effect:** PLZPART.
  - **Video:** frames piped to a system-installed ffmpeg.
  - **Reuse:** `sr-audio`, `sr-assets` (and `sr-engine` for its music-sync helpers) as git dependencies on SecondRealityRust.
  - **Timing:** continuous time; render at any refresh rate.
  - **Approach:** wgpu + winit + cpal, effects as GPU shaders.
  - **GitHub:** a private repository, `waffleking32/SecondRealityRemastered`.

Assumptions (stated, not asked):

- No frame-exact verification against the emulator. "Faithful" means recognisably the same
  effect, with its events at the original music cues.
- The faithful port at `../SecondRealityRust` stays the reference for the original's maths,
  tables, timing and data.

### Success criteria for this milestone

1. `remastered --part plzpart` plays PLZPART with its music on all three platforms, in a window
   or fullscreen, at the display's refresh rate, landscape or portrait.
2. `remastered --part plzpart --export out.mp4 --size 3840x2160 --fps 120` writes a 4K, 120 fps
   video with the music, deterministically: the same command gives the same frames.
3. The same with `--size 2160x3840` gives a portrait video composed for that shape.
4. The plasma's palette drops and the cube's start land at the original's music cues.
5. The gate passes: tests, clippy `-D warnings`, golden images.

### Out of scope

Other effects, the full demo timeline, artwork parts, HDR output, post effects such as bloom,
and audio changes. Each later effect gets its own short spec built on this foundation.

## 2. Architecture

A Cargo workspace (this repository).

| unit | purpose | depends on |
|---|---|---|
| `crates/srr-core` | time and music position types, the `Effect` trait, aspect/framing, cue conversion; no GPU | none |
| `crates/srr-gpu` | wgpu device, render targets, tonemap/present pass, headless readback ring | wgpu |
| `crates/srr-music` | wraps `sr-audio`: seek, cpal output, audio clock, offline WAV render, `musplus` | sr-audio, sr-engine, cpal |
| `effects/plzpart` | PLZPART: WGSL shaders, palette and spline data, its styles | srr-core, srr-gpu, sr-assets |
| `bins/remastered` | the player: menu, CLI, window loop, export to ffmpeg, embedded assets | all of the above, winit |

Pinned versions (exact in `Cargo.lock`): wgpu 30.0.x, winit 0.30.13, cpal 0.18.x, pollster;
`sr-audio`/`sr-assets`/`sr-engine` from `https://github.com/waffleking32/SecondRealityRust` at tag
`v2026-10-31.0`. Other crates (clap, anyhow, etc.) are allowed as needed.

### The `Effect` interface

```rust
pub trait Effect {
    /// Called once with the device and the output format.
    fn prepare(&mut self, gpu: &Gpu, frame: &Framing);
    /// Record the passes for one frame at time `t`, into an Rgba16Float target.
    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing);
    /// When the effect ends, in the effect's own time.
    fn duration(&self) -> Seconds;
}
```

- `Time` carries `t` in seconds from the effect's start, the derived original tick
  (`t × 70.086`, fractional), and the music position (order, row, fractional tick) at `t`.
- `Framing` carries the output size in pixels and the derived aspect, with helpers for the two
  composition rules used below ("match the reference height" and "fit the 4:3 frame inside").
- Effects are pure functions of `Time` and `Framing` plus their own fixed data. Any state an
  original accumulated per tick is either recomputed in closed form from `t` or advanced
  deterministically from a cue, so that seeking and export are exact.
- A style is a per-effect enum chosen with `--style <name>`; each effect defines its own.

> **Amendment (2026-11-01, as built).** The interface above and the `Time` bullet are
> superseded by ruling R1 and the final trait in `crates/srr-core/src/effect.rs`:
>
> ```rust
> pub trait GpuContext { type Target; }
> pub trait Effect<G: GpuContext> {
>     fn prepare(&mut self, gpu: &G, frame: &Framing);
>     fn render(&mut self, gpu: &G, target: &G::Target, t: &Time, frame: &Framing);
>     fn duration(&self) -> Time;
>     fn name(&self) -> &'static str;
> }
> ```
>
> - The trait is generic over the GPU context so `srr-core` stays GPU-free; effects implement
>   `Effect<srr_gpu::Gpu>`, whose target is `srr_gpu::Target`.
> - R1: `Time` carries only `seconds` (with the tick `t × 70.086` derived from it), not the music
>   position: every PLZPART cue is a fixed tick measured from the port. `duration()` returns a
>   `Time`.
> - Lifecycle: `prepare` runs once before the first `render`; the framing and target size may
>   change on any `render`, so size-dependent resources are created lazily there; `render`
>   records **and submits** its own work, and on return the target's resolved `view` holds the
>   frame; the target has `srr_gpu::SAMPLES` (4) samples; `render` is a pure function of `t`
>   (frames may render out of order); a pass's `draw` updates its uniforms with
>   `queue.write_buffer`, so each pass instance draws at most once per submit.

## 3. Time, music and output

### Clock

- **Live:** `t` comes from the audio stream: the samples cpal reports as played, plus the
  device's output latency. It is smoothed so that it never steps backwards. The renderer draws
  at vsync (present mode `Fifo`, maximum frame latency 2), whatever the display's rate.
- **Export:** `t = frame / fps`, exactly. No real-time clock is involved.
- **No audio** (`--no-audio`, or no output device): `t` comes from a monotonic system clock.

### Cues

- The original's cues are tick numbers at 70.086 Hz (`srr_core::time::TICK_HZ = 70.086`), kept
  as integers and converted to seconds where they are used.
- Per-tick motion in the original becomes a rate times the fractional tick count.

### Music

- `srr-music` decodes `MUSIC0.S3M`/`MUSIC1.S3M` with `Song::decode`, seeks to the effect's
  original start order with `play_song`, and applies the original's pre-roll polls.
- Rendering uses `PlayerOptions { quality: Quality::Enhanced, .. }` at 48 kHz stereo.
- **Live:** an audio thread calls `poll()` until the pending samples cover the device's request,
  then drains with `take_samples`. The player is never polled from the render thread.
- **Export:** a deterministic `poll`/`take_samples` loop writes a 16-bit WAV for the whole
  duration, before or alongside the video.
- Rewritten from the port's binary, which a library cannot reach:
  - the restart table entry for each effect;
  - the per-part pre-roll (for PLZPART: 8 polls after `play_song(62)`, on a fresh start only);
  - the WAV writer;
  - the fade;
  - the device drain.
- `musplus`, which the cube's gate and exit use, comes from `sr-engine`'s
  `musplus_from(zplus, row)`, computed over `Player::zplus()` and `state().row`. These are the
  published values, ten polls behind the engine. So `sr-engine` is a git dependency too: it has
  no runtime dependencies.

### Output

- Each frame renders into an `Rgba16Float` target at the output size:
  - live, the window's physical pixel size;
  - on export, `--size W×H`.
- A final pass tonemaps to the sRGB swapchain or readback format. In the live window the `smooth`
  style adds temporal noise dither there (`--dither`); `classic`, export and goldens are undithered
  (an export since 2026-11-29 dithers when `--dither` is given: ruling DS11).
- **Export:**
  - It runs headless: no window, `request_adapter` without a surface.
  - Frames copy into a ring of 3–4 `MAP_READ` buffers, mapped asynchronously.
  - A writer thread sends raw RGBA to ffmpeg's stdin.
  - ffmpeg muxes the video with the WAV.
  - The codec defaults to `hevc_nvenc` when ffmpeg lists it, else `libx264`. `--codec` and
    `--crf` override it.
  - If ffmpeg is missing, the program says so and exits with an error.
  - Every thread that holds GPU objects ends before `main` returns: the export writer runs in a
    `thread::scope`, and the preload worker and the audio pump are joined when dropped. On Dozen
    the export test binary once died with SIGSEGV at process exit after its tests had passed
    (2026-11-28; not reproduced in 50 runs under load since), and Dozen has shown other faults
    that depend on what else the process holds on the GPU (GLENZ spec §5, "One device at a
    time"), so teardown order on Dozen is the first place to look if it recurs.
- **CLI:**
  - `--part <name>`; with no part, a menu of the effects.
  - `--aspect 16:9|9:16|4:3|W:H` for the window shape (16:9 when not given).
  - `--fullscreen`: the display's own shape without `--aspect`; with it (2026-11-26), the
    largest W:H rectangle of the display, centred, black bars around it, the effect told that
    rectangle's size and drawn into it one to one (`app::picture_rect`, `Tonemap::run_at`).
  - `--style <name>`.
  - `--no-audio`.
  - `--export <file>` with `--size W×H`, `--fps N`, `--codec`, `--crf`.
  - `--frames <dir>`, which writes PNGs instead of a video and is used by tests.
  - No `--experiment`: from 2026-11-20 the switch turned on experimental looks to try, through
    the registry's `make(Style, Experiments)`. On 2026-11-26 `lnszoom-tilt` became LNS&ZOOM's
    smooth default and on 2026-11-28 `endlogo-3d` smooth ENDLOGO's (LOGOS spec §4.4.1), the last
    one, so the option, `srr_core::Experiments` and that parameter are gone: an option with no
    valid value is dead weight. The registry's `make` takes the style.

## 4. PLZPART remastered

Reference: the port's `bins/secondreality/src/parts/plzpart/`, `wiki/PLZPART.md` and
`docs/fidelity/plzpart.md`.

### Timeline (in original ticks from the part's start)

| tick | event |
|---|---|
| 0 | music at MUSIC1 order 62, with the pre-roll; plasma starts once the music is going (`musplus >= 0`) |
| 975, 2010, 2527 | palette switches (`TIMETABLE` 723, 1491, 1875 in `getmframe` units) |
| 2591 | third drop finishes; plasma ends |
| 2641 | cube starts (order 68, row 13: `musplus >= 13`) |
| 4642 | cube's last frame: the published position reads MUSIC1 75:60, so `musplus = −4` and `-4 <= musplus < 0` fires (VECT.C:119-120). The cube draws on ticks 2642–4642, about 28.6 s; measured from the port |

### The plasma

- **Formula.** The original's per-byte formula, with `r` the byte column (0–83) and `y` the
  line, evaluated at fractional `r` and `y`:

  ```
  b = lsini16(c2 + 320 − 4r + y)
  d = lsini4 (c4 + 16r + y)
  v = psini(c1 + 8r + b) + psini(c3 + 320 − 4r + d + 2y)   (mod 256)
  ```

  The tables are evaluated analytically in the shader, with θ = 2πa/4096:
  - `psini(a)   = 55 sin θ + 5 sin 6θ + 4 sin 21θ + 64`
  - `lsini4(a)  = (55 sin θ + 8 sin 5θ + 2 sin 15θ + 64) · 8`
  - `lsini16(a) = (55 sin θ + 5 sin 4θ + 3 sin 17θ + 64) · 16`

  Golden tests compare them with the shipped `.INC` tables, using truncation toward zero, not
  rounding: 3, 2 and 2 entries differ.
- **A wrap not reproduced.** The original's lookups are 16-bit addresses, not periodic
  indices. Where `c2 + 320 − 4r + y < 0`, its `lsini16` read falls into the tail of `lsini4`.
  The analytic version does not reproduce this; it is an accepted difference.
- **Parameters.** Two sets of four phases.
  - Per tick, k += (−3, −2, +1, +2) and l += (−1, −2, +2, +3), modulo 4096.
  - Evaluated as `initial + rate × (ticks since origin)`.
  - **Segment 0:** initial = `INITTABLE[0]` (l = 1000, 2000, 3000, 4000; k = 3500, 2300, 3900,
    3670), with origin tick −68. The −68 stands for the walks the copper made while waiting for
    the music: the port pre-walks them 68 times on a fresh run.
  - **At switch n:** `INITTABLE[n]` is only stored at the switch tick (`il`/`ik`, `PLZ.C:79-93`)
    and loaded into the live l/k at drop step 65 (tick T+64, `COPPER.ASM`'s `initpparas`), while
    the plasma is hidden; the previous plasma keeps walking as it falls. The port also loads the
    row at the switch tick (`plasma.rs:155-156`), which the shipped binary does not: here the
    original overrules the port. Each row holds l in entries 0–3 and k in entries 4–7.
- **The two plasmas.**
  - `classic` checkerboards k and l at the original's pixel size, and swaps them on every
    original tick (70.086 Hz, so a 2-tick cycle at 35 Hz), as `pompota`'s alternation does. The
    swap's phase follows `pompi`, which starts at 1.
  - `smooth` blends their colours 50/50.
- **Palettes.**
  - pals[0] (RGB), pals[1] (RB-black) and pals[2] (white) are built in Rust from the original's
    construction, with the `ptau` ease, and uploaded as a 256-entry lookup.
  - `classic` reads the nearest entry.
  - `smooth` interpolates between neighbouring entries, wrapping from 255 to 0.
  - `smooth` builds the tables in reals: `ptau` is the formula `PTAU.INC` truncates
    (`cos(a·2π/128 + π)·31 + 32`, `PLZ.C:164-167`), the halving of pals[2] is real, and the
    result less half a step is the entry, so each is within half a 6-bit step of the classic one
    and no ramp entry repeats its neighbour (rulings 2026-11-13, "As smooth as possible").
  - The fades are functions of time since they start:
    - pals[0] fades from white in 127 steps, from tick 0, at drop counter 129–255;
    - the others fade from black in 31 steps, at drop steps 66–96.
  - `classic` reproduces the 8.8 leftover-fraction quirk, by simulating the original's
    integer accumulator on the CPU per tick and interpolating between ticks. `smooth` fades
    without it.
- **Drops.**
  - At a switch at tick T, the drop counter starts at 1 and advances once per retrace, so step n
    falls at tick T + n − 2.
  - Steps 2–64 (ticks T to T+62) move the plasma's top down along
    `offset(c) = ⌊⌊c²/4⌋ · 43/128⌋`, from line 60 to line 404, past the bottom of the
    400-line screen. In the remaster this is scaled to the output height.
  - Step 65 (tick T+63) resets the parameters and the split.
  - Steps 66–96 (ticks T+64 to T+94) fade the new palette in.
  - These are the ticks each step *runs* (copper slot 2, after the tick's frame is composed).
    Each shows from the next tick: the top line reads `dtau[t − T + 1]` at ticks T+1..T+63
    (404 at T+63), step 65's line 400 (no plasma) and reloaded parameters show at T+64, line 60
    from T+65, and fade step i (0–31) at T+65+i. Segment 0's fade step i shows at tick i+1.
    `effects/plzpart/src/timeline.rs` replays the port's copper per tick and matches it.
- **Framing.**
  - The plasma fills the whole screen; the original's static 60-line band at the top is left
    out.
  - Landscape fits the whole band (ruling R11, "recompose, no crop"): the extent is
    `fit_inside(320, 280 × 0.6)` in square units (a line is 0.6 of a pixel's width at 4:3), so
    16:9 shows all 320 pixels and extends the field above and below; matching the 280 lines'
    height would crop about 10.7 pixels from each side.
  - Portrait matches its visible width: 80 byte columns, which is 320 pixels. `plzline`
    computes r = 0–83, but bytes 80–83 are never on screen. So in portrait, more plasma shows
    above and below.
  - Coordinates are centred, so that the original's view sits in the middle of every shape.
- **Styles:** `smooth` (the default) and `classic`.

### The cube

- **Geometry.** A cube of 8 vertices and 6 quads. It is drawn with a depth buffer and 4× MSAA.
- **Camera.** The original's 4-point spline, over the 136 control points from `PLZPART.EXE`.
  - The points come from `assets/MAIN/DATA/PLZPART.EXE`, unpacked with `sr_assets::exe::unpack`,
    as the port's `Plzpart::init` (`parts/plzpart/mod.rs`) and `release_cube`
    (`parts/plzpart/release.rs`) do.
    - `buu` is 1,088 words at image offset 0x13894.
    - The release's 8,192-entry sine table is at 0x28b10, if the analytic sines are not used.
  - Each point holds kx, ky, kz, an offset, a distance, and the light angles ls_kx and ls_ky.
    The angles are 13-bit (8,192 per turn), masked after interpolation.
  - The cube's own frame counter is f = tick − 2641: 0 at the gate, 1 at the first draw.
  - The spline is evaluated at the fractional control-point position p = 4 + f/64, using points
    ⌊p⌋ to ⌊p⌋+3, so the motion is smooth.
- **Projection.**
  - x: `x·256/z + 160` on the 320-pixel visible width. The source's +320 is in a 640-pixel row
    whose display starts at pixel 160.
  - y: `y·142/z + 66` on a screen of 134 rows, each shown as 1.5 lines of the 200-line frame.
  - These constants define the field of view and the pixel aspect. The remaster converts them to
    a perspective projection with square pixels and the same field of view.
- **Faces.**
  - Texture: `sini[(4y + sini[2x]) & 511] / 4 + 32`.
  - Ripple: `dist1 = sini[8·row] / 3`, added to the texel x, where row = texture y +
    ((f + 1) mod 64). The original adds it as an unsigned byte, so negative values also step one
    texel row.
  - Both are evaluated per pixel, perspective-correct, at full resolution: `classic` at the
    nearest texel, `smooth` at the four surrounding lattice points (whole texture positions),
    filtered bilinearly between them (`cube.wgsl`).
  - A face's corners map to the port's texture points (`raster.rs` `TEXTURE_POINTS`): x 64–190,
    y 4–60, not 0–64.
- **Shading.**
  - Per face, `s = (ls_x·nx + ls_y·ny + ls_z·nz) / 250000 + 32`, which lies in 0–64.
  - The pixel's colour is `band[face][texel] · s/64`. The texel (1–63) picks the entry from the
    face's 64-entry band, as `shadepal` does:
    - 0: black, blue, white;
    - 1: black, red, yellow;
    - 2: dark violet, green.
  - `classic` uses the nearest band entry for the texel.
  - `smooth` interpolates between band entries.
  - Both keep `s` constant per face, as the original does.
  - The bands are display (sRGB-encoded) values (ruling R12). The shade scales the display value,
    as `shadepal` scales the DAC's, and the result is then decoded to linear, as the plasma
    decodes its faded palette. `classic` also floors `(vga · s) >> 6` to six bits.
- **Framing.** The original's 4:3 frame is fitted inside the screen. Widescreen gains space at
  the sides; portrait gains space above and below, and the cube keeps its size relative to the
  width.

## 5. Testing

- **CPU unit tests** (`srr-core`, `effects/plzpart`):
  - tick and second conversion;
  - the analytic tables against the `.INC` tables;
  - parameters at given ticks;
  - the palette construction and the fades against the port's values;
  - the spline against the port's `getspl` output at sample points;
  - the timeline events.
- **Golden images:**
  - Headless renders at 320×180 and 180×320, at fixed times: plasma, mid-drop, cube, in both
    styles.
  - Each is compared with a stored PNG within a small tolerance, because GPUs differ.
  - They run on any Vulkan, Metal or DX12 adapter, and on lavapipe in CI.
- **Export smoke test:** a 2-second export at 320×180 with `--frames`, checking the frame count
  and the WAV length. An ffmpeg run is checked when ffmpeg is present.
- **By hand:** real-time smoothness at 120 Hz and above, and fullscreen. WSLg cannot show it,
  so these checks run on a native desktop.

## 6. Repository, builds and rules

- **Licence:** MIT, as the port is.
- **Assets:** the two `.S3M` modules, the PLZPART `.INC` tables and `PLZPART.EXE`, copied from
  the port's `assets/` into `assets/` with a `PROVENANCE.md`. They are public domain under the
  Unlicense, and are embedded in the binary.
- **CI:** GitHub Actions on Windows, Linux and macOS: `cargo test`, `cargo clippy -D warnings`,
  and the goldens on lavapipe on Linux. On a `v*` tag, it builds the per-platform packages, as
  the port does.
- **The development host:** WSL2 with Mesa's Dozen Vulkan driver on the RTX 3090 handles
  headless GPU rendering and export. If Dozen proves unusable, a Windows toolchain is the
  fallback.
- **CLAUDE.md** records the gate (tests, clippy in debug and release, goldens), no spin-waits,
  one build at a time, and that merges, pushes and tags need the maintainer's explicit go-ahead.
- **GitHub:** `waffleking32/SecondRealityRemastered`, private.
