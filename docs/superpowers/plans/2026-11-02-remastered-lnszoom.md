# Remastered LNS&ZOOM Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add LNS&ZOOM, the face wipe, the glass ball and the rotozoomer, to the player. It plays
live and exports, at any shape and refresh rate, in the `smooth` and `classic` styles, on the
original's music cues.

**Architecture:**
- A new effect crate, `effects/lnszoom`, in the TUNNELI/TECHNO pattern:
  - CPU modules: the data (picture, palette, tables, paths), the timeline, the wipe, the lens
    (classic table blits, the path simulation, smooth's sphere as a CPU reference), the
    rotozoomer (classic's integer walk, the camera simulation, smooth's mapping), and classic's
    index frames and grids;
  - one WGSL module: a single full-screen pass that branches on the phase and the style.
- `srr-music` gains `LNSZOOM_START`.
- `bins/remastered` gains a registry entry; the README lists the effect.

The effect is a pure function of `Time` and `Framing`. Classic rebuilds its index grid from the
whole tick; smooth evaluates everything from `t` in the shader. Nothing accumulates between
frames.

**Tech Stack:** unchanged from the foundation: Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-engine` at tag `v2026-10-31.0`. `sha2` (already pinned `=0.10.9` in the
workspace) as a dev-dependency, as TECHNO uses it. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-lnszoom-design.md`, drafted in
`.superpowers/drafts/`. §3 holds every tick and the music anchors; §4 every formula; §5.1 the
port's hashes. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`,
`bins/secondreality/src/parts/lnszoom.rs` (`build_palette`, `build_fades`, `build_rotpic`,
`build_rotpic90`, `draw_lens`, `dorow`, `dorow2`, `dorow3`, `displacements`, `rotate`, `frame`).
The simulations are in `upstream/SecondReality/LENS/MAIN.C` (`part2` and `part3` under
`SAVEPATH`). The port is MIT-licensed and by the same author, so CPU code and unit tests may be
adapted from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary (`--part lnszoom --headless --no-audio --dump-frames …
--positions …`, and `--block 3 … --positions …`), or from a Python model of the port's `frame`
that reproduces all 3,200 dumped ticks 0–3199, index and RGB, with 0 differing bytes.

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
  - On this host: Mesa Dozen on the RTX 3090. In CI: lavapipe.
  - When no adapter is found, a GPU test prints `skipped: no adapter` and returns. It fails for
    that reason only when `SRR_REQUIRE_GPU=1` is set, which CI sets.
- **Golden images:** PNGs under `tests/golden/`.
  - `SRR_BLESS=1` rewrites them.
  - A comparison passes when ≤ 0.5% of pixels differ by more than 3/255 in any channel.
- **Order with other effects:** this plan starts from `main` with `Start::skip` present
  (TUNNELI). It depends on no other effect. The registry test's unknown name is handled in
  Task 5.
- **Scratch files:** `/tmp` is small and RAM-backed. Put port dumps under
  `/home/ew/.cache/srr-scratch/lnszoom/` and dump only the ticks you need.

## Review Focus

1. **Tick bases.** Wipe frame n = T (1–33); lens frame f = T − 474; rotozoomer frame
   k = T − 1196. 1195 is black, 1189–1194 the plain face, 3195 the last (white) frame. The
   classic SHA tests pin all three; an off-by-one fails them. Tasks 2 and 3.
2. **C division and shifts.** `div` in the spec is C's truncation toward zero (the fade2 block,
   the paths' `/64`, `/16`, `2/3`, `9/10`). `>>` on the wipe's and walk's signed values is an
   arithmetic shift (floor). `a2`'s `& ~7` acts on a negative two's-complement value. Tasks 2
   and 3.
3. **16-bit addresses.** The lens blits and the rotozoomer's `base + d` wrap at 0x10000. The
   rotozoomer's u overflow must carry into v (classic). Tasks 2 and 3.
4. **The palette at each tick.** fade2 holds block 31 from f = 94 on; the flash is `+5·(14 − k)`
   from k = 0; whitening is `(k − 1871) div 2` from k = 1,872; everything is white from 3195.
   The RGB hash tests pin these. Tasks 2 and 3.
5. **Colour order (smooth).** Filter in linear light, encode to 6-bit display units, apply the
   tint, flash or whitening there, decode, then add the glint and the Fresnel rim in linear.
   Task 4.
6. **Portrait.** No rotation: the same `fit_inside(320, 240)` mapping as landscape. Classic's
   grid is 320 × 476 cells in 9:16. In the face phases smooth clamps the picture to its painted
   bounds (x 47–282, y 6–189) and classic clamps `back` (never the lens) to 0–319 × 0–199
   (rulings LZ7, LZ8). Smooth's ball is drawn outside the picture with its 16-tick fade-in.
   Tasks 3 and 4.

---

### Task 1: `LNSZOOM_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces `pub const LNSZOOM_START: Start = Start { song: "MUSIC1", order: 45, skip: 0, pre_roll: 490, tick_offset: <found> }`,
  re-exported from `srr_music`. Its comment states:
  - order 45 is the port's `music_for_part("lnszoom")` and 490 its `MUSIC_PRE_ROLL`;
  - the original's block-3 trace resets `zframe` (the part's `setmframe(0)`) at boot 2452, at
    45:59, the `--part` run's tick 0, and the `--part` run follows the trace within ±2 ticks;
  - no `skip`: the port's block-3 chain reaches the part 12–13 ticks late against the music
    (the full run's seam is +14, a residual A53 does not attribute to the loader), so the
    `--part` run is the original's alignment (spec §3.1);
  - `tick_offset` was found by search.

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part lnszoom --headless --positions` run (measured 2026-11-02). Each pair is the
// last tick of a row, then the first of the next. Order 46 is skipped by the song's order list.
const LNSZOOM_ANCHORS: [(i64, (u8, u8)); 8] = [
    (4, (45, 59)), (5, (45, 60)), (36, (45, 63)), (37, (47, 0)),
    (472, (48, 43)), (473, (48, 44)), (3193, (60, 44)), (3194, (60, 45)),
];
#[test] fn lnszoom_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC1, &LNSZOOM_START).unwrap();
    for (tick, pos) in LNSZOOM_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_lnszoom_gates_read_musplus() {
    let mut m = Music::new(MUSIC1, &LNSZOOM_START).unwrap();
    while m.effect_tick() < 0 { m.poll(); }
    assert_eq!(m.musplus(), -5); // MAIN.C:104's `< -6` wait passes at once
    while m.effect_tick() < 472 { m.poll(); }
    assert!(m.musplus() < -20, "{}", m.musplus());
    m.poll();
    assert_eq!(m.musplus(), -20); // tick 473: MAIN.C:380's wait ends
    while m.effect_tick() < 1196 { m.poll(); }
    while m.effect_tick() <= 3195 {
        assert!(m.musplus() <= -4, "MAIN.C:213's break would fire at {}", m.effect_tick());
        m.poll();
    }
}
#[test] fn the_lnszoom_pre_roll_overflows_the_ring() {
    let mut m = Music::new(MUSIC1, &LNSZOOM_START).unwrap();
    let mut out = Vec::new();
    m.drain(&mut out);
    assert_eq!(out.len(), m.player.ring_capacity());
}
```

  If `Music::new` leaves `effect_tick()` above 0 (it should be −1), drop the first loop. If the
  ring test's shape differs from TECHNO's `the_pre_roll_overflows_the_ring_as_the_port`, follow
  TECHNO's.
- [ ] **Step 2:** Run `cargo test -p srr-music lnszoom`. Expected: fails to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`: try every value from 480 to 500 and take the
  one for which every anchor matches. Expect 491. If no value fits, or more than one does, stop
  and report. Do not loosen the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: LNS&ZOOM's start, pinned to the port's per-tick rows".

### Task 2: `effects/lnszoom`: the data, the palettes, the wipe and the lens (classic)

**Files:**
- Create the assets: `assets/LENS/LENS.EX0`, `LENS.EX1`, `LENS.EX2`, `LENS.EX3`, `LENS.EX4`,
  `LENS.EXB` and `LENS.EXP`, copied byte for byte from the port's `assets/LENS/`. Add their rows
  (spec §2's SHA-256 table) to `assets/PROVENANCE.md`. They are embedded with `include_bytes!`
  (used at run time).
- Create: `effects/lnszoom/Cargo.toml` (srr-core, srr-gpu, wgpu, bytemuck; dev: sha2) and
  `effects/lnszoom/src/{lib.rs,data.rs,palette.rs,timeline.rs,wipe.rs,lens.rs,classic.rs}`.
- Modify: the root `Cargo.toml` (add `lnszoom = { path = "effects/lnszoom" }` to
  `[workspace.dependencies]`).
- Test: unit tests in each module.

**Interfaces:**
- `data` (port `lnszoom.rs` `load`, `build_palette`, `build_rotpic`, `build_rotpic90`):
  - `pub struct Data { pub picture: Vec<u8> /* 64,000 */, pub back: Vec<u8> /* 65,536 */, pub palette: [[u8; 3]; 256], pub tables: [Vec<u8>; 4], pub path1: Vec<[i16; 2]> /* 715 */, pub path2: Vec<[i16; 4]> /* 2,000 */, pub rotpic: Vec<u8>, pub rotpic90: Vec<u8> }`;
  - `pub fn data() -> &'static Data` (a `OnceLock`). It decodes `LENS.EXB` directly (header
    `Uh1`, width/height words at 4 and 6, palette at 16, pixels at 784, as GLENZ's
    `plate::decode` does), checks `LENS.EX0`'s 152×116 and its three triples, and builds
    `palette` = `P` with its tint banks (spec §4.1).
- `palette` (port `build_fades`, `frame`):
  - `pub fn classic_palette(tick: i64) -> [[u8; 3]; 256]`: spec §4.6's table;
  - `pub fn lens_fade(f: f64) -> f64` (φ), `pub fn flash_add(k: f64) -> f64`
    (`5·max(0, 14 − k)`), `pub fn whiten(k: f64) -> f64` (`clamp((k − 1871)/2, 0, 63)`);
  - `pub fn to_rgb8(v: u8) -> u8`: `round(v·255/63)`, for the port comparisons only.
- `timeline`:
  - `pub const DURATION_TICKS: f64 = 3196.0`, `LENS_START: i64 = 474`, `ROT_START: i64 = 1196`;
  - `pub enum Phase { Black, Wipe { n: u32 }, Face, Lens { f: u32 }, Rot { k: u32 } }` and
    `pub fn phase_at(tick: i64) -> Phase`: 0 → Black; 1–33 → Wipe; 34–473 → Face; 474–1188 →
    Lens; 1189–1194 → Face; 1195 → Black; 1196–3195 → Rot; above 3195 → `Rot { k: 1999 }`
    (white). Negative ticks are Black.
- `wipe`:
  - `pub fn span(b: u32, n: f64) -> (f64, f64)`: smooth's continuous span of spec §4.2,
    `[x0 + (6n − 1)·a2/64, x0 + (6n − 1)·a1/64 + 1)`, empty when start > end;
  - `pub fn classic_span(b: u32, n: u32) -> (i32, i32)`: the closed form, inclusive, unclipped.
- `lens` (port `draw_lens`, `dorow`, `dorow2`, `dorow3`):
  - `pub fn draw_lens(video: &mut [u8; 65536], back: &[u8], tables: &[Vec<u8>; 4], x: i32, y: i32)`;
  - `pub fn sim_state(f: u32) -> [i32; 2]`: the lens simulation's `(x, y)` in 1/64 pixels at
    frame f (spec §4.3), replayed once into a `OnceLock` table of 716 entries;
  - `pub fn smooth_centre(f: f64) -> [f64; 2]`: the interpolated `sim_state / 64`, plus
    (1.5, 1.5), in pixels and rows (the shader multiplies the row by 1.2).
- `classic`:
  - `pub fn classic_frame(tick: i64) -> Vec<u8>`: the port's 320×200 index frame. In this task it
    covers every phase but Rot (Rot is `todo!()`-free: return black until Task 3 fills it, and
    mark the SHA test rows for Rot as Task 3's).

- [ ] **Step 1: Write the failing tests:**
  - `the_data_is_the_ports`:
    - the picture uses indices 0–63 only, 64 distinct; columns 0 and 319 and rows 0 and 199 are
      all 0; the non-zero bounding box is x 47–282, y 6–189;
    - `back[64000..65536]` equals `picture[62464..64000]` (all 0);
    - `palette[64 + e]` is `min(63, P[e] + (0, 5, 15))`, and likewise for banks 2 and 3, at
      e = 0, 1 and 63;
    - the rows each blitter reads (EX1 count ≥ 4, the others count > 0) number 103, 102, 43 and
      116;
    - `path1[0] == [65, -50]`, `path1[714] == [131, 429]`; `path2[0] == [-30, 3, 0, 2047]`,
      `path2[552] == [-42, -66, -230, 1000]`, `path2[1999] == [706, -562, -11197, 9022]`;
    - `rotpic` rows 0–19 and 240–255 are all 0; `rotpic90[x + 256y] == rotpic[y + 256(255 − x)]`.
  - `the_lens_simulation_is_lens_exp`: for every f in 0..715,
    `[sim_state(f)[0] / 64, sim_state(f)[1] / 64]` (Rust `/` truncates toward zero, as C does)
    equals `path1[f]`. The floor bounces are at frames 85, 242, 384 and 511, and the walls at
    191, 389 and 587.
  - `the_wipe_closes_at_tick_34`: `classic_frame` is all 0 at tick 0; it has 1,053 and 2,177
    non-zero bytes at ticks 1 and 2; it equals the picture at 34 and not at 33. For every b and
    n in 1..=34, smooth's `span(b, n as f64) = (start, end)` has `⌊start⌋ == lo` and
    `⌊end − 1⌋ == hi`, where `(lo, hi) = classic_span(b, n)`; and `span(b, 0.0)` is empty
    (start > end) for every b.
  - `the_lens_frames_are_clean_draws`: `classic_frame(1141) == classic_frame(300)`, the picture;
    `classic_frame(1000)` has 9,451 bytes ≥ 64; 474 has 44 and 1140 has 79.
  - `classic_matches_the_ports_hashes` (part 1): the SHA-256 of `classic_frame(t)` for t in 20,
    300, 500, 530, 1000, 1140, 1141 equals spec §5.1. The RGB frame (each index through
    `classic_palette(t)` and `to_rgb8`, three bytes a pixel, row-major) hashes to §5.1's `.rgb`
    value at 500 and 530.
  - `the_palette_steps`: `classic_palette(507)[64]` is bank 1 of entry 0 minus nothing, that is
    (0, 5, 15) (fade2 block 0); `classic_palette(568)` equals `classic_palette(300)`;
    `classic_palette(1195)` is all black.
  - `the_smooth_colour_functions_track_classic`: at whole f in 0..100 and k in 0..2000, φ·31,
    `flash_add` and `whiten` are within one unit of classic's block values (and equal to them
    where those are exact).
- [ ] **Step 2:** Run `cargo test -p lnszoom`. Expected: fails to compile.
- [ ] **Step 3: Implement.** Copy the assets and update `PROVENANCE.md`.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "lnszoom: the data, the palettes, the wipe and the lens tables".

### Task 3: the rotozoomer, classic's grid and the camera simulation

**Files:**
- Create: `effects/lnszoom/src/rotozoom.rs`
- Modify: `effects/lnszoom/src/{classic.rs,lib.rs}`
- Test: unit tests in `rotozoom.rs` and `classic.rs`

**Interfaces:**
- `rotozoom` (port `displacements`, `rotate`):
  - `pub fn walk_index(k: u32, n: i64, r: i64) -> u8`: classic's sample (n, r) at frame k, for
    any integers, from `pathdata2[k]`, with the `rotpic90` swap, the closed-form displacement,
    the aspect-scaled row step and the 16-bit `base + d` (spec §4.5), all in i64 with arithmetic
    shifts;
  - `pub struct Camera { pub d1: f64, pub d2: f64, pub scale: f64 }`,
    `pub fn sim(k: u32) -> Camera` (frame k's state before its record, replayed once into a
    `OnceLock` table of 2,001 entries), and `pub fn sim_record(k: u32) -> [i32; 4]` (the
    truncated record);
  - `pub fn smooth_params(k: f64) -> [f64; 4]`: `(Xp, Yp, XA, YA)` from the interpolated state
    (spec §4.5);
  - `pub fn smooth_uv(params: [f64; 4], px: f64, py: f64) -> [f64; 2]`: the CPU reference of the
    shader's mapping.
- `classic`:
  - `classic_frame` now fills Rot: pixel (x, y) is `walk_index(k, x / 2, y / 2)`;
  - `pub struct Grid { pub x0: i32, pub y0: i32, pub w: u32, pub h: u32 }` and
    `pub fn grid_for(frame: &Framing) -> Grid`: the whole original pixels covering
    `fit_inside(320, 240)` centred on (160, 120), with rows 1.2 units tall;
  - `pub fn classic_grid(tick: i64, grid: &Grid) -> Vec<u8>`: row-major `w × h` indices. Rot
    cells use `walk_index(k, X.div_euclid(2), Y.div_euclid(2))`. Other phases take
    `classic_frame` inside 0–319 × 0–199; outside it, a face-phase cell is
    `picture[clamp(Y, 0, 199)·320 + clamp(X, 0, 319)]` of the picture (`back`), never of the
    composited frame (lens pixels touch rows 0 or 199 in some lens frames and would smear), and
    a black-phase cell is 0 (ruling LZ8).

- [ ] **Step 1: Write the failing tests:**
  - `the_camera_simulation_is_lens_exp`: `sim_record(k) == path2[k]` for every k in 0..2000.
    `sim(200).scale` is 0.4095 ± 0.0001, `sim(1700).scale` 14.7246 ± 0.0001, and `|scale|` is
    smallest at k 1,860.
  - `the_closed_form_walk_is_the_ports`: for k in 0, 304, 552, 1252 and 1904, a direct
    transcription of the port's `displacements` accumulator gives the same 160 entries as the
    closed form (put the accumulator in the test).
  - `classic_matches_the_ports_hashes` (part 2): the SHA-256 of `classic_frame(t)` for t in 1196,
    1500, 1748, 1860, 2448, 3000, 3056, 3100 and 3193 equals spec §5.1, and the RGB hash at
    1196, 1198, 3069 and 3193. Ticks 3054–3057 have a single index.
  - `the_grid_extends_the_frame`: at 320×180, `grid_for` gives x0 −54, w 428, y0 0, h 200; at
    180×320, x0 0, w 320, y0 −138, h 476 (adjust by one cell if the covering rule's rounding
    says so, and state the rule in the doc comment). At ticks 1500 and 2448, in both shapes, the
    grid's cells inside 0–319 × 0–199 equal `classic_frame`. At 300 and 1000 every cell outside
    the picture equals the clamped picture (index 0), and none is a lens index (≥ 64).
  - `smooth_follows_classic_within_three_texels`: at k 552 and 1252, for every sample (n, r) of
    the 4:3 frame, `smooth_uv(smooth_params(k), 2n + 1, 2r + 1) = (U, V)` has |U − u| ≤ 3 and
    |V − v| ≤ 3 per axis, on the 256 torus, where (u, v) is the `rotpic` texel classic samples
    there (the Euclidean distance reaches 3.24). For `rotpic90` frames map the
    index back: `rotpic90` (x', y') is `rotpic` (y', 255 − x').
  - `smooth_rotozoom_is_continuous`: over k from 0 to 1998 in steps of 3.7, the mapped position
    of the screen centre moves less than 0.5 texels between k and k + 0.01, except within 0.05
    of the zero crossing near k 1,860.
- [ ] **Step 2:** Run `cargo test -p lnszoom`. Expected: fails.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "lnszoom: the rotozoomer's integer walk, classic's grid and the camera".

### Task 4: smooth's sphere and the full-screen pass

**Files:**
- Create: `effects/lnszoom/src/{sphere.rs,textures.rs,pass.rs,lnszoom.wgsl}`
- Test: unit tests in `sphere.rs`; `effects/lnszoom/tests/lnszoom_golden.rs` with
  `tests/golden/lnszoom-*.png` (blessed)

**Interfaces:**
- `sphere` (the CPU reference of the shader's lens, spec §4.3):
  - `pub const RADIUS: f64 = 60.0`, `pub const IOR: f64 = 1.235`;
  - `pub fn refract_radius(rho: f64) -> Option<f64>`: the picture-plane radius a ray at ρ
    samples, `None` for ρ ≥ R;
  - `pub fn tint(rho: f64, n: [f64; 3]) -> [f64; 3]`: `t1 + (t2 − t1)·rim + (t3 − t1)·spot`.
- `textures`: `pub fn mip_chain(rgba_linear: &[[f32; 4]], w: u32, h: u32) -> Vec<Vec<[f32; 4]>>`
  (2×2 box down to 1×1; odd sizes average the edge), and the picture and `rotpic` textures built
  from `P`'s entries 0–63 through `srr_gpu::srgb::decode`.
- `pass`:
  - `pub struct ViewTransform { pub scale: [f32; 2], pub offset: [f32; 2], pub units_per_px: f32 }`
    and `pub fn view_transform(frame: &Framing) -> ViewTransform`: `fit_inside(320, 240)`
    centred on (160, 120), no rotation in any shape;
  - `pub struct LnszoomPass` with `fn new(gpu: &Gpu) -> LnszoomPass`, which builds the pipeline,
    the uniform buffer, the two smooth textures with their samplers (clamp-to-edge for the
    picture, whose coordinates the shader first clamps to the painted bounds; repeat for
    `rotpic`; linear, mip linear), and the palette array;
  - `pub enum Draw<'a> { Classic { grid: &'a Grid, cells: &'a [u8], palette: &'a [[u8; 3]; 256] }, Smooth(SmoothUniforms) }`;
  - `fn draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, frame: &Framing, draw: Draw)`:
    one full-screen triangle, single-sample into `target.view`. Classic (re)creates its `R8Uint`
    grid texture when the size changes and writes cells and palette with `queue.write_buffer`/
    `write_texture`.
  - `pub struct SmoothUniforms` (`#[repr(C)]`, Pod): the phase (0 black, 1 picture, 2 rot,
    3 white), the wipe n, the lens centre, f, φ and its fade-in, the rot params
    `(Xp, Yp, XA, YA)`, the flash add and whitening a, and the two LODs; built by
    `pub fn smooth_uniforms(s: f64, frame: &Framing) -> SmoothUniforms`.

What the shader does (spec §4.3–§4.8):
- Every pixel: its centre in reference units, `(ux, uy)`; the original pixel coordinates are
  `(ux, uy / 1.2)`.
- **Classic:** cell `(floor(ux), floor(uy / 1.2))` minus the grid origin; outside the grid, black.
  `textureLoad` the index; output `srgb_decode(pal[index] / 63)`, alpha 1.
- **Smooth, picture phase:** the picture coordinate clamped to the painted bounds
  ([47.5, 282.5] × [6.5, 189.5], pixel centres); the wipe mask at that clamped coordinate
  (per-row a1/a2 by integer ops on the row, AA over one pixel); the face by Catmull–Rom at the
  picture's LOD; inside the ball, the refracted sample, the
  tint arithmetic in display units, then the glint and the Fresnel rim, mixed by coverage × the
  fade-in.
- **Smooth, rot phase:** `(U, V)` at the pixel, Catmull–Rom on `rotpic` at its LOD (two levels,
  blended), the flash and whitening in display units, decode.
- The WGSL is assembled with `srr_gpu::srgb::with_wgsl`.

- [ ] **Step 1: Write the failing tests:**
  - `the_sphere_is_fitted_to_the_original`: `refract_radius(0.5)/0.5` is 0.619 ± 0.002, which is
    `250 / (59² + 50²)^0.69` within 0.002; the maximum of `refract_radius` over ρ in steps of
    0.1 is 24.7 ± 0.2 at ρ 50.3 ± 0.5; `refract_radius(60.0)` is `None`.
  - `the_tint_is_the_originals_at_the_centre_and_spot`: `tint(0, (0,0,1))` is within 0.5 of
    (0, 5, 15); at the spot normal H with ρ/R 0.77, the blue channel is above 30.
  - `smooth_lens_centre_tracks_the_path`: for f in 0..715, `smooth_centre(f as f64)` is within
    one pixel and one row of `path1[f] + 1.5`.
  - `view_transform_centres`: (160, 120) maps to NDC (0, 0) at 320×180 and 180×320; at 320×180,
    x 0 and 320 map to ∓0.75; at 180×320, y 0 and 240 map to ±0.4219 (240/568.9).
- [ ] **Step 2: Write the failing GPU tests** in `tests/lnszoom_golden.rs`. Render through
  `LnszoomPass` with `render_to_rgba_samples(gpu, w, h, SAMPLES, …)`, at ticks 20, 530, 1000,
  1500, 2448 and 3100, at 320×180 and 180×320, in both styles: 24 images, each checked with
  `golden::check("lnszoom-{tick}-{style}-{w}x{h}", …)`. Add golden-free assertions:
  - `black_and_white_frames`: every pixel black at ticks 0 and 1195, and every channel ≥ 254 at
    1196, 3195 and 4000, in both styles and shapes;
  - `classic_at_4_3_is_the_ports_frame`: classic at 1600×1200, ticks 1000 and 2448. Each pixel is
    5 × 6 output pixels; the 8-bit sRGB readback at (5X + 2, 6Y + 3) equals `round(255·pal[i]/63)`
    (the encode undoes the shader's decode) of `classic_frame`'s index i within 1/255, for every
    (X, Y);
  - `smooth_face_is_the_picture`: smooth at 1600×1200, tick 300: the pixel at original
    (160, 40)'s centre is within 6/255 of classic's (its 3×3 neighbourhood is indices 3–4).
  - `smooth_extends_the_painted_edge_in_9_16`: smooth at 180×320, tick 300. Every output pixel
    whose reference position is above the picture (row < 0) is within 3/255 of the pixel in the
    same output column on the first output row whose position is at painted row 6.5 or below
    (the clamp makes the column constant above it), and at least one of those columns (picture x
    266–276, row 6's stone) is not black. Classic at the same size and tick is black there.
- [ ] **Step 3: Implement.** Run once with `SRR_BLESS=1`, then **look at every blessed PNG** (read
  the image files):
  - 20: the face revealed in a broad diagonal band, from x 129–277 on row 0 to x 48–196 on row
    199, black outside it (smooth: the revealed painted edge also extends into the sides);
  - 530: the ball over the upper left of the forehead (path (121, 54)), the face showing through
    it at 39% with a blue tint;
  - 1000: the ball low on the right cheek (path (195, 127)), magnifying, clear glass with a blue
    tint; smooth shows its folded rim and a glint at the upper right;
  - 1500: a close-up of an eye, turned (k 304);
  - 2448: the face small and tiled, turned (k 1,252);
  - 3100: the tiles, washed toward white (whitening a 16).

  Portrait shows the same mapping with more above and below. In the face phases, smooth
  extends the picture's painted edge into that area (streaks of the edge rows' stones and chin)
  with the ball drawn over it, and classic is black there (the original's black border extended,
  the lens kept inside the picture). The rotozoomer shows more tiles. Compare each image by eye with the
  port's frame at the same tick:
  `secondreality --part lnszoom --headless --no-audio --dump-frames 20,530,1000,1500,2448,3100 --dump-dir /home/ew/.cache/srr-scratch/lnszoom/look`.
  The dump is `.rgb`, 320×200; convert it with
  `ffmpeg -f rawvideo -pix_fmt rgb24 -s 320x200 -i f.rgb f.png`. Only then commit the PNGs.
- [ ] **Step 4:** Run the tests without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "lnszoom: the glass sphere and the full-screen pass, smooth and classic".

### Task 5: the `Lnszoom` effect and the registry entry

**Files:**
- Create: `effects/lnszoom/src/effect.rs`
- Modify:
  - `effects/lnszoom/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (add `lnszoom.workspace = true`);
  - `bins/remastered/src/registry.rs`.
- Test: `effects/lnszoom/tests/effect.rs`; the unit test in `registry.rs`

**Interfaces:**
- `lnszoom::Lnszoom`, with `fn new(style: Style) -> Lnszoom` and `impl Effect<Gpu>`:
  - `duration()` is `Time::from_ticks(3196.0)` and `name()` is `"lnszoom"`;
  - `prepare` builds the `LnszoomPass` once;
  - `render`: classic uses the whole tick `min(⌊t.ticks()⌋, 3195)` (and 3195 beyond), builds
    `classic_grid` and `classic_palette`; smooth uses `s = min(t.ticks(), 3195.0)` and
    `smooth_uniforms`. It records and submits its own encoder, and works with a target of any
    sample count, because it draws into `view`.
- A new `EffectEntry`, appended to `registry::EFFECTS`:
  `name: "lnszoom"`, `title: "LNS&ZOOM - lens and rotozoomer"`,
  `music: srr_music::LNSZOOM_START`, `make: |style| Box::new(lnszoom::Lnszoom::new(style))`.
  The module is MUSIC1, which `assets::module` already serves.
- **The unknown-name test.** `an_unknown_part_lists_the_names` uses an unregistered name; once
  DDSTARS' plan has landed it is `"lnszoom"`. Whatever it is now, if it is `"lnszoom"`, change it
  to `"u2e"`, which no plan registers. Then grep `bins/` for `"lnszoom"` in tests before you
  finish.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_lnszoom_and_lasts_3196_ticks`.
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, render tick
    1000.5 on a fresh `Lnszoom`. On another, render ticks 0, 2448 and 300 first, then 1000.5.
    The pixels must be equal, in both styles. Do the same at 180×320, and at tick 2600.25.
  - `after_the_end_the_last_frame_holds`: ticks 3195.5, 3196 and 5000 give equal (white) frames.
  - `the_effect_draws_the_pass_goldens`: tick 1000 rendered through `Effect::render`, in both
    styles at 320×180, matches `lnszoom-1000-{style}-320x180`.
  - In `registry.rs`:
    - `find("lnszoom")` gives the entry, with `music.order == 45`, `music.pre_roll == 490` and
      `music.skip == 0`;
    - `find("u2e")` is an error that lists every name.
- [ ] **Step 2:** Run `cargo test -p lnszoom --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then check by hand:
  - Run `cargo run --release -p remastered -- --part lnszoom`, then again with `--aspect 9:16`
    and with `--style classic`. On WSLg a window should play the part with its music.
  - Run
    `SRR_EXPORT_LIMIT=20 cargo run --release -p remastered -- --part lnszoom --export out/lnszoom.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 export. Extract frames at 8 s and 17.2 s with ffmpeg and read them.
  - These should be seen landing:
    - the face whole at 0.49 s (tick 34);
    - the ball entering at 6.76 s (474), its first bounce at 7.98 s (559), gone at 16.28 s
      (1141);
    - black at 17.05 s (1195), the white flash at 17.07 s (1196), normal colours at 17.27 s
      (1210);
    - the flat black frames at 43.58 s (3054), the whitening from 43.79 s (3069), all white at
      45.56 s (3193); the end at 45.60 s.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 5: Commit:** "lnszoom: the Lnszoom effect and its registry entry".

### Task 6: the README

**Files:**
- Modify: `README.md`

- [ ] **Step 1:** Add LNS&ZOOM (the glass ball over the demon face, and the rotozoomer) to the
  list of effects done, and `lnszoom` to the `--part NAME` names, in the order the effects are
  registered.
- [ ] **Step 2:** Check that every name in `registry::EFFECTS` appears in the README's `--part`
  list, and nothing else does.
- [ ] **Step 3: Commit:** "README lists LNS&ZOOM".
