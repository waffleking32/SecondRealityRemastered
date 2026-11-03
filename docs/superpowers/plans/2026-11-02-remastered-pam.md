# Remastered PAM Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add PAM, the explosion over the landscape between U2A and BEGLOGO, to the player, live
and exported, at any shape and refresh rate, in `smooth` and `classic` styles, on block 1's music.
The part has three stages: the landscape hold (ticks 0–195), the white flash and the 40-frame
explosion under the palette washes (196–360), and the closing white (361–376).

**Architecture:**
- A new effect crate, `effects/pam` (package `pam`):
  - the embedded `OUT.ANI` and `PAL.PAL`, the 40 drawn frames, the 64 washed copies;
  - the grade LUT, the background page B and the PAM-grade panorama;
  - the 40 linear-light deltas D_k and the pinned per-pair scales `SCALES`;
  - a timeline (classic frame and copy from a whole tick; smooth φ and wash from a real t);
  - the classic CPU reference (the port oracle);
  - one WGSL full-screen pass with both styles, using `landscape::WGSL` for the hold and the canvas.
- `effects/landscape` is used through its existing API (`LandscapeGpu::new(gpu, &Panorama, &Canvas)`,
  `canvas::build`, the WGSL functions); it does not change.
- `srr-music` gains `PAM_START` (with `skip`), and `bins/remastered` a registry entry.

The effect stays a pure function of `Time` and `Framing`. Everything heavy (decode, deltas,
canvases) is built once, in `Pam::new` / `prepare`.

**Tech Stack:** unchanged from the foundation (Rust 1.99, edition 2024, wgpu 30.0.1, bytemuck,
`sr-audio`/`sr-assets`/`sr-engine` at tag `v2026-10-31.0`). `sha2 =0.10.9` is already in
`[workspace.dependencies]`; `effects/pam` uses it as a dev-dependency only. No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-02-remastered-pam-design.md` (drafted in
`.superpowers/drafts/`). §3 holds every tick, §4.2 the grade, §4.4 classic, §4.5 smooth and the
interpolation evidence, Appendix A the oracle hashes.

**Prerequisites:** the ALKU plan (`effects/landscape`), the U2E plan (`assets::module` serves
`"MUSIC0"`) and the U2A plan (`U2A_START`, and `effects/u2a` for the hold seam test) have been
executed. If `effects/landscape` does not exist, stop and report. If `effects/u2a` does not exist,
Task 5's seam test compares against `landscape` alone (as stated there). If the LOGOS plan has run
(`BEGLOGO_START` exists), Task 2 also asserts the BEGLOGO sum.

**Reference implementation:** the faithful port at `/home/ew/workplace/reality/SecondRealityRust`:
- `bins/secondreality/src/parts/pam.rs` (`Pam::washes`, `WFADE`, `step`, `CopperState`);
- `crates/sr-assets/src/anim.rs` (`decode_ani`).

The port is MIT-licensed and by the same author, so CPU-side code and unit tests may be adapted
from it. Note in each file which port file it comes from.

Where a test's expected value disagrees with what the port actually does, the port wins. Fix the
test, and say so in the commit message. Every value below was measured on 2026-11-02:

- from the port's release binary: `--block 1 --headless --no-audio --dump-frames 7500..=7935
  --positions …`, with t = boot − 7508; and `--part pam` for the 4-tick-later anchored run;
- from Python models in `/home/ew/.cache/srr-scratch/pam/scripts/` (`classic_model.py`,
  `interp.py`, `fit.py`, `mid.py`, `leaveout.py`), checked against those dumps. Task 3 commits
  cleaned copies under `effects/pam/tools/`.

To re-measure: dump into a directory on disk (not `/tmp`, which is small RAM), e.g.
`/home/ew/.cache/srr-scratch/pam/b1`.

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, on branch `main`, remote
  `origin` (private). Push, merge and tag only with the user's explicit go-ahead.
- **Git dependencies:** `{ git = "https://github.com/waffleking32/SecondRealityRust", tag = "v2026-10-31.0" }`
  for `sr-audio`, `sr-assets` and `sr-engine`. HTTPS.
- **Versions:** pin every direct dependency with `=x.y.z`; commit `Cargo.lock`.
- **Music:** `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz,
  stereo, never altered.
- **Original tick rate:** `TICK_HZ = 70.086` (`f64`). Cues stay integer ticks.
- **Never spin-wait.** **One build at a time**; no git worktrees.
- **Gate before each commit that touches code:** `cargo test --workspace` (0 failures, 0
  warnings); `cargo clippy --workspace --all-targets -- -D warnings`, and again with `--release`;
  `cargo fmt`.
- **Commit trailer:** `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- **GPU tests** print `skipped: no adapter` and return when no adapter is found, unless
  `SRR_REQUIRE_GPU=1` (CI).
- **Golden images:** PNGs under `tests/golden/`; `SRR_BLESS=1` rewrites; pass when ≤ 0.5% of
  pixels differ by more than 3/255.
- **Colour:** palette values are 6-bit display units: `/63`, then `srr_gpu::srgb` decode. Deltas
  and the canvas are in linear light after that decode. The smooth wash is applied in display
  units (encode, wash, decode).
- **Registry:** the unknown-part test switches its unregistered name to `"cred"` (whatever earlier
  merges left), generically: it asserts the error names `"cred"` and lists every entry.

## Review Focus

1. **Tick numbering.** t = boot − 7508. Step f draws frame f − 1 at t = 200 + 4(f − 1); its copy
   shows from t = 201 + 4(f − 1). An off-by-one fails the RGB oracle at 201 or 357. Tasks 3 and 4.
2. **Copy 63 is flat on screen.** Copy 63 is 62 in every channel except where PAL.PAL has 63
   (entries 42 and 43), which stay 63; the flash and end screens are flat (251) because frames 0
   and 39 (and the cleared page) use neither. Copy 1 equals copy 0. Task 3.
3. **The grade, not the HOI palette, after the gate.** Smooth's post-gate canvas is the PAM-grade
   panorama; the hold uses HOI's. Mixing them shows as a brightness jump at t = 201. Tasks 4 and 5.
4. **The delta is linear and signed.** D_k = lin(F_k) − lin(B); base + D is clamped at ≥ 0 before
   encoding. Task 4.
5. **The warp direction.** For frame k at fraction α, sample D_k at c + (p − c)/S_k^α (content grows
   outward) and D_{k+1} at c + (p − c)·S_k^(1−α), with k = min(⌊φ⌋, 39) and α = min(φ − k, 1).
   c = (160, 100) in continuous frame coordinates. A swapped sign shrinks the ring between
   frames: the mid-frame test catches it. Task 4.
6. **One `LandscapeGpu` bound a frame.** The landscape WGSL reads the crate's fixed bind-group
   globals: bind HOI's for t < 196 and the grade's from 196 (same layout). Task 5.
7. **Seeking and export determinism.** Nothing in `render` depends on earlier calls. Task 5.

---

### Task 1: assets

**Files:**
- Create: `assets/PAM/OUT.ANI`, `assets/PAM/PAL.PAL` (copied from the port's `assets/PAM/`)
- Modify: `assets/PROVENANCE.md`

- [ ] **Step 1:** Copy the two files; check their SHA-256 values against spec §2
  (`321d1142…c9c458`, `cb8c0d48…de00`).
- [ ] **Step 2:** Add a PROVENANCE entry (source: the port's `assets/PAM/`, upstream `PAM/`;
  Unlicense; what each is).
- [ ] **Step 3: Commit:** "assets: PAM's animation and palette".

### Task 2: `PAM_START` and the music anchors

**Files:**
- Modify: `crates/srr-music/src/song.rs`, `crates/srr-music/src/lib.rs`

**Interfaces:**
- `pub const PAM_START: Start = Start { song: "MUSIC0", order: 0, skip: 7108, pre_roll: 0, tick_offset: <found> }`,
  re-exported. Its comment: block 1's MUSIC0 continued; tick 0 is boot 7508 = 400 + 7108;
  7108 = U2A's 5556 + 1552; ruling PM1; the `--part pam` entry is not used.

- [ ] **Step 1: Write the failing tests:**

```rust
// The port's `--block 1 --headless --positions` run (measured 2026-11-02), boot − 7508.
const PAM_ANCHORS: [(i64, (u8, u8)); 12] = [
    (0, (12, 42)), (3, (12, 42)), (4, (12, 43)), (187, (12, 63)), (188, (13, 0)),
    (195, (13, 0)), (196, (13, 1)), (204, (13, 1)), (205, (13, 2)),
    (370, (13, 20)), (371, (13, 21)), (376, (13, 21)),
];
#[test] fn pam_effect_ticks_publish_the_demos_positions() {
    let mut m = Music::new(MUSIC0, &PAM_START).unwrap();
    for (tick, pos) in PAM_ANCHORS {
        while m.effect_tick() < tick { m.poll(); }
        assert_eq!(m.position(), pos, "at effect tick {tick}");
    }
}
#[test] fn the_pam_gate_opens_on_tick_196() {
    let mut m = Music::new(MUSIC0, &PAM_START).unwrap();
    while m.effect_tick() < 196 {
        let (order, row) = m.position();
        assert!(!(order == 13 && row >= 1) && order <= 13, "early gate at {}", m.effect_tick());
        m.poll();
    }
    assert_eq!(m.position(), (13, 1));
}
#[test] fn the_pam_skip_is_silent() { /* as U2A's: polls() == 0, drain empty */ }
#[test] fn block_ones_skips_chain() {
    assert_eq!(PAM_START.skip, U2A_START.skip + 1552);
    assert_eq!(PAM_START.tick_offset, U2A_START.tick_offset);
    // only if BEGLOGO_START exists (LOGOS plan): assert_eq!(BEGLOGO_START.skip, PAM_START.skip + 377);
}
```

- [ ] **Step 2:** `cargo test -p srr-music pam`: FAIL to compile.
- [ ] **Step 3: Implement**, then find `tick_offset` with `skip` fixed at 7108: try 0..=20; expect
  U2A's (1). If nothing fits, stop and report; do not move `skip` or loosen a test.
- [ ] **Step 4:** `cargo test -p srr-music`, then the gate.
- [ ] **Step 5: Commit:** "srr-music: PAM start, block 1's MUSIC0 continued from U2A".

### Task 3: `effects/pam`: assets, washes, timeline, classic reference, port oracle

**Files:**
- Create: `effects/pam/Cargo.toml` (deps: anyhow, sr-assets, sr-engine, srr-core, srr-gpu, wgpu,
  bytemuck, landscape; dev: sha2), `src/lib.rs`, `src/anim.rs`, `src/wash.rs`,
  `src/timeline.rs`, `src/reference.rs`
- Create: `effects/pam/tools/classic_model.py` (the scratch model, with paths as arguments)
- Modify: root `Cargo.toml` (`pam = { path = "effects/pam" }`)

**Interfaces:**
- `anim::{OUT_ANI, PAL_PAL}` (`include_bytes!`), `anim::frames() -> Vec<[u8; 64_000]>` (frames 0–39
  of `load_frames(.., Format::Ani)`; error if not 42 frames of 320 × 200),
  `anim::palette() -> [[u8; 3]; 256]`.
- `wash::WFADE: [u8; 59]` (verbatim, `OUTTAA.C:22-26`); `wash::copy(a: u8) -> [[u8; 3]; 256]`
  (`(63a + (64 − a)p)/64`, integer); `wash::classic_copy(tick: i64) -> u8` (spec §4.4);
  `wash::smooth_wash(t: f64) -> f64` (a_s, spec §4.3).
- `timeline::{GATE = 196, FIRST_DRAW = 200, STEP = 4, FRAMES = 40, WHITE_FROM = 361,
  DURATION_TICKS = 377}`; `timeline::classic_frame(tick) -> Option<usize>`;
  `timeline::phi(t: f64) -> f64` (clamp((t − 201)/4, 0, 40)).
- `reference::page(tick: i64) -> Option<([u8; 64_000], [u8; 192_000])>`: for tick ≥ 196 the
  classic indices and RGB as round(v·255/63); `None` for the hold (owned by `landscape`).

- [ ] **Step 1: Write the failing tests** (adapted from `parts/pam.rs`'s tests where they exist):
  - assets' SHA-256; 42 frames decoded, 40 kept;
  - `frames()[k]` SHA-256 = Appendix A's list, k = 0..39;
  - `copy(63)` is 62 in every channel except entries 42 and 43 (63, as PAL.PAL); `copy(1)` =
    `copy(0)` = `palette()`; `WFADE[1..=45]` as spec §3;
  - `classic_copy`: 63 at 196..=200, 32 at 201..=204, 16 at 205, 0 at 225 and 316, 1 at 317,
    56 at 357..=360, 63 at 361..=376; `classic_frame`: None at 199, Some(0) at 200, Some(1) at 204,
    Some(39) at 356..=376;
  - `reference::page(t)`'s RGB SHA-256 = Appendix A at 196, 200, 201, 205, 221, 225, 252, 292,
    321, 357, 361, 376;
  - **every tick 196–376:** `reference::page(t)`'s index plane equals the port's: all 0 at
    196–199, then Appendix A's frame hash for frame min(39, ⌊(t − 200)/4⌋), tick by tick;
  - **the hold page:** `landscape::page(&Panorama::decode()?, 320)` through U2A's merged palette
    (or the grade-free HOI palette offset to 192, as ALKU's test builds it), as round(v·255/63) RGB,
    hashes to `0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6`, the port's every
    tick 0–195;
  - `smooth_wash` (effective copies: wfade 1 counts as 0, spec §4.3): the knots (196 → 63,
    200 → 63, 201 → 32, 217 → 2, 221 → 0, 317 → 0, 321 → 2, 357 → 56, 361 → 63, 376 → 63), linear
    in between (e.g. 203 → 24, 219 → 1), so w = a/63 is 1.0 everywhere ≥ 361.
- [ ] **Step 2:** `cargo test -p pam`: FAIL.
- [ ] **Step 3: Implement.** Commit the Python model with the paths taken as arguments, and a
  docstring naming the dump command.
- [ ] **Step 4:** `cargo test -p pam`, then the gate.
- [ ] **Step 5: Commit:** "pam: frames, washes and the classic reference, pinned to the port".

### Task 4: the grade, the background, the deltas and the scales

**Files:**
- Create: `effects/pam/src/grade.rs`, `src/delta.rs`, `src/warp.rs`
- Create: `effects/pam/tools/fit_scales.py`, `tools/midframe.py` (from `fit.py`, `mid.py`,
  `leaveout.py`, refined as below)

**Interfaces:**
- `grade::LUT: [u8; 53]` (spec §4.2; entries 51 and 52 by nearest HOI colour, ties low — compute and
  pin them, then add them to the spec);
  `grade::grade_panorama(&Panorama) -> anyhow::Result<Panorama>` (pixels unchanged; palette
  entries 0–52 = `PAL.PAL[LUT[p]]`, 53–63 kept as HOI's, spec §4.7); `grade::background() -> [u8; 64_000]` (B).
- `delta::deltas() -> Vec<Vec<[f32; 4]>>` (40 × 64,000, linear RGB, a = 0).
- `warp::CENTRE = (160.0, 100.0)`; `warp::SCALES: [(f32, f32); 39]` (pair k → k + 1);
  `warp::sample_bilinear(d: &[[f32; 4]], x, y)` (clamp-to-edge) and
  `warp::inbetween(deltas, k, alpha, x, y) -> [f32; 4]` (spec §4.5; k = 39 extrapolates with
  `SCALES[38]`).

- [ ] **Step 1: Fit the scales in Python.** On D in linear light (not composites), over D_{k+1}'s
  nonzero box, every pixel, bilinear, grid 0.01 over sx ∈ [1, 2], sy ∈ [1, 1.6] — widened to
  [1, 3] × [1, 3] for pairs 0–2 (coarse-to-fine is fine), for k = 0..38. If any best scale lands
  on an upper bound, widen that pair's grid and refit. Pin the result as `SCALES`. Also compute
  the **pair-fitted mid-frame ratio in linear light** (warp mean / crossfade mean over the 37
  interior frames, S_k·S_{k+1} at half powers) and record it; Step 2's threshold is fixed from it
  (that ratio + 0.1, at most 0.8). Record in the commit message: the table, and
  the held-out mid-frame means (hold / crossfade / warp) over all 37 interior frames with S fitted
  on (k, k + 2) only. Expect roughly the spec's figures (3.32 / 2.40 / 1.61 on 11 frames, 6-bit
  composite units) and scales near 1.10 for pairs 15–37. If the warp mean is not below the
  crossfade's, stop and report (ruling PM5 would fall back to crossfade).
- [ ] **Step 2: Write the failing tests:**
  - `LUT[page − 192] == frames()[0]` over rows 25–174 except exactly the 20 pixels at x 157–162,
    y 98–101 (`page` = `landscape::page(&Panorama::decode(), 320)`);
  - B = frame 0 with those 20 pixels set to 36; rows 175–179 of B are frame 0's (indices ≤ 20);
  - every frame k ≥ 1 differs from B only inside its difference box, and the box centre is within
    0.5 of (159.5, 99.5) (x for frames 1–20, y for all);
  - `deltas()[0]` is nonzero only at the 20 spark pixels;
  - for each k, the error of `SCALES[k]` ≤ the error of (1, 1) (same metric as the fit), and no
    `SCALES[k]` component equals its grid's upper bound;
  - the **pair-fitted mid-frame test** in Rust, D in linear light (S = `SCALES[k]·SCALES[k+1]`,
    half powers; the 6-bit composite Python figure is 1.28 against 2.01, 0.64×): mean warp error
    < the threshold recorded in Step 1 × mean crossfade error;
  - `grade_panorama`: no HOI pixel uses palette entries 53–63; entries 0–52 equal
    `PAL.PAL[LUT[p]]`;
  - `inbetween(.., k, 0.0, ..)` equals D_k exactly at pixel centres; `alpha = 1` equals D_{k+1}.
- [ ] **Step 3:** FAIL; **Step 4:** implement; `cargo test -p pam`, the gate.
- [ ] **Step 5: Commit:** "pam: the grade, the deltas and the pinned in-between scales".

### Task 5: the pass, both styles, and the `Pam` effect

**Files:**
- Create: `effects/pam/src/pass.rs`, `src/pam.wgsl`, `src/effect.rs`
- Create: `effects/pam/tests/gpu.rs`, `tests/golden/pam_*.png`

**Interfaces:**
- `Pam::new(style: Style) -> Pam`; `impl Effect<Gpu>` with `name() == "pam"`,
  `duration() == Time::from_ticks(377.0)`; `pub use effect::{Pam, DURATION_TICKS}`.
- `pass::PamPass`: one full-screen pipeline into `view` (1 sample). It owns two `LandscapeGpu`s
  built with `LandscapeGpu::new(gpu, &hoi, &canvas::build(&hoi))` and
  `LandscapeGpu::new(gpu, &grade, &canvas::build(&grade))` (`grade = grade_panorama(&hoi)?`), and
  binds exactly one per frame at the crate's group: HOI's for t < 196, the grade's from 196 (same
  layout). Its own group holds: frames `R8Uint` array
  320 × 200 × 40; deltas `Rgba16Float` array 320 × 200 × 40; a 256-entry copy (`Rgba32Float`
  1-D or a uniform array); uniforms `{ phase, k, alpha, scale: vec2, wash, band_transform }`
  written with `queue.write_buffer` once per submit.
- WGSL: `pam_classic(u, v)` and `pam_smooth(u, v)` per spec §4.4 and §4.5. The hold calls exactly
  what U2A's Done phase calls — `landscape_palette(landscape_classic_index(col, row))` (classic)
  and `landscape_smooth(X, Y, lod)` (smooth), same arguments: read U2A's `u2a.wgsl`. Smooth's
  post-gate base is the same `landscape_smooth` call with the grade bound; classic reads no
  landscape after the gate. D sampling: Catmull–Rom 9-tap bilinear form with the SR1 2 × 2 min/max clamp
  (reuse LOGOS's helper if it exists in a shared place; else write it here and note it).

- [ ] **Step 1: Failing GPU tests:**
  - classic at 1600 × 1200 against `reference::page` at ticks 201, 252, 321, 357 (take each 5 × 6
    block's centre pixel): every cell within 1/255; at tick 100 against the landscape hold page
    through U2A's palette (`0a68ffb9…` after the same sampling);
  - smooth at t = 261 (α = 0, w = 0), 320 × 180: pixels whose 3 × 3 source neighbourhood is
    uniform equal classic within 2/255;
  - the seam: both styles at t = 100 equal `effects/u2a`'s render at its tick 1551 at 320×180 and
    180×320 within the golden tolerance (if `effects/u2a` is absent: equal to a pass that calls
    only the landscape functions);
  - smooth t = 262.0 ≠ 262.5; classic equal;
  - purity: tick 300 rendered cold equals tick 300 rendered after 360 and 120 (both styles);
  - 9:16 smooth at t = 352: the rows above the frame are not uniform (canvas sky), and no output
    row is a flat bar.
- [ ] **Step 2: Goldens:** 320×180 and 180×320 × both styles at t = 100, 198, 214, 262, 300,
  330, 352, 370 (32 PNGs). Bless, then look at every one (classic 9:16 shows black above/below
  except under the washes; smooth 9:16 shows sky and ground, the cloud of 352 over them; 198 and
  370 are flat white in both, smooth at 255).
- [ ] **Step 3:** Implement until green; the gate.
- [ ] **Step 4: Commit:** "pam: the explosion, classic exact and smooth motion-compensated".

### Task 6: the registry entry

**Files:**
- Modify: `bins/remastered/Cargo.toml`, `bins/remastered/src/registry.rs`

- [ ] **Step 1: Failing test:**

```rust
#[test]
fn pam_continues_block_ones_music0() {
    let entry = find("pam").unwrap();
    assert_eq!(entry.title, "PAM - the explosion");
    assert_eq!(entry.music.song, "MUSIC0");
    assert_eq!(entry.music.order, 0);
    assert_eq!(entry.music.skip, 7108);
    assert_eq!((entry.make)(srr_core::Style::Smooth).name(), "pam");
}
```

  and switch `an_unknown_part_lists_the_names` to `find("cred")` (assert the error contains
  `"cred"` and every entry's name).
- [ ] **Step 2:** Add the entry after U2A's (`music: srr_music::PAM_START`).
- [ ] **Step 3:** An export smoke run: `remastered --part pam --frames <disk dir> --size 320x180
  --fps 30`: 162 frames (⌈5.379 × 30⌉; check the exporter's rounding rule and use it), and the
  WAV's length. The gate.
- [ ] **Step 4: Commit:** "remastered: PAM in the player".

### Task 7: the README

**Files:**
- Modify: `README.md`

- [ ] **Step 1:** Add PAM (the explosion over the landscape) to the effects list and `pam` to the
  `--part` names; mention it shares `effects/landscape` with ALKU and U2A and that U2A → PAM →
  BEGLOGO chain on block 1's music.
- [ ] **Step 2:** Every name in `registry::EFFECTS` appears in the README's `--part` list.
- [ ] **Step 3: Commit:** "README lists PAM".
