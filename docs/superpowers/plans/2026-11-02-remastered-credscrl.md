# Remastered CRED and ENDSCRL Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the demo's last two parts to the player, live and exported, at any shape and refresh
rate, in `smooth` and `classic`, on the demo's music:

- `cred`: the 21 credit screens;
- `endscrl`: the end scroller, which ends by itself when the text runs out, followed by the
  demo's own exit fade.

**Architecture:** One effect crate, `effects/credscrl`, shared by two registry effects.

- CPU modules:
  - `image`: the unpacked `CRED.EXE`/`ENDSCRL.EXE` and the reads at the port's offsets;
  - `strip`: one generic glyph-run scan;
  - `glyphs`: both fonts' coverage handed to the shared `crates/srr-text` (created by ALKU),
    which builds the distance-field atlases;
  - `cred`: the screens, the ramps, the state at a tick, and the classic CPU frame;
  - `endscrl`: the text read, the row table, the scroll state, and the classic CPU frame.
- One WGSL module, `credscrl.wgsl`, with a glyph coverage pass and a full-screen composite pass
  in two modes.
- `effect::{Cred, Endscrl}`, each `impl Effect<Gpu>`.
- `srr-music`:
  - gains `Start::fade_from` (the shell's exit fade);
  - gains `CRED_START` and `ENDSCRL_START`.
- `bins/remastered`: two registry entries.

Each effect is a pure function of `Time` and `Framing`. All CPU tables are built once in
`prepare`.

**Tech Stack:** unchanged from the foundation:

- Rust 1.99, edition 2024;
- wgpu 30.0.1, bytemuck;
- `sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`;
- `sha2`, already a pinned workspace dev-dependency, for the port-hash tests.

No new external dependencies. `credscrl` depends on `crates/srr-text`, which ALKU creates.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-credscrl-design.md`, drafted in
`.superpowers/drafts/`:

- §3 holds every tick and anchor;
- §4 holds every formula;
- §5 holds the hashes;
- §7 holds the rulings.

Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`.

- `bins/secondreality/src/parts/cred.rs` and `endscrl.rs`;
- `shell/sequence.rs` (`EXIT_FADE_TICKS`, `EXIT_BLANK_TICKS`, `music_after_tick`);
- `audio.rs` (`fade_music`).

It is MIT, by the same author: CPU code and unit tests may be adapted. Note the port file in each
adapted file.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test and say so in the commit message.

Every value below was measured on 2026-11-02 in one of two ways:

- from the port's release binary: `--block 4` and `--block 5`, `--headless --dump-frames …
  --positions … --sound-quality enhanced --audio-dump …`;
- from Python models that reproduce its dumps byte for byte:
  `~/.cache/srr-scratch/credscrl/py/{credmodel,scrlmodel,sdfcheck}.py`. They read
  `SecondRealityRust/out/release-images/{CRED,ENDSCRL}.img`.

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, branch `main`, remote `origin`
  (private). Push, merge and tag only with the user's explicit go-ahead.
- **Git dependencies:** `{ git = "https://github.com/waffleking32/SecondRealityRust", tag = "v2026-10-31.0" }`
  for `sr-audio`, `sr-assets`, `sr-engine` (HTTPS).
- **Versions:** pin every direct dependency with `=x.y.z` in `[workspace.dependencies]`; commit
  `Cargo.lock`.
- **Music:** `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz,
  stereo, never altered. The only change to the module's output is the demo's own exit fade
  (`fade_from`), which the port's shell applies.
- **Original tick rate:** `TICK_HZ = 70.086` (`f64`). Cues stay integer ticks.
- **Never spin-wait.** Block on vsync, channels or condvars.
- **Building:** one build at a time (shared `target/`). No git worktrees.
- **Gate before each commit that touches code:**
  - `cargo test --workspace` (0 failures, 0 warnings);
  - `cargo clippy --workspace --all-targets -- -D warnings`, and again with `--release`.
- **Formatting:** `cargo fmt`.
- **Commit trailer:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **GPU tests** need an adapter (Dozen here, lavapipe in CI). With none: print
  `skipped: no adapter` and return, unless `SRR_REQUIRE_GPU=1`.
- **Golden images:** PNGs under `tests/golden/`; `SRR_BLESS=1` rewrites them; pass when ≤ 0.5% of
  pixels differ by more than 3/255 in any channel.
- **Order with the other drafts.**
  - **`ENDLOGO_START` and U2E.** The skips (4517, 12,140) assume `ENDLOGO_START.skip` 3909 and
    ENDLOGO's 608 ticks, which in turn assume U2E's draft (pre-roll 10, 3,899 ticks).
    - If those have landed differently, recompute: `CRED skip = ENDLOGO skip + ENDLOGO ticks`,
      and `ENDSCRL skip = CRED skip + 7623`.
    - Then re-run the anchor search. The anchors in Task 1 stay authoritative.
  - **`Start` literals.** `Start::fade_from` is a new field. Every `Start` literal present when
    Task 1 runs gets `fade_from: None` (grep `Start {`). Drafts that land later must add it too:
    the compiler will say so.
  - **`crates/srr-text`.** ALKU is implemented before this plan and creates it (ALKU spec §4.7.1,
    ruling CS3). Use its API unchanged; if it is missing, stop at Task 5 and report.
  - **MUSIC0.** If `bins/remastered/src/assets.rs` does not yet serve `MUSIC0` (U2E, U2A, ALKU
    or LOGOS add it), add it in Task 7.
  - **The registry's unknown-part test.** Task 7 switches it to `"vaultgrid"`, which no plan
    registers.

## Review Focus

1. **Tick numbering.** Get these right; Tasks 1, 3 and 4 depend on them.
   - CRED tick n = `--block 4` boot 4925 + n; ENDSCRL tick n = boot 12548 + n.
   - CRED screen k, τ = T − 363k: τ 0–1 parked, open step τ − 2, hold 104–303, close step τ − 304.
   - ENDSCRL: n(T) = ⌊(T − 1)/2⌋ from T = 3; `%` at 22,967.
   - The exit stage runs 22,968–23,051.
2. **C integer maths.** The open ramp `y·12/13` truncates. `yy = 320 ∓ y/80`,
   `s = (y/128 + 201)/2`. `tstart = (639 − w)/2` and `prtc`'s `160 − w/2` are C divisions.
   `[8` lasts 42 rows. ENDSCRL's `render_line` XORs plane bits. The hash tests pin all of it
   (Tasks 3–4).
3. **What CRED's display shows.** The picture is at x = 400 − yy above the split. Below it are
   only the *even* caption lines, starting at row s + 8. τ 0–3 and 361–362 are black. Task 3.
4. **The fade.** The poll of tick 22,968 plays at full volume. Each later poll is one step lower.
   Silence starts at 23,032. Task 1.
5. **Output anchoring.**
   - CRED: k_x = max(1, (W/2 + 160)/320) and k_y = max(1, (H/2 − 9.6)/110.4).
   - ENDSCRL: v = (H_rows + 10773)/11173.
   - Classic quantises, smooth does not.
   - At 4:3 every factor is exactly 1. Tasks 3–6.
6. **Colour order.**
   - Values in 6-bit display units, then `/63` and `srgb_decode`.
   - Glyph coverage multiplies the display value: CRED's 63, ENDSCRL's 60.
   - The picture's de-ringed filter works on decoded taps. Task 6.
7. **Seeking and export determinism.** Nothing may depend on earlier `render` calls. Task 7.

---

### Task 1: `Start::fade_from`, the fade, and the two Starts

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`, and every other file
  with a `Start {` literal: `grep -rn "Start {" crates bins effects`. On main today these are
  `song.rs`'s six constants and any test literals.
- Test: unit tests in `song.rs`.

**Interfaces:**
- `Start` gains `pub fade_from: Option<i64>`, with the doc comment:

```rust
/// The shell's exit fade (`MAIN/U2.ASM:935-942`, the port's `Stage::Hold` and
/// `audio::fade_music(player, 1)`): from the poll of this effect tick on, each poll is
/// followed by lowering the module's global volume by one, saturating. `None` for every
/// part but ENDSCRL, the demo's last.
pub fade_from: Option<i64>,
```

- `Music` keeps `fade_from`. In `Music::poll`, after `self.player.poll(); self.polls += 1;`:

```rust
if self.fade_from.is_some_and(|from| self.effect_tick() >= from) {
    let v = self.player.global_volume();
    self.player.set_global_volume(v.saturating_sub(1));
}
```

  Also add `pub fn global_volume(&self) -> u8`, for tests.
- `pub const CRED_START: Start = Start { song: "MUSIC0", order: 18, skip: 4517, pre_roll: 0, tick_offset: <found>, fade_from: None }`.
  Doc comment: blocks 1–4 play MUSIC0 on from U2E through ENDLOGO and CRED with no restart, so
  CRED's tick 0 is ENDLOGO's 608; `skip` = `ENDLOGO_START.skip` + 608 (spec §3.1, ruling CS1);
  the port's `--part cred` (MUSIC0@26) is not used.
- `pub const ENDSCRL_START: Start = Start { song: "MUSIC0", order: 18, skip: 12140, pre_roll: 0, tick_offset: <found>, fade_from: Some(22968) }`.
  Doc comment: CRED's chain continued by its 7,623 ticks; the fade is the demo's exit stage,
  64 ticks from the tick after the `%` line (spec §3.2–§3.3, rulings CS1, ES1).
- Re-export both from `srr_music`.

- [ ] **Step 0: Pin the byte identity first.** On the unmodified code, add `sha2.workspace = true`
  to `srr-music`'s dev-dependencies and compute the SHA-256 of `render_wav(MUSIC1, &PLZPART_START,
  5.0, …)`'s file. Pin it as `plzpart_wav_is_unchanged_by_the_fade` and commit it with this task:
  it must still pass after `fade_from` is added.
- [ ] **Step 1: Write the failing tests:**

```rust
// `--block 4` positions (measured 2026-11-02): CRED tick = boot − 4925, ENDSCRL tick = boot − 12548.
const CRED_ANCHORS: [(i64, (u8, u8)); 13] = [
    (1, (26, 56)), (2, (26, 57)), (45, (26, 61)), (46, (28, 0)),
    (606, (28, 63)), (607, (29, 0)), (3969, (34, 63)), (3970, (35, 0)),
    (7390, (42, 63)), (7391, (43, 0)), (7617, (43, 25)), (7618, (43, 26)), (7622, (43, 26)),
];
const ENDSCRL_ANCHORS: [(i64, (u8, u8)); 13] = [
    (3, (43, 26)), (4, (43, 27)), (327, (43, 63)), (328, (44, 0)),
    (13320, (63, 63)), (13321, (33, 0)), (22906, (47, 63)), (22907, (48, 0)),
    (22959, (48, 2)), (22960, (48, 3)), (23046, (48, 7)), (23047, (48, 8)), (23051, (48, 8)),
];
#[test] fn cred_ticks_publish_block_fours_positions() { check(MUSIC0, &CRED_START, &CRED_ANCHORS) }
#[test]
fn endscrl_ticks_publish_block_fours_positions_and_fade_out() {
    // One Music for all of it: the skip is 12,140 polls.
    let mut m = Music::new(MUSIC0, &ENDSCRL_START).unwrap();
    for &(tick, pos) in &ENDSCRL_ANCHORS {
        while m.effect_tick() < tick {
            m.poll();
            match m.effect_tick() {
                t if t < 22968 => assert_eq!(m.global_volume(), 64, "tick {t}"),
                t if t < 23032 => assert_eq!(m.global_volume(), (64 - (t - 22967)) as u8, "tick {t}"),
                t => assert_eq!(m.global_volume(), 0, "tick {t}"),
            }
        }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test]
fn the_exit_fade_is_silent_from_tick_23032() {
    let mut m = Music::new(MUSIC0, &ENDSCRL_START).unwrap();
    let mut out = Vec::new();
    while m.effect_tick() < 23031 { m.poll(); }
    m.drain(&mut out);
    out.clear();
    while m.effect_tick() < 23051 { m.poll(); m.drain(&mut out); }
    assert!(!out.is_empty() && out.iter().all(|s| *s == 0));
}
#[test]
fn only_endscrl_fades() {
    for s in [PLZPART_START, GLENZ_START, TUNNELI_START, TECHNO_START, MINVBALL_START,
              SINFLD_START, CRED_START /* , every other Start present */] {
        assert_eq!(s.fade_from, None, "{}", s.song);
    }
    assert_eq!(ENDSCRL_START.fade_from, Some(22968));
}
```

  `check` is LOGOS's helper. If it does not exist yet, add it as in the LOGOS plan's Task 1. Add
  `const MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");` (391,312 bytes) to
  the tests module if absent. If `ENDLOGO_START` exists, also assert
  `CRED_START.skip == ENDLOGO_START.skip + 608`, `ENDSCRL_START.skip == CRED_START.skip + 7623`
  and equal `tick_offset`s.
- [ ] **Step 2:** Run `cargo test -p srr-music`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Add the field and `fade_from: None` everywhere, then the fade.
  Then find `tick_offset` over 0..=20 with `skip` fixed, for each Start (expect 1 for both). Use
  the one value under which every anchor holds. If none fits, stop and report: do not loosen the
  tests or move a skip.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass. Report the
  debug time of the ENDSCRL tests (about 35,000 polls each). If either is over 60 s in debug,
  merge the two ENDSCRL tests into one rather than skipping them.
- [ ] **Step 5: Commit:** "srr-music: the demo's exit fade (`Start::fade_from`), CRED and
  ENDSCRL starts pinned to the port's block-4 rows".

### Task 2: `effects/credscrl`, the assets, the images and the strip scan

**Files:**
- Create:
  - `assets/MAIN/DATA/CRED.EXE`, `ENDSCRL.EXE` and `ENDSCROL.TXT`, copied byte for byte from the
    port's `assets/MAIN/DATA/`, with their `assets/PROVENANCE.md` rows:
    - `CRED.EXE` `aa6d3d6d977259ada269ccc89e770ba4185840e98852f8bd74e76da0468a586f`;
    - `ENDSCRL.EXE` `9fc42d30e5c34c4c943e557482c8a63795e3f95d861770b65d361a6b09c23236`;
    - `ENDSCROL.TXT` `11067c5f245a22d6a50ad366f312e562caad6958d1f73147eb667c8f2de37bed`.
  - `effects/credscrl/Cargo.toml` (anyhow, sr-assets, srr-core, srr-gpu, srr-text, wgpu, bytemuck; dev:
    sha2).
  - `effects/credscrl/src/{lib.rs,image.rs,strip.rs}`.
- Modify: root `Cargo.toml` (`credscrl = { path = "effects/credscrl" }` in
  `[workspace.dependencies]`).
- Test: unit tests in `image.rs` and `strip.rs`.

**Interfaces:**
- `image::{CRED_EXE, ENDSCRL_EXE, ENDSCROL_TXT}: &[u8]` (`include_bytes!`).
- `image::CredImage { pub font: Vec<u8> /* 1500 × 40 */, pub order: Vec<u8>, pub pictures: Vec<Vec<u8>> /* 21 FC FC blobs, 16,784 bytes */, pub captions: Vec<Vec<Vec<u8>>> }`
  and `image::cred() -> anyhow::Result<CredImage>`.
  - Adapted from the port's `cred.rs` `screenin_calls`, `caption_lines` and `image_data`.
  - It refuses another call count, a relocation inside any read, or a short image.
- `image::EndscrlImage { pub raster: Vec<u8> /* 1550 × 25 */, pub order: Vec<u8>, pub text: Vec<u8> /* the 64,000-byte array's initial bytes */ }`
  and `image::endscrl() -> anyhow::Result<EndscrlImage>`. Adapted from the port's `endscrl.rs`
  `image_data`.
- `strip::Metrics { pub fonap: [usize; 256], pub fonaw: [usize; 256] }` and
  `strip::scan(raster: &[u8], stride: usize, rows: usize, order: &[u8], blank: (usize, usize)) -> Metrics`.
  - Unify the port's `scan_rows` (CRED) and `Strip::scan` (ENDSCRL). Both skip blank columns,
    take the next inked run for the next order character, and stop at the stride or at the end of
    the order.
  - A character the order does not name keeps (0, 0). The blank is written last.
- `strip::CRED_SCAN = (1500, 32, (1468, 8))` and `strip::ENDSCRL_SCAN = (1550, 25, (1530, 16))`.

- [ ] **Step 1: Write the failing tests** (adapt the port's):
  - `the_images_are_the_shipped_builds`: the unpacked sizes are 426,384 and 135,424. CRED's
    image starts `ba 52 67` (`mov dx,6752h`). The 21 captions equal the port's
    `RELEASE_SCREENS` strings (copy the table). ENDSCRL's order is the 80 bytes
    `ABCDEFGHIJKLMNOPQRSTUVWXabcdefghijklmnopqrstuvwxyz0123456789!?,.:\x8f\x8f()+-*='Z\x84\x94Y/&`.
    CRED's is `ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/?!:,."()+-` (47).
  - `cred_metrics`: 47 runs; 447 inked columns over 32 rows (and the same over 40); last ink at
    column 557; widths 2–11; blank (1468, 8).
  - `endscrl_metrics`: `A` (1, 20); `Z ä \x94 Y / &` at 1012/1029/1043/1055/1073/1088, widths
    16/13/11/17/14/13; blank (1530, 16); `"`, `%` and `\t` are (0, 0).
  - `the_caption_widths_are_prtcs`: Σ (fonaw + 2) for screen 1's lines is 205, 166, 170; the
    widest line over all screens is 244 ("MUSIC - PURPLE MOTION").
  - `a_relocation_inside_the_data_is_refused`: a copy of the image with a relocation added in
    the font is refused.
- [ ] **Step 2:** Run `cargo test -p credscrl`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "credscrl: the CRED and ENDSCRL images, the shipped text and the glyph
  scan".

### Task 3: CRED, the screens, the timeline and the classic frame

**Files:**
- Create: `effects/credscrl/src/cred.rs`.
- Test: unit tests in `cred.rs`.

**Interfaces:**
- `cred::Screen { pub picture: Vec<u8> /* 160 × 100 */, pub palette: [[u8; 3]; 256] /* repaired */, pub caption: Vec<u8> /* 320 × 205 logical lines, prt's memory */, pub lines: Vec<Vec<u8>> }`.
- `cred::Credits { pub screens: Vec<Screen>, pub metrics: Metrics, pub font: Vec<u8> }` and
  `Credits::new() -> anyhow::Result<Credits>`.
  - The pictures come from `sr_assets::load(blob, Format::Origin)`, checked 160 × 100.
  - `repair_palette` (entries 0–239 → 16–255, then `7a` in 0–9).
  - The caption memory is drawn as `prt` does, from logical line 16 in steps of 42, 32 font rows
    a glyph.
- `cred::SCREEN_TICKS = 363`, `cred::TICKS = 7623`, `cred::open_ramp() -> Vec<u32>` (102),
  `cred::close_ramp() -> Vec<u32>` (59). Adapted from the port.
- `cred::State { pub screen: usize, pub dx: f64 /* pixels, + right */, pub rise: f64 /* display rows, s − 100 */, pub parked: bool }`.
  - `cred::classic_state(tick: i64) -> State` uses the integer ramps:
    - dx = 320 − yy, with yy = 320 ∓ y/80;
    - rise = (y/128 + 201)/2 − 100;
    - parked for τ < 2.
  - `cred::smooth_state(t: f64) -> State` (spec §4.2):
    - open `y(u) = 25600·(r^u − r^101)/(1 − r^101)`, u = clamp(τ − 2, 0, 101);
    - close `y = 7.5·u·(u − 1)` (0 for u < 1);
    - dx = ±y/80, rise = y/256.
  - Both clamp t to [0, TICKS − 1].
- `cred::anchors(width_units: f64, height_units: f64) -> (f64, f64)` returns (k_x, k_y) =
  (max(1, (W/2 + 160)/320), max(1, (H/2 − 9.6)/110.4)). The caption's first line top is at
  1.2·(100 + (s − 100)·k_y) + 9.6 units: on the output's bottom edge at s = 192 (τ 3).
- `cred::classic_frame(&Credits, tick: i64) -> [u8; 64000]` gives 320 × 200 indices at 4:3: for
  row r < s and 0 ≤ x + yy − 400 < 160 and r < 100, picture + 16; for r ≥ s, `caption[2(r − s)]`;
  else 0. Also `cred::classic_dac(&Credits, tick) -> [[u8; 3]; 256]`: the screen's repaired
  palette from τ 1, the previous screen's at τ 0, and screen 0's at tick 0.

- [ ] **Step 1: Write the failing tests:**
  - `the_ramps_are_the_sources_loops`: open 102 steps (25,600, 23,630, 21,812, 20,134, …, 1),
    close 59 (0, 0, 15, 45, …, 24,795). Screen length 2 + 102 + 200 + 59 = 363; 21 screens are
    7,623.
  - `the_classic_states_are_the_ports`: (yy, s) at τ 2 (0, 200), 3 (25, 192), 4 (48, 185),
    10 (152, 153), 50 (314, 102), 102–305 (320, 100), 308 (321, 100), 314 (328, 103),
    330 (380, 119), 361 (619, 194), 362 (629, 197). These are the port's
    `the_three_registers_move_once_a_tick_through_both_wipes` values plus the measured ones.
  - `the_classic_frame_hashes_to_the_ports_idx` (sha2): every CRED row of spec §5's hash table.
    For the black hash, also check ticks 1, 2, 3, 361–365, 7259, 7622.
  - `the_classic_dac_hashes_to_the_ports_rgb`: the frame through `classic_dac`, widened
    `(v·259 + 33) >> 6`, hashes to the `.rgb` column at 50, 200, 330, 466, 1109, 1239, 3417, 7410
    and 7600.
  - `the_palette_repair`: entries 0–9 are `7a`; entry 16 + i is the picture's i; entries 10–15
    are the picture's own 10–15.
  - `smooth_follows_the_ramps`: |y_smooth(i) − y_int(i)| ≤ 2.78 for every open step; y = 0 at
    u = 101; the close curve exact at integer steps; `smooth_state` continuous across τ 103/104,
    303/304 (|Δdx| < 0.05 px over 0.01 tick); 362/363 is a screen boundary, black on both sides.
  - `the_anchors`: (k_x, k_y) at 4:3 (320 × 240) is (1, 1); at 16:9 (426.67 × 240) it is
    (1.1667, 1); at 9:16 (256 × 455.11) it is (1, 1.9742). For each shape, the first line's top
    at τ 3 is exactly on the output's bottom edge in classic (s = 192) and just below it in smooth
    (s ≈ 192.31).
- [ ] **Step 2:** Run `cargo test -p credscrl cred`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "credscrl: CRED's screens, iris ramps and classic frame, hashed against
  the port".

### Task 4: ENDSCRL, the text, the row table and the classic frame

**Files:**
- Create: `effects/credscrl/src/endscrl.rs`.
- Test: unit tests in `endscrl.rs`.

**Interfaces:**
- `endscrl::read_text_mode(file: &[u8], buffer: &mut [u8]) -> usize` (the port's, verbatim) and
  `endscrl::line_rows(textline: &[u8]) -> i32`.
- `endscrl::Line { pub chars: Vec<u8>, pub tstart: i32, pub start_row: usize, pub rows: usize }`.
- `endscrl::Scroller { pub lines: Vec<Line> /* through the % line */, pub rows: Vec<[u8; 640]> /* 11,507 rendered rows */, pub metrics: Metrics, pub raster: Vec<u8>, pub last_ink_row: usize }`
  and `Scroller::new() -> anyhow::Result<Scroller>`.
  - It replays the port's `read_line` (the `textline` reuse, `chars = 0` for `[`) and
    `render_line` (the four-plane XOR folded back to values) per row.
  - It refuses a control line of 0 rows.
- `endscrl::END_TICK = 22967` (the `%` step), `endscrl::FADE_TICKS = 64`,
  `endscrl::BLANK_TICKS = 20`, `endscrl::TICKS = 23052`.
- `endscrl::steps(tick: i64) -> i64`: 0 for tick < 3, else ⌊(tick − 1)/2⌋, frozen at 11,483 from
  22,967.
- `endscrl::smooth_steps(t: f64) -> f64` = 0 for t ≤ 2, t − 2 on [2, 3], then (t − 1)/2; frozen at
  11,483. Continuous; black through t = 2.
- `endscrl::rate(height_rows: f64) -> f64` = (H + last_ink_row − 1)/(last_ink_row + 400 − 1) =
  (H + 10773)/11173. Compute it from `last_ink_row`.
- `endscrl::distance(g: f64, s: f64, v: f64) -> f64` = 1 + v·(s − 1) − g. Classic uses
  `⌊1 + v·(n − 1)⌋ − g`.
- `endscrl::classic_frame(&Scroller, tick: i64) -> Vec<u8>` gives 640 × 400 indices at 4:3: row j
  shows `rows[n − 400 + j]` when that index is in range, else 0.

- [ ] **Step 1: Write the failing tests:**
  - `the_text_is_read_in_text_mode`: 5,599 bytes kept; the file ends `\r\n`.
  - `the_line_table`:
    - 538 lines through the `%` (index 537); its start row is 11,482; 11,507 rows in all;
    - the control counts: 135 × 12, 14 × 10, 8 × 15, 6 × 42 (`[8`);
    - line 18 (`[15`, under "Canada") draws nothing for 15 rows;
    - 267 lines have ink, and there are 4,034 inked glyph instances;
    - the widest line is 592 (line 367), and ink spans columns 23–612;
    - the last ink row is 10,774.
  - `steps`: (2 → 0), (3, 4 → 1), (5 → 2), (100 → 49), (183 → 91), (1000 → 499),
    (22350 → 11174), (22351 → 11175), (22967 and every later tick → 11483); `smooth_steps` 0 at 0 and 2, 0.5 at 2.5, 1 at 3, 1.5 at 4, 11483 from 22967.
  - `the_classic_frame_hashes_to_the_ports_idx` (sha2): every ENDSCRL row of spec §5's table,
    plus the black hash at 22,351, 22,967, 23,031 and 23,051. Widened through the grey DAC
    (0, 20, 40, 60, …), `.rgb` at 3, 1000, 5000 and 22,350.
  - `the_rate`: `rate(400.0) == 1.0`; `rate(888.888…)` ≈ 1.043756. For H in {400, 600, 888.9,
    1500}, row 0 is first visible (d > 0) at classic step 1 (tick 3). Row 10,774's d first
    exceeds H at step 11,175 (tick 22,351), within one step in classic for non-integer v.
- [ ] **Step 2:** Run `cargo test -p credscrl endscrl`. Expected: FAIL.
- [ ] **Step 3: Implement** (adapt the port's `endscrl.rs`; note it in the file).
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "credscrl: ENDSCRL's text, row table and classic frame, hashed against
  the port".

### Task 5: the glyph atlases, from `srr-text`

**Files:**
- Create: `effects/credscrl/src/glyphs.rs`.
- Modify: `effects/credscrl/Cargo.toml` (`srr-text.workspace = true`, if Task 2 has not added it).
- Test: unit tests in `glyphs.rs`.

**Interfaces** (the builder is `crates/srr-text`, created by ALKU: ALKU spec §4.7.1, ruling CS3):
- `glyphs::cred_font(&Credits, chars: &[u8]) -> srr_text::Font`: pixel (1.0, 0.6); per character
  `Glyph { ch, width: fonaw, rows: 30, coverage: v/9 }` from font rows 0–29 at `fonap`.
- `glyphs::endscrl_font(&Scroller, chars: &[u8]) -> srr_text::Font`: pixel (1.0, 1.2); rows 0–20,
  coverage v/3. Characters of width 0 and the blank are left out.
- The atlases are `srr_text::build(&font)` (R16Float texel bits, `cells: [Option<Cell>; 256]`,
  srr-text's pad rule `⌈2/pixel⌉ + 1` source pixels a side: CRED 3 × 5, ENDSCRL 3 × 3). No
  distance-field code lives in `credscrl`.

- [ ] **Step 1: Write the failing tests** (`srr_text::mask_stats`, against `sdfcheck.py`):
  - `cred_masks_keep_the_ink`: over the 47 CRED glyphs, Σ area/Σ c = 1.0007 ± 0.002; per glyph
    0.80–1.02; worst cell 0.444 ± 0.01.
  - `endscrl_masks_keep_the_ink`: over the 70 inked glyphs the text uses, 1.0028 ± 0.002; per
    glyph 0.94–1.03; worst cell 0.333 ± 0.01.
  - `the_atlases_hold_every_glyph_once`: CRED 47 cells, ENDSCRL 70; the pads are 3 × 5 and
    3 × 3; the atlas is ≤ 4096 in each dimension; at the centre of a full-ink cell (CRED value 9,
    ENDSCRL 3) the field is < −0.2.
- [ ] **Step 2:** Run `cargo test -p credscrl glyphs`. Expected: FAIL.
- [ ] **Step 3: Implement.** If `crates/srr-text` is missing (ALKU not landed), stop and report:
  do not reimplement it here.
- [ ] **Step 4:** Run the tests and the gate. Report the build time of both atlases in release and
  debug: it runs in `prepare`.
- [ ] **Step 5: Commit:** "credscrl: CRED and ENDSCRL glyph atlases through srr-text".

### Task 6: the passes and the goldens

**Files:**
- Create: `effects/credscrl/src/{pass.rs,credscrl.wgsl}`.
- Create: `effects/credscrl/tests/credscrl_golden.rs`.
- Create: 32 PNGs under `tests/golden/`:
  - `cred-{50,200,330,3417}-{smooth,classic}-{320x180,180x320}.png`;
  - `endscrl-{183,1000,5000,21900}-{smooth,classic}-{320x180,180x320}.png`.

**Interfaces:**
- `pass::cred_transform(frame: &Framing) -> [f32; 4]`: `fit_inside(256, 240)` about (160, 120),
  output pixel → units. `pass::endscrl_transform(frame) -> [f32; 4]`: `fit_inside(600, 480)` about
  (320, 240), with the bottom edge at row 400 (units 480) in every shape. The output's height in
  rows is H.
- `pass::CredPass::new(gpu, &Credits)`:
  - uploads the 21 pictures and caption planes (the even logical lines 0–198 of each caption
    memory, 320 × 100 × 21, `R8Uint` arrays) and the 21 palettes;
  - builds the CRED atlas and one instance list per screen;
  - `draw(gpu, enc, target, &State, &Framing, Style)`.
- `pass::EndscrlPass::new(gpu, &Scroller)`:
  - uploads the rows 2-bit packed (40 `u32` a row);
  - builds the ENDSCRL atlas and the instances (pen x, global row, glyph);
  - `draw(gpu, enc, target, steps: f64, &Framing, Style)`. The CPU picks the visible instance
    range by binary search over line start rows.
- WGSL, single sample, into `target.view`:
  - `vs_glyph`/`fs_glyph` write α = clamp(0.5 − d/fwidth(d), 0, 1) with blend `Max` into an
    `R16Float` coverage target (created lazily at the output size).
  - `fs_composite`, CRED classic: cell (⌊x⌋, ⌊y/1.2⌋); the picture at ⌊dx·k_x⌋; the caption
    rows shifted ⌊rise·k_y⌋; the DAC; `v/63` decoded.
  - `fs_composite`, CRED smooth:
    - the picture with the de-ringed Catmull-Rom (taps clamped to the picture), times its
      analytic rectangle coverage;
    - plus coverage × 63/63 in display units;
    - decoded.
  - `fs_composite`, ENDSCRL classic: at output row y_rows (from the top), the row
    `g = ⌊1 + v·(n − 1)⌋ − ⌈H − y_rows⌉` (so y_rows in [399, 400) is d = 1 at 4:3), column ⌊x⌋,
    through the grey DAC.
  - `fs_composite`, ENDSCRL smooth: coverage × 60/63, decoded.

- [ ] **Step 1: Write the failing tests** in `tests/credscrl_golden.rs` (pattern: TECHNO's
  `techno_golden.rs`, 4-sample target):
  - `the_goldens`: the 32 frames of the file list, bless and look at each against the port's dump
    at the same tick.
  - `classic_cells_are_the_cpu_frame`:
    - CRED at 1600×1200, ticks 50, 330, 3417: the pixel at each cell centre ((x + 0.5)·5,
      (r + 0.5)·6) is the CPU frame's DAC colour, encoded as the tonemap does, within 1/255;
    - ENDSCRL at 1920×1440 (3 × 3.6), ticks 1000 and 5000: the same.
  - `the_black_ticks_are_black`, both styles, 320×180 and 180×320: all pixels 0 at CRED 0, 1, 2,
    3, 7260–7263 (screen 21's τ 0–3) and 7622; ENDSCRL 0, 1, 2, 22351, 22967, 23051.
  - `portrait_recomposes`:
    - ENDSCRL 9:16 (180×320, both styles) at 5000 has ink above output row (H − 400)/H × 320;
    - CRED 9:16 at 200 has ink only between 15% and 85% of the height, and some in the top half
      (the picture).
- [ ] **Step 2:** Run `cargo test -p credscrl --test credscrl_golden`. Expected: FAIL.
- [ ] **Step 3: Implement**, then bless with `SRR_BLESS=1` and check every PNG by eye.
- [ ] **Step 4:** Run the tests and the gate. Expected: pass.
- [ ] **Step 5: Commit:** "credscrl: the glyph and composite passes, with goldens".

### Task 7: the effects and the registry entries

**Files:**
- Create: `effects/credscrl/src/effect.rs`.
- Modify:
  - `effects/credscrl/src/lib.rs`;
  - `bins/remastered/Cargo.toml` (`credscrl.workspace = true`);
  - `bins/remastered/src/registry.rs`;
  - `bins/remastered/src/assets.rs`, if `MUSIC0` is absent.
- Test: `effects/credscrl/tests/effect.rs`; unit tests in `registry.rs` and `assets.rs`.

**Interfaces:**
- `credscrl::Cred::new(style)` and `credscrl::Endscrl::new(style)`, each `impl Effect<Gpu>`:
  - `duration()` = `Time::from_ticks(7623.0)` and `Time::from_ticks(23052.0)`;
  - `name()` = `"cred"`, `"endscrl"`;
  - `prepare` builds `Credits`/`Scroller`, the atlas and the pass once;
  - `render` records and submits its own encoder and draws into `view` (any sample count);
  - classic uses `⌊t⌋`, smooth uses t;
  - after the end the last frame (black) holds.
- Two `EffectEntry`s appended to `registry::EFFECTS`:
  - `cred`, `"CRED - credits"`, `srr_music::CRED_START`;
  - `endscrl`, `"ENDSCRL - end scroller"`, `srr_music::ENDSCRL_START`.
- `assets.rs`, if missing: `pub static MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");`
  and `"MUSIC0" => Some(MUSIC0)` in `module`. Its test asserts `MUSIC0.len() == 391_312`.
- **The unknown-name test.** Change `an_unknown_part_lists_the_names` to `find("vaultgrid")`,
  which no plan registers. Then grep `bins/` for test uses of names that are now registered.

- [ ] **Step 1: Write the failing tests:**
  - `the_effects_are_named_and_timed`: the names; durations 7623/70.086 and 23052/70.086 s.
  - `rendering_is_a_pure_function_of_time`, at 320×180 and 180×320 (4-sample target):
    - CRED tick 3300.5 on a fresh effect equals 3300.5 after rendering 0, 200 and 7000 first;
    - ENDSCRL 5000.5 after 0, 22000 and 100.
  - `after_the_end_the_last_frame_holds`: duration − 0.1 tick, the duration and 100,000 ticks give
    equal (black) frames.
  - `the_effects_draw_the_pass_goldens`: CRED 200 and ENDSCRL 1000 through `Effect::render`,
    both styles at 320×180, match their pass goldens.
  - In `registry.rs`:
    - `cred`: MUSIC0, order 18, skip 4517, pre-roll 0, no fade;
    - `endscrl`: MUSIC0, 18, 12140, 0, fade from 22,968;
    - `make(..).name()`;
    - `find("vaultgrid")` errs and lists every name.
- [ ] **Step 2:** Run `cargo test -p credscrl --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then by hand:
  - `cargo run --release -p remastered -- --part cred`, and `endscrl`, again with
    `--aspect 9:16` and `--style classic`: each plays with its music on WSLg. Note ENDSCRL's
    start-up delay, the 12,140-poll skip, in the report.
  - `SRR_EXPORT_LIMIT=12 cargo run --release -p remastered -- --part cred --export out/cred.mp4 --size 3840x2160 --fps 120`,
    and 2160x3840.
  - The whole ENDSCRL at 1920x1080, `--fps 60`: the end is black from 318.91 s, the music fades
    327.71–328.61 s, and it is silent after 328.63 s.
  - Extract a frame of each and read it.
  - Optional: compare the export's WAV with the port's
    `--block 4 --sound-quality enhanced --audio-dump` (the fade's shape, and silence from ENDSCRL
    tick 23,032).
  - Cues to see:
    - CRED: screen 1's picture first visible at tick 4 (0.057 s); held 1.47–4.32 s (ticks
      103–303); screen 2 from 5.18 s (363); end 108.77 s.
    - ENDSCRL: the first line enters at 0.04 s (tick 3); "Second Reality" leaves the top at
      318.91 s (22,351); the `%` at 327.70 s; end 328.91 s.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 5: Commit:** "credscrl: the CRED and ENDSCRL effects and their registry entries".

### Task 8: README, spec and rulings

**Files:**
- Modify: `README.md`. The intro's effect list and the `--part NAME` list gain `cred` and
  `endscrl`, keeping whatever earlier merges added. Add one line under Running: ENDSCRL ends the
  way the demo does: its 84-tick exit stage is a 0.913 s music fade, then 0.285 s of silence.
- Move: the spec and this plan from `.superpowers/drafts/` to `docs/superpowers/specs/` and
  `docs/superpowers/plans/`, with the spec's status updated to "implemented".
- Create: `docs/superpowers/rulings/2026-11-02-credscrl.md`. It holds the accepted rulings (spec
  §7) and any rulings and deferred minors from the build, in the existing files' format.

- [ ] **Step 1:** Edit. Check the README lists keep one line style.
- [ ] **Step 2:** Run the gate (docs only, but `cargo test` must still pass).
- [ ] **Step 3: Commit:** "Docs: CRED and ENDSCRL in the README; their spec, plan and rulings".
