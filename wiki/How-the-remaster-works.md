# How the remaster works

The remaster is a Rust workspace: a few shared crates, one crate per part (or small group of
parts), and the player. Every part is a GPU program written with
[wgpu](https://wgpu.rs) and WGSL shaders, so the same code runs on Vulkan, Direct3D 12 and
Metal. This page follows one frame from the clock to the screen and names the code at each step.
For how the original effects work, see the
[port's wiki](https://github.com/waffleking32/SecondRealityRust/wiki).

## The crates

| crate | what it holds |
|---|---|
| [`crates/srr-core`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-core) | time (`Time`, `TICK_HZ = 70.086`), the output frame and the layout rules (`Framing`, [Any screen shape](Any-screen-shape)), the `Style`, and the `Effect` trait; no GPU |
| [`crates/srr-gpu`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-gpu) | the device, the render target, the output pass, the readback to the CPU, and the golden-image checks |
| [`crates/srr-music`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-music) | the port's music player, started where each part's music starts in the original; live playback with its clock, and WAV rendering for export |
| [`crates/srr-picture`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-picture) | smooth's hand-drawn pictures: the palette decode, the [sharp-pixel](Sharp-pixels) samplers, the stage, and the [replacement art](Replacement-art), embedded at build time |
| [`crates/srr-text`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-text) | the distance-field glyph builder that ALKU, CRED and ENDSCRL share; no GPU |
| [`effects/`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects) | one crate per part: `logos` holds BEGLOGO, JPLOGO and ENDLOGO, `credscrl` CRED and ENDSCRL, `sinfld` 3DSINFLD; `landscape` (ALKU's landscape, shared with U2A and PAM) and `visu` (the 3D engine of U2A and U2E) are shared |
| [`bins/remastered`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/bins/remastered) | the player: command line, window, menu, the demo's sequence, preloading and video export |

The original data and music in `assets/` and the pictures in `assets/art/` are compiled into
the executable, so it runs from anywhere with nothing beside it. Three crates of the port,
`sr-audio`, `sr-assets` and `sr-engine`, are git dependencies at a fixed tag.

## A part is an `Effect`

Each part implements one trait
([`crates/srr-core/src/effect.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-core/src/effect.rs)):

```rust
pub trait Effect<G: GpuContext> {
    fn prepare(&mut self, gpu: &G, frame: &Framing);
    fn render(&mut self, gpu: &G, target: &G::Target, t: &Time, frame: &Framing);
    fn duration(&self) -> Time;
    fn name(&self) -> &'static str;
}
```

The rule that shapes every part is in its documentation: **`render` is a pure function of `t`
and the frame**, plus the part's fixed data. Frames may be rendered in any order, for seeking
and for export, so nothing may build up from one frame to the next. Where the original kept
state from tick to tick (a particle simulation, a camera walking a path, a palette fading step by
step), the part either computes it in closed form from `t`, or replays the original's simulation
once, ahead of time, and looks the result up by tick. The size of the frame may also change on
any `render` (a window is resized), so size-dependent resources are made there, when needed.

A part joins the player with an entry in the registry
([`bins/remastered/src/registry.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/registry.rs)):
its `--part` name, its menu title, where its music starts (`srr_music::*_START`), and a function
that makes it in a style. The demo's run lists it with its place in the music
([`sequence.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/sequence.rs)
`RUN`).

## One frame, from the clock to the screen

**1. The time comes from the music.** In the window, the clock is the audio heard: the audio
callback reports how many samples it has played and how long until they reach the speaker, and
the clock extrapolates the latest report with wall time between reports, never stepping back
([`crates/srr-music/src/clock.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-music/src/clock.rs),
[`live.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-music/src/live.rs)).
So the pictures follow the music, whatever the display's refresh rate. Without audio
(`--no-audio`) the clock is the system clock. In an export, the time of frame `i` is exactly
`i / fps`.

**2. The sequence picks the part.** `Sequence::at(seconds)` returns the part on screen and its
own local time, with the same tick number the original's part would be at
([`bins/remastered/src/sequence.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/sequence.rs)).
Time is a real number of seconds; the original's tick, `seconds * 70.086`, is derived from it,
with a whole part and a fraction. Classic mostly uses the whole tick; smooth uses the fraction
too, which is how motion becomes continuous between the original's 70 Hz steps.

**3. The part renders** into the frame's render target
([`crates/srr-gpu/src/target.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-gpu/src/target.rs)):
linear-light `Rgba16Float` colour with 4 samples a pixel (`SAMPLES = 4`) and a `Depth32Float`
depth buffer, at the output's size. A part may draw multisampled and resolve, or draw straight
into the resolved picture; it records and submits its own GPU work.

**4. The output pass** turns the target into the display's format
([`crates/srr-gpu/src/tonemap.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-gpu/src/tonemap.rs),
[`tonemap.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-gpu/src/tonemap.wgsl)).
It is called the tonemap, but there is no tone curve: it clamps each value to 0-1 and encodes it
to sRGB in the shader. Doing the encode in the shader rather
than in the driver's sRGB hardware means the window, the export and the golden tests produce the
same bytes. It can add a dither first: noise of plus or minus one output step, triangular (the
sum of two interleaved-gradient-noise samples less one), the same on red, green and blue, which
shrinks toward pure black and white so that those stay exact. On an 8-bit output that turns a
slow gradient's bands into fine noise the eye averages away ([Smooth gradients](Smooth-gradients)).
In the window the dither is on for smooth and moves every frame (`--dither temporal`); exports
are not dithered unless `--dither` asks.

**5. Out to the screen or a file.** The player presents to a swapchain in `Fifo` mode, so
presenting waits for the display's vertical blank and the loop never spins. It prefers a 10-bit
surface where there is one (`--bit-depth`). An export reads the frame back to the CPU through the
same code the golden tests use, so an exported frame is exactly a tested frame.

## The player

- **The demo as one sequence.** The whole demo is a list of the 19 parts, each on the tick where
  its music reaches its place in the song. The music plays in three stretches, each one song
  played without a break as the original plays it, through one audio stream that switches songs
  at the exact sample. Where a part's own length and the song disagree, the song wins: a longer
  part is cut where the next one starts, a shorter one holds its last frame, as the original
  leaves its last screen up
  ([demo sequence spec §2](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-29-demo-sequence-design.md)).
- **The menu.** Esc stops the demo and shows a list of the parts, drawn with an 8x8 bitmap font;
  Enter plays the demo from the selected part on, the music starting at that part's place in its
  song. What the player does is a small state machine: playing, menu, or quitting
  ([`flow.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/flow.rs),
  [`menu.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/menu.rs)).
- **Preloading.** Making a part ready can take from a few milliseconds to over a second of CPU
  work (smooth ENDLOGO's is the longest), which would freeze the picture at a part boundary. So
  while one part plays, a worker thread makes the next one, prepares it at the picture's size and
  renders it once at its first tick; at the boundary the main thread only swaps it in. If it is
  not ready in time, the current part holds its last frame and the music plays on
  ([`preload.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/preload.rs)).

## Video export

`--export FILE` renders without a window
([`bins/remastered/src/export.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/export.rs)).
The music is rendered first, as a WAV, by the same player and the same music runs the window
plays. Then frame `i` is rendered at time `i / fps`, read back, and piped as raw RGBA to `ffmpeg`,
which encodes it and muxes the sound in; a writer thread and a ring of readback buffers keep the
GPU, the readback and the encoder working at the same time. `--frames DIR` writes numbered PNGs
and `audio.wav` instead, which is how the pictures on this wiki are made. Nothing in an export
depends on the wall clock, so the same command gives the same frames, and a test checks that it
does.

## In the code

- [`bins/remastered/src/main.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/main.rs)
  lists the player's modules, from the command line to the screen.
- [`crates/srr-core/src/lib.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-core/src/lib.rs)
  and each part's `src/lib.rs` open with a map of their modules.
- The foundation's design:
  [foundation and PLZPART spec](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md)
  (§2, §3); the run, the menu, preloading and export:
  [demo sequence spec](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-29-demo-sequence-design.md).
