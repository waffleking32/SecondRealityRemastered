# Remastered DDSTARS Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add DDSTARS, the hidden starfield, to the player. It plays live and exports, at any
shape and refresh rate, in `smooth` and `classic` styles, with MUSIC0 from order 70. DDSTARS is a
field of blue-white stars rushing at the viewer. Because its ring of star buffers is never
cleared, every frame also shows the field's delayed copies, so the sky fills to a dense haze. Two
text blocks rise out of a slot and sink again.

**Architecture:** A new effect crate, `effects/ddstars`, in the GLENZ/TUNNELI pattern.
- CPU data modules:
  - the port's tables (LCG, `muldiv`, planes, palette);
  - the star model in closed form, with the one-time lives replay;
  - the four pass families of a frame;
  - the text wipe;
  - the grid and tiles;
  - a CPU classic composer, the exact oracle and test reference;
  - a `Timeline` that turns a tick into a `DdstarsState`.
- One WGSL module that evaluates every star on the GPU:
  - classic: a point pass into an OR grid, then a composite;
  - smooth: a compute pre-pass that culls and appends the on-screen comets (ruling DS4), an
    indirect draw of comet quads with `Max` blending, then the text.
- `srr-music` gains `DDSTARS_START`. `bins/remastered` gains a registry entry and serves MUSIC0.

The effect stays a pure function of `Time` and `Framing`. The lives replay runs once, in
`Timeline::new`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-engine` at tag `v2026-10-31.0`). `sha2` as a pinned dev-dependency for the
port-hash test (the TECHNO ruling; reuse its workspace entry). One new asset.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-ddstars-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick and §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/ddstars.rs`:
  - `Lcg`, `muldiv_tables`, `project`, `star_planes`, `fade_palette`;
  - `Ddstars::{initial_stars, star_pass, risetext, blit, advance}`;
  - the tests;
- `wiki/DDSTARS.md` and `docs/fidelity/ddstars.md`.

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary:
- `--part ddstars --headless --no-audio --dump-frames … --positions …`;
- the same with `--block U`, which gives identical frames and CSV;
- a Python model whose stateful and closed forms both reproduce the 30 dumped `.idx` frames byte
  for byte.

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
  - This plan starts from `main` after TUNNELI, TECHNO, MINVBALL and 3DSINFLD have merged.
    `Start::skip` exists (`DDSTARS_START` gets `skip: 0`), `sha2` is a workspace dev-dependency,
    and the registry's unknown-part test uses `"ddstars"`, which Task 4 switches to `"lnszoom"`.
  - If one of them has not merged, say so in the report and adapt: no `skip` field; add `sha2`
    pinned; keep whatever unknown name is unregistered.
  - DDSTARS is the first MUSIC0 effect. If another plan has already taught `assets::module`
    MUSIC0, reuse it.
- **Colour:** every palette value is a 6-bit display value. Divide by 63, then decode sRGB to
  linear with `srr_gpu::srgb` (WGSL via `srr_gpu::srgb::with_wgsl`, CPU checks via
  `srr_gpu::srgb::decode`).

## Review Focus

1. **The closed form is the port.** The checks are:
   - `W`, the respawn walk, the life index, `limit` and the pass kinds against the stateful
     replay, every pass −100…5169;
   - the RNG order of respawns, which is pass then slot;
   - `i32` floor shifts.

   The port-hash test is the arbiter. Task 2.
2. **CPU and GPU agree bit for bit in classic.** The WGSL uses the same integer tables and `>>` on
   `i32`; the per-plane `Max` into `Rgba8Unorm` is OR. The grid readback test is the arbiter.
   Task 3.
3. **The original region is untouched in classic.** Tiles other than (0, 0) never write a cell in
   columns 0–319 and scanlines 0–399. Task 2 (CPU) and Task 3 (GPU).
4. **Continuity in smooth.** At `f → 1` each member meets the next tick's member `s + 1`. Members
   drop out only where the pass is missing or the slot respawns. The tail never crosses a life.
   The expected pops: once every 64 ticks per family, a new oldest member appears at `s = −100`
   (its smallest `s` wraps), and members appear and vanish across the 900–1199 gap. Task 2
   (CPU test) and Task 3.
5. **Lifetimes.** The grid texture is recreated only when the grid's size changes. The lives
   buffers are created once, and the comet buffer once, at its maximum size (`members × tiles ×
   1024` records, from the 400-member, `A, B ≤ 8` bound, or grown on demand, never shrunk). Nothing
   size-dependent is created per frame, and a 0×0 frame never reaches them (tested). Task 3.
6. **Seeking and export determinism.** `Max` blending is order-independent, so neither the compute
   pass's append order nor the draw order changes a pixel. Rendering tick 4000.5 cold equals
   rendering it after other ticks. Task 4.
7. **The compute pre-pass** (ruling DS4). The atomic counter is reset per frame (a
   `clear_buffer` or a write before the dispatch), the indirect arguments are built from it on the
   GPU, and the cull matches the CPU's `comets::on_screen` count. Task 3.

---

### Task 1: `DDSTARS_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces `pub const DDSTARS_START: Start = Start { song: "MUSIC0", order: 70, skip: 0, pre_roll: 0, tick_offset: <found> }`,
  re-exported from `srr_music`.
- Its comment states:
  - order 70 is the port's `music_for_part("ddstars")` (`SECOND U`'s restart, `MAIN/U2.ASM:889-894`);
  - there is no pre-roll: the port's `MusicStart::for_part("ddstars", None)` starts the music
    with frame 0, and `--block U` is identical;
  - `tick_offset` was found by search against the port's per-tick CSV (spec §3.1);
  - there is no `skip` (ruling DS1).

- [ ] **Step 1: Write the failing tests** (the test module gains
  `const MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");`):

```rust
// The port's `--part ddstars --headless --positions` run (measured 2026-11-02; `--block U` is
// identical): the published position at these effect ticks. Each pair is the last tick of a row,
// then the first of the next.
const DDSTARS_ANCHORS: [(i64, (u8, u8)); 10] = [
    (20, (0, 0)), (21, (70, 1)), (32, (70, 1)), (33, (70, 2)),
    (756, (70, 63)), (757, (71, 0)), (3488, (74, 41)), (3489, (75, 0)),
    (5169, (77, 63)), (5170, (25, 0)),
];
#[test] fn ddstars_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC0, &DDSTARS_START).unwrap();
    for (tick, pos) in DDSTARS_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn ddstars_orders_start_on_the_ports_ticks() {
    // First tick of orders 72, 73, 74, 76, 77.
    let mut m = Music::new(MUSIC0, &DDSTARS_START).unwrap();
    for (tick, order) in [(1504, 72), (2251, 73), (2999, 74), (4050, 76), (4610, 77)] {
        while m.effect_tick() < tick - 1 { m.poll(); }
        assert_eq!(m.position().0, order - 1, "before {tick}");
        m.poll();
        assert_eq!(m.position(), (order, 0), "at {tick}");
    }
}
```

- [ ] **Step 2:** Run `cargo test -p srr-music ddstars`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try every value from 0 to 20, and take the
  one for which every anchor matches. Expect 1. If no value fits, stop and report. Do not loosen
  the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: DDSTARS start, MUSIC0 from order 70, pinned to the port's rows".

### Task 2: `effects/ddstars`, the CPU model and the port oracle

**Files:**
- Create: `assets/DDSTARS/TEXTS.16`, copied byte for byte from the port's `assets/DDSTARS/`.
  Add its row to `assets/PROVENANCE.md` (SHA-256
  `4a582ca51442dc2afb7f822c9b655c13361c86b4fc5dd22bcbda2805eab37912`).
- Create: `effects/ddstars/Cargo.toml` (srr-core, srr-gpu, wgpu, bytemuck, anyhow; dev: sha2),
  `effects/ddstars/src/{lib.rs,tables.rs,stars.rs,frame.rs,text.rs,grid.rs,timeline.rs}`
- Modify: the root `Cargo.toml` (`ddstars = { path = "effects/ddstars" }`)
- Test: unit tests in each module

**Interfaces:**
- **`tables`**
  - `Lcg` (`new`, `next() -> u16`), copied from the port.
  - `muldiv() -> &'static [[u16; 256]; 2]` (`[y, x]`).
  - `planes(z: u8) -> u8`: 1, 2 or 3.
  - `TEXTS_16: &[u8]` (`include_bytes!`) and `text_planes() -> [Vec<u8>; 2]` (40 bytes a row,
    200 rows, from offset 0x40, 80 bytes a row).
  - `palette(b: u8) -> [[u8; 3]; 8]`: the port's `fade_palette`, entries 0–7.
  - `fade_b(tick: i64) -> u8`, which is `min(8(tick + 1), 255)` for `tick ≤ 32` and 255 after.
- **`stars`** (spec §4.1)
  - `STARS: usize = 1024`, `FIRST_PASS: i32 = -100`, `LAST_PASS: i32 = 5169`.
  - `Kind { One, Two }` and `kind(s: i32) -> Option<Kind>`.
  - `walks(i: usize, s: i32) -> u32`, `z0(i: usize) -> u8`, `depth(i, s) -> u8`,
    `respawns(i, w: u32) -> bool` and `life(i, w: u32) -> u32`.
  - `limit(s: i32) -> u16`.
  - `Lives { pub offset: Vec<u32>, pub xy: Vec<[i16; 2]> }` and `Lives::replay(last: i32) -> Lives`.
    `offset` has 1,025 entries; slot `i`'s lives are `xy[offset[i]..offset[i + 1]]`.
  - `Event { pub row: i32, pub col: i32, pub planes: u8 }`.
  - `events(lives: &Lives, s: i32, tile: (i32, i32), extended: bool) -> Vec<Event>`. The tile is
    `(a, b)`, with `X = x + 1024a` and `Y = y − 1024b`. With `extended == false`, only the
    original bounds are kept (`0..=99`, `0..=319`); otherwise only `row ≤ 99`.
- **`frame`** (spec §4.2)
  - `Family { Top, TopEcho, Bottom, BottomEcho }`, with `delay()` 1, 18, 33, 50 and `echo()`.
  - `members(t: i64) -> Vec<(i32, Family)>`: every `s = t − delay − 64k ≥ −100` whose pass
    exists (echo families: `Two` passes only). Empty for `t < 1`.
  - `scanline(row: i32, family: Family) -> i32`: `2ρ` for the top half, `398 − 2ρ` for the bottom.
- **`text`** (spec §4.5)
  - `MARKS: [(i64, usize); 2] = [(1199, 1), (3199, 101)]` (mark tick, first source row).
  - `band(ticks: f64) -> Option<(usize, f64)>`: the block's first source row and `A`. `A` is
    whole when `ticks` is whole, `None` before 1199, and floored at 0 and capped at 99.
  - `classic_rows(a: i64) -> impl Iterator<Item = (i32, usize)>`: (odd scanline, source-row
    offset `m`), for `A ≥ 5`.
  - `clears_298(a: i64) -> bool`: `a == 1 || a == 2`.
- **`grid`** (spec §4.3)
  - `Grid { pub c0: i32, pub q0: i32, pub cols: u32, pub rows: u32 }` and
    `Grid::ORIGINAL = Grid { c0: 0, q0: 0, cols: 320, rows: 400 }`.
  - `Grid::for_framing(&Framing) -> Grid`, compared with a 1e-9 tolerance.
  - `tiles(frame: &Framing) -> (i32, i32)`: `(A, B)`, clamped to 0..=8.
  - `in_original(col: i32, q: i32) -> bool`.
- **`frame::classic`**
  - `classic(lives: &Lives, t: i64, grid: &Grid, tiles: (i32, i32)) -> Vec<u8>` returns the
    grid's star indices (0–3), row-major. Tile (0, 0) is drawn everywhere, the others only
    outside the original.
  - `classic_screen(lives: &Lives, t: i64) -> Vec<u8>` returns the 320×400 frame with the text
    and the scanline-298 clear: the port's `.idx`.
- **`timeline`**
  - `DURATION_TICKS: f64 = 5170.0`.
  - `DdstarsState { pub t: i64, pub f: f64, pub members: Vec<(i32, Family)>, pub b: f64, pub palette: [[f32; 3]; 8], pub text: Option<(usize, f64)>, pub clear_298: bool }`.
    In classic, `f` is 0, `b` and `palette` are the integer ones, and the text `A` is whole. In
    smooth they are continuous (spec §4.6, §4.5).
  - `Timeline::new() -> Timeline` (the lives replay to `LAST_PASS`, once), with
    `fn at(&self, ticks: f64, style: Style) -> DdstarsState` and `fn lives(&self) -> &Lives`.
    From 5170 on, `at` returns the state at 5169.999.

- [ ] **Step 1: Write the failing tests:**
  - `the_rng_and_table_are_the_ports` (port test
    `the_rng_is_the_originals_lcg_and_its_first_values_are_the_sequence`): the twelve returns,
    and the first four `(z0, x, y)` are `(255,−512,−386)`, `(254,120,−278)`, `(253,278,244)` and
    `(252,125,182)`.
  - `the_projection_tables_are_the_ports`: `muldivy` at z 0, 1, 109, 110, 179, 180, 255 is
    `[23592, 22980, 6039, 5998, 4086, 4067, 3024]`, and `muldivx` at 0, 110, 255 is
    `[31457, 7997, 4032]`. `planes` at 180, 179, 110, 109 is 1, 2, 2, 3.
  - `the_projection_bounds`: through `events` with one planted life, original bounds:
    `(z 0, 0, −69)` → (row 0, column 160); `(0, 0, −70)` → none (row −1, which wraps to 65,535 as a `u16`); `(255, −512, −512)` → (5, 34).
    Extended: `(0, 0, −512)` → row −638; `(0, 511, −1)` → column 1141; `(0, −512, −1)` → −824.
  - `the_closed_form_is_the_stateful_replay`: a test-only port-style replay (the port's `Star`
    table, `star_pass` with `starlimit`, and `limit = 1024` before pass 1499; no ring needed)
    gives, for every pass −100…5169, the same `(row, col, planes)` list, in slot order, as
    `events(lives, s, (0, 0), false)`.
  - `walks_limits_and_lives`: `walks(0, 5169) == 4970`; `walks(600, 5169) == 3970`;
    `z0(0) == 255`; `z0(1023) == 0`. `limit` at −100, −1, 0, 411, 899, 1200, 1498, 1499, 1500,
    1753, 1754 is 511, 412, 411, 0, 0, 0, 0, 1020, 1016, 4, 0. `Lives::replay(5169)` has 36,784
    lives, at least 32 and at most 40 per slot.
  - `smooth_members_meet_at_the_tick`: for a slot that does not respawn between passes `s` and
    `s + 1` (e.g. slot 0 at member `s = 2899`, family Top), the smooth position of member `s` at
    `t = 2900`, `f = 1 − 1e-9` equals that of member `s + 1` at `t = 2901`, `f = 0`, within 1e-6
    reference units (`stars::smooth_position(lives, i, s, f, tile) -> Option<[f64; 2]>`, the
    CPU form of spec §4.7's head, shared by the tests and `comets::on_screen`).
  - `members_at_the_end`: `members(5169)` holds 79, 62, 77 and 62 entries for the four
    families; `members(0)` is empty; `members(1)` is `[(0, Top), (-64, Top), (-32, Bottom), (-96, Bottom)]`
    in some order.
  - `the_text_band_follows_the_marks`: classic `A` at ticks 1198, 1454, 1455, 1459, 1469, 1486,
    1553, 2600, 2696, 2697, 2698, 3455, 3553, 4697, 4698 is none, 0, 1, 5, 15, 32, 99, 98, 2, 1,
    0, 1, 99, 1, 0. `clears_298` holds exactly at 1455, 1456, 2696, 2697, 3455, 3456, 4696 and
    4697 among ticks 0…5169. The first inked frame of block 0 is 1469 (scanline 293, 21 ink pixels), and
    of block 1 is 3464.
  - `the_palette_fades_like_the_port` (port `the_palette_fade_is_the_sources_thirty_three_ticks`):
    `palette(fade_b(0))[1]` is `(0, 0, 0)` (b 8); `fade_b(31)`, `fade_b(32)` and `fade_b(33)` are
    255, with `palette(fade_b(31))[1] == (16, 20, 25)`, `palette(fade_b(31))[3] == (41, 52, 62)`
    and `palette(fade_b(33))[2] == (24, 31, 37)`; the final entries
    1–3 are `(16, 20, 25)`, `(24, 31, 37)` and `(41, 52, 62)`; entries 5–7 are `(10, 20, 35)`,
    `(20, 30, 45)` and `(30, 40, 60)` at every `b`.
  - `classic_screens_hash_to_the_ports`: `sha256(classic_screen(lives, t))` equals the port's
    `ddstars_TTTTTT.idx`:
    - 0: `eec19bc6af0b3b6dfb97a08782c65f4bb3c3203e789a015d2008b0d689ad08be` (all black)
    - 1: `dcfdda0ecd4a8b8dc6036d09920a1a0f4b4bab9be7942788a8c4b9d530fae2a9`
    - 600: `6d7e3131c72dc5828bb0c756c688a60035e8bbaba8249a95f74f7427e1b64811`
    - 1199: `df73389fe06f8ae6e6533d8c2ce0a60cf113bbe46ac7df29a677943b4dac101e`
    - 1459: `643c2f72c6050890e3d6976192431e4764beebc67e27afc081ad6c7df88e7aa9`
    - 1469: `ec1bddc672c0bd4a38ec64b5471f993c2deb04205d0e42df83aff0609019c6be`
    - 1486: `8f33895cccceae1e22371f5997ff652d64eaf1593a419bfb8350e494e32498cb`
    - 1500: `77a119d89be11e8f8f0e188ea9ce1c3ea7ec6b62062dae6f781e1c36e654fad1`
    - 1600: `b2a216bd7f838dae43bdd4f90eb31c3bae610efbee0c9d0cb56c169cb262fa1a`
    - 2696: `62443cd170496733cf49f4c7a981135f583ff270646d767daa4638d772ca2905`
    - 2697: `98d1e0e8c612a639cda8d89476b4f421f1a51aa6bd86325bc9fd654d6c078ace`
    - 2900: `2ce63e41346bef88de81f784cf839515c0cadfe5106a4010dd95a54c9ee22e5c`
    - 3999: `587f9a909926d19b7c6e7437e7770eff11c8a186bda81d4e0224acb804d47a0e`
    - 4698: `b36d9a64fdcea21fb37314ee78999b3e43067fb25f906b133a04dda43f02ab07`
    - 5169: `ef432dc2fc0a375a4739af3f8cda34a05be4d48f9a4956d77f18469fa9e84831`

    Also check the counts: `classic_screen(lives, 1)` has 50 cells of index 1–3 (12 of index 3),
    and 5169 has 39,256 (13,735 of index 3).
  - `grids_and_tiles`: 320×180 gives `(−54, 0, 428, 400)`; 180×320 gives `(0, −275, 320, 950)`;
    320×240 and 1600×1200 give `Grid::ORIGINAL`. `tiles` is `(1, 1)` for all four.
  - `extended_grids_keep_the_original_region`: at ticks 600 and 2900, `classic` on the 320×180
    and 180×320 grids (with tiles) equals, on the cells of the original region, the star indices
    of `classic_screen` with the text removed (even scanlines; odd ones are 0).
  - `tiling_fills_the_recomposed_area`: at tick 2900, on the 180×320 grid (classic, with tiles),
    take the share of non-zero cells among the even scanlines' cells. The share over scanlines
    −274…−200 is within ±15% of the share over scanlines 60…198. The model gives 0.371 against
    0.350.
  - `the_timeline_follows_the_ports_ticks`:
    - classic `at(1486.7)` has `t == 1486`, `f == 0.0` and text `A == 32.0`;
    - smooth `at(1486.5)` has `f == 0.5` and `A == 32.5`;
    - smooth `at(0.0).b == 0.0` and `at(1.0).b == 16.0`;
    - `at(9000.0) == at(5169.999)` in both styles.
- [ ] **Step 2:** Run `cargo test -p ddstars`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the Interfaces items, adapting the port's functions. Copy the asset
  and update `PROVENANCE.md`.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "ddstars: the star model in closed form, hashed against the port".

### Task 3: the passes and the goldens

**Files:**
- Create: `effects/ddstars/src/{pass.rs,ddstars.wgsl}`
- Test: `effects/ddstars/tests/ddstars_golden.rs`, plus `tests/golden/ddstars-*.png` (blessed)

**Interfaces:**
- `pass::DdstarsPass`:
  - `fn new(gpu: &Gpu, timeline: &Timeline) -> DdstarsPass` uploads the lives (`offset` and `xy`
    packed `i16`×2 in a `u32`) into two read-only storage buffers, the `muldiv` tables and
    `TEXTS.16` (`R8Uint` 320×200, values 0–3), once;
  - `fn draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, state: &DdstarsState, frame: &Framing, style: Style)`;
  - `#[doc(hidden)] pub fn grid_texture(&self) -> Option<&wgpu::Texture>`, for the readback test.
- `pub fn view_transform(frame: &Framing) -> [f32; 4]` maps reference units `(x, y)` to NDC
  through `fit_inside(320.0, 240.0)`, centred on (160, 120).
- `comets::on_screen(timeline: &Timeline, state: &DdstarsState, frame: &Framing) -> u32` (new CPU
  module, `effects/ddstars/src/comets.rs`): the number of smooth survivors, with the compute
  pass's exact cull rules (absent, gated, respawning, the comet's box outside the output).
- `#[doc(hidden)] pub fn comet_count(&self, gpu: &Gpu) -> u32` on `DdstarsPass`: reads back the
  last smooth frame's atomic counter, for tests.

What the shaders do (spec §4.7, §4.8):
- **Stars.** Index → (member `m`, tile `j`, slot `i`), with
  `N = members × (2A + 1)(B + 1) × 1024`. The members are in the uniform block (at most 400).
  A shared WGSL function (used by `vs_grid` and `cs_comets`) evaluates spec §4.1:
  - the kind, `walks`, the respawn test, `life` → `xy[offset[i] + life]`;
  - `limit`, the gate;
  - the depth and the tile.

  In classic a culled point is placed outside the clip volume.
- **classic** (`vs_grid` + `fs_grid`, `PointList`):
  - the integer projection; cell `(col − c0, scanline − q0)`;
  - tiles other than (0, 0) are culled when `in_original`;
  - the point is placed at the texel centre of the `Rgba8Unorm` grid texture (1 sample, cleared
    to 0) and writes `(plane0, plane1, 0, 0)` with `BlendOperation::Max`.

  Then `fs_composite`, full screen into the target (`msaa_view` when the target has samples):
  - the reference position, then the cell (`⌊x⌋`, `⌊y/0.6⌋`);
  - `textureLoad` of the grid gives the index (0 off-grid);
  - on odd scanlines inside columns 0–319, the text row for `A` (spec §4.5) gives `4 | p0 | p1 << 1`;
  - scanline 298 is black when `clear_298`;
  - then the palette, `/63` and the decode.

  The grid texture is recreated only when `Grid::for_framing` changes size.
- **smooth, compute** (`cs_comets`, ruling DS4): one thread per star index, workgroup 256. It
  culls absent, gated and respawning stars and those whose comet box misses the output, and
  appends a comet record (head, tail, radius, colour, opacity: 32 bytes) with
  `atomicAdd(&count, 1)`. A one-thread `cs_args` then writes `draw_indirect`'s
  `(4, count, 0, 0)`. Measured at tick 5,169: 88,989 survivors at 16:9 and 155,986 at 9:16, out
  of 1.72 M.
- **smooth, draw** (`vs_comet` + `fs_comet`, `TriangleStrip`, 4 vertices an instance, `draw_indirect`):
  - the record's head and tail (computed in `cs_comets` at `z_c` and `z_c + 2`, spec §4.7), and
    the quad around the segment widened by `r + 1` output pixel;
  - the fragment shader computes the distance to the segment, gives AA coverage over one output
    pixel, intensity `1 − u` along it (head 1, tail 0), the depth colour, gate opacity and `b`;
  - `BlendOperation::Max` on colour, into `msaa_view`.

  Then `fs_text`, alpha-blended, in the same render pass: the 50% panel over the window, and the
  sharp-bilinear ink (spec §4.5).
- **Uniforms.** One block, written with `queue.write_buffer` per draw.

- [ ] **Step 1: Write the failing tests.** Through `DdstarsPass` (one `Timeline`), ticks 600,
  1486, 1600 and 2900, at 320×180 and 180×320, both styles: 16 images, each through
  `golden::check("ddstars-{tick}-{style}-{w}x{h}", ...)`, into a 4-sample target
  (`render_to_rgba_samples`). Golden-free assertions:
  - `black_at_tick_zero`: tick 0, both styles and shapes, every pixel black.
  - `classic_cells_are_the_cpu_frame`: classic at 1600×1200, ticks 1455, 1486 and 2697 (5 × 3 pixels a
    cell). The centre pixel of each cell equals `encode(decode(pal[index]/63))` of
    `classic_screen`, within 1/255.
  - `the_gpu_grid_is_the_cpu_grid`: classic at 320×180 and 180×320, tick 2900. Read back
    `grid_texture()` and compare `(R > 0) | (G > 0) << 1` with `frame::classic` on the same grid,
    exactly.
  - `portrait_is_filled`: 180×320, tick 2900, both styles. The share of non-black pixels in the
    output's top fifth is within ±30% of the middle fifth's.
  - `smooth_text_rises_out_of_the_slot`: smooth, 320×180, tick 1600. Pixels of the text colours
    (any of entries 5–7 decoded, within 3/255, or brighter in blue than any star at that place)
    exist inside the window, and below the slot (reference y > 177) no pixel is text-coloured.
    If that colour test proves flaky against the stars, compare the frame with and without the
    text pass instead.
  - `the_comet_count_is_the_cpu_count`: smooth at 320×180 and 180×320, tick 5169: `comet_count`
    equals `comets::on_screen` exactly (expect about 89 k and 156 k).
  - `a_zero_frame_draws_nothing`: `draw` with a 0×0 framing is a no-op (no panic, no texture or
    buffer created), and the next 320×180 frame is as usual.
  - `the_grid_texture_follows_the_target`: classic at 320×180, then 180×320, then 320×180. The
    third frame equals the first, and the texture is recreated twice.
- [ ] **Step 2:** Run `cargo test -p ddstars --test ddstars_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Run once with `SRR_BLESS=1` and **look at every blessed PNG** (Read
  the image files):
  - 600: a sparse field of blue-white dots (classic with black odd scanlines), denser at the
    centre band in classic 16:9 only by the original's edge falloff;
  - 1486: a denser field; a short text band near the lower middle, its first lines rising out of
    the slot (the reference's 1900 keyframe);
  - 1600: the full text box ("A hidden part? No, just an experiment…") over the stars;
  - 2900: a dense blue haze, no text;
  - portrait shows the same field above and below, with the text box in the middle.

  Compare each by eye with the port's frame at the same tick:
  `secondreality --part ddstars --headless --no-audio --dump-frames 600,1486,1600,2900 --dump-dir <scratch>`
  (`.rgb`, 320×400; `ffmpeg -f rawvideo -pix_fmt rgb24 -s 320x400 -i f.rgb f.png`). Classic
  should match the 4:3 part; smooth should show the same field, with round, streaked stars.
  Only then commit them.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "ddstars: classic's OR grid and smooth's comet stars, with the text".

### Task 4: the `Ddstars` effect, MUSIC0 and the registry entry

**Files:**
- Create: `effects/ddstars/src/effect.rs`
- Modify:
  - `effects/ddstars/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (add `ddstars.workspace = true`);
  - `bins/remastered/src/assets.rs` (serve MUSIC0);
  - `bins/remastered/src/registry.rs`.
- Test: `effects/ddstars/tests/effect.rs`; the unit tests in `registry.rs` and `assets.rs`

**Interfaces:**
- `ddstars::Ddstars`, with `fn new(style: Style) -> Ddstars` and `impl Effect<Gpu>`:
  - `duration()` is `Time::from_ticks(5170.0)` and `name()` is `"ddstars"`;
  - `prepare` builds the `Timeline` and the `DdstarsPass` once;
  - `render` records and submits its own encoder, as `Tunneli` does, and works with a target of
    any sample count.
- `assets::MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M")`;
  `module("MUSIC0")` returns it.
- A new `EffectEntry`, appended to `registry::EFFECTS`:
  `name: "ddstars"`, `title: "DDSTARS - hidden starfield"`,
  `music: srr_music::DDSTARS_START`, `make: |style| Box::new(ddstars::Ddstars::new(style))`.
- **The unknown-name test.** `an_unknown_part_lists_the_names` uses `"ddstars"` once 3DSINFLD's
  plan has landed. Change its unknown name to `"lnszoom"`, which no plan registers yet. Then grep
  `bins/` for `"ddstars"` in tests before you finish.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_ddstars_and_lasts_5170_ticks`.
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, render tick
    4000.5 on a fresh `Ddstars`. On another, render ticks 0, 2900, 5100 and 1500 first, then
    4000.5. The pixels must be equal, in both styles. Do the same at 180×320.
  - `after_the_end_the_last_frame_holds`: ticks 5169.999, 5170 and 9000 give equal frames.
  - `the_effect_draws_the_pass_goldens`: tick 1600 rendered through `Effect::render`, in both
    styles at 320×180, matches `ddstars-1600-{style}-320x180`.
  - In `assets.rs`: `MUSIC0.len() == 391_312` and `module("MUSIC0").is_some()`.
  - In `registry.rs`:
    - `find("ddstars")` gives the entry, with `music.song == "MUSIC0"`, `music.order == 70`,
      `music.skip == 0` and `music.pre_roll == 0`;
    - `find("lnszoom")` is an error that lists every name.
- [ ] **Step 2:** Run `cargo test -p ddstars --test effect` and `cargo test -p remastered`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then check by hand:
  - `cargo run --release -p remastered -- --part ddstars`, then again with `--aspect 9:16` and
    with `--style classic`: on WSLg a window should play the part with MUSIC0's order 70.
  - `SRR_EXPORT_LIMIT=5 cargo run --release -p remastered -- --part ddstars --export out/ddstars.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 one; extract one frame of each with ffmpeg and read it.
  - **Performance (a reported number, not a gate):** time `render` + submit + wait of 120 frames
    at 3840×2160 and at 2160×3840, smooth and classic, ticks 5169.0 to 5169.99. Report ms a frame
    for each. If any is above 8.33 ms (under 120 fps) on this host, say so in the report, with
    the compute and draw split if you can get it.
  - The fade should be done by 0.5 s, the first text line should rise out of the slot at about 21 s (tick 1469), and the end should
    come at 73.77 s, on the music's loop seam. Smoothness at 120 Hz is checked by the user on a
    native desktop; note that in the report.
- [ ] **Step 5: Commit:** "ddstars: the Ddstars effect, MUSIC0 and its registry entry".
