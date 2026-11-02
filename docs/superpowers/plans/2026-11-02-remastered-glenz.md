# Remastered GLENZ Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add GLENZ to the player: the wipe, the bouncing checkered plate and the two glass solids,
live and exported, at any shape and refresh rate, in `smooth` and `classic` styles, on the
original's music cues.

**Architecture:** A new effect crate, `effects/glenz`, in the PLZPART pattern:
- CPU data modules: the wipe and bounce recurrences, a one-time replay of the main loop's 16-bit
  physics, the float transform and projection, the palettes, the plate, the slot allocator and a
  `Timeline` that turns a tick into a `GlenzState`.
- One WGSL module with two passes: an additive coverage pass that counts the triangles over each
  sample, and a full-screen composite that applies the original's palette-index model.
- `srr-music` gains `GLENZ_START`; `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`: the replay runs once, at construction.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-engine` at tag `v2026-10-31.0`). No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-glenz-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick, §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`,
under `bins/secondreality/src/parts/glenz/` (`mod.rs`, `math.rs`, `poly.rs`, `intro.rs`) and
`parts/sin1024.rs`. The port is MIT-licensed and by the same author, so CPU-side code and unit
tests may be adapted from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message.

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

1. **Seams in the XOR model.** Triangles sharing an edge must partition samples exactly (the
   rasterizer's top-left rule), so no pixel along a shared edge shows a wrong group or a stray
   bit. Check a blessed frame at 4× zoom along the solids' edges. Task 4.
2. **Interpolation across discontinuities.** `rx` wraps at 10,800 (frame 337.5), the second
   solid's `3600 − rx/3` wraps with it, landings revert `ypos`, and phase changes (755→756,
   1159→1160) are hard cuts. Interpolate unwrapped angles; never interpolate across a phase cut.
   Task 2.
3. **The coverage texture's lifetime.** It is recreated when the target's size or the style's
   sample count changes (resize, portrait/landscape flips, style switch), never per frame, and a
   0×0 frame never reaches it. Task 4.
4. **Colour order.** The 6-bit sum `min(63, base + backpal[j]/4)` is formed in display units and
   only then divided by 63 and decoded from sRGB to linear (ruling R12/R13). Task 4.
5. **Seeking and export determinism.** `Timeline::at` must not depend on previous calls; the
   replay is built once in `Timeline::new`. Rendering tick 3000 cold equals rendering it after
   ticks 0..3000. Task 5.

---

### Task 1: `GLENZ_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces: `pub const GLENZ_START: Start = Start { song: "MUSIC1", order: 0, pre_roll: 0, tick_offset: <found> }`,
  re-exported from `srr_music`. Its comment states: order 0 from the port's
  `music_for_part("glenz")`; no part pre-roll; `tick_offset` found by search against the port's
  per-tick CSV (spec §3).

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part glenz --headless --positions` run (measured 2026-11-02): the published
// position at these effect ticks; entries marked first are the first tick of a new row.
const GLENZ_ANCHORS: [(i64, (u8, u8)); 10] = [
    (13, (0, 0)), (14, (0, 1)), (17, (0, 1)), (18, (0, 2)), (267, (0, 63)),
    (268, (1, 0)), (708, (2, 44)), (709, (2, 45)), (3311, (13, 48)), (3312, (13, 49)),
];
#[test] fn glenz_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC1, &GLENZ_START).unwrap();
    for (tick, pos) in GLENZ_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_glenz_gate_and_exit_read_musplus() {
    let mut m = Music::new(MUSIC1, &GLENZ_START).unwrap();
    while m.effect_tick() < 708 { m.poll(); }
    assert_eq!(m.musplus(), -20);
    m.poll();
    assert_eq!(m.musplus(), -19); // tick 709: the wait ends
    while m.effect_tick() < 1159 { m.poll(); }
    while m.effect_tick() < 3312 {
        let p = m.musplus();
        assert!(!(p < 0 && p > -16), "early exit cue {p} at tick {}", m.effect_tick());
        m.poll();
    }
    assert_eq!(m.musplus(), -15); // tick 3312: the exit
}
```

- [ ] **Step 2:** Run `cargo test -p srr-music glenz`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try values from 0 to 20 and take the one
  for which every anchor matches. Expect 1. If no value fits, stop and report. Do not loosen the
  test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: GLENZ start, pinned to the port's per-tick rows".

### Task 2: `effects/glenz`, the motion: wipe, bounce, replay and geometry

**Files:**
- Create: `effects/glenz/Cargo.toml` (srr-core, srr-gpu, wgpu, bytemuck, anyhow), `effects/glenz/src/{lib.rs,intro.rs,physics.rs,model.rs,geometry.rs}`
- Modify: the root `Cargo.toml` (`glenz = { path = "effects/glenz" }` in `[workspace.dependencies]`)
- Test: unit tests in each module

**Interfaces:**
- Produces:
  - `intro::WIPE_BODIES: u32 = 47`, `intro::BOUNCE_BODIES: u32 = 177`;
  - `intro::Wipe { pub zy: i32, pub zy2: i32, pub grey: i32 }` and
    `intro::wipe_body(n: u32) -> Wipe` (body 1..=47, from `intro.rs` `Zoomer::tick`);
  - `intro::bounce_yy(n: u32) -> i32` (body 1..=177; 767 from 177 on, from `intro.rs` `Bounce::tick`);
  - `intro::band(yy: f64, style: Style) -> (f64, f64)`: `(y1, y2)`. Classic: integer
    `y = ⌊yy⌋/16`, `130 + y/2`, `130 + 3y/2`; Smooth: `130 + yy/32`, `130 + 3yy/32`;
  - `model::{POINTS: [[f64; 3]; 14], POINTSB: [[f64; 3]; 14], TRIANGLES: [[usize; 3]; 24], WORDS1: [u16; 24], WORDS2: [u16; 24]}`
    (`MAIN.C:60-74`, `135-149`, `176-240`; port `mod.rs`, `poly.rs`);
  - `physics::MainFrame { pub ypos: i16, pub yposa: i16, pub jello: i16, pub xscale: i16, pub yscale: i16, pub zscale: i16, pub bscale: i16, pub oxp: i16, pub oyp: i16, pub ozp: i16, pub oxb: i16, pub oyb: i16, pub ozb: i16, pub lightshift: i16, pub pal: [[u8; 3]; 16], pub backpal: [[u8; 3]; 16] }`;
  - `physics::replay(backpal: [[u8; 3]; 16]) -> Vec<MainFrame>`: index F = 0..=2200, entry 0
    the initial state; `MainState::step` from the port's `mod.rs`, with `i16`, `wrapping_mul` and
    truncating division, and `SIN1024` copied from `parts/sin1024.rs`. The band clear's buffer
    writes are dropped (the plate erase is a row in Task 3);
  - `geometry::rows(a0: f64, a1: f64, a2: f64) -> [[f64; 3]; 3]`: `[row_x, row_vert, row_depth]`
    from spec §4.4, angles in tenths of a degree;
  - `geometry::Pose { pub angles: [f64; 3], pub scale: [f64; 3], pub offset: [f64; 3], pub clip: bool }`
    (`scale` = xscale, yscale, zscale; `offset` already includes `ypos + 1500` and `7500`);
  - `geometry::pose1(frames: &[MainFrame], f: f64, style: Style) -> Option<Pose>` and
    `geometry::pose2(...)`: interpolated at fractional frame `f`, `None` when the solid is off
    (`xscale <= 4`; `f <= 800 || bscale <= 4`, judged at `⌊f⌋`). Angles from the closed forms
    `rx = 32f`, `ry = 7f`, `rz = 0`; the second solid's are `3600 − rx/3` (Classic: integer
    `⌊rx mod 10800⌋ / 3`). Smooth holds `ypos` at −2799 over F 744–800;
  - `geometry::project(points: &[[f64; 3]; 14], pose: &Pose) -> [[f64; 3]; 14]`: `(sx, row, Z)`
    with `sx = 160 + 256X/Z`, `row = 130 + 213Y/Z`, and `Y = min(Y, 1500)` when `pose.clip`;
  - `geometry::cross(p: &[[f64; 3]; 14], tri: [usize; 3]) -> f64`;
  - `geometry::shade(cross: f64, lightshift: i16, style: Style) -> f64` (spec §4.4).

- [ ] **Step 1: Write the failing tests:**
  - `the_wipe_takes_47_bodies`: `wipe_body(47)` is `Wipe { zy: 260, zy2: 125, grey: 30 }`;
    `wipe_body(46).zy < 260`; greys of bodies 1, 2, 3 are 0, 0, 1.
  - `the_bounce_takes_177_bodies`: `bounce_yy` of bodies 1–4 is 1, 3, 6, 10; `bounce_yy(177)`
    and `bounce_yy(500)` are 767; `band(767.0, Style::Classic) == (153.0, 200.0)`;
    `band(0.0, Style::Classic) == (130.0, 130.0)`.
  - `the_replay_matches_the_ports_oracles` (port `the_object_switches_follow_the_scales`):
    at F 800, `xscale` 115, `zscale` 125, `ypos` −2799, `jello` −123; the first F with
    `bscale > 4` past 800 is 803; `lightshift` first 10 at 858; `xscale <= 4` first at 2120;
    `bscale <= 4` again first at 2185.
  - `the_solid_lands_three_times`: the frames where `yposa` turns from positive to non-positive
    are exactly [150, 408, 670].
  - `the_palette_phases_have_the_source_boundaries`: adapt the port's test of that name
    (`pal` at 700, 701, 764, 789, 790, 2069, 2070, 2133).
  - `rows_match_the_ports_matrix_words`: `rows(300.0, 700.0, 1100.0)` scaled by 32768 matches the
    port's `[-24170, 21399, -5603, -10530, -3833, 30791, 19452, 24514, 9705]` within ±4, with the
    word layout `[row_x | row_vert | row_depth]` = words `[0,1,2 | 3,4,5 | 6,7,8]`; and
    `rows(0.0, 900.0, 0.0)` against `[32766, 0, 0, 0, 0, 32767, 0, -32765, 0]`.
  - `the_first_solid_enters_on_frame_44`: the largest `row` over the first solid's projected
    vertices is in (−1.0, 0.0) at F 43 (≈ −0.949) and in [0.0, 1.0) at F 44 (≈ 0.440).
  - `frame_141_matches_the_ports_picture`: the first solid's vertices span `sx` 92.4–226.8 and
    `row` 79.4–180.7, each within 0.5 (the port's frame at tick 1300 has its front faces at
    x 93–225, rows 81–179).
  - `the_pool_never_runs_out_and_z_stays_far`: over F 1..=2153, at most 12 of the first solid's
    triangles have `cross >= 0`, and every projected Z of both solids is above 3000.
  - `interpolation_is_continuous_across_the_angle_wrap`: `pose1` at f 337.4, 337.5, 337.6 gives
    angles whose differences, taken modulo 3600, are under 4 tenths of a degree.
- [ ] **Step 2:** Run `cargo test -p glenz`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the Interfaces items.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "glenz: wipe, bounce, 16-bit main-loop replay and the solids' geometry".

### Task 3: the plate, the palettes, the slots and the `Timeline`

**Files:**
- Create: `assets/GLENZ/FC.UH`, copied byte for byte from the port's `assets/GLENZ/FC.UH`; add
  its row to `assets/PROVENANCE.md` (SHA-256
  `c63d6290b66b679440643e003cc879fa8e85c9a78ef723e1a2f913c39e3ac15e`)
- Create: `effects/glenz/src/{plate.rs,palette.rs,slots.rs,timeline.rs}`
- Test: unit tests in each module

**Interfaces:**
- Produces:
  - `plate::FC_UH: &[u8] = include_bytes!("../../../assets/GLENZ/FC.UH")`;
  - `plate::Picture { pub pixels: Vec<u8>, pub palette: [[u8; 3]; 256] }` and
    `plate::decode(bytes: &[u8]) -> anyhow::Result<Picture>`: `Uh1` magic, 320×200, palette at
    16, pixels at 784;
  - `plate::{HORIZON: f64 = -140.0, TOP: f64 = 1.0, FRONT: f64 = 100.0, U_SHIFT: f64 = -0.14}`
    and `plate::procedural_index(x: f64, p: f64) -> u8`: spec §4.3 (6 light, 2 dark for
    p in [1, 101); 12 edge for p in [101, 108); else 0);
  - `palette::picture_backpal() -> [[u8; 3]; 16]` (FC.UH entries 0–15),
    `palette::rebuilt_backpal() -> [[u8; 3]; 16]`;
  - `palette::low_pal(frames: &[MainFrame], f: f64, style: Style) -> [[f32; 3]; 16]`: the `pal`
    shown at display frame `f` (the frame `⌊f⌋ − 1`'s `pal`, spec §4.5). Classic: integer
    entries, whole-frame steps. Smooth: the continuous fades;
  - `palette::base(word: u16, shade: f64, lightshift: i16) -> [f32; 3]` and
    `palette::fresh_base(word: u16, slot: u8) -> [f32; 3]` (`[16 − slot/2, 0, 0]` or black);
  - `slots::replay(frames: &[MainFrame]) -> Vec<[Option<u8>; 24]>`: for each F, the slot a face
    was freshly given on that frame. Faces are walked in table order, interleaved: a hidden face
    frees its slot when the walk reaches it, and a newly visible face takes the lowest even slot
    2..=30 free at that moment (port `poly.rs:343-372` `build` over `ColourState::face`, keyed per
    face, A37). Freeing all hidden faces first is wrong: it differs on 207 frames (first F 96);
  - `timeline::{WIPE_FIRST: i64 = 709, BOUNCE_FIRST: i64 = 756, MAIN_ORIGIN: i64 = 1159, MAIN_LAST_FRAME: i64 = 2153, DURATION_TICKS: f64 = 3313.0}`;
  - `timeline::Phase { Black, Wipe, Plate, Main }`;
  - `timeline::GlenzState { pub phase: Phase, pub wipe: (f64, f64, f64), pub band: (f64, f64), pub erase_row: f64, pub pal: [[f32; 3]; 16], pub backpal: [[f32; 3]; 16], pub solids: [Option<[[f64; 3]; 14]>; 2], pub base: [[f32; 3]; 24], pub group_fade: f32 }`
    (`wipe` = `(zy, zy2, grey)` in 400-line rows and 6-bit units; `band` in 200-line rows;
    `erase_row` in 200-line rows, `f64::INFINITY` once it reaches 200 (ruling G1); colours in
    6-bit units, before any decode; `group_fade` is 1.0 except in Smooth's second fade, where it
    is the low palette's fade factor (ruling G2));
  - `timeline::wipe_edges(zy: f64, zy2: f64, frame: &Framing) -> (f64, f64)`: the spec §4.1
    edge-anchored band edges in 400-line rows, `(lerp(out_top, 261, zy/260), lerp(out_bottom, 274, zy2/125))`,
    where `out_top`/`out_bottom` are the output's top and bottom edges in 400-line rows under
    `fit_inside(320.0, 240.0)` (rows 0.6 units tall, centred on row 200). The shader mirrors it;
  - `timeline::Timeline`, with `fn new() -> Timeline` (decodes FC.UH, runs the replay and the
    slot replay once) and `fn at(&self, ticks: f64, style: Style) -> GlenzState`, following
    spec §3. `at` from 3313 on returns the state at 3312.999.

- [ ] **Step 1: Write the failing tests:**
  - `fc_uh_decodes_as_the_plate_picture`: 320×200; palette entries 1 and 7 are (13, 9, 13) and
    (26, 20, 27); row 1's first and last non-zero pixels are at x 66 and 254; row 100 spans
    0–319.
  - `the_procedural_plate_matches_fc_uh`: over FC.UH rows 2–99, among pixels of index 1–3 (dark)
    or 5–7 (light), `procedural_index(x + 0.5, y + 0.5)` gives the same class for ≥ 90% (spec
    measured 91.3% over rows 2–99).
  - `the_rebuilt_palette_is_the_red_ramp`: entries 0, 1, 7, 8, 14 are (0,0,0), (10,0,0),
    (60,0,0), (16,16,16), (63,16,16).
  - `the_low_palette_lags_a_frame`: Classic `low_pal` at f 701.0 is the picture palette, at 702.0
    entry 1 is (12, 8, 12), at 765.0 all black, at 791.0 the rebuilt palette; at 2134.0 entry 7
    is (0, 0, 0) and at 2133.0 entry 7 is (0, 0, 0) (60·1/64 truncates to 0).
  - `a_group_is_the_face_over_a_quarter_of_the_background`: `base(0x4002, 40.0, 9)` is
    (7, 20, 40); `base(0x4004, 40.0, 9)` is (40, 40, 40); `base(0x4002, 40.0, 10)` is
    (10, 20, 40); `fresh_base(0x4002, 2)` is (15, 0, 0).
  - `slots_are_handed_out_in_table_order`: on F 1 the fresh slots, in table order of the visible
    faces, are 2, 4, 6, …; no slot above 30 is ever handed out over F 1..=2153; a face is fresh
    on F only if it was hidden on F − 1.
  - `the_timeline_follows_the_ports_ticks`: `at(500.0)` is `Black`; `at(709.0)` is `Wipe` with
    `wipe.0 == 0.0`; `at(755.0)` (Classic) has `wipe.0 == 260.0`; `at(756.0)` is `Plate` with
    `band == (130.0, 130.0)`; `at(1000.0)` is `Plate` with `band == (153.0, 200.0)`;
    `at(1202.0)` is `Main` with no first-solid vertex at `row >= 0`, and `at(1203.0)` has one;
    `at(1961.0).solids[1]` is `None` and `at(1962.0).solids[1]` is `Some`; `at(3290.0).solids[0]`
    is `None`; `at(5000.0) == at(3312.999)` in both styles.
  - `the_erase_runs_two_rows_a_frame`: Classic `erase_row` is 0 before tick 1924 (F 765), 152
    at tick 1924, 198 at tick 1947, and `f64::INFINITY` from tick 1948 on (it then clears to the
    output's bottom, ruling G1).
  - `smooth_interpolates_the_wipe_band_and_fades` (exact values, tolerance 1e-9):
    - Smooth `at(730.5).wipe` is `(57.5, 27.644230769230…, 20.15625)` (bodies 22 and 23 have
      `zy` 55 and 60; `zy2 = 125·zy/260`; `grey = 30·21.5/32`); Classic `at(730.5).wipe` is
      `(55.0, 26.0, 19.0)` (body 22: `⌊30·21/32⌋`);
    - Smooth `at(800.5).band` is `(148.640625, 185.921875)` (bodies 45 and 46 have `yy` 606 and
      587);
    - Smooth `at(1159.0 + 733.0).pal[1]` is `(6.5, 4.5, 6.5)` (b = 32/64 of (13, 9, 13));
      Smooth `at(1159.0 + 2102.0)` has `pal[7] == (30.0, 0.0, 0.0)` and `group_fade == 0.5`;
      Classic at the same tick has `group_fade == 1.0`.
  - `wipe_edges_are_anchored_to_the_output`: at 320×240 (4:3), `wipe_edges(260.0, 125.0)` is
    `(261.0, 274.0)` and `wipe_edges(0.0, 0.0)` is `(0.0, 400.0)`; at 180×320 the output spans
    rows −274.074…–674.074…, and `wipe_edges(130.0, 62.5)` is `(−6.537037…, 474.037037…)`
    (tolerance 1e-6).
- [ ] **Step 2:** Run `cargo test -p glenz`. Expected: FAIL.
- [ ] **Step 3: Implement.** Copy the asset and update PROVENANCE.md.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "glenz: the plate, palettes, slot replay and the timeline".

### Task 4: the coverage and composite shaders

**Files:**
- Create: `effects/glenz/src/{pass.rs,glenz.wgsl}`
- Test: `effects/glenz/tests/glenz_golden.rs`, plus `tests/golden/glenz-*.png` (blessed)

**Interfaces:**
- Consumes: `GlenzState`, `model::{TRIANGLES, WORDS1, WORDS2}`, `plate::FC_UH`,
  `Framing::fit_inside`, `Target`, `Gpu`, `golden::check`.
- Produces: `pass::GlenzPass`, with:
  - `fn new(gpu: &Gpu) -> GlenzPass` (uploads FC.UH's indices as an `R8Uint` 320×200 texture);
  - `fn draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, state: &GlenzState, frame: &Framing, style: Style)`;
  - `pub fn view_transform(frame: &Framing) -> [f32; 4]`: scale and offset from reference units
    (x, 1.2·row) to NDC, through `fit_inside(320.0, 240.0)`, centred.

What the shader does (spec §4.6):
- The coverage texture is `Rgba16Float`, at the target's size, with 4 samples for Smooth and 1
  for Classic, owned by `GlenzPass` and recreated only when size or sample count changes.
- Coverage: 144 vertices (projected on the CPU, through `view_transform`) with a flat
  `(solid, face)`; no culling, `FrontFace::Cw` (a front face, `cross ≥ 0` in y-down rows, is clockwise in NDC), additive blending (`One`, `One`); the outputs
  per the spec's R/G/B/A table, chosen with `@builtin(front_facing)`. Skipped (cleared to 0) when
  no solid is on.
- Composite: two fragment entry points, `fs_composite_ms` (`texture_multisampled_2d`, the
  standard 4× sample offsets (−2,−6), (6,−2), (−6,2), (2,6) / 16) and `fs_composite_1`.
  - Per sample: background index from the phase:
    - the wipe: 0 in the field, black in the bands, edge-anchored (spec §4.1);
    - the plate: Classic reads FC.UH at the original's integer row mapping; Smooth calls the
      WGSL port of `procedural_index`; rows with `150 ≤ row < erase_row` give 0 (with
      `erase_row` infinite, everything from row 150 down to the output's bottom).
  - Then `j`, the face, the 6-bit colour (times `group_fade` for a face), `/63`, the sRGB decode,
    and the average. The decode is srr-gpu's shared snippet: the module source is assembled with
    `srr_gpu::srgb::with_wgsl(include_str!("glenz.wgsl"))`, and CPU-side expectations use
    `srr_gpu::srgb::decode`.
  - In the wipe, the field's colour is `(grey, grey, grey)` and the bands are black.
- Uniforms: one block, written with `queue.write_buffer` per draw.

- [ ] **Step 1: Write the failing golden tests.** Render through `GlenzPass` (a `Timeline` built
  once) at ticks 740, 850, 1300, 2000 and 2700, at 320×180 and 180×320, in both styles: 20
  images, each through `golden::check("glenz-{tick}-{style}-{w}x{h}", ...)`. Golden-free
  assertions:
  - `the_erase_reaches_the_bottom_in_portrait`: at tick 1960, 180×320, both styles, every pixel
    below reference row 210 is black (no front-edge strip survives, ruling G1);
  - `frames_are_black_before_the_wipe_and_after_the_fade`: ticks 500 and 3300, both styles and
    shapes, every pixel black;
  - `the_plate_shows_under_the_solid`: at tick 1300, 320×180, the bottom fifth of the image has
    more than 30% non-black pixels and the top fifth has none (sky);
  - `a_front_triangle_is_counted_as_front`: a single first-solid triangle whose original `cross`
    is positive renders its face's group colour, and the same triangle reversed renders the
    back-face tint (decides the `FrontFace` setting);
  - `the_coverage_texture_follows_the_target`: drawing at 320×180 then 180×320 then 320×180
    recreates it twice and the third frame equals the first.
- [ ] **Step 2:** Run `cargo test -p glenz --test glenz_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `GlenzPass` and `glenz.wgsl`. Run once with `SRR_BLESS=1` and **look
  at every blessed PNG** (Read the image files):
  - 740: a grey field between two black bands;
  - 850: the purple checkered plate in a low band;
  - 1300: a blue-and-white faceted solid on the plate, with the checks visible through it;
  - 2000: the solid over black, the red solid small inside it;
  - 2700: the large red solid with the first visible through it;
  - portrait shows the same scene with space above and below.
  Compare each by eye with the port's frame at the same tick:
  `secondreality --part glenz --headless --no-audio --dump-frames 740,850,1300,2000,2700 --dump-dir <scratch>`
  (the dump is `.rgb`, 320 wide; 740 and any tick in 709–756 come out 320×400, the rest
  320×200; convert them to PNG to look at them). Pose, colours and
  translucency should correspond. Only then commit them.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "glenz: coverage and palette-model composite, smooth and classic".

### Task 5: the `Glenz` effect and the registry entry

**Files:**
- Create: `effects/glenz/src/effect.rs`
- Modify: `effects/glenz/src/lib.rs`, `bins/remastered/Cargo.toml` (add `glenz.workspace = true`), `bins/remastered/src/registry.rs`
- Test: `effects/glenz/tests/effect.rs`; the unit test in `registry.rs`

**Interfaces:**
- Produces:
  - `glenz::Glenz`, with `fn new(style: Style) -> Glenz` and `impl Effect<Gpu>`:
    `duration() = Time::from_ticks(3313.0)`, `name() = "glenz"`. `prepare` builds the
    `Timeline` and the `GlenzPass` (once). `render` records and submits its own encoder, as
    `Plzpart` does, and works with a target of any sample count (it draws into `view`).
  - A second `EffectEntry` in `registry::EFFECTS`: `name: "glenz"`, `title: "GLENZ - glass polyhedra"`,
    `music: srr_music::GLENZ_START`, `make: |style| Box::new(glenz::Glenz::new(style))`.
    The music module is MUSIC1, which `assets::module` already serves.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_glenz_and_lasts_3313_ticks`;
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, tick 3000 rendered
    first on a fresh `Glenz`, and tick 3000 rendered after ticks 0, 1000 and 2000 on another,
    give equal pixels; the same in 180×320;
  - `after_the_end_the_last_frame_holds`: ticks 3312.9, 3313 and 4000 give equal frames;
  - `the_effect_draws_the_pass_goldens`: tick 1300 through `Effect::render` in both styles at
    320×180 matches `glenz-1300-{style}-320x180`;
  - in `registry.rs`: `find("glenz")` gives the entry with `music.order == 0`; the
    unknown-part test now uses `"techno"` as its unknown name.
- [ ] **Step 2:** Run `cargo test -p glenz --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then, by hand:
  - `cargo run --release -p remastered -- --part glenz`, and again with `--aspect 9:16` and
    `--style classic`: on WSLg a window should play the part with its music;
  - `SRR_EXPORT_LIMIT=5 cargo run --release -p remastered -- --part glenz --export out/glenz.mp4 --size 3840x2160 --fps 120`
    and a 2160x3840 one, then extract and read one frame of each with ffmpeg.
  - The music gate (the wipe at 10.1 s), the first landing (18.7 s) and the end (47.27 s)
    should be heard on their cues. Smoothness at 120 Hz is checked by the user on a native
    desktop; note that in the report.
- [ ] **Step 5: Commit:** "glenz: the Glenz effect and its registry entry".
