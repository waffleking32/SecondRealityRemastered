# Remastered MINVBALL Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add MINVBALL to the player, live and exported, at any shape and refresh rate, in
`smooth` and `classic` styles, on the original's music cues. MINVBALL is 512 mini vector balls
with shadows over a grey floor: a falling stream, thrown rings, a fountain, a spinning cloud, a
white flash and a fade to black.

**Architecture:** A new effect crate, `effects/minvball`, in the PLZPART/GLENZ pattern:
- CPU data modules:
  - `SIN1024` and Microsoft C's `rand()`;
  - a one-time replay of the port's physics and `drawdots` bookkeeping (2,450 frames × 512 balls, about 15 MB);
  - the palette and the fades;
  - classic's CPU raster of index bytes (original mode, exact; extended mode for recomposed grids);
  - smooth's instance builder (interpolated, depth-sorted spheres and floor shadows);
  - a `Timeline` that turns a tick into a `MinvballState`.
- One WGSL module: classic's palette pass over the index grid; smooth's raw pass (floor, shadows,
  spheres) and its palette-effect composite.
- `srr-music` gains `MINVBALL_START`, and `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`. The replay runs once, in `Timeline::new`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-engine` at tag `v2026-10-31.0`). `sha2` as a pinned dev-dependency for the
port-hash test (the TECHNO ruling; reuse its workspace entry if TECHNO has landed). No assets.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-minvball-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick and §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/minvball.rs` (`setup_dots`, `build_palette`,
  `build_depth_tables`, `physics`, `fade`, `project_xz`, `project_y`, `integrate`, `drawdots`);
- `parts/msrand.rs`, `parts/sin1024.rs`.

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary (`--part minvball --headless --no-audio --frames 2700
--positions …`, and a `--block 3` run), or from a Python model of the port that reproduces all
2,450 main-loop `.idx` frames with 0 differing pixels.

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
- **Formatting:** run `cargo fmt`.
- **Commit trailer:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **GPU tests** need an adapter.
  - On this host: Mesa Dozen on the RTX 3090 (Vulkan 1.2). In CI: lavapipe.
  - When no adapter is found, a GPU test prints `skipped: no adapter` and returns. It fails for
    that reason only when `SRR_REQUIRE_GPU=1` is set, which CI sets.
- **Golden images:** PNGs under `tests/golden/`.
  - `SRR_BLESS=1` rewrites them.
  - A comparison passes when ≤ 0.5% of pixels differ by more than 3/255 in any channel.
- **Other plans in flight:**
  - This plan starts from `main` after TUNNELI and TECHNO have merged: `Start::skip` exists
    (`MINVBALL_START` gets `skip: 0`), `sha2` is a workspace dev-dependency, and the registry's
    unknown-part test uses `"minvball"`, which Task 4 switches to `"3dsinfld"`.
- **Colour:** every palette value is a 6-bit display value: divide by 63, then decode sRGB to
  linear with `srr_gpu::srgb` (WGSL via `srr_gpu::srgb::with_wgsl`, CPU checks via
  `srr_gpu::srgb::decode`).

## Review Focus

1. **Replay fidelity.** The replay must be the port's arithmetic exactly: `i16` wrapping, C
   truncating division, the high-word `bp`, the skipped integration and garbage `old1` for an
   off-screen shadow, `INITIAL_J = 88`, the 1,000 discarded `rand()` calls. The port-hash test is
   the arbiter. Task 2.
2. **Classic's frame is a function of two frames.** Original mode starts from the background and
   uses frame F's balls with frame F − 1's `old1`/`old2`; no state carries between calls. Task 2.
3. **Interpolation across discontinuities.** The launched ball, the five y wraps and the frame
   cap are hard cuts; never interpolate across them. Task 3.
4. **Fade order.** Smooth applies the palette effect to the resolved raw colour, after the shadows
   and sphere shading, then divides by 63 and decodes. Classic applies it to the 256 entries.
   Task 3.
5. **Texture lifetimes.** The raw texture and the grid texture are recreated only when the
   target's or grid's size changes, never per frame; a 0×0 frame never reaches them. Task 3.
6. **Seeking and export determinism.** `Timeline::at` and the raster must not depend on previous
   calls. Rendering tick 2200 cold equals rendering it after ticks 0..2200. Task 4.

---

### Task 1: `MINVBALL_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces `pub const MINVBALL_START: Start = Start { song: "MUSIC1", order: 75, skip: 0, pre_roll: 256, tick_offset: <found> }`,
  re-exported from `srr_music`.
- Its comment states:
  - order 75 is the port's `music_for_part("minvball")`;
  - the pre-roll is the port's `MUSIC_PRE_ROLL`, fitted to the original's trace (75:61 at the
    part's tick 0);
  - `tick_offset` was found by search against the port's per-tick CSV (spec §3.1);
  - no `skip`: the port's block-3 chain starts the part 3 ticks early (A53), so the `--part`
    alignment is the original's.

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part minvball --headless --positions` run (measured 2026-11-02): the published
// position at these effect ticks. Each pair is the last tick of a row, then the first of the next.
const MINVBALL_ANCHORS: [(i64, (u8, u8)); 11] = [
    (0, (75, 61)), (3, (75, 61)), (4, (75, 62)), (11, (75, 63)), (12, (77, 0)),
    (270, (77, 63)), (271, (78, 0)), (2340, (85, 63)), (2341, (86, 0)),
    (2578, (86, 58)), (2579, (86, 59)),
];
#[test] fn minvball_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC1, &MINVBALL_START).unwrap();
    for (tick, pos) in MINVBALL_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_minvball_cue_never_fires_before_the_cap() {
    let mut m = Music::new(MUSIC1, &MINVBALL_START).unwrap();
    while m.effect_tick() < 0 { m.poll(); }
    assert_eq!(m.musplus(), -3); // tick 0: the trace's 75:61, zplus 1
    while m.effect_tick() < 130 { m.poll(); }
    while m.effect_tick() <= 2579 {
        let p = m.musplus();
        assert!(!(p > -4 && p < 0), "MAIN.C:194 would break ({p}) at {}", m.effect_tick());
        m.poll();
    }
}
```

- Also add `the_minvball_pre_roll_fills_the_ring`: draining right after
  `Music::new(MUSIC1, &MINVBALL_START)` yields exactly `Player::ring_capacity()` samples (the 256
  pre-roll polls overflow the ring; TECHNO has the same check for its 255).
- [ ] **Step 2:** Run `cargo test -p srr-music minvball`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try every value from 250 to 265, and take
  the one for which every anchor matches. Expect 257. If no value fits, stop and report. Do not
  loosen the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: MINVBALL start, pinned to the port's per-tick rows".

### Task 2: `effects/minvball`, the replay, the palette and classic's raster

**Files:**
- Create: `effects/minvball/Cargo.toml` (srr-core, srr-gpu, wgpu, bytemuck, anyhow; dev: sha2),
  `effects/minvball/src/{lib.rs,tables.rs,msrand.rs,replay.rs,palette.rs,raster.rs}`
- Modify: the root `Cargo.toml` (`minvball = { path = "effects/minvball" }`, and `sha2` pinned if
  absent)
- Test: unit tests in each module

**Interfaces:**
- Produces:
  - `tables::SIN1024: [i16; 1024]` (copied from `parts/sin1024.rs`), `tables::isin(i32) -> i32`,
    `tables::icos(i32) -> i32`;
  - `msrand::MsRand` with `new()` and `next() -> i32` (`parts/msrand.rs`);
  - `replay::{DOTS: usize = 512, LAST_FRAME: usize = 2450, INITIAL_J: usize = 88, FLOOR_Y: i16 = 8192, GRAVITY_BOTTOM: i16 = 8105}`;
  - `replay::Dot { pub x: i16, pub y: i16, pub z: i16, pub yadd: i16, pub old1: u16, pub old2: u16 }`
    (after the frame's draw);
  - `replay::Frame { pub rot: i32, pub grav: i16, pub launched: Option<u16>, pub dots: Box<[Dot; 512]> }`
    (`rot` is the value the frame's draw used: `rotcos = icos(rot)·64`, `rotsin = isin(rot)·64`);
  - `replay::Replay::new() -> Replay` and `fn frame(&self, f: usize) -> &Frame` (0 = initial state,
    1..=2450), plus `fn order(&self) -> &[u16; 512]` (`dottaul`);
  - `replay::project_xz(x: i16, z: i16, rot: i32) -> (i16, i16, i16)` → `(sx, shadow_row, bp)`,
    `replay::project_y(y: i16, bp: i16) -> i16`, `replay::integrate(dot: &mut Dot, gravity: i16)`
    — the port's functions;
  - `replay::on_screen(sx: i16, shadow: i16) -> bool` (`sx as u16 <= 319 && shadow as u16 <= 199`:
    the original's test, which freezes a ball when false);
  - `replay::depth_entry(bp: i16) -> usize` (`((bp as u16 >> 6) & 0xFFFC) / 4`) and
    `replay::DEPTH: [[u32; 128]; 3]` (`build_depth_tables`);
  - `palette::base() -> [[u8; 3]; 256]` (spec §4.5; 164–254 black);
  - `palette::Fx { FadeIn(f64), Normal, Ramp(f64), Flat(f64) }` (`b`, —, `a`, the level) and
    `palette::fx_at(ticks: f64, style: Style) -> Fx`: Classic uses whole ticks
    (`b = 64 − ⌊(T − 1)/2⌋`, 64 at T 0), Smooth continuous (spec §4.5 table);
  - `palette::apply(v: [f32; 3], fx: Fx, style: Style) -> [f32; 3]` (6-bit units; Classic
    truncates to integers, as the DAC does);
  - `raster::Grid { pub x0: i32, pub row0: i32, pub width: u32, pub height: u32 }`,
    `Grid::ORIGINAL = (0, 0, 320, 200)`, `Grid::for_framing(&Framing) -> Grid` (the cells
    covering `fit_inside(320, 240)`, centred on (160, row 100); compare with a 1e-9 tolerance so
    4:3 outputs give exactly `ORIGINAL`);
  - `raster::background(row: i32) -> u8` (0 above row 100, `64 + row − 100` to 199, 163 below);
  - `raster::classic(replay: &Replay, f: usize, grid: &Grid) -> Vec<u8>`: `width × height` indices.
    `f == 0` gives the background. With `grid == Grid::ORIGINAL`, original mode (spec §4.3: the
    port's `drawdots` from the background over a 64 KB buffer, with frame f's dots and rot and
    frame f − 1's `old1`/`old2`, no integration; the first 64,000 bytes). Otherwise extended mode
    (spec §4.3 steps 1–4, 2-D cells clipped to the grid; frame 1 erases nothing).

- [ ] **Step 1: Write the failing tests:**
  - `msrand_is_microsoft_cs`: the first four values are 41, 18467, 6334, 26500.
  - `the_shuffle_is_the_ports`: `order()[..4] == [223, 464, 331, 287]`, `order()[88] == 97`, and
    it is a permutation of 0..512.
  - `the_replay_matches_the_port` (from the model):
    - frame 1: `launched == Some(97)`, `rot == 0`, every dot `(0, −19437, 0, 3)` in
      `(x, y, z, yadd)`;
    - frame 403: `rot == −249`; dots 0, 1, 2 at `(9280, −1967, −9080)`, `(5760, 6349, −9560)`,
      `(7680, 2720, 6440)`; dot 0's `(old1, old2) == (46940, 28700)`;
    - frame 500: `launched == Some(75)`, and dot 75 is `(14080, 3743, 0)` with yadd −257;
    - frame 1303: `launched == Some(366)`, `rot == −68`;
    - frame 1903: `launched == Some(21)`, `rot == −250`, `grav == 3`;
    - frame 2200 (tick 2329): `launched == Some(239)`, `rot == −1103`, `grav == 0`; dot 1 is
      `(−15558, −30, −12480)`;
    - frame 2450: `launched == None`, `rot == −2885`.
  - `the_acts_change_launchers_on_their_frames` (post-draw state, `(x, y, z, yadd)`):
    F 499 launches 85 `(8280, −5117, 10160, 3)`; F 500 launches 75 `(14080, 3743, 0, −257)`;
    F 899 launches 54 `(7865, 3743, −11605, −257)`; F 900 launches 289 `(−1078, 7703, 5522, −297)`;
    F 1699 launches 401 `(1196, 7703, −6526, −297)`; F 1700 launches 251
    `(−14776, 1676, −12562, 3)`; F 2359 launches 398 `(−13174, −888, −10692, 0)`; F 2360
    launches none.
  - `the_spin_starts_after_1900`: `rot` used is −247, −248, −249, −250 at F 1900–1903.
  - `gravity_counts_down_after_1900`: `grav` is 3 at 1919, 2 at 1920 and 1951, 1 at 1952 and
    1983, 0 from 1984.
  - `balls_freeze_only_in_the_scatter`: the first frame with a dot whose `project_xz` fails
    `on_screen` is 1701; the counts at frames 1903, 2071 and 2200 are 13, 26 and 45; the maximum over the run is 50
    (at 2209).
  - `rising_balls_wrap_five_times`: the (frame, dot) pairs where a dot that was not launched that
    frame jumps by more than 16,384 in y, counting only the jump down (y becomes positive), are
    (2253, 339), (2339, 384), (2362, 58), (2383, 333), (2446, 8).
  - `the_palette_is_the_ports`: entries 2, 3, 62, 63 are (8, 15, 17), (16, 21, 23), (8, 36, 41),
    (16, 50, 55); 64 is black, 87 is (11, 11, 11), 100 is (13, 13, 13), 163 is (15, 15, 15), 255
    is (31, 0, 15).
  - `the_fades_follow_the_ports_dumps`, Classic, entry 163 (port 8-bit `round(v·255/63)` in
    brackets): tick 100 → 0, 101 → 1 [4], 103 → 2 [8], 129 → 15 [61]; tick 2491 → entry 0 is
    (3, 3, 4) [(12, 12, 16)]; 2510 → entry 0 is (60, 60, 63) [(243, 243, 255)]; 2530 → every
    entry 63; 2540 → 43 [174]; 2560 → 3 [12]; 2562 and 2570 → 0. Smooth at 2530.5 gives 62.0,
    at 100.0 `b == 14.5`.
  - `classic_frames_hash_to_the_ports`: `raster::classic(&replay, T − 129, &Grid::ORIGINAL)`
    (the background for T < 130) has SHA-256:
    - T 0: `cef95dca8762dee5f4f80a6617d25cba514a120585c66d745b8f860c77740397`
    - T 130: `e434b26055a9a7c439d9e7e023016506d0d28ddb7c34a52da03c30b12422e722`
    - T 532: `09d55ab55386cb1bf4f6075b4a46a5819f2e55b71d5210038559d321f28a81b9`
    - T 1432: `73ce876db8cce2091f2af7ea3ad5dbdb6a33b5c9420a4e7a0c1f60a05ac31688`
    - T 2032: `a488fefb08bfa3753b54ea253ed30e4c51b20607a787f784647553ef630b82f6`
    - T 2200: `9ca8028dc496f0b83b1b1f9650b1c5c8e1fe179f0295c88f2d6da2e2e337ef49`
    - T 2579: `714054c989f8ad09479763245f0844b8cb76d9dd6bf37e0ec3d81755cc0ae622`

    These are the port's `minvball_000T.idx` dumps. Tick 2200 (F 2071, 26 frozen balls)
    exercises the frozen balls' stale and garbage restores.
  - `grids_cover_the_output`: 320×180 gives `(−54, 0, 428, 200)`; 180×320 gives
    `(0, −138, 320, 476)`; 1600×1200 and 320×240 give `Grid::ORIGINAL`.
  - `extended_mode_equals_the_original_before_the_scatter`: at ticks 532, 832 and 1432, in both
    recomposed grids, the cells of the original 320×200 region equal original mode; at 320×180 the
    side-margin cells are all background at those ticks; at tick 2200 (F 2071) the core differs
    (the model gives 111 cells; assert > 0).
  - `the_depth_groups`: `depth_entry(9000) == 35` and its group (`15 − c`) is 4; entries 0 and 127
    give groups 15 and 0 (`DEPTH[0][0] == 0x0202 + 0x04040404·15`, port test).
- [ ] **Step 2:** Run `cargo test -p minvball`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the Interfaces items, adapting the port's functions.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "minvball: the port's replay, palette and classic raster, hashed against the port".

### Task 3: smooth's scene, the `Timeline` and the shaders

**Files:**
- Create: `effects/minvball/src/{smooth.rs,timeline.rs,pass.rs,minvball.wgsl}`
- Test: unit tests in `smooth.rs`, `timeline.rs`; `effects/minvball/tests/minvball_golden.rs`,
  plus `tests/golden/minvball-*.png` (blessed)

**Interfaces:**
- Produces:
  - `smooth::{BALL_RADIUS: f64 = 250.0, BALL_RADIUS_Y: f64 = 234.375, CENTRE_DROP: f64 = 147.375, FOCAL_X: f64 = 288.0, FOCAL_Y_ROWS: f64 = 256.0, EYE_DEPTH: f64 = 36000.0}`;
  - `smooth::Camera { pub theta: f64 }` and `smooth::project(cam, x, y, z) -> Option<[f64; 3]>`:
    `(x_ref, row, w)` per spec §4.2 (`None` if `w ≤ 0`, never reached);
  - `smooth::Ball { pub dot: u16, pub centre: [f32; 2], pub radius: f32, pub group: f32, pub w: f32 }` (reference
    units: x, y = 1.2·row) and `smooth::Shadow { pub dot: u16, pub corners: [[f32; 3]; 4], pub strength: f32 }`
    (projected floor-quad corners as `(x_ref, y_ref, w)` for perspective-correct varyings);
  - `smooth::scene(replay: &Replay, f: f64) -> (Vec<Ball>, Vec<Shadow>)`: f in [1, 2450];
    interpolated per spec §4.4 (launch grow-in, wrap rule, hidden `y > 16384`), balls sorted by
    `w` descending;
  - `timeline::{MAIN_FIRST_TICK: i64 = 130, FRAME_ORIGIN: i64 = 129, DURATION_TICKS: f64 = 2580.0}`;
  - `timeline::MinvballState { pub frame: Option<f64>, pub fx: Fx }` (`frame` None before 130;
    Classic whole, Smooth continuous; clamped to 2450) and
    `timeline::Timeline { new() -> Timeline, fn at(&self, ticks: f64, style: Style) -> MinvballState, fn replay(&self) -> &Replay }`.
    `at` from 2580 on returns the state at 2579.999.
  - `pass::MinvballPass` with `fn new(gpu: &Gpu) -> MinvballPass` and
    `fn draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, timeline: &Timeline, state: &MinvballState, frame: &Framing, style: Style)`;
    `pub fn view_transform(frame: &Framing) -> [f32; 4]` (reference units `(x, 1.2·row)` to NDC
    through `fit_inside(320.0, 240.0)`, centred on (160, 120)).

What the shaders do (spec §4.3–4.6):
- Classic: `fs_classic` reads the `R8Uint` grid texture at the cell under the pixel centre
  (`⌊x⌋ − x0`, `⌊row⌋ − row0`), the palette entry (after `palette::apply`, 256 × vec4 in the
  uniform block), `/63`, decode. The grid is built with `raster::classic(…, Grid::for_framing)` and
  uploaded with `queue.write_texture` each frame.
- Smooth:
  - raw pass into an effect-owned `Rgba16Float` texture (4 samples, resolved): `fs_floor`
    (continuous ramp, black sky), shadow quads (blend `dst·(1 − α)`, α = strength · smoothstep
    falloff in floor-plane coordinates), sphere quads (premultiplied alpha, shading and rim
    coverage of spec §4.4). All in 6-bit units / 63;
  - `fs_composite` into the target's `view`: per pixel `apply(fx)`, `/63`, decode.

- [ ] **Step 1: Write the failing tests:**
  - `smooth_projection_matches_drawdots`: at θ = 0, a ball at (0, 0, 0) projects to x 160, row
    100, w 36000. At frame 403 (rot −249), dot 0 projects to x 220.769, row 88.780, w 44881.56
    (tolerance 0.01; the integer path gives `sx` 220, row 89, `4·bp` 44888), and every dot is
    within 2.0 of `sx`, 1.5 of the integer row and 0.5% of `4·bp` (model: worst 1.65, 1.19,
    0.27%; the analytic sine against `SIN1024` and the integer truncation).
  - `smooth_interpolates_between_frames`: at f = 403.5 a dot not launched at 404 has `centre`
    halfway between its 403 and 404 centres (tolerance 1e-3, θ interpolated too); the dot launched
    at 404 has `radius` half its full value and its 404 position.
  - `smooth_hides_the_wraps`: dot 58 is absent at f 2362.0–2362.99 and present at 2361.5 and
    2363.5; over f 2200–2450 in steps of 0.25, a ball with the same `dot` at f and f + 0.25 moves
    less than 40 reference units unless it was launched in between.
  - `balls_are_sorted_far_to_near` at f 1303.0.
  - `the_timeline_follows_the_ports_ticks`: `at(129.0)` has `frame == None`; `at(130.0)` has
    `Some(1.0)`; Classic `at(532.7)` has `Some(403.0)`, Smooth `Some(403.7)`; `at(2579.0)` and
    `at(3000.0)` have `Some(2450.0)`; `at(2510.0).fx == Fx::Ramp(20.0)`;
    `at(5000.0) == at(2579.999)` in both styles.
- [ ] **Step 2: Write the failing golden tests.** Through `MinvballPass` (one `Timeline`), ticks
  120, 532, 832, 1432, 2032 and 2510, at 320×180 and 180×320, both styles: 24 images, each through
  `golden::check("minvball-{tick}-{style}-{w}x{h}", ...)`. Golden-free assertions:
  - `black_before_the_fade_and_after_the_flash`: ticks 50 and 2570, both styles and shapes, every
    pixel black;
  - `white_at_the_flash`: tick 2530, every channel ≥ 254;
  - `classic_cells_are_the_cpu_frame`: Classic at 1600×1200, tick 1432 (`Grid::ORIGINAL`): the
    centre pixel of each 5 × 6 cell equals `encode(decode(pal[index]/63))` of the CPU original
    mode within 1/255;
  - `portrait_shows_floor_below_the_frame`: 180×320 tick 1432, both styles: every pixel below
    reference row 290 has a channel ≥ 16/255 (floor 6-bit 15, smooth's darkest shadow 6);
  - `the_textures_follow_the_target`: in each style (Smooth's raw texture, Classic's grid
    texture), 320×180, then 180×320, then 320×180: the third frame equals the first, and the
    texture is recreated twice.
- [ ] **Step 3:** Run `cargo test -p minvball`. Expected: FAIL.
- [ ] **Step 4: Implement.** Run the goldens once with `SRR_BLESS=1` and **look at every blessed
  PNG** (Read the image files):
  - 120: a dim grey floor, darker toward the horizon at mid-height, black sky, no balls;
  - 532: a ring-shaped stream of cyan balls over the floor, with dark shadows on the floor below
    them;
  - 832: rings of balls thrown up from a circle;
  - 1432: the fountain;
  - 2032: a wide spinning cloud of balls, some far out at the sides;
  - 2510: a pale bluish-white frame;
  - portrait shows the same scene with sky above and brighter floor below.
  Compare each by eye with the port's frame at the same tick:
  `secondreality --part minvball --headless --no-audio --dump-frames 120,532,832,1432,2032,2510 --dump-dir <scratch>`
  (`.rgb`, 320×200; `ffmpeg -f rawvideo -pix_fmt rgb24 -s 320x200 -i f.rgb f.png`). Classic
  should look the same in the 4:3 part; smooth should show the same balls as spheres. Only then
  commit them.
- [ ] **Step 5:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 6: Commit:** "minvball: smooth spheres and shadows, the timeline and both passes".

### Task 4: the `Minvball` effect and the registry entry

**Files:**
- Create: `effects/minvball/src/effect.rs`
- Modify:
  - `effects/minvball/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (add `minvball.workspace = true`);
  - `bins/remastered/src/registry.rs`.
- Test: `effects/minvball/tests/effect.rs`; the unit test in `registry.rs`

**Interfaces:**
- `minvball::Minvball`, with `fn new(style: Style) -> Minvball` and `impl Effect<Gpu>`:
  - `duration()` is `Time::from_ticks(2580.0)` and `name()` is `"minvball"`;
  - `prepare` builds the `Timeline` and the `MinvballPass` once;
  - `render` records and submits its own encoder, as `Glenz` does, and works with a target of any
    sample count, because it draws into `view`.
- A new `EffectEntry`, appended to `registry::EFFECTS`:
  `name: "minvball"`, `title: "MINVBALL - mini vector balls"`,
  `music: srr_music::MINVBALL_START`, `make: |style| Box::new(minvball::Minvball::new(style))`.
  The module is MUSIC1, which `assets::module` already serves.
- **The unknown-name test.** `an_unknown_part_lists_the_names` uses `"minvball"` once TECHNO's
  plan has landed (`"techno"` before it). Change its unknown name to `"3dsinfld"`, which no plan
  registers yet. Then grep `bins/` for `"minvball"` in tests before you finish.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_minvball_and_lasts_2580_ticks`.
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, render tick 2200.5
    on a fresh `Minvball`. On another, render ticks 0, 600, 1500 and 2400 first, then 2200.5. The
    pixels must be equal, in both styles. Do the same at 180×320.
  - `after_the_end_the_last_frame_holds`: ticks 2579.9, 2580 and 4000 give equal (black) frames.
  - `the_effect_draws_the_pass_goldens`: tick 532 rendered through `Effect::render`, in both
    styles at 320×180, matches `minvball-532-{style}-320x180`.
  - In `registry.rs`:
    - `find("minvball")` gives the entry, with `music.order == 75` and `music.pre_roll == 256`;
    - `find("3dsinfld")` is an error that lists every name.
- [ ] **Step 2:** Run `cargo test -p minvball --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then check by hand:
  - Run `cargo run --release -p remastered -- --part minvball`, then again with `--aspect 9:16`
    and with `--style classic`. On WSLg a window should play the part with its music.
  - Run
    `SRR_EXPORT_LIMIT=5 cargo run --release -p remastered -- --part minvball --export out/minvball.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 export. Extract one frame of each with ffmpeg and read it.
  - These should be seen landing:
    - the floor fading in at 1.44 s (tick 101);
    - the first balls at 2.68 s (188);
    - the rings at 8.97 s (629), the fountain at 14.68 s (1029), the scatter at 26.10 s (1829);
    - the flash at 35.54 s (2491) and black at 36.55 s (2562); the end at 36.81 s.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 5: Commit:** "minvball: the Minvball effect and its registry entry".
