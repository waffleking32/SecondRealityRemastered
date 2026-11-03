# Remastered LOGOS (BEGLOGO, JPLOGO, ENDLOGO) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add the three picture parts to the player, live and exported, at any shape and refresh
rate, in `smooth` and `classic`, on the demo's music: `beglogo` (the title out of white),
`jplogo` (the jelly picture) and `endlogo` (the Future Crew logo, in from white and out to black).

**Architecture:** One effect crate, `effects/logos`, shared by three registry effects:
- CPU modules:
  - `picture`: the three embedded pictures, their decode, palettes, backgrounds and boxes;
  - `fade`: BEGLOGO's and ENDLOGO's palette at a tick, classic (integer) and smooth (real);
  - `jelly`: JPLOGO's spring tables, entry, the classic `doit` replay with the palimpsest over
    rows −160..399, and the smooth state;
  - `timeline`: a tick to a `LogoState` per part;
- one WGSL module, one full-screen pass with a picture mode and a jelly mode;
- `effect::Logo` with a `Kind { Beg, Jp, End }`, constructed by `Logo::beglogo(style)` etc.
- `srr-music` gains `BEGLOGO_START`, `JPLOGO_START`, `ENDLOGO_START`; `bins/remastered` three
  registry entries.

Each effect is a pure function of `Time` and `Framing`. The replay runs once, in `Jelly::new`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`); `sha2` (already a pinned workspace
dev-dependency) for the port-hash tests. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-logos-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick, §4 every formula, §7 the rulings. Read it with this
plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`,
`bins/secondreality/src/parts/`: `logo.rs`, `beglogo.rs`, `endlogo.rs`, `jplogo.rs`,
`sin1024.rs`; `shell/music.rs`. MIT, same author: CPU code and unit tests may be adapted; note
the port file in each adapted file.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test and say so in the commit message. Every value below was measured on 2026-11-02
from the port's release binary (`--part beglogo|jplogo|endlogo` and `--block 1|3|4`, `--headless
--no-audio --dump-frames … --positions …`), or from Python models that reproduce its dumps byte
for byte (`~/.cache/srr-scratch/logos/py/{fade,jpcheck,jp}.py`).

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, branch `main`, remote `origin`
  (private). Push, merge and tag only with the user's explicit go-ahead.
- **Git dependencies:** `{ git = "https://github.com/waffleking32/SecondRealityRust", tag = "v2026-10-31.0" }`
  for `sr-audio`, `sr-assets`, `sr-engine` (HTTPS).
- **Versions:** pin every direct dependency with `=x.y.z` in `[workspace.dependencies]`; commit
  `Cargo.lock`.
- **Music:** `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz,
  stereo, never altered.
- **Original tick rate:** `TICK_HZ = 70.086` (`f64`). Cues stay integer ticks.
- **Never spin-wait.** Block on vsync, channels or condvars.
- **Building:** one build at a time (shared `target/`). No git worktrees.
- **Gate before each commit that touches code:** `cargo test --workspace` (0 failures, 0
  warnings); `cargo clippy --workspace --all-targets -- -D warnings`, and again with `--release`.
- **Formatting:** `cargo fmt`.
- **Commit trailer:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **GPU tests** need an adapter (Dozen here, lavapipe in CI). With none: print
  `skipped: no adapter` and return, unless `SRR_REQUIRE_GPU=1`.
- **Golden images:** PNGs under `tests/golden/`; `SRR_BLESS=1` rewrites them; pass when ≤ 0.5% of
  pixels differ by more than 3/255 in any channel.
- **Order with the other drafts.** This plan depends on none of them, but:
  - `ENDLOGO_START`'s skip (3909) assumes U2E's `U2E_START` as drafted (pre-roll 10, its 3,899
    ticks). If U2E has landed with a different pre-roll or duration, recompute the skip as
    `pre_roll + duration` and re-run the anchor search; the anchors in Task 1 stay authoritative.
  - `MUSIC0`: if `srr-music`'s tests or `bins/remastered/src/assets.rs` do not yet have it
    (U2E/U2A add it), add it as described in Tasks 1 and 5.
  - The registry's unknown-part test: Task 5 switches it to `"alku"`, which no plan registers.

## Review Focus

1. **Port tick numbering.** BEGLOGO tick n = `--part` boot 404 + n = block-1 boot 7885 + n;
   ENDLOGO tick n = block-4 boot 4317 + n (not the `--part` run, which is 200 ticks longer);
   JPLOGO tick n = the `--part` frame n. Fade steps: BEGLOGO c = T − 42; ENDLOGO c = T − 47 and
   the fade-out c = 63 − (T − 543). Tasks 2–3.
2. **C integer maths** in JPLOGO: 16-bit wraps in the spring (`wrap16`), truncating division in
   `/8`, `*7/8`, the interpolation's `/3`, `/16`, `b`'s and `a`'s formulas, `xsc`; `zoom_row`'s
   unsigned clamp. The idx-hash tests at 13 ticks pin it. Task 3.
3. **The palimpsest.** A row is redrawn only when its `(b, a)` differs from what it last drew,
   and clearing does not reset that. Tick 435 differs from an always-redraw model by 185 pixels;
   its hash is the test. Task 3.
4. **Colour order.** Fades in 6-bit display units, then `/63` and `srgb_decode`; smooth weights
   decoded taps; the de-ring clamp applies to the weighted linear result. Task 4.
5. **Hard cuts and continuity.** Classic is whole ticks everywhere. Smooth never snaps: BEGLOGO
   and ENDLOGO fades are clamped ramps; JPLOGO 84→85 is linear; the entry's closed form meets 0 at
   ≈ 82.98 and holds. Tasks 2–3.
6. **Seeking and export determinism.** `Timeline::at` must not depend on earlier calls. Task 5.

---

### Task 1: the three music Starts and their anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces, re-exported from `srr_music`:
  - `pub const BEGLOGO_START: Start = Start { song: "MUSIC0", order: 0, skip: 7485, pre_roll: 0, tick_offset: <found> }`.
    Comment: block 1 plays BEGLOGO over PAM's MUSIC0, first polled at frame 400 and not restarted
    before GLENZ, so tick 0 (boot 7885) is 7,485 polls in (spec §3.1, ruling BL1); the port's
    `--part beglogo` (block 2, MUSIC1 from 0) is not used.
  - `pub const JPLOGO_START: Start = Start { song: "MUSIC1", order: 96, skip: 0, pre_roll: 483, tick_offset: <found> }`.
    Comment: the port's `music_for_part("jplogo")` and `MUSIC_PRE_ROLL`, fitted to the original's
    trace; it overflows the ring, as TECHNO's; no skip, the block-3 chain is 11 ticks later (§3.3,
    JL1).
  - `pub const ENDLOGO_START: Start = Start { song: "MUSIC0", order: 18, skip: 3909, pre_roll: 0, tick_offset: <found> }`.
    Comment: U2E's music continued: its 10 pre-polls plus its 3,899 ticks (blocks 1–4; §3.2,
    EL1); `--part endlogo` (`SECOND 5`) is not used.
- If no `const MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");` exists in the
  tests module, add it (391,312 bytes).

- [ ] **Step 1: Write the failing tests:**

```rust
// `--block 1` positions (measured 2026-11-02): BEGLOGO tick = boot − 7885.
const BEGLOGO_ANCHORS: [(i64, (u8, u8)); 9] = [
    (2, (13, 21)), (3, (13, 22)), (11, (13, 22)), (12, (13, 23)),
    (125, (13, 35)), (126, (14, 0)), (169, (14, 4)), (170, (14, 5)), (171, (14, 5)),
];
// `--part jplogo` positions: the frame index.
const JPLOGO_ANCHORS: [(i64, (u8, u8)); 13] = [
    (2, (96, 58)), (3, (96, 59)), (43, (96, 63)), (44, (98, 0)),
    (75, (98, 3)), (76, (98, 4)), (431, (98, 47)), (432, (98, 48)),
    (602, (98, 48)), (603, (98, 49)), (773, (98, 49)), (774, (98, 50)), (784, (98, 50)),
];
// `--block 4` positions: ENDLOGO tick = boot − 4317 (`--block 3` agrees from 21331).
const ENDLOGO_ANCHORS: [(i64, (u8, u8)); 11] = [
    (5, (25, 21)), (6, (25, 22)), (14, (25, 22)), (15, (25, 23)),
    (373, (25, 63)), (374, (26, 0)), (539, (26, 48)), (540, (26, 49)),
    (601, (26, 55)), (602, (26, 56)), (607, (26, 56)),
];
fn check(module: &[u8], start: &Start, anchors: &[(i64, (u8, u8))]) {
    let mut m = Music::new(module, start).unwrap();
    for &(tick, pos) in anchors {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn beglogo_ticks_publish_block_ones_positions() { check(MUSIC0, &BEGLOGO_START, &BEGLOGO_ANCHORS) }
#[test] fn jplogo_ticks_publish_the_ports_positions() { check(MUSIC1, &JPLOGO_START, &JPLOGO_ANCHORS) }
#[test] fn endlogo_ticks_publish_block_fours_positions() { check(MUSIC0, &ENDLOGO_START, &ENDLOGO_ANCHORS) }
#[test] fn the_endlogo_cue_is_musplus_minus_fifteen_at_540() {
    let mut m = Music::new(MUSIC0, &ENDLOGO_START).unwrap();
    while m.effect_tick() < 539 {
        assert!(m.musplus() <= -16, "gate would open at {}", m.effect_tick());
        m.poll();
    }
    assert_eq!(m.musplus(), -16);
    m.poll();
    assert_eq!(m.musplus(), -15);
}
#[test] fn the_jplogo_gate_is_open_before_doit() {
    let mut m = Music::new(MUSIC1, &JPLOGO_START).unwrap();
    while m.effect_tick() < 75 { m.poll(); }
    assert_eq!(m.musplus(), 3);
    m.poll();
    assert_eq!(m.musplus(), 4); // tick 76; doit's first tick is 85
}
```

  Also `the_jplogo_pre_roll_fills_the_ring`, in the pattern of `the_minvball_pre_roll_fills_the_ring`:
  after `Music::new(MUSIC1, &JPLOGO_START)`, draining gives exactly `Player::ring_capacity()`
  samples.
- [ ] **Step 2:** Run `cargo test -p srr-music logo`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find each `tick_offset`, with `skip` and `pre_roll` fixed:
  BEGLOGO and ENDLOGO over 0..=20 (expect 1, 1), JPLOGO over 470..=500 (expect 484). Take the one
  value under which every anchor holds. If none fits, stop and report; do not loosen the tests or
  move a skip.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass. Note the debug
  test time of the two skips (7,485 and 3,909 polls) in the report.
- [ ] **Step 5: Commit:** "srr-music: BEGLOGO, JPLOGO and ENDLOGO starts, pinned to the port's
  per-tick rows".

### Task 2: `effects/logos`, the pictures and the fades

**Files:**
- Create:
  - `assets/BEG/SRTITLE.UP`, `assets/END/PIC.UH`, `assets/JPLOGO/ICEKNGDM.UP`, copied byte for
    byte from the port's `assets/`, and their `assets/PROVENANCE.md` rows:
    - `assets/BEG/SRTITLE.UP` `ad251af7b501dd6e24637bd0768dd24070380361369ede32d74f071b67ece28d`;
    - `assets/END/PIC.UH` `551b7e733ad9ae56e9fae3157fddad470b5561320c970e79d5eac5d6c4a1066f`;
    - `assets/JPLOGO/ICEKNGDM.UP` `d24f095d95659a2ee38460644c8efa6bc172897d8206e20e1b50382757570ab6`;
  - `effects/logos/Cargo.toml` (anyhow, sr-assets, srr-core, srr-gpu, wgpu, bytemuck; dev:
    sha2), `effects/logos/src/{lib.rs,picture.rs,fade.rs}`.
- Modify: root `Cargo.toml` (`logos = { path = "effects/logos" }` in `[workspace.dependencies]`).
- Test: unit tests in `picture.rs` and `fade.rs`.

**Interfaces:**
- `picture::Picture { pub width: usize, pub height: usize, pub pixels: Vec<u8>, pub palette: [[u8; 3]; 256], pub background: u8 }`
  (adapted from TECHNO's `troll::Picture` and the port's `logo::load_picture`).
- `picture::beglogo() -> anyhow::Result<Picture>`: `SRTITLE.UP` via `sr_assets::load_any`,
  checked 320×400, `background` 1.
- `picture::endlogo() -> anyhow::Result<Picture>`: `PIC.UH`, `background` 0.
- `picture::jplogo_strip() -> anyhow::Result<Picture>`: 185×400, adapted from `Jplogo::read_rows`
  and `palette_upload`: columns 70–253, 0 → 64, byte 184 = 65; palette entries 0–169 from the
  file with 64 black, entry 170 = (r, g, 0), 171–255 black; `background` 0.
- `picture::painted_box(p: &Picture) -> (usize, usize, usize, usize)`: first/last column and row
  holding a non-background index.
- `fade::Part { Beg, End }`; `fade::classic(part, pic: &Picture, tick: i64) -> [[u8; 3]; 256]` and
  `fade::smooth_c(part, t: f64) -> FadeC` (a `{ kind: In | Out | White | Black | Held, c: f64 }`)
  per spec §4.3–4.4; `fade::apply(kind, c, v: f64) -> f64`: `((128 − c)·63 + v·c)/128` in,
  `v·c/64` out (classic floors the same expressions).
- `fade::widen(v: u8) -> u8 = (v·259 + 33) >> 6` (test helper; the port's dump widening).

- [ ] **Step 1: Write the failing tests:**
  - `the_pictures_are_the_ports`: SHA-256 of `beglogo().pixels` =
    `e10481c71b2ac341c8424a071e59c0a5c652c0517687f0c1f7d6817d5c004b08`; of `endlogo().pixels` =
    `c0e0e259e96dfffd984763818a7891c6af610bdcd8e282375a10336c6637b03c` (the port's held `.idx`).
  - `the_backgrounds_and_boxes`: BEGLOGO index 1 is (63,63,63), 72,570 pixels; painted box
    (0, 317, 28, 379); the non-background edge pixels are exactly (0,213), (0,216), (0,217), index
    71 = (60,62,63). ENDLOGO index 0 is (0,0,0), 72,501 pixels, every edge pixel 0, box
    (12, 305, 72, 364).
  - `the_strip_is_the_crop`: 185×400; every row ends in 65; no 0 in columns 0–183; entry 64 black,
    65 (63,63,63), 0 (0,0,0), 1 (9,9,11); the strip equals `frame_000084.idx` columns 68–252 (by
    hash of the 185×400 bytes: compute it in the test from a 320×400 layout at x 68 with zeros
    elsewhere, and compare with `201e9833044ab30a3d299ca63e055b8e5259fbae66205f5b158c4eb0e3659a6b`).
  - `classic_dacs_hash_to_the_ports_rgb`: render `widen(classic(part, pic, T)[index])` for each
    pixel as 320×400×3 bytes, SHA-256:
    - BEGLOGO T 0 → `857891706b1698637cb83d2e7a6e005c5af26909187cc1426195a088fd1e2561` (white);
      43 → `b6fe147d33fe708952b81e31cf004141fe9c430791740de7e01bcc6f44c7c31b`;
      45 → `54b03e8ed440c42c8fc577e08e72602f8ea93676be72b3d3c7e888b2c94617dc`;
      100 → `f429fbb98b97f06d82330b9274f4fdb8bb003963e38adb19e02aacfe9c81261d`;
      170 → `cbdc67eba977d5a58f09e5e14cfd04f04acdee716304ec3f15b830142cae1abc`;
    - ENDLOGO T 48 → `b3bb52bd3a8a56ab930d5f54307dfeaa67952b525051e4034bd75732bc8d6a0e`;
      96 → `fb8fbf2a4401b08668adcc0edf890a46bf30e559649ec46ccf1c9823ce0f3a21`;
      175 → `f2514b291f572e3dbd028cadd7b2795be972740b5466f8520b5b8da468ace94d`;
      543 → `08148ee7e3a0a3a727e9af8f4d776b64b18afd0858ed2b0fb75f6cd2d7bb003b`;
      576 → `755f474763bf19617724d92a227e7b04df4cbee908366571c53c3c7753c0d670`;
      605 → `fec9afb531a8e036eba1d81651896e1b2c1f78b0234dbadc8e7549563f09407b` (black).
  - `the_fade_boundaries`: BEGLOGO classic 41 and 42 are all white, 43 is not, 170 equals 171
    equals the picture palette; ENDLOGO 46/47 white, 48 not, 175 = 542 = the palette, 543 ≠ 542,
    605–607 black. Smooth: BEGLOGO c(42.0) 0, c(106.5) 64.5, c(170.0) 128; ENDLOGO out c(542.0) 64
    (equal to the held palette), c(574.0) 32, c(606.0) 0.
- [ ] **Step 2:** Run `cargo test -p logos`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate.
- [ ] **Step 5: Commit:** "logos: the three pictures and the white fades, hashed against the port".

### Task 3: JPLOGO's jelly, classic replay and smooth state

**Files:**
- Create: `effects/logos/src/{jelly.rs,sin1024.rs,timeline.rs}`
- Test: unit tests in `jelly.rs` and `timeline.rs`

**Interfaces:**
- `sin1024::SIN1024: [i16; 1024]`: the port's common table with `[256] = 255`, `[768] = -255`.
- In `jelly` (adapted from the port's `jplogo.rs`):
  - `spring_tables() -> ([i16; 200], [i16; 200])`, `interpolate_800(..) -> ([i32; 800], [i32; 800])`,
    `entry_scrolls() -> Vec<u16>` (83 entries);
  - `pub const ROW_MIN: i32 = -160; pub const ROWS: usize = 560;`
  - `Row { Black, Drawn { b: i16, a: i16 } }`;
  - `Jelly::new() -> Jelly`: runs the `doit` replay over rows −160..399 once (counter 1..=700,
    freeze after 511, the guard per row) and keeps each counter's 560-row table (700 × 560 entries,
    `[i16; 2]` each, about 1.6 MB);
  - `Jelly::entry_offset(tick: i64, k: f64) -> Option<i32>`: `Some(⌊s·k⌋)` for ticks 0–84 (s =
    400, the 83 scrolls, 0), `None` for doit ticks. During the entry the shader maps any output
    row r analytically to memory row `r + ⌊s·k⌋` at scale 184, black outside 0–399 (spec §4.5), so
    the whole 9:16 output (rows −311..399) is covered;
  - `Jelly::classic_rows(&self, tick: i64) -> &[[i16; 2]]`: doit ticks only (T ≥ 85): counter
    `min(T − 84, 700)`'s table for rows −160..399 (y1 ≥ −132); black is `(−1, 0)`;
  - `zoom_byte(strip_row: &[u8], a: i32, x: i32) -> u8`: `zoom_row`'s per-pixel model, with its
    clamps and the 32–287 window;
  - `classic_indices(&self, strip: &Picture, tick: i64) -> Vec<u8>`: 320×400 at k = 1 (the oracle);
  - `Smooth { y1: f64, y2: f64, s: f64 }` and `Jelly::smooth(&self, t: f64) -> Smooth` (spec §4.5:
    the closed-form entry, linear 84→85, the spring at f/4 in 1/16 rows from `fy1`/`fy2`).
- In `timeline`: `LogoState` enum — `Picture { fade: FadeC or classic DAC }` for BEGLOGO/ENDLOGO,
  `Jelly { classic rows or smooth state }` — and `Timeline::at(kind, ticks: f64, style)`;
  `DURATION_TICKS`: BEGLOGO 172, JPLOGO 785, ENDLOGO 608; `at` clamps to the last whole tick
  (171, 784, 607).

- [ ] **Step 1: Write the failing tests:**
  - `the_spring_is_the_sources`: `fy1[..6] == [500, 885, 1172, 1323, 1317, 1153]`,
    `fy2[..6] == [6368, 6370, 6354, 6338, 6322, 6306]`, `fy1[95..]` all 0, `fy2[95..]` all 6400;
    over counters 1..=511 (`t/16` truncating): min y1 −132 at 91 (y2 303), max y1 82 at 11,
    smallest height 313 at 13, largest 440 at 43; the first counter from which every state is
    (0, 400) is 379; `t1[1..4]/16 == [39, 47, 55]`, `t2[1..4]/16 == [398, 398, 398]`.
  - `the_entry_walks_83_rows`: first four `[399, 397, 396, 395]`, last four `[23, 15, 6, 0]`.
  - `the_widths_stay_in_164_224`: over counters 1..=511 every in-range row's `a` is in 164..=224.
  - `classic_frames_hash_to_the_ports`: SHA-256 of `classic_indices(strip, T)`:
    - 0 `eec19bc6af0b3b6dfb97a08782c65f4bb3c3203e789a015d2008b0d689ad08be`
    - 1 `1c4c76c02fc2cf5de3f1958ff774dc0b46355be03d947b910b68996e136d057d`
    - 40 `cc4e3540cb0d7970dfe6111e5c9045f8c9b33538034c2bd04c1d158060832307`
    - 84 `201e9833044ab30a3d299ca63e055b8e5259fbae66205f5b158c4eb0e3659a6b`
    - 85 `761ea8d923bb1fd2f83c81532e14559a8fd7897453d763b5ba46a003fcd2aec3`
    - 100 `4db7d5aae50691cb3b211a057c6b9fa2280332d5b69cd6e9ded4e69088c3402f`
    - 150 `f610b10d8215994e590d4fc7f8e3f086f49b99e284cd455d23021a93c94eb609`
    - 235 `4017c3d60fc4cfe4744be167df7aabb409a48947dd6bbb214c25c9322ed253ce`
    - 300 `0c777a1e79c34e1adec476945fcad0ecd06922d03bfa45e8f0d9c5f7fcea48b9`
    - 378 `2ce2acc5821580568cf1b9e35a28ac59a52775c924c5f8a6b8b79cad9af107e3`
    - 435 `afff3551ed37573bb8771cb312280b9b620b3cc55e50e2c13e5fd5efb1b59615` (palimpsest)
    - 462 `954ee2eb0768812402041b5c886bf458e200a6daf7211bbbdd41de38bf3a1a75`
    - 635 `201e9833044ab30a3d299ca63e055b8e5259fbae66205f5b158c4eb0e3659a6b` (= 84)

    These are the port's `jplogo_000T.idx` dumps.
  - `the_guard_is_a_palimpsest`: with the guard disabled (a test-only flag), tick 435 differs in
    185 pixels and tick 210 in 925; ticks 85–108 and 445–784 are equal.
  - `the_extra_rows_fly_above`: at counter 91 (tick 175), rows −132..−1 are `Drawn` (drawn or
    guarded) and row −133 is `Black`; at tick 463 every row below 0 is `Black`; rows 0–399 of
    `classic_rows` give `classic_indices` at every tick 85..=784.
  - `the_entry_offsets`: `entry_offset(0, 1.0) == Some(400)`, `(1, 1.0) == Some(399)`,
    `(83, 1.0) == Some(0)`, `(84, 1.0) == Some(0)`, `(40, 1.778)` is `⌊scroll[39]·1.778⌋`,
    `(85, k) == None`.
  - `smooth_is_continuous`: `smooth(0.0).s == 400`, `smooth(1.0).s == 399`, `smooth(82.0).s` ≈
    6.656, `smooth(83.0).s == 0`; `smooth(84.0)` is (0, 400); `smooth(84.5)` is halfway to
    `smooth(85.0)`; `smooth(85.0).y1 == (500 + 0.25·385)/16` (37.265…); `smooth(463.0)` is (0, 400).
  - `timeline_boundaries`: for each kind, `at` at the §3 boundaries (BEGLOGO 41/42/170/171,
    ENDLOGO 46/47/175/542/543/606/607, JPLOGO 0/1/83/84/85/462/463/784) gives the expected state
    in both styles; `at(10_000.0)` equals `at(last)`.
- [ ] **Step 2:** Run `cargo test -p logos`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate.
- [ ] **Step 5: Commit:** "logos: JPLOGO's spring, entry and palimpsest replay, hashed against the
  port".

### Task 4: the full-screen pass

**Files:**
- Create: `effects/logos/src/{pass.rs,logos.wgsl}`
- Test: `effects/logos/tests/logos_golden.rs`, plus `tests/golden/{beglogo,jplogo,endlogo}-*.png`

**Interfaces:**
- `pass::transform(kind, frame: &Framing) -> [f32; 4]`: output pixel → units (spec §4.1):
  BEGLOGO `fit_inside(320, 240)` centred (160, 120); ENDLOGO `fit_inside(294, 240)` with
  TECHNO's `troll_transform` centring over columns [12, 306); JPLOGO `fit_inside(240, 240)`,
  centred on x 160, bottom edge at unit 240 (row 400).
- `pass::entry_scale(frame) -> f64`: `max(1, H_rows / 400)`.
- `pass::LogoPass::new(gpu, picture: &Picture) -> LogoPass` (the `R8Uint` texture, the palette
  storage, and for JPLOGO the 560-entry row storage used on doit ticks only) and
  `draw(&mut self, gpu, enc, target, state: &LogoState, frame, style)`.

What the shader does:
- **Picture mode.** Units → texel `(u, units_y / 0.6)`. Classic: the texel the pixel centre falls
  in, its DAC entry from the uniform-fed palette (CPU sends the 256-entry classic DAC each draw);
  outside the picture, the background index. Smooth: Catmull-Rom over 4×4 taps, each
  `apply(kind, c, pal[index])` in 6-bit units, decoded, weighted; then clamped to the min/max of
  the 2×2 nearest decoded taps (SR1).
- **Jelly mode.** Classic: row r = `⌊units_y/0.6⌋`. Entry ticks (uniform holds `⌊s·k⌋`): memory
  row `r + ⌊s·k⌋` at width 184 when in 0–399, else black, for any r. Doit ticks: look up the row
  table (rows −160..399, else black). Then `zoom_byte`'s formula in integer WGSL. Smooth: 4 rotated-grid samples; per sample the
  spec §4.5 row/width/column maths, coverage test, and the same filter on the 185×400 strip
  (clamp-to-edge inside the strip); outside coverage, index 0.
- Colours: `srgb_decode(v/63)`; module source `srr_gpu::srgb::with_wgsl(include_str!("logos.wgsl"))`.
  One pipeline, one draw into `target.view`, uniforms via `queue.write_buffer`.

- [ ] **Step 1: Write the failing golden tests.** Render through `LogoPass` at 320×180 and
  180×320, both styles: BEGLOGO 20, 100, 171; JPLOGO 40, 100, 235, 300, 635; ENDLOGO 96, 300, 576
  (44 images, `golden::check("{part}-{tick}-{style}-{w}x{h}", …)`). Golden-free:
  - `whites_and_blacks`: every pixel white at BEGLOGO 10 and ENDLOGO 20, black at ENDLOGO 607 and
    JPLOGO 0, in both styles and shapes.
  - `classic_cells_are_the_cpu_model`: classic at 1600×1200, BEGLOGO 100, ENDLOGO 576, JPLOGO 235
    and 435: the pixel at (`5x + 2`, `3y + 1`) equals `srgb::encode(srgb::decode(dac[idx]/63))`
    within 1/255, idx from the CPU model (picture or `classic_indices`).
  - `the_transforms`: BEGLOGO at 4:3 maps the output exactly onto 320×240 units; ENDLOGO 180×320
    spans units 12–306 across the width; JPLOGO 180×320's top edge is row −311.11 and its bottom
    row 400; 320×180's is rows 0–400; `entry_scale` is 1 at 320×180 and 1600×1200, 1.778 at
    180×320.
  - `the_jelly_flies_above_in_portrait`: JPLOGO smooth 180×320 at tick 175 has non-black pixels
    above the output row where row 0 falls.
  - `the_portrait_entry_reaches_the_top`: JPLOGO classic 180×320 at tick 40 has non-black pixels
    in the output's top row (rows far above −160, from the analytic entry), and so does smooth.
  - `outside_the_picture_is_its_background`: BEGLOGO 320×180 at 171, the leftmost 20 output
    columns are white (no index-71 streaks), both styles; ENDLOGO 320×180 at 300, the side
    columns are black.
- [ ] **Step 2:** Run `cargo test -p logos --test logos_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, bless once with `SRR_BLESS=1`, and **look at every blessed PNG**
  (Read them). Expect:
  - BEGLOGO 20: white; 100: the title washed out, about half-way; 171: the settled title (blue
    "SECOND REALITY" lettering, the creature), white around it in every shape.
  - JPLOGO 40: the bottom of the painting (horse) hanging from the top edge; 100: squashed and
    bulged at the waist; 235: nearly full height; 300: stretched slightly; 635: settled, the rider
    on the horse, the white border on its right, black stage.
  - ENDLOGO 96: the rings mid-fade, greyish; 300: the settled FUTURE/CREW rings on black; 576: the
    same at about half brightness.
  - Portrait: BEGLOGO/ENDLOGO with space above and below (ENDLOGO slightly larger); JPLOGO on the
    floor at the bottom with a tall black stage above.

  Compare each with the port's frame at the same tick
  (`secondreality --part beglogo|jplogo --headless --no-audio --dump-frames … --dump-dir <scratch>`;
  BEGLOGO's dumps are boot-numbered, so tick T is file 404 + T; ENDLOGO use `--block 4` and file
  4317 + T), converted with `ffmpeg -f rawvideo -pix_fmt rgb24 -s 320x400 -i f.rgb f.png`. Only
  then commit.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate.
- [ ] **Step 5: Commit:** "logos: the full-screen pass, smooth and classic".

### Task 5: the effects and the registry entries

**Files:**
- Create: `effects/logos/src/effect.rs`
- Modify: `effects/logos/src/lib.rs`; `bins/remastered/Cargo.toml` (`logos.workspace = true`);
  `bins/remastered/src/registry.rs`; `bins/remastered/src/assets.rs` (if `MUSIC0` is absent).
- Test: `effects/logos/tests/effect.rs`; unit tests in `registry.rs` and `assets.rs`.

**Interfaces:**
- `logos::Logo` with `Logo::beglogo(style)`, `Logo::jplogo(style)`, `Logo::endlogo(style)` and
  `impl Effect<Gpu>`: `duration()` = `Time::from_ticks(172.0 | 785.0 | 608.0)`; `name()` =
  `"beglogo" | "jplogo" | "endlogo"`; `prepare` decodes its picture, builds `Jelly` (JPLOGO
  only) and the pass once; `render` records and submits its own encoder and draws into `view`
  (any sample count); after the end the last whole tick holds.
- Three `EffectEntry`s appended to `registry::EFFECTS`:
  - `beglogo`, `"BEGLOGO - title picture"`, `srr_music::BEGLOGO_START`;
  - `jplogo`, `"JPLOGO - jelly picture"`, `srr_music::JPLOGO_START`;
  - `endlogo`, `"ENDLOGO - Future Crew logo"`, `srr_music::ENDLOGO_START`.
- `assets.rs`: if missing, `pub static MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");`
  and `"MUSIC0" => Some(MUSIC0)` in `module`; its test asserts `MUSIC0.len() == 391_312`.
- **The unknown-name test.** `an_unknown_part_lists_the_names` currently uses whatever name earlier
  merges left (on main, `"3dsinfld"`). Change it to `"alku"`, which no plan registers, then grep
  `bins/` for test uses of names that are now registered.

- [ ] **Step 1: Write the failing tests:**
  - `the_effects_are_named_and_timed`: names and durations above.
  - `rendering_is_a_pure_function_of_time`: JPLOGO at 320×180 and 180×320 (4-sample target):
    tick 300.5 on a fresh effect equals tick 300.5 after rendering 0, 100, 463 and 784 first.
    The same for ENDLOGO at 560.5.
  - `after_the_end_the_last_frame_holds`: each part's `last + 0.9`, duration and 10,000 ticks give
    equal frames.
  - `the_effects_draw_the_pass_goldens`: BEGLOGO 100 and JPLOGO 235 through `Effect::render`, both
    styles at 320×180, match their pass goldens.
  - In `registry.rs`: each entry's song, order, skip and pre-roll (MUSIC0/0/7485/0,
    MUSIC1/96/0/483, MUSIC0/18/3909/0), and `make(..).name()`; `find("alku")` errs and lists every
    name.
- [ ] **Step 2:** Run `cargo test -p logos --test effect` and `cargo test -p remastered registry`.
  Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the tests and the gate. Then by hand:
  - `cargo run --release -p remastered -- --part beglogo` (and `jplogo`, `endlogo`), again with
    `--aspect 9:16` and `--style classic`: each plays with its music on WSLg.
  - `SRR_EXPORT_LIMIT=12 cargo run --release -p remastered -- --part jplogo --export out/jplogo.mp4 --size 3840x2160 --fps 120`,
    and 2160x3840; the same for the other two (whole parts). Extract a frame of each and read it.
  - Cues to hear and see: BEGLOGO fade 0.60–2.43 s (ticks 42–170), end 2.45 s; JPLOGO lands 1.18 s
    (83), jelly from 1.21 s (85), settled 6.61 s (463), end 11.20 s; ENDLOGO fade-in 0.67–2.50 s
    (47–175), fade-out from 7.75 s (543) on the 26:49 cue, black 8.65 s (606), end 8.68 s.
  - Note in the report that smoothness at 120 Hz is checked by the user on a native desktop.
- [ ] **Step 5: Commit:** "logos: the BEGLOGO, JPLOGO and ENDLOGO effects and their registry
  entries".

### Task 6: README, spec and rulings

**Files:**
- Modify: `README.md` (the effect list in the intro and the `--part NAME` list gain `beglogo`,
  `jplogo`, `endlogo`, keeping whatever earlier merges added).
- Move: the spec and this plan from `.superpowers/drafts/` to `docs/superpowers/specs/` and
  `docs/superpowers/plans/`, with the spec's status updated to "implemented".
- Create: `docs/superpowers/rulings/2026-11-02-logos.md`: the accepted rulings (spec §7) and any
  rulings and deferred minors from the build, in the existing files' format.

- [ ] **Step 1:** Edit; check the README renders the lists in one line style as before.
- [ ] **Step 2:** Run the gate (docs only, but `cargo test` must still pass).
- [ ] **Step 3: Commit:** "Docs: BEGLOGO, JPLOGO and ENDLOGO in the README; their spec, plan and
  rulings".
