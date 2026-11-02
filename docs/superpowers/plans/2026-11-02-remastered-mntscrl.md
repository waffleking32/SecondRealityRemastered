# Remastered MNTSCRL Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add MNTSCRL to the player, live and exported, at any shape and refresh rate, in
`smooth` and `classic` styles, on the original's music cues. MNTSCRL is the view up through a
tree: oak leaves, a cloudy sky, and a band of lilac lettering scrolling across the sky on a wavy
surface behind the leaves.

**Architecture:** A new effect crate, `effects/mntscrl`, in the TECHNO/MINVBALL pattern:
- CPU data modules:
  - the assets (`HILLBACK.CLX`, `O2.SCI`, `POS1-3.DAT`), decoded with `sr-assets`;
  - classic's closed-form index frame and integer palette (CPU, for the port-hash tests and the
    GPU's static textures);
  - smooth's fitted surface: a bicubic B-spline forward map (u, v) → screen, solved at
    construction with a banded Cholesky, and its mesh;
  - smooth's continuous palette and sky-level field;
  - a `Timeline` that turns a tick into a `MntscrlState`.
- One WGSL module: classic's full-screen pass; smooth's picture pass (with a mip chain), surface
  (mesh) pass and composite.
- `srr-music` gains `MNTSCRL_START`, and `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`. The fit and every table are built
once, in `Timeline::new`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`). `sha2` as the pinned workspace
dev-dependency (TECHNO ruling TC3). No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-mntscrl-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick and §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/mntscrl.rs` (`scr`, `ramp`, `black_bands`, `apply_bias`,
  `pos_list`, the phase machine and its constants);
- `wiki/MNTSCRL.md`, `docs/fidelity/mntscrl.md`;
- `upstream/SecondReality/FOREST/READ2.PAS`, `ROUTINES.ASM`, `READMSK2.PAS`.

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary (`--part mntscrl --headless --no-audio --dump-frames …
--positions …`, plus `--block 2` and `--block 3` runs), or from Python models: the closed form
of spec §4.3 reproduces all 27 dumped frames with 0 differing indices and RGB pixels, and the
surface fit's figures (spec §4.4) come from a pure-Python least-squares fit of the same
definition. The scripts are at `/home/ew/.cache/srr-scratch/mntscrl/py/` (`load.py`,
`model.py`, `fit.py`, `ext.py`); they are scratch, not part of the repo.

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
- **Colour:** every palette value is a 6-bit display value: divide by 63, then decode sRGB to
  linear with `srr_gpu::srgb` (WGSL via `srr_gpu::srgb::with_wgsl`, CPU checks via
  `srr_gpu::srgb::decode`).
- **Other plans in flight:** this plan starts from `main` with `Start::skip` and the `sha2`
  workspace dev-dependency present. PANICEND's plan switches the registry's unknown-part test to
  `"mntscrl"`; Task 5 switches it to `"rayscrl"`, which no plan registers. If PANICEND has not
  landed, the test's current unknown name is whatever `main` has; switch it to `"rayscrl"` all
  the same and grep `bins/` for `"mntscrl"` in tests.

## Review Focus

1. **The phase convention.** A list-k pixel covers u ∈ [c + (2 − k)/3, c + (3 − k)/3). Classic's
   shift count is `q = (n − k) div 3` with n = T − 136, and a list not yet blitted (n < k) shows
   the background. Smooth's `s = u + (τ − 136)/3 − 2/3 − 104`. The port hashes pin classic, and
   the s-vs-classic test pins smooth. Tasks 2 and 3.
2. **The strip's end.** `min(jj − 104, 640)` and `S(r, 640) = S(r + 1, 0)` (0 for row 30). The
   1881 hash is after the cap (≈ 1656). Task 2.
3. **The palette's edges.** Band = 0..31 and 128..159. The fade-in leaves the band black; the
   ramp is `min((T − 137) div 2, 62)`; the fade-out starts from the full target (entry 151's
   blue 63) at 1979. Task 2.
4. **The fit is a definition.** Knots, domain, λ, sample positions and penalty are spec §4.4's,
   exactly; the hit-rate test is the arbiter. Do not tune them to pass. Task 3.
5. **Texture lifetimes.** The surface target and its depth buffer are recreated only when the
   output size changes; the 320×200 picture texture is created once and rewritten per frame; a
   0×0 frame never reaches them. Task 4.
6. **Seeking and export determinism.** `Timeline::at` must not depend on earlier calls. Rendering
   tick 1500 cold equals rendering it after ticks 0..1500. Task 5.

---

### Task 1: `MNTSCRL_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces `pub const MNTSCRL_START: Start = Start { song: "MUSIC1", order: 42, skip: 0, pre_roll: 11, tick_offset: <found> }`,
  re-exported from `srr_music`.
- Its comment states:
  - order 42 is block 3's `restartmus` row (`MAIN/U2.ASM:856-863`), the port's
    `music_for_part("mntscrl")`;
  - the pre-roll is the port's `MUSIC_PRE_ROLL` (boot 419 − the clock's 408);
  - `tick_offset` was found by search against the port's per-tick CSV (spec §3.2);
  - no `skip`: the `--part` run is the port's `--block 3` run, which matches the reference's
    `second3` trace (ruling MS1).

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part mntscrl --headless --positions` run (measured 2026-11-02): the published
// position at these effect ticks. Each pair is the last tick of a row, then the first of the next.
const MNTSCRL_ANCHORS: [(i64, (u8, u8)); 10] = [
    (6, (0, 0)), (7, (42, 1)), (78, (42, 9)), (79, (42, 10)), (135, (42, 16)),
    (136, (42, 17)), (1978, (45, 52)), (1979, (45, 53)), (2043, (45, 60)), (2044, (45, 61)),
];
#[test] fn mntscrl_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC1, &MNTSCRL_START).unwrap();
    for (tick, pos) in MNTSCRL_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_mntscrl_cue_fires_first_at_1979() {
    let mut m = Music::new(MUSIC1, &MNTSCRL_START).unwrap();
    while m.effect_tick() < 263 { m.poll(); }
    while m.effect_tick() < 1979 {
        assert_ne!(m.musplus(), -11, "READ2.PAS:200 would fire at {}", m.effect_tick());
        m.poll();
    }
    assert_eq!(m.musplus(), -11);
}
```

- [ ] **Step 2:** Run `cargo test -p srr-music mntscrl`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try every value from 0 to 24, and take the
  one for which every anchor matches. Expect 12. If no value fits, stop and report. Do not
  loosen the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: MNTSCRL start, pinned to the port's per-tick rows".

### Task 2: `effects/mntscrl`, the assets and classic's closed form

**Files:**
- Copy: `HILLBACK.CLX`, `O2.SCI`, `POS1.DAT`, `POS2.DAT`, `POS3.DAT` from the port's
  `assets/FOREST/` into `assets/FOREST/`, byte for byte; add their rows to
  `assets/PROVENANCE.md` (full SHA-256 from the port's `assets/PROVENANCE.md`).
- Create: `effects/mntscrl/Cargo.toml` (anyhow, sr-assets, srr-core, srr-gpu, wgpu, bytemuck;
  dev: sha2), `effects/mntscrl/src/{lib.rs,data.rs,classic.rs}`; add the crate to the workspace
  members and `[workspace.dependencies]`.
- Test: unit tests in `data.rs` and `classic.rs`

**Interfaces:**
- `data::Data::new() -> anyhow::Result<Data>` from the embedded files (`include_bytes!`), with:
  - `bg: Vec<u8>` (64,000 indices), `pal: [[u8; 3]; 256]` (6-bit);
  - `strip: Vec<u8>` (raw O2 values, 31 rows × 640);
  - `lists: [Vec<ListPixel>; 3]`, `ListPixel { offset: u16, col: u8, row: u8 }`, and a
    `pixel_map: Vec<u32>` (64,000; `k << 16 | r << 8 | c` or `u32::MAX`);
  - the checks of the port's `pos_list`: 7,347 columns per list, every offset < 64,000.
- `classic::biased(strip, row, col) -> u8`: spec §4.3's S, column 640 included.
- `classic::index_frame(&Data, tick: i64) -> Vec<u8>` and `classic::palette(&Data, tick: i64) -> [[u8; 3]; 256]`,
  exactly spec §4.3, for any tick (before 0 as 0, after 2043 as 2043).

- [ ] **Step 1: Write the failing tests:**
  - `the_assets_are_the_ports`: SHA-256 of each file (spec §2); list sizes 5,197 / 5,185 /
    5,210; pairwise disjoint (15,592 distinct); largest offset 63,870; palette entries 1, 18, 42,
    128, 138, 151, 159 as spec §2; 19..31 equal 18; 160..255 equal 32..127; the picture's
    indices are within 1..126 with 39,380 below 32; O2 column 0 is 0 in rows 0..30 and the
    inked columns are 2..=639.
  - `classic_frames_hash_to_the_ports`: `index_frame` at 0, 1, 64, 135, 136, 137, 138, 139,
    262, 500, 1000, 1881, 1979 and 2043, SHA-256 equal to spec §4.3's table (0..135 are the
    background's hash).
  - `classic_palette_steps_as_the_port`: the examples of spec §4.3 (entry 42 at 2, 12, 25;
    entry 151 at 139, 200, 261, 1978, 1979, 1980, 2010), plus every entry black at 0, 1 and
    2043; at 64 non-band entries at target and band black; band entries black at 136 and 137
    (step 0); at 262 entry 151 (57, 54, 62) and entry 18 (34, 45, 62).
  - `the_strip_end_is_blank`: `biased(_, r, 640)` is 0 for every row.
- [ ] **Step 2:** Run `cargo test -p mntscrl`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** `index_frame` evaluates the closed form per listed pixel (no
  replay of `scr`): `n = T − 136`, skip if `n < k`, `q = (n − k).div_euclid(3)`,
  `jj = c + q`, `f = if jj < 104 { 0 } else { biased(r, min(jj − 104, 640)) }`,
  `bg.wrapping_add(f)`.
- [ ] **Step 4:** Run `cargo test -p mntscrl`, then the gate. Expected: all pass. If a hash
  differs, dump the port's frame (`--part mntscrl --headless --no-audio --dump-dir <disk dir>
  --dump-frames <T>`) and diff; the port wins.
- [ ] **Step 5: Commit:** "mntscrl: the assets and classic's closed form, hashed against the port".

### Task 3: smooth's surface, palette and the `Timeline`

**Files:**
- Create: `effects/mntscrl/src/{surface.rs,smooth.rs,timeline.rs}`
- Test: unit tests in each

**Interfaces:**
- `surface::Surface::fit(&Data) -> Surface`: spec §4.4 exactly.
  - Uniform cubic B-spline, knot spacing 2 × 2, u ∈ [−60, 238] (152 control points), v ∈ [0, 31]
    (19). Basis index `i = clamp(⌊(u + 60)/2⌋, 0, 148)`, `t = (u + 60)/2 − i` (t may exceed 1
    only at the clamped top end); likewise `j = clamp(⌊v/2⌋, 0, 15)`.
  - Samples: every list pixel, (x + 0.5, y + 0.5) at (c + (2 − k)/3 + 1/6, r + 0.5).
  - Penalty: λ = 0.1 times the sum of squared second differences of control points along i
    and along j, for x and y alike.
  - Normal equations with index `i·19 + j`; banded Cholesky (half-bandwidth 60). x and y share
    the matrix.
  - `Surface::map(u, v) -> (f64, f64)` and `Surface::invert(x, y, start: (f64, f64)) -> (f64, f64)`
    (Newton, 20 iterations, finite-difference or analytic Jacobian).
  - `Surface::mesh() -> (Vec<Vertex>, Vec<u32>)`: u ∈ [−30, 237], v ∈ [0, 31], step 0.5
    (535 × 63 vertices, 66,216 triangles); `Vertex { pos: [f32; 2] /* reference pixels */, uv: [f32; 2] }`.
- `smooth::palette(&Data, tau: f64) -> [[f32; 3]; 256]` (6-bit units), spec §4.7.
- `smooth::strip_coord(u: f64, tau: f64) -> f64`: `u + (tau − 136)/3 − 2/3 − 104`.
- `smooth::sky_level(&Data) -> Vec<f32>`: sky index on sky pixels; leaf pixels by Jacobi
  diffusion of their 4-neighbours, sky fixed, starting from the nearest sky pixel's level and
  run until the largest step change is below 1e-3 (ruling MS-M1; was 256 iterations from 0).
- `timeline::Timeline::new() -> anyhow::Result<Timeline>` (data, fit, mesh, sky level), and
  `Timeline::at(&self, tick: f64, style: Style) -> MntscrlState`: classic → whole tick T and
  `classic::palette(T)`; smooth → τ and `smooth::palette(τ)`; both carry `text_on: τ ≥ 136`.
  The tick is clamped to [0, 2043].

- [ ] **Step 1: Write the failing tests:**
  - `the_fit_matches_the_lists`: forward RMS over the 15,592 samples ≤ 1.43 px (measured
    1.420); inverting at every list pixel's centre from its cell centre, ≥ 85.9 % land in their
    own cell (measured 85.98 %) and ≥ 98.4 % within half a column and one row of the cell
    centre (measured 98.49 %).
  - `the_near_end_is_off_every_shape`: for v in 0..=31 step 0.5, F(−30, v) (reference pixels:
    x, and y in rows) is outside the 16:9 view (x ∈ [−53.3, 373.3], y ∈ [0, 200]) and outside
    the 9:16 view (x ∈ [0, 320], y ∈ [−137, 337]). Derive both rectangles from
    `Framing::fit_inside(320.0, 240.0)` rather than hard-coding them. Measured: F(−30, 0) ≈
    (−112.5, 310.0), F(−30, 31) ≈ (−131.8, 345.1), all 63 points outside.
  - `smooth_scroll_agrees_with_classic`: at ticks 138, 500 and 1881, for every list pixel with
    n ≥ k, `⌊strip_coord(c + (2 − k)/3 + 1/6, T)⌋ == c − 104 + (n − k) div 3`.
  - `smooth_palette_is_continuous`: equal to classic's within 1 (6-bit) at 12, 200 and 2010;
    `palette(1978.999)` and `palette(1979.0)` within 0.01; every entry at its target at 1979;
    black at 2043.
  - `the_sky_level_keeps_the_sky`: diffusion leaves every sky pixel's level equal to its index,
    and leaf pixels lie within 1..18.
  - `the_timeline_lands_on_its_ticks`, at the spec §3 boundaries: black at 0 and 1; leaf
    entry 42 at (1, 1, 1) at 2 and its target from 25; band black through 136 and 137, step 1 at
    139, 62 at 261–1978; `text_on` false at 135.9, true at 136; 263 continues the scroll; 1979
    is the fade's first step (entry 151's blue 63); black at 2043; ticks below 0 and above 2043
    clamp.
  - `the_folds_are_where_measured`: over the full fit domain at step 0.5, the negative-Jacobian
    grid samples number about 3,937 (3,262 at u < −30, 658 at u ∈ [119, 237]; an earlier grid
    gave 3,893). Assert the total within ±3 % and that none lies in u ∈ [−30, 110): the drawn
    near part has no folds. Keep the list of fold
    points for Task 4's depth test.
  - `the_far_end_fades`: the weight `clamp((237 − u)/13, 0, 1)` is 1 at 224, 0 at 237, 0.5 at
    230.5.
- [ ] **Step 2:** Run `cargo test -p mntscrl`. Expected: FAIL.
- [ ] **Step 3: Implement.** If the fit's figures differ from the measured ones by more than
  0.2 percentage points, re-check the definition against spec §4.4 before anything else
  (sample positions, basis clamping, the penalty's two directions). Do not change knots or λ.
- [ ] **Step 4:** Run the tests in `--release` too (the fit should take well under a second;
  report its time in debug). Then the gate.
- [ ] **Step 5: Commit:** "mntscrl: smooth's fitted surface, palette and the timeline".

### Task 4: the passes and the goldens

**Files:**
- Create: `effects/mntscrl/src/{pass.rs,mntscrl.wgsl}`
- Test: `effects/mntscrl/tests/mntscrl_golden.rs`

**Interfaces:**
- `pass::MntscrlPass::new(gpu: &Gpu, timeline: &Timeline) -> MntscrlPass` creates the static
  textures of spec §4.8 (index, pixel map, classic strip 641×31 biased, smooth strip 640×31
  `R16Float` with CPU mips, sky level `R16Float` with CPU mips), the mesh buffers, the
  320×200 `Rgba16Float` picture texture with a full mip chain, samplers (nearest/clamp;
  linear/mirror-repeat with mips), pipelines and the uniform buffer.
- `MntscrlPass::draw(&mut self, gpu, enc, target, state: &MntscrlState, frame: &Framing, style)`:
  - classic: one full-screen pass into `target.view`;
  - smooth: the picture pass and its mip chain, the surface pass into an output-sized
    `Rgba32Float` + `Depth32Float` (lazily recreated on size change), then the composite into
    `target.view`;
  - depth is `(u + 30)/267`, mapping the mesh's u ∈ [−30, 237] to [0, 1], compare `Less`,
    cleared to 1: the smaller u wins where the surface folds;
  - the composite reads the surface target with `textureLoad` (`Rgba32Float` is not
    filterable).
- The reference-to-output transform comes from `Framing::fit_inside(320.0, 240.0)` centred on
  (160, row 100), rows 1.2 units, as TECHNO's `pass.rs`.

Spec points to implement exactly:
- classic outside the frame clamps the cell to [0, 319] × [0, 199] and shows `bg` only (no
  letters);
- smooth inside: Catmull-Rom of B, L and b̃ with per-tap palette decode; outside: mirror-repeat
  trilinear at `λ = log2(1 + d/8)` and B darkened by `1 − 0.4·smoothstep(0, 96, d)`;
- the surface fragment writes (u, v, strip mip level, 1); the composite turns u into s
  (`strip_coord`), f̃ by Catmull-Rom (mip level from the surface target), α by the 0.5 level
  over one output pixel, colour `R(b̃ + max(f̃, 1))`, weight `α·(1 − L)·clamp((237 − u)/13, 0, 1)·covered`;
- every colour formed in 6-bit units, then decoded.

- [ ] **Step 1: Write the failing tests** (GPU; skip without an adapter):
  - `mntscrl_frames_match_their_goldens`: ticks 12, 200, 681, 1281, 1881, 2010 at 320×180 and
    180×320, both styles: `mntscrl-{tick}-{style}-{w}x{h}`, smooth's 1281 at 1281.5 (named
    `1281.5`). 24 PNGs.
  - `black_frames`: ticks 0, 1, 2043 (and the clamp at 2100) are black in both styles and
    shapes (every channel ≤ 1/255).
  - `classic_cells_equal_the_cpu`: classic at 1600×1200, ticks 500 and 1881: the centre of
    every 5 × 6 cell equals `srgb` of `classic::palette(T)[classic::index_frame(T)[cell]]`
    within 1/255.
  - `the_surface_pass_matches_the_lists`: smooth's surface target at 320×240, tick 1000: at
    every covered target pixel, the (u, v) written is within 0.05 of `Surface::invert` at that
    pixel's centre (mapped back to reference pixels), at ≥ 99 % of covered pixels. (Do not test
    the cell-hit rate here: at target-pixel centres it is 68.65 % at 320×240, 81.83 % at
    1600×1200; the 85.98 % holds only at the original's pixel centres, Task 3.)
  - `the_nearer_surface_wins`: at a fold over sky (pick one from Task 3's fold list with L = 0),
    the surface target holds the smaller of the overlapping u values.
- [ ] **Step 2:** Run `cargo test -p mntscrl --test mntscrl_golden`. Expected: FAIL.
- [ ] **Step 3: Implement.** Bless with `SRR_BLESS=1`, then look at every PNG and compare it by
  eye with the port's frame at the same tick (`--part mntscrl --headless --no-audio
  --dump-dir /home/ew/.cache/srr-scratch/mntscrl/… --dump-frames …`; convert the `.rgb` to PNG
  for viewing). Smooth at 9:16 should show the band continuing below the picture at the lower
  left, and the mirrored, blurred picture above and below. If the extension constants (8;
  0.4 over 96) need changing, change them in the spec in the same commit and say why.
- [ ] **Step 4:** Run the tests and the gate.
- [ ] **Step 5: Commit:** "mntscrl: the classic pass, smooth's surface and composite, goldens".

### Task 5: the `Mntscrl` effect, the registry entry and the README

**Files:**
- Create: `effects/mntscrl/src/effect.rs`; `effects/mntscrl/tests/effect.rs`
- Modify:
  - `effects/mntscrl/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (add `mntscrl.workspace = true`);
  - `bins/remastered/src/registry.rs`;
  - `README.md` (the effect list in the opening paragraph and the `--part` names).

**Interfaces:**
- `mntscrl::Mntscrl`, with `fn new(style: Style) -> Mntscrl` and `impl Effect<Gpu>`:
  - `duration()` is `Time::from_ticks(2044.0)` and `name()` is `"mntscrl"`;
  - `prepare` builds the `Timeline` and the `MntscrlPass` once;
  - `render` records and submits its own encoder and works with a target of any sample count,
    because it draws into `view`; after 2043 the last (black) frame holds.
- A new `EffectEntry`, appended to `registry::EFFECTS`:
  `name: "mntscrl"`, `title: "MNTSCRL - tree and sky scroller"`,
  `music: srr_music::MNTSCRL_START`, `make: |style| Box::new(mntscrl::Mntscrl::new(style))`.
  The module is MUSIC1, which `assets::module` already serves.
- **The unknown-name test.** Change `an_unknown_part_lists_the_names`' unknown name to
  `"rayscrl"`. Then grep `bins/` for `"mntscrl"` in tests before you finish.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_mntscrl_and_lasts_2044_ticks`.
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, render tick
    1500.5 on a fresh `Mntscrl`. On another, render ticks 0, 300, 900 and 2000 first, then
    1500.5. The pixels must be equal, in both styles. Do the same at 180×320.
  - `after_the_end_the_last_frame_holds`: ticks 2043, 2044 and 3000 give equal (black) frames.
  - `the_effect_draws_the_pass_goldens`: tick 681 through `Effect::render`, both styles at
    320×180, matches `mntscrl-681-{style}-320x180`.
  - In `registry.rs`: `find("mntscrl")` gives the entry, with `music.order == 42`,
    `music.pre_roll == 11` and `music.skip == 0`; `find("rayscrl")` is an error that lists every
    name.
- [ ] **Step 2:** Run `cargo test -p mntscrl --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement**, and add MNTSCRL to `README.md` ("… and MNTSCRL (the tree and the
  sky scroller)", and `mntscrl` in the `--part` list).
- [ ] **Step 4:** Run the tests and the gate. Then check by hand:
  - Run `cargo run --release -p remastered -- --part mntscrl`, then again with `--aspect 9:16`
    and with `--style classic`. On WSLg a window should play the part with its music.
  - Run
    `SRR_EXPORT_LIMIT=5 cargo run --release -p remastered -- --part mntscrl --export out/mntscrl.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 export. Extract one frame of each with ffmpeg and read it.
  - These should be seen landing: the leaves from 0.03 s (tick 2), full at 0.36 s (25); the
    scroll and the sky's fade-in from 1.94 s (136, first visible 139); the fade-out at 28.24 s
    (1979), black at 29.15 s (2043); the end at 29.16 s.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 5: Commit:** "mntscrl: the Mntscrl effect, its registry entry and the README".
