# Remastered TUNNELI Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add TUNNELI, the dot tunnel, to the player. It plays live and exports, at any shape and
refresh rate, in the `smooth` and `classic` styles, over the music the demo plays under it.

**Architecture:**
- A new effect crate, `effects/tunneli`, in the PLZPART pattern:
  - CPU modules: the generated tables, the chain of records and its camera, the rings at a
    continuous time, and the dots (plus a CPU raster for tests);
  - one WGSL module that draws the dots as instanced quads.
- `srr-music` gains `Start::skip` and `TUNNELI_START`.
- `bins/remastered` gains a registry entry.

The effect is a pure function of `Time` and `Framing`. The dots are rebuilt from `t` each frame,
and nothing accumulates between frames.

**Tech Stack:** unchanged from the foundation: Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
and `sr-audio`/`sr-engine` at tag `v2026-10-31.0`. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-tunneli-design.md`, drafted in
`.superpowers/drafts/`. §3 holds every tick and the music anchors; §4 holds every formula. Read
it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`,
`bins/secondreality/src/parts/tunneli.rs` (`draw`, `sync`, `dac_writes`, `second_ramp`,
`ring_colour`). The generators are in `upstream/SecondReality/TUNNELI/BALLGEN2.PAS` and
`SINGEN.PAS`. The port is MIT-licensed and by the same author, so CPU code and unit tests may be
adapted from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary, or from a Python model of `draw`/`sync` that matches
its dumped frames byte for byte.

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, on branch `main`, remote
  `origin` (private). Push, merge and tag only with the user's explicit go-ahead.
- **Git dependencies:** `{ git = "https://github.com/waffleking32/SecondRealityRust", tag = "v2026-10-31.0" }`
  for `sr-audio`, `sr-assets` and `sr-engine`. Use HTTPS, so CI needs no SSH key.
- **Versions:** pin every direct dependency with `=x.y.z` in `[workspace.dependencies]`, and
  commit `Cargo.lock`.
- **Music:** `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz,
  stereo, never altered. The skip discards samples before the effect; it changes none.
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
- **Order with GLENZ:** this plan does not depend on GLENZ. If `GLENZ_START` exists when Task 1
  runs, give it `skip: 0` too.

## Review Focus

1. **Record and depth indexing.** Ring x at whole tick n is record `n − 100 + x`, and the camera
   is record `n − 95`. The test values at ticks 300 and 700 pin this; an off-by-one shows as a
   wrong offset. Task 2.
2. **Rounding.** The tables round half to even (`round_ties_even`); the per-frame dot snap and
   the depth level k round half up (`floor(v + 0.5)`). Do not mix them up. Tasks 2 and 3.
3. **Draw order and blending.** The instances are written far to near, and the blend is premultiplied
   "over". A near dot must cover a far one, as the port's painter's order does. Task 3.
4. **Portrait rotation.** A 90° clockwise rotation, not a transpose: reference x goes down the
   screen, and reference y goes right to left, so bends keep their handedness. The classic cell
   (1 × 1.2 units) rotates with it. The smooth dot's AA width uses one output pixel in reference units in
   both orientations. Task 3.
5. **Colour order.** Grey is a 6-bit display value: divide by 63, then `srgb_decode`, then (in
   smooth) scale by coverage and fade. Task 3.
6. **The skip.** Samples are drained and dropped after every skipped poll (memory stays bounded),
   and `polls` excludes them. Task 1.

---

### Task 1: `Start::skip`, `TUNNELI_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- `Start` gains `pub skip: u32`, placed after `order`. Its doc: polls run right after
  `play_song`, with their samples discarded and not counted in `polls`.
- `Music::new` does `play_song(order)`. It then runs `skip` times
  `player.poll(); drain-and-drop`, which calls `take_samples` into a scratch buffer until nothing
  is pending; this does not touch `polls`. It then runs the `pre_roll` counted polls as now.
- `PLZPART_START` gets `skip: 0`, and so does `GLENZ_START` if it exists. No other behaviour
  changes.
- Produces `pub const TUNNELI_START: Start = Start { song: "MUSIC1", order: 0, skip: 3313, pre_roll: 0, tick_offset: <found> }`,
  re-exported from `srr_music`. Its comment states three things:
  - the demo's block-2 music: TUNNELI's tick 0 is GLENZ's tick 3313 (spec §3.1);
  - the port's `music_for_part("tunneli")` (order 0) is not used, because that order is
    unmeasured and TUNNELI reads no cue;
  - `tick_offset` was found by search.

- [ ] **Step 1: Write the failing tests:**

```rust
// Block 2 (`secondreality --block 2 --headless --positions`, measured 2026-11-02): TUNNELI's
// tick k is index 3721 + k. The --part glenz CSV agrees at 3313 + k. "first" entries begin a row.
const TUNNELI_ANCHORS: [(i64, (u8, u8)); 8] = [
    (0, (13, 49)), (2, (13, 49)), (3, (13, 50)), (59, (13, 63)),
    (60, (15, 0)), (1057, (18, 54)), (1058, (18, 55)), (1060, (18, 55)),
];
#[test] fn tunneli_effect_ticks_publish_the_demos_positions() {
    let mut m = Music::new(MUSIC1, &TUNNELI_START).unwrap();
    for (tick, pos) in TUNNELI_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_skip_is_silent_and_uncounted() {
    let mut m = Music::new(MUSIC1, &TUNNELI_START).unwrap();
    assert_eq!(m.polls(), 0);
    let mut out = Vec::new();
    m.drain(&mut out);
    assert!(out.is_empty(), "skipped samples leaked: {}", out.len());
}
// One enhanced poll yields about 1,370 i16, so compare three whole polls' drains, exactly.
#[test] fn the_skipped_music_is_glenz_continued() {
    let mut a = Music::new(MUSIC1, &TUNNELI_START).unwrap();
    let mut sa = Vec::new();
    for _ in 0..3 { a.poll(); a.drain(&mut sa); }
    let fresh = Start { skip: 0, ..TUNNELI_START };
    let mut b = Music::new(MUSIC1, &fresh).unwrap();
    let mut dropped = Vec::new();
    for _ in 0..3313 { b.poll(); dropped.clear(); b.drain(&mut dropped); }
    let mut sb = Vec::new();
    for _ in 0..3 { b.poll(); b.drain(&mut sb); } // polls 3,314..=3,316
    assert!(sa.len() > 4000, "three polls drained {}", sa.len());
    assert_eq!(sa, sb);
}
```

- [ ] **Step 2:** Run `cargo test -p srr-music tunneli`. Expected: fails to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try every value from 0 to 20, and take the
  one for which every anchor matches. Expect 1, the same as GLENZ's offset. If no value fits, or
  more than one does, stop and report. Do not loosen the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. The existing PLZPART tests must
  pass unchanged. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: Start::skip, and TUNNELI's start in GLENZ's music".

### Task 2: `effects/tunneli`, the tables, the chain and the rings

**Files:**
- Create the assets: `assets/TUNNELI/TUNNEL.DAT` and `assets/TUNNELI/SINIT.DAT`, copied byte for
  byte from the port's `assets/TUNNELI/`. Add their rows to `assets/PROVENANCE.md`:
  - `TUNNEL.DAT`: `7ae9ab3ca755a60709451e4e1d8e11944ad49df022e3bc30f3772acb0e698e33`;
  - `SINIT.DAT`: `282ac11e5943b4d0a775f95e67830a244f5872ae92b859278ddd2ed9cd4e31a3`.

  They are used only by tests (`include_bytes!` under `#[cfg(test)]`).
- Create: `effects/tunneli/Cargo.toml` (srr-core, srr-gpu, wgpu, bytemuck) and
  `effects/tunneli/src/{lib.rs,tables.rs,chain.rs,rings.rs}`.
- Modify: the root `Cargo.toml` (add `tunneli = { path = "effects/tunneli" }` to
  `[workspace.dependencies]`).
- Test: unit tests in each module.

**Interfaces:**
- `tables`:
  - `pub fn sinit() -> [i16; 4097]`, `pub fn cosit() -> [i16; 2048]`, and
    `pub fn pcalc() -> Vec<[[i16; 2]; 64]>` (138 rows), from the generators in spec §4.1. They
    round with `f64::round_ties_even`, compute in `f64`, and store wrapping as words, read as
    `i16`;
  - `pub fn sade(d: f64) -> i32`, which is `⌊16384 / (7d + 95)⌋`;
  - `pub fn tables() -> &'static Tables`, which builds `sinit`, `cosit` and `pcalc` once (a
    `OnceLock`).
- `chain` (port `tunneli.rs` `sync`):
  - `pub fn head(j: i64) -> [i32; 2]`: (0, 0) for j < 0. Otherwise the spec §4.2 formulas, in
    `u16` wrapping arithmetic read back as `i16`;
  - `pub enum Ramp { Bright, Dim }` and `pub fn ramp(j: i64) -> Option<Ramp>`: `None` for j < 0
    or j ≥ 958;
  - `pub fn camera(s: f64, style: Style) -> [f64; 2]`, the chain point `s − 95`. Classic is
    linear between whole records. Smooth is uniform Catmull–Rom through `head` at
    ⌊s − 95⌋ − 1 ..= ⌊s − 95⌋ + 2.
- `rings`:
  - `pub const DURATION_TICKS: f64 = 1061.0`;
  - `pub struct Ring { pub record: i64, pub depth: f64, pub offset: [f64; 2], pub ramp: Ramp, pub grey: f64 }`,
    with `offset = head(record) − camera(s)` in original pixels/rows. `grey` is a 6-bit display
    value; in smooth it includes the spec §4.3 fades;
  - `pub fn rings_at(s: f64, style: Style) -> Vec<Ring>`: far to near, the records with a ramp
    and inside the style's depth window. Classic draws `5.85 ≤ d ≤ 80`; smooth draws
    `5 ≤ d < 81`. Smooth's `grey` includes the two fades of spec §4.3. Classic's is the
    integer ramp value at `k = ⌊d/1.3 + 0.5⌋`. `s` is clamped to `[0, 1060]`.

- [ ] **Step 1: Write the failing tests:**
  - `the_tables_are_the_shipped_files`:
    - `sinit()` equals `SINIT.DAT`'s words 0..4097, and `cosit()` its words 4097..6145;
    - `pcalc()` flattened equals `TUNNEL.DAT`'s 17,664 words;
    - `pcalc()[15][16] == [202, 100]`, the z = 25 tie: round-half-away would give 203. Also
      `pcalc()[25][0] == [160, 135]`, `pcalc()[25][16] == [220, 100]` and
      `pcalc()[133][16] == [403, 100]`;
    - `sade(4.0) == 133`, `sade(5.0) == 126` and `sade(80.0) == 25`.
  - `the_head_follows_the_ports_sync`:
    - `head(j) == [0, 0]` for j in −5..=14;
    - `head(15) == [-1, 0]`, `head(100) == [-6, 1]`, `head(205) == [-8, -9]`,
      `head(500) == [27, -43]`, `head(605) == [-22, -4]`, `head(1000) == [69, -94]` and
      `head(1060) == [-35, 6]`;
    - over 0..=1060, x lies in −73..=70 and y in −94..=87.
  - `records_alternate_eight_bright_eight_dim`: `ramp` of −1, 0, 6, 7, 14, 15, 957 and 958 is
    `None`, Bright, Bright, Dim, Dim, Bright, Dim and `None`.
  - `the_camera_is_exact_at_whole_ticks`: for both styles, `camera(300.0, _) == [-8.0, -9.0]`,
    which is head(205). Classic `camera(300.5)` is the midpoint of head(205) and head(206).
  - `whole_tick_rings_are_the_ports` (Classic):
    - at s = 300.0, `rings_at` has 75 rings with records 206..=280, the farthest first;
    - records 280, 240 and 210 have depth 80, 40 and 10, offsets (−11, 7), (23, −13) and
      (5, −4), and greys 1 (Dim, k = 62), 33 (Bright, k = 31) and 56 (Bright, k = 8);
    - at s = 700.0, records 680, 640 and 610 have offsets (31, 56), (22, 44) and (−12, 4).
  - `the_classic_greys_are_the_ramps`: depth 80 gives 2 and 1, depth 40 gives 33 and 19, and
    depth 6 gives 59 and 35 (Bright and Dim; the Dim ramp is `(64 − k)·3 div 5`).
  - `the_tunnel_forms_and_empties_on_the_ports_ticks`: Classic `rings_at` is empty at 19.0, has
    one ring (record 0, depth 80) at 20.0, and has 75 rings at 97.0. The farthest record at 978.0
    has depth 79. It has a ring at 1051.0 (record 957, depth 6) and is empty at 1052.0 (the port's first black
    frame). Smooth is empty at 18.9
    and at 1060.0.
  - `rings_never_exceed_76`: over s from 0 to 1060 in steps of 0.25, in both styles, there are
    at most 76 rings.
- [ ] **Step 2:** Run `cargo test -p tunneli`. Expected: fails to compile.
- [ ] **Step 3: Implement.** Copy the assets and update PROVENANCE.md.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "tunneli: generated tables, the record chain and rings at continuous time".

### Task 3: the dots and the dot pass

**Files:**
- Create: `effects/tunneli/src/{dots.rs,pass.rs,tunneli.wgsl}`
- Test: unit tests in `dots.rs`; `effects/tunneli/tests/tunneli_golden.rs` with
  `tests/golden/tunneli-*.png` (blessed)

**Interfaces:**
- `dots`:
  - `#[repr(C)] #[derive(Clone, Copy, Pod, Zeroable)] pub struct Dot { pub x: f32, pub y: f32, pub size: f32, pub grey: f32 }`.
    `(x, y)` is the dot's centre in reference units (x, 1.2·row); `size` is smooth's diameter
    (classic ignores it); `grey` is 6-bit;
  - `pub const MAX_DOTS: usize = 76 * 64`;
  - `pub fn dots(rings: &[Ring], s: f64, style: Style) -> Vec<Dot>`: ring order, then a = 0..63.
    - Classic: `pcalc[sade(d)][a] + offset`, snapped with `floor(v + 0.5)` to (X, Y), at centre
      `(X + 0.5, 1.2·(Y + 0.5))`.
    - Smooth: `160 + 1.7·z·sin(aπ/32) + offset.x`, `100 + z·cos(aπ/32) + offset.y`, with
      `z = 16384/(7d + 95) + 10`, at centre `(x + 0.5, 1.2·(row + 0.5))`, and
      `size = 1.2·√(z / z(80))`;
  - `pub fn classic_raster(s: f64) -> Vec<u8>`: 320×200 greys (0 is unlit), painting classic
    dots in order and keeping those with 0 ≤ X < 320 and 0 ≤ Y < 200. Used by tests.
- `pass`:
  - `pub struct ViewTransform { pub scale: [f32; 2], pub offset: [f32; 2], pub rotate: bool, pub units_per_px: f32 }`
    and `pub fn view_transform(frame: &Framing) -> ViewTransform` (spec §4.4):
    - landscape uses `fit_inside(320, 240)`;
    - portrait uses `fit_inside(240, 320)` in screen axes, rotated 90° clockwise:
      `ndc_x = −(y − 120)·2/ew`, `ndc_y = −(x − 160)·2/eh`;
    - both are centred on (160, 120);
  - `pub struct TunneliPass` with `fn new(gpu: &Gpu) -> TunneliPass`, which builds the pipeline,
    the uniform buffer and an instance buffer of `MAX_DOTS` once;
  - `fn draw(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, dots: &[Dot], frame: &Framing, style: Style)`.
    It clears `target.view` to black and draws `6 × dots.len()` vertices instanced
    (single-sample, into `view`). It writes the uniforms and instances with
    `queue.write_buffer`.

What the shader does (spec §4.5):
- **Vertex stage:** the quad around the dot.
  - Classic: half-extent (0.5, 0.6) units, each at least half an output pixel.
  - Smooth: radius `max(size/2, 0.7 px)` plus one pixel of margin.
  - The quad goes through the transform, rotated a quarter turn in portrait.
- **Fragment, classic:** `srgb_decode(vec3(grey/63))`, alpha 1.
- **Fragment, smooth:** `cov = clamp((R − dist)/px + 0.5, 0, 1)`, times `(size/2 / 0.7px)²` when
  the radius was raised. The output is `srgb_decode(grey/63)·cov`, alpha `cov`.
- **Blend:** `One`, `OneMinusSrcAlpha`, the same pipeline for both styles (a style uniform).

- [ ] **Step 1: Write the failing tests:**
  - `classic_dots_land_on_the_ports_pixels`: at s = 300.0, dot 0 of records 280, 240 and 210
    is at pixel (149, 142), (183, 140) and (165, 205). At 700.0, dot 0 of records 680, 640 and
    610 is at (191, 191), (182, 197) and (148, 213). Pixel (X, Y) has centre
    `(X + 0.5, 1.2·(Y + 0.5))`.
  - `the_classic_raster_lights_the_ports_pixel_counts`: `classic_raster(t)` lights 0, 64, 256,
    1,417, 3,924, 3,814, 2,768, 345, 6 and 0 pixels at t = 19, 20, 30, 60, 300, 700, 1000,
    1040, 1051 and 1052. In a comment: the port's frames light 1,406, 3,690, 3,518 and 2,678 at
    60, 300, 700 and 1000, a subset with identical greys; the rest are the erase holes (spec
    §4.6).
  - `smooth_is_within_rounding_of_classic`: at s = 300.0 and 700.0, every smooth dot is within
    2.5 units in x and 1.5·1.2 units in y of the classic dot with the same (record, a).
  - `smooth_motion_is_continuous`: for s from 20.0 to 1050.0 in steps of 7.3, each dot of a
    record present at both s and s + 0.01 moves less than 0.5 units.
  - `the_dot_count_is_bounded`: `dots(...).len() <= MAX_DOTS` across s in both styles.
  - `view_transform_centres_and_rotates`:
    - (160, 120) maps to NDC (0, 0) at 320×180 and at 180×320;
    - at 320×180, x 0 and 320 map to ∓0.75;
    - at 180×320, `rotate` is set; reference x 0 maps to NDC y +0.75 (top) and x 320 to −0.75;
      reference y 0 maps to NDC x +1.0 (right edge) and y 240 to −1.0. Reference x increasing
      moves down the screen, and y increasing moves left (handedness kept).
- [ ] **Step 2: Write the failing GPU tests** in `tests/tunneli_golden.rs`. Render through
  `TunneliPass` with `render_to_rgba_samples(gpu, w, h, SAMPLES, …)`, at ticks 60, 300, 700 and
  1000, at 320×180 and 180×320, in both styles: 16 images, each checked with
  `golden::check("tunneli-{tick}-{style}-{w}x{h}", …)`. Add golden-free assertions:
  - `the_frame_is_black_before_and_after`: ticks 10, 1055 and 1100, both styles and both shapes,
    every pixel black;
  - `classic_at_4_3_is_the_ports_grid`: classic at 1600×1200, tick 300. Each original cell is
    exactly 5 × 6 output pixels. For every (X, Y) in 320×200, the pixel at (5X + 2, 6Y + 3) is
    non-black exactly where `classic_raster(300.0)` is non-zero. Its red channel is within 1 of
    `round(255 · encode(decode(grey/63)))`, which is `round(255 · grey/63)`;
  - `a_classic_cell_is_at_least_one_pixel`: through `TunneliPass` at 160×90 (0.375 output
    pixels per unit), a single classic `Dot` of grey 63, centred at (160.5 + δ, 120.6 + δ) for
    δ in {0, 0.13, 0.29, 0.41}, lights at least one pixel each time.
- [ ] **Step 3: Implement.** Run once with `SRR_BLESS=1`, then **look at every blessed PNG**
  (read the image files):
  - 60: a single dotted elliptical band (the far rings) around a black centre;
  - 300: the full tunnel, bending right and up through its middle, its far mouth a little left
    of and below centre (the far ring's offset is (−11, +7); its dot 0 is at (149, 142));
  - 700: the bent tunnel, its mouth low and right;
  - 1000: the far end already empty, the remaining rings up and left (ring 50 at offset
    (−88, −38)).

  Portrait shows the same tunnel rotated a quarter turn clockwise, with its long axis vertical. Compare each image by
  eye with the port's frame at the same tick:
  `secondreality --part tunneli --headless --no-audio --dump-frames 60,300,700,1000 --dump-dir <scratch>`.
  The dump is `.rgb`, 320×200; convert it with
  `ffmpeg -f rawvideo -pix_fmt rgb24 -s 320x200 -i f.rgb f.png`. The mouth's position, the bands
  and the fog should correspond. Only then commit the PNGs.
- [ ] **Step 4:** Run the tests without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "tunneli: dots and the instanced dot pass, smooth and classic".

### Task 4: the `Tunneli` effect and the registry entry

**Files:**
- Create: `effects/tunneli/src/effect.rs`
- Modify:
  - `effects/tunneli/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (add `tunneli.workspace = true`);
  - `bins/remastered/src/registry.rs`.
- Test: `effects/tunneli/tests/effect.rs`; the unit test in `registry.rs`

**Interfaces:**
- `tunneli::Tunneli`, with `fn new(style: Style) -> Tunneli` and `impl Effect<Gpu>`:
  - `duration()` is `Time::from_ticks(1061.0)` and `name()` is `"tunneli"`;
  - `prepare` builds the `TunneliPass` once;
  - `render` computes `rings_at(min(t.ticks(), 1060.0))`, then `dots`, then `draw`. It records
    and submits its own encoder, as `Plzpart` does, and works with a target of any sample count,
    because it draws into `view`.
- A new `EffectEntry`, appended to `registry::EFFECTS`:
  `name: "tunneli"`, `title: "TUNNELI - dot tunnel"`, `music: srr_music::TUNNELI_START`,
  `make: |style| Box::new(tunneli::Tunneli::new(style))`. The module is MUSIC1, which
  `assets::module` already serves.
- **The unknown-name test.** `an_unknown_part_lists_the_names` uses `"glenz"` today, and GLENZ's
  plan moves it to `"techno"`. If it uses `"tunneli"` anywhere (it does not today), change that
  to `"techno"`. Grep `bins/` for `"tunneli"` in tests before you finish.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_tunneli_and_lasts_1061_ticks`.
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, render tick
    700.5 on a fresh `Tunneli`. On another `Tunneli`, render ticks 0, 300 and 1000 first, then
    700.5. The pixels must be equal. Do the same at 180×320.
  - `after_the_end_the_last_frame_holds`: ticks 1060.9, 1061 and 2000 give equal (black)
    frames.
  - `the_effect_draws_the_pass_goldens`: tick 300 rendered through `Effect::render`, in both
    styles at 320×180, matches `tunneli-300-{style}-320x180`.
  - In `registry.rs`: `find("tunneli")` gives the entry, with `music.order == 0` and
    `music.skip == 3313`.
- [ ] **Step 2:** Run `cargo test -p tunneli --test effect` and `cargo test -p remastered registry`.
  Expected: fail.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then check by hand:
  - Run `cargo run --release -p remastered -- --part tunneli`, then again with `--aspect 9:16`
    and with `--style classic`. On WSLg a window should play the tunnel with the music from
    GLENZ's end (13:49).
  - Run
    `SRR_EXPORT_LIMIT=5 cargo run --release -p remastered -- --part tunneli --export out/tunneli.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 export. Extract one frame of each with ffmpeg and read it.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 5: Commit:** "tunneli: the Tunneli effect and its registry entry".
