# Remastered 3DSINFLD Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add 3DSINFLD to the player, live and exported, at any shape and refresh rate, in
`smooth` and `classic` styles, on the original's music cues. 3DSINFLD is a low flight over a
rolling blue height field: the terrain rises into view, the camera swings left and right, and at
the end the terrain sinks away to black.

**Architecture:** A new effect crate, `effects/sinfld` (the port's module is `coman`; the
registry name `3dsinfld` is not a Rust identifier), in the GLENZ/MINVBALL pattern:
- CPU data modules:
  - `SIN1024`, the wave tables and `zwave`;
  - a one-time replay of the port's loop (1,006 shots: heading, cursors, `startrise`);
  - the palette;
  - classic's CPU raster: the port's fixed-point march per column (original mode exact; extended
    columns and rows for recomposed grids);
  - smooth's world model (basis, camera, projection, averaged tables, patch list);
  - a `Timeline` that turns a tick into a `SinfldState`.
- One WGSL module: classic's palette pass over the index grid; smooth's terrain mesh pass.
- `srr-music` gains `SINFLD_START`, and `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`. The replay runs once, in `Timeline::new`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-engine` at tag `v2026-10-31.0`). `sha2` as a pinned dev-dependency for the
port-hash test (the TECHNO ruling; reuse its workspace entry). Two new assets.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-3dsinfld-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick and §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/coman.rs` (`wflip`, `zwave`, `labels`, `palette`, `wave_word`,
  `add32`, `adc_ax`, `adc_ecx`, `theloop`, `docol`, `Coman::render`, `Coman::iteration`, and the
  tests);
- `parts/sin1024.rs`.

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary (`--part 3dsinfld --headless --no-audio --frames 2100
--positions …`, and a `--block 3` run), or from a Python model of the port that reproduces all
2,100 dumped `.idx` frames with 0 differing pixels.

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
  - This plan starts from `main` after TUNNELI, TECHNO and MINVBALL have merged: `Start::skip`
    exists (`SINFLD_START` gets `skip: 0`), `sha2` is a workspace dev-dependency, and the
    registry's unknown-part test uses `"3dsinfld"`, which Task 5 switches to `"ddstars"`.
  - If one of them has not merged, say so in the report and adapt (no `skip` field; add `sha2`
    pinned; keep whatever unknown name is unregistered).
- **Colour:** every palette value is a 6-bit display value: divide by 63, then decode sRGB to
  linear with `srr_gpu::srgb` (WGSL via `srr_gpu::srgb::with_wgsl`, CPU checks via
  `srr_gpu::srgb::decode`).

## Review Focus

1. **March fidelity.** `march` must be the port's `theloop` exactly: the swapped halves, `add32`
   and the `adc` carries, `_@seek1a`'s carried compare flag (`cf = ax < bx` after a taken
   `jge`), the 3-deep hit loop, the double stride from label 64, the `& 0xFFFE` masks, C
   truncating division in `xa`/`ya`. The port-hash test is the arbiter. Task 2.
2. **One picture, one shot.** The classic raster is a function of one shot and the grid only; no
   buffer persists between calls (a cache keyed by `(shot, grid)` is fine). Task 2.
3. **The extension must not touch the original region.** The second march paints only rows above
   199 (vbuf index > 199); extra columns never change the cursor advance (column 80 only, in the
   replay). Task 2.
4. **Precision.** The cursors reach 294,000 bytes. World positions go to the GPU eye-relative in
   f32; the eye's (P, Q) is reduced mod 65,536 in f64 first. Task 3/4.
5. **Interpolation.** `rot`, the cursors and `sr` are interpolated between consecutive shots
   only; κ is clamped to [0, 1004]; ticks before 2 are black. Task 3.
6. **Texture and buffer lifetimes.** The grid texture is recreated only when the grid's size
   changes, the height buffers once; nothing size-dependent is created per frame, and a 0×0
   frame never reaches them. Task 4.
7. **Seeking and export determinism.** Rendering tick 1500.5 cold equals rendering it after
   other ticks. Task 5.

---

### Task 1: `SINFLD_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces `pub const SINFLD_START: Start = Start { song: "MUSIC1", order: 91, skip: 0, pre_roll: 527, tick_offset: <found> }`,
  re-exported from `srr_music`.
- Its comment states:
  - order 91 is the port's `music_for_part("3dsinfld")`;
  - 527 is the port's `coman::MUSIC_PRE_ROLL`: it leaves the published row at 91:63 and the
    effect's tick 0 reads 93:0, where `MAIN.C:56`'s gate opens;
  - `tick_offset` was found by search against the port's per-tick CSV (spec §3.1);
  - no `skip`: block 3 is the `--part` run shifted by 14,615 ticks (spec §3.1).

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part 3dsinfld --headless --positions` run (measured 2026-11-02): the published
// position at these effect ticks. Each pair is the last tick of a row, then the first of the next.
const SINFLD_ANCHORS: [(i64, (u8, u8)); 14] = [
    (-1, (91, 63)), (0, (93, 0)), (7, (93, 0)), (8, (93, 1)),
    (516, (93, 63)), (517, (94, 0)), (1034, (94, 63)), (1035, (95, 0)),
    (1551, (95, 63)), (1552, (96, 0)), (1834, (96, 34)), (1835, (96, 35)),
    (2012, (96, 56)), (2013, (96, 57)),
];
#[test] fn sinfld_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC1, &SINFLD_START).unwrap();
    for (tick, pos) in SINFLD_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_sinfld_gate_sink_and_break_read_musplus() {
    let mut m = Music::new(MUSIC1, &SINFLD_START).unwrap();
    assert_eq!(m.effect_tick(), -1);
    assert_eq!(m.musplus(), -1); // the gate is still shut
    m.poll();
    assert_eq!(m.musplus(), 0); // tick 0: MAIN.C:56 passes
    while m.effect_tick() < 1835 {
        let p = m.musplus();
        assert!(!(p > -30 && p < 0), "early sink cue {p} at {}", m.effect_tick());
        m.poll();
    }
    assert_eq!(m.musplus(), -29); // tick 1835: 96:35, the sink's cue
    while m.effect_tick() < 2013 {
        let p = m.musplus();
        assert!(!(p > -8 && p < 0), "early break {p} at {}", m.effect_tick());
        m.poll();
    }
    assert_eq!(m.musplus(), -7); // tick 2013: 96:57; the render at 2014 breaks
}
```

- Also add `the_sinfld_pre_roll_fills_the_ring`: draining right after
  `Music::new(MUSIC1, &SINFLD_START)` yields exactly `m.player.ring_capacity()` samples (the instance method) (the 527
  pre-roll polls overflow the ring; TECHNO and MINVBALL have the same check).
- [ ] **Step 2:** Run `cargo test -p srr-music sinfld`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try every value from 520 to 535, and take
  the one for which every anchor matches. Expect 528. If no value fits, stop and report. Do not
  loosen the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: 3DSINFLD start, pinned to the port's per-tick rows".

### Task 2: `effects/sinfld`, the replay, the palette and classic's raster

**Files:**
- Create: `assets/COMAN/W1DTA.BIN` and `assets/COMAN/W2DTA.BIN`, copied byte for byte from the
  port's `assets/COMAN/`; add their rows to `assets/PROVENANCE.md` (SHA-256
  `3cca133f1eaa7b1dd714688959d477fad401919270cb2cbaaf3faea42db42410` and
  `dcff14a8420a66603b5e17fa93a232187c74dc944cb7cf96c58c90e0ae387d61`)
- Create: `effects/sinfld/Cargo.toml` (srr-core, srr-gpu, wgpu, bytemuck, anyhow; dev: sha2),
  `effects/sinfld/src/{lib.rs,tables.rs,replay.rs,palette.rs,march.rs,raster.rs}`
- Modify: the root `Cargo.toml` (`sinfld = { path = "effects/sinfld" }`)
- Test: unit tests in each module

**Interfaces:**
- Produces:
  - `tables::SIN1024: [i16; 1024]` (copied from `parts/sin1024.rs`);
  - `tables::W1DTA: &[u8]`, `tables::W2DTA: &[u8]` (`include_bytes!` of the assets) and
    `tables::Waves { pub w1: Vec<i16>, pub w2: Vec<i16> }` with `Waves::load() -> Waves`
    (32,768 little-endian words each) and `fn word(&self, table: usize, at: u16) -> i16`
    (the port's `wave_word`: byte offset `at & 0xFFFE`);
  - `tables::zwave(j: usize) -> i16` (truncating) and `tables::zwave_f(j: f64) -> f64`
    (`16·sin(2π·3j/192)`);
  - `replay::{SHOTS: usize = 1006, RISE_FIRST: usize = 917, LAST_SHOWN: usize = 1004}`,
    `replay::Shot { pub k: usize, pub tick: i64, pub rot2: i32, pub rot: i32, pub r: i32, pub xw: i32, pub yw: i32, pub sr: i32 }`,
    `replay::replay() -> Vec<Shot>` (spec §4.1), `replay::tick(k: usize) -> i64`,
    `replay::shown(t: i64) -> Option<usize>` (spec §3);
  - `palette::palette() -> [[u8; 3]; 256]` (the port's `palette()`, spec §4.7);
  - `march::{FIRST_RAY_DIR: u32 = 0xEC00_FFFA}`, `march::wflip(u32) -> u32`,
    `march::dirs(r: i32, x: i32) -> (i32, i32)` (`(xa, ya)`, truncating),
    `march::march(col: &mut [u8], waves: &Waves, si: u16, di: u16, xs: u16, ys: u16, row: usize, ray_dir: u32, min_row: usize)`:
    the port's `theloop` writing `col[row]` instead of `vbuf[bp]` (each `bp −= 160` is
    `row −= 1`), painting nothing below `min_row` and returning when the next row would be;
  - `raster::Grid { pub a0: i32, pub row0: i32, pub cols: u32, pub rows: u32 }`,
    `Grid::ORIGINAL = Grid { a0: 0, row0: 0, cols: 160, rows: 200 }`,
    `Grid::for_framing(&Framing) -> Grid` (cells of 2 × 1 reference pixels covering
    `fit_inside(320, 240)` centred on (160, row 100); compare with a 1e-9 tolerance so 4:3
    outputs give exactly `ORIGINAL`), `fn bottom(&self) -> i32` (`row0 + rows`);
  - `raster::shift(sr: i32, bottom: i32) -> i32` (`sr·(bottom − 70)/130`, integer);
  - `raster::classic(waves: &Waves, shot: &Shot, grid: &Grid) -> Vec<u8>`: `cols × rows`
    indices, row-major. Per column, `march` from row 199 with `FIRST_RAY_DIR` and `min_row` 0;
    if `bottom − 11 > 199`, a second `march` from `R_max = bottom − 11` with
    `wflip((−(R_max − 69)·2560) as u32)` and `min_row` 200. Cell (a, s) is
    `col[a][s − 10 − shift]` when in `0..=R_max`, else 0 (spec §4.3);
  - `raster::to_320(cells: &[u8], grid: &Grid) -> Vec<u8>`: each cell doubled horizontally
    (the test-side 320-pixel frame).

- [ ] **Step 1: Write the failing tests:**
  - `wflip_swaps_the_halves` (port test of that name) and `zwave(0) == 0`, `zwave(16) == 16`,
    `zwave(32) == 0`, `zwave(48) == -16` (truncating `16·sin(2π·3j/192)`; label values from the
    port's `the_zwave_is_the_generators_three_sines_at_the_labels_it_emits` if they differ).
  - `the_replay_matches_the_port`: shots 0, 1, 3, 22, 80, 500, 917, 972, 996 and 1005 have the
    `(tick, rot, r, xw, yw, sr)` of spec §4.1's table; `rot2 == 4(k + 1)`; `replay().len() == 1006`.
  - `pictures_follow_the_flip`: `shown` at T 0, 1, 2, 3, 4, 7, 8, 9, 10, 2012, 2014, 3000 is
    None, None, 0, 0, 1, 1, 2, 2, 3, 1004, 1004, 1004; `tick(2) == 4`, `tick(3) == 8`,
    `tick(1005) == 2012`.
  - `the_palette_is_the_ports`: entries 0, 1, 8, 37, 100, 223 are (0,0,0), (0,0,0), (1,0,0),
    (19,0,16), (0,27,54), (0,63,63); 30, 50, 70, 117, 127 are (15,0,12), (12,0,24), (0,7,36),
    (0,39,63), (0,46,63); 224..=231 and 240..=255 black; 232..=239 are `((a − 4).max(0)/2, 0, 0)` for
    a = 23 down to 16.
  - `dirs_are_the_columns_steps`: `dirs(0, 0) == (0, 74)`; `dirs(0, x)` for x −80, 79 against
    the port's `Coman::render` formula.
  - `classic_frames_hash_to_the_ports`: `to_320(&classic(&waves, &shots[k], &Grid::ORIGINAL), …)`
    with `k = shown(T)` (all zeros when None) has SHA-256:
    - T 0, 1948: `4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74` (all black)
    - T 48: `190c8f8a6cfc444256143540674c33e7edf7974b9f97921c4cc6c240f4178e8c`
    - T 164: `0a134ddc32c3d2aa4764ae459df84e6f0908223d3aa5ffd35723f92ceb796125`
    - T 500: `1fbea10758f6d376946eb3dd6b57a03a248cda0ddb07dfbddf82545ce2658827`
    - T 1046: `09aa67b31b9c94375f0de5063cc571b171090b275b2253ba2da51e0100b1a9cb`
    - T 1838: `d35e9ae7719b1a8478730a8e2faf837a1205d942c672a8023d1cc082933c3617`
    - T 1947: `9039d2859d76780c663044e88f0ab02a2432710286b8817bb21dab2f952d3cd7`

    These are the port's `3dsinfld_00TTTT.idx` dumps. 1046 holds the crest wrap (spec §4.4);
    1838 the first sink picture; 1947 the last inked one.
  - `the_crest_wraps_to_black`: in the original-mode picture 521 (tick 1046), 96 pixels
    (48 cells) have index 1 or 2 (black entries); picture 500 has none.
  - `grids_cover_the_output`: 320×180 gives `(−27, 0, 214, 200)`; 180×320 gives
    `(0, −138, 160, 476)`; 1600×1200 and 320×240 give `Grid::ORIGINAL`.
  - `extended_grids_keep_the_original_region`: at ticks 500, 1046 and 1900 in the 16:9 grid,
    and 500 and 1046 in the 9:16 grid, the cells of the original 160 × 200 region equal original
    mode.
  - `recomposed_rise_and_sink` (model values): the first picture with any non-zero cell is 19
    (tick 42) in the 9:16 grid and 22 (tick 48) in the original; the first all-zero picture from
    917 on is 972 (tick 1948) in the original, 973 (tick 1950) in 16:9, 977 (tick 1958) in 9:16;
    in the 9:16 grid at tick 500 every cell of rows 101..=337 is non-zero.
- [ ] **Step 2:** Run `cargo test -p sinfld`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the Interfaces items, adapting the port's functions. Copy the assets
  and update PROVENANCE.md.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "sinfld: the port's replay, palette and march, hashed against the port".

### Task 3: smooth's world and the `Timeline`

**Files:**
- Create: `effects/sinfld/src/{world.rs,timeline.rs}`
- Test: unit tests in each

**Interfaces:**
- Produces:
  - `world::{PHI: f64 = 2π·177/1024, STEP_BYTES: f64 = 160.0, Z_PER_H: f64 = 15.36, FOCAL: f64 = 320.0, PRINCIPAL_X: f64 = 161.0, HORIZON_ROW: f64 = 79.5 (the principal point's row, not the visible horizon: the drop bends the ground up), J_FADE: f64 = 168.0, J_MAX: f64 = 192.0, GROUND_OFFSET: f64 = 240.0, AVERAGE_WORDS: usize = 256, CELL_BYTES: f64 = 48.0, PATCH_QUADS: u32 = 32}`;
  - `world::to_pq([f64; 2]) -> [f64; 2]` (`P = X`, `Q = −sin φ·X + cos φ·Y`) and
    `world::from_pq([f64; 2]) -> [f64; 2]`;
  - `world::averaged(waves: &Waves) -> [Vec<f32>; 2]`: each table circularly averaged over the
    256 words `i − 128 ..= i + 127`;
  - `world::height(tables: &[Vec<f32>; 2], pq: [f64; 2]) -> f64` (`W1s(P/2) + W2s(Q/2)`, linear
    interpolation, wrapping at 32,768 words) and `world::gradient(...) -> [f64; 2]` (per byte, in X, Y);
  - `world::Camera { pub eye: [f64; 2], pub psi: f64, pub shift: f64 }` (eye in world bytes,
    one step ahead of the cursor; `psi` in radians; `shift` in rows),
    `fn right(&self) -> [f64; 2]`, `fn forward(&self) -> [f64; 2]`;
  - `world::drop(n: f64) -> f64`: the march's `d(n)` (`n` for n ≤ 64, `64 + (n − 64)/2` beyond;
    spec §4.2), and `world::ground_z(h: f64, j: f64) -> f64` (`15.36·(h − 240 + zwave_f(j) + drop(j))`);
  - `world::project(cam: &Camera, l: f64, f: f64, z: f64) -> (f64, f64)`: `(x_ref, row)` per
    spec §4.5;
  - `world::colour_index(h: f64, j: f64) -> f64` (`min((h + zwave_f(j) − 100 − j/8 + 256)/2, 127)`);
  - `world::patches(cam: &Camera, frame: &Framing) -> Vec<[f32; 2]>`: eye-relative origins of
    the 1,536-byte patches overlapping the view wedge out to `J_MAX` steps (with one patch of
    margin), at most 2,048;
  - `timeline::{DURATION_TICKS: f64 = 2015.0}`, `timeline::kappa(ticks: f64) -> Option<f64>`
    (spec §4.6);
  - `timeline::SinfldState { pub picture: Option<f64>, pub sr: f64 }` (`picture` whole in
    Classic, κ in Smooth; `sr` the shot's in Classic, interpolated in Smooth);
  - `timeline::Timeline { new() -> Timeline, fn at(&self, ticks: f64, style: Style) -> SinfldState, fn camera(&self, state: &SinfldState, frame: &Framing) -> Camera, fn shots(&self) -> &[Shot], fn waves(&self) -> &Waves, fn heights(&self) -> &[Vec<f32>; 2] }`.
    `at` from 2015 on returns the state at 2014.999. `camera` interpolates `rot` (ψ = 2π·rot/8192),
    the cursors and `sr` between shots ⌊κ⌋ and ⌊κ⌋ + 1, and computes `shift = sr·(B − 70)/130`
    with B the output's bottom edge in 200-line rows.

- [ ] **Step 1: Write the failing tests:**
  - `the_world_basis_reproduces_the_columns`: for every r in 0..=165 and x in −107..=106, the
    (P, Q) of `x·right + 160·forward` at ψ = 2πr/1024 is within 2.0 bytes of `dirs(r, x)` (the
    model's worst case is 1.95).
  - `to_pq_and_from_pq_invert`: within 1e-9 at (294,000, −18,644) and (−5, 7).
  - `the_projection_is_the_marchs`: `drop(64.0) == 64.0`, `drop(100.0) == 82.0`,
    `drop(192.0) == 128.0`; with shift 0 and zwave left out, flat `bx = −200` at label 100
    (`z = 15.36·(−200 + drop(100))`) projects with `project(l 4000, f 16000, z)` to
    `(241.0, 109.708)` within 1e-9 (the first pixel row whose centre lies below it is 110, i.e.
    vbuf row 100, where the Python model's march over flat `bx = −200` paints its last row by
    label 100); `project(0, f, 0)` is `(161.0, 79.5)` for any f > 0.
  - `the_tables_are_averaged`: `W1s[0] == 1.0703125`, `W1s[1000] == 2.44140625`,
    `W2s[0] == 0.6640625`, `W2s[1000] == 2.3828125`, `W1s[32767] == 1.078125`.
  - `the_colour_index_clamps_where_classic_wraps` (`h` is `W1 + W2`): `colour_index(0.0, 0.0) == 78.0`;
    `colour_index(100.0, 0.0) == 127.0` (classic's `dl` there is 0: v = 0 wraps).
  - `kappa_follows_the_flip`: `kappa(1.9)` is None; `kappa` at 2, 3, 4, 6, 8, 100, 2012 is 0,
    0.5, 1, 1.5, 2, 48, 1004; `kappa(2014.5) == Some(1004.0)`.
  - `the_timeline_follows_the_ports_ticks`: Classic `at(48.7)` is picture 22 with `sr` 115;
    Smooth `at(1838.0)` has `picture == Some(917.0)`, `sr == 2.0`, and `at(1839.0)` has
    `sr == 3.0`; `at(5000.0) == at(2014.999)` in both styles.
  - `the_camera_follows_the_replay`: at κ 500.0, `to_pq(eye − 160·forward)` is
    `(147020, −10108)` within 1e-6 (mod 65,536 not applied) and ψ = 2π·18/8192; at κ 500.5 the
    eye is the midpoint of κ 500 and 501's.
  - `patches_cover_the_wedge`: at κ 500, 320×180 and 180×320, every ground point at depth j in
    {14, 64, 191} and the output's left, centre and right columns lies in a listed patch; the
    lists have at most 2,048 entries.
- [ ] **Step 2:** Run `cargo test -p sinfld`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "sinfld: smooth's world model, the patch list and the timeline".

### Task 4: the passes and the goldens

**Files:**
- Create: `effects/sinfld/src/{pass.rs,sinfld.wgsl}`
- Test: `effects/sinfld/tests/sinfld_golden.rs`, plus `tests/golden/3dsinfld-*.png` (blessed)

**Interfaces:**
- Produces `pass::SinfldPass` with `fn new(gpu: &Gpu, timeline: &Timeline) -> SinfldPass`
  (uploads the averaged tables into two read-only storage buffers, once) and
  `fn draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, timeline: &Timeline, state: &SinfldState, frame: &Framing, style: Style)`;
  `pub fn view_transform(frame: &Framing) -> [f32; 4]` (reference units `(x, 1.2·row)` to NDC
  through `fit_inside(320.0, 240.0)`, centred on (160, 120)).

What the shaders do (spec §4.3, §4.6, §4.8):
- Classic: `fs_classic` reads the `R8Uint` grid texture at `(⌊x_ref/2⌋ − a0, ⌊row⌋ − row0)`,
  the palette entry (128 × vec4 in the uniform block), `/63`, decode. The grid is
  `raster::classic(…, Grid::for_framing(frame))`, uploaded with `queue.write_texture` when the
  picture or the grid changes; the texture is recreated only when the grid's size changes. Black
  when `picture` is None.
- Smooth: one pipeline over the instanced patch (33 × 33 vertices, 32 × 32 quads, one index
  buffer), depth test `Less` against the target's `depth_view`, the target's sample count.
  - `vs_terrain`: world offset = instance origin + vertex × 48; (P, Q) = eye's (P, Q) mod 65,536
    + the basis applied to the offset; `h` from the buffers; `j` = forward depth / 160;
    `Z = ground_z(h, j) = 15.36·(h − 240 + zwave_f(j) + drop(j))`; clip position from the pinhole of spec §4.5 through
    `view_transform`, with depth from near 50 and far 31,000 bytes. Passes the eye-relative
    world offset and `j`.
  - `fs_terrain`: recomputes `h` and the gradient at the fragment's world point, the colour
    index, the palette (interpolated between entries), the relief light, the far fade, discards
    at `j > 192`; `/63`, decode.
  - Cleared to black; draws into `msaa_view` when the target has samples, resolving into `view`.
- Uniforms: one block, written with `queue.write_buffer` per draw.

- [ ] **Step 1: Write the failing golden tests.** Through `SinfldPass` (one `Timeline`), ticks
  100, 500, 1046 and 1880, at 320×180 and 180×320, both styles: 16 images, each through
  `golden::check("3dsinfld-{tick}-{style}-{w}x{h}", ...)`. Golden-free assertions:
  - `black_before_the_rise_and_after_the_sink`: ticks 20 and 1990, both styles and shapes, every
    pixel black;
  - `classic_cells_are_the_cpu_frame`: Classic at 1600×1200, tick 500 (`Grid::ORIGINAL`, 10 × 6
    pixels a cell): the centre pixel of each cell equals `encode(decode(pal[index]/63))` of the
    CPU original mode within 1/255;
  - `portrait_shows_foreground_below_the_frame`: 180×320, tick 500: below reference row 300,
    classic has no black pixel and smooth fewer than 1%;
  - `the_grid_texture_follows_the_target`: Classic at 320×180, then 180×320, then 320×180: the
    third frame equals the first, and the texture is recreated twice.
- [ ] **Step 2:** Run `cargo test -p sinfld --test sinfld_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Run once with `SRR_BLESS=1` and **look at every blessed PNG** (Read
  the image files):
  - 100: the terrain's upper part in the lower half of the frame, rising; black above;
  - 500: rolling blue and cyan hills to a ragged (classic) or fading (smooth) far edge near
    mid-height, darker purple hollows, black sky;
  - 1046: hills seen nearly head-on; classic shows a dark notch on a bright crest near the
    bottom right;
  - 1880: the terrain sinking, its far hills around row 130;
  - portrait shows black sky above and near foreground hills below.
  Compare each by eye with the port's frame at the same tick:
  `secondreality --part 3dsinfld --headless --no-audio --dump-frames 100,500,1046,1880 --dump-dir <scratch>`
  (`.rgb`, 320×200; `ffmpeg -f rawvideo -pix_fmt rgb24 -s 320x200 -i f.rgb f.png`). Classic
  should match the 4:3 part; smooth should show the same hills in the same places, smoother.
  Only then commit them.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "sinfld: classic's palette pass and smooth's terrain mesh".

### Task 5: the `Sinfld` effect and the registry entry

**Files:**
- Create: `effects/sinfld/src/effect.rs`
- Modify:
  - `effects/sinfld/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (add `sinfld.workspace = true`);
  - `bins/remastered/src/registry.rs`.
- Test: `effects/sinfld/tests/effect.rs`; the unit test in `registry.rs`

**Interfaces:**
- `sinfld::Sinfld`, with `fn new(style: Style) -> Sinfld` and `impl Effect<Gpu>`:
  - `duration()` is `Time::from_ticks(2015.0)` and `name()` is `"3dsinfld"`;
  - `prepare` builds the `Timeline` and the `SinfldPass` once;
  - `render` records and submits its own encoder, as `Glenz` does, and works with a target of any
    sample count.
- A new `EffectEntry`, appended to `registry::EFFECTS`:
  `name: "3dsinfld"`, `title: "3DSINFLD - sinus field flight"`,
  `music: srr_music::SINFLD_START`, `make: |style| Box::new(sinfld::Sinfld::new(style))`.
  The module is MUSIC1, which `assets::module` already serves.
- **The unknown-name test.** `an_unknown_part_lists_the_names` uses `"3dsinfld"` once
  MINVBALL's plan has landed. Change its unknown name to `"ddstars"`, which no plan registers
  yet. Then grep `bins/` for `"3dsinfld"` in tests before you finish.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_3dsinfld_and_lasts_2015_ticks`.
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, render tick
    1500.5 on a fresh `Sinfld`. On another, render ticks 0, 600, 1900 and 1200 first, then 1500.5.
    The pixels must be equal, in both styles. Do the same at 180×320.
  - `after_the_end_the_last_frame_holds`: ticks 2014.9, 2015 and 4000 give equal (black) frames.
  - `the_effect_draws_the_pass_goldens`: tick 500 rendered through `Effect::render`, in both
    styles at 320×180, matches `3dsinfld-500-{style}-320x180`.
  - In `registry.rs`:
    - `find("3dsinfld")` gives the entry, with `music.order == 91` and `music.pre_roll == 527`;
    - `find("ddstars")` is an error that lists every name.
- [ ] **Step 2:** Run `cargo test -p sinfld --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then check by hand:
  - `cargo run --release -p remastered -- --part 3dsinfld`, then again with `--aspect 9:16` and
    with `--style classic`: on WSLg a window should play the part with its music;
  - `SRR_EXPORT_LIMIT=5 cargo run --release -p remastered -- --part 3dsinfld --export out/3dsinfld.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 one; extract one frame of each with ffmpeg and read it.
  - The terrain should be fully up at 2.34 s, start sinking at 26.2 s and be gone by 27.8 s,
    with the music's order-96 tail. Smoothness at 120 Hz is checked by the user on a native
    desktop; note that in the report.
- [ ] **Step 5: Commit:** "sinfld: the Sinfld effect and its registry entry".
