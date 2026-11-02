# Remastered PANICEND Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add PANICEND, the fake ending, to the player, live and exported, at any shape and refresh
rate, in `smooth` and `classic` styles, with the demo's music. TECHNO's troll collapses into a
brightening band, then a line, then a pulsing dot, and the screen holds until the music's cue.

**Architecture:** A new effect crate, `effects/panicend`, that depends on `effects/techno` for the
troll and its placement:
- CPU modules:
  - `replay.rs`: the port's 121 ticks, from TECHNO's hand-over, built once;
  - `timeline.rs`: smooth's closed-form curves;
  - `sums.rs`: smooth's per-column prefix sums.
- One WGSL module, with a single full-screen pass that branches on style.
- `srr-music` gains `PANICEND_START`, and `bins/remastered` gains a registry entry.

The effect stays a pure function of `Time` and `Framing`.

**Tech Stack:** unchanged (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck, `sr-*` at tag
`v2026-10-31.0`). There are no new dependencies. `sha2` is already a pinned workspace
dev-dependency.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-panicend-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick and §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/panicend.rs`;
- `shell/idle.rs` (`CueWait`);
- `docs/fidelity/panicend.md`.

It is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted from
it. Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary:

    secondreality --block 2 --headless --no-audio --dump-frames 8740..8930,… --positions …

PANICEND's tick k is block index 8770 + k. A Python model of the port's loops, started from
`TROLL.UP` in the right half of an empty 640×400 surface with `TROLL.UP`'s palette, reproduces all
121 frames (8770–8890) in `.idx` and `.rgb` with 0 differing bytes. The 331 hold frames
(8891–9221) are byte-identical to 8890.

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, on branch `main`, remote
  `origin` (private). Push, merge and tag only with the user's explicit go-ahead.
- **Git dependencies:** `{ git = "https://github.com/waffleking32/SecondRealityRust", tag = "v2026-10-31.0" }`
  for `sr-audio`, `sr-assets` and `sr-engine`, over HTTPS.
- **Versions:** pin every direct dependency with `=x.y.z` in `[workspace.dependencies]`, and
  commit `Cargo.lock`.
- **Music:** `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz,
  stereo, never altered.
- **Original tick rate:** `TICK_HZ = 70.086` (as `f64`). Cues stay integer ticks.
- **Never spin-wait.**
- **Building:** only one build at a time, because `target/` is shared. Do not create git
  worktrees.
- **Gate before each commit that touches code:**
  - `cargo test --workspace`: 0 failures, 0 warnings;
  - `cargo clippy --workspace --all-targets -- -D warnings`, and the same with `--release`;
  - `cargo fmt`.
- **Commit trailer:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **GPU tests** need an adapter (Mesa Dozen locally, lavapipe in CI). With none, a GPU test
  prints `skipped: no adapter` and returns. It fails for that reason only when
  `SRR_REQUIRE_GPU=1` is set.
- **Golden images:** PNGs under `tests/golden/`. `SRR_BLESS=1` rewrites them. A comparison passes
  when ≤ 0.5% of pixels differ by more than 3/255 in any channel.
- **Colour:** every palette value is a 6-bit display value: divide by 63, then decode sRGB to
  linear with `srr_gpu::srgb`. That is WGSL through `srr_gpu::srgb::with_wgsl`, and CPU checks
  through `srr_gpu::srgb::decode`.
- **`effects/techno` is read-only for this plan.** Consume `techno::troll::{decode, Picture,
  WIDTH, HEIGHT}` and `techno::pass::troll_transform`. Tests may also use
  `techno::timeline::Timeline` and `techno::pass::TechnoPass`. If something else seems to be
  needed from TECHNO, stop and report instead of editing it.
- **Other plans in flight:** this plan starts from `main` with TECHNO merged (`Start::skip`
  exists). The registry's unknown-part test uses whatever unregistered name the latest merged
  plan left; U2A's plan sets it to `"panicend"`. Task 3 switches it to `"mntscrl"`.

## Review Focus

1. **The port's segment order.** Tick 13 is the `a = 3` pass *and* the two closing copies. The
   line's first iteration is tick 14. The dot and the first pulse value are tick 61. Tick 1 is a
   320×400 frame showing memory rows 0–399. The hashes are the arbiter. Task 2.
2. **`copyline`'s latch duplication.** Each 8-pixel group gets the source's *second* 4-pixel
   group twice, and the word moves run in increasing order (copies overlap their sources).
   Task 2.
3. **The fade tables start at byte 3,** so entry 0 is black in every table, and smooth keeps
   index 0 black under the fade. Tasks 2 and 3.
4. **Hard cuts.** Never interpolate across these:
   - smooth's dot appears at 61 and the screen is black over [59.5, 61);
   - classic switches whole frames;
   - the flash is a ramp, which is not a cut.

   Task 3.
5. **The seam with TECHNO.** Smooth at t = 0 must take TECHNO's Catmull-Rom path with
   `H = R`, `f = 0`, `w = 0` and the TC6 extension at full weight. Task 3.
6. **Seeking and export determinism.** Nothing depends on earlier `render` calls. Classic's frame
   upload is keyed on the whole tick only. Task 3.

---

### Task 1: `PANICEND_START`, the anchors and the cue

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- `pub const PANICEND_START: Start = Start { song: "MUSIC1", order: 0, skip: 8362, pre_roll: 0, tick_offset: <found> }`,
  re-exported from `srr_music`. Its comment states:
  - it is block 2's music;
  - PANICEND's tick 0 is GLENZ's tick 8362: block index 8770, with GLENZ tick g = block − 408.
    That held at all 5,049 TUNNELI/TECHNO ticks and all 461 PANICEND and cue-wait ticks;
  - the port's `music_for_part("panicend")` (order 37) is not used: it publishes (0, 0) until
    tick 13, while the demo has 37:50 at tick 0;
  - `tick_offset` was found by search.

- [ ] **Step 1: Write the failing tests:**

```rust
// Block 2 (`secondreality --block 2 --headless --positions`, measured 2026-11-02): PANICEND's
// tick k is index 8770 + k. Each pair is the last tick of a row, then the first of the next.
const PANICEND_ANCHORS: [(i64, (u8, u8)); 11] = [
    (0, (37, 50)), (2, (37, 50)), (3, (37, 51)),
    (54, (37, 63)), (55, (39, 0)),
    (119, (39, 15)), (120, (39, 16)),
    (442, (40, 31)), (443, (42, 0)),
    (450, (42, 0)), (451, (42, 1)),
];
#[test] fn panicend_effect_ticks_publish_the_demos_positions() { /* as TUNNELI's */ }

// `shell/idle.rs` `CueWait`: the part's last call is tick 121 (`Finished`); the wait reads
// musplus from tick 122 (`shell/sequence.rs:296-305`, `:395-404`). It waits while musplus >= 0
// until a negative is seen, then while <= 0, and ends on the first positive. Block 2: 9221.
#[test] fn the_cue_wait_ends_on_tick_451() {
    let mut m = Music::new(MUSIC1, &PANICEND_START).unwrap();
    while m.effect_tick() < 122 { m.poll(); }
    let mut saw_negative = false;
    let end = loop {
        let p = m.musplus();
        if !saw_negative && p < 0 { saw_negative = true; }
        if saw_negative && p > 0 { break m.effect_tick(); }
        m.poll();
    };
    assert_eq!(end, 451);
}

#[test] fn the_panicend_skip_is_silent_and_uncounted() { /* polls() == 0, drain empty */ }

// As `the_skipped_music_is_glenz_continued` (TUNNELI): three polls drained after the 8,362-poll
// skip equal a fresh `Start { skip: 0, ..PANICEND_START }` run's polls 8,363..=8,365, exactly
// (the fresh run drains and discards after each of its first 8,362 polls).
#[test] fn the_panicend_music_is_glenz_continued() { /* … */ }
```

**Debug-build cost.** 8,362 skipped Enhanced polls are slow in debug. Construct the player as few
times as possible:
- fold the anchor, cue and silence checks into one test that builds one `Music` and walks it
  forward (the anchors to 120, then the cue from 122, then on to 451);
- keep `the_panicend_music_is_glenz_continued` separate, because it needs the fresh run.

- [ ] **Step 2:** Add `PANICEND_START` with `tick_offset: 0`, and run
  `cargo test -p srr-music panicend`. Expected: the anchor test FAILS.
- [ ] **Step 3: Find `tick_offset`.** In a throwaway test:
  1. Build one `Music` with `tick_offset: 0`.
  2. Poll it to 470 polls, recording `(polls, position)` after each poll.
  3. For each offset in 0..=20, check every anchor arithmetically: the position at
     `polls = tick + offset` must equal the anchor's.
  4. Keep the one offset under which every anchor holds. Expect 1, as for TUNNELI. If none or
     several hold, stop and report.
  5. Remove the search code.
- [ ] **Step 4:** Run the tests and the gate. Time `Music::new(MUSIC1, &PANICEND_START)` in a
  release test build and put the time in the report. It skips 8,362 polls against TUNNELI's
  3,313. Change nothing for it.
- [ ] **Step 5: Commit:** "srr-music: PANICEND start, block 2's music from GLENZ".

### Task 2: `effects/panicend`, the replay, the curves and the prefix sums

**Files:**
- Create:
  - `effects/panicend/Cargo.toml` (anyhow, srr-core, srr-gpu, techno, wgpu, bytemuck; dev:
    sha2);
  - `effects/panicend/src/{lib.rs,replay.rs,timeline.rs,sums.rs}`.
- Modify: the root `Cargo.toml` (`panicend = { path = "effects/panicend" }`)
- Test: unit tests in each module

**Interfaces:**
- `replay` (adapted from `parts/panicend.rs`):
  - `pub const COLLAPSE_A: [i32; 11] = [32, 26, 21, 17, 14, 11, 9, 7, 5, 4, 3]` and
    `pub const LAST_TICK: usize = 120`;
  - `pub fn fade_tables(dac: &[u8; 768]) -> Vec<u8>` (64 × 768, starting at byte 3);
  - `pub fn pulse_value(a: u32) -> u8` (f64 `cos`, truncated);
  - `fn copyline(surface: &mut [u8], from: usize, to: usize)`, on a 640×400 index surface, in
    planar-byte addresses, as the port's;
  - `pub struct Frame { pub width: usize, pub height: usize, pub indices: Vec<u8>, pub dac: [u8; 768] }`.
    The height is 400 at ticks 0 and 1, and 200 after;
  - `pub struct Replay` with `pub fn new(picture: &techno::troll::Picture) -> Replay`. This runs
    ticks 0..=120 once. The input is a 640×400 surface with `picture.pixels` in columns 320–639
    and zeros elsewhere; the DAC is `picture.palette` flattened;
  - `pub fn frame(&self, tick: i64) -> &Frame`, clamped to 0..=120;
  - the composition:
    - tick 0: displayed row r is memory row `(100 + r) % 400`;
    - tick 1: memory row r, with 400 rows;
    - from tick 2: memory row 2r, with 200 rows;
    - always columns 0–319.
  - the per-tick acts and DAC, as spec §3 and the port's `frame` match arms;
- `timeline` (spec §4.3; ticks are `f64`):
  - `pub fn half_rows(frame: &Framing) -> f64`. This is `R = fit_inside(233, 240).1 / 1.2`:
    200 for 320×180 and 320×240, and 345.18 for 180×320 (233·16/9/1.2);
  - `pub fn band_half(t: f64, r: f64) -> f64`: H, log-linear through
    `(0, r), (2, 50), (3, 32), (4, 26), (5, 21), (6, 17), (7, 14), (8, 11), (9, 9), (10, 7), (11, 5), (12, 4), (13, 1)`,
    and 1 after;
  - `pub fn centre(t: f64, r: f64) -> f64`: `201 − H/r`;
  - `pub fn fade(t: f64) -> f64`: linear through
    `(0,0),(1,3),(2,20),(3,31),(4,37),(5,42),(6,46),(7,49),(8,52),(9,54),(10,56),(11,58),(12,59),(13,60)`,
    and 60 after;
  - `pub fn flash(t: f64) -> f64`: `max(0, 1 − 2|t − 1.5|)`;
  - `pub fn line_fraction(t: f64) -> f64`: `clamp((136.5 − 3(t − 14))/120.5, 0, 1)`, applied only
    from t ≥ 13;
  - `pub fn dot(t: f64) -> Option<f64>`: None before 61; `cos((min(t,120) − 61)/120·6π)·31 + 32`
    after;
  - `pub fn mix(h: f64, r: f64) -> f64`: `clamp((0.5 − h/r)/0.25, 0, 1)`;
  - `pub const PAINTED: (usize, usize) = (44, 276)`;
- `sums`:
  - `pub fn prefix_sums(picture: &Picture) -> Vec<[f32; 4]>`, 233 × 401 entries in row-major
    order, (S.rgb, N) per painted column 44–276 and row boundary 0–400 (spec §4.3);
  - `pub fn mean_colour(picture: &Picture) -> [f32; 3]`: for the glow. It is the plain average of
    `palette[index]` (6-bit) over all 233 × 400 texels in columns 44–276 and rows 0–399,
    **index-0 texels included** as (0, 0, 0). A test checks it against a direct f64 average.

- [ ] **Step 1: Write the failing tests:**
  - `the_troll_is_techno_s_and_the_ports`:
    - `sha256(decode().pixels)` is
      `1ce7e3d547db5b333c1d99c6a815cc3264273dc1427c846ac815e6d8c320900a`, the port's
      `techno_008769.idx`;
    - the columns with any non-zero texel are exactly 44..=276, which equals `PAINTED`.
  - `the_fade_tables_start_at_byte_three`, using the port test's pattern. With the troll palette:
    - `fadepals[3]` entry 23 is (29, 35, 41);
    - `fadepals[20]` entry 23 is (38, 43, 47);
    - `fadepals[56]` entry 44 is (58, 56, 56);
    - `fadepals[60]` entry 69 is (61, 61, 61);
    - entry 0 is (0, 0, 0) in all 64 tables.
  - `copyline_stores_the_second_byte_of_each_pair_twice`, adapted from the port.
  - `the_replay_hashes_to_the_ports_block_2_dumps`: the SHA-256 of `frame(T).indices`, which is
    320×400 for T 0 and 1 and 320×200 after, is:
    - T 0: `28328b6efe339efd2b9d51b2316c18a0c5f60d8786f062739dc29d07bdfe9a27`
    - T 1: `cd9dbb47843a51deba0f8e1a4ae5096648e424bd1483cdee45691635292a163d`
    - T 2: `f238461b39b4b56eb9f13b36f18cf87febd1bec9627fac1ebc1e73cf7c3e8fdf`
    - T 3: `e1212ca0e1c638f4c00ba047954146b78782323f3595c8c8808648317b7230e1`
    - T 10: `b7af713096aa00769b27f32a8b582712b79716138684b312419c6622ddb18336`
    - T 13 and T 19: `190d591b5d61bbcca15caac9609849aea8a1a88aed7afbb07c3c90de771f94aa`
    - T 20: `92d40abd5c6a593bb8ed78e3a266c64e753ed1e479ccf5c6830a49309a95cbd4`
    - T 40: `5ed5f2739f27403b9e6b3640331e3413b9138087af9f566b17ec863b34f70bfb`
    - T 60: `4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74` (all zero)
    - T 61, T 120 and T 500: `9d7106cabab6980fa3e0f574a5fe2de7a3f8370fd5f336fb2bdaebb48b842c06`

    These are the port's `panicend_00(8770+T).idx` dumps.
  - `the_shapes_are_the_ports`: the lit rows (any non-zero index) of T 2..=13 are, in order:
    75–124, 84–115, 87–112, 90–110, 92–108, 93–106, 95–105, 96–104, 97–103, 98–102, 98–101,
    100–100. T 13's row 100 is x 40–276 with 273–275 zero. T 20's is 42–276; T 21's is 45–272;
    T 59's is 159–161.
  - `the_dac_follows_the_ports`:
    - T 0's DAC is the troll palette;
    - T 1's entry 0 is (63, 63, 63) and entry 23 is (29, 35, 41);
    - T 2..=13 use `fadepals[20]` and then `fadepals[63 − a]`;
    - entry 1 at T 61..=120 is
      `[63,62,61,59,57,53,50,46,41,36,32,27,22,17,13,10,6,4,2,1,1,1,2,4,6,10,13,17,22,27,31,36,41,46,50,53,57,59,61,62,63,62,61,59,57,53,50,46,41,36,32,27,22,17,13,10,6,4,2,1]`;
    - T 120's entry 0 is (0, 0, 0).

    These match the dumps' `.rgb` through `round(v·255/63)`.
  - `the_curves_meet_their_knots`:
    - `band_half` at 0 is r, at 1 is `sqrt(r·50)` (100 for r = 200), at 2 is 50, at k 3..=12 is
      `COLLAPSE_A[k − 3]`, and at 13 and 400 is 1;
    - `fade` at 1, 2, 7 and 13 is 3, 20, 49 and 60;
    - `flash` at 1, 1.5 and 2 is 0, 1 and 0;
    - `line_fraction` at 19 is 1, at 19.3334 is just under 1, at 59.5 is 0, and at 39.5 is about
      0.4979;
    - `dot` at 60.9 is None, at 61 is 63, and at 120 and 300 is about 1.38;
    - `half_rows` gives 200, 200 and 345.18 for 320×180, 320×240 and 180×320;
    - `mix` gives 0 at h/r 0.5 and 1 at 0.25.
  - `the_prefix_sums_are_sums`: at columns 44, 160 and 276, rows 0, 137 and 400, compare with a
    direct sum over `picture` (non-zero texels only). N at (44, 400) is that column's non-zero
    count.
- [ ] **Step 2:** Run `cargo test -p panicend`. Expected: FAIL to compile.
- [ ] **Step 3: Implement** the Interfaces items, adapting the port's functions.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "panicend: the port's replay from TECHNO's troll, hashed against block 2; smooth's curves".

### Task 3: the pass, the `Panicend` effect, the registry and the README

**Files:**
- Create:
  - `effects/panicend/src/{pass.rs,panicend.wgsl,effect.rs}`;
  - `effects/panicend/tests/{panicend_golden.rs,effect.rs}`;
  - 16 PNGs in `tests/golden/`.
- Modify:
  - `effects/panicend/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (`panicend.workspace = true`);
  - `bins/remastered/src/registry.rs`;
  - `README.md`.

**Interfaces:**
- `pass::PanicendPass` with these methods:
  - `new(gpu: &Gpu, picture: &Picture, replay: &Replay) -> PanicendPass`. This builds the troll
    index texture, the palette buffer, the 233×401 `Rgba32Float` prefix-sum texture, the
    classic frame texture (`R8Uint` 320×400) and the DAC buffer;
  - `draw(&mut self, gpu, enc, target, t: f64, frame: &Framing, style: Style)`. It:
    - writes the uniform block (spec §4.4);
    - in classic, rewrites the frame texture (rows doubled for 200-row frames) and the DAC only
      when `⌊t⌋.clamp(0, 120)` differs from the uploaded tick;
    - draws one full-screen triangle into `target.view`.
- The shader follows spec §4.2 (classic) and §4.3 (smooth):
  - the placement is `techno::pass::troll_transform`, so the output pixel maps to units, and
    units to troll `(x, y/0.6)`;
  - classic adds `TIE_BIAS = 1/256` and clamps to edge;
  - smooth's Catmull-Rom is copied from `techno.wgsl`, with a provenance comment;
  - the glow constants are named at the top of the shader.
- `effect::Panicend`:
  - `new(style: Style)`, and `pub const DURATION_TICKS: f64 = 452.0`;
  - `impl Effect<Gpu>`:
    - `prepare` builds `Replay`, the sums and the pass once (`decode()` failing is a build
      defect: `expect`);
    - `render` clamps t to 451 for the hold, then records and submits its own encoder;
    - `duration()` is `Time::from_ticks(452.0)` and `name()` is `"panicend"`.
- The registry entry, after TECHNO:
  `name: "panicend"`, `title: "PANICEND - the fake ending"`, `music: srr_music::PANICEND_START`,
  `make: |style| Box::new(panicend::Panicend::new(style))`.

- [ ] **Step 1: Write the failing tests:**
  - `panicend_golden.rs`:
    - Goldens `panicend-{tick}-{style}-{w}x{h}` at ticks 1.5, 4, 30 and 61, for 320×180 and
      180×320 and both styles. Render through `PanicendPass` into a 4-sample target, as
      TECHNO's golden test does. Classic at 1.5 is tick 1 (the white flash).
    - `classic_cells_are_the_replays_colours`: classic at 1600×1200, ticks 0, 2, 10 and 20. At
      every cell centre the colour equals `byte(dac[index])` within 1/255. A 320×400 cell is
      5 × 3 pixels and a 320×200 cell is 5 × 6.
    - `black_at_tick_60`: every pixel is (0, 0, 0), in both styles and shapes.
    - `classic_flash_is_white_outside_the_band`: at 320×180, tick 1, every pixel whose
      reference row is outside troll rows 150–249 is (255, 255, 255).
    - `smooth_starts_where_techno_ends`: at 320×180 and 180×320, smooth `PanicendPass` at
      t = 0 must match TECHNO within the golden tolerance (`golden::differing_pixels`). Build
      TECHNO's side as `techno_golden.rs:36-37` does:
      `let tl = Timeline::new()?; let mut pass = TechnoPass::new(&gpu, tl.picture());`, then
      `pass.draw(gpu, enc, target, &tl.at(3967.0, Style::Smooth), &frame, Style::Smooth)`.
      `at` is an instance method.
  - `effect.rs`:
    - `the_effect_is_panicend_and_lasts_452_ticks`;
    - `rendering_is_a_pure_function_of_time`: a cold render of 30.5 equals a render after 0, 2,
      13 and 61, in both styles and shapes;
    - `after_the_end_the_last_frame_holds`: 451, 452 and 900 are equal;
    - `the_effect_draws_the_pass_goldens`: tick 4, both styles, 320×180.
  - In `registry.rs`:
    - `panicend_continues_block_2s_music`: `find("panicend")`, with music `order == 0`,
      `skip == 8362` and `pre_roll == 0`;
    - in `an_unknown_part_lists_the_names`, switch the current unregistered name, whatever
      earlier merges left (it is `"panicend"` if U2A's plan has landed), to `"mntscrl"`. Then
      grep `bins/` for `"panicend"` in tests, so that no test still expects it to be unknown.
    - The entry goes in `EFFECTS` in demo order: right after `techno`, before any entry for a
      later part.
- [ ] **Step 2:** Run `cargo test -p panicend` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement.** Bless with `SRR_BLESS=1`.
  - Read every PNG. Compare each by eye with the port's block-2 frame at that tick
    (`--dump-frames 8771,8774,8800,8831` into `/home/ew/.cache/srr-scratch/panicend`, never
    `/tmp`).
  - Tune the glow constants at most once. Put the final values in the commit message.
- [ ] **Step 4:** Update `README.md`:
  - the effects list ("… TECHNO (the interference rings, the bars and the troll) and PANICEND
    (the fake ending)");
  - the `--part` names list (add `panicend`).
- [ ] **Step 5:** Run the tests and the gate. Then check by hand:
  - Run `cargo run --release -p remastered -- --part panicend`, then again with
    `--aspect 9:16` and with `--style classic`. On WSLg a window should play the part with its
    music.
  - Run a full-length export (no `SRR_EXPORT_LIMIT`; the part is only 6.45 s):
    `cargo run --release -p remastered -- --part panicend --export out/panicend.mp4 --size 3840x2160 --fps 120`,
    and the same at 2160x3840.
    - Check with `ffprobe` that the duration is about 6.45 s (452 ticks).
    - Extract frames at 0.10 s and 0.95 s with ffmpeg and read them.
  - Determinism: run `--frames` twice into two directories under
    `/home/ew/.cache/srr-scratch/panicend`, with `SRR_EXPORT_LIMIT=1 … --size 320x180 --fps 120`.
    The PNGs must be byte-equal.
  - These should be seen landing:
    - the collapse to a line by 0.19 s (tick 13);
    - the line gone at 0.85 s (59.5);
    - the dot at 0.87 s (61);
    - the pulse's end at 1.71 s (120);
    - the end at 6.45 s (452), in the full export.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 6: Commit:** "panicend: the pass, the Panicend effect, its registry entry and the README".
