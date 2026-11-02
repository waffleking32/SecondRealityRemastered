# Remastered ALKU Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add ALKU to the player, live and exported, at any shape and refresh rate, in `smooth`
and `classic` styles, on the original's music cues. ALKU is the black opening, three title cards,
and the night landscape panning under four batches of credits.

**Architecture:**
- A new shared crate, `effects/landscape`, holds `HOI.U`'s 640 × 150 panorama, the shipped
  palette, the 320 × 200 page at a pan, smooth's extended canvas, and the GPU textures plus a WGSL
  sampling module. U2A uses it too (spec §4.9).
- A new effect crate, `effects/alku`, holds:
  - the font strip and the seven text masks;
  - the glyph coverage it hands to `srr-text`;
  - a `Timeline` that turns a tick into an `AlkuState`;
  - the CPU reference;
  - one composite pass, plus smooth's glyph pass.
- A new GPU-free shared crate, `crates/srr-text`, builds the glyph distance-field atlas (spec
  §4.7.1). CRED and ENDSCRL (implemented after ALKU) use it too.
- `srr-music` gains `ALKU_START`; `bins/remastered` gains `MUSIC0` (if not already served) and a
  registry entry.

The effect stays a pure function of `Time` and `Framing`. Everything derived runs once.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`). `sha2 = "=0.10.9"` is already pinned
in the workspace, as a dev-dependency only (ruling TC3). No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-alku-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick and §4 every formula. Read it with this plan.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`,
`bins/secondreality/src/parts/alku.rs`:
- `Strip`, `prt`/`prtc`, `text_into_tbuf`, `CARDS`, `draw_batch`;
- `build_ramps`/`take_palette`, `dofade_step`, `CopperState::slot0`;
- `SHIPPED_PALETTE_ENTRIES`.

It is MIT-licensed and by the same author, so CPU code and unit tests may be adapted from it.
Note in each file which port file it comes from.

Where a test's expected value in this plan disagrees with what the port actually does, the port
wins. Fix the test, and say so in the commit message. Every value below was measured on
2026-11-02 from the port's release binary:

```
secondreality --part alku --headless --no-audio --dump-dir <dir> --dump-frames 404,…,5960 --positions <csv>
```

That is all 5,557 frames, cross-checked against `--block 1`. A Python model built from the spec's
§3 and §4 equals every pixel of 34 sampled frames, and 3,558 sampled pixels on every frame
404–5952. The scratch dumps are in `/home/ew/.cache/srr-scratch/alku/` (`full/`, `b1/`,
`py/model.py`); re-dump there (disk) if they are gone, never under `/tmp`.

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, on branch `main`, remote
  `origin` (private). Push, merge and tag only with the user's explicit go-ahead.
- **Git dependencies:** HTTPS, tag `v2026-10-31.0`. **Versions:** pin every direct dependency
  with `=x.y.z`, and commit `Cargo.lock`.
- **Music:** `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz,
  stereo, never altered.
- **Original tick rate:** `TICK_HZ = 70.086` (as `f64`). Cues stay integer ticks.
- **Never spin-wait.** Block on vsync, channels or condvars.
- **Building:** only one build at a time, because `target/` is shared. Do not create git
  worktrees.
- **Gate before each commit that touches code:**
  - `cargo test --workspace`: 0 failures, 0 warnings;
  - `cargo clippy --workspace --all-targets -- -D warnings`, and the same with `--release`;
  - `cargo fmt`.
- **Commit trailer:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **GPU tests** need an adapter.
  - Locally: Mesa Dozen. In CI: lavapipe.
  - When no adapter is found, a GPU test prints `skipped: no adapter` and returns. It fails for
    that reason only when `SRR_REQUIRE_GPU=1` is set.
- **Golden images:** PNGs under `tests/golden/`; `SRR_BLESS=1` rewrites them. A comparison passes
  when ≤ 0.5% of pixels differ by more than 3/255 in any channel.
- **6-bit palettes** go through `srr_gpu::srgb`: v/63, then decoded. Fades and blends are formed
  in 6-bit display units first.
- **Order with U2E/U2A:**
  - If U2E's Task 1 already added `const MUSIC0` to `song.rs`'s tests, and `assets::module`
    already serves `"MUSIC0"`, reuse both. Otherwise add them here.
  - U2A has not landed. Task 8 edits its drafts to use `effects/landscape`.

## Review Focus

1. **The tick origins.** t = boot − 404.
   - Cards: fade-in step a = t − (G + 1); hold to G + 364; flash at G + 365; black from G + 427,
     with G = 1135, 1696, 2124.
   - The picture: P = 2669. k = t − P, and o = ⌊(t − P)/9⌋ clamped to 0–320.
   - Batches: S_in = 3398 + 558n, S_out = S_in + 279.

   An off-by-one shows as a failed oracle hash (Task 4).
2. **Floor semantics.** The text blend P + ⌊4(q − P)j/256⌋ is a floor division on a possibly
   negative numerator (q < P happens: T = 10 over P = 63 gives q = 62). Use `div_euclid`, or `>>`
   on `i32`, not `/`. Tasks 3, 5.
3. **The batch offset and the row rules.**
   - Batches are drawn two pixels right of their tbuf position and overwrite, over 30 rows.
   - Cards OR, over 29 rows.
   - `\x8f` maps to run 74 (the last of three).

   The mask hashes pin all of it. Task 3.
4. **Classic is integer.** No float in o, k, a, j or the blend. The shader's coordinates come
   from pixel centres, and ⌊v/0.6⌋ must land on whole lines on `ORIGINAL_GRID`. Compute
   l = (v + 30)/0.6 from the transform in f32 with the centre offset, and test it at all 400
   lines. Task 5.
5. **Smooth's colour order.** Sample the canvas in linear light, encode, apply f_p and the text
   blend in display units, then decode. Task 6.
6. **Seeking.** `Timeline::at` must not depend on earlier calls. Task 7.

---

### Task 1: `ALKU_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`
- Test: unit tests in `song.rs`

**Interfaces:**
- Produces `pub const ALKU_START: Start = Start { song: "MUSIC0", order: 0, skip: 4, pre_roll: 0, tick_offset: <found> }`,
  re-exported from `srr_music`.
- Its comment states:
  - block 1's MUSIC0 starts at boot 400 and ALKU's first frame is 404, so four polls are skipped;
  - `--part alku` and `--block 1` are the same run in the port;
  - `tick_offset` was found by search (spec §3.1).

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--part alku --headless --positions` run (measured 2026-11-02; identical to
// `--block 1`): the published position at these effect ticks (t = boot - 404). Pairs are the
// last tick of a row, then the first of the next.
const ALKU_ANCHORS: [(i64, (u8, u8)); 18] = [
    (0, (0, 0)), (13, (0, 0)), (14, (0, 1)),
    (1134, (2, 0)), (1135, (2, 1)), (1695, (3, 0)), (1696, (3, 1)),
    (2115, (3, 48)), (2116, (3, 49)), (2667, (4, 47)), (2668, (4, 48)),
    (3227, (5, 47)), (3228, (5, 48)), (4909, (8, 47)), (4910, (8, 48)),
    (5548, (9, 56)), (5549, (9, 57)), (5551, (9, 57)),
];
#[test] fn alku_effect_ticks_publish_the_ports_positions() {
    let mut m = Music::new(MUSIC0, &ALKU_START).unwrap();
    for (tick, pos) in ALKU_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
```

- Also add `alkus_skip_is_silent`, as TUNNELI's: nothing is pending after `new`.
- If `U2A_START` exists, add `u2a_continues_alkus_music`:
  `assert_eq!(U2A_START.skip, ALKU_START.skip + 5552)`.
- [ ] **Step 2:** Run `cargo test -p srr-music alku`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset`. Try 0..=20 with `skip` fixed at 4, and take
  the value that satisfies every anchor. Expect 1. If none fits, stop and report; do not move
  `skip`.
- [ ] **Step 4:** Run `cargo test -p srr-music`, then the gate. Expected: all pass.
- [ ] **Step 5: Commit:** "srr-music: ALKU start, block 1's MUSIC0 past its four pre-polls".

### Task 2: `effects/landscape`: the panorama, the page and the canvas

**Files:**
- Create:
  - `assets/ALKU/HOI.U`, byte for byte from the port's `assets/ALKU/`: 128,784 bytes, SHA-256
    `eb4e2c96f5f437c0e39cb581f8e464abae0bdc9761e977cdb142fd78ca65064b`;
  - its row in `assets/PROVENANCE.md`;
  - `effects/landscape/Cargo.toml` (srr-core, srr-gpu, sr-assets, wgpu, bytemuck, anyhow; dev:
    sha2);
  - `effects/landscape/src/{lib.rs,panorama.rs,canvas.rs}`.
- Modify: the root `Cargo.toml` (`landscape = { path = "effects/landscape" }`).
- Test: unit tests in both modules.

**Interfaces:**
- `panorama::HOI_U: &[u8]` (`include_bytes!`).
- `panorama::Panorama { pixels: Vec<u8> /* 640 × 150 */, palette: [[u8; 3]; 64] }`.
  `Panorama::decode() -> anyhow::Result<Panorama>`:
  - decodes with `sr_assets::load_any`, checked to be 640 × 200;
  - keeps rows 0–149;
  - takes entries 0–63, with 1–3 set to (10, 10, 10), (30, 30, 30), (63, 63, 63) (D24; adapted
    from the port's `SHIPPED_PALETTE_ENTRIES`).
- `panorama::WIDTH = 640`, `BAND_ROWS = 150`.
- `panorama::page(p: &Panorama, column: usize) -> Vec<u8>`: 320 × 200 indices in U2A's 192-based
  form (`pixels + 192` in rows 25–174, 192 in rows 0–24 and 175–179, 0 in rows 180–199).
- `panorama::page_rgb(p, column) -> Vec<u8>`: RGB through the palette, as round(v·255/63)
  (`(v * 255 + 31) / 63`). Index i ≥ 192 uses entry i − 192, and index 0 is black.
- `canvas::EXTEND: usize = 400`.
- `canvas::STAR_COUNTS: [(u8, u32); 11]` = `[(1, 446), (2, 203), (3, 118), (4, 42), (5, 28), (6, 22), (7, 15), (8, 19), (9, 25), (10, 23), (11, 18)]`,
  out of `SKY_CELLS = 40_430`.
  - These count rows 0–64 of the 622 columns whose rows 0–64 are all index 47 or a star index
    1–11.
  - `canvas::sky_histogram(&Panorama)` recomputes them.
- `canvas::build(&Panorama) -> Canvas { width: 640, height: 150 + 2·EXTEND, texels: Vec<[f32; 4]> }`
  in linear light:
  - rows EXTEND..EXTEND + 150 are the band;
  - above: index 47, or a star when `lowbias32(col | row << 16) % 40_430` falls below the
    cumulative counts;
  - below: ~~per column, the mean of band rows 140–149 (linear), then a 9-column box blur
    clamped at 0 and 639, repeated for every row~~ **superseded by AK-M2:** the 400 rows below
    the band are band rows 149…122 (the clean ice), mirror-repeating, each scaled per channel
    so that its mean over columns 64–575 equals band row 149's; `landscape_smooth` then lays
    them out in perspective toward the viewer.

  The mips are a 2×2 box in linear light (`Canvas::mips()`).

- [ ] **Step 1: Write the failing tests:**
  - `the_panorama_is_hoi_u_with_the_shipped_entries`: 640 × 150, max index 52, the entries 1–3 as
    above, entry 47 = (0, 0, 3), entry 0 = (0, 0, 0);
  - `the_page_at_320_is_u2as_hold`: `sha256(page_rgb(&p, 320))` =
    `0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6`;
  - `the_star_counts_are_the_pictures`;
  - `the_canvas_extends_the_painted_edge`:
    - the band rows equal the decoded picture;
    - above, the non-47 share is 959/40,430 ± 0.4 points, and every such texel is a star colour;
    - below, there is no black texel ~~and the rows are equal row to row~~ (superseded by
      AK-M2: `the_ground_continues_the_ice_at_the_edges_level` checks the row mapping, ground
      row 0 against band row 149, and each row's level).

  (The mirror property is a GPU test, in Task 5.)
- [ ] **Step 2:** Run `cargo test -p landscape`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "landscape: HOI.U's panorama, U2A's page and the smooth canvas".

### Task 3: `crates/srr-text`, and `effects/alku`: the font, the masks and the distance fields

**Files:**
- Create:
  - `assets/ALKU/FONA.UH`: 45,784 bytes, `b17f1487c885ce0f9254a9b7f98316d17c27448d7348b734bf3539bbcbbb0522`,
    and its `PROVENANCE.md` row;
  - `crates/srr-text/Cargo.toml` (no dependencies) and `crates/srr-text/src/lib.rs`;
  - `effects/alku/Cargo.toml` (srr-core, srr-gpu, srr-text, landscape, sr-assets, wgpu, bytemuck,
    anyhow; dev: sha2);
  - `effects/alku/src/{lib.rs,font.rs,text.rs}`.
- Modify: the root `Cargo.toml` (`srr-text = { path = "crates/srr-text" }`,
  `alku = { path = "effects/alku" }`).

**Interfaces:**
- `font::Strip::load() -> anyhow::Result<Strip>`, adapted from the port's `Strip`:
  - `sr_assets::font::Font::from_image` over the 1500 × 30 strip, and the port's `FONT_ORDER`
    (the last run per character wins);
  - `width(ch)`, with the blank at 16;
  - `ink(ch, col, row) -> u8`, as level 0–3; row 29 keeps its raw value, as the release does.
- `text::Block { Card(0..3), Batch(0..4) }` and `text::LINES: [&[(u16, u16, &[u8])]; 7]`: (x, line,
  string) in screen lines. The cards are the port's `CARDS`. The batches are `draw_batch`'s, with
  line = 100 + ty.
- `text::mask(strip, block) -> Vec<u8>` (320 × 400 levels):
  - cards OR 29 rows at x − ⌊w/2⌋;
  - batches overwrite 30 rows at x − ⌊w/2⌋ + 2.
- `text::Glyph { ch, x: i32, line: i32 }`, and `text::glyphs(strip, block) -> Vec<Glyph>`: the
  placements the masks are made of, for smooth.
- `crates/srr-text` exactly as spec §4.7.1: `Glyph`, `Font`, `build(&Font) -> Atlas` (R16Float
  texel bits, `cells: [Option<Cell>; 256]`, the pad rule `⌈2/pixel⌉ + 1` source pixels a side,
  Catmull–Rom ×8 at sample centres, threshold 0.5, exact two-pass EDT with spacing `pixel/8`,
  signed, clamped to ±2) and `mask_stats(&Font) -> Stats`. Keep it generic: CRED (1 × 0.6,
  values 0–9) and ENDSCRL (1 × 1.2, values 0–3) build with it later, unchanged.
- `font::sdf_font(strip, chars) -> srr_text::Font`: pixel (1, 0.6); per character its width ×
  29 rows of c = [0, 10/63, 30/63, 1][level].
- `alku::Data { strip: Strip, masks: [Vec<u8>; 7], glyphs: [Vec<Glyph>; 7], atlas: srr_text::Atlas, panorama: landscape::Panorama, canvas: landscape::Canvas }`.
  `Data::load() -> anyhow::Result<Data>` builds everything once. It is the one owner every later
  task takes by reference.

- [ ] **Step 1: Write the failing tests:**
  - `the_strip_has_76_runs_and_the_releases_row_29`: 76 runs. Run 0 is 20 wide, and runs 74 and
    75 are 215 wide. Only run 74 has row-29 ink (119 cells).
  - `the_masks_are_the_ports`: for each of the seven blocks, `sha256(mask)` and the level 1/2/3
    counts equal spec §4.3's table. The masks equal the port's `.idx >> 6`, measured, so a
    mismatch is a layout bug.
  - In `srr-text`: `the_pad_rule` ((1, 0.6) → 3 × 5; (1, 1.2) → 3 × 3); `a_square_has_a_signed_field`
    (a 4 × 4 full-coverage glyph: −(distance to the edge) inside within 1/16 unit, 2 at 3 units
    out); `texels_are_f16_bits` (round trip within 1e-3); `cells_do_not_overlap`.
  - `the_distance_fields_keep_the_glyphs` (`srr_text::mask_stats`): over every character the
    seven blocks use:
    - the total area ratio is 0.986 ± 0.005;
    - each glyph's ratio is in 0.96–1.01;
    - all cells round-trip within 1/3 (26,825 of 26,825).
- [ ] **Step 2:** Run `cargo test -p srr-text -p alku`. Expected: FAIL to compile.
- [ ] **Step 3: Implement.** Measure the atlas size and record it in a comment; expect a few MB of
  `R16Float`.
- [ ] **Step 4:** Run, then the gate. Expected: pass.
- [ ] **Step 5: Commit:** "srr-text: the shared glyph distance-field builder; alku: the font strip, the seven text masks and their distance fields".

### Task 4: the timeline and the exact port oracle

**Files:**
- Create: `effects/alku/src/{timeline.rs,reference.rs}`
- Test: unit tests in both modules.

**Interfaces:**
- `timeline` constants:
  - `CARD_GATES = [1135, 1696, 2124]`;
  - `PICTURE = 2669`;
  - `S_IN = [3398, 3956, 4514, 5072]`, and `S_OUT = S_IN + 279`;
  - `END = 5549`, `DURATION_TICKS = 5552`.
- `timeline::AlkuState`:
  - `Black`;
  - `Card { card: usize, a6: u32 /* classic step */, f: f32 /* smooth */, fading_out: bool }`;
  - `Landscape { o: f32, k: u32, fade: f32, text: Option<(usize, u32 /* j */, f32 /* f_t */)> }`.
- `timeline::at(ticks: f64, style: Style) -> AlkuState`, as spec §4.5:
  - classic takes everything from ⌊t⌋, and o is a whole number;
  - smooth's o is (t − P)/9 clamped, and its fades are linear;
  - t is clamped to `END`.
- `timeline::at` takes no data: the timeline is only constants.
- `reference::rgb(data: &Data, t: i64) -> Vec<u8>`: the 320 × 400 RGB classic frame from spec §4.4. Cards
  use the masks and T_k. The landscape uses `Panorama`, ⌊P·k/128⌋ and the batch blend with
  `div_euclid`. Lines outside 50–349 are black.

- [ ] **Step 1: Write the failing tests:**
  - `the_phases_land_on_the_ports_ticks`: spec §5's timeline list.
  - `the_reference_is_the_ports_frames`: for the 19 (t, SHA-256) rows of spec §5,
    `sha256(reference::rgb(&data, t))` equals the port's `.rgb` hash.
  - `the_end_is_u2as_page`:
    - `sha256(reference::rgb(&data, 5549))` =
      `1e32279422c09e7a185bc13fb6295286a4f4e9df8c2eccd55d8cf0fefc22c4b4`. The port's boot 5953
      equals it in every pixel except line 399's 224 (spec AK7, measured); note this in a
      comment.
    - Its even lines equal `landscape::panorama::page_rgb(&data.panorama, 320)`.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.** If a hash differs, diff it against the dump
  (`/home/ew/.cache/srr-scratch/alku/full/alku_<boot>.rgb`) and fix the model. The port wins.
- [ ] **Step 4:** Run, then the gate.
- [ ] **Step 5: Commit:** "alku: the timeline and the CPU reference, hashed against the port".

### Task 5: the GPU landscape module and classic

**Files:**
- Create:
  - `effects/landscape/src/{gpu.rs,landscape.wgsl}`;
  - `effects/alku/src/{pass.rs,alku.wgsl}`;
  - `effects/alku/tests/alku_golden.rs` (the classic half);
  - `tests/golden/alku-*-classic-*.png`.

**Interfaces:**
- `landscape::gpu::LandscapeGpu::new(gpu, &Panorama, &Canvas)` uploads three things:
  - the index panorama, `R8Uint` 640 × 150;
  - the 64-entry palette, as a uniform array of 6-bit values;
  - the canvas, `Rgba16Float` with its mips.

  It also provides `layout()` and `bind_group()`, and two samplers. The canvas sampler is
  mirror-repeat in u, clamp in v, and linear with mips.
- `landscape::WGSL` (prepend with `srr_gpu::srgb::with_wgsl`):
  - `landscape_classic_index(col: i32, row: i32) -> u32` (col clamped to 0–639; a row outside
    0–149 returns the black sentinel);
  - `landscape_palette(v: u32) -> vec3<u32>`;
  - `landscape_smooth(X: f32, Y: f32, lod: f32, centre: f32) -> vec3<f32>` (`centre`: the view's centre column, ruling AK-M2) (linear; canvas row Y + EXTEND,
    Catmull–Rom with 9 bilinear taps).
- `landscape::band_transform(frame: &Framing) -> [f32; 4]`: output pixel to (u, v), fit_inside
  (320, 180) about (160, 90).
- `alku::pass::ORIGINAL_GRID`: maps u ∈ [0, 320) and v ∈ [−30, 210) onto a 320 × 400 target.
  `HOLD_GRID` does the same onto 320 × 200.
- `alku::pass::AlkuPass::new(gpu, &Data)` and
  `draw(&mut self, gpu, enc, target, state: &AlkuState, xform: [f32; 4], style)`.
  - Classic is a single full-screen pass into `target.view`. The seven masks are an `R8Uint`
    320 × 400 array texture.
  - The integer colour maths is spec §4.4, done in `u32`/`i32` in WGSL.

- [ ] **Step 1: Write the failing tests:**
  - `the_smooth_canvas_mirrors_past_the_ends` (in `effects/landscape/tests/`): a test-only
    pipeline evaluates `landscape_smooth` at X and 1280 − X (X a position) for a row of points in the band and
    in the sky. The two agree within 1/255.
  - `classic_is_the_reference_on_the_original_grid`: at the 19 oracle ticks, through
    `ORIGINAL_GRID` at 320 × 400, every pixel is within 1/255 of `reference::rgb(&data, t)` (the shader
    decodes and the readback encodes, so allow 1).
  - `classic_ends_on_u2as_page`: tick 5551 through `HOLD_GRID` equals `page_rgb(320)` within
    1/255.
  - Goldens, classic: ticks 1296, 2296, 2730, 3550, 4600, 5200, 5420 and 5551, at 320×180 and
    180×320, as `alku-{tick}-classic-{w}x{h}`.
  - Golden-free (spec §5):
    - black at 600 and 2600;
    - the end holds;
    - the portrait margins are black;
    - the stepped pan: 3003.0 equals 3007.9, and 3011.0 differs;
    - the flash at 1500;
    - the wide 420 × 180 left margin at 5551 is not constant.
- [ ] **Step 2:** Run `cargo test -p alku --test alku_golden`. Expected: FAIL to compile.
- [ ] **Step 3: Implement**, then bless and **look at every PNG**:
  - 1296: *A / Future Crew / Production*, white on black;
  - 2296: *in* over the Dolby logo;
  - 2730: the dim landscape fading in;
  - 3550: *Graphics / Marvel / Pixel* over the stars and rocks;
  - 4600: *Code / Psi / Trug / Wildfire*;
  - 5200: *Additional Design / Abyss / Gore*;
  - 5420 and 5551: the bare landscape, the rocks at the right at 5551.

  In portrait, the band sits in the middle with black above and below. Compare each with the
  port's frame: dump `--part alku --dump-frames <404 + tick>` into the scratch directory and
  convert it to PNG.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate.
- [ ] **Step 5: Commit:** "landscape, alku: the shared landscape textures and classic, matched to
  the reference".

### Task 6: smooth: the canvas, the glyph pass and the composite

**Files:**
- Modify: `effects/alku/src/{pass.rs,alku.wgsl}`
- Create: `effects/alku/src/glyphs.wgsl`, `tests/golden/alku-*-smooth-*.png`
- Test: the smooth half of `alku_golden.rs`

**Interfaces:**
- The glyph pass is instanced quads, one per `text::Glyph` of the active block, each its
  `srr_text::Cell`'s padded quad (`origin`, `size`) at the glyph's ink origin, placed in (u, v)
  through the inverse of `xform`; the atlas texture is `R16Float` from `Atlas::texels`.
  - Its target is an output-size `R16Float` coverage texture, created lazily per size.
  - Blend: `Max`, cleared to 0.
  - The fragment computes α = clamp(0.5 − d/s, 0, 1) from the atlas, with s the units per
    output pixel from `xform` and the target size, not `fwidth(d)` (ruling AK-S1), and d the
    field averaged over a 9-tap disc of radius 0.3 units (ruling AK-S2).
  - The pass is skipped when no text is visible.
- The composite fragment:
  - Card: srgb_decode(α·f).
  - Landscape:
    1. e = srgb_encode(landscape_smooth(u + o, v/1.2, lod, 160 + o))·fade;
    2. e′ = e + α·f_t·(1 − e);
    3. srgb_decode(e′).
  - The lod comes from the output's texel footprint (units per pixel).

- [ ] **Step 1: Write the failing tests:**
  - Goldens, smooth: the same eight ticks at both shapes, as `alku-{tick}-smooth-{w}x{h}`.
  - Golden-free:
    - `smooth_portrait_extends_sky_and_ground` at 3550 (spec §5);
    - `smooth_pans_continuously`: 3003.0 and 3007.5 differ;
    - `smooth_has_no_flash`: the brightest text pixel at 1500 ≤ that at 1499;
    - `smooth_text_is_where_classic_text_is`: at 320×180, tick 3550, take the pixels where
      smooth's coverage is > 0.5. At least 98% of them lie on classic level ≥ 2 pixels, and at
      least 85% of classic's level-3 pixels are covered. Record the shares;
    - black at 600 and 2600;
    - the end holds.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.** Bless and **look at every PNG**:
  - the same scenes as classic, with a soft landscape;
  - the letters crisp, with smooth curves and serifs, no stair-steps and no dropped strokes,
    including in the Dolby logo's thin lines;
  - in portrait, a continuous starry sky above the band with no streaks, and a soft ground
    below with no seam at the band's bottom.

  Then render one 3840×2160 frame each at 1296, 2296 and 3550 with `--frames` and look at the
  text's edges at full size.
- [ ] **Step 4:** Run without `SRR_BLESS`, then the gate.
- [ ] **Step 5: Commit:** "alku: smooth's extended landscape, continuous pan and distance-field
  text".

### Task 7: the `Alku` effect, the music module and the registry entry

**Files:**
- Create: `effects/alku/src/effect.rs`
- Modify:
  - `bins/remastered/Cargo.toml`;
  - `bins/remastered/src/{registry.rs,assets.rs}` (`MUSIC0`, if not already served:
    `include_bytes!("../../../assets/MAIN/MUSIC0.S3M")`, plus `module("MUSIC0")`);
  - `bins/remastered/tests/export.rs` if needed.

**Interfaces:**
- `alku::Alku::new(style)`. It implements `Effect<Gpu>` with `name() == "alku"` and
  `duration() == Time::from_ticks(5552.0)`.
- `render` clamps t to `END`, builds the state from `timeline::at`, records one encoder and
  submits it. `Data::load()` and `AlkuPass::new` run once, in `prepare` or on the first
  `render`.
- Registry: `EffectEntry { name: "alku", title: "ALKU - opening credits and landscape", music: srr_music::ALKU_START, make: |style| Box::new(alku::Alku::new(style)) }`,
  first in `EFFECTS` (the demo's order).

- [ ] **Step 1: Write the failing tests:**
  - `alku_starts_in_block_ones_music0`: `find("alku")` has `music.song == "MUSIC0"`, order 0,
    skip 4, and `make` gives a `name()` of `"alku"`.
  - `an_unknown_part_lists_the_names`: switch its unknown name to `"pam"` (it may now be
    registered as `3dsinfld`). Assert that the error contains `"pam"` and every registered name.
  - `module("MUSIC0")` is `Some`, with 391,312 bytes (`assets/MAIN/MUSIC0.S3M`, SHA-256 starting
    `aacdb968ae9ebf07`; check it against `assets/PROVENANCE.md`).
  - Effect: rendering is a pure function of time. Tick 4600 cold equals tick 4600 after 0, 3550
    and 4599, at 320×180 and 180×320, in both styles.
  - Export: two `SRR_EXPORT_LIMIT=1` exports of `alku` give identical frames and a WAV of the
    expected length.
- [ ] **Step 2:** Run. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** Run the gate. Then, by hand:
  - `remastered --part alku --style classic` and `--style smooth` in a window, landscape and
    `--aspect 9:16`. Check that the cards appear at about 16.2 s, 24.2 s and 30.3 s, the
    landscape at 38.1 s, the batches at 48.5, 56.4, 64.4 and 72.4 s, and the pan ends at 79.2 s.
  - A 4K export of each shape: `--export alku.mp4 --size 3840x2160 --fps 120`, and
    `--size 2160x3840`.
- [ ] **Step 5: Commit:** "alku: the effect and its registry entry".

### Task 8: U2A's drafts on the shared landscape

ALKU is implemented before U2A, so U2A has not landed. Edit U2A's drafts in `.superpowers/drafts/`
directly. Touch only the passages about the landscape, the margins and the hand-over. No code.
The names are spec §4.9's.

- [ ] **Step 1:** `2026-11-02-remastered-u2a-design.md`:
  - §1 (the landscape bullet) and §4.2: U2A's landscape is `landscape::Panorama` at column offset
    320.
    - Classic samples `landscape_classic_index(⌊u⌋ + 320, ⌊v/1.2⌋)`, with the column clamped to
      0–639. In 16:9 and narrower shapes this is unchanged. In wider shapes the left margin shows
      the panorama's real columns.
    - Smooth uses `landscape::canvas`: the whole panorama's star statistics (959/40,430). Past
      column 639 (U2A's right margin in shapes wider than 16:9), the canvas mirrors instead of
      clamping.
    - `U2ABG.UH` stays, as the test asset that pins `landscape::panorama::page(&p, 320)`.
  - §4.8's "Added by U2A" list:
    - drop `canvas`;
    - `scene::background()` becomes `page(&p, 320)`;
    - `pass` binds `landscape::gpu::LandscapeGpu` and prepends `landscape::WGSL`.
  - §5:
    - the canvas tests move to `effects/landscape` (ALKU's Task 2), so U2A keeps only a test that
      `page(&p, 320)` equals `U2ABG.UH`'s pixels;
    - add `the_handover_is_seamless`.
  - §6 UA5: state the change (whole-panorama stars; wider shapes show the panorama's real columns
    on the left, and mirror on the right in smooth).
- [ ] **Step 2:** `2026-11-02-remastered-u2a.md`:
  - Task 3: `scene::background()` = `landscape::panorama::page(&Panorama::decode()?, 320)`, with
    `background_is_u2abg` asserting equality with `U2ABG.UH`'s decoded pixels.
  - Task 5: `fs_landscape_classic` calls `landscape_classic_index`/`landscape_palette`.
  - Task 6: delete `canvas.rs` and its tests (they live in `landscape`); `fs_landscape_smooth`
    calls `landscape_smooth(u + 320, v/1.2, lod, 480.0)` (AK-M2).
  - Task 7: add `the_handover_is_seamless`. ALKU at tick 5551 equals U2A at tick 0, at 320×180,
    180×320 and 420×180, in both styles, within the golden tolerance.
  - Add `landscape` to the crates U2A depends on.
- [ ] **Step 3:** Re-read both drafts for leftover references to `canvas.rs`, to U2ABG's
  `STAR_COUNTS` (430/16,640) and to clamping at 0–319. Commit: "U2A drafts: sample ALKU's shared
  landscape".

### Task 9: the README

- [ ] **Step 1:** Add ALKU (the opening credits and the panning landscape) to the opening list of
  effects, and `alku` to `--part`'s list.
- [ ] **Step 2:** Gate (docs only: `cargo test --workspace` still passes). Commit: "README: ALKU".
