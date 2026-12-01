# Second Reality Remastered: PAM

Date: 2026-11-02. Status: implemented. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface as amended, §3 time, music and output, §5 testing, §6 rules). Nothing here
changes the foundation. Outside the new effect, this adds `srr_music::PAM_START`; it uses the
shared crate `effects/landscape` (from the ALKU draft) through its existing API (§4.7).

## 1. Intent

PAM ("Alkutekstit III", by Trug and Wildfire) is the last scene of block 1's opening. U2A's ships
have gone; the bare landscape holds for 2.8 s. On a music cue the screen flashes white, and the
landscape returns with a planet-sized explosion at the horizon: a bright core and a flat
shockwave ring that spreads sideways across the sky, then swells into a dome of cloud. As it
spreads the picture washes out to white again, and BEGLOGO's white field takes over.

The picture is artwork: a 40-frame 320 × 200 animation rendered in 1993 (`PRAX4.FLI`, packed into
`OUT.ANI`), flipped every four retraces (17.5 fps), with every flash done in the palette.

The binding decisions of the foundation apply unchanged:

- 4K, ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- the effect a pure function of time.

### Choices made for this effect (stated, not asked; §6 lists them as rulings to confirm)

- **The run being remastered is the demo's block-1 run** (ruling PM1). PAM starts at block-1 boot
  7508, the tick after U2A's last (U2A draft §3), on MUSIC0 continued. The music uses
  `Start::skip` 7108 = U2A's 5556 + U2A's 1552 ticks; BEGLOGO's skip 7485 (LOGOS ruling BL1) is
  this skip + PAM's 377 ticks. The three skips chain with no gap and no overlap.
- **The effect includes the landscape hold** (ruling PM2): ticks 0–195, U2A's Done picture
  unchanged, so U2A → PAM → BEGLOGO is gapless. The effect lasts 377 ticks (5.38 s).
- **The hold is drawn by the shared landscape crate**, exactly as U2A's Done phase draws it, in
  both styles (`effects/landscape`, ALKU draft §4.9).
- **Classic is the port's block-1 picture, exactly** (ruling PM3): the 40 frames held four ticks
  each, the original's integer palette washes. Outside the 320 × 200 frame it shows the frame's
  own margin colour (index 0 through the tick's palette): black in normal colours, white in the
  flashes.
- **Smooth separates the explosion from the landscape** (ruling PM4). The animation's background
  is U2A's picture re-graded through a 53-entry index map (frame 0 equals it but for a 20-pixel
  spark, §4.2). Smooth draws the shared landscape canvas through that grade, and adds each
  frame's difference from the background, in linear light. Inside the band this is the original
  frame, Catmull–Rom filtered; above and below it is the canvas's sky and ground with the cloud
  over them.
- **Smooth interpolates the frames with motion compensation** (ruling PM5): each in-between is a
  cross-blend of the neighbouring frames, each scaled about the screen centre by a per-pair
  measured factor. On held-out frames this predicts the real frame with two-thirds of a plain
  crossfade's error and half of a hold's (§4.5).
- **Smooth's washes are continuous and reach pure white** (ruling PM6), so the end meets
  BEGLOGO's pure-white lead-in (LOGOS ruling BL2). Classic keeps the original's 62/63 white.

### Success criteria

1. `remastered --part pam` plays PAM with its music, live, at any refresh rate, landscape or
   portrait, in both styles.
2. `--export` at 3840×2160 and 2160×3840 at 120 fps, deterministically.
3. The flash lands on the gate tick 196, where MUSIC0 first publishes (13, 1), and the white
   returns at tick 361 (classic) / is complete at 361 (smooth).
4. Classic's CPU reference equals the port's block-1 dumps at every tick 0–376: the hold page
   hashes to the port's (`0a68ffb9…`), and for 196–376 the index plane equals the port's at every
   tick and the RGB at the 14 ticks of Appendix A (by SHA-256).
5. The gate passes: tests, clippy `-D warnings` (debug and release), goldens.

## 2. Reference

The faithful port (https://github.com/waffleking32/SecondRealityRust):

- `bins/secondreality/src/parts/pam.rs` (`Pam`: `washes`, `WFADE`, `step`, `CopperState`);
- `crates/sr-assets/src/anim.rs` (`decode_ani`; frame n is a delta on frame n − 2);
- `docs/fidelity/pam.md`, `wiki/PAM.md`;
- upstream `PAM/OUTTAA.C` (the loop, `:46-64`; `wfade`, `:22-26`; the washes, `:36-37`),
  `PAM/ASMYT.ASM`, `PAM/COPPER.ASM`.

Assets (copied into `assets/PAM/` with a `PROVENANCE.md` entry; public domain, Unlicense):

| file | bytes | SHA-256 |
|---|---|---|
| `PAM/OUT.ANI` | 324,625 | `321d1142c5410bb0523787470a52651e282f92e76c89795c0b33d59c57c9c458` |
| `PAM/PAL.PAL` | 768 | `cb8c0d48b62cd9fb9a96b63a30967d2243e8b035deec39efaffcdd68dc75de00` |

`sr_assets::load_frames(OUT_ANI, Format::Ani)` gives 42 frames of 320 × 200 (the pinned tag
`v2026-10-31.0` has it); the loop draws frames 0–39 only (`OUTTAA.C:49`, `bugs.md` §11).
`PAL.PAL` is 256 six-bit entries (`sr_assets::pal::decode`). The landscape comes from
`effects/landscape` (`HOI.U`), not from PAM's assets.

## 3. Timeline

Ticks are counted from the part's start in block 1: **t = boot − 7508**. Every row was **measured
from the port** on 2026-11-02 with `secondreality --block 1 --headless --no-audio --dump-dir …
--dump-frames 7500..=7935 --positions …` (every frame dumped), and every tick 196–376 was
reproduced by the Python model of §4.4 (0 mismatches in RGB and index planes).

| t | boot | event | how it is known |
|---|---|---|---|
| 0–195 | 7508–7703 | the hold: U2A's page, unchanged (RGB `0a68ffb9…`, `.idx` `c51ba997…`) | measured: all 196 frames identical, = U2A's teardown frame 7507 and its hold from 5956 (`.idx` `c51ba997…`) |
| 196 | 7704 | MUSIC0 13:1 first published: `dis_sync()` reaches 10, the gate opens. Setup on the same tick: copy 63 up, mode set (video memory cleared to index 0), `frame_count = 0`. Screen: flat (251, 251, 251) | measured: RGB `1fef46de…`, index plane all 0 |
| 200 | 7708 | step 1: frame 0 drawn under copy 63: still flat white | measured: `.idx` changes to frame 0, RGB unchanged |
| 201 | 7709 | `wfade[1] = 32` shows: frame 0 half washed | measured: RGB `af29abe3…` |
| 200 + 4(f − 1) | | step f = 1..40: frame f − 1 drawn and flipped to | measured: every `.idx` change |
| 201 + 4(f − 1) | | its copy `wfade[f]` shows (the copper uploads it in the next retrace) | measured: every RGB change |
| 221 | 7729 | `wfade[6] = 1`, which is the same palette as copy 0: true colours from here, through 320 | measured: 7732 = 7733 in RGB |
| 317 | 7825 | `wfade[30] = 1`: still copy 0's colours (7824 = 7825) | measured |
| 321 | 7829 | `wfade[31] = 2`: the first visible rise of the wash | measured: RGB `bcc5d5d7…` |
| 356 | 7864 | step 40: frame 39, the last drawn | measured |
| 357 | 7865 | copy 56 (RGB `644acaf3…`, the reference scan's sample) | measured |
| 360 | 7868 | step 41: nothing drawn | measured |
| 361 | 7869 | copy 63: flat white again, through 376 | measured: RGB `1fef46de…` |
| 376 | 7884 | step 45, `close_copper`; the part ends | measured: manifest `starts` has BEGLOGO at 7885 |
| 377 | 7885 | BEGLOGO's tick 0 | measured |

The effect's duration is **377 ticks** (5.379 s).

Copy a of the palette is entry-wise `⌊(63a + (64 − a)·p) / 64⌋` (`OUTTAA.C:36-37`). Copy 63 is 62
in every channel except where PAL.PAL has 63 (entries 42 and 43), which stay 63; the flash and end
screens are flat because frames 0 and 39 use neither (nor does the cleared page). Copy 1 equals
copy 0: ⌊(63 + 63p)/64⌋ = ⌊63(p + 1)/64⌋ = p for p ≤ 63.

`wfade[1..=45]` (`OUTTAA.C:22-26`): 32, 16, 8, 4, 2, 1, 0 ×23 (f = 7..29), 1, 2, 4, 6, 9, 14, 20,
28, 37, 46, 56, 63 ×5 (f = 41..45).

**The port's other run.** `--part pam` (the anchored entry, `docs/fidelity/pam.md` §4) shows the
same pictures 4 ticks later in boot numbering: block-1 7709 (`af29abe3…`) is its 7713, block-1
7865 (`644acaf3…`) its 7869 (measured). Its music starts from a 7,310-poll pre-roll. The remaster
does not use it (ruling PM1).

### 3.1 Music Start

- `PAM_START = Start { song: "MUSIC0", order: 0, skip: 7108, pre_roll: 0, tick_offset: <found> }`.
- 7108 = 7508 − 400: block 1's clock first polls on frame 400 (U2A draft §3.2). It equals
  `U2A_START.skip + 1552` and `BEGLOGO_START.skip − 377`.
- `tick_offset` is found the PLZPART way with `skip` fixed: search 0..=20. Expect U2A's value (1);
  only `skip + tick_offset` decides the positions, so if nothing fits, report rather than move
  `skip`.

Measured (`--positions`, t = index − 7508):

| effect tick | published (order, row) |
|---|---|
| 0 | (12, 42) |
| 3 | (12, 42) |
| 4 | (12, 43) — first |
| 187 | (12, 63) |
| 188 | (13, 0) — first |
| 195 | (13, 0) |
| 196 | (13, 1) — first (the gate, sync code 10) |
| 204 | (13, 1) |
| 205 | (13, 2) — first |
| 370 | (13, 20) |
| 371 | (13, 21) — first |
| 376 | (13, 21) |

Also asserted: no tick before 196 publishes order 13 with row ≥ 1. PAM reads no `musplus`. Like
every effect since R1, the remaster's gate is the fixed tick 196, not a live read of the music.

## 4. PAM remastered

### 4.1 The viewport and recomposition (as U2A §4.1, ALKU §4.9)

- **Every shape uses `landscape::band_transform(frame)`**: `fit_inside(320, 180)` about (160, 90)
  in (u, v) units, where an original row is 1.2 units. This is the U2A and ALKU view, so the hold
  is pixel-for-pixel U2A's last picture in every shape.
- A frame pixel (x, y) of the 320 × 200 screen sits at u = x, v = 1.2·(y − 25); conversely
  x = u, y = 25 + v / 1.2. 16:9 shows exactly rows 25–175 (the painted band); 4:3 shows the whole
  320 × 200 screen; 9:16 shows 320 × 568.9 units, rows −137 to 337; shapes wider than 16:9 gain
  columns at the sides.
- **The explosion is centred on the screen.** Every frame's box of pixels that differ from frame 0
  is centred within half a pixel on pixel-index (159.5, 99.5) (measured: x for frames 1–20,
  before the ring reaches the sides at frame 21; y for all 39). In continuous coordinates (pixel i
  covers [i, i + 1)) the centre is **c = (160, 100)**, which is (u, v) = (160, 90): the output's
  centre in every shape.
- Measured extents of the difference from frame 0: frame 1 x 155–164, y 96–103; frame 13 x 79–240,
  y 87–112; frame 21 reaches x 0–319; frame 36 y 49–149; frame 37 first pixels below row 150;
  frame 39 y 14–185, the only frame with pixels above row 25 (3,822 in rows ≤ 26). So in 9:16 the
  whole explosion is on screen (rows −137 to 337) and nothing is cut vertically; horizontally the
  ring is cut by the frame's sides from frame 21, which matters only wider than 16:9.

### 4.2 The background and the grade

The animation was rendered over the landscape, re-graded:

- **Frame 0 = LUT ∘ U2A's page, but for a spark.** Over rows 25–174, frame 0's index equals
  `LUT[p]` where p is U2A's index − 192 (the panorama index; `U2ABG.UH` = panorama + 192, ALKU §4.2),
  at every pixel except **20 pixels at x 157–162, y 98–101**: the spark at the centre (U2A sky
  239 there). The 20 are that 6 × 4 box but for its four corners, which frame 0 has as the graded
  sky (36). Measured with the majority map below.
- **The LUT** (panorama index → PAM index, measured, with the band pixel count):
  0→36 (1), 1–22 → 1–22 (identity), 23→23, 24→23, 25→23, 26→24, 27→25, 28→26, 29→27, 30→28,
  31→29, 32→30, 33→30, 34→31, 35→32, 36→33, 37→33, 38→34, 39→35, 40→35, 41–47 → 36,
  48→37, 49→38, 50→39. (47 is the sky, 25,245 pixels; 1–3 are the dim stars.) Panorama indices
  51 and 52 do not occur in columns 320–639: they map to the LUT entry of the panorama index with
  the nearest HOI colour (Euclidean, 6-bit), ties to the lower index; this matters only in shapes
  wider than 16:9. Computed: **51 → 1** (HOI (11, 8, 11) ties entries 1 (10, 10, 10)
  and 5 at d² = 6; the lower wins) and **52 → 6** (HOI (13, 11, 13), nearest 6 (11, 11, 14),
  d² = 5).
- **The grade is darker.** Through PAL.PAL, 31,214 of the 48,000 band pixels have the same 6-bit
  colour as U2A's, and 47,699 are within 8 of it; the stars (U2A's shipped 10/30/63 greys) become
  (2, 3, 5), (5, 5, 7), (6, 6, 7). The original hides the change under the gate's flash; so do
  both styles here.
- **Rows 175–179 are painted** in frame 0 (indices 0–20, the ground), where U2A's page is black.
  Rows 0–24 and 180–199 are index 0.
- **The background page B** (320 × 200 indices): frame 0 with the 20 spark pixels replaced by
  `LUT[47]` = 36. So B = LUT ∘ page in rows 25–174, frame 0's rows 175–179, 0 elsewhere; and every
  frame k ≥ 1 differs from B only inside its difference box (§4.1) and the spark.
- **The PAM-grade panorama**: `Panorama { pixels: HOI's, palette: grade }` with
  `grade[p] = PAL.PAL[LUT[p]]`. Smooth's canvas is `landscape::canvas::build` of it: the same
  band, sky stars and ground blur as U2A's, in PAM's colours.

### 4.3 Colour

- A 6-bit value v is shown as v/63, sRGB-decoded (`srr_gpu::srgb`). The port's dump writes
  round(v·255/63).
- **Classic wash:** copy a(t), integer, from §3.
- **Smooth wash** in display units: d′ = w + (1 − w)·d, with **w = a_s(t)/63** (ruling PM6; the
  original's copy is exactly d′ = a/64 + (1 − a/64)·d before its floor). a_s is piecewise-linear
  in t through the knots (196, 63), (200, 63), and (201 + 4(f − 1), e_f) for f = 1..41, and 63
  from 361, where e_f is the effective copy: wfade[f], except 0 where wfade[f] = 1 (f = 6 and
  f = 30), because copy 1 shows as copy 0 (§3). So: pure white 196–200, 32 at 201, halving every 4
  ticks to 2 at 217, 0 from 221 to 317, then 2 (321), 4, 6, 9, 14, 20, 28, 37, 46, 56 (357) and 63
  at 361.
- **Smooth delta:** D_k = lin(PAL[F_k]) − lin(PAL[B]) per pixel, RGB, linear light, signed.
  D_0 is the spark only. It is not stored: `pam.wgsl`'s `pam_delta` forms it where it is drawn
  (§4.5 "Sampling D", §4.8).

### 4.4 classic

The CPU reference and the GPU pass compute the same thing:

- **Hold (t < 196):** `landscape_palette(landscape_classic_index(col, row))` exactly as U2A's
  classic Done phase calls them, with the HOI `LandscapeGpu` bound. After the gate classic reads no
  landscape.
- **From the gate (t ≥ 196):** frame index k(t) = none for t < 200, else min(39, ⌊(t − 200)/4⌋);
  copy a(t) = 63 for t < 201, `wfade[⌊(t − 201)/4⌋ + 1]` for 201 ≤ t < 361, 63 from 361. All from
  the whole tick ⌊t⌋.
- The cell is (⌊x⌋, ⌊y⌋) of the output pixel's centre. Rows outside 0–199, and every cell when k is
  none, are index 0. Columns outside 0–319 clamp to the edge column (TECHNO TC4; only wider than
  16:9). The colour is copy a's entry, /63, decoded.
- One sample, into `view`.
- A Python model of this rule (`effects/pam/tools/classic_model.py`, since removed; it is in
  the git history) reproduced every block-1 dump 196–376 in RGB and index plane. The Rust
  reference (`effects/pam/src/reference.rs`) now pins the same dumps.

### 4.5 smooth

- **Hold (t < 196):** `landscape_smooth(X, Y, lod)` exactly as U2A's smooth Done phase calls it,
  with the HOI `LandscapeGpu` bound.
- **From the gate:** base = `landscape_smooth(X, Y, lod)` at the same (X, Y) = (u + 320, v/1.2)
  with the **grade's** `LandscapeGpu` bound instead (same layout: the WGSL reads the crate's fixed
  bind-group globals, so one `LandscapeGpu` is bound a frame, HOI's for t < 196 and the grade's
  from 196); plus the explosion D(t) at frame coordinates
  (x, y); clamp each channel at ≥ 0; encode; wash (§4.3); decode.
- **Frame position.** φ(t) = clamp((t − 201)/4, 0, 40). At φ = k (t = 201 + 4k) the picture is
  frame k, aligned with the knot of its wash.
- **Motion-compensated in-betweens** (ruling PM5). With k = min(⌊φ⌋, 39), α = min(φ − k, 1),
  p = (x, y), and the
  per-pair scale S_k = (sx_k, sy_k) (componentwise powers):

  ```
  D(t, p) = (1 − α)·D_k(c + (p − c) / S_k^α) + α·D_{k+1}(c + (p − c)·S_k^(1 − α))     k ≤ 38
  D(t, p) = D_39(c + (p − c) / S_38^α)                                               k = 39
  ```

  The second line keeps the cloud growing, not frozen, for the four ticks to full white (357–361);
  from 361 the screen is pure white and D is invisible.
- **The scales** S_0..S_38 are fitted offline (Python, `effects/pam/tools/fit_scales.py`) and pinned as a table: for each
  pair, the (sx, sy) on a 0.01 grid in [1, 2] × [1, 1.6] (widened to [1, 3] × [1, 3] for pairs
  0–2, where the core grows fastest: the coarse fit put pair 1 at the old bounds) that minimises
  the mean absolute error of the warped D_k against D_{k+1} over D_{k+1}'s difference box. No
  pinned scale may sit on an upper grid bound (a test). S = (1, 1), a plain crossfade, is on the
  grid, so no pair can be worse than a crossfade on its own fit.
- **Evidence** (measured 2026-11-02, composite frames through PAL.PAL, 6-bit units, bilinear,
  every second pixel of the box; scripts `fit.py`, `mid.py`, `leaveout.py`):
  - pair fits on a coarse grid: the warp beats S = 1 on 36 of 38 pairs (all but
    5 and 7, best at S = 1); for pairs 15–37 the best scale is 1.10–1.13 in x and 1.07–1.15 in y, a
    steady growth of about 10 % per step;
  - **held-out mid-frames** (11 frames: S fitted on frames k and k + 2 only, frame k + 1 predicted at
    α = ½): mean error hold **3.32**, crossfade **2.40**, warp **1.61**. Warp is best on 9, ties on
    one (frame 7, S = 1) and loses on one (frame 11: 0.94 against 0.86, the core-dominated phase);
  - all 37 interior mid-frames with the pair-fitted scales: hold 2.74, crossfade 2.01, warp 1.28.
- **Pinned evidence** (`effects/pam/tools/fit_scales.py` and `midframe.py`: D in
  linear light, every pixel, full 0.01 grid, no pair on a bound): the warp beats S = 1 on 37 of
  39 pairs (5 and 6 best at S = 1; 7–10 by under 2 %); pairs 15–37 at 1.09–1.17 in x and
  1.05–1.16 in y. Mid-frames, 37 interior frames (2–38), linear-light units: pair-fitted hold
  0.01992, crossfade 0.01502, warp 0.00922 (0.614× the crossfade; the Rust test's threshold is
  0.7142×); held out (S fitted on k, k + 2 only) warp 0.00941 (0.627×), best on 35, tied (S = 1)
  on frames 6 and 7.
- **Sampling D.** *Replaced (sharp-pixels spec §4.10, and its ruling of 2026-11-19): D is not a
  precomputed texture. Two slots hold frames k and k + 1, each decoded through `srr-picture`
  (linear, α the mask F_k ≠ B), and B is decoded once; `pam_delta` samples the frame and B with
  `picture_sample` (de-ringed Catmull–Rom with mips) at the same position and level and returns
  D = α·(frame − B).* Address mode clamp-to-edge in both axes (D is 0
  at rows 0 and 199 in every frame, and horizontally the edge column extends the ring sideways,
  only wider than 16:9).
- **Where B and the canvas differ** (above and below the band, rows 175–179, columns past the
  frame), the delta is laid over the canvas: the cloud of frames 37–39 in rows 14–24 and 175–185
  (rendered over black) brightens the canvas's sky and ground. Inside rows 25–174 the canvas is the
  Catmull–Rom of the grade page, so base + D is the Catmull–Rom of the original frame (linear
  filtering commutes with the sum). With the `hoi-pam` art (2026-11-28, `assets/art/README.md`)
  the canvas is the art; under the cloud `pam_cover` blends it toward the grade's canvas without
  art, so the dense cloud still sits on the picture the frames were drawn on.
- **The stars under the explosion** (2026-11-19). The canvas draws the
  landscape's stars as sharp points (`landscape_stars_at`), and the background page B the delta
  subtracts has them taken out (`starless_page`). The frames are taken out the same way before
  they are decoded (`smooth_frame_texels`): outside its mask a frame texel is the starless page's,
  and inside it a star texel is the frame's own nearest non-star texel of its row. The original's
  frames keep each star at its place in the sky while the explosion's dust passes over it; the
  pinned scales move a frame's star texel off that place, and filtered at 12× it came back as a
  soft blob, twice where two frames blend, and as a halo next to a mask edge. Each frame instead
  records how much of each star it leaves (`star_visibility`: the star's linear-luminance contrast
  over the sky that frame fills it with, over its contrast in B, clamped to [0, 8], on the star's
  texels and their 8 neighbours), and the composite is
  `base − a·(1 − v)·stars + (1 − α)·D_k + α·D_k+1`, with v read at the unscaled frame position
  (the sky does not move) and blended as the frames are. Where the dust dims a star it fades;
  where the explosion's light lifts it (most stars of the late frames, by up to 7×) it brightens,
  as the original's star pixels do, but as a point in its place.
- One sample (full-screen pass, no geometry), into `view`.

### 4.6 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| hold | U2A's classic landscape | U2A's smooth canvas |
| background after the gate | the frames' own pixels, nearest | PAM-grade canvas: band, starry sky above, blurred ground below |
| explosion | the 40 frames, each held 4 ticks | the frame deltas, Catmull–Rom, motion-compensated in-betweens |
| washes | the original's integer copies, whole ticks, white = 62 | continuous, w = a/63, white = 63 |
| outside the frame | index 0 through the tick's copy (black / white); edge columns past 0–319 | canvas + delta |

### 4.7 Reuse

**From `effects/landscape` (ALKU draft §4.9), its existing API only:** `HOI_U`,
`Panorama::decode() -> anyhow::Result<Panorama>` (64-entry palette), `page(&Panorama, 320)` (the
hold page oracle), `canvas::build(&Panorama) -> Canvas`, `LandscapeGpu::new(gpu, &Panorama,
&Canvas)`, `landscape::WGSL` (`landscape_classic_index(col, row)`, `landscape_palette(v)`,
`landscape_smooth(X, Y, lod)`, reading the crate's fixed bind-group globals), `band_transform`.

PAM builds two `LandscapeGpu`s: HOI's (`new(gpu, &hoi, &canvas::build(&hoi))`, the hold) and the
grade's (`new(gpu, &grade, &canvas::build(&grade))` with `grade = grade_panorama(&hoi)`). Each
frame binds exactly one of them. Nothing in `effects/landscape` changes.

**`grade_panorama`** keeps HOI's pixels (indices 0–52) and replaces palette entries 0–52 with
`PAL.PAL[LUT[p]]`. Entries 53–63 are never referenced by a pixel or by the canvas's star
histogram (indices 1–11); they are set to HOI's own values unchanged, and a test asserts no pixel
uses them.

**Added by PAM** (`effects/pam`, package `pam`):

- `anim`: the embedded `OUT.ANI` and `PAL.PAL`, `frames() -> Vec<[u8; 64_000]>` (0–39),
  `palette() -> [[u8; 3]; 256]`;
- `wash`: `WFADE`, `copy(a) -> [[u8; 3]; 256]`, `classic_copy(tick)`, `smooth_wash(t) -> f64`;
- `grade`: `LUT`, `grade_panorama(&Panorama) -> anyhow::Result<Panorama>`, `background() -> [u8; 64_000]` (B);
- `timeline`: the constants of §3, `classic_frame(tick)`, `phi(t)`;
- `warp`: `SCALES: [(f32, f32); 39]`, the CPU warp sampler (for tests);
- `delta`: the 40 `D_k` (linear `[f32; 4]` per pixel) (not kept: D is formed in the shader,
  §4.5);
- `reference`: the classic CPU page at a tick (indices and RGB);
- `pass` and `pam.wgsl`: one full-screen pass with both styles;
- `effect`: `Pam`.

### 4.8 Rendering

Per frame, one encoder, one full-screen pass into `view` (1 sample). Bindings: one
`LandscapeGpu` set (HOI's before 196, the grade's from 196); frames as `Rg8Uint` 320 × 200 × 40
(r the index, g the mask F_k ≠ B); the tick's classic copy (256 entries) and smooth's uniforms (φ, α, k,
S_k, w, phase) written with `queue.write_buffer`. *Smooth's D textures were replaced (§4.5
"Sampling D"): smooth binds two decoded frame slots and B (`Rgba16Float` 320 × 200 with mips),
the star visibility (`R8Unorm` 320 × 200 × 40) and the grade's canvas without art
(`pam_cover`), and decodes a frame into a slot when a draw first wants it (`pass.rs`).* The
fetch count of the original plan (about 27 a pixel: two 9-tap deltas, one 9-tap canvas) no
longer holds.

### 4.9 Out of scope

- The port's `--part pam` alignment (ruling PM1).
- Frames 40 and 41 of the container (never drawn), the dead `ruudulle`, the FLI header's 41.
- The reference capture's late index plane at 7900 (A21): it is BEGLOGO's.
- The hand-over between parts in a full timeline: the chained skips make it gapless, the composer
  is a later concern.

## 5. Testing

- **CPU unit tests** (`effects/pam`):
  - the assets' SHA-256 values (§2); 42 frames decoded, 40 used, all 320 × 200;
  - **the port oracle, index planes:** SHA-256 of frames 0–39 equal the port's block-1 `.idx` at
    boot 7708 + 4k (Appendix A);
  - **the port oracle, RGB:** `reference::page(t)` hashed as round(v·255/63) RGB equals the
    port's `.rgb` at t = 0, 195, 196, 200, 201, 205, 221, 225, 252, 292, 321, 357, 361, 376
    (Appendix A);
  - **every tick 196–376:** `reference::page(t)`'s index plane equals the port's block-1 `.idx`
    (all 0 at 196–199, frame ⌊(t − 200)/4⌋ capped at 39 from 200), checked tick by tick;
  - the hold page: `landscape::page(&Panorama::decode(), 320)` through U2A's merged palette is
    `0a68ffb9…` (ALKU draft §4.2), the port's RGB at every tick 0–195 (a CPU test);
  - copy 63 is 62 everywhere except entries 42 and 43 (63); copy 1 equals copy 0; copy 0 is
    PAL.PAL; `WFADE` matches `OUTTAA.C:22-26`;
  - the LUT: `LUT[page − 192]` equals frame 0 over rows 25–174 at all but the 20 spark pixels
    (x 157–162, y 98–101); B differs from every frame k ≥ 1 only inside the box of §4.1;
  - the smooth wash knots, and that a_s is continuous and monotone between knots;
  - the scales: for every pair, the pinned S_k's error is ≤ S = (1, 1)'s, and no S_k sits on an
    upper grid bound; the **pair-fitted mid-frame test** (Rust, D in linear light, S_k·S_{k+1}
    at half powers, all 37 interior frames) gives a mean warp error below a threshold fixed from
    the linear-light ratio measured by `midframe.py` (the 6-bit composite measurement
    is 1.28 against 2.01, 0.64×);
  - the music anchors of §3.1, the gate test, the silent skip, and the chain sums.
- **GPU tests:**
  - classic at 1600 × 1200 (4:3; a cell is exactly 5 × 6 output pixels, and no pixel centre lies
    on a cell boundary) against `reference::page` at ticks 100, 201, 252, 321, 357: every cell
    within 1/255 per channel;
  - smooth at an α = 0 tick with w = 0 (t = 261, frame 15) at 320 × 180: pixels whose 3 × 3
    frame neighbourhood is uniform equal classic within 2/255;
  - the hold: both styles at t = 100 equal U2A's Done render at the same size within the golden
    tolerance (when `effects/u2a` exists; else against `landscape`'s own Done colour);
  - smooth is continuous: t = 262.0 and 262.5 differ; classic's do not.
- **Golden images:** 320×180 and 180×320, both styles, at t = 100 (hold), 198 (flash), 214 (early
  ring under wash 4), 262 (mid ring), 300 (wide band), 330 (the rising wash), 352 (the dome),
  370 (white): 32 PNGs.
- **Effect tests:** name `pam`, duration 377 ticks; rendering is a pure function of time (tick 300
  cold equals tick 300 after 360 and 120).
- **By hand:** live smoothness at 120 Hz+, and the U2A → PAM seam (run both at t = U2A's end).

## 6. Rulings to confirm

- **PM1 — music: block 1's alignment**, MUSIC0 order 0, skip 7108 (= U2A 5556 + 1552 =
  BEGLOGO 7485 − 377), not `--part pam`'s pre-rolled entry (pictures 4 ticks later). Cost if
  wrong: timing shifted by a few ticks against `--part pam`; the demo's chain is matched.
- **PM2 — the effect includes the 196-tick landscape hold** (duration 377). Cost if wrong: 2.8 s
  of still landscape at the start of `--part pam`.
- **PM3 — classic is the port's block-1 picture exactly**, frames held 4 ticks, integer washes;
  outside the frame index 0 through the tick's copy (black / white, no bars), edge columns past
  0–319. Cost if wrong: look only.
- **PM4 — smooth: the explosion as a linear-light delta over the shared landscape canvas,
  re-graded through the measured LUT.** Cost if wrong: in 9:16 the cloud of the last frames lies
  over a starry sky and ground the original never had (it is cut at the original's frame top
  otherwise only by its own shape).
- **PM5 — smooth: motion-compensated in-betweens** (per-pair radial scales about the screen
  centre, fitted and pinned), in place of holding frames or a plain crossfade. Cost if wrong: a
  slight swim in the early core frames (5–11), where the warp is neutral or marginally worse.
- **PM6 — smooth washes are continuous and pure white** (w = a/63, through the effective copies,
  so copy 1 counts as 0), meeting BEGLOGO's 255 lead-in;
  classic keeps 62 (251), as block 1 shows it. Cost if wrong: smooth's whites are 4/255 brighter
  than the original's.
- **PM7 — smooth keeps the cloud growing past frame 39** (S_38 extrapolation, 357–361). Cost if
  wrong: none visible (under 56/63–63/63 white).
- **PM8 — D sampled Catmull–Rom with the SR1 de-ringing clamp**, clamp-to-edge. Cost: look only.
  *Since 2026-11-19 the frame and B are each sampled with `picture_sample` (the same de-ringed
  Catmull–Rom, with mips) and D is formed from the two (§4.5 "Sampling D").*

## Appendix A. Oracle hashes (port, block 1, measured 2026-11-02)

Frame k's index plane (= the port's `.idx` at boot 7708 + 4k):

```
 0 e0f6aabe873ee016e5a99a0b08166d2f09458c8f4fbf4ce0fb2fdf36b1d1be3b
 1 243341f06473dd56218a1403ef1c9832b2d7cc3baa1ab0a09aa917e90b2c7ad4
 2 7a50b2babee3de113a97b36d1dba092d50c5bdc558844153bd41244cab1a8a0a
 3 6c51fef197067ea4da26dbf0393cd5a16eafb2fa2ec1c02c9b84a97f080b4bf0
 4 0646e8431383eda928391d2962ffb0913f1dd777888794ca4899d40845576a1d
 5 9e89ed1098cb93ffb08e9d790e902379595aae431b09670aa0d6eb893140266a
 6 456d032b46d56d46d6f277e0a1b2ae65e7db3fd3996e0ac5d61177c0a739bd55
 7 81601c85efd9d0bcaca4738f490a4ce2bbc6f0b950c0284514f9e0f39f36ec00
 8 c67e34a08704d3a2460c18ef96b48ea3133bf135e06fbf0132e53c92414584e0
 9 747a2d439cbf9d8dbebae4dc4b48a297854e3cf6ffc2a16940c25775e71719c4
10 0c0f4b75603def34cdb11091ee447cbcd887bc208d6c52c0e8526c17d7795052
11 3851a4e981756e57739dc4df34a10f03ef93d1194364dd030b4add131132c6f6
12 adc2e59d526f16639d1452d85b6afe6c9511134d8ccfb3857c2fd9d5c70b1747
13 2cf0875c313dba1dceeaa0f4f61386e96668a374ccf675be98d9ec8fbfabfe3b
14 86dd3949420ec9fed6f130d4b0068a6578cbefb32279337fa7207a7adce3a2f0
15 551d68c0562a5b5caa7a48d9294cd09b6b1bc4b2becc5bc71de704affd7b1674
16 23b8a5a10f24b34a8a8fcdc2a819bbc5b5f26c2b0d7a85af857bf3f8a6c4e855
17 67b0d90aed55846f096bb4f36942d3c5eb4fac0f1a77f36388ff12eb5eb479d4
18 9ff83bd297da76f25360b13230e9e72884beb6b7ac84b7afa234c121ee401910
19 2194c776de04fe09a281adfde66032ee2d6a627ec01b8dd9e670093ae5ffdb1c
20 4e8df8ecd228c163f2754290e9f9a1d68d8041d0dc8c54e5d6b947ba62576a8a
21 655a6ea6cdf90233e4373798ddce5578fee8164cb7fc1cb33f7ee62b82c42ea9
22 70c782fbbea0a393c60bd7362bfb5a1d7e96b4223c516ef5dd97b7b911d1a2b9
23 95ff1e98c9595757e53710e878b8aed1a503df0da92aba413413341e6614ce79
24 2a476a3a032753f2c3328b0a33d9e50323459b230125b9de97b60e3e4b6fd578
25 570958086fbd1e2fb6c872e2e31e5dab0e682f151c5c2259d067bf3271033d85
26 18aeb4df7c479708f998d826f1ab70886f6ad85e0d9865777bc5bea7f5166117
27 714b5e3893ca22b62ac0e489ac66835694dc4982e7783be74c4a337f755c44b1
28 68d0bebefd2741d522ca373db255fa52a15b19611768aea9ce8cea12ac8c9fa8
29 50c7eb28e1c2af450afaec881a37630716707038668244f07e96f3d6ec726bc4
30 60b24882fc723a7d59c9945f1508957ea08da66811471f1504c2a4744b4756f0
31 d4517d89317358e8daab8dfb4bbbb5c3232950c52ab2edd3a92309efcbcda85e
32 f986a255780642fb36399e7515f0baddc2f01a16216cdc92a2c47f50550d9736
33 5947721e42f4af70d86604612ea51ca31b7eec939d4e486a24956f7db9ebc33d
34 d4b97505165fcce06857b1fe49f8545fdd663d65560a3d6724bc8a14b13cbf3e
35 693ebde6793d76d207e866716358d4e588c23d16b6c46ffb32601e57057501eb
36 d9797cfd990fd43d7f52a69dbaeedb195c756259e30d112b6063a9df376decd1
37 a4d1d3356e173074ed9437347843f4449c3fec1ab8e658e1e756db2226038150
38 f5480708df91e4eb59ad2cd9b9490f5bb1753f074d2b007d4fb19f6382068496
39 95dd56f93896f89fe2bd44d9d98d9102d17b092a03f511112b669bd4148b1fe9
```

RGB at effect tick t (the port's `.rgb` at boot 7508 + t, 320 × 200 × 3):

```
  0 0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6   hold (= 195)
196 1fef46de229b96373d36639c7250856afa2d5b39c1401a2f4d55511cd597aee0   flat white (= 200, 361, 376)
201 af29abe339b9f4f574d3784fbcb135b61290ec6aa59e5c4f240822d893a5d497   frame 0, copy 32
205 12afb7e5f147a537fd2be077c770d4f3ea2e78cc53bd12f173fd9e591e955070   frame 1, copy 16
221 9db100c9534fa43e2f1aefa966ab02f2625c5f5f6dd132a92848e01163bd3459   frame 5, copy 1
225 321750d70636de24e2dd0f14164f0570f674aef05fbb02880b00a4c72f8167e0   frame 6, copy 0
252 5106c27c92e3ddd9922758eaa8fecc1936363dcf8d20c24b862c5a28bd8c2c40   frame 13, copy 0
292 3983fbe168fbf9fa9dde836c1e9780758022699f25288f10ec973a80517930d6   frame 23, copy 0
321 bcc5d5d77622092677f811ab91fe455a1ba57cfa3fd7b1996e846d7993349be3   frame 30, copy 2
357 644acaf305d912309e08d1fd2c4768e9af01d59eaef77a71e0f2aefc94d24025   frame 39, copy 56
```

The index plane at 196–199 is all 0 (`4f798803…`, the cleared memory).
