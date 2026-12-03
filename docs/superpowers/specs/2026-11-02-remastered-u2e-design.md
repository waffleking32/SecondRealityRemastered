# Second Reality Remastered: U2E

Date: 2026-11-02. Status: implemented. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface as amended, §3 time, music and output, §5 testing, §6 rules). Nothing here
changes the foundation. U2E is the first effect built on Psi's VISU vector engine and its 3D
Studio scene data.

## 1. Intent

U2E is the city flight near the end of the demo ("Vector Part II"). JPLOGO's settled picture
whitens into a white column, which widens into a white letterboxed band. Then the camera dives into a city of flat-shaded tower blocks, Gouraud
trees, streets and slabs, chases a chrome ship (`s01`) and cars between the buildings, climbs over
the roofs, and flies out to a 3D "Future Crew" logo lying on the ground. The screen fades to
white.

The binding decisions of the foundation apply unchanged:

- 4K, ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`, with creative liberties allowed;
- the effect a pure function of time.

### Choices made for this effect (stated, not asked; §6 lists them as rulings to confirm)

- **The run being remastered is the port's `--part u2e` run.** That is MUSIC0 from order 18 with
  10 pre-polled ticks, and a fresh player. Its timing is measured from the port (§3).
  - It is identical to the demo's own `SECOND 4` run (`--block 4`): all 3,901 CSV rows are equal,
    and ENDLOGO starts at boot 4317.
  - Mid-chain (the port's blocks 1–3), the restarted player waits 4 ticks and pre-polls nothing,
    so every row lands 14 ticks later.
  - The original's full run reloads under JPLOGO's white and is about 6 ticks earlier
    (`reference-indices.md` §26.6, A53).
  - From the gate on, the picture and the music are the same in every variant (ruling U1).
- **JPLOGO's picture, in every run** (since 2026-12-02, ruling U16; it replaces U3). In the demo,
  U2E whitens JPLOGO's settled jelly picture into a white column by palette writes. A `--part` run
  has only the loader's black, and the port shows black until the `fadeset` column appears at
  tick 49; the remaster was first built that way (classic black, smooth a column fading in from
  black), so the whole demo cut from the picture to black. Now U2E opens on JPLOGO's last frame
  in every run, drawn by JPLOGO's own pass (`logos::JellyPicture`), and whitens it as the demo
  does (§3, §4.2).
- **No bars.** The letterbox is the city's viewport (320 × 150 rows, which is exactly 16:9 at the
  original's 4:3 pixel aspect). The remaster makes that viewport fill the output in every shape.
  The intro's column and band are recomposed accordingly (§4.2, ruling U2).
- **More of the city in other shapes.** The output shows at least the original's view, plus more
  sky, ground and city where the shape is not 16:9 (§4.1, §4.4).
  - The stream only carries objects that had a visible pixel in the exporter's full 320 × 200
    frame, which is exactly the 4:3 extent.
  - Beyond that extent (9:16's extra height, and sides wider than 16:9) the remaster rebuilds the
    scene's other objects (§4.4, ruling U5).
- **Classic is the original's picture; smooth is a remaster.**
  - Classic draws in painter's order with the original's object sort, face lists, name hacks,
    integer shades and palette, one sample per pixel, over a black void.
  - Smooth draws the same geometry with a depth buffer, per-pixel lighting through the original's
    material ramps, 4× MSAA, and a night sky over a road plane (rulings U6, U7).

### Success criteria

1. `remastered --part u2e` plays U2E with its music, live, at any refresh rate, landscape or
   portrait. `--style classic` and `--style smooth` both work.
2. `--part u2e --export out.mp4 --size 3840x2160 --fps 120` writes the whole part deterministically
   (3,899 ticks, 55.63 s), and so does `--size 2160x3840`.
3. The column (49), the band's fade (68–99), the first city frame (282), the city flight and the
   fade to white (3883–3898) land on the ticks of §3, which are the port's.
4. The CPU reference renderer of classic reproduces the port's frames exactly: equal SHA-256 at the
   nine stream states of §5. The GPU classic frame on the original's grid matches that reference
   within the §5 tolerance.
5. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and wins over any number here.

- `SecondRealityRust/bins/secondreality/src/parts/u2e.rs`: the acts, `fadeset`, the fades,
  `rotated_palette`, `patched_palette`.
- `parts/visu/mod.rs`: `Scene::step_frame`, `Ring`, `Driver::order_instances` with the name hacks,
  `draw_instance`, `pick_list`, `F_DEFAULT`.
- `parts/visu/math.rs`: `apply_matrix`, `rotate_vertices`, `rotate_normals`, `window`,
  `camera_angle`, `AVISTAN`, `project`, `single_z`.
- `parts/visu/draw.rs`: `poly_flags`, `cull`, `light`/`normallight`, `clip_and_fill`, the near
  and 2-D clippers, and the flat and Gouraud fillers.
- `SecondRealityRust/wiki/U2E.md`, `wiki/U2A.md` (the VISU pipeline), `docs/fidelity/u2e.md`,
  `docs/fidelity/u2a.md`.
- `crates/sr-assets/src/visu.rs` (`read_master`, `read_scene_list`, `read_animation`,
  `read_object`). This is already a git dependency at tag `v2026-10-31.0`; the file is unchanged
  since that tag.
- The original sources: `upstream/SecondReality/VISU/C/U2E.C`, `VISU/VISU.C`, `ACALC.ASM`,
  `ADRAW.ASM`, and `VISU/C/READVUE.C`, the exporter that wrote the stream (§4.4).
- The assets, in the port's `assets/VISU/C/SCENE/`: `U2E.00M` (900 bytes), `U2E.0AA` (8),
  `U2E.0AB` (77,069) and the 42 object files `U2E.001`–`U2E.042`. The 45 files total 157,009
  bytes.

| file | SHA-256 |
|---|---|
| `U2E.00M` | `9c44d67dbba895c7c039513a6dd56c919a55a796af3330fbfd7d04f6c95f5712` |
| `U2E.0AA` | `b15348c8f462384c01e83b6d499c6faf3f96808f5aa07c6bab4b65b36b4445d4` |
| `U2E.0AB` | `b62428bee7c0b18322f1d8441fdb043716194bffe63f684bf3559559bd24a313` |

## 3. Timeline

Ticks are counted from the part's start: the port's `--part u2e` boot index minus its anchor 418.
Every row was **measured from the port** on 2026-11-02. The commands were
`secondreality --part u2e --headless --no-audio --dump-dir … --dump-frames … --positions …` and the
same with `--block 3`. Rows come from the per-tick positions CSV and the dumped `.idx`/`.rgb`
frames, or are derived from a measured anchor and the source's counters (marked *derived*).

| tick | boot | event | how it is known |
|---|---|---|---|
| 0 | 418 | the `--part` run: black. The whole demo (and the remaster, in every run, ruling U16): JPLOGO's settled picture through the DAC JPLOGO hands on, unchanged | measured: `--part` flat black frames; `--block 3` frame 17418 is 17417's palette (§3.3) |
| 1–32 | 419–450 | the fade-in's step n = tick (the mutation is uploaded on the next tick): entries 1–253 `min(63, v + 2n)`; entry 0 (the black around the picture) and 254–255 untouched. In the whole demo the picture brightens; from step 32 every entry it uses is 63: a white column at x 68–252 on black | measured: `--block 3` frames 17419 (step 1), 17434, 17449 (31) and 17450 (32, white) |
| 33–48 | 451–466 | step 33 (no visible change) and 16 waits: the white column holds | measured: `--block 3` 17451–17466 = 17450 |
| 49 | 467 | `fadeset`: a white column at x 68–252 (185 pixels), in all 200 rows, on black; in the whole demo it redraws the whitened column unchanged | measured: 37,000 white pixels at 467; `--block 3` 17467 = 17450 |
| 49–67 | 467–485 | the column holds | measured |
| 68–100 | 486–518 | fade-out step n = tick − 67 (n = 1–33): entry 252 (the column above row 25 and below row 174) = max(0, 63 − 2n); entry 254 (the sides of rows 25–174) = min(63, 2n) | measured: tick 72 (step 5) gives 252 = 53 and 254 = 10; tick 82 gives 33 and 30 |
| 99 | 517 | 252 reaches 0 and 254 reaches 63: a white band at rows 25–174, black bars | derived (step 32) |
| 100 | 518 | the main palette (`U2E.00M` with 252 and 255 black, 253 and 254 white): the same picture | port test |
| 100–281 | 518–699 | the white band holds | measured: 530, 590, 660 and 699 |
| 280 | 698 | MUSIC0 19:0 is first published; the gate (`order > 18`) opens. The loop's first iteration draws nothing and queues the band page | measured: CSV |
| 282 | 700 | first city frame: stream state 1. A near-white wall fills the window (index 25 at 47,531 pixels) | measured: `.idx` at 700 |
| 280 + 2s | 698 + 2s | stream state s (s = 1–1801) shows for two ticks | measured: frames change only on even boots from 700. Also `docs/fidelity/u2e.md` §3, and a replay of `Ring` (*derived*) |
| 2082–2479 | 2500–2897 | states 901–1099: `s01`'s sort distance is forced to 1 (`1800 < currframe < 2200`, with currframe = 2s at the draw). It is drawn after every object farther than 1; `talot01` (states 1063–1072) and `plushouse` (1076–1082) still sort after it | derived |
| 3822–3882 | 4240–4300 | states 1771–1801 are one still picture: the logo | measured: identical frames |
| 3882 | 4300 | state 1801 shows. The stream's END is parsed, and the teardown captures the DAC and computes fade step 1 | measured: 4300 is the last unfaded frame. Also the `Ring` replay |
| 3883–3898 | 4301–4316 | fade to white: step n (1–16) at tick 3882 + n. Each DAC component is `+4n` (clamped at 63), and the write is rotated by one entry (§4.7) | measured: 4301 is the first faded frame, 4316 is all 255 |
| 3898 | 4316 | the part's last tick: all white | measured: `--block 3` hands over to ENDLOGO on the next tick |

The effect's duration is **3,899 ticks** (55.63 s). After it, the white frame holds.

The stream holds 1,802 frames: 1,801 drawable frames and the END frame. State s is the scene after
s frames have been parsed. The field of view is `0x1c` in every frame. The camera path has no cut:
between consecutive states it moves at most 801 units, its forward axis turns at most 3.2°, and
its full rotation, roll included, at most ≈ 4.5° (4.46°).

### 3.1 The demo's runs

- **`SECOND 4`** (`--block 4`) is the `--part u2e` run exactly: all 3,901 CSV rows are equal, and
  ENDLOGO starts at boot 4317.
- **Mid-chain** (`--block 3`): U2E starts at boot 17,418.
  - MUSIC0 18:1 is first published at part tick 22 (8 in the `--part` run), and 19:0 at 294 (280).
    ENDLOGO starts at part tick 3913 (3899).
  - The difference is a constant 14 ticks: the restart's 4 waiting ticks plus the `--part` run's
    10 pre-polls.
- **The original's full run** reloads under JPLOGO's white and is about 6 ticks earlier
  (`reference-indices.md` §26.6, A53).

The remaster keeps the `--part` alignment (ruling U1).

### 3.3 The whole demo's opening

`secondreality --block 3 --headless --no-audio --dump-frames 17400..17530` (2026-12-02): JPLOGO
until frame 17417, U2E's tick n at 17418 + n.

- 17417 is JPLOGO's settled 320×400 screen (`ec3de2bb…`, every settled JPLOGO frame). It shows
  index 0 around the picture and strip indices 1–58 (not 43, 44), 64 and 65 inside it, at
  x 68–252 in every row.
- U2E captures that DAC: JPLOGO's 512-byte `setpalarea` over a cleared DAC (the file's entries
  0–169, entry 170's red and green, 171–255 black; 64 blacked). Every index on screen is in the
  fade's 1–253, so the whole picture whitens and nothing else does. Entry 254 is black and the
  fade-in skips it, which is why `fadeset`'s sides (index 254) are black at tick 49.
- The port's U2E frames at the pinned tag (`v2026-10-31.0`) are 320×200: there the port switches
  to U2E's 200-line view as the part starts, so its ticks 0–48 show rows 0–199 of JPLOGO's screen
  doubled (corrected in the port since, its commit `d010b86`). The original keeps
  JPLOGO's 400-line mode until the CRTC 9 write after the first `fadeset` (`U2E.C:302-308`);
  the remaster shows the whole picture, and its reference matches the port's dumps on rows
  0–199 (`tests/opening.rs`).

### 3.2 Music Start

- `U2E_START = Start { song: "MUSIC0", order: 18, skip: 0, pre_roll: 10, tick_offset: <measured> }`.
- `order` 18 is the port's `music_for_part("u2e")`. `pre_roll` 10 is the port's pre-poll
  (`MusicStart::for_part("u2e", Some(418))`: the clock starts at 408, so frames 408–417 are
  pre-polled).
- `tick_offset` is pinned the PLZPART way: search 0..=20 for the value under which every anchor
  holds. Expect 11. The anchors are first ticks of a new published row, so they pin it uniquely.

| effect tick | published (order, row) |
|---|---|
| 7 | (0, 0) |
| 8 | (18, 1) — first |
| 16 | (18, 1) |
| 17 | (18, 2) — first |
| 279 | (18, 31) |
| 280 | (19, 0) — first (the gate) |
| 839 | (19, 63) |
| 840 | (20, 0) — first |
| 3712 | (24, 63) |
| 3713 | (25, 0) — first |
| 3895 | (25, 20) |
| 3896 | (25, 21) — first |
| 3898 | (25, 21) |

Also asserted: no tick before 280 publishes an order above 18. U2E reads no `musplus`.

## 4. U2E remastered

### 4.1 The viewport and recomposition

- **The original's window.** `vid_window(0,319,25,174,512,9999999)`: x 0–319, rows 25–174, near
  plane z = 512. Mode 13h rows are 1.2 pixel-widths tall. The window is therefore **320 × 180
  square units**, exactly 16:9.
- **Reference coordinates.** A projected point (x′, y′) in the original's pixels maps to
  u = x′ + δx and v = 1.2·(y′ + δy − 25). The window is [0, 320) × [0, 180).
  - δx, δy ∈ {0, 0.5} are the sub-pixel offsets that best align the GPU with the original's filler
    (its 0x8000 X bias and its increment-before-use rows). Task 4 measured them against the CPU
    reference and fixed them at **δx = δy = 0** (`pass::DELTA`): over the nine oracle states the
    summed colour share is 47.6% for (0, 0), 48.1% for (0.5, 0), 54.2% for (0, 0.5)
    and 54.7% for (0.5, 0.5). The margin is thin: (0, 0) beats (0.5, 0) by only 0.5 points. The residue is not a uniform shift: the original truncates its
    projected vertices toward the window's centre, skips each polygon's last row, and quantises
    its Gouraud spans to planar blocks walked from the right edge.
- **Projection, both styles.**
  - The original's: x′ = 446·X/Z + 159 and y′ = 391·Y/Z + 99, in camera space (x right, y down,
    z forward).
  - 446 and 391 are `camera_angle(0x1c00, 225)`; 159 and 99 are the window's `(min + max) >> 1`.
  - The vertical focal length is 391 × 1.2 = 469.2 units against 446 horizontally. The original's
    picture is 5.2% taller than a true perspective, and its centre is half a pixel left of and half
    a row above the window's centre. Both styles keep this, so that the picture matches the
    original's frame (ruling U4).
- **Every shape uses `Framing::fit_inside(320.0, 180.0)`, centred on the window's centre (160, 90).**
  - 16:9 shows exactly the original's window.
  - 4:3 gains 30 units above and below (all 200 original rows' worth of view).
  - 9:16 shows a 320 × 568.9 extent: the original's horizontal field of view (2 × 19.7°) and
    2 × 31.2° vertically, against 2 × 10.9° in the original.
  - Wider than 16:9 gains view at the sides.
  - The frustum is the same projection extended. No outcode test of the original's window culls
    anything; the GPU clips to the output.
- **Near plane.** Both styles clip at Z = 512, as the original's `clipnear` does. Smooth uses
  reversed Z: `z_ndc = 512/Z`, with depth compare `Greater`. Classic uses no depth test. There is
  no far plane: the original's 9,999,999 is never reached.

### 4.2 The opening and the intro (ticks 0–281)

**Ticks 0–48: JPLOGO's picture** (ruling U16). U2E draws JPLOGO's state at its last tick with
JPLOGO's own pass (`logos::JellyPicture`, `effects/logos/src/jelly_picture.rs`, built the first
time a frame before tick 49 is drawn), under the fade-in's step n = min(t, 33):

- classic: n = ⌊t⌋, the DAC `fade::whiten_classic` (entries 1–253 `min(63, v + 2n)`) over
  JPLOGO's strip palette, which is the DAC JPLOGO hands on (§3.3);
- smooth: n = t, real, `fade::Kind::Whiten`: the painting decoded through the whitened palette
  (entry 0 too: in the whole painting it is the strip's 64), or the learned art (ruling LG-A1)
  as `min(1, v + 2n/63)` on its display value (`fade::art_add`), the same rule on a palette
  colour; over the picture the two keep within 0.02 of each other's mean display value at every
  step. The border (entry 65) whitens with it. The backdrop around the picture is scaled by
  `1 − n/32` and is black from step 32 (ruling U17).
- Step 0 is JPLOGO's last frame byte for byte; from step 32 (smooth 31.5) the picture is a white
  rectangle on black.

**Ticks 49–281: the intro.** The no-bars rule makes the band the whole output, so the column and
the band are recomposed (ruling U2).

- **The column** is u ∈ [68, 253) and spans the output's full height in every shape (smooth in a
  portrait frame turns it into a band across the frame: the last point below). It is
  `fadeset`'s 253 cells and the column's 252 cells together; in 4:3 it is exactly the original's
  column.
- **The sides** are everything else: `fadeset`'s 254 cells, extended to the output's edges.
- **The 252 fade is not drawn.** In the original, the column's ends above row 25 and below row 174
  fade to black to form the bars. With no bars, the column keeps its full height and only the
  sides brighten.

Colours, in 6-bit display units:

| ticks | column | sides |
|---|---|---|
| 0–48 | JPLOGO's picture whitening (above) | |
| 49–67 | 63 | 0 |
| 68–98 | 63 | min(63, 2(t − 67)) |
| 99–281 | 63 | 63 |

- `classic` evaluates at ⌊t⌋ (whole ticks, integer steps) and its column edges are aliased at pixel
  centres.
- `smooth` evaluates at continuous t and antialiases the column's edges by exact coverage.
- In a portrait frame (height > width) `smooth` lays the intro out on the frame's side
  (`srr_core::StripLayout`, 2026-11-19; TECHNO's spec §4.5): the
  layout is the frame `height × width` under the same `fit_inside(320, 180)`, shown turned a
  quarter turn clockwise, so u runs down the output from its top edge. The column is then a
  band across the frame and the sides are the strips above and below it. In 9:16 the band is
  68/320 to 253/320 of the height, 16:9's intro on its side. `classic` keeps the upright
  column in every shape, and so does `smooth` in landscape and square frames.
- **The white rectangle grows** (ruling U18). The whitened picture is narrower than the
  column (16:9: 43.4% of the width against 57.8%; 9:16: 77% of the width and 56% of the height
  against the band's full width and 58%; 4:3: the same). Over ticks 49–67 the white region is the
  rectangle `mix(picture, column, m)` in output pixels, `m` a smoothstep of `(t − 49)/18`, its
  edges by exact coverage; from 67 it is the column (the band in a portrait frame) as above,
  byte for byte. Classic does the same at whole ticks, from the picture's rectangle in classic's
  JPLOGO framing (standing on the floor) to the upright full-height column, each pixel by its
  centre, no anti-aliasing; at 4:3 the two are the same columns and classic is the original's
  frame throughout.
- From tick 99 to 281 the output is white in both styles. At tick 282 the city replaces it.

### 4.3 The scene and the stream replay

- **Loading.** `read_master` gives `conum` = 58 (57 objects plus the camera). The object table
  names 42 distinct files, which load once and are shared by duplicate entries. `read_scene_list`
  names scene 1, the stream `U2E.0AB`, which `read_animation(bytes, 58)` decodes.
- **The geometry.** The 42 objects hold 1,796 vertices and 987 faces. There are 851 quads,
  106 triangles and a few larger polygons, up to the 12-sided face of `U2E.039`. Faces use
  `F_SHADE16`, `F_SHADE32` and `F_GOURAUD`.
- **The replay.** It runs once, at construction, over the 1,801 drawable frames. It keeps, for
  every state s = 1..=1801:
  - the camera matrix `cam` (integer 1.14, as `Scene::step_frame` accumulates it);
  - each instance's `r0`;
  - each instance's `on` flag.
  The END frame resets the scene and is never drawn.
- **Coordinates.** World z is up: the slabs lie at z −223..289 and the buildings rise from about
  z 0 to 16,577. The camera starts at z ≈ 1,250 among the buildings, climbs to z ≈ 20,000 looking
  70° down (around state 960), drops to street level (z 241 at state 1515), and flies out to
  z ≈ 72,000 above the logo, which lies on the ground at x −107,936..−52,508.
- **Continuous time.**
  - At tick t in [282, 3882], the state is s = (t − 280)/2, a real number in [1, 1801].
  - Beyond 3882 the state is held at 1801.
  - Poses are interpolated between states ⌊s⌋ and ⌊s⌋ + 1:
    - **Camera.** World position p = −Rᵀ·t, with R = cam.m/16384, is interpolated linearly. The
      rotation is interpolated entrywise and then re-orthonormalised by Gram–Schmidt over its
      rows. The full step is at most ≈ 4.5°. For such a step, a lerp followed by Gram–Schmidt
      differs from a slerp by well under 1e-3 rad (the error grows as the cube of the angle).
      Task 2 asserts ≤ 1e-3 rad against a slerp at every state's midpoint.
    - **Instances.** `r0` is interpolated entrywise (some instances carry scale, e.g. `talojota`'s
      z axis at 32,276/16,384), but only when the instance is drawn at both states (§4.4).
      Otherwise the pose of ⌊s⌋ is used.
  - Nothing interpolates across a toggle. A stale `r0` (the exporter skips hidden objects'
    deltas) is never blended toward the fresh one.

### 4.4 The extended scene: what the original's camera never showed

`READVUE.C:126-176` turns an object on only if it had a visible pixel in the exporter's own render.
It writes no deltas for hidden objects, and a reappearing object gets one delta from its last
written pose.

- **The exporter's frame.** The exporter (`MAIN.C` `vInit` → `vid_init(1)`) never calls
  `vid_window`, so `AVIDM1.ASM:27-40`'s defaults apply: x 0–319, y 0–199, near z 256, centre
  (160, 100).
- **What the on flags cover.** They cover that full 320 × 200 frame, exactly the 4:3 extent: u
  0–320 and v −30–210, centred like the window.
- **Which shapes need reconstruction.** A shape whose `fit_inside(320, 180)` extent lies inside
  320 × 240 needs none: 16:9, 4:3 and everything between. Only what lies beyond that frame lacks
  objects: 9:16's extra height, and the sides of shapes wider than 16:9. There, a view built from
  the on flags alone would show buildings popping in and out at its edges.
- **The rule.** The remaster draws the **stream set** (the on flags and the replay's poses) when
  the output extent lies inside 320 × 240 units. Near-16:9 shapes whose extent is at most
  320 · 1.02 units wide (1366 × 768, 1920 × 1079) also draw it (ruling U10). Otherwise it draws
  the **extended set** below (ruling U5).

The replay classifies the 57 instances by whether `r0` ever changes while they are on:

- **51 static instances** never move. Their pose is the one at their first on state, and they are
  present at every state. The city and the logo are always there.
- **6 moving instances:**

| instance | object | on spans (states) | outside its spans |
|---|---|---|---|
| 2 | `BuildingH` (turns 26°→32° and drifts about 15 units a state) | 602–720 | holds its first and last pose |
| 57 | `fcirto01` (drifts 1–2 units a state) | 167–242 | holds its first and last pose |
| 28 | `s01`, the ship | 14–647, 793–1497, 1635–1762 | bridged over 649–789 and 1500–1633; absent at 648, 790–792, 1498–1499 and 1634, before 14 and after 1762 |
| 35 | `Car02` | 191–228, 1353–1450 | absent (the gap is 1,124 states) |
| 51 | `Car02` | 177–216, 1271–1286, 1345–1415 | bridged over 1289–1343; absent at 1287–1288, 1344 and elsewhere |
| 52 | `Car02` | 596–642, 1051–1083, 1092–1096, 1101–1105 | absent (both short gaps, 1084–1091 and 1097–1100, fall inside the exporter's frame) |

- **Bridges.** A vehicle's gap of at most 160 states is bridged:
  - the translation is a cubic Hermite curve between the last pose before the gap and the first
    after it, with end tangents from the one-state differences at both ends, scaled to the gap's
    length;
  - the rotation is a slerp of the two end rotations, normalised from the integer matrices.
- **Bridges never enter the exporter's frame.** The stream says the vehicle had no visible pixel
  there. A Python model of the bridges, projected into the exporter's frame (x′ = 446X/Z + 160,
  y′ = 391Y/Z + 100, x′ ∈ [0, 320), y′ ∈ [0, 200), Z > 256), puts a vertex in it at 17 states:
  - instance 52 at 1084–1091 and 1097–1100;
  - `s01` at 648, 791, 792 and 1498;
  - instance 51 at 1287.
  The table drops those states: instance 52 has no bridge, and the others are absent at those
  states.
  - With the slerp this section specifies (the Python model lerps the rotation entrywise), `s01`
    also hits at 1634, one state before it reappears, so 1634 is dropped too. Instance 52 no
    longer hits at 1086–1087 at whole states (U11's quarter states still hit at 1087.75); those
    states stay dropped, because instance 52 has no bridge.
  - The check also samples the quarter states s + 0.25, 0.5 and 0.75 with the interpolated
    camera (ruling U11). A bridge sub-state in the frame drops its neighbouring whole states that
    are off the stream. That adds `s01`'s 790 and 1499 and instance 51's 1288 and 1344.
  - Task 2 asserts zero hits over every remaining bridged state, and Task 3 over their quarter
    states.
- **In 9:16 the extended set is drawn everywhere, the 4:3 frame included**, so
  classic's central 4:3 region can differ slightly from the stream-set picture where an extra
  static object paints in the painter's order. Classic 16:9 and 4:3 use the stream set and match
  the port.

### 4.5 The integer pipeline and classic

`fixed` is a transliteration of the port's VISU core, kept bit-exact:

- `apply_matrix`, `rotate_vertices`, `rotate_normals`, `project` and `single_z`;
- `camera_angle` and `AVISTAN`;
- `poly_flags`, `cull`, `light` and `normallight`;
- `pick_list`;
- `order_instances` in its U2E form:
  - `name[1] == '_'` gives distance 1,000,000,000;
  - `s01` gets distance 1 while 1800 < currframe < 2200, with currframe = 2s;
  - a stable descending insertion sort.

For a whole state n and an instance set, it gives the draw list:

- the instances in painter's order;
- each one's picked face list;
- per face, the flat colour `base + light(face normal)`, or, for Gouraud faces, the per-vertex
  colours `(base + light(vertex normal)) << 8`;
- the faces `cull` drops (a back face by `normal · first vertex ≥ 0` unless `F_2SIDE`; a colour of
  −1).

**The CPU reference** (`reference`) is the port's `clip_and_fill` with its near clip, the four 2-D
clips and the flat and Gouraud fillers, transliterated. It draws a whole state with the stream's on
set into a 320 × 200 page cleared to 255. It is the exact oracle (§5) and the GPU test's reference.
It is not used for display.

**`classic` on the GPU, at native resolution:**

- **Decisions** come from the integer pipeline at ⌊s⌋ over the shape's set (§4.4): the order, the
  lists, the flat colours and the Gouraud vertex colours. This is the original's per-frame state,
  so shades step at the original's 35 Hz.
- **Geometry** is the interpolated float pose at s (§4.3). Back faces are culled in float at s with
  the same `normal · first vertex` test, so the drawn geometry and its facing agree. No outcode
  culls (§4.1).
- **Drawing.** Each polygon is fan-triangulated. All faces go into one draw call in painter's
  order (the GPU keeps primitive order), with no depth test and no blending, 1 sample per pixel,
  into the target's resolved `view`.
- **Colour.**
  - A flat face samples `pal[index]` exactly.
  - A Gouraud face interpolates its 8.8 colour in screen space (`@interpolate(linear)`), as the
    original's spans do, then truncates to the index.
  - The 6-bit entry is divided by 63 and decoded from sRGB (`srr_gpu::with_wgsl`).
- **Background.** The page clear is index 255, which the main palette makes black. The void, the
  sky and the streets are black, in every shape.
- **Known differences from the reference:**
  - the filler's 4-pixel planar quantisation and edge rounding;
  - fan versus scanline Gouraud on polygons with more than 3 sides;
  - the near clip's copied Gouraud colour (`ZCLIPADDVX`);
  - in 9:16 and shapes wider than 16:9, the extended set.

### 4.6 smooth

- **Same geometry, same decisions where they matter.** Smooth uses the interpolated float poses and
  the float facing at s, over the shape's set (§4.4).
- **Depth instead of the painter (ruling U7).** A `Depth32Float` reversed-Z buffer with 4× MSAA, so
  the name hacks and the sort are not needed.
- **Coplanar faces.** Overlapping coplanar faces would z-fight where the original resolves them
  by list order. Each face gets a coplanar layer (`coplanar::layers`): one more than the highest
  layer among the earlier faces in `ORD0` order that lie in the same plane (normals within 1e-3,
  plane offset within 2 units) and overlap it, at most 15. Taking the highest layer rather than
  the count keeps every overlapping pair ordered.
  - The nine `_` instances get object layers 0–8 in instance order, as the stable sort draws them.
  - The depth is nudged by `(1 + (16·object layer + face layer)·2⁻²⁰)`, so ties resolve as the
    original's order did.
  - Measured (Task 5): no object of the scene has an overlapping coplanar pair, so every face
    layer is 0. `kulmatalot`'s faces are coplanar in 13 pairs (its four roofs at z = 6752, two
    walls at y = −33500) but form disjoint boxes. Between instances, the nearest near-coplanar
    overlaps are 3–13 units apart (`katdetai03`'s decals over `talokoe`'s roof, `puistotie` over
    `_platform0`), all with the later instance on top, which depth resolves on its own.
- **Lighting.** It is the original's model: a light fixed in camera space,
  L = (12118, 10603, 3030) in 1.14 units, and `b = 128 + (n·L)/2²¹`, clamped to 0–255. Here n is
  the rotated normal as the original rotates it, in 1.14 units and not renormalised, so a unit
  normal gives `b = 128 + 128·cos`.
  - The shade is `b / 2^k` with k = 5, 4, 3 for `F_SHADE8`, `F_SHADE16` and `F_SHADE32`, clamped
    to [1, 30]. With no shade bits it is 1.
  - Smooth computes all of this in floating point, without truncation: per face for flat faces,
    and per pixel from perspective-interpolated vertex normals for Gouraud faces.
- **Colour.** Smooth reads the material ramp `pal[base + shade]` at the continuous shade,
  interpolating linearly between neighbouring entries in display units, then divides by 63 and
  decodes. The ramp never reads past the face's own band's last entry (base + 7, 15 or 30).
- **The world beyond the city (ruling U6).** A full-screen pass, drawn before the objects:
  - A **road plane** at world z = −152, just under the lowest wheel the cars drive on. `Car02`'s
    lowest local vertex is z −150, and its `r0` z is at least 1. The plane is dark asphalt, 6-bit
    (5, 5, 7), hazing linearly toward the horizon colour from distance 20,000 to 200,000. It
    writes its depth, so slab bases and anything below the road are hidden. It fills the original's
    black streets and the void beyond the city.
  - A **night sky**: by the view ray's world elevation, from the horizon colour (6, 8, 12) to
    black at 30° and above.
  - These colours are starting values. Task 5's look-check may tune them, and the code records
    them as named constants.
- **The logo at the end** stands on the road plane, hazed at about 82,000 units.

### 4.7 The fade to white (ticks 3883–3898)

The picture is state 1801. The fade has n = t − 3882, clamped to 0–16.

- **classic** keeps the original's DAC write from entry 255:
  - display entry j < 255 shows `min(63, main[j + 1] + 4n)`;
  - entry 255 shows `min(63, main[0] + 4n)`.
  Every colour shifts one entry up its ramp. The void (255) fades from `main[0]` = black. n is
  whole (⌊t⌋ − 3882).
- **smooth** fades without the rotation: every colour, the sky and the road included, becomes
  `min(63, c + 4n)` in display units, with n continuous.
- At n = 16 everything is white in both styles. The white frame holds after the end.

### 4.8 Rendering

One effect, `effects/u2e`, and one WGSL module, `u2e.wgsl`:

0. **JPLOGO's picture** (ticks < 49): `logos::JellyPicture`, JPLOGO's own pass, whitened
   (§4.2). U2E's passes draw nothing then.
1. **The intro pass** (ticks 49–281): full screen, column and sides (§4.2); it carries the
   whitened picture's rectangle (in the style's JPLOGO framing) and the morph `m` for ticks
   49–67.
2. **The world pass** (smooth, ticks ≥ 282): full screen, the sky and the road plane. It writes
   reversed-Z depth (`512/Z_road` on the plane, 0 on the sky).
3. **The object pass** (ticks ≥ 282):
   - classic: painter's order, no depth attachment (the target's depth view has 4 samples), 1
     sample, into `view`;
   - smooth: depth `Greater`, 4 samples into `msaa_view` resolved into `view` (or straight into
     `view` when the target has 1 sample).
   - Vertices are camera-space (X, Y, Z) from the CPU. The vertex shader projects them (§4.1) to
     clip space with w = Z. Per-face attributes are the palette base, the ramp length, the flat
     shade or the Gouraud flag, and the coplanar layer. Per-vertex attributes are the classic 8.8
     colour and the smooth rotated normal.
   - The fade (§4.7) is a uniform.

The CPU builds one vertex buffer a frame, about 4,000 triangles at most, and one uniform block: the
phase, the intro colours, the reference-to-NDC transform (scale and offset), the inverse camera
rotation for the world pass, and the fade. The 256-entry palette is uploaded once. The cost is
small; 4K at ≥ 120 fps has ample headroom.

`pass::view_transform(frame)` maps reference (u, v) through `fit_inside(320, 180)`; it and the
grids take (u, v) in square units, v = 1.2·(row − 25).
`pass::ORIGINAL_GRID` maps the window onto a 320 × 150 target, one target pixel per original
pixel. Tests use it to compare with the reference.

### 4.9 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| opening | JPLOGO's classic picture whitening by the original's integer DAC at whole ticks; white from 32 | JPLOGO's smooth picture (art) whitening continuously, its backdrop fading to black; white from 31.5 (§4.2, rulings U16, U17) |
| intro | the white grows from the picture's rectangle to the column over 49–67 at whole ticks, by pixel centres, aliased (§4.2, ruling U18) | the white grows from the picture's rectangle to the column over 49–67, continuous, antialiased; a band across in a portrait frame (§4.2, ruling U18) |
| geometry | interpolated float poses at s | the same |
| scene | the stream set inside the 4:3 extent, the extended set beyond it (§4.4) | the same |
| visibility | painter: the original's sort, name hacks and lists at ⌊s⌋ | reversed-Z depth, coplanar layers |
| facing | float at s | the same |
| shading | integer flat and Gouraud indices at ⌊s⌋, palette lookup | the original's light in float, per pixel for Gouraud, ramp interpolation |
| beyond the city | black void | road plane and night sky |
| edges | 1 sample | 4× MSAA |
| fade to white | whole steps, DAC rotated by one entry | continuous, no rotation |

### 4.10 Out of scope

- The block-3 music variant (§3.1). (JPLOGO's picture under the whitening is in scope since
  2026-12-02, ruling U16.)
- The port's whole-demo view switch at U2E's start (§3.3): the remaster keeps the original's
  400-line picture until the column.
- The ring's start-up and deadlock behaviour (none shows in the steady 2-tick cadence: the replay
  finds no irregular page from tick 282 on), the skipped first draw, and the uninitialised `fov`.
- In the GPU classic: the filler's planar quantisation and the near clip's copied Gouraud colour.
  The CPU reference keeps both.
- The release-versus-tree Gouraud residual (A30): the port is the reference.
- Evaluating `VISU/C/SCENE/U2E.PRJ`'s 3D Studio keyframer tracks to recover the vehicles' hidden
  paths. The bridges of §4.4 stand in for them. It is a possible later improvement.
- HDR, bloom and other post effects.

## 5. Testing

- **Music** (`srr-music`): the §3.2 anchors, and no order above 18 before tick 280.
- **CPU unit tests** (`effects/u2e`):
  - the scene: conum 58, 42 distinct objects, 1,796 vertices, 987 faces; nine `_` instances;
    `U2E.028` is `"s01"`; field of view `0x1c` in every frame; 1,802 frames with the END last;
  - the replay: the classification is exactly the six moving instances of §4.4, with those spans;
    camera step ≤ 801 units, forward axis ≤ 3.2°, full rotation ≤ 4.5°; lerp + Gram–Schmidt
    within 1e-3 rad of a slerp at every midpoint;
  - the bridges: they pass through their end poses, the translation exactly and the rotation
    within 2e-2 of the raw integer matrix (the slerp is of the normalised rotations). No vertex
    of a bridged state lands in the exporter's frame (x′ ∈ [0, 320), y′ ∈ [0, 200), Z > 256,
    centre (160, 100)), at whole states or at quarter states with the interpolated camera
    (ruling U11);
  - `fixed`: `camera_angle(0x1c00, 225) == (446, 391)`; `window(0,319,25,174,…)` centre (159, 99);
    the port's `math.rs` and `draw.rs` unit-test vectors, adapted;
  - the timeline: s(282) = 1, s(3882) = 1801, s(5000) = 1801; the phase at 48 / 49 / 98 / 99 /
    281 / 282 / 3882 / 3883 / 3898; the intro colours of §4.2; the fade colours of §4.7, including
    the rotation;
  - the name hack: `s01`'s sort distance is 1 at state 1000 and its `single_z` at 900 and 1100.
- **The exact port oracle** (`sha2` as a pinned dev-dependency): the CPU reference at state s, with
  currframe 2s, gives 64,000 indices whose SHA-256 equals the port's `.idx` at boot 698 + 2s:

| state s | boot | `.idx` SHA-256 |
|---|---|---|
| 1 | 700 | `09697f9f4f41b86a90725dc02c5f656a0297b5b717de53aa9621d0ccb73ea6f7` |
| 151 | 1000 | `0fc25e4a4c5f5cb4225f31940e74f50cf5923ac1be38bc91f6e6c895fb96274a` |
| 451 | 1600 | `02d8e813e8099bc64c008573eaddaff109291852473241d79c8c78908b19ae7a` |
| 951 | 2600 | `8b5d7ab9f8c22c5944140020f6df5b74fa3f526d158160a2b955b8fd6ffac055` |
| 1000 | 2698 | `cdb03f87a61b4f68c8263e899f035abfe0a91937ed0f45c49d90bcd79da4b9c8` |
| 1030 | 2758 | `5dcd0b55773d22e51bf33741992774e585ccfe881d8841fc0df01db27be05626` |
| 1151 | 3000 | `3d0aa80607bcc98f5a7b5e3eab36d431c9b4e21b9f57da99f01b9f2e5bad104c` |
| 1451 | 3600 | `d287ac4f72ef46f298d356248fd822fa67f9204c5ce1ba599616d1ec2112037d` |
| 1700 | 4098 | `5102f5be7e43ef3d3b00ef36b7ee16d95a8b9d5866b1f4b554bb42b649413322` |
| 1801 | 4300 | `5f6d0c6a49fe48b88d18e57f554bd4bb548813859a0ca1d6dc956c37c61fa354` |

  State 1000 is inside the `s01` hack window; 451 has the Gouraud trees. State 1030 is the one
  where the `s01` distance-1 hack changes the picture (without it the page hashes `ddfe62c8…`);
  `tests/port_oracle.rs` pins it separately from the nine. Also exact: state 1801
  through classic's fade palettes, as RGB with each 6-bit value v written as `round(v·255/63)`:

| tick | boot | `.rgb` SHA-256 |
|---|---|---|
| 3882 (n = 0) | 4300 | `f2fc45d7bdd87afaac8a47b842b02e0f995ce7f02df900268fe818391bcd0423` |
| 3890 (n = 8) | 4308 | `5dfdcb08a967683aebe75cacbe33f1e1e96b85154c9eab60c2d90fbac3be66a4` |
| 3898 (n = 16) | 4316 | `20f3d62fced3ac8938933a1f3aca1dbe92b058808f88bdea2937ce5d788f9df8` (all 255) |

- **GPU classic against the reference.** Render the nine states through `ORIGINAL_GRID` at
  320 × 150 and compare with the reference's rows 25–174 through the palette. Each state must stay
  within its ceiling in the per-state table described below. Record the measured shares in the
  test's comment.
  - Measured (Task 4): the share of pixels more than one ramp entry off is 1.0–4.5% per state.
    The colour share (any difference over 3/255) reaches 13.4% at state 451 (the Gouraud trees)
    and 5.4–7.3% at 1151, 1700 and 1801, where many pixels are one ramp entry off. There are two
    causes, both §4.5/§4.10 differences:
    - the block filler: the reference's Gouraud spans walk planar 2- and 4-pixel blocks from the
      right edge with a truncated slope;
    - the near clip's copied Gouraud colour (`ZCLIPADDVX`): at state 451, 1,543 of the 5,035
      pixels one entry off, and 93 of the larger differences, lie in near-clipped faces.
    At 451 the ±1 pixels split +1 (GPU higher) 3,803 against −1 1,232. State 1's 0.98% (469
    pixels) is the window's row 174, which the original never fills, plus a 149-pixel column.
  - The test bounds each state by its measured colour share and index share plus 0.5 points (a
    per-state table). A projection shift of δx = 1 and a Gouraud index + 1 each exceed it at
    several states. Also asserted: the effect picks the stream set at 16:9, 4:3 and 320×200,
  and the extended set at 9:16 and 21:9.
- **Golden images:** ticks 85 (the band fading), 284 (the first wall), 1400 (state 560, roofs and
  the ship), 2300 (state 1010, `s01`'s distance forced to 1), 3700 (state 1710, the logo) and 3890 (fade step
  8), at 320×180 and 180×320, both styles: 24 PNGs. The opening (`tests/opening.rs`, through the
  effect): ticks 0 (JPLOGO's picture), 16 (half white), 32 (the white rectangle) and 58 (smooth's
  rectangle half-way to the column), 16 PNGs. Every blessed PNG is looked at and compared by
  eye with the port's frame at boot 418 + tick. Golden-free assertions:
  - classic and smooth are white at ticks 200 and 3898, in every shape;
  - at 331×180 smooth (tick 67) the column's edge pixels are half covered;
  - at tick 284, 320×180 classic, more than 95% of pixels show `pal[26]`;
  - at tick 1400, 180×320 smooth, the bottom quarter has under 2% pure black pixels (the road
    plane fills the void);
  - at tick 3700, 180×320 classic, the top tenth is black (the void above the logo).
- **The opening** (`tests/opening.rs`, ruling U16): tick 0 equals JPLOGO's last frame byte for
  byte in both styles at 320×180, 180×320, 400×300 and 192×108; the adapted reference (JPLOGO's
  settled screen, the inherited DAC, `U2e::fade_in_step`) hashes to the port's `--block 3` frames
  17417–17467 (§3.3); classic at 1600×1200 is that screen within 1/255 per cell at ticks 0, 1, 8,
  16, 24, 31, 32, 33, 40 and 48; smooth's white rectangle at 48.999, 49, 58 and 67; the switch
  at 49 changes edge pixels only, by at most 1/255; classic's white never moves an edge by more
  than its eased step plus a pixel between consecutive ticks 32–68 (16:9, 9:16), and at 4:3
  ticks 48–66 equal 67. `effects/logos/tests/jelly_picture.rs`: the
  picture is white on black from step 32 in both styles at 16:9, 9:16 and 4:3, and art and the
  indexed painting whiten alike.
- **Effect tests:** the name and duration; rendering is a pure function of time (tick 3000 cold
  equals tick 3000 after 0, 1000 and 2000, in both shapes); the frame holds after the end.
- **By hand:** live smoothness at 120 Hz and above on a native desktop; a 4K export of each shape.

## 6. Rulings to confirm

- **U1 — music alignment.** The port's `--part u2e` alignment (`pre_roll` 10, no `skip`), which
  is the demo's own `SECOND 4` run exactly. Cost if wrong: against a mid-chain demo run the music
  sits 14 ticks (0.2 s) earlier relative to the intro, and against the original's full run about
  6 ticks later. Everything from the gate on is the same.
- **U2 — the intro is recomposed.** The band is the viewport and fills every shape. The column
  keeps its full height, only the sides fade up, and the bars (the 252 fade) are not drawn. Cost if
  wrong: the column-to-band transition reads as "sides brighten" instead of "bars close in".
- **U3 — smooth fades the column in over ticks 0–32**, where the demo whitens JPLOGO's picture;
  classic shows the port's black until tick 49. Cost if wrong: a look difference only.
  *Replaced on 2026-12-02 by U16 (JPLOGO's picture whitening, both styles), U17 (smooth's
  backdrop fades to black) and U18 (the white grows from the picture to the column over 49–67,
  in both styles), in `docs/superpowers/rulings/2026-11-02-u2e.md`.*
- **U4 — the original's projection in both styles**: focal lengths 446 and 391 (5.2% vertical
  stretch) and the off-centre (159, 99) centre, with `fit_inside(320, 180)`. Cost if wrong: a
  slightly squashed or offset picture if a true perspective is preferred.
- **U5 — the extended scene, only beyond the exporter's 4:3 frame.** 16:9 and 4:3 draw the
  stream set. 9:16 and shapes wider than 16:9 draw the extended set:
  - the 51 static instances are always present;
  - `BuildingH` and `fcirto01` #57 hold their end poses;
  - vehicles are bridged across gaps of at most 160 states, never inside the exporter's frame,
    and absent otherwise.
  Both styles. Cost if wrong: approximate vehicle paths, or a vehicle popping at a span edge, in
  9:16's extra height; small differences in classic 9:16's central region.
- **U6 — smooth's world**: a dark road plane at z = −152 and a night-sky gradient instead of the
  black void. Cost if wrong: smooth's streets and sky are no longer black.
- **U7 — smooth uses a depth buffer** with coplanar layers, instead of the painter's order and the
  name hacks. Cost if wrong: smooth shows the true occlusion where the original's sort was wrong
  (`s01` during states 901–1099, the floors).
- **U8 — the fade's DAC rotation** is kept in classic and dropped in smooth. Cost if wrong: look
  only.
- **U9 — classic interpolates geometry** at s, and takes its decisions (order, lists, shades) from
  the integer pipeline at ⌊s⌋. Facing is float at s. Cost if wrong: shades step at 35 Hz while
  positions glide.
- **U10 — near-16:9 shapes draw the stream set.** A shape whose `fit_inside(320, 180)` width is at
  most 320 · 1.02 (1366 × 768, 1920 × 1079) uses the stream set, like 16:9. Cost if wrong: a
  sliver of extra side margin shows only the stream's objects.
- **U11 — the bridges are checked at quarter states too.** Any bridge sub-state
  (s + 0.25 / 0.5 / 0.75, with the interpolated camera) that enters the exporter's frame drops the
  neighbouring whole states. Cost if wrong: a vehicle is absent a little longer in 9:16.
