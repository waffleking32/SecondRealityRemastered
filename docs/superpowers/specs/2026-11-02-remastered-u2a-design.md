# Second Reality Remastered: U2A

Date: 2026-11-02. Status: approved by controller under the user's autonomy grant. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface as amended, §3 time, music and output, §5 testing, §6 rules). Nothing here
changes the foundation.

U2A is the second effect built on Psi's VISU vector engine. It **reuses the engine that the U2E
plan (`.superpowers/drafts/2026-11-02-remastered-u2e{-design,}.md`) builds**, and U2E is
implemented first. §4.8 states exactly which U2E interfaces U2A consumes, the one refactor that
makes them shareable (U2A's Task 1), and what U2A adds. Its **landscape is ALKU's**: ALKU, also
implemented first, builds the shared crate `effects/landscape` (package `landscape`; ALKU spec
`docs/superpowers/specs/2026-11-02-remastered-alku-design.md` §4.2 and §4.9), and U2A samples it
(§4.2) instead of drawing `U2ABG.UH`.

## 1. Intent

U2A is block 1's second part ("Alkutekstit II", by Psi). ALKU's night landscape stays on screen,
still. After about 15 s, on a music cue, a huge flat-shaded craft (`"Sippi"`) slides in overhead,
its underside filling the top of the sky, and recedes toward the horizon. Then three Gouraud-shaded
ships (`"s01"`) burst past the camera, bank, and shrink into the distance with it. The part ends
on the bare landscape, which PAM keeps showing.

The binding decisions of the foundation apply unchanged:

- 4K, ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`, with creative liberties allowed;
- the effect a pure function of time.

### Choices made for this effect (stated, not asked; §6 lists them as rulings to confirm)

- **The run being remastered is the demo's block-1 run, not the port's `--part u2a` run**
  (ruling UA1). A `--part u2a` run starts MUSIC0 at order 0 on frame 0, so its gate opens at tick
  6,586 (94 s of still landscape). In block 1, U2A starts at boot 5,956 with the music already at
  9:57, and its gate opens 1,030 ticks later. The remaster uses `Start::skip` to start the music
  where block 1 has it, as TUNNELI does (ruling T2).
- **The landscape is artwork, and it is ALKU's.** `U2ABG.UH` is ALKU's 640-column panorama
  (`HOI.U`) cut at column 320, so U2A draws `landscape::Panorama` at column offset 320, exactly as
  ALKU's last frame does (§4.2). Its painted band is rows 25–174, exactly the VISU window and
  exactly 16:9. Classic keeps the original's black above and below the band in shapes taller than
  16:9, and shows the panorama's real columns at the sides in wider ones. Smooth samples ALKU's
  canvas: a star field over the whole panorama's sky above, and below the band the painted ice
  continued toward the viewer in perspective (ALKU's ruling AK-M2) (ruling UA5, after TECHNO's
  TC6, LNS&ZOOM's LZ8 and ALKU's AK3).
- **The ships are not clipped to the window.** The original clips them to rows 25–174 of a
  full-screen picture. The remaster draws them over the whole output, in every shape and style
  (ruling UA3).
- **Continuous motion.** The original's four-page ring shows only 117 of the stream's states, each
  held for 1–7 ticks, mostly 4–5 (about 15 fps), after a start-up that skips 8, 8 and 4 states. The remaster
  plays the stream at one state a tick on a straight line fitted to the original's display (§3.1,
  ruling UA2).
- **Lead-ins.** The stream switches the Sippi on at state 17 and one ship at state 260 while they
  are already partly in a taller view. Before those states, their poses are extrapolated back to
  where they are wholly behind the camera, so nothing pops in at the top of 9:16 (§4.3, ruling UA4).
- **Classic is the original's picture; smooth is a remaster.** Both are U2E's two object
  renderers (U2E §4.5, §4.6), over the landscape instead of U2E's void or world pass. Smooth also
  fades the last, tiny ships into the landscape instead of cutting them (ruling UA6).

### Success criteria

1. `remastered --part u2a` plays U2A with its music, live, at any refresh rate, landscape or
   portrait. `--style classic` and `--style smooth` both work.
2. `--part u2a --export out.mp4 --size 3840x2160 --fps 120` writes the whole part deterministically
   (1,552 ticks, 22.14 s), and so does `--size 2160x3840`.
3. The gate (1030), the first ship pixels in the band (≈1069–1071), the ships (1308, all three by
   1321) and the
   teardown (1551) land on the ticks of §3, which are the port's.
4. The CPU reference reproduces the port's frames exactly: equal SHA-256 at the eleven stream
   states of §5 and at the hold. The GPU classic frame on the original's grid matches that
   reference within the §5 tolerance.
5. U2E's tests, oracle hashes and goldens pass unchanged after the refactor (§4.8).
6. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and wins over any number here.

- `SecondRealityRust/bins/secondreality/src/parts/u2a.rs`: the acts, the pre-gate hold, the
  palette merge, the gates, the teardown.
- `parts/visu/mod.rs`: `Scene::step_frame`, `Ring` (`Variant::U2a`: `isr`, `next_page`,
  `schedule`, `queue`), `Driver::draw_frame`, `order_instances` (U2A's city hacks, dead here),
  `pick_list`, `F_DEFAULT`. `parts/visu/math.rs` and `draw.rs` as for U2E.
- `SecondRealityRust/wiki/U2A.md`, `docs/fidelity/u2a.md` (the timeline, the 7300 calibration,
  A28/A29/A32), `docs/fidelity/visu.md` if present.
- `crates/sr-assets/src/visu.rs` (already used by U2E), and `sr_assets::load_any` for `U2ABG.UH`
  (a test asset only, §4.2). In this repo, `effects/landscape` (ALKU's) for the landscape.
- The original sources: `upstream/SecondReality/VISU/C/U2A.C`, `VISU/VISU.C`, `ACALC.ASM`,
  `ADRAW.ASM`, `AVID.ASM`.
- The assets, in the port's `assets/VISU/C/`: `SCENE/U2A.00M`, `.0AA`, `.0AB`, `.001`–`.003` and
  `U2ABG.UH`. The seven files total 100,313 bytes.

| file | bytes | SHA-256 |
|---|---|---|
| `SCENE/U2A.00M` | 796 | `02a05d721a63ebca33aa1613f0c60630c85300ac6258fa08874c9e43a9ae090e` |
| `SCENE/U2A.0AA` | 8 | `b15348c8f462384c01e83b6d499c6faf3f96808f5aa07c6bab4b65b36b4445d4` |
| `SCENE/U2A.0AB` | 16,081 | `16cb21d60d680993f62db1e81e2db0e71b064e83aec1521c7ddd7a5cfc86c2f3` |
| `SCENE/U2A.001` | 8,928 | `b2a0cfa9a7716c212c2fe1291632e5b7ddec26f2182611da5826cf94dd17732b` |
| `SCENE/U2A.002` | 7,684 | `bb81e69bc0b2764e09e623f2d78ef451f63941db1630cadc55f7d77bc352633d` |
| `SCENE/U2A.003` | 2,032 | `4bd72dc7e4ff2c8b00bae2c12a767944352d8c29ae5735a9336f425734899387` |
| `U2ABG.UH` | 64,784 | `3016e5b28ae4b06842a87fa1637d57e7277221d035d84a4f16cad6459b786da2` |

(`U2A.0AA` is byte-identical to `U2E.0AA`: both name scene 1.)

## 3. Timeline

Ticks are counted from the part's start in block 1: **t = boot − 5956**. Every row was **measured
from the port** on 2026-11-02 with `secondreality --block 1 --headless --no-audio --dump-dir …
--dump-frames 5956..=7510 --positions …` (all 1,555 frames dumped), or is derived from a measured
anchor and a replay of the port's `Ring` (marked *derived*; the replay reproduces every measured
page change from tick 1069 on, §3.1).

| t | boot | event | how it is known |
|---|---|---|---|
| 0–1029 | 5956–6985 | the hold: `U2ABG.UH` under the merged palette, unchanged | measured: every frame 5956–7024 has the same `.idx` (`c51ba997…`) |
| 1030 | 6986 | MUSIC0 11:47 is first published; the gate (`order > 10 && row > 46`) opens. Ring, copper and the first draw (state 0: the bare landscape) on the same tick | measured: CSV |
| 1030–1068 | 6986–7024 | the ring's start-up: states 0, 1, 2, 3, 11, 19 are displayed, none with a pixel in the window (the Sippi is on from state 17 but wholly above row 25 until state 22) | measured frames + *derived* |
| 1069 | 7025 | first object pixels: state 23, the Sippi's leading edge at rows 25–26 (404 pixels) | measured |
| 1069–1550 | 7025–7506 | steady state: state S first shows at **t = S + 1046**, for all 111 displayed states S ≥ 23, and is held 1–7 ticks (4: 61 states, 5: 40, 3: 3, 6: 3, 7: 1, 2: 1, 1: 2; states 23 and 504 show for 1 tick, 44 for 2) | measured: page changes equal the replay's |
| ≈1145–1200 | ≈7101–7156 | the Sippi's underside spans the full width at the top of the band (≈13,000 pixels at 7150) | measured |
| 1308 | 7264 | state 262 is displayed: ships 1 and 4 are on (from state 260) | measured + stream |
| 1321 | 7277 | state 275 is displayed (18.85 s): all three ships (instance 5 is on from state 271) | measured + stream |
| 1343 | 7299 | state 297 (the port's 7300, A29) | measured; `docs/fidelity/u2a.md` §5 |
| 1550 | 7506 | state 504, the last drawn picture: 14 object pixels at x 156–161, rows 95–99 | measured |
| 1551 | 7507 | the stream's END: the teardown clears all four pages to the landscape | measured: 7507 `.idx` = 5956's |
| 1552 | 7508 | PAM starts, holding the landscape | measured: manifest `starts` |

The effect's duration is **1,552 ticks** (22.14 s). After it, the bare landscape holds.

### 3.1 The stream and the ring

- The stream `U2A.0AB` holds 522 frames: 521 drawable frames and the END. State s is the scene
  after s frames have been parsed (s = 0..=521). The fov byte is `0x22` in every drawable frame.
- The camera is set by frame 0 and never moves again: `cam` is constant from state 1 on.
- The ring (`Variant::U2a`) draws state 0 at the gate tick, then states 1 and 2 on the next two
  ticks, waits out its 16-retrace start-up, and then parses 8, 8, 4 and 1 frames on four draws:
  the first seven draws parse 1, 1, 1, 8, 8, 4, 1. On screen: state 0 at 1030–1046, 1 at 1047,
  2 at 1048, 3 at 1049–1056, 11 at 1057, 19 at 1065, 23 at 1069.
  After that, `avgrepeat` settles into pages of 4–5 retraces that each advance the stream by as
  many frames: on average exactly one state a tick (297 at t = 1343, 504 at t = 1550).
- Over t ∈ [1069, 1550], the line **s(t) = t − 1048** is within −2..+4 states of the displayed
  state, with mean −0.25: it passes through the middle of each held page. *Derived* from the
  replay, which matches all measured page changes.
- The END is parsed on the loop tick at gate + 521 = 1551, which tears down. States 505–521 are
  parsed but never shown.

### 3.2 Music Start

- `U2A_START = Start { song: "MUSIC0", order: 0, skip: 5556, pre_roll: 0, tick_offset: <found> }`.
- Block 1 starts MUSIC0 at order 0 (`music_for_part("u2a")`, `MAIN/U2.ASM:766-786`); its clock's
  first poll falls on frame 400 (`BLOCK_ONE_MUSIC_START_FRAME`), and the `--block 1` manifest
  says `start_frame` 404 with 4 pre-polls. U2A's tick 0 is boot 5956 = 400 + 5556.
- `tick_offset` is found the PLZPART way, with `skip` fixed at 5556: search 0..=20 for the value
  under which every anchor holds. Expect 1 (GLENZ's and TUNNELI's value for a run with no
  pre-roll). Only `skip + tick_offset` decides the positions, so if nothing fits, report rather
  than move `skip`.

| effect tick | published (order, row) |
|---|---|
| 0 | (9, 57) |
| 5 | (9, 57) |
| 6 | (9, 58) — first |
| 618 | (10, 63) |
| 619 | (11, 0) — first |
| 1029 | (11, 46) |
| 1030 | (11, 47) — first (the gate) |
| 1178 | (11, 63) |
| 1179 | (12, 0) — first |
| 1546 | (12, 41) |
| 1547 | (12, 42) — first |
| 1551 | (12, 42) |

Also asserted: no tick before 1030 publishes `order > 10 && row > 46`. U2A reads no `musplus`.
The second gate (order 12, row 55) is dead in the original: the END comes first. The remaster,
like the port, never reaches it.

## 4. U2A remastered

### 4.1 The viewport and recomposition (as U2E §4.1)

- **The window.** `vid_window(0,319,25,174,512,9999999)`, as U2E. Rows are 1.2 square units, so
  the window is 320 × 180 units, exactly 16:9. A projected point (x′, y′) maps to u = x′ + δx and
  v = 1.2·(y′ + δy − 25), with U2E's δx, δy (fixed by U2E's Task 4).
- **Projection, both styles.** x′ = 360·X/Z + 159 and y′ = 316·Y/Z + 99, in camera space (x right,
  y down, z forward). 360 and 316 are `camera_angle(0x2200, 225)`. The vertical focal length is
  316 × 1.2 = 379.2 units against 360: the original's 5.3% vertical stretch is kept, as U2E's
  ruling U4 keeps its own.
- **Every shape uses `Framing::fit_inside(320.0, 180.0)`, centred on (160, 90)**, i.e. U2E's
  `view_transform`. 16:9 shows exactly the band; 4:3 shows the original's whole 320 × 200 screen
  (30 units above and below); 9:16 shows 320 × 568.9 units (194.4 above and below, 162 original
  rows each); wider than 16:9 gains view at the sides.
- **No window clip (ruling UA3).** No outcode test culls anything. The GPU clips to the output and
  both styles clip at the near plane Z = 512, as the original's `clipnear` does.

### 4.2 The landscape

U2A's landscape is **ALKU's shared landscape** (`effects/landscape`, ALKU spec §4.2 and §4.9):
`landscape::Panorama` (`HOI.U`'s 640 × 150 painted band and its 64-entry 6-bit palette), sampled
at **column offset 320**. U2A decodes no picture for drawing.

- **`U2ABG.UH` is the panorama's page at column 320.** It decodes (`sr_assets::load_any`) to
  320 × 200 indices with a 64-entry palette, and equals `landscape::panorama::page(&p, 320)`
  exactly: pixel (x, 25 + y) = panorama(320 + x, y) + 192 for y < 150, rows 0–24 and 175–179 are
  192 and rows 180–199 are 0, all black; its palette equals the panorama's. It stays in the repo
  as the test asset that pins that equality, and `scene::background()` is `page(&p, 320)`.
- **The merged palette** (`U2A.C:152`): `U2A.00M`'s entries 0–191, then the picture's 0–63 at
  192–255. The picture uses index 0 and 192–242. Spot values: 0 = (0, 0, 0), 192 = (0, 0, 0),
  193 = (10, 10, 10), 195 = (63, 63, 63), 239 = (0, 0, 3), 191 = (53, 0, 0) (the scene's).
  Entries 192–255 are `landscape_palette(0..64)`, so the landscape draws through the panorama's
  palette and the objects through the merged one, with the same colours.
- **The painted band** is page rows 25–174, panorama columns 320–639. The sky is panorama index 47
  (page 239) with stars; row 174, the ground's edge, is page indices 206–212 (dithered
  greys-blues, e.g. 209 = (7, 8, 14)).
- **In the reference frame**, page pixel (x, Y) is the cell [x, x+1) × [1.2(Y − 25),
  1.2(Y − 24)): the band is exactly the window. Reference (u, v) is panorama position
  (X, Y) = (u + 320, v/1.2), band row Y. The landscape pass takes an output pixel to (u, v)
  through the inverse of `landscape::band_transform(frame)`, which is U2E's `view_transform`
  (`fit_inside(320, 180)` about (160, 90)), and calls the shared pixel rules ALKU's pass also
  calls: `landscape_classic_at(u, v, 320)` (classic, with `LANDSCAPE_TIE_BIAS`),
  `landscape_view(u, v, 320.0, lod)` (smooth) and `landscape::canvas_lod(xform, width)` (its
  level of detail), so ALKU's last frame and U2A's first match pixel for pixel. About 14% of
  180 × 320's pixel centres sit on cell boundaries, so a local copy of these rules is a risk.

**Classic** samples the index panorama nearest-neighbour: `landscape_classic_at(u, v, 320)`, the
index at (⌊u⌋ + 320, ⌊v/1.2⌋) with the floors nudged off ties, column clamped to 0–639, black off the band (Y < 0 or Y ≥ 150), through
`landscape_palette`, `/63`, sRGB-decoded. So:

- 4:3 is the original's screen; 9:16 shows the original's black above and below the band, and the
  ships fly over that black. This is the established rule for artwork in classic (TC6, LZ8, AK3);
- 16:9 and narrower shapes are unchanged from the picture;
- in shapes wider than 16:9, the left margin shows the panorama's real columns (< 320), as ALKU's
  last frame does, and the right margin repeats column 639.

**Smooth** samples **ALKU's canvas** (`landscape::canvas`, built once on the CPU in linear light
and uploaded by `landscape::LandscapeGpu`) through `landscape_view(u, v, 320.0, lod)`, which is
`landscape_smooth(u + 320, v/1.2, lod, 480.0)`:

- the band, rows 0–149 of the panorama, as the picture;
- **above the band**, `canvas::EXTEND = 400` rows of sky: index 47, or a star drawn from the
  **whole panorama's** star statistics (`canvas::STAR_COUNTS` over `canvas::SKY_CELLS`: 959 stars
  in 40,430 cells, 2.37%) by a fixed integer hash of (panorama column, canvas row). The star field
  is in panorama coordinates, so U2A's sky continues ALKU's exactly;
- **below the band**, the ground is the painted ice plain continued toward the viewer in
  perspective (ALKU's ruling AK-M2): the canvas holds the ice rows below the band
  (`canvas::ground_source_row`, mirror-repeating, at band row 149's brightness), and
  `landscape_smooth` magnifies them about the view's centre column `centre`, which for U2A is
  **480** (panorama column 160 + 320). At the band's edge the magnification is 1, so the band runs
  on into the ground with no line;
- **horizontally**, past panorama column 639 (U2A's right margin in shapes wider than 16:9) the
  canvas mirrors instead of clamping: position X shows 1280 − X, mirrored at column 640. Left of
  the band, the margin shows the panorama's real columns. Vertically it clamps;
- Catmull–Rom (the 9-tap bilinear form) in linear light, mip-mapped as LZ5 is, de-ringed, so the
  12× upscale at 4K stays soft and stars stay round.

### 4.3 The scene, the replay and the poses

- **Loading** (U2E's loader, §4.8). `read_master` gives `conum` 6: the camera and five instances,
  of objects `[1, 2, 3, 1, 1]`. Objects load once and are shared by duplicates.
  - `U2A.001` `"s01"`: 159 vertices, 124 faces (113 `F_GOURAUD|F_SHADE32`, 10 `F_GOURAUD|F_SHADE16`,
    1 flat `F_SHADE32`), bases 0, 32, 64, 128. Instances 1, 4, 5.
  - `U2A.002` `"Sippi"`: 285 vertices, 75 flat `F_SHADE16` faces, bases 0 and 4. Instance 2.
  - `U2A.003` `"moottori"`: 45 vertices, 20 faces. Instance 3, **never on**.
  - The master's city byte (15) is 0, so U2A's city hacks never run (`docs/fidelity/u2a.md` §6).
- **The replay** (U2E's, §4.8) keeps for every state s = 0..=521 the camera, each `r0` and each
  `on`. On spans: instance 2 [17, 521]; instance 1 [260, 514]; instance 4 [260, 519]; instance 5
  [271, 517] and [521, 521]; instance 3 none. Every on instance moves at every state.
- **The camera** is constant from state 1: `cam.m` ≈ [−1, 0, 0; 0, 0, −1; 0, −1, 0] (entries
  −16385, 0, 0, 0, 10, −16384, 0, −16384, −10) with t = (−221, −323, 7088). World −y is forward.
- **The Sippi carries scale** (its diagonal falls from ≈ 16,000 to ≈ 2,600–9,100 by state 521).
  **The `s01` matrices are reflections** (det ≈ −0.9999, e.g. [−16095, 0, 3057; 0, 16384, 0;
  3057, 0, 16095] at state 260). Neither matters to the integer pipeline; the GPU uses no winding
  cull (facing is decided on the CPU, as in U2E).
- **Poses at continuous s** (U2E §4.3's rules): `r0` is interpolated entrywise between ⌊s⌋ and
  ⌊s⌋ + 1 when the instance is on at both; never across a toggle. The camera needs no
  interpolation.
- **Lead-ins (ruling UA4).** For an instance whose first on-state is a, at states s < a the pose is
  extrapolated linearly from states a and a + 1: `r0(s) = r0(a) + (a − s)·(r0(a) − r0(a + 1))`,
  for s ≥ b, where b is the latest whole state below a at which no vertex is in front of the near
  plane. Before b it is absent. Measured with the float pipeline:
  - instance 2 (Sippi): a = 17, b = 2. At state 17 it has 26 vertices in front of the near plane,
    9 of them inside the 9:16 view and none inside the band;
  - instance 1: a = 260, b = 253. At 259 and 258 one vertex is in the band;
  - instances 4 (a = 260) and 5 (a = 271): b = a, already wholly behind the camera; no lead-in.
  Span ends never matter: s stays below 504 (§4.4), and every span runs past 514.
- **Integer poses** for classic's decisions at whole state n are the replay's `r0` where the
  instance is on, otherwise the rounded lead-in pose (U2E's `pose_int` rule).

### 4.4 Continuous time

| t | phase | what is drawn |
|---|---|---|
| [0, 1048) | Hold | the landscape |
| [1048, 1551) | Flight | the landscape, then the instances present at s = t − 1048 |
| [1551, ∞) | Done | the landscape |

- In Flight, s = t − 1048 (§3.1), a real number in [0, 503).
- State 0 has nothing on; states 1–16 only the Sippi's lead-in from state 2.
- Classic's decisions use n = ⌊s⌋ (U2E ruling U9). Smooth uses s throughout.
- The music gate (1030) changes nothing on screen in the original (the palette re-upload is the
  same palette), so the remaster has no event there.

### 4.5 classic

U2E §4.5 unchanged, with U2A's data:

- **Decisions** from the integer pipeline at n = ⌊s⌋ over the present set (stream on set plus
  lead-ins): the painter's order (`order_instances` with no hacks), the picked lists, flat colours
  and Gouraud vertex colours; field of view from the replay's per-state fov, `0x22` (`0x2200`) at
  every state.
- **Geometry** from the interpolated float poses at s; facing in float at s.
- **Drawing**: all faces in one draw call in painter's order, no depth, 1 sample, into `view`,
  over the landscape pass (§4.2). Colours from the merged palette, `/63`, sRGB-decoded.
- **Ends**: objects stop at t = 1551, as the teardown.

### 4.6 smooth

U2E §4.6's object rendering unchanged (reversed-Z depth with coplanar layers, 4× MSAA, the
original's light in float, per-pixel for Gouraud, ramp interpolation in display units), with:

- **No world pass.** The canvas (§4.2) is drawn first, full screen, into the MSAA target, with
  depth 0 (reversed Z: infinitely far).
- **The end (ruling UA6).** From t = 1535 to 1551 the objects fade into the landscape: after the
  object pass, the canvas is drawn again over the whole target with constant alpha
  f = (t − 1535)/16, which mixes every object pixel toward the landscape behind it and leaves
  landscape pixels unchanged. At 1535 the ships are about 6 × 6 original pixels at the vanishing
  point (state 487); at 4K the original's cut would pop a 60-pixel cluster.
- **The palette** is the merged one; no fade is ever applied (the add is 0).

### 4.7 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| landscape | ALKU's panorama at column 320, nearest; black above and below the band, the panorama's real columns at the sides | ALKU's canvas at column 320: band, star-field sky above, the ice continued toward the viewer below (AK-M2), mirrored past column 639; Catmull–Rom in linear light |
| time | s = t − 1048, decisions at ⌊s⌋ | s = t − 1048 |
| geometry | interpolated float poses, lead-ins | the same |
| visibility | painter's order from the integer pipeline | reversed-Z depth, coplanar layers |
| shading | integer flat and Gouraud indices | the original's light in float, ramp interpolation |
| edges | 1 sample | 4× MSAA |
| end | objects cut at 1551 | objects fade into the landscape over 1535–1551 |

### 4.8 Reuse of the VISU engine

The U2E plan puts the whole engine inside `effects/u2e`. U2A needs most of it, so **U2A's Task 1
moves the scene-independent parts into a new crate `effects/visu`** (package `visu`) and leaves U2E
depending on it. The move is mechanical: U2E's behaviour, tests, oracle hashes and goldens do not
change, and no golden is re-blessed. (If the U2E plan has not been executed when this spec is
approved, fold Task 1 into U2E's plan instead and create `effects/visu` from the start.)

**Moved to `visu`, and consumed by U2A** (names as they landed in `effects/u2e/src`; the U2E
final review's hand-off, recorded in `.superpowers/drafts/rulings-pending.md`, is folded in):

| U2E today | in `visu` | U2A uses it for |
|---|---|---|
| `scene::{Scene, InstanceInfo, NO_OBJECT}`, `Scene::load_from(name, files)`, `Scene::object` | `visu::scene`, the same. `scene::FILES`, `NAME`, `Scene::load()` (= `load_from(NAME, &FILES)`) and `palette()` are U2E-specific and stay in `u2e::scene`. `Scene::objects` is `Vec<Rc<ObjectData>>`; it becomes `Arc` only if a scene is ever built off the render thread (`Effect` needs no `Send` today) | loading `U2A.*` |
| `replay::{Mat, Replay}`; `Replay::new` asserts `frame.fov == FOV` (`0x1c`) in every frame | `visu::replay`; `Replay::new` no longer asserts the fov, it records `pub fov: Vec<u8>` **per state** (state s keeps the fov of the last frame parsed into it; state 0 takes frame 0's), stepping at whole states, never interpolated. U2E keeps `FOV` and a test that its fov is constant | the 522 states; U2A's fov is `0x22` at every state |
| `rotation` (`mat3`, `gram_schmidt`, quaternions), `extended::Pose` (`from_mat`, `lerp`, `round`), `timeline::{CameraPose, camera_at}` | `visu::rotation` and `visu::poses::{Pose, CameraPose, camera_at, PoseSource, Stream}` | interpolation |
| `fixed::{math, light, order}`, `F_DEFAULT`, `ASPECT`, `DrawFace`, `DrawnInstance`; `candidates`, `draw_instances(scene, ext: &Extended, n, set: Set, outcodes)` and `draw_list(scene, ext, n, set)` read poses from `&Extended` + `Set` and `ext.replay().cam`; `ANGLE`/`projection()` are U2E's constant fov `0x1c00` | `visu::fixed`; `candidates`, `draw_instances(scene, poses: &dyn PoseSource, n, cfg: &DrawConfig, outcodes: bool)` and `draw_list(scene, poses, n, cfg)`; `projection(fov: u8) -> Projection` (the window `(0, 319, 25, 174, 512, 9_999_999)` with `camera_angle(fov << 8, ASPECT)`); `DrawConfig { projection: Projection, hacks: OrderHacks }`, `DrawConfig::at(replay, n, hacks)` taking the projection from `replay.fov[n]`; `OrderHacks::{None, U2e}` | classic's decisions |
| `reference::{frame(scene, ext, n), rgb, CLEAR, Page, clip_and_fill}` | `visu::reference`; `frame(scene, poses, n, cfg, clear: Clear)` with `Clear::{Byte(u8), Picture(&[u8])}`, projecting and clipping with `cfg.projection` | the exact oracle |
| `mesh::{Vertex, build(tl: &Timeline, state: &U2eState, set: Set), LIGHT, shade, ramp_end}` | `visu::mesh`; `build(scene, poses, s, n, cfg, layers: &Layers)`, the camera from `poses.camera(s)`: no `Timeline` or `U2eState` | the vertex buffer |
| `coplanar::{Layers, layers}` | `visu::coplanar` | smooth's depth nudge |
| `pass::{view_transform, ORIGINAL_GRID, DELTA}`; `U2ePass::draw(gpu, enc, target, state: &U2eState, mesh, xform)` takes the projection from `fixed::projection()` and `U2eState`'s phase, fade, intro and camera; `u2e.wgsl` mixes the generic object shading (`vs_classic`, `fs_classic`, `vs_smooth`, `fs_smooth`) with U2E's intro (`vs_full`, `fs_intro_classic`, `fs_intro_smooth`) and world (`fs_world`), and smooth draws world and objects in one render pass | **the generic object pass is split from the per-part passes**: `visu::objects::{ObjectPass, ObjectUniforms, view_transform, ORIGINAL_GRID}` and `visu.wgsl` hold only the object pipelines (classic and smooth); the projection (`mul`, `add` from `cfg.projection`, plus δ), the camera rows, the classic palette and smooth's 6-bit add are `ObjectUniforms`, so nothing takes `U2eState`; `view_transform` and the grids take (u, v) in units, v = 1.2·(row − 25); smooth loads colour and depth (into `msaa_view`, or `view` with 1 sample), classic attaches no depth and draws into the 1-sample `view` (`Target`'s depth view has 4 samples). Each part's own first pass (U2E's intro, void clear and world; U2A's landscape) clears and stores what the object pass loads | both styles' objects |

- `PoseSource` is the one new trait: `camera(s) -> CameraPose`, `camera_int(n) -> Mat`,
  `pose(instance, s) -> Option<Pose>`, `pose_int(instance, n) -> Option<Mat>` (the integer `r0`
  of `(instance, n)`, which replaces `candidates`' `match set`). `visu::poses::Stream` implements
  it from a `Replay` (U2E's `Extended::stream_on`/`stream_pose`, i.e. `Set::Stream`). U2E's
  `Extended` implements it for the extended set (`Extended::pose`, `pose_int`). U2E keeps `Set`
  and `set_for` as its per-shape choice of pose source.
- **U2E keeps thin wrappers with its old signatures**: `reference::frame(scene, ext, n)` = visu's
  with `Stream`, `Clear::Byte(CLEAR)` and `DrawConfig::at(replay, n, OrderHacks::U2e)` (fov
  `0x1c`), `mesh::build(tl, state, set)`, `fixed::draw_instances`/`draw_list(scene, ext, n, set)`,
  `fixed::projection()`, `extended::pose_int`. U2E's tests are untouched except their `use` lines.
- **Stays in `u2e`:** `timeline` (`Timeline`, `U2eState`, `fade_dac`), `extended` (classification,
  bridges, `Set`), `scene::{FILES, NAME, load, palette}`, `effect`, and `pass::U2ePass`: the intro
  and world pipelines in `u2e.wgsl`, the void clear, and an owned `ObjectPass`.

**Added by U2A** (`effects/u2a`):

- `scene`: the six scene files, `palette()` (the merge), `background()` =
  `landscape::panorama::page(&Panorama::decode().expect("HOI.U decodes"), 320)` (the 320 × 200 indices, for the oracle's
  `Clear::Picture`); `U2ABG.UH` is embedded in the tests only, to pin it;
- `poses::U2aPoses`: `PoseSource` = `Stream` plus the lead-ins of §4.3;
- `timeline`: `Timeline::at(ticks, style) -> U2aState` (§4.4);
- `pass`: the landscape pass (classic `landscape_classic_at`, smooth `landscape_view` with
  `landscape::canvas_lod`, the
  end overlay) in `u2a.wgsl`, with `landscape::WGSL` prepended, binding
  `landscape::gpu::LandscapeGpu` at `landscape::gpu::LANDSCAPE_GROUP` (group 1, which the module
  hard-codes; U2A's own bindings are group 0), around `visu::objects::ObjectPass`; `FULL_GRID` for
  the exact hold test;
- `effect`: `U2a`.

There is no `canvas` module: smooth's canvas is `landscape::canvas`, and its tests live in
`effects/landscape` (ALKU's Task 2).

### 4.9 Rendering

Per frame, one encoder:

1. **Landscape pass**: full screen, `LandscapeGpu`'s bind group at group 1; classic into `view`
   (1 sample), smooth into `msaa_view` with a depth clear to 0 and depth write 0.
2. **Object pass** (Flight only): `visu::objects::ObjectPass::draw` with U2A's projection
   (`DrawConfig::at`: fov 0x22 at every state, so 360, 316; 159, 99), the merged palette and the
   vertex buffer of `visu::mesh::build`, loading the landscape's colour and depth.
3. **End overlay** (smooth, t ∈ [1535, 1551)): the canvas again, alpha f, no depth.

About 220 faces at most (the Sippi and three ships): the cost is negligible at 4K and ≥ 120 fps.

### 4.10 Out of scope

- The port's `--part u2a` music alignment and its 94 s hold (ruling UA1).
- The original's page holds and start-up skips (ruling UA2), the deadlock escape, the uninitialised
  `fov`, the dead second gate and city hacks: none is visible in the remaster.
- The 30,000-cycle capture's neon hold palette (A32) and the release's Gouraud constants (A28): the
  port is the reference.
- `moottori` (instance 3), which the stream never switches on.
- Any animation in the hold (twinkling stars, a drifting sky): the original's hold is a still
  picture, and so is the remaster's.
- ALKU itself and PAM. U2A shares ALKU's landscape, and one test pins the ALKU → U2A hand-over
  (§5); composing the parts into the demo is a later concern.
- HDR, bloom and other post effects.

## 5. Testing

- **Music** (`srr-music`): the §3.2 anchors, and no tick before 1030 with `order > 10 && row > 46`.
- **The refactor** (Task 1): `cargo test -p u2e` passes with no test edited except its `use`
  lines (U2E's wrappers keep the old signatures) and U2E's fov assertion, which moves from
  `Replay::new` to a U2E test; the u2e + visu test count is the baseline + 2 (that test and the
  `Stream` test), and no golden PNG changes (`git status tests/golden` is clean).
- **CPU unit tests** (`effects/u2a`):
  - the scene: conum 6, objects `[1, 2, 3, 1, 1]`, 3 distinct objects with 489 vertices and 219
    faces; names `"s01"`, `"Sippi"`, `"moottori"`; city 0; 522 frames with the END last; fov
    `0x22` in all 521 drawable frames;
  - the palette: 191 = (53, 0, 0), 192 = (0, 0, 0), 193 = (10, 10, 10), 239 = (0, 0, 3),
    255 = (0, 63, 0); entries 192–255 equal the panorama's palette; the background's indices are
    {0} ∪ {192..=242};
  - the background: `background()` (= `page(&p, 320)`) equals `U2ABG.UH`'s decoded pixels, all
    64,000;
  - the replay: the on spans of §4.3; `cam` equal at states 1 and 521;
  - the lead-ins: b = 2 for instance 2 and 253 for instance 1, none for 4 and 5; the lead-in pose
    equals the stream's at a; at b no vertex has Z ≥ 512; at b + 1 at least one has;
  - the timeline: phases at 1047.9 / 1048 / 1550.9 / 1551; s(1048) = 0, s(1343) = 295,
    s(1550.5) = 502.5; classic `n` at 1343.7 is 295; the end overlay f at 1535 / 1543 / 1551 is
    0 / 0.5 / 1; `at(5000) == at(1551)`;
  - (the canvas's tests, its star statistics and its ground, are `effects/landscape`'s, ALKU's
    Task 2; U2A has none of its own.)
- **The exact port oracle** (`sha2` as a pinned dev-dependency). `visu::reference::frame` at state
  s with `Clear::Picture(background)`, the stream set and the replay's fov (`0x2200`) gives 64,000 indices whose
  SHA-256 equals the port's `.idx` at the boot where the port first displays s:

| state s | boot | t | `.idx` SHA-256 |
|---|---|---|---|
| 0 | 5956 | 0 | `c51ba997410ec820a3695e18bfe0622a856e65c0163b60dc83b9addff5753f1c` (the hold) |
| 23 | 7025 | 1069 | `4608c0cbade6cb19d570999296fccf69f48190e89bd995e60f98921f036a046c` |
| 44 | 7046 | 1090 | `98172a23cca34011f116c87c71837cf0a8a9800842b37b1ef119623e1dbc07b2` |
| 99 | 7101 | 1145 | `bd78af5cbf049af248b4edf5cc8da130b660c4d6d9f4d32df28cf49a8508b6e6` |
| 152 | 7154 | 1198 | `c873c9316263aa6eda45d41f2611e4675602c39e573bc235d9b38b4acac35daf` |
| 204 | 7206 | 1250 | `44bb8482d53e9af3e2965f1ab733e12b24962d2190db6a09e287514fd2d1c357` |
| 262 | 7264 | 1308 | `e55a851ffcf8184646459ba6276d0fcc9030ed7e3659f85957af9753df4aef82` |
| 297 | 7299 | 1343 | `d6e0ce514a281e23297c50ca33912a604e54276edb236e4c5013eaec5fd8cd1f` |
| 350 | 7352 | 1396 | `8d78ec2bb63a438f50e0ba5c6c14083f0d775873c87573132462a63b47bcb6fa` |
| 402 | 7404 | 1448 | `8a0a082e94594337e61e2a9ff8be086f127835ed80f47fadc0debc1f3763d14b` |
| 451 | 7453 | 1497 | `56214d90527aa7a693a69299d1bdda2e9309382a2b5d36b60c5d6d5216e72c05` |
| 504 | 7506 | 1550 | `15536ae39c2eed772f5a16a9c2c3b2a84a82bf638f3c6562e3d7807910bb1ae3` |

  The hold's `.rgb` (6-bit v written as `round(v·255/63)`) is
  `0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6`, the port's and the original's
  (`docs/fidelity/u2a.md` §4). The teardown frame 7507 has the hold's hashes.
- **GPU classic against the reference.** The twelve states through `ORIGINAL_GRID` at 320 × 150,
  compared with the reference's rows 25–174 through the palette, within 3/255:
  - with the stream set (a test-only `Stream` pose source), at most 2% of pixels may differ;
  Record the measured share in the test's comment.
  - The lead-ins in the band: whole states 10 and 257 through `ORIGINAL_GRID`, `U2aPoses` against
    `Stream`: at most 0.5% of pixels differ (record the shares). (The landscape is most of each frame and is
  exact; the objects carry the filler's quantisation, as in U2E.)
- **The hold is the port's frame.** Classic at tick 500 through `FULL_GRID` (the 320 × 200 screen,
  one target pixel per original pixel) equals the hold's `.rgb` within 1/255 in every pixel.
- **Golden images:** ticks 500 (the hold), 1100 (s 52, the Sippi overhead), 1250 (s 202, the Sippi
  receding), 1320 (s 272, three ships near), 1400 (s 352, ships banking away) and 1545 (s 497,
  specks; smooth half faded), at 320×180 and 180×320, both styles: 24 PNGs. Every blessed PNG is
  looked at and compared by eye with the port's frame at boot 5956 + tick.
- **Golden-free assertions:**
  - ticks 1551 and 3000 equal tick 500, both styles, both shapes;
  - classic 180×320 at tick 500: the rows above and below the band are pure black;
  - smooth 180×320 at tick 500: no pure black pixel in the top and bottom fifths, and at least
    one star pixel (a channel ≥ 100/255) in the top fifth;
  - smooth 180×320 at tick 1060 (s 12, the Sippi's lead-in) differs from tick 500 in the top
    fifth; 320×180 at tick 1060 differs from tick 500 in at most 1% of pixels, both styles
    (record the share);
  - classic 320×180 at tick 1550.5 differs from tick 500 in at least 5 pixels; smooth at 1550.9
    differs in at most 0.5% (the ships have faded).
- **Effect tests:** the name and duration; rendering is a pure function of time (tick 1400 cold
  equals tick 1400 after 0, 1100 and 1300, in both shapes); the frame holds after the end.
- **The hand-over is seamless** (`the_handover_is_seamless`): ALKU at tick 5551 equals U2A at
  tick 0, at 320×180, 180×320 and 420×180, in both styles, within the golden tolerance.
- **Export determinism:** two `SRR_EXPORT_LIMIT` exports over a lead-in range (ticks 1050–1080)
  give identical frames; the whole-part 4K export is a hand check.
- **By hand:** live smoothness at 120 Hz and above on a native desktop; a 4K export of each shape.

## 6. Rulings to confirm

- **UA1 — music: the demo's block-1 alignment** via `skip` 5556 (MUSIC0 from order 0), not the
  port's `--part u2a` run (whose gate is at 6,586). Cost if wrong: none against the demo; differs
  from the port's `--part` run, which nobody would want to sit through.
- **UA2 — one state a tick on s = t − 1048**, in both styles, instead of the ring's 1–7-tick page
  holds (about 15 fps) and its start-up jumps; classic still takes decisions at whole states (as
  U9). Cost if wrong: classic loses the original's choppy cadence.
- **UA3 — no window clip**: the ships draw over the whole output, in both styles. In 16:9 this is
  the original exactly; in 4:3 and 9:16 the Sippi is seen above the band. Cost if wrong: classic
  4:3 differs from the original screen where the Sippi overhangs row 25.
- **UA4 — lead-ins**: the Sippi from state 2 and ship 1 from state 253, extrapolated, in both
  styles. Cost if wrong: approximate paths off-band; in 16:9 one ship vertex shows two states
  early.
- **UA5 — the landscape outside 16:9 is ALKU's**: U2A samples ALKU's panorama at column 320.
  Classic keeps the original's black above and below the band (TC6, LZ8, AK3); in shapes wider
  than 16:9 its left margin shows the panorama's real columns (as ALKU's last frame does) where
  the picture would repeat column 0, and its right margin repeats column 639. Smooth continues the
  sky with ALKU's star field, drawn from the whole panorama's star statistics (959 / 40,430 =
  2.37%, against the picture's own 430 / 16,640 = 2.58%), continues the ground with the painted
  ice in perspective (AK-M2, `centre` = 480) instead of a blurred edge, and mirrors past column
  639. Cost if wrong: look only.
- **UA6 — smooth fades the last ships** into the landscape over ticks 1535–1551; classic cuts at
  1551 as the original. Cost if wrong: look only.
- **UA7 — smooth is U2E's object renderer over the landscape**, with no world pass and no haze.
  Cost if wrong: look only.
- **UA8 — the engine moves to `effects/visu`** as U2A's Task 1, with the U2E final review's
  hand-off (a pose source, the fov per state, the object pass split from U2E's intro and world,
  U2E's scene table left behind). Cost if wrong: a refactor of U2E's freshly built code; U2E's
  tests guard it.
