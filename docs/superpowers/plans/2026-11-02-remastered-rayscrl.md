# Remastered RAYSCRL Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add RAYSCRL to the player, live and exported, at any shape and refresh rate, in
`smooth` and `classic` styles, on the original's music cues. RAYSCRL is the raytraced pool with
two chrome spheres; a flame and then a sword scroll past the camera and the spheres reflect them.

**Architecture:** A new effect crate, `effects/rayscrl`, in the TECHNO/MINVBALL pattern:
- CPU data modules:
  - the assets (`BKG.CLX`, `MIEKKA.SCI`, `WAT1-3.DAT`), decoded with `sr-assets`;
  - classic's closed-form index frame and integer palette (CPU, for the port-hash tests and the
    GPU's static textures);
  - the scene model in f64 (`KK.POV`'s pool, spheres, sky and light; `R1.POV`'s camera and
    strip box), the strip parameterisation fitted to the lists, and classic's extended grid;
  - smooth's continuous fades and scroll;
  - a `Timeline` that turns a tick into a `RayscrlState`.
- One WGSL module: classic's full-screen pass, and smooth's full-screen ray tracer.
- `srr-music` gains `RAYSCRL_START`, and `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`. The fit and every table are built
once, in `Timeline::new`; classic's extended grid once per grid extent.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`). `sha2` as the pinned workspace
dev-dependency (TECHNO ruling TC3). No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-rayscrl-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick and §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/rayscrl.rs` (`scr`, `shift_and_fill`, `ramp`, `pos_list`, the
  phase machine, `GATE_CONFIRM_TICKS`, `MUSIC_PRE_ROLL`);
- `wiki/RAYSCRL.md`, `docs/fidelity/rayscrl.md`;
- `upstream/SecondReality/WATER/DEMO.PAS`, `ROUTINES.ASM`, `DATGEN.PAS`, `KK.POV`, `R1.POV`.

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary (`--part rayscrl --headless --no-audio --dump-frames …
--positions …`, plus a `--block 3` run), or from pure-Python models: the closed form of spec §4.2
reproduces 24 dumped frames with 0 differing indices; the palette formulas of §4.3 match every
displayed entry at 13 ticks; the scene and strip figures of §4.4–4.5 come from a pure-Python ray
tracer of the same definitions. The scripts are at `/home/ew/.cache/srr-scratch/rayscrl/py/`
(`lists.py`, `geo.py`, `fog.py`, `calib.py`, `dgen.py`, `kk.py`, `classic.py`, `ext.py`); they
are scratch, not part of the repo.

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
- **Colour:** every palette value is a 6-bit display value, and the scene model works in
  POV-Ray display units (0..1). Divide by 63 where needed, then decode sRGB to linear with
  `srr_gpu::srgb` (WGSL via `srr_gpu::srgb::with_wgsl`, CPU checks via `srr_gpu::srgb::decode`).
  Fades act in display units, before the decode.
- **Other plans in flight:** this plan starts from `main` with `Start::skip` and the `sha2`
  workspace dev-dependency present. Other parts' plans switch the registry's unknown-part test
  name as they register (MNTSCRL's switches it to `"rayscrl"`). Task 5 switches whatever
  unregistered name `main` then has to another unregistered name: `"alku"`, unless a plan has
  registered it by then (grep `registry.rs`; pick any part name not in `EFFECTS`).

## Review Focus

1. **The window's closed form.** `j = N − 159 + c`, blank for `j < 0`; map m is drawn from
   `654 + m` with `N_m = (T − 654 − m) div 3`; the list column `i` is band `i div 158`, column
   `i mod 158`. The port hashes pin it. Task 2.
2. **The palette's edges.** Red `2k + 1` (entry 0: k) in the fade-in with `k = (T − 9) div 2`;
   G/B capped at 62 from 134 to 1987; the fade-out's `r − 1 − 2i` and `g − i` from 1988; black
   0–8 and from 2052. Task 2.
3. **The model is a definition.** Camera (`x0`, `y0` with the +0.5), POV rotations, the box's O,
   eₐ, e_b, the ripple normal and the per-level clamp are spec §4.4–4.5 exactly. The measured
   agreements are the arbiter: do not tune constants to pass. Task 3.
4. **f32 in the shader.** The scene's scale is ~100 units: use 10⁻² world units (not 10⁻³) for
   the GPU's self-intersection offset; evaluate the fit in A = a/100, B = b/32 as on the CPU.
   The CPU f64 model is the reference; the GPU check of Task 4 ties them. Task 4.
5. **Grid lifetimes.** Classic's extended-grid textures are rebuilt only when the grid's extent
   changes; the CPU build is cached by extent and never runs per frame; a 0×0 frame never
   reaches it. Task 4.
6. **Seeking and export determinism.** `Timeline::at` must not depend on earlier calls. Rendering
   tick 1500 cold equals rendering it after ticks 0..1500. Task 5.

---

### Task 1: `RAYSCRL_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces `pub const RAYSCRL_START: Start = Start { song: "MUSIC1", order: 86, skip: 0, pre_roll: 268, tick_offset: <found> }`,
  re-exported from `srr_music`.
- Its comment states:
  - order 86 is the port's `music_for_part("rayscrl")`; playing through the `254` marker at
    order-list entry 87 sets `zplus` bit 1, which the init gate needs;
  - the pre-roll is the port's `MUSIC_PRE_ROLL`: `play_song(86)` publishes 88:0 on its 269th
    poll, the part's tick 0; it overflows the player's ring, as TECHNO's does;
  - `tick_offset` was found by search against the port's per-tick CSV (spec §3.2);
  - no `skip`: the port's fidelity doc pins the `--part` start to the reference trace, and block
    3 is the same music shifted by the gate's wait (ruling RS1).

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part rayscrl --headless --positions` run (measured 2026-11-02): the published
// position at these effect ticks. Each pair is the last tick of a row, then the first of the next.
const RAYSCRL_ANCHORS: [(i64, (u8, u8)); 11] = [
    (0, (88, 0)), (7, (88, 0)), (8, (88, 1)), (646, (89, 15)), (647, (89, 16)),
    (1980, (91, 52)), (1981, (91, 53)), (1988, (91, 53)), (1989, (91, 54)),
    (2045, (91, 60)), (2046, (91, 61)),
];
#[test] fn rayscrl_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC1, &RAYSCRL_START).unwrap();
    for (tick, pos) in RAYSCRL_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_rayscrl_gates_read_musplus() {
    let mut m = Music::new(MUSIC1, &RAYSCRL_START).unwrap();
    while m.effect_tick() < 0 { m.poll(); }
    for t in 0..=6 {
        while m.effect_tick() < t { m.poll(); }
        assert!(m.musplus() >= 0, "DEMO.PAS:98-104 init gate at {t}");
    }
    let mut run = 0;
    while m.effect_tick() < 1981 {
        if m.effect_tick() >= 654 {
            run = if m.musplus() == -11 { run + 1 } else { 0 };
            assert!(run < 7, "the cue would fire early at {}", m.effect_tick());
        }
        m.poll();
    }
    for t in 1981..=1988 {
        while m.effect_tick() < t { m.poll(); }
        assert_eq!(m.musplus(), -11, "at {t}");
    }
}
#[test] fn the_rayscrl_pre_roll_fills_the_ring() {
    let mut m = Music::new(MUSIC1, &RAYSCRL_START).unwrap();
    let mut s = Vec::new();
    m.drain(&mut s);
    assert_eq!(s.len(), m.player.ring_capacity());
}
```

- [ ] **Step 2:** Run `cargo test -p srr-music rayscrl`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try every value from 260 to 280, and take
  the one for which every anchor matches. Expect 269. If no value fits, stop and report. Do not
  loosen the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: RAYSCRL start, pinned to the port's per-tick rows".

### Task 2: `effects/rayscrl`, the assets and classic's closed form

**Files:**
- Copy: `BKG.CLX`, `MIEKKA.SCI`, `WAT1.DAT`, `WAT2.DAT`, `WAT3.DAT` from the port's
  `assets/WATER/` into `assets/WATER/`, byte for byte; add their rows to `assets/PROVENANCE.md`
  (SHA-256 from spec §2).
- Create: `effects/rayscrl/Cargo.toml` (anyhow, sr-assets, srr-core, srr-gpu, wgpu, bytemuck;
  dev: sha2), `effects/rayscrl/src/{lib.rs,data.rs,classic.rs}`; add the crate to the workspace
  members and `[workspace.dependencies]`.
- Test: unit tests in `data.rs` and `classic.rs`

**Interfaces:**
- `data::Data::new() -> anyhow::Result<Data>` from the embedded files (`include_bytes!`), with:
  - `bg: Vec<u8>` (64,000 indices of `BKG.CLX`), `pal: [[u8; 3]; 256]` (`MIEKKA.SCI`'s, 6-bit);
  - `font: Vec<u8>` (400 × 34, `MIEKKA.SCI`'s first 34 rows);
  - `lists: [Vec<ListPixel>; 3]`, `ListPixel { offset: u16, band: u8, col: u8 }` (band
    `i div 158`, col `i mod 158` of list column i), via `sr_assets::poslist::PosList::parse`;
  - `pixel_map: Vec<u16>` (64,000; `m·8192 + band·158 + col`, or `0xFFFF`);
  - the checks of the port's `pos_list`: 5,372 columns per list, every offset < 64,000; and the
    pictures' sizes (`BKG.CLX` 320×200, `MIEKKA.SCI` 400×35).
- `classic::texel(font, band, col, n: i64) -> u8`: spec §4.2.
- `classic::index_frame(&Data, tick: i64) -> Vec<u8>` and
  `classic::palette(&Data, tick: i64) -> [[u8; 3]; 256]`, exactly spec §4.2–4.3, for any tick
  (before 0 as 0, after 2052 as 2052).

- [ ] **Step 1: Write the failing tests:**
  - `the_assets_are_the_ports`: SHA-256 and sizes of each file (spec §2); list offset totals
    6,176 / 6,145 / 8,537, pairwise disjoint (20,858 distinct), at most 24 a column, largest
    63,999; palette entries 39, 84, 192, 200, 255 as spec §2; the blue-63 entries are exactly
    39, 78, 100, 113, 125, 134, 191; the picture uses 190 indices, all ≤ 191; the strip uses
    66 indices (0, 84, 192..=255); strip columns 360..400 are 0 in every row; inked runs as
    spec §2.
  - `classic_frames_hash_to_the_ports`: `index_frame` at every tick of spec §4.2's table (0, 6,
    7, 8, 500, 653, 678, 679, 680, 700, 1000, 1038, 1200, 1538, 1900, 1988, 2000, 2052, and 3000
    as 2052's hash), SHA-256 equal to the table.
  - `classic_palette_steps_as_the_port`: spec §4.3's examples (entry 39 at 9, 37, 133, 500,
    1988, 2000; entry 200 at 37, 133, 1988, 2000); entries 192 and 232 show green 62 at 134 and
    1987 (the green-63 entries); every entry black at 0, 7, 8, 2052 and 2100; entry 39's
    blue 62 at 134 and 1987, 63 at 1988.
- [ ] **Step 2:** Run `cargo test -p rayscrl`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `index_frame` evaluates the closed form per listed pixel (no replay
  of `scr`): for T < 7 all 0; otherwise start from `bg`, and for each map m with T ≥ 654 + m,
  `n = (T − 654 − m).div_euclid(3)`, `v = texel(band, col, n)`, write `v` where non-zero.
- [ ] **Step 4:** Run `cargo test -p rayscrl`, then the gate. Expected: all pass. If a hash
  differs, dump the port's frame (`--part rayscrl --headless --no-audio --dump-dir
  /home/ew/.cache/srr-scratch/rayscrl/… --dump-frames <T>`) and diff; the port wins.
- [ ] **Step 5: Commit:** "rayscrl: the assets and classic's closed form, hashed against the port".

### Task 3: the scene model, the strip fit, classic's grid and the `Timeline`

**Files:**
- Create: `effects/rayscrl/src/{scene.rs,strip.rs,grid.rs,smooth.rs,timeline.rs}`
- Test: unit tests in each

**Interfaces:**
- `scene` (f64, spec §4.1, §4.4, §4.5's box):
  - `pub struct V3([f64; 3])` with the usual ops (or plain arrays and helpers);
  - `camera_ray(px: f64, py: f64) -> V3` (reference-pixel coordinates; `x0 = (px + 0.5)/320 − 0.5`,
    `y0 = 0.5 − (py + 0.5)/200`), and the constants `CAM_L`, `CAM_D`, `CAM_R`, `CAM_U`;
  - the box: `BOX_O`, `BOX_EA`, `BOX_EB`, `BOX_N`, derived in a `const fn`-free initialiser from
    the transform chain and checked against spec §4.5's values to 10⁻⁶;
    `box_hit(o, d) -> Option<(t, a, b)>` (two-sided, |a| ≤ 256, |b| ≤ 32);
  - `shade(o, d, phase: f64) -> [f64; 3]`: the `KK.POV` model, spec §4.4 exactly (water bounded
    to |x| ≤ 10000, |z| ≤ 500; at most 5 reflections; per-level clamp; 10⁻³ normal offsets for
    reflection and shadow rays; hits for t > 10⁻⁶);
  - `strip_path(o, d) -> Option<StripHit { path: Path, a, b, total, d_cam }>`: the maps' tracing
    (box or spheres; a water hit or a miss ends it; at most 5 reflections). No normal offset: a
    reflected ray starts at the hit point and a hit counts for t > 10⁻⁶ (spec §4.4). `Path` records the
    spheres in order (`Direct`, `S0`, `S1`, `Two`).
- `strip`:
  - `pub const COL: [f64; 9]`, `pub const ROW: [f64; 9]`: the stored fit (paste the f64 re-fit,
    full precision, from Step 3);
  - `fit(&Data) -> ([f64; 9], [f64; 9])`: least squares over the direct pixels (sample
    (a + s_m, b), s_m = 0, 0.5, 1; targets red = col + 1 and row = 33 − band), normal equations
    solved by Gaussian elimination with partial pivoting;
  - `col_plus(a, b)`, `row(a, b)` with the stored constants (basis spec §4.5);
  - `fog_k(hit: &StripHit) -> f64` = `exp(−(total − d_cam)/250)`.
- `grid` (classic outside the frame, spec §4.6):
  - `GridExtent { x0: i32, y0: i32, w: u32, h: u32 }` from a `Framing` (the output's reference
    rectangle, rounded outward to multiples of 16 cells and clamped to aspect ratios 4:1..1:4,
    spec §4.6);
  - `build(&Data, GridExtent) -> Grid { texel: Vec<u16>, bg: Vec<u8> }`: inside the frame from
    `pixel_map` and `bg`; outside, the model's quantised background (nearest of the picture's 190
    indices at the full palette, 6-bit Euclidean on `shade·63`, lowest index on ties) and strip
    cell (`m = 0`), spec §4.6.
- `smooth`:
  - `strip_coord(a, b, t) -> Option<(f64, f64, f64)>`: (u, v, w) of spec §4.7, `None` before 654
    or for a > 100;
  - `fade(c: [f64; 3], t) -> [f64; 3]` (6-bit units in and out, spec §4.7's table);
  - `ripple_phase(t_ticks) -> f64` = `RIPPLE_SPEED · t / TICK_HZ`, `RIPPLE_SPEED = 0.2`;
  - `WATER_REFLECTS_STRIP: bool = true`.
- `timeline::Timeline::new() -> anyhow::Result<Timeline>` (data, nothing else heavy), and
  `Timeline::at(&self, tick: f64, style: Style) -> RayscrlState`: classic → whole tick T, its
  palette (§4.3) and T; smooth → t, N_s (or none), φ, the fade's limits and subtractions. The tick
  is clamped to [0, 2052].

- [ ] **Step 1: Write the failing tests:**
  - `the_camera_and_box_are_povs`: `CAM_D`, `CAM_R`, `CAM_U` and the box's O, eₐ, e_b as spec
    §4.1/§4.5 within 10⁻⁶; eₐ ⟂ e_b; `camera_ray(159.5, 99.5)` (x0 = y0 = 0) equals `CAM_D`
    within 10⁻¹².
  - `the_model_traces_the_lists`: `strip_path` over all 20,858 listed pixels: direct 17,334,
    `S0` 3,060, `S1` 303, two spheres 69, none 92, each ±10. Spec §4.5's four example pixels:
    path, a, b, total and d_cam within 10⁻³ (they hold with `strip_path`'s no-offset tracing;
    a 10⁻³ normal offset would move them by 2–3·10⁻³).
  - `the_fit_is_stored_and_exact`: `fit(&data)` equals `COL`/`ROW` within 10⁻⁹; over direct
    pixels `round(col_plus(a + s_m, b))` equals the red at ≥ 17,320 (measured 17,330) and
    `round(row)` the row at ≥ 17,150 (measured 17,180), all others within ±1; spot values
    `col_plus(−100, 0)` ≈ 93.6, `col_plus(0, 0)` ≈ 138.6, `row(0, 0)` ≈ 16.67 (±0.05).
  - `the_reflections_carry_the_fog_shift`: `S0`: `round(k·col_plus(a + s_m, b))` equals the red
    at ≥ 3,000 (measured 3,016), all within ±1; `S1`: within −2..=0 at ≥ 295 (measured 298).
  - `the_model_paints_the_picture`: `shade(CAM_L, camera_ray(x, y), 0.0)` at every pixel against
    frame 500's colours, i.e. `round(v·255/63)` of the hold palette (§4.3 at tick 500: the
    blue-63 and green-63 entries at 62) of `bg` (truncating `255·C`): mean |Δ| per channel
    ≤ 4.5/255 (measured 3.90); ≥ 60,700 pixels whose mean |Δ| over R, G, B is below 16/255
    (measured 61,065; per-channel ≤ 16 would be 59,194). Quantised as `grid` does (on the full
    palette P, blues 63): ≥ 31,000 indices q equal to `bg` (measured 50.9 %) and mean
    `|P[q] − P[bg]|` ≤ 2.0 6-bit units (measured 1.75; 1.41 on the frame's border).
  - `smooth_scroll_agrees_with_classic`: at T = 1001 and 1499 (all maps at N = (T − 656)/3),
    over the direct listed pixels, `⌊u⌋` equals classic's strip column `N − 159 + col` at
    ≥ 16,700 (measured 16,752) and `⌊v⌋` its band at ≥ 17,150 (measured 17,188); both within one
    everywhere.
  - `the_grid_extends_the_frame`: for the 16:9 (1920×1080) and 9:16 (1080×1920) extents: the
    16:9 extent covers columns −53.3..373.3 (cells −54..=373) × rows 0..=199 and the 9:16 one
    columns 0..=319 × rows −137.0..337.0 (cells −137..=336), before the 16-cell rounding; derive
    both from `Framing::fit_inside(320.0, 240.0)`, do not hard-code them; inside cells equal `pixel_map`/`bg`;
    some outside cell left of column 0 and some above row 0 carries a strip texel; the build
    takes < 0.25 s in release at the 4:1 and 1:4 clamp limits (report the debug time); a
    2-cell aspect change inside one 16-cell step reuses the cached grid.
  - `smooth_fades_land_on_classic`: `fade` at 9, 37, 133, 135 (full colour) and 2000 equals classic's displayed limits for
    entries 39 and 200 (full palette in, §4.3 out) within 10⁻⁹ — except the 62 hold; black below
    8 and from 2052; continuous across 1987.5 and 1988.
  - `the_timeline_lands_on_its_ticks`: N_s none at 653.9, −2/3 at 654; ticks below 0 and above
    2052 clamp; classic palette at 1988 is the fade-out's first step.
- [ ] **Step 2:** Run `cargo test -p rayscrl`. Expected: FAIL.
- [ ] **Step 3: Implement.** Run `fit` once, paste its output into `COL`/`ROW`. If the measured
  figures miss by more than the margins, re-check the definition against spec §4.4–4.5 (the
  +0.5 in `x0`/`y0`, the rotation signs, the s_m sign, the band/column split of list columns,
  the two-sided box) before anything else. Do not change materials, fog or ripple constants.
- [ ] **Step 4:** Run the tests in `--release` too. Then the gate.
- [ ] **Step 5: Commit:** "rayscrl: the scene model, the strip fit, classic's grid and the timeline".

### Task 4: the passes and the goldens

**Files:**
- Create: `effects/rayscrl/src/{pass.rs,rayscrl.wgsl}`
- Test: `effects/rayscrl/tests/rayscrl_golden.rs`

**Interfaces:**
- `pass::RayscrlPass::new(gpu: &Gpu, timeline: &Timeline) -> RayscrlPass` creates the static
  resources of spec §4.8 (font `R8Uint` 400×34, the strip palette, the scene uniform block),
  the classic palette storage buffer, pipelines and the per-frame uniform buffer.
- `RayscrlPass::draw(&mut self, gpu, enc, target, state: &RayscrlState, frame: &Framing, style)`:
  - classic: ensures the grid textures for `GridExtent::from(frame)` (rebuilt on change, from
    `grid::build`, cached), writes the palette and uniforms, one full-screen pass into
    `target.view`;
  - smooth: writes the uniforms, one full-screen pass into `target.view`.
- The reference-to-output transform comes from `Framing::fit_inside(320.0, 240.0)` centred on
  (160, row 100), rows 1.2 units, as TECHNO's `pass.rs`.

Spec points to implement exactly:
- classic: the cell containing the pixel centre; `N_m`, `texel` and the key as §4.2 in integer
  maths (`div_euclid` semantics for negative values; there are none after the `T ≥ 654 + m`
  guard);
- smooth: 4 rotated-grid samples (`SMOOTH_SAMPLES`); the strip edge's width w from the analytic
  footprint (the spread of (u, v) over the pixel's samples), never `fwidth`/`dpdx` inside the
  ray loop (spec §4.7); per sample the ray of §4.1 at the sample's reference position;
  the loop of §4.4 with the strip test on every segment (water segments only if
  `WATER_REFLECTS_STRIP`), coverage and compositing as §4.7, folded backwards so the per-level
  clamp holds; the fade in 6-bit units; decode; average in linear;
- self-intersection offsets 10⁻² world units on the GPU.

- [ ] **Step 1: Write the failing tests** (GPU; skip without an adapter):
  - `rayscrl_frames_match_their_goldens`: ticks 20, 500, 1000, 1500, 2010 at 320×180 and
    180×320, both styles: `rayscrl-{tick}-{style}-{w}x{h}`, smooth's 1500 at 1500.5 (named
    `1500.5`). 20 PNGs.
  - `black_frames`: ticks 0, 6, 8, 2052 and 2100 are black in both styles and shapes (every
    channel ≤ 1/255).
  - `classic_cells_equal_the_cpu`: classic at 1600×1200, ticks 1000 and 1500: the centre of
    every 5 × 6 cell equals `srgb` of `classic::palette(T)[classic::index_frame(T)[cell]]`
    within 1/255.
  - `smooth_matches_the_cpu_model`: smooth at 320×240, tick 500: at ≥ 90 % of pixels within
    8/255 of `scene::shade` (φ at tick 500, faded, decoded, encoded) at the pixel centre, and the
    mean within 3/255. Report the measured figures in the commit message.
- [ ] **Step 2:** Run `cargo test -p rayscrl --test rayscrl_golden`. Expected: FAIL.
- [ ] **Step 3: Implement.** Bless with `SRR_BLESS=1`, then look at every PNG and compare it by
  eye with the port's frame at the same tick (`--part rayscrl --headless --no-audio
  --dump-dir /home/ew/.cache/srr-scratch/rayscrl/… --dump-frames …`; convert the `.rgb` to PNG
  for viewing). Smooth at 16:9 should show both spheres whole on the right; at 9:16, the near
  water with a large ring highlight below the original's frame and the fogged water fading to
  black above it; at 1000 the flame and at 1500 the sword, each reflected in both spheres and
  (smooth) in the water. Classic should show the original picture in the middle and a
  continuation of it around, with no visible frame. If smooth's 1500 shows the sword's blocks,
  the strip filter is not applied.
- [ ] **Step 4:** Run the tests and the gate. Time a 3840×2160 smooth frame (headless, tick
  1500) and report it; it must be under 8 ms on the RTX 3090. If not, apply spec §4.8's fallback
  (`SMOOTH_SAMPLES` 2, then 1, above 2560 × 1440), re-time, and record it in the spec.
- [ ] **Step 5: Commit:** "rayscrl: the classic pass and smooth's ray tracer, goldens".

### Task 5: the `Rayscrl` effect, the registry entry and the README

**Files:**
- Create: `effects/rayscrl/src/effect.rs`; `effects/rayscrl/tests/effect.rs`
- Modify:
  - `effects/rayscrl/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (add `rayscrl.workspace = true`);
  - `bins/remastered/src/registry.rs`;
  - `README.md` (the effect list in the opening paragraph and the `--part` names).

**Interfaces:**
- `rayscrl::Rayscrl`, with `fn new(style: Style) -> Rayscrl` and `impl Effect<Gpu>`:
  - `duration()` is `Time::from_ticks(2053.0)` and `name()` is `"rayscrl"`;
  - `prepare` builds the `Timeline` and the `RayscrlPass` once;
  - `render` records and submits its own encoder and works with a target of any sample count,
    because it draws into `view`; after 2052 the last (black) frame holds.
- A new `EffectEntry`, appended to `registry::EFFECTS`:
  `name: "rayscrl"`, `title: "RAYSCRL - mirror-ball scroller"`,
  `music: srr_music::RAYSCRL_START`, `make: |style| Box::new(rayscrl::Rayscrl::new(style))`.
  The module is MUSIC1, which `assets::module` already serves.
- **The unknown-name test.** Change `an_unknown_part_lists_the_names`' unknown name from
  whatever `main` has (MNTSCRL's plan leaves `"rayscrl"`) to `"alku"`, or to another part name
  not in `EFFECTS` if `"alku"` is registered by then. Then grep `bins/` for `"rayscrl"` in tests
  before you finish.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_rayscrl_and_lasts_2053_ticks`.
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, render tick
    1500.5 on a fresh `Rayscrl`. On another, render ticks 0, 300, 900 and 2000 first, then
    1500.5. The pixels must be equal, in both styles. Do the same at 180×320 (which also
    exercises classic's grid rebuild).
  - `after_the_end_the_last_frame_holds`: ticks 2052, 2053 and 3000 give equal (black) frames.
  - `the_effect_draws_the_pass_goldens`: tick 1000 through `Effect::render`, both styles at
    320×180, matches `rayscrl-1000-{style}-320x180`.
  - In `registry.rs`: `find("rayscrl")` gives the entry, with `music.order == 86`,
    `music.pre_roll == 268` and `music.skip == 0`; the unknown name is an error that lists every
    name.
- [ ] **Step 2:** Run `cargo test -p rayscrl --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement**, and add RAYSCRL to `README.md` ("… and RAYSCRL (the mirror-ball
  scroller)", and `rayscrl` in the `--part` list).
- [ ] **Step 4:** Run the tests and the gate. Then check by hand:
  - Run `cargo run --release -p remastered -- --part rayscrl`, then again with `--aspect 9:16`
    and with `--style classic`. On WSLg a window should play the part with its music.
  - Run
    `SRR_EXPORT_LIMIT=5 cargo run --release -p remastered -- --part rayscrl --export out/rayscrl.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 export. Extract one frame of each with ffmpeg and read it.
  - These should be seen landing: the fade-in from 0.13 s (tick 9), orange-tinted, full at
    1.90 s (133); the still scene until the scroll at 9.33 s (654), first ink at 9.69 s (679);
    the flame, then the sword; the fade-out at 28.37 s (1988), black at 29.28 s (2052); the end
    at 29.29 s.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 5: Commit:** "rayscrl: the Rayscrl effect, its registry entry and the README".
