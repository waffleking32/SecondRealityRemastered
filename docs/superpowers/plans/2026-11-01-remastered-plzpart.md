# Remastered Foundation and PLZPART Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A cross-platform player that renders a remastered PLZPART live, at any refresh rate and screen
shape, and exports it to 4K/120 fps video with the original music.

**Architecture:** A Cargo workspace.
- `srr-core`: pure time, cue and framing maths.
- `srr-music`: wraps the port's `sr-audio` for the live audio clock and the offline WAV.
- `srr-gpu`: the wgpu device, `Rgba16Float` targets, tonemap and readback.
- `effects/plzpart`: CPU data plus WGSL shaders.
- `bins/remastered`: the winit window loop, the menu, and export to ffmpeg.

Effects are pure functions of `Time` and `Framing`.

**Tech Stack:**
- Rust 1.99, edition 2024.
- wgpu 30.0.1, winit 0.30.13, cpal 0.18.2, pollster.
- clap 4, anyhow, png, font8x8.
- `sr-audio`, `sr-assets` and `sr-engine`, as git dependencies on SecondRealityRust at tag
  `v2026-10-31.0`.

**Spec:** `docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md`. Read it with this plan: §4
holds every PLZPART number.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`,
under `bins/secondreality/src/parts/plzpart/` (`tables.rs`, `plasma.rs`, `copper.rs`, `cube.rs`,
`raster.rs`, `release.rs`). The port is MIT-licensed and by the same author, so CPU-side code and
unit tests may be adapted from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does (for
example, a tick off by one around a drop's reset), the port wins. Fix the test, and say so in the
commit message.

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, on branch `main`, remote
  `origin` (private). Push, merge and tag only with the user's explicit go-ahead.
- **Git dependencies:** `{ git = "https://github.com/waffleking32/SecondRealityRust", tag = "v2026-10-31.0" }`
  for `sr-audio`, `sr-assets` and `sr-engine`. Use HTTPS, so CI needs no SSH key.
- **Versions:** pin every direct dependency with `=x.y.z` in `[workspace.dependencies]`, and
  commit `Cargo.lock`.
- **Music:** `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz,
  stereo, never altered.
- **Original tick rate:** `TICK_HZ = 70.086` (as `f64`). Cues stay integer ticks.
- **Never spin-wait.** Block on vsync, channels or condvars.
- **Building:** only one build at a time, because `target/` is shared. Do not create git
  worktrees.
- **Gate before each commit that touches code:**
  - `cargo test --workspace`: 0 failures, 0 warnings;
  - `cargo clippy --workspace --all-targets -- -D warnings`, and the same with `--release`.
- **Formatting:** run `cargo fmt` (the new repo is kept rustfmt-clean from the start).
- **Commit trailer:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **GPU tests** need an adapter.
  - On this host: Mesa Dozen on the RTX 3090 (Vulkan 1.2). In CI: lavapipe.
  - When no adapter is found, a GPU test prints `skipped: no adapter` and returns. It never
    fails for that reason, unless `SRR_REQUIRE_GPU=1` is set, which CI sets.
- **Golden images:** PNGs under `tests/golden/`.
  - `SRR_BLESS=1` rewrites them.
  - A comparison passes when ≤ 0.5% of pixels differ by more than 3/255 in any channel.

## Review Focus

1. **Window resized or minimised to 0×0, and portrait/landscape flips.** Rendering skips the
   zero-sized frame and reconfigures the surface; no wgpu validation panic. Test in Task 9.
2. **No audio output device, or cpal fails to build a stream.** The player prints one warning and
   runs on the system clock, with the music silent. Test in Task 3.
3. **ffmpeg missing, or exiting early (bad codec, disk full).** Export fails with a clear error
   naming ffmpeg and its stderr tail, exits non-zero, and does not hang on a full pipe. Test in
   Task 10.
4. **Export sizes that are odd or not multiples of 64**, e.g. `1081x1921`. The readback row
   padding (256-byte alignment) is stripped. Odd sizes are refused for yuv420 codecs, with a
   message suggesting an even size. Test in Task 10.
5. **Live clock at the part's end, and audio underruns.** `t` never goes backwards and clamps at
   the effect's duration. The last frame holds until ESC, as in the port. Test in Task 3.

---

### Task 1: Workspace, repo files and `srr-core`

**Files:**
- Create: `Cargo.toml` (workspace, `resolver = "3"`, `[workspace.dependencies]`), `rust-toolchain.toml` (`channel = "1.99"`), `.gitignore` (`/target`, `/out`), `LICENSE` (MIT, "Copyright (c) 2026 Eric Webster"), `README.md` (one paragraph plus a build line), `CLAUDE.md` (the Global Constraints above, as working rules)
- Create: `assets/MAIN/MUSIC0.S3M`, `assets/MAIN/MUSIC1.S3M`, `assets/MAIN/DATA/PLZPART.EXE`, `assets/PLZPART/{PSINI,LSINI4,LSINI16,PTAU}.INC`, copied byte for byte from the port's `assets/`, plus `assets/PROVENANCE.md` (source path, public domain under the Unlicense, SHA-256 of each file)
- Create: `crates/srr-core/Cargo.toml`, `crates/srr-core/src/{lib.rs,time.rs,framing.rs,effect.rs}`
- Test: unit tests in each module

**Interfaces:**
- Produces:
  - `srr_core::TICK_HZ: f64 = 70.086`
  - `srr_core::Time { pub seconds: f64 }`, with:
    - `fn ticks(&self) -> f64` (= `seconds * TICK_HZ`);
    - `fn from_ticks(t: f64) -> Time`;
    - `fn whole_tick(&self) -> i64` (floor);
    - `fn tick_fraction(&self) -> f64`.
  - `srr_core::cue_seconds(tick: i64) -> f64`
  - `srr_core::Framing { pub width: u32, pub height: u32 }`, with:
    - `fn aspect(&self) -> f64`;
    - `fn is_portrait(&self) -> bool` (`height > width`);
    - `fn match_reference(&self, ref_w: f64, ref_h: f64) -> (f64, f64)`;
    - `fn fit_inside(&self, ref_w: f64, ref_h: f64) -> (f64, f64)`.
  - `srr_core::Effect` is the trait from spec §2. It is generic over the GPU context, to keep
    srr-core GPU-free:

    ```rust
    pub trait GpuContext { type Target; }
    pub trait Effect<G: GpuContext> {
        fn prepare(&mut self, gpu: &G, frame: &Framing);
        fn render(&mut self, gpu: &G, target: &G::Target, t: &Time, frame: &Framing);
        fn duration(&self) -> Time;
        fn name(&self) -> &'static str;
    }
    ```

  - `srr_core::Style`: a `FromStr` enum for `smooth|classic`. Unknown names are refused, and the
    error lists the valid names.

Framing semantics:
- `match_reference(ref_w, ref_h)` returns the visible extent, in reference units, for the
  spec's plasma rule. Landscape (and square) keeps the height: `(ref_h * aspect, ref_h)`.
  Portrait keeps the width: `(ref_w, ref_w / aspect)`.
- `fit_inside(ref_w, ref_h)` returns the smallest extent that contains `ref_w × ref_h` at the
  output aspect.

- [ ] **Step 1: Create the workspace and repo files listed above.** Copy the assets and record
  their hashes in PROVENANCE.md. Run `cargo metadata --format-version 1 >/dev/null`. Expected:
  exit 0.
- [ ] **Step 2: Write the failing tests** in `time.rs` and `framing.rs`:

```rust
#[test] fn a_cue_tick_converts_to_seconds_at_70_086_hz() {
    assert!((cue_seconds(2641) - 2641.0 / 70.086).abs() < 1e-12);
    assert_eq!(Time::from_ticks(975.5).whole_tick(), 975);
    assert!((Time::from_ticks(975.5).tick_fraction() - 0.5).abs() < 1e-9);
}
#[test] fn landscape_keeps_the_reference_height_and_portrait_the_width() {
    let w = Framing { width: 3840, height: 2160 }.match_reference(320.0, 280.0);
    assert!((w.1 - 280.0).abs() < 1e-9 && (w.0 - 280.0 * 16.0 / 9.0).abs() < 1e-9);
    let p = Framing { width: 2160, height: 3840 }.match_reference(320.0, 280.0);
    assert!((p.0 - 320.0).abs() < 1e-9 && (p.1 - 320.0 * 16.0 / 9.0).abs() < 1e-9);
}
#[test] fn fit_inside_contains_the_4_3_frame_at_any_aspect() {
    for (w, h) in [(3840, 2160), (2160, 3840), (1024, 768), (1081, 1921)] {
        let (ew, eh) = Framing { width: w, height: h }.fit_inside(4.0, 3.0);
        assert!(ew >= 4.0 - 1e-9 && eh >= 3.0 - 1e-9);
        assert!((ew / eh - w as f64 / h as f64).abs() < 1e-9);
        assert!((ew - 4.0).abs() < 1e-9 || (eh - 3.0).abs() < 1e-9);
    }
}
#[test] fn style_names_parse_and_unknown_ones_list_the_choices() {
    assert_eq!("classic".parse::<Style>().unwrap(), Style::Classic);
    let e = "neon".parse::<Style>().unwrap_err().to_string();
    assert!(e.contains("smooth") && e.contains("classic"));
}
```

- [ ] **Step 3:** Run `cargo test -p srr-core`. Expected: FAIL to compile, because the items are
  undefined.
- [ ] **Step 4: Implement** the items in the Interfaces block.
- [ ] **Step 5:** Run `cargo test -p srr-core`, then the gate. Expected: all pass, with no
  warnings.
- [ ] **Step 6: Commit:** `git add -A && git commit -m "Workspace, assets and srr-core time/framing"`.

### Task 2: `srr-music`, the deterministic music and offline WAV

**Files:**
- Create: `crates/srr-music/Cargo.toml` (deps: `sr-audio`, `sr-engine`), `crates/srr-music/src/{lib.rs,song.rs,wav.rs}`
- Test: unit tests in `song.rs`, `wav.rs`

**Interfaces:**
- Consumes, from `sr-audio`:
  - `Song::named("MUSIC1")`, `Song::decode(&[u8])`;
  - `Player::new(Module, PlayerOptions)`;
  - `play_song(u8)`, `poll()`, `take_samples(&mut [i16]) -> usize`;
  - `state() -> Position`, `zplus() -> i32`, `pending_samples()`.
- Consumes, from `sr-engine`: `music::musplus_from(zplus: i32, row: i32) -> i32`.
- Produces:
  - `srr_music::Start { pub song: &'static str, pub order: u8, pub pre_roll: u32, pub tick_offset: i64 }`,
    and `pub const PLZPART_START: Start`.
  - `srr_music::Music`, which owns a `Player`, with:
    - `fn new(module_bytes: &[u8], start: &Start) -> anyhow::Result<Music>`;
    - `fn poll(&mut self)`;
    - `fn polls(&self) -> u64`;
    - `fn effect_tick(&self) -> i64` (= `polls as i64 - tick_offset`);
    - `fn position(&self) -> (u8, u8)` (the published order and row);
    - `fn musplus(&self) -> i32`;
    - `fn drain(&mut self, out: &mut Vec<i16>)`, which appends everything pending.
  - `srr_music::SAMPLE_RATE: u32 = 48_000`
  - `srr_music::render_wav(module_bytes: &[u8], start: &Start, seconds: f64, path: &Path) -> anyhow::Result<u64>`.
    It returns the frames written, which equal `round(seconds * 48000)` exactly. The last poll's
    excess is trimmed.
  - `srr_music::wav::write_header` and `finish`: a 16-bit PCM stereo writer.

What the fields mean:
- `pre_roll` is the number of polls applied in `new` right after `play_song`. For PLZPART it is
  8, from the spec.
- `tick_offset` maps polls to the effect's tick, so that effect tick 0 matches the port's part
  frame 0. It is determined in Step 3 and recorded in `PLZPART_START` with a comment.

- [ ] **Step 1: Write the failing tests.**

```rust
// The port's `--part plzpart --headless --positions` run (measured 2026-11-01) publishes
// these positions at these part ticks; the remaster's effect tick must line up with them.
const ANCHORS: [(i64, (u8, u8)); 4] = [(10, (62, 1)), (975, (63, 56)), (2641, (68, 13)), (4642, (75, 60))];
#[test] fn effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC1, &PLZPART_START).unwrap();
    for (tick, pos) in ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_cube_gate_and_exit_read_musplus() {
    let mut m = Music::new(MUSIC1, &PLZPART_START).unwrap();
    while m.effect_tick() < 2641 { m.poll(); }
    assert!(m.musplus() >= 13);
    while m.effect_tick() < 4642 { m.poll(); }
    assert_eq!(m.musplus(), -4);
}
#[test] fn render_wav_is_exact_in_length_and_deterministic() {
    let (a, b) = (tmp("a.wav"), tmp("b.wav"));
    assert_eq!(render_wav(MUSIC1, &PLZPART_START, 2.0, &a).unwrap(), 96_000);
    render_wav(MUSIC1, &PLZPART_START, 2.0, &b).unwrap();
    assert_eq!(std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap());
    assert_eq!(std::fs::metadata(&a).unwrap().len(), 44 + 96_000 * 4);
}
```

  `MUSIC1` is `include_bytes!("../../../assets/MAIN/MUSIC1.S3M")`. `tmp` makes a path in a per-test
  directory under `env!("CARGO_TARGET_TMPDIR")`, or `std::env::temp_dir()` for unit tests, with
  the test's name in it.
- [ ] **Step 2:** Run `cargo test -p srr-music`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try values from 0 to 20 and take the one
  for which all four anchors match. Expect a small number near the 10-poll publish lag. If no
  value fits all four, stop and report. Do not loosen the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: deterministic music, PLZPART anchors, WAV render".

### Task 3: `srr-music` live output and the audio clock

**Files:**
- Create: `crates/srr-music/src/{clock.rs,live.rs}` (add `cpal = "=0.18.2"`)
- Test: unit tests in `clock.rs`; `live.rs` has a `#[ignore]` smoke test

**Interfaces:**
- Produces:
  - `srr_music::Clock`, the smoothing logic, which is pure and testable. It has:
    - `fn new(duration: f64) -> Clock`;
    - `fn observe(&mut self, audio_seconds: f64, wall: std::time::Instant)`;
    - `fn now(&mut self, wall: Instant) -> f64`.
  - `srr_music::Live`, with:
    - `fn start(music: Music, duration: f64) -> Live`;
    - `fn time(&self) -> f64`;
    - `fn has_audio(&self) -> bool`.

How `Clock` behaves:
- `now` returns the last observed audio time plus the wall time since then, at rate 1.0. It is
  monotonic: it never returns less than the previous call. It is clamped to `[0, duration]`.
- When an observation is behind the extrapolation, `now` holds still until the audio catches up,
  rather than stepping back.

How `Live` behaves:
- A cpal output stream (f32 or i16, 48 kHz stereo; if the device refuses 48 kHz, take its default
  config and report it as an error) pulls from a ring buffer.
- An audio thread owns `Music` and keeps the ring at about 50 ms ahead. It blocks on a condvar
  that the callback signals, and never spins.
- The callback counts the frames played, minus the output latency from cpal's
  `OutputCallbackInfo` timestamps, and publishes that as `audio_seconds` through an atomic.
- If no device or stream can be built, `Live` prints one line, `audio: <reason>; running
  silent`, and its clock runs on wall time alone.

- [ ] **Step 1: Write the failing tests** in `clock.rs`:

```rust
#[test] fn the_clock_advances_with_wall_time_between_observations() { /* observe(1.0, t0); now(t0+10ms) ≈ 1.010 */ }
#[test] fn the_clock_never_steps_backwards_when_audio_lags() {
    // observe(1.0,t0); now(t0+20ms)=1.020; observe(1.005, t0+20ms); now(t0+21ms) >= 1.020
}
#[test] fn the_clock_clamps_at_the_duration() { /* new(2.0); observe(1.99,t0); now(t0+1s) == 2.0 */ }
#[test] fn without_observations_the_clock_runs_on_wall_time_from_zero() { /* now(t0)=0; now(t0+0.5s)≈0.5 */ }
```

  Write each body as its comment states, with a tolerance of 1e-6.
- [ ] **Step 2:** Run `cargo test -p srr-music clock`. Expected: FAIL.
- [ ] **Step 3: Implement** `Clock`, then `Live`.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
  `cargo test -p srr-music -- --ignored live` plays 2 s of PLZPART's music on this host (WSLg
  PulseAudio). Expected: it is audible, or prints the "running silent" line. Either way the test
  passes.
- [ ] **Step 5: Commit:** "srr-music: live cpal output and monotonic audio clock".

### Task 4: `srr-gpu`, the device, targets, tonemap and readback

**Files:**
- Create: `crates/srr-gpu/Cargo.toml` (wgpu, pollster, srr-core), `crates/srr-gpu/src/{lib.rs,device.rs,target.rs,tonemap.rs,tonemap.wgsl,readback.rs}`
- Test: `crates/srr-gpu/tests/headless.rs`

**Interfaces:**
- Produces:
  - `srr_gpu::Gpu { pub device: wgpu::Device, pub queue: wgpu::Queue, pub adapter_info: wgpu::AdapterInfo }`,
    with:
    - `fn headless() -> anyhow::Result<Gpu>` (`compatible_surface: None`, power preference
      High);
    - `fn for_surface(instance: &wgpu::Instance, surface: &wgpu::Surface) -> anyhow::Result<Gpu>`.
  - `impl srr_core::GpuContext for Gpu { type Target = Target; }`
  - `srr_gpu::Target`, with:
    - `fn new(gpu: &Gpu, width: u32, height: u32, samples: u32) -> Target`;
    - `pub view: wgpu::TextureView`, an `Rgba16Float` RENDER_ATTACHMENT | TEXTURE_BINDING view;
    - `pub msaa_view: Option<wgpu::TextureView>` and `pub depth_view: wgpu::TextureView`, used by
      the cube;
    - `fn width()` and `fn height()`.
  - `srr_gpu::Tonemap`, with:
    - `fn new(gpu: &Gpu, out_format: wgpu::TextureFormat) -> Tonemap`;
    - `fn run(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, src: &Target, dst: &wgpu::TextureView, dither: bool)`.
    It does linear to sRGB, a clamp, and an optional 4×4 ordered dither of ±0.5/255 (the classic
    look).
  - `srr_gpu::Readback`, a ring of 4 `MAP_READ` buffers, with:
    - `fn new(gpu: &Gpu, width: u32, height: u32) -> Readback`;
    - `fn submit(&mut self, gpu: &Gpu, enc: wgpu::CommandEncoder, src: &wgpu::Texture, frame: u64)`;
    - `fn next_ready(&mut self, gpu: &Gpu, block: bool) -> Option<(u64, Vec<u8>)>`, which returns
      tightly packed RGBA8 with the 256-byte row padding removed, in submit order.
  - `srr_gpu::render_to_rgba(gpu, w, h, f: impl FnOnce(&mut wgpu::CommandEncoder, &Target)) -> Vec<u8>`,
    a one-shot helper for tests: render, tonemap to `Rgba8UnormSrgb`, read back.
  - `srr_gpu::golden::check(name: &str, w: u32, h: u32, rgba: &[u8])`. It blesses with
    `SRR_BLESS=1`, and otherwise compares within the global tolerance and panics with the share
    of differing pixels.
  - `srr_gpu::require_adapter() -> Option<Gpu>`, which carries the skip policy from the Global
    Constraints.

- [ ] **Step 1: Write the failing tests** in `tests/headless.rs`:

```rust
#[test] fn a_cleared_target_reads_back_as_its_srgb_colour() {
    let Some(gpu) = require_adapter() else { return };
    let px = render_to_rgba(&gpu, 64, 36, |enc, t| clear(enc, t, [0.5, 0.0, 1.0, 1.0]));
    assert_eq!(px.len(), 64 * 36 * 4);
    assert_eq!(&px[..4], &[188, 0, 255, 255]); // linear 0.5 -> sRGB 188
}
#[test] fn readback_strips_row_padding_at_awkward_widths() {
    let Some(gpu) = require_adapter() else { return };
    for (w, h) in [(1081, 3), (65, 2), (1, 1)] {
        let px = render_to_rgba(&gpu, w, h, |enc, t| clear(enc, t, [1.0, 1.0, 1.0, 1.0]));
        assert_eq!(px.len(), (w * h * 4) as usize);
        assert!(px.iter().all(|&b| b == 255));
    }
}
#[test] fn the_ring_returns_frames_in_submit_order() { /* submit frames 0..10 with distinct clears; collect next_ready(block=true); indices are 0..10 in order */ }
```

  `clear` is a small test helper that begins and ends a render pass with `LoadOp::Clear`.
- [ ] **Step 2:** Run `cargo test -p srr-gpu`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Use `wgpu::Instance` with `Backends::PRIMARY`. Log `adapter_info`
  once to stderr in tests, so the backend in use is visible (expect "Dozen" on this host).
- [ ] **Step 4:** Run `cargo test -p srr-gpu`, then the gate. Expected: pass, and the log shows
  the RTX 3090 adapter.
- [ ] **Step 5: Commit:** "srr-gpu: headless device, float targets, tonemap, readback ring".

### Task 5: PLZPART plasma, the CPU side

**Files:**
- Create: `effects/plzpart/Cargo.toml` (srr-core, srr-gpu, sr-assets, bytemuck), `effects/plzpart/src/{lib.rs,tables.rs,palette.rs,timeline.rs}`
- Test: unit tests in each module

**Interfaces:**
- Produces:
  - `tables::{psini, lsini4, lsini16}(a: f64) -> f64`: the analytic forms in spec §4, continuous
    in `a`, with period 4096.
  - `palette::Palettes`, built once, with:
    - `fn build() -> Palettes`;
    - `fn target(&self, n: usize) -> [[f32; 3]; 256]`, the 6-bit target colours divided by 63,
      for pals[0..3].
  - `palette::fade(n: usize, step: u32, style: Style) -> [[f32; 3]; 256]`:
    - `step` is the fade step, counted from the fade's start;
    - pals[0] has 127 steps and fades from white; the others have 31 and fade from black;
    - `Classic` replays the original 8.8 accumulator, including the leftover fraction carried
      across a switch;
    - `Smooth` is a straight linear interpolation.
  - `timeline::PlasmaState { pub palette: [[f32;3];256], pub k: [f64;4], pub l: [f64;4], pub top_line: f64, pub swap_phase: u32 }`
    and `timeline::plasma_at(ticks: f64, style: Style) -> Option<PlasmaState>`:
    - `None` from tick 2591 on, when the plasma has ended;
    - `top_line` is the plasma's top in original lines: 60 at rest, rising to 404 in a drop;
    - fractional ticks interpolate `top_line`, the parameters and the palette between whole
      ticks.
  - `timeline::{SWITCHES: [i64; 3] = [975, 2010, 2527], PLASMA_END: i64 = 2591, CUBE_START: i64 = 2641, CUBE_LAST: i64 = 4642}`

Adapt `build_pals` from the port's `copper.rs:33-95`, the `fadepal`/`do_drop` stepping from
`copper.rs:244-273`, and `INITTABLE` from `plasma.rs:49-56`. The drop and fade schedule follows
spec §4 exactly: step n falls at tick T+n−2, and the segment-0 origin is tick −68.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn analytic_tables_match_the_shipped_inc_files_when_truncated() {
    // parse assets/PLZPART/{PSINI,LSINI4,LSINI16}.INC (the port's tables.rs shows the format)
    // compare (f(a) as i64) == table[a] for every a; allowed mismatches: psini 3, lsini4 2, lsini16 2
}
#[test] fn parameters_at_the_reference_keyframe() {
    // spec §4: segment 0 walks from tick -68; at tick 277 that is 345 walks
    let s = plasma_at(277.0, Style::Smooth).unwrap();
    assert_eq!(s.l, [(1000-345*1) & 4095, (2000-345*2) & 4095, (3000+345*2) & 4095, (4000+345*3) & 4095].map(|v| v as f64));
    assert_eq!(s.k, [(3500-345*3) & 4095, (2300-345*2) & 4095, (3900+345) & 4095, (3670+345*2) & 4095].map(|v| v as f64));
}
#[test] fn a_drop_falls_from_line_60_and_resets_at_step_65() {
    let t = 975.0;
    assert_eq!(plasma_at(t - 1.0, Style::Classic).unwrap().top_line, 60.0);
    assert_eq!(plasma_at(t + 62.0, Style::Classic).unwrap().top_line, 60.0 + 344.0);
    assert_eq!(plasma_at(t + 63.0, Style::Classic).unwrap().top_line, 60.0); // reset at step 65
    assert_eq!(plasma_at(t + 63.0, Style::Classic).unwrap().l, [1000.0, 2000.0, 4000.0, 4000.0]); // INITTABLE[1]
}
#[test] fn the_plasma_ends_at_2591() { assert!(plasma_at(2590.0, Style::Smooth).is_some()); assert!(plasma_at(2591.0, Style::Smooth).is_none()); }
#[test] fn the_first_fade_runs_from_white_over_127_steps() {
    assert!(fade(0, 0, Style::Smooth).iter().all(|c| c.iter().all(|&v| v == 1.0)));
    assert_eq!(fade(0, 127, Style::Smooth), Palettes::build().target(0));
}
#[test] fn the_classic_fade_matches_the_ports_accumulator() { /* adapt the port's fade test(s) in copper.rs */ }
#[test] fn the_swap_phase_alternates_every_tick() { assert_ne!(plasma_at(100.0, Style::Classic).unwrap().swap_phase, plasma_at(101.0, Style::Classic).unwrap().swap_phase); }
```

  The `top_line` value 60 + 344 at T+62 follows from spec §4: `offset(64) = ⌊⌊64²/4⌋·43/128⌋ = 344`.
  If the port's `dtau` table disagrees, the port wins: correct the spec line and say so in the
  commit.
- [ ] **Step 2:** Run `cargo test -p plzpart`. Expected: FAIL.
- [ ] **Step 3: Implement** the Interfaces items.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "plzpart: tables, palettes, fades and plasma timeline".

### Task 6: PLZPART plasma shader

**Files:**
- Create: `effects/plzpart/src/{plasma.rs,plasma.wgsl}`
- Test: `effects/plzpart/tests/plasma_golden.rs`, plus `tests/golden/plasma-*.png` (blessed)

**Interfaces:**
- Consumes: `PlasmaState`, `Framing::match_reference`, `Target`, `Gpu`, `golden::check`.
- Produces: `plasma::PlasmaPass`, with:
  - `fn new(gpu: &Gpu) -> PlasmaPass`;
  - `fn draw(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, state: &PlasmaState, frame: &Framing, style: Style)`.

The shader:
- A full-screen triangle. The uniforms are `k`, `l`, `top_line`, `swap_phase`, the visible extent
  and the style; the palette is a 256-entry storage buffer.
- Each pixel maps to original coordinates `r` (byte column, 4 px each) and `y` (line, with the
  plasma's first line at `top_line`), centred so that the original's 320×280 view sits mid-screen.
  The visible extent comes from `match_reference(320.0, 280.0)`, in pixels of the 320-wide
  original.
- Above `top_line` (during a drop) the screen is black.
- The value is `v` from spec §4, using the analytic tables, modulo 256.
- `Classic`:
  - the palette entry is `floor(v)`;
  - the checkerboard picks k or l per original pixel cell by `(cell_x + cell_y + swap_phase) & 1`.
- `Smooth`:
  - the palette is read at `v` by linear interpolation, wrapping from 255 to 0;
  - the k and l colours are averaged.

- [ ] **Step 1: Write the failing golden tests.** Render 320×180 and 180×320 frames at ticks 300
  (plasma), 1000 (mid-drop) and 1100 (the second palette, fading), in both styles: 12 images,
  each through `golden::check("plasma-{tick}-{style}-{w}x{h}", ...)`. Add one assertion that
  needs no golden: at tick 1000, the top rows of the image are black (the drop has moved the
  plasma down).
- [ ] **Step 2:** Run `cargo test -p plzpart --test plasma_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `PlasmaPass`. Then run once with `SRR_BLESS=1` and **look at every
  blessed PNG** (Read the image files). They must show the plasma's coloured bands, a black upper
  area mid-drop, and portrait showing more plasma vertically. Only then commit them.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "plzpart: plasma shader with smooth and classic styles".

### Task 7: PLZPART cube, the CPU side

**Files:**
- Create: `effects/plzpart/src/{spline.rs,cube_model.rs}`
- Test: unit tests in each

**Interfaces:**
- Consumes: `sr_assets::exe::unpack(&[u8]) -> Result<LoadImage, AssetError>`, and
  `assets/MAIN/DATA/PLZPART.EXE`.
- Produces:
  - `spline::Path`, with:
    - `fn load(exe: &[u8]) -> anyhow::Result<Path>`, which reads 136 × 8 `i16` words at image
      offset 0x13894;
    - `fn at(&self, f: f64) -> Camera`, at control-point position `p = 4 + f/64`, using points
      `⌊p⌋..⌊p⌋+3`.
  - `spline::Camera { pub rot: [f64; 3], pub offset: [f64; 3], pub light: [f64; 2] }`. The angles
    are in radians, converted from 13-bit units (8,192 per turn) after interpolation.
  - `cube_model::Face { pub corners: [usize; 4], pub band: usize, pub normal: [f64; 3] }`, and
    `cube_model::FACES: [Face; 6]`, `cube_model::VERTICES: [[f64; 3]; 8]`. These are adapted from
    the port's `cube.rs`.
  - `cube_model::shade(camera: &Camera, face: &Face) -> f64`: the spec's
    `s = (ls·n)/250000 + 32`, clamped to 0..64.
  - `cube_model::bands() -> [[[f32; 3]; 64]; 3]`, adapted from the port's band palettes.
  - `cube_model::cube_at(ticks: f64) -> Option<CubeState>`. It is `None` outside
    `CUBE_START+1..=CUBE_LAST`, with `f = ticks − 2641`.
  - `cube_model::CubeState { pub camera: Camera, pub ripple_row: f64, pub shades: [f64; 6] }`.
  - `cube_model::project_constants() -> (f64, f64)`, the horizontal and vertical fields of view in
    radians, derived from `x·256/z + 160` on 320 pixels and `y·142/z + 66` on 134 rows shown as
    200 lines.

Which spline evaluation to adapt:
- Adapt the port's `getspl` (cube.rs) and its test `getspl_interpolates_the_release_camera_spline_at_the_keyframes`.
- The remaster evaluates the spline at fractional `f`. At whole `f` it must equal the port's
  integer result within 1 unit (the port truncates).

- [ ] **Step 1: Write the failing tests:**
  - `the_spline_loads_136_points_from_the_release_exe`;
  - `the_spline_matches_the_ports_getspl_at_whole_frames`, which adapts the port's keyframe
    test, with tolerance 1 unit before radian conversion;
  - `the_spline_is_continuous_between_frames`: `at(f + 0.5)` lies between `at(f)` and `at(f+1)`
    for f in 0..2000 step 97, per component, taking the angle wrap into account;
  - `cube_runs_from_2642_to_4642`;
  - `shade_stays_in_0_to_64`, over every face, for f in 0..2001.
- [ ] **Step 2:** Run `cargo test -p plzpart spline cube_model`. Expected: FAIL.
- [ ] **Step 3: Implement** the Interfaces items.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "plzpart: release camera spline and cube model".

### Task 8: PLZPART cube shader and the `Plzpart` effect

**Files:**
- Create: `effects/plzpart/src/{cube.rs,cube.wgsl,effect.rs}`
- Test: `effects/plzpart/tests/cube_golden.rs`, plus `tests/golden/cube-*.png`

**Interfaces:**
- Consumes: `CubeState`, `bands()`, `project_constants()`, `Framing::fit_inside`, `Target` (MSAA 4,
  depth), and `PlasmaPass` from Task 6.
- Produces:
  - `plzpart::Plzpart`, with:
    - `fn new(style: Style) -> Plzpart`;
    - `impl Effect<Gpu>`, with `duration() = Time::from_ticks(4643.0)` and
      `name() = "plzpart"`.
  - `render` chooses the plasma for ticks below 2591, black for 2591–2641, and the cube for
    2642–4642. It holds the cube's last frame after that.

The cube shader:
- Vertex: a model-view-projection from `Camera`, with the field of view from
  `project_constants()`. The projection is widened to `fit_inside(4.0, 3.0)` of the output
  aspect.
- Fragment, per pixel in face texture space (0..64 per axis, perspective-correct through the
  interpolated UV):
  - `texel = sini[(4y + sini[2x]) & 511]/4 + 32`, with `sini` analytic as in the port's
    `cube.rs` texture code;
  - plus the ripple from spec §4;
  - the colour is `band[face][texel] · s/64`. `Classic` takes the nearest texel and the nearest
    band entry; `Smooth` filters bilinearly and interpolates between band entries.
- Render into the MSAA target, resolve, then tonemap.

- [ ] **Step 1: Write the failing golden tests.** Render ticks 2700, 3500 and 4600 at 320×180
  and 180×320, in both styles. Add one assertion that needs no golden: at tick 2620 (between the
  parts) the frame is entirely black.
- [ ] **Step 2:** Run `cargo test -p plzpart --test cube_golden`. Expected: FAIL.
- [ ] **Step 3: Implement.** Bless, then **look at every PNG**. Each must show a textured cube
  with three distinct colour bands across its visible faces, fully on screen in both shapes.
  Compare by eye with the port's frames at the same ticks: `secondreality --part plzpart
  --headless --dump-frames 2700,3500,4600 --dump-dir <scratch>`. The pose and the colours should
  correspond. Then commit.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "plzpart: cube shader and the Plzpart effect".

### Task 9: `bins/remastered`, the live player

**Files:**
- Create: `bins/remastered/Cargo.toml` (winit, clap, font8x8, all crates), `bins/remastered/src/{main.rs,cli.rs,registry.rs,app.rs,menu.rs,assets.rs}`
- Test: unit tests in `cli.rs`, `app.rs`, `menu.rs`

**Interfaces:**
- Consumes: everything above. `Live::start`, `Clock`, `Gpu::for_surface`, `Tonemap`, `Plzpart`.
- Produces:
  - `cli::Cli` (clap derive), with:
    - `--part <name>`;
    - `--aspect <16:9|9:16|4:3|W:H>` (default 16:9);
    - `--fullscreen`;
    - `--style <smooth|classic>` (default smooth);
    - `--no-audio`;
    - `--export <file>`, `--size <WxH>` (default 3840x2160), `--fps <N>` (default 120),
      `--codec <name>`, `--crf <N>`;
    - `--frames <dir>`.
  - `registry::EFFECTS: &[EffectEntry]`, where `EffectEntry { name, title, music: Start, make: fn(Style) -> Box<dyn Effect<Gpu>> }`.
    It has one entry, plzpart.
  - `assets::{MUSIC1, PLZPART_EXE}`, as `include_bytes!` statics.
  - `app::window_size(aspect: (u32, u32), monitor: (u32, u32)) -> (u32, u32)`: the largest size
    at that aspect within 80% of the monitor's logical size.
  - `app::surface_config_for(width: u32, height: u32) -> Option<(u32, u32)>`. It returns `None`
    for any zero dimension, so the frame is skipped.

How the player behaves:
- A winit `ApplicationHandler`. The window opens at `window_size`, or fullscreen with
  `--fullscreen`. Rendering uses the physical size.
- The surface uses `PresentMode::Fifo` and `desired_maximum_frame_latency = 2`, with an sRGB
  format.
- Each `RedrawRequested` gets `t` from `Live`, renders the effect into a `Target` at the surface
  size, tonemaps, presents, and requests the next redraw.
- When the effect ends, its last frame holds. ESC ends the effect, and returns to the menu if one
  was shown, else quits.
- The menu appears with no `--part`. It is a list of `EFFECTS` titles drawn from `font8x8` into a
  CPU RGBA image, uploaded and scaled to the window. Up and Down choose, Enter plays, ESC quits.
- An unknown `--part` is refused, and the error lists the names.

- [ ] **Step 1: Write the failing tests:**
  - `cli_parses_sizes_and_aspects`: `"3840x2160"` gives `(3840, 2160)`; `"9:16"` gives `(9, 16)`;
    `"0x10"` is refused.
  - `an_unknown_part_lists_the_names`.
  - `window_size_keeps_aspect_within_the_monitor`: `(16,9)` on `(1920,1080)` gives
    `(1536, 864)`; `(9,16)` on `(1920,1080)` gives `(486, 864)`.
  - `a_zero_sized_surface_is_skipped`: `surface_config_for(0, 720)` is `None`, and
    `surface_config_for(1280, 0)` is `None`.
  - `the_menu_moves_and_wraps`: a pure `MenuState`, where Down from the last item goes to the
    first.
- [ ] **Step 2:** Run `cargo test -p remastered`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then run
  `cargo run --release -p remastered -- --part plzpart`. On WSLg a window should open, play the
  plasma with music, and close on ESC. Also try `--aspect 9:16`. Smoothness at 120 Hz is checked
  by the user on a native desktop; note that in the report.
- [ ] **Step 5: Commit:** "remastered: live player, menu and CLI".

### Task 10: Export

**Files:**
- Create: `bins/remastered/src/export.rs`
- Test: unit tests in `export.rs`; `bins/remastered/tests/export.rs`

**Interfaces:**
- Consumes: `Gpu::headless`, `Readback`, `Tonemap`, `render_wav`, `Plzpart`.
- Produces:
  - `export::Job { pub size: (u32, u32), pub fps: u32, pub style: Style, pub codec: Option<String>, pub crf: Option<u32>, pub out: Output }`,
    with `enum Output { Video(PathBuf), Frames(PathBuf) }`.
  - `export::run(job: &Job, entry: &EffectEntry) -> anyhow::Result<u64>`, which returns the frames
    written.
  - `export::ffmpeg_args(job: &Job, wav: &Path, encoders: &str) -> anyhow::Result<Vec<String>>`,
    a pure function:
    - input: `-f rawvideo -pix_fmt rgba -s WxH -r FPS -i -` and the WAV;
    - output: `-pix_fmt yuv420p`, `-shortest`, and the codec;
    - the codec is `hevc_nvenc` when `encoders` (the output of `ffmpeg -hide_banner -encoders`)
      lists it, else `libx264`; `--codec` overrides it;
    - the quality flag is `-cq` for nvenc and `-crf` for x264 and x265, defaulting to 18.
  - `export::frame_count(duration_s: f64, fps: u32) -> u64` = `ceil(duration * fps)`.

How export runs:
- Frame i renders at `t = i / fps` exactly.
- The WAV is rendered first, by `render_wav`, into a temporary file next to the output.
- A writer thread sends frames from `Readback` to ffmpeg's stdin through a bounded channel of 4.
- A broken pipe, or ffmpeg exiting non-zero, gives `anyhow` errors that quote ffmpeg's last 20
  stderr lines.
- An ffmpeg missing from PATH gives "ffmpeg not found on PATH (needed for --export; use --frames
  to write PNGs instead)".
- With an odd width or height and a yuv420 codec, export refuses before rendering:
  "yuv420 needs even dimensions; try WxH".
- `Output::Frames` writes `NNNNNN.png`, plus `audio.wav`, and needs no ffmpeg.
- The CLI prints progress (frames done, fps) once a second to stderr.

- [ ] **Step 1: Write the failing tests:**
  - Unit tests:
    - `nvenc_is_chosen_when_listed`;
    - `x264_otherwise`;
    - `an_explicit_codec_wins`;
    - `odd_sizes_are_refused_for_yuv420` (`1081x1921` gives an error naming `1080x1920` or
      `1082x1922`);
    - `frame_count_rounds_up`: `frame_count(66.24, 120)` is 7949.
  - `tests/export.rs`:
    - `exporting_frames_writes_every_frame_and_the_audio`: a 2-second job, written as PNG frames
      at 160×90, 30 fps. Expect 60 PNGs, each 160×90, and `audio.wav` of `44 + 96000*4` bytes. It
      uses a test-only `--duration` cap (`Job.limit_seconds: Option<f64>`).
    - `a_missing_ffmpeg_is_reported`: with `PATH` set to an empty directory, the video export
      returns the "ffmpeg not found" error.
    - `a_video_export_produces_a_playable_file`. It runs only when ffmpeg is on PATH: a 1-second
      320×180 export, after which `ffprobe` reports 30 frames and one audio stream.
- [ ] **Step 2:** Run `cargo test -p remastered export`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then run a real 4K export of 5 seconds:
  `--part plzpart --export out/plz.mp4 --size 3840x2160 --fps 120`, with a 5-second limit set
  through `SRR_EXPORT_LIMIT=5` (the env form of the test cap). Then a 2160x3840 one. Read one
  frame of each, extracted with ffmpeg, to check them by eye. Report the export speed.
- [ ] **Step 5: Commit:** "remastered: offline export to ffmpeg or PNG frames".

### Task 11: CI and README

**Files:**
- Create: `.github/workflows/build.yml`
- Modify: `README.md`

What the workflow does:
- It runs on push to main, on pull requests, on `workflow_dispatch`, and on `v*` tags.
- **Linux:** ubuntu-24.04 with `mesa-vulkan-drivers` (lavapipe) and `SRR_REQUIRE_GPU=1`. It runs
  fmt `--check`, clippy `-D warnings`, and `cargo test --workspace`. It installs the ALSA headers
  for cpal (`libasound2-dev`).
- **macOS** (`macos-26`) and **Windows** (`windows-latest`): build and test. On those two,
  `SRR_REQUIRE_GPU` is unset, so the GPU tests skip if the runner has no adapter.
- **On a tag:** build each platform with `--release`, package the binary with README and LICENSE
  as `remastered-<platform>.{zip,tar.gz}`, and `gh release create`. Copy the shape of the port's
  `.github/workflows/build.yml`.

README sections:
- what it is;
- building (the Linux packages needed);
- running (`--part`, `--aspect`, `--style`);
- exporting (`--export`, `--size`, `--fps`, `--frames`, and that ffmpeg is needed);
- licence.

- [ ] **Step 1:** Write the workflow and the README.
- [ ] **Step 2:** Validate the YAML locally with
  `python3 -c "import yaml,sys; yaml.safe_load(open('.github/workflows/build.yml'))"`. Expected:
  no error.
- [ ] **Step 3:** Run the full gate, then commit: "CI on three platforms and README".
- [ ] **Step 4:** **Ask the user before pushing.** After the push, watch the run with
  `gh run watch`. If lavapipe's golden images differ beyond tolerance, raise the tolerance for
  the software adapter only (keyed on `adapter_info.device_type == Cpu`), document why in
  CLAUDE.md, and commit. Never re-bless the goldens from CI.
