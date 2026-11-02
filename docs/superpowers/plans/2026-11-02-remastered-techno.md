# Remastered TECHNO Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add TECHNO to the player, live and exported, at any shape and refresh rate, in `smooth`
and `classic` styles, on the original's music cues. TECHNO is the interference rings, the white
wipes, the layered rotating bars and the troll picture.

**Architecture:** A new effect crate, `effects/techno`, in the PLZPART/GLENZ pattern:
- CPU data modules:
  - the analytic ring formulas and their lookup texture;
  - the closed forms of the two ring passes;
  - one-time replays of the bars' integer motion, page schedule, doit3 scroll and the troll's pan
    and ripple;
  - the palettes;
  - a `Timeline` that turns a tick into a `TechnoState`.
- One WGSL module with a single full-screen pass that branches per phase.
- `srr-music` gains `TECHNO_START`, and `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`. Every replay runs once, in
`Timeline::new`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`). No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-techno-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick and §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/techno/`: `mod.rs`, `interference.rs`, `bars.rs`, `boxes.rs`,
  `tables.rs`, `troll.rs`;
- `parts/sin1024.rs`.

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary (`--part techno --headless --no-audio --dump-frames …
--positions …`), or from Python models of the source's loops that match its dumped frames. The
ring indices match with 0 differing pixels, and the troll's shift at all 103 ticks.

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
- **Order with GLENZ and TUNNELI:** this plan depends on neither.
  - If `Start` has a `skip` field when Task 1 runs (TUNNELI landed), `TECHNO_START` gets
    `skip: 0`.
  - The registry test's unknown name is handled in Task 5.

## Review Focus

1. **Phase-after-tick semantics.** The port's transition list records the phase *after* a tick.
   So the draws start one tick later: first pass n = T − 2, second pass k = T − 259, doit1
   g = T − 1438, doit2 m = T − 1859, doit3 j = T − 2700. The exact-index tests at 600 and 1000
   pin the passes, and the schedule tests pin the bars. An off-by-one shows as a wrong stripe
   or palette shift. Tasks 2 and 3.
2. **Integer maths in classic.** These must match the source:
   - `>> 2` and `>> 3` on the sine are arithmetic shifts (floor);
   - `power0` and the C divisions in the corners, the ripple and doit3's `/4` truncate toward
     zero;
   - row indices into `SIN1024` wrap with `rem_euclid(1024)`, since recomposed rows can be
     negative.

   Tasks 2 and 3.
3. **No f32 `pow` in classic.** The phase `⌊(d²)^0.7/16⌋` has values within 1.2e−4 of an
   integer. Classic reads the f64-built lookup texture, and the 1600×1200 cell test proves it.
   Task 4.
4. **Hard cuts.** Never interpolate across a phase boundary: 258→259, 1246→1247, 1249→1250,
   1436–1438, 1857–1859, 2698–2700, doit3 j < 2's centre, 3395→3396, 3497→3498, 3547→3548.
   Task 3.
5. **Colour order.** Fades, flashes, pulses and the troll's `+f` are formed in 6-bit display
   units (clamped at 63). Only then are they divided by 63 and decoded from sRGB. Smooth
   interpolates before the decode. Tasks 2–4.
6. **Seeking and export determinism.** `Timeline::at` must not depend on earlier calls. Rendering
   tick 3000 cold equals rendering it after ticks 0..3000. Task 5.

---

### Task 1: `TECHNO_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces `pub const TECHNO_START: Start = Start { song: "MUSIC1", order: 18, pre_roll: 255, tick_offset: <found> }`,
  re-exported from `srr_music`. Add `skip: 0` if the field exists.
- Its comment states:
  - order 18 is the port's `music_for_part("techno")`;
  - the pre-roll is the port's 253 entry polls plus its two `extra_polls` on ticks 1 and 2,
    folded together;
  - `tick_offset` was found by search against the port's per-tick CSV (spec §3.2);
  - no `skip`, because block 2's music is this music shifted by 20 ticks (spec §3.1).

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part techno --headless --positions` run (measured 2026-11-02): the published
// position at these effect ticks. Each pair is the last tick of a row, then the first of the next.
const TECHNO_ANCHORS: [(i64, (u8, u8)); 14] = [
    (4, (18, 61)), (5, (18, 62)), (12, (18, 63)), (13, (20, 0)),
    (1294, (24, 60)), (1295, (24, 61)), (1302, (24, 62)), (1303, (24, 63)),
    (1463, (28, 6)), (1464, (28, 7)), (3444, (35, 48)), (3445, (35, 49)),
    (3965, (37, 49)), (3966, (37, 50)),
];
#[test] fn techno_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC1, &TECHNO_START).unwrap();
    for (tick, pos) in TECHNO_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_techno_gates_read_musplus() {
    let mut m = Music::new(MUSIC1, &TECHNO_START).unwrap();
    while m.effect_tick() < 1294 { m.poll(); }
    assert_eq!(m.musplus(), -4);
    m.poll();
    assert_eq!(m.musplus(), -3); // tick 1295: KOE.C:275's wait ends
    while m.effect_tick() < 3548 { m.poll(); }
    while m.effect_tick() <= 3966 {
        let p = m.musplus();
        assert!(!(p > -6 && p < 16), "final wait would end early ({p}) at {}", m.effect_tick());
        m.poll();
    }
}
// The first ticks of rows with row & 7 == 7 between the second gate and the troll: the wipe
// beats and the bars' BEATS (spec §4.4, §4.5).
#[test] fn the_beats_are_the_rows_ending_in_seven() {
    let mut m = Music::new(MUSIC1, &TECHNO_START).unwrap();
    while m.effect_tick() < 1294 { m.poll(); }
    let mut last = m.position();
    let mut beats = Vec::new();
    while m.effect_tick() < 3395 {
        m.poll();
        let p = m.position();
        if p != last && p.1 & 7 == 7 { beats.push(m.effect_tick()); }
        last = p;
    }
    let mut want = vec![1303, 1335, 1367, 1400, 1432];
    want.extend([1464, 1497, 1529, 1561, 1594, 1626, 1658, 1691, 1723, 1755, 1788, 1820, 1852,
        1885, 1917, 1949, 1982, 2014, 2046, 2079, 2111, 2143, 2176, 2208, 2240, 2273, 2305, 2337,
        2370, 2402, 2434, 2467, 2499, 2531, 2564, 2596, 2629, 2661, 2693, 2726, 2758, 2790, 2823,
        2855, 2887, 2920, 2952, 2984, 3017, 3049, 3081, 3114, 3146, 3178, 3211, 3243, 3275, 3308,
        3340, 3372]);
    assert_eq!(beats, want);
}
```

- Also add `the_pre_roll_overflows_the_ring_as_the_port`: after `Music::new(MUSIC1, &TECHNO_START)`,
  draining gives exactly `Player::ring_capacity()` samples (19,660 enhanced). They equal the
  last 19,660 samples of a second order-18 player that is polled 255 times and drained after
  every poll. So the newest samples are kept and the oldest dropped. Then, after one more poll
  of each, both drain the same samples.
- [ ] **Step 2:** Run `cargo test -p srr-music techno`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try every value from 250 to 262, and take
  the one for which every anchor matches. Expect 256. If no value fits, stop and report. Do not
  loosen the test.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: TECHNO start, pinned to the port's per-tick rows".

### Task 2: `effects/techno`, the rings

**Files:**
- Create:
  - `assets/DDSTARS/PIC.EGA` and `assets/TECHNO/CIRCLE2.EGA`, copied byte for byte from the
    port's `assets/`. These are for the tests only;
  - their rows in `assets/PROVENANCE.md`:
    - PIC.EGA `c42cf0062e81fa195c516b80b195334cbb9a3c4cda63ae0f3e4c6730dfebe2b0`;
    - CIRCLE2.EGA `3920a4fe8556b550d8e353078ceb097af9c734b4e921df1abe276fc1a33a94d7`;
  - `effects/techno/Cargo.toml` (srr-core, srr-gpu, sr-assets, wgpu, bytemuck, anyhow);
  - `effects/techno/src/{lib.rs,sin1024.rs,rings.rs}`.
- Modify: the root `Cargo.toml` (`techno = { path = "effects/techno" }` in `[workspace.dependencies]`)
- Test: unit tests in `rings.rs`

**Interfaces:**
- Produces:
  - `sin1024::SIN1024: [i16; 1024]`, copied from the port's `parts/sin1024.rs`.
  - Ring formulas:
    - `rings::dist2(x: i64, y: i64) -> i64`: virtual pixel to d², with the mirror of spec §4.2
      (`dX = x ≤ 319 ? 320 − x : x − 319`, `dY` likewise with 199 and 200);
    - `rings::phase(d2: i64) -> u8`: `⌊(d2 as f64).powf(0.7) / 16⌋ mod 8`;
    - `rings::ring(d2: i64) -> u8`: `⌊isqrt(d2) / 12⌋ mod 2`;
    - `rings::LUT_SIDE: u32 = 512` and `rings::lut() -> Vec<u8>`: entry d2 (0..512²) is
      `phase | ring << 3`.
  - Pass parameters:
    - `rings::Pass { First, Second }`;
    - `rings::Params { pub pass: Pass, pub scrn: [f64; 2], pub over: [f64; 2], pub wobble: f64, pub power: f64, pub shift: f64, pub lo: [[f32; 3]; 8], pub hi: [[f32; 3]; 8] }`.
      `wobble` is the sine index `7(k+1)`. `shift` is n or k. `lo`/`hi` are the table entries'
      6-bit colours after fade and flash.
    - `rings::params(ticks: f64, style: Style) -> Params`, for ticks in [3, 1250), per spec
      §4.2:
      - Classic: whole ticks, `SIN1024` with `>>`, and the integer fade and flash;
      - Smooth: analytic sines and continuous n, k, sp, fade and flash;
      - the flash holds k at 987.
  - Classic CPU model:
    - `rings::power0(sp: i32, v: i32) -> i32`;
    - `rings::classic_index(ticks: i64, x: i64, y: i64) -> u8`: the full integer model. It is
      the oracle for the GPU cell test;
    - `rings::classic_colour(ticks: i64, x: i64, y: i64) -> [u8; 3]`: 6-bit.
  - Palettes: `rings::{PAL0, PAL1, PAL2}: [[u8; 3]; 8]` (spec §4.2).

- [ ] **Step 1: Write the failing tests:**
  - `pic_ega_is_the_r_to_the_1_4_rings`: for every quarter pixel (x 0–319, y 0–199), PIC.EGA's
    3-plane value is `phase(dist2(x, y))`. Plane p's byte is `y*120 + p*40 + x/8`, at bit
    `7 − x%8`. Expect 0 mismatches.
  - `circle2_is_the_twelve_pixel_rings`: CIRCLE2.EGA's bit (byte `y*40 + x/8`) is
    `ring(dist2(x, y))` everywhere.
  - `the_mirror_is_the_virtual_screen`: `dist2(639 − x, y) == dist2(x, y)` and
    `dist2(x, 399 − y) == dist2(x, y)`; `dist2(319, 199) == 2`.
  - `the_lut_is_the_formula`: `lut()[d2]` equals `phase(d2) | ring(d2) << 3` for every d2 below
    512².
  - `the_second_pass_parameters_are_the_ports`:
    - Classic `params(600.0)` has scrn (105, 67), over (145, 37) and power 0;
    - `params(1000.0)` has scrn (116, 53), over (223, 91) and power 15;
    - power is 0 at tick 624 and 1 at tick 625 (k 366), and 15 at 849 but 14 at 848.
  - `classic_indices_match_the_port`. At the points (0,0), (319,0), (0,199), (319,199),
    (160,100), (77,33), (250,150), (13,187), `classic_index` gives:
    - tick 100: 7, 7, 7, 7, 0, 3, 1, 3;
    - tick 600: 0, 10, 10, 13, 13, 11, 11, 6;
    - tick 1000: 15, 14, 8, 15, 5, 3, 5, 4.
  - `classic_colours_match_the_port`:
    - tick 600: index 0 → (40,35,40) and index 10 → (50,38,50);
    - tick 1000: index 15 → (20,15,20);
    - first pass, the blue entry: (0,30,40) at 130, (2,32,42) at 131, (62,63,63) at 161;
      (63,63,63) for every entry at 162;
    - black entries are (2,2,2) at 131;
    - flash at 1247: a black entry gives 7.
  - `classic_frames_hash_to_the_ports`: the 64,000 `classic_index` values of the 320×200
    frame (row-major, one byte each) have SHA-256
    `b375452d89a42bded688b165187db8a1a36bc611e135fa5684d0e4b8320a3613` at tick 600 and
    `06db4da17cad9a8e7cab913528e4f99326c7ed70abaa89876ced2525e3bcecee` at tick 1000, the
    port's `techno_000600.idx`/`techno_001000.idx` dumps. Add `sha2` as a dev-dependency,
    pinned.
  - `smooth_is_continuous_and_agrees_at_whole_ticks`: Smooth `params(1000.0).scrn` is within 1.0
    of Classic's. Smooth `params(700.5).power` is 91.5/16 (k 441.5).
- [ ] **Step 2:** Run `cargo test -p techno`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Copy the assets and update PROVENANCE.md.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "techno: the analytic ring pictures and the two interference passes".

### Task 3: the bars, the wipes, the troll and the `Timeline`

**Files:**
- Create:
  - `assets/TECHNO/TROLL.UP`, copied byte for byte from the port. Add its PROVENANCE row,
    `6a9fe2c5ec513b9dd33912ad7fd7ec6606be0ffce0a0c97332731074bc07032e`;
  - `effects/techno/src/{bars.rs,wipe.rs,troll.rs,timeline.rs}`.
- Test: unit tests in each module

**Interfaces:**
- Produces, in `bars` (from the port's `bars.rs`, `boxes.rs` and `tables.rs`):
  - the stripes:
    - `bars::Stripe { pub rot: i32, pub vm: i32, pub centre: [i32; 2] }`;
    - `bars::doit1() -> Vec<Stripe>` (420 stripes), `bars::doit2()` (840) and `bars::doit3()`
      (696);
    - `bars::corners(s: &Stripe) -> [[[i32; 2]; 4]; 11]`, with C truncation;
    - `bars::axes(s: &StripeF) -> ([f64; 2], [f64; 2], [f64; 2])`: centre, h and v,
      unrounded. `StripeF` is the float twin of `Stripe`;
  - the schedule:
    - `bars::StripeId { pub doit: u8, pub n: u32 }`;
    - `bars::Schedule::new()` and `fn layers(&self, tick: i64) -> [Option<StripeId>; 4]` for
      draw ticks 1438–1857, 1859–2698 and 2700–3395 (spec §4.4). Layer 0 is the stripe just
      drawn, then the older ones;
  - the pulse and palette:
    - `bars::BEATS: [i64; 60]`;
    - `bars::block(ticks: f64, style: Style) -> f64`;
    - `bars::colour(block: f64, layers: u32) -> [f32; 3]`. It is 6-bit, integer at whole
      blocks and interpolated between blocks;
  - the scroll: `bars::scroll_offset(ticks: f64, style: Style) -> f64`. It is 320 up to 3347.
    Classic is `8⌊x(T)/8⌋ + (x(T−1) & 7)`; Smooth is x interpolated.
- Produces, in `wipe`:
  - `wipe::WIPE_STARTS: [i64; 4] = [1303, 1339, 1371, 1404]` and
    `wipe::WIPE_BEATS: [i64; 4] = [1335, 1367, 1400, 1432]`;
  - `wipe::Wipe { pub cleared: [f64; 4], pub flash: f64 }`, with `cleared` in rows of 200;
  - `wipe::at(ticks: f64, style: Style) -> Wipe` for ticks in [1250, 1438);
  - `wipe::colours(flash: f64, style: Style) -> ([f32; 3], [f32; 3])` for indices 0 and 15.
- Produces, in `troll` (from the port's `troll.rs`):
  - `troll::TROLL_UP: &[u8] = include_bytes!("../../../assets/TECHNO/TROLL.UP")`;
  - `troll::Picture { pub pixels: Vec<u8>, pub palette: [[u8; 3]; 256] }` and
    `troll::decode() -> anyhow::Result<Picture>`, through `sr_assets::load_any`;
  - `troll::xpos(ticks: f64, style: Style) -> f64`: 0 before 3445; the pan; the ripple; 320
    from 3548;
  - `troll::fade(ticks: f64, style: Style) -> f64`: `45 − 3(T − 3498)` over 3498–3513, else 0.
- Produces, in `timeline`:
  - the constants `FIRST_PASS = 3`, `SECOND_PASS = 259`, `FLASH = 1247`, `WHITE = 1250`,
    `DOIT1 = 1438`, `DOIT2 = 1859`, `DOIT3 = 2700`, `BARS_END = 3396`, `TROLL_PAN = 3445`,
    `RIPPLE = 3498`, `LAST = 3967` (all `i64`), and `DURATION_TICKS: f64 = 3968.0`;
  - `timeline::Scene { Black, Rings(rings::Params), Wipe(wipe::Wipe), Bars(BarsState), Troll { slide: f64, fade: f64 } }`;
  - `timeline::BarsState { pub layers: [Option<LayerGeom>; 4], pub block: f64, pub scroll: f64 }`.
    `scroll` is σ = (320 − offset)/320;
  - `timeline::LayerGeom { pub corners: [[[f32; 2]; 4]; 11], pub centre: [f32; 2], pub h: [f32; 2], pub v: [f32; 2] }`.
    Classic fills `corners`. Smooth fills `centre`, `h` and `v`, interpolated toward the next
    stripe of the same doit;
  - `timeline::Timeline`, with `fn new() -> anyhow::Result<Timeline>` and
    `fn at(&self, ticks: f64, style: Style) -> Scene`. `new` decodes the troll and runs every
    replay once. `at` clamps to `[0, 3967.999]`, and follows spec §3, including the holds at
    1437 and 1858 and the black frames 0–2, 2699 and 3396–3444.

- [ ] **Step 1: Write the failing tests:**
  - `the_stripes_move_as_the_source`:
    - `doit1()[0..6]` have (rot, vm) (45,50), (47,50), (49,49), (51,47), (53,44), (55,40);
      vm stays within 29–50; `doit1()[419]` is (883, 49);
    - `doit2()[0..6]` have (50,100), (51,100), (52,99), (53,99), (54,99), (55,99); the width
      stays within 1–100;
    - `doit3()[0..5]` have rot 45–49 and centres (160,100), (215,639), (173,162), (179,160),
      (185,158).
  - `corners_truncate_as_c`: `corners(&Stripe { rot: 129, vm: 50, centre: [160, 100] })[5]`
    is `[[-65,-73], [-51,-84], [385,273], [371,284]]`.
  - `the_schedule_layers_are_the_ports_planes`:
    - `layers(1480)` holds doit1 42, 34, 26, 18;
    - `layers(1864)` holds doit2 5 and doit1 397, 405, 413;
    - `layers(2750)` holds doit3 50, 46, 42, 38;
    - `layers(1438)` holds doit1 0 and three `None`;
    - `layers(2701)` holds doit3 1 and three `None`.
  - `classic_coverage_counts_match_the_port`, with the count of layers whose quads contain the
    reference cell's centre:
    - at 1480: (160,100) → 4, (77,33) → 2, (13,187) → 1, (200,20) → 0;
    - at 1864: (160,100) → 4, (13,187) → 2;
    - at 2750: (77,33) → 2, (13,187) → 1, (280,60) → 2, (60,120) → 2.
  - `the_pulse_follows_the_beats`: Classic `block` is 0 at 1464, 15 at 1465, 1 at 1479, 0 at
    1480, 4 at 1864, 13 at 2696, 9 at 2700, and 0 at 1438.
  - `the_bar_palette_is_the_sources`: `colour(0.0, 1)` is (21,19,25), `colour(15.0, 1)` is
    (52,39,45), `colour(0.0, 4)` is (47,44,51), and `colour(c, 0)` is black.
  - `the_scroll_has_the_crtc_lag`: Classic `scroll_offset` is 320 at 3348, then 312, 319, 297,
    257, 192, 102, 40 at 3351, 3352, 3360, 3370, 3380, 3390, 3395.
  - `the_wipes_fall_and_flash`:
    - Classic `wipe::at(1305.0)` has `cleared[0] == 6.0`, `cleared[1] == 0.0` and `flash == 224.0`;
    - `colours(224.0)` is (55,55,55) and (60,61,62);
    - at 1320, `cleared[0] == 171.0`; at 1322, ≥ 200;
    - flash is 32, 64, 192, 256 at 1336, 1337, 1338, 1339;
    - at 1339, `cleared[1] == 1.0`;
    - at 1436 and 1437, every column is cleared and flash is 256;
    - at 1280, nothing is cleared and flash is 256.
  - `the_troll_decodes_and_slides`:
    - the picture is 320×400, indices ≤ 95, and its painted columns are 44–276;
    - `pass::troll_transform` at 180×320 gives 180/234 output pixels per unit, which is 1.371
      × the 4:3 scale (180/320 × 320/234). At 320×180 it gives 0.75, the height fit. This test
      goes in Task 4's file;
    - palette entries 23, 44 and 69 are (28,34,40), (28,13,7) and (38,34,34);
    - Classic `xpos` is 0 at 3445, 40 at 3464, 45 at 3465, 144 at 3480 and 320 at 3497;
      then 320, 333, 336, 332, 323, 317, 313, 315 at 3498–3505, and 320 at 3512, 3548 and
      3967;
    - `fade` is 45 at 3498, 24 at 3505, 0 at 3513 and 0 at 3514.
  - `the_timeline_follows_the_ports_ticks`:
    - `at(2.0)` is `Black`, and `at(3.0)` is `Rings` with `pass == First`;
    - `at(259.0)` is the second pass;
    - `at(1249.0)` is `Rings`, and `at(1250.0)` is a `Wipe` with flash 256;
    - `at(1437.0) == at(1436.0)`;
    - `at(1438.0)` is `Bars`;
    - `at(1858.0) == at(1857.0)` in both styles;
    - `at(2699.0)` is `Black`;
    - `at(3395.0)` is `Bars` with scroll (320 − 40)/320;
    - `at(3396.0)` and `at(3444.0)` are `Black`;
    - `at(3445.0)` is `Troll` with slide 1.0;
    - `at(5000.0) == at(3967.999)`.
  - `smooth_interpolates_within_phases`:
    - Smooth `wipe::at(1304.5)` has `cleared[0] == 2.5·3.5/2`;
    - Smooth `xpos(3497.5)` is 320;
    - Smooth `block(1465.5)` is 14.5;
    - Smooth bars at 1480.5 give layer 0 the rot `(129 + 131)/2`;
    - Smooth at 2700.5 keeps doit3 stripe 0's centre (160, 100);
    - Smooth `at(1857.5) == at(1857.0)` and `at(1858.0) == at(1857.0)`: the hold has no snap
      back.
- [ ] **Step 2:** Run `cargo test -p techno`. Expected: FAIL.
- [ ] **Step 3: Implement.** Copy the asset and update PROVENANCE.md.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "techno: the bars' replays and page schedule, the wipes, the troll and the timeline".

### Task 4: the full-screen pass

**Files:**
- Create: `effects/techno/src/{pass.rs,techno.wgsl}`
- Test: `effects/techno/tests/techno_golden.rs`, plus `tests/golden/techno-*.png` (blessed)

**Interfaces:**
- Consumes: `Scene`, `rings::lut`, `SIN1024`, `troll::Picture`, `Framing::fit_inside`,
  `Target`, `Gpu`, `golden::check`.
- Produces `pass::TechnoPass`, with:
  - `fn new(gpu: &Gpu, picture: &troll::Picture) -> TechnoPass`. It uploads the 512×512
    `R8Uint` lookup, the 320×400 `R8Uint` troll indices, and a storage buffer with `SIN1024`
    (i32) and the troll palette;
  - `fn draw(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, scene: &Scene, frame: &Framing, style: Style)`;
  - `pub fn view_transform(frame: &Framing) -> [f32; 4]`: scale and offset from output pixels
    to reference units `(x, 1.2·row)`, through `fit_inside(320.0, 240.0)`, centred on (160, 120);
  - `pub fn troll_transform(frame: &Framing) -> [f32; 4]`: the same through
    `fit_inside(234.0, 240.0)`, centred on x 160, with rows 0.6 units.

What the shader does (spec §4.7). It is one pipeline and one draw, into `target.view`
(single-sample). A uniform block is written per draw with `queue.write_buffer`. The phase
branch:
- **Rings.**
  - Classic: the reference cell `(⌊x⌋, ⌊y⌋)`. `phase` comes from the lookup at
    `dist2(scrn + cell)` and `ring` at `dist2(overlay)`, with the wobble from `SIN1024` and
    `power0` as in spec §4.2. The colour is `lo/hi[(phase − shift) mod 8]`.
  - Smooth: 4 rotated-grid samples, `φ = r^1.4/16`, `ρ = r/12`, analytic `sin`, and
    `⌊φ − shift⌋ mod 8`.
  - In both, the lookup covers d² < 512²; beyond it, use the f32 formula.
- **Wipe.** Four columns, each a quarter of the output width. Column b is index 0 above
  `out_top + cleared[b]/200 · out_height`, else index 15. The colours come from the uniform.
- **Bars.**
  - Classic: count the layers whose 11 quads contain the cell's centre (edge functions, either
    winding).
  - Smooth: per sample, per layer, solve `p − centre = a·h + b·v` and test `|a| ≤ 1`,
    `|b| ≤ 21`, `(b + 1) mod 4 < 2`.
  - In both, the colour is the uniform's 5 block colours indexed by the count. The field is
    shifted right by `scroll · (out_right − out_left)`, and black lies left of
    `out_left + shift`.
- **Troll.**
  - The picture is translated right by `slide · (out_right − frame_left)`.
  - Classic: the nearest texel; outside the picture, index 0.
  - Smooth: Catmull-Rom over 4×4 texels. Each tap is `min(63, pal + fade)`, decoded, then
    weighted.
- **Every colour** is `srgb_decode(v/63)`, from srr-gpu's snippet. The module source is
  `srr_gpu::srgb::with_wgsl(include_str!("techno.wgsl"))`.

- [ ] **Step 1: Write the failing golden tests.** Build a `Timeline` once, and render through
  `TechnoPass` at ticks 100, 1000, 1248, 1320, 1480, 2750, 3370 and 3505. Do it at 320×180 and
  180×320, in both styles: 32 images, each through
  `golden::check("techno-{tick}-{style}-{w}x{h}", ...)`.

  Golden-free assertions:
  - `black_and_white_holds`: in both styles and shapes, every pixel is black at ticks 1 and
    3420, and white at ticks 200 and 1280.
  - `classic_rings_are_the_cpu_model`: classic at 1600×1200, at ticks 100 and 1000. For every
    original cell (x 0–319, y 0–199), the output pixel at the cell's centre
    (`5x + 2`, `6y + 3`) equals `srgb::encode(srgb::decode(classic_colour(x, y)/63))` within
    1/255.
  - `classic_troll_is_its_palette`: classic at 1600×1200 at tick 3600. The pixel at
    (`5x + 2`, `3y + 1`) is palette entry `pixels[y·320 + x]` within 1/255.
  - `the_doit3_field_slides_right`: classic at 320×240 at tick 3395, columns 0–279 are black
    and column 280 has ink (the port's first-ink column).
- [ ] **Step 2:** Run `cargo test -p techno --test techno_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** `TechnoPass` and `techno.wgsl`. Run once with `SRR_BLESS=1`, and **look
  at every blessed PNG** (Read the image files). Each should show:
  - 100: blue concentric rings on black, the ring levels tighter outward;
  - 1000: lilac and pink interference, with wavy overlay rings;
  - 1248: the interference washed toward white;
  - 1320: light blue (flash 0: index 15 = (45,52,60)) with a black left quarter fallen most of
    the way down;
  - 1480: diagonal lilac stripes layered in up to four shades;
  - 2750: stripes about a centre to the lower left (its layers' centres are (114,57),
    (100,80), (97,105), (104,130));
  - 3370: the bar field slid right, black on the left;
  - 3505: the troll, brightened by the fade, slightly off its rest position;
  - portrait: the same scenes with space above and below. In portrait the troll is wider than
    in landscape.

  Compare each by eye with the port's frame at the same tick:
  `secondreality --part techno --headless --no-audio --dump-frames 100,1000,1248,1320,1480,2750,3370,3505 --dump-dir <scratch>`.
  The dumps are `.rgb`, 320 wide, 320×200 up to 3396 and 320×400 after. Convert them to PNG,
  e.g. `ffmpeg -f rawvideo -pix_fmt rgb24 -s 320x200 -i f.rgb f.png`, to look at them. Only
  then commit.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "techno: the full-screen pass, smooth and classic".

### Task 5: the `Techno` effect and the registry entry

**Files:**
- Create: `effects/techno/src/effect.rs`
- Modify:
  - `effects/techno/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (add `techno.workspace = true`);
  - `bins/remastered/src/registry.rs`.
- Test: `effects/techno/tests/effect.rs`; the unit test in `registry.rs`

**Interfaces:**
- `techno::Techno`, with `fn new(style: Style) -> Techno` and `impl Effect<Gpu>`:
  - `duration()` is `Time::from_ticks(3968.0)` and `name()` is `"techno"`;
  - `prepare` builds the `Timeline` and the `TechnoPass` once;
  - `render` records and submits its own encoder, as `Plzpart` does, and works with a target of
    any sample count, because it draws into `view`.
- A new `EffectEntry`, appended to `registry::EFFECTS`:
  `name: "techno"`, `title: "TECHNO - interference, bars and troll"`,
  `music: srr_music::TECHNO_START`, `make: |style| Box::new(techno::Techno::new(style))`.
  The module is MUSIC1, which `assets::module` already serves.
- **The unknown-name test.** `an_unknown_part_lists_the_names` uses `"techno"` once GLENZ's plan
  has landed (`"glenz"` before it). Change its unknown name to `"minvball"`, which no plan
  registers yet. Then grep `bins/` for `"techno"` in tests before you finish.

- [ ] **Step 1: Write the failing tests:**
  - `the_effect_is_techno_and_lasts_3968_ticks`.
  - `rendering_is_a_pure_function_of_time`: with a 4-sample target at 320×180, render tick
    3000.5 on a fresh `Techno`. On another, render ticks 0, 1000, 2000 and 3500 first, then
    3000.5. The pixels must be equal. Do the same at 180×320.
  - `after_the_end_the_last_frame_holds`: ticks 3967.9, 3968 and 5000 give equal frames.
  - `the_effect_draws_the_pass_goldens`: tick 1480 rendered through `Effect::render`, in both
    styles at 320×180, matches `techno-1480-{style}-320x180`.
  - In `registry.rs`:
    - `find("techno")` gives the entry, with `music.order == 18` and `music.pre_roll == 255`;
    - `find("minvball")` is an error that lists every name.
- [ ] **Step 2:** Run `cargo test -p techno --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then check by hand:
  - Run `cargo run --release -p remastered -- --part techno`, then again with `--aspect 9:16`
    and with `--style classic`. On WSLg a window should play the part with its music.
  - Run
    `SRR_EXPORT_LIMIT=5 cargo run --release -p remastered -- --part techno --export out/techno.mp4 --size 3840x2160 --fps 120`,
    and a 2160x3840 export. Extract one frame of each with ffmpeg and read it.
  - These cues should be heard landing:
    - the white flash at 17.8 s (tick 1247);
    - the first wipe on the beat at 18.6 s (1303);
    - the bars' first pink pulse at 20.9 s (1465);
    - the troll's slide at 49.2 s (3445);
    - the end at 56.62 s.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 5: Commit:** "techno: the Techno effect and its registry entry".
