# Second Reality Remastered: RAYSCRL

Date: 2026-11-02. Status: implemented. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface and lifecycle, §3 time, music and output, §5 testing, §6 rules). Nothing here
changes the foundation. The only changes outside the new effect are a new constant,
`srr_music::RAYSCRL_START`, and five original files copied into `assets/WATER/`.

## 1. Intent

RAYSCRL ("Peilipalloscrl.", the mirror-ball scroller) is the raytraced picture: a dark blue pool
of rippling water with two chrome spheres. A flame and then a jewelled sword scroll past in front
of the camera, and both spheres reflect them, each reflection distorted and moving with the
scroll.

- **The picture** fades in from black. The reds arrive about twice as fast as the other
  channels, so the highlights glow orange on the way in.
- **The scene holds**, still and empty, for about 7.4 s.
- **The strip scrolls** on a music cue: first the flame, then the sword.
- **The fade-out** to black starts on a second music cue.

Nothing is raytraced at run time in the original. The scene was rendered offline with POV-Ray
(`WATER/KK.POV` for the picture, `R1-R5.POV` for the maps), and `DATGEN.PAS` turned pairs of
renders into three lists (`WAT1-3.DAT`): for each texel of a 158×34 window of the 400-column strip
`MIEKKA.SCI`, the screen pixels in which it is seen, directly or in a sphere. The blit writes the
texel there, or the background pixel where the texel is 0 (a colour key). The port's wiki page
(`wiki/RAYSCRL.md`) explains the trick in full.

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- a resemblance to the original, with creative liberties allowed;
- the effect is a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run being remastered is the port's `--part rayscrl` run.** That is MUSIC1 from order 86
  with the port's 268-poll pre-roll, which the port's fidelity doc pins to the reference trace
  (88:0 at the part's tick 0, four exact or near-exact keyframes). No `Start::skip` (ruling
  candidate RS1, §3.2). Every tick below is the port's dump index.
- **Smooth really ray-traces the scene, at full resolution** (ruling candidate RS2). The decision
  rests on two measurements (§4.4, §4.5):
  - the 1993 scene files reproduce the picture: a ray tracer of `KK.POV` (camera, two mirror
    spheres, rippled water, sky plane, one light, fog) differs from `BKG.CLX` by a mean of 3.9/255
    per channel, and 95.4 % of the pixels have a mean |Δ| over R, G, B below 16/255;
  - they reproduce the maps: tracing `R1.POV`'s camera, strip box and spheres explains 99.6 % of
    the 20,858 listed pixels, and with a fitted texel parameterisation the direct view's column
    is exact at 17,330 of 17,334 pixels and the near sphere's at 3,016 of 3,060.

  So smooth needs neither the 320×200 picture nor the lists. It traces the pool, the spheres and
  the strip at every output pixel, and the strip's reflections are real reflections. Widening the
  camera recomposes the scene for 16:9 and 9:16 with no extension tricks.
- **Classic is the original, exactly, inside the 320×200 frame.** Its index frame is a closed
  form of `DEMO.PAS`'s blit and scroll (0 differing indices against the port at 24 dumped ticks,
  §4.2). Outside the frame (16:9's sides, 9:16's top and bottom) the classic grid continues with
  the same scene model, one sample per reference pixel, dithered between the picture's own palette
  entries (ruling candidate RS6). `BKG.CLX` has no margins of its own to keep.
- **Smooth's liberties** (ruling candidates RS3–RS5, RS7, RS8): physical reflections of the strip,
  the strip also reflected in the water, the ripples moving slowly outward, a sharp-pixel strip (RS7, 2026-11-19), and
  continuous fades and scroll. Classic keeps none of these.

### Success criteria

1. `remastered --part rayscrl` plays RAYSCRL with its music, live, at any refresh rate,
   landscape or portrait. `--style classic` and `--style smooth` both work.
2. `--part rayscrl --export out.mp4 --size 3840x2160 --fps 120` writes the whole part
   deterministically, and so does `--size 2160x3840`. The part is 2,053 ticks (29.29 s).
3. Every event in §3 lands on its tick. In `classic` at 4:3, each frame's colour index equals the
   port's at every pixel (§4.2's hashes).
4. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/rayscrl.rs`: `Phase`, `confirm`
  (`GATE_CONFIRM_TICKS = 7`), `fade_in_tick`, `main_tick`, `scr`, `shift_and_fill`, `ramp`,
  `pos_list`, `MUSIC_PRE_ROLL = 268`;
- `SecondRealityRust/wiki/RAYSCRL.md` and `docs/fidelity/rayscrl.md` (§1 timeline, §4 the gates,
  §5 the fade);
- the original source, `upstream/SecondReality/WATER/`:
  - `DEMO.PAS` and `ROUTINES.ASM` (the part);
  - `DATGEN.PAS` (the converter: rows from `GREEN.CLX`, columns from a render's red channel);
  - `KK.POV` (the picture's scene) and `R1.POV`..`R5.POV` (the map scenes; they differ only in
    the box's "Scroll translate", 0, −0.5, −1, −1.5, −2);
  - `RGB.TGA` (the box's image map: a 256×32 red ramp), `GREEN.CLX` (the row mask),
    `COLORS.INC`, `SHAPES.INC`;
- the assets, from the port's `assets/WATER/` (identical to the tree's):

| file | bytes | SHA-256 |
|---|---|---|
| `BKG.CLX` | 64,778 | `d911d7f64d5dc5bc412e172177bcfe77fa2d2a03961a1cded774387cdc9523e3` |
| `MIEKKA.SCI` | 14,778 | `3c98ad931328605c9009c4b078b7b29e74575f9a8bbcea0446d4009dcf4a48a2` |
| `WAT1.DAT` | 23,096 | `4a454f4e529fe1617c1b6cafcd0b7852f198eb870e37f52da510f2dc5201e800` |
| `WAT2.DAT` | 23,034 | `dc513b4f06d2876a28963f4d1e8b1c509d4fff1c65b28460f031d1ce6210f3e7` |
| `WAT3.DAT` | 27,818 | `b7af775c7247e2eed95800a68f8901ab641e735d896bbf7a79c85731cd38e27b` |

- `BKG.CLX` is RIX3 320×200; its own palette is unused. `MIEKKA.SCI` is RIX3 declaring 400×250
  and carrying 35 rows (`sr_assets::load_any` reads 400×35); the part uses its palette for
  everything and its first 400×34 pixels as the strip. 64 of its palette entries differ from
  `BKG.CLX`'s.
- The picture uses 190 indices, all within 0..191. The strip uses 66: 0, 84 and 192..255. Seven
  entries have blue 63: 39, 78, 100, 113, 125, 134 and 191. Examples (6-bit): 39 = (53, 53, 63),
  84 = (8, 8, 12), 192 = (63, 63, 42), 200 = (55, 40, 5), 255 = (52, 45, 36).
- The strip's inked columns are 0–1, 3–351, 354–355 and 357–359; columns 360..399 are 0 in every
  row.
- The lists: 5,372 columns each (158 × 34); 6,176 / 6,145 / 8,537 offsets (20,858, pairwise
  disjoint); at most 24 offsets a column; offsets within 0..63,999. `DATGEN.PAS` writes the
  columns band by band from green value 34 down to 1, and within a band from red 1 to 158. So
  list column `i` is band `i div 158` (green `34 − band`, the strip row `band`) and window column
  `i mod 158` (red `col + 1`).

## 3. Timeline and music

Tick n is the port's `--part rayscrl` frame index n. All rows were **measured on 2026-11-02** from
the port's release binary:

```
secondreality --part rayscrl --headless --no-audio --dump-dir … --dump-frames … --positions …
```

The measurements came from its per-tick CSV, its dumped `.idx`/`.rgb` frames, and pure-Python
models of the source checked against those frames.

| tick | event | how it is known |
|---|---|---|
| 0–6 | black: the init gate's seven confirming polls (`musplus ≥ 0`). Index 0 everywhere | measured: frames 0 and 6 hash to 64,000 zero bytes |
| 7 | the picture is blitted under a black palette | measured: frame 7's indices are `BKG.CLX`'s pixels |
| 8 | still black (fade-in iteration 0 uploads nothing) | measured |
| 9–133 | **fade-in**: iteration y = T − 8 uploads on odd y, so the palette changes on odd ticks and holds on even ones. k = ⌊(T − 9)/2⌋ steps (0–62) | measured: 0 mismatching entries at 9, 10, 37, 38, 133, 134 |
| 134–653 | **hold**: the full palette, except that the seven blue-63 entries and the strip's two green-63 entries (192, 232) show 62; the strip window is still empty | measured: 500 and 653 are frame 7's indices |
| 654 | **the main loop's first draw** (the stage-2 gate: 89:16 first at 647, confirmed for seven ticks) | measured |
| 679 | first ink: the first non-zero strip texel lands on a listed pixel | measured: 678 is frame 7's indices, 679 differs at 1 pixel |
| 654–1987 | **the scroll**: map m = (T − 654) mod 3 is drawn each tick; the window shifts after every third | measured: 0 differing indices at 19 ticks, §4.2 |
| 1988–2052 | **fade-out**, i = T − 1988 (0–64). The cue (`musplus = −11`) holds from 1981 and is confirmed for seven ticks; the scroll continues | measured: 0 mismatching entries at 1988, 1989, 2000, 2051, 2052 |
| 2052 | the last frame: every entry black. The port's part ends here and holds it | measured: 2060 equals 2052 |

The effect lasts **2,053 ticks** (29.29 s). After that, its last (black) frame holds.

In seconds (÷ 70.086): first fade upload 0.128 s; full colour 1.898 s (133); the scroll from
9.331 s (654), first ink 9.688 s (679); the fade-out from 28.365 s (1988); black at 29.278 s
(2052).

### 3.1 What the demo plays

`--block 3` labels RAYSCRL's picture from block index 12,524 (the player stands at 86:58) and
publishes 88:0 first at block index 12,546, part-local 22; 88:1 follows at part-local 30, eight
ticks later, as in the `--part` run (0, 8). From there on the block-3 music at part-local
k + 21 equals the `--part` music at k on 1,969 of 2,053 ticks (k + 22: 1,882 of 2,052 comparable ticks). The difference is
the sub-tick phase of the 8.08-tick rows, not a different song position. The block's next part
(3DSINFLD) takes over at block index 14,598.

The port's fidelity doc (§4) pins the `--part` start to the reference trace: the published
position at the four keyframes is the trace's, and two keyframes match exactly (the other two
differ by 3 and 42 pixels, the release's patched strip). So the `--part` alignment is the
original's, and RAYSCRL needs no `skip` (ruling candidate RS1).

### 3.2 Music Start

- `RAYSCRL_START = Start { song: "MUSIC1", order: 86, skip: 0, pre_roll: 268, tick_offset: <found> }`.
- Order 86 is the port's `music_for_part("rayscrl")`: playing through the `254` marker at
  order-list entry 87 sets `zplus` bit 1, which the init gate's `musplus ≥ 0` needs. The 268
  pre-roll polls are the port's `MUSIC_PRE_ROLL`; `play_song(86)` publishes 88:0 on the 269th
  poll, the part's tick 0.
- `tick_offset` is found the TECHNO way: search 260..=280 for the one value under which every
  anchor holds. Expect 269 (pre-roll + 1, as TECHNO's 255/256 and MINVBALL's 256/257).
- The pre-roll overflows the player's 0.2 s ring, as TECHNO's and MINVBALL's do; `Music::opening`
  already handles it. A test asserts the ring is full after `new`.

Anchors: effect tick, then the published (order, row). Each pair is the last tick of one row and
the first tick of the next.

| effect tick | published | | effect tick | published |
|---|---|---|---|---|
| 0 | (88, 0) | | 1980 | (91, 52) |
| 7 | (88, 0) | | 1981 | (91, 53), first: `musplus = −11` |
| 8 | (88, 1), first | | 1988 | (91, 53), last |
| 646 | (89, 15) | | 1989 | (91, 54), first |
| 647 | (89, 16), first: the stage-2 condition | | 2045 | (91, 60) |
| | | | 2046 | (91, 61), first |

Also asserted (the port's gates, `GATE_CONFIRM_TICKS = 7`):

- `musplus ≥ 0` at ticks 0..=6 (the init gate passes, the blit lands at 7);
- `musplus = −11` at 1981..=1988 (the cue is confirmed after 1981..=1987, the fade acts at 1988);
- no run of seven consecutive ticks with `musplus = −11` starts in 654..=1974.

The remaster reads no music at run time. These tests tie its fixed ticks to the player.

## 4. RAYSCRL remastered

### 4.1 Screen and recomposition

- **The reference frame** is the original 320×200 screen shown at 4:3: a row is 1.2 units, the
  frame is **320 × 240 units**, and the view is `Framing::fit_inside(320.0, 240.0)`, so the
  original 320×200 is always wholly inside it (no crop). Both styles use the same view
  (`grid::view_rect`; classic's grid clamps the aspect to 1:4..4:1, §4.6).
- **Placing the view** (ruling RS-M3, which replaces RS-M2): the columns are centred on 160. The
  rows are centred on row 100 unless that would show rows above the **top visible row**; then
  the top sits at that row and the rest of the view goes below:
  `top = max(100 − rows/2, top_row)`, `rows = eh/1.2`.
  - `top_row` is derived from the model (§4.4, φ = 0, cell centres), not set by hand. Going up
    from row 0, it is the last row in which some column reaches 4/255 in a channel. That is row
    **−66**: the water's far edge (z = 500). Above it the fogged far water is exactly black
    (row −67's brightest pixel is 3.3/255, rows −68 and above are 0).
  - 4:3 and every wider shape have 200 rows, so `100 − rows/2 = 0` and they are unchanged.
    16:9 gains columns −53.3..373.3.
  - Tall shapes stay centred down to the aspect whose centred top reaches −66 (332 rows, aspect
    ≈ 0.80, about 4:5). Narrower shapes are anchored at −66. The top is continuous in aspect:
    it moves from 0 at 4:3 to −66 at about 4:5, then holds.
  - 9:16 shows rows −66..408.1 (centred it would be −137..337, and its top 15 % was a black
    slab). 1:4 shows rows −66..1000.7. The rows gained below are the lit near water.
- **The camera** is POV-Ray's: location L = (10, 50, −50), looking at the origin, sky (0, 1, 0),
  direction length 1, right length 1.33, up length 1 (left-handed, x right, y up, z forward):

  ```
  D = normalize(−L)                    = (−0.140028, −0.700140,  0.700140)
  R = 1.33 · normalize((0,1,0) × D)    = ( 1.304172,  0,         0.260834)
  U = normalize(D × R)                 = (−0.137309,  0.714006,  0.686544)
  ray(x0, y0) = normalize(D + x0·R + y0·U)
  ```

  For a reference pixel (px, py), with fractional positions allowed:
  `x0 = (px + 0.5)/320 − 0.5`, `y0 = 0.5 − (py + 0.5)/200`. This is the definition measured in
  §4.4 and §4.5. For an output pixel, its reference position comes from the frame transform, so
  16:9 widens the horizontal field (x0 within ±0.667, 83.1° instead of 67.2°) and 9:16 the
  vertical one (y0 from 0.83 down to −1.54 at 9:16, 96.7° instead of 53.1°). Nothing is cropped;
  in tall shapes the original's view sits above the middle (RS-M3).
- **What the extension shows** (rendered from the model, §4.4–4.6): 16:9 shows both spheres whole
  on the right, and more water and more of the strip's near end on the left. 9:16 shows the far
  water up to its edge above the frame, and the near water below it, with a large ring highlight
  and the near sphere's full lower half. The strip reaches about 47 rows above the frame before
  the box ends. No output row band of more than 2 % of the height is black (every pixel below
  4/255) at the hold, at 9:16 or 1:4, in either style (§5).

### 4.2 Classic: the closed form

The port's blit and scroll reduce to a closed form; no replay is needed.

- **The window.** `fbuf` holds 158 × 34 bytes, band b (strip row b) × window column c. The shift
  moves the whole buffer left one byte and the refill writes `font[x·400 + scp]` into the first
  byte of band x + 1, which the next shift carries to band x, column 157. So after N shifts:

  ```
  j = N − 159 + c
  texel(b, c, N) = 0                               if j < 0
                 = font[b·400 + min(j, 390)]       otherwise
  ```

  The `min(…, 390)` is the `scp < 390` stop. It is invisible: column 390 is 0 in every row.
- **The draws.** Map m (WAT1..3 = 0..2) is drawn at ticks T ≥ 654 + m with T ≡ 654 + m (mod 3).
  The shifts happen after the map-2 draws, at ticks 656, 659, …. So a pixel of map m shows, at
  tick T:
  - nothing new (the background) if T < 654 + m;
  - otherwise `texel(b, c, N_m)` with `N_m = ⌊(T − 654 − m)/3⌋`, and the background index where
    that texel is 0.
- **The frame.** Ticks 0–6 are all index 0. From 7 every pixel is `BKG.CLX`'s index unless a map
  pixel overrides it as above. After 2052 the frame of 2052 holds.

This reproduced the port's indices with **0 differing pixels** at ticks 0, 6, 7, 8, 500, 653–660,
678, 679, 680, 700, 1000, 1038, 1200, 1300, 1500, 1538, 1700, 1900, 1988, 2000 and 2052. The
tests hash these (SHA-256 of the port's 64,000-byte `.idx`):

| tick | SHA-256 |
|---|---|
| 0 (and 6) | `4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74` |
| 7 (and 8, 500, 653–678) | `afda560cbf29fce267ec3e29e949bb4deeb47ea4a81e57992354d916ff03e660` |
| 679 | `850d317cd6af56f34c1ee172b59aa4e71eaa3c99d7cf1db99ebd8f15b61abd35` |
| 680 | `06ed93cd2bc8510d60d1a590fe4416f7527f6703c345210d3f45f7424e463e4c` |
| 700 | `dfa210b8edd990dde5b9f86c7c2d43894f424245cc0e19b2fc26bcaddbcb4392` |
| 1000 | `9c997320e71c36f3952724b29ba524a7ecc84c384053126dd3f71a59efeb5b66` |
| 1038 | `c8bacf94d72777bbff767333b0484fd16b228ea0451523dae3f8d35cb5003f52` |
| 1200 | `5834f5d076e9acc72ba9a4552817bce357ff2dc05b0af4917c96687c16986916` |
| 1538 | `7e2c16287204e47aa20356738e63ad36c9c4d42dfc542a2fbc7329e97453580d` |
| 1900 | `e19a392fe87e82dc7b9e59b8507fdac0536bcfaf215949eba765abc3b5be56bf` |
| 1988 | `4c1c7a1ed258959693d865bbfebac3e5d9eb1d846bee62ba29ad7669a71a76f7` |
| 2000 | `c03041bb3c850241fe28bcc6666c5a8349451dddef3c7b74dc8e253a8b41822d` |
| 2052 | `ca68d8b1b0edb70ad056b1b7198cc2baa14d55bddc6c5d40ed90cd40d508c65e` |

The tree's `MIEKKA.SCI` is used, as the port uses it. The release's patched strip (3 and 42 pixels
at the keyframes 14000 and 14500, fidelity doc §6) is not reproduced.

### 4.3 Classic: the palette

The target is `MIEKKA.SCI`'s palette P (6-bit). For entry e with target (r, g, b):

| ticks | displayed |
|---|---|
| 0–8 | black |
| 9–133, k = ⌊(T − 9)/2⌋ | `(min(r, 2k + 1), min(g, k), min(b, k))`; entry 0 is black |
| 134–1987 | `(r, min(g, 62), min(b, 62))`: the seven blue-63 entries and the strip's two green-63 entries (192, 232) show 62 |
| 1988–2052, i = T − 1988 | `(max(0, r − 1 − 2i), max(0, g − i), max(0, b − i))`; entry 0 is black |
| from 2053 | black (2052's) |

The reds lead because the source's step loop runs `pf := 0 to 3`, stepping the next entry's red
too (`bugs.md` §19.2); the 62 is §19.3; the fade-out starts from the stepped array, so its first
upload lowers every red by one and shows the blue-63 entries at 63 (§19.4).

Examples: entry 39 = (29, 14, 14) at 37; (53, 53, 62) at 500; (52, 53, 63) at 1988; (28, 41, 51)
at 2000. Entry 200 = (29, 14, 5) at 37; (54, 40, 5) at 1988; (30, 28, 0) at 2000. Entry 39 is
(1, 0, 0) at 9. The port's `.rgb` dumps convert 6 to 8 bits by `round(v·255/63)`; that matters
only when comparing with them.

### 4.4 The scene model

Both styles share one model of the 1993 scene, in POV-Ray's display units (0..1, no gamma):
smooth evaluates it on the GPU per sample, classic on the CPU per reference pixel outside the
frame (§4.6), and the tests evaluate it on the CPU against the originals.

**Objects** (from `KK.POV`; `COLORS.INC` `MidnightBlue` = (0.184314, 0.184314, 0.309804)):

| object | geometry | pigment | ambient | diffuse | phong (size 80) | reflection |
|---|---|---|---|---|---|---|
| near sphere `s0` | centre (33, 10, −33), radius 20 | (0, 0, 0.5) | 0 | 0.3 | 1.0 | 1.0 |
| far sphere `s1` | centre (22, 10, 22), radius 20 | (0, 0, 0.5) | 0 | 0.3 | 1.0 | 1.0 |
| water | plane y = 1, \|x\| ≤ 10000, \|z\| ≤ 500 (bounded, as `KK.POV`'s cube), rippled normal | MidnightBlue | 0 | 0.6 | 1.0 | 0.6 |
| sky | plane y = 140, two-sided | (0, 0, 1) | 0.2 | 0.8 | — | — |

- **Light**: white, at (−10, 60, 30). Shadow rays test the two spheres only.
- **Ripples** (`ripples 0.4 frequency 0.04`): for a water point p, with q = p (one wave source at
  the origin; POV-Ray's ten sources lie within one unit of it, and the wavelength is 25):

  ```
  n = normalize((0, 1, 0) + q · 0.4 · sin(2π(0.04·|q| − φ)) / |q|)
  ```

  φ is the ripples' phase: 0 in classic, and smooth's moving phase (§4.7).
- **Shading at a hit** with normal n, view direction d, and L̂ toward the light:
  `local = pigment·ambient`, plus `pigment·diffuse·(n·L̂) + phong·max(0, reflect(d, n)·L̂)^80`
  only where n·L̂ > 0 and the shadow ray (from p + 10⁻³n) reaches the light (POV-Ray adds no
  phong on the unlit side). The sky uses `|n·L̂|` (the light is below it).
- **Recursion and fog**: `C = min(1, (local + reflection · C_next) · e^(−t/250))` per channel, with
  t the segment's length and `C_next` the colour along `reflect(d, n)` from p + 10⁻³n; at most 5
  reflections; a ray that hits nothing is black. A hit counts for t > 10⁻⁶.
- **The water's far edge.** The water is bounded at z = 500, as `KK.POV`'s cube is. In the 4:3
  frame this changes nothing measured below; in 9:16 it adds a faint edge at about row −65
  (≤ 4/255, deep in the fog).
- **Strip tracing** (`strip_path`, the maps' paths of §4.5 and classic's grid of §4.6) uses no
  normal offset: a reflected ray starts at the hit point and the next hit counts for t > 10⁻⁶.
  (With the 10⁻³ offset the example values of §4.5 move by 2–3·10⁻³.) Shading (`shade`) keeps
  the 10⁻³ offsets above. These are the CPU's f64 values; smooth's f32 shader uses a 10⁻²
  normal offset and a 10⁻⁴ hit epsilon (§4.8).

**Measured against the picture.** At 320×200 with `x0`, `y0` of §4.1 and one sample per pixel,
the model differs from frame 500's colours (`BKG.CLX` under the hold palette, so the seven
blues at 62, as dumped) by a mean of **3.9/255** per channel, and **61,065 of 64,000 pixels
(95.4 %)** have a mean |Δ| over R, G and B below 16/255 (truncating `255·C`; with every channel
≤ 16/255 it is 59,194, 92.5 %). The residue is the palette's quantisation and dither and small
ring-phase offsets.

Quantised to the nearest of the picture's 190 palette entries (6-bit RGB, Euclidean, on
`MIEKKA.SCI`'s full palette P, blues 63), the model's index q equals `BKG.CLX`'s own index at
**50.9 %** of pixels, and the mean 6-bit distance `|P[q] − P[bkg]|` is **1.75** (1.41 on the
frame's border). For reference, the model's colour is 0.89 from P[q] and 1.92 from P[bkg] on
average.

### 4.5 The strip

**The box** (`R1.POV`). The strip lies on a thin box whose front face carries `RGB.TGA`. A point
of the face has box-local coordinates (a, b), a ∈ [−256, 256], b ∈ [−32, 32] (POV's units before
the object's scale). Its world position, for render scroll s (0 in the model), is

```
x1 = 0.30·(a − 54 + s),   y1 = 0.25·b,   z1 = 0
then rotate x by −20°, y by −90°, x by 50°, with POV's rotations
  Rx(θ): (x, y cosθ − z sinθ, y sinθ + z cosθ)
  Ry(θ): (x cosθ + z sinθ, y, −x sinθ + z cosθ)
```

so `P(a, b) = O + a·eₐ + b·e_b` with O = (0, 12.409920, −10.413159),
eₐ = (0, −0.229813, 0.192836) (length 0.30) and e_b = (0.085505, 0.151006, 0.179962)
(length 0.25), perpendicular. The face is two-sided. It is not part of `KK.POV`: it casts no
shadow and is invisible except for the strip's inked texels.

**What the maps are.** `DATGEN.PAS` reads a render's red channel as the window column (red =
col + 1) and the fixed mask `GREEN.CLX` as the row (green = 34 − band). Map m's red comes from
the render with scroll s_m·(−1), s_m = 0, 0.5, 1 for WAT1, WAT2, WAT3. Tracing every listed pixel
through the camera, the box and the spheres (reflecting at the spheres; a water hit ends the
path):

| path | pixels | reds (cols + 1) |
|---|---|---|
| direct | 17,334 | 67–158 |
| near sphere `s0` | 3,060 | 27–157 |
| far sphere `s1` | 303 | 6–157 |
| two spheres | 69 | 34–154 |
| water or nothing | 92 | — |

**The fitted parameterisation.** The red is not linear in a: `RGB.TGA`'s ramp is non-linear,
the face is lit by ambient 1 plus diffuse 0.75 (`R1.POV`), and fog darkens it with distance. So the texel coordinates are
fitted to the direct pixels, by least squares over the basis

```
A = a/100, B = b/32
basis(a, b) = [1, A, A², A³, A⁴, B, AB, A²B, B²]
col⁺(a, b) = basis · Cc        (≈ red)
row(a, b)  = basis · Cr        (≈ 33 − band)
```

with the sample (a + s_m, b) for a map-m pixel. Measured coefficients (the implementation stores
its own f64 re-fit):

```
Cc = [138.643409, 35.274785, −10.515568, −0.553725, 0.229335, 3.782980, 0.743205, −0.761890, −0.237447]
Cr = [16.665645, −2.719807, −0.316524, 0.258703, 0.083447, 17.879157, −2.557750, −0.625341, 0.411607]
```

With them, `round(col⁺)` is the list's red at **17,330 of 17,334** direct pixels (the rest ±1),
and `round(row)` the list's row at **17,180** (the rest ±1). Examples: col⁺(−100, 0) ≈ 93.6,
col⁺(0, 0) ≈ 138.6, row(0, 0) ≈ 16.67. The fit holds over the direct data's a ∈ [−146.9, 60.3];
it reaches col⁺ ≈ 0 at the box's near end (a ≈ −255) and passes 158.5 near a ≈ 60–80. Beyond
a = 100 it is not monotone, so the strip is defined for a ≤ 100 only.

**The reflections' shift.** For a reflected pixel the render's red was darkened by the fog of the
longer path. With d_cam = |P(a, b) − L| and T the whole path's length,
`k = e^(−(T − d_cam)/250)` and the list's red is `round(k · col⁺(a + s_m, b))`:

- near sphere: exact at **3,016 of 3,060** pixels, the rest ±1;
- far sphere: within −2..0 at 298 of 303 (224 at −1, 74 at −2);
- rows, `round(k · (row + 1)) − 1`: exact or +1 at 2,953 of the near sphere's 3,060.

So the original's reflections show the strip up to about 10 columns behind where a mirror would
(at red ≈ 40; about 4 at red 140). Classic outside the frame keeps that shift (§4.6). Smooth
reflects physically, without it (ruling candidate RS3).

**Why the water does not reflect the strip in the original.** `GREEN.CLX` has no row there: the
model finds about 2,100 pixels where the rippled water would mirror the strip's window, plus
about 1,100 through water and a sphere, and none are listed. Smooth adds them (ruling candidate
RS4).

**Example pixels** (reference pixel → list entry → model):

| pixel | list (map, band, col) | path | a | b | T | d_cam |
|---|---|---|---|---|---|---|
| (100, 50) | (2, 12, 89) | direct | −108.326 | 2.947 | 24.795 | 24.795 |
| (40, 100) | (2, 29, 80) | direct | −120.954 | −25.471 | 21.696 | 21.696 |
| (250, 160) | (0, 19, 104) | `s0` | −62.515 | −4.280 | 53.694 | 37.328 |
| (280, 161) | (0, 2, 85) | `s0` | −98.713 | 25.697 | 55.482 | 28.570 |

(The row of (250, 160) is one of the off-by-one rows: the model gives band 18.)

### 4.6 Classic outside the frame

Classic draws on the reference grid: one cell a reference pixel, the cell's colour at the output
pixel's centre (nearest). Inside 0..319 × 0..199 the cell is §4.2–4.3 exactly. Outside, the grid
continues (ruling candidate RS6):

- **Background** (ruling RS-M1): the model's colour c (§4.4, φ = 0) at the cell's centre, in
  6-bit units, dithered in the picture's own checker. `BKG.CLX` is checker-dithered, so a flat
  quantisation showed a seam at the frame edge (a texture change at 4K, a tone step at tick 500).
  - Of c's 4 nearest among the 190 indices `BKG.CLX` uses (full palette, 6-bit RGB, Euclidean,
    lowest index on a tie), take the two, possibly the same one twice, whose even mix is nearest
    c. Order them by brightness 3R + 6G + B (lower index counts as lighter on a tie).
  - Lay them out by the parity of x + y. The phase continues the picture's: over the picture's
    2×2 checker blocks within 8 cells of the edge the cell lies beyond (left for x < 0, right for
    x ≥ 320, else top or bottom), whichever of lighter or darker sits on even x + y more often;
    a tie takes the whole picture's majority. Measured: left lighter-even (93 : 47), right a tie
    (59 : 59) so darker-even (picture 2,689 : 2,468), top darker-even (77 : 59), bottom
    lighter-even (156 : 139).
  - **The sides blend from the picture's edge** (rows 0..199 left of column 0 and right of
    column 319). Per row, the bias is the picture's 2×2 tone at the edge (columns 0–1 or
    318–319, the row's 2×2 block) minus the model's there. The outside cell adds it before the
    dither, with weight `(7 − d)/7` at distance d = 1..6 columns from the edge, and 0 beyond
    (`SIDE_BLEND = 6`). The picture's column 0 is darker than its column 1 and the model, so
    without the blend a faint line showed at the 16:9 left edge. Over the 16:9 grid, the 2×2
    tone step across the edge is 1.12 (left) and 0.83 (right) 6-bit units, against 2.20 and
    1.55 without the blend; the picture's own step between its edge block and the next is 1.18
    and 0.78. The inside is unchanged.
  - Over the frame, against `BKG.CLX`: horizontal neighbours differ at 62.6 % of the picture's
    cells, 23.3 % of the flat-quantised model's and 70.3 % of the dithered model's; the 2×2 block
    mean's distance from the picture's is 0.73 6-bit units flat and 0.67 dithered.
  - The cell then fades with the palette like any picture pixel.
- **Strip**: the cell's ray is traced as the maps were (direct, or through spheres only; ≤ 5
  reflections; a water hit or a miss means no strip). If it reaches the box at (a, b) with
  a ≤ 100: `red = round(k · col⁺(a, b))`, `green = round(k · (row(a, b) + 1))` (k = 1 for the
  direct view); if 1 ≤ red ≤ 158 and 1 ≤ green ≤ 34, the cell belongs to window column
  `red − 1`, band `34 − green`, and is drawn with map 0's timing (`N_0`). Otherwise it shows the
  background.
- These two static maps are built on the CPU, in f64, and cached by grid extent. The extent is
  the output's reference rectangle rounded outward to multiples of 16 cells, so a live window
  drag rebuilds only when it crosses a 16-cell step, and it is clamped to aspect ratios between
  4:1 and 1:4 (at most 960 × 208 or 320 × 1,088 cells, ≤ 410,000 cells; outside the clamp the
  edge cells repeat). A build must take < 0.25 s in release at the clamp limits. The grid for the
  initial frame is built in `prepare`, so the first classic frame does not wait for it. A later
  size change that changes the extent rebuilds synchronously in that frame's draw (≤ 0.03 s in
  release), so export stays deterministic.

The seam at the frame edge is the model-versus-picture residue of §4.4: a mean 6-bit distance of
1.75 between quantised and original entries (1.41 on the border). Two parts of it are the
picture's own: its column 0 is darker than column 1 (mean brightness 4.02 against 4.72 6-bit
units, the model 4.95) and so is its row 0 (1.65 against 2.23); and along the left edge the
model runs about 0.35 units brighter than the picture, with ring bands that do not line up
exactly. Inside the frame stays the original's. The side blend above removes the tone part at
the 16:9 sides; what is left is the ring bands' small misalignment. The top and bottom edges
(9:16) are not blended; no line shows there at 9:16 sizes.

### 4.7 Smooth

Smooth renders the model of §4.4 at every output pixel, with 4 rotated-grid samples a pixel
(offsets (±1/8, ±3/8) and (±3/8, ∓1/8) of a pixel), averaged in linear light. Its additions:

- **The strip is a textured plane in the scene.** Every ray segment (the camera ray and every
  reflection, off the spheres or the water) is tested against the box face before its surface.
  At a hit (a, b) with a ≤ 100, the strip's coordinates are taken from the fit at the middle
  map's scroll (s = 0.5):

  ```
  w = col⁺(a + 0.5, b) − 1                (window column, continuous; the window is w ∈ [−0.5, 157.5))
  u = N_s(t) + w − 158.5                   (strip column; texel j covers [j, j + 1))
  v = 33.5 − row(a + 0.5, b)               (strip row; texel r covers [r, r + 1), r = 0..33)
  N_s(t) = (t − 656)/3 for t ≥ 654, none before
  ```

  At whole ticks T = 656 + 3n every map shows N = n, and `⌊u⌋` equals classic's strip column at
  16,752 of the 17,334 direct pixels, and is within one at all of them; `⌊v⌋` equals its band at
  17,188, within one at all. (s = 0 would give 12,255 exact.)
- **The strip's colour** is `MIEKKA.SCI`'s palette for its index, a 6-bit display value. Smooth
  (since 2026-11-19, superseding the premultiplied Catmull-Rom with a `smoothstep` edge)
  decodes the strip once through srr-picture's `Enhancer` (`MaskRule::IndexIsNot(0)`, cutout:
  linear colour premultiplied by the mask, alpha the mask, 400 × 34 with mips) and samples it
  with the sharp-pixel sampler `picture_pixels` (sharp-pixels spec §2): every strip texel a crisp
  block, its edges ramping over one output pixel, handing over to the filtered mips where a pixel
  covers more than one texel. The map is perspective and, in the reflections, curved, and the
  path branches per sample, so no `dpdx`: the footprint per axis is the spread of the strip
  coordinates (u, v) across the pixel's 4 samples on the same path over the samples' extent
  (0.75 px; sharp-pixels §2.4 rule 2, the derivative of the continuous position). Each sample
  takes a quarter of it: the samples sit a quarter pixel apart on each axis, so four quarter-pixel
  boxes sum to the one-pixel box. The pixel's own footprint sets the hand-over level. Nothing
  past the strip's 400 × 34 is sampled: its edges, and the window's two ends (w = −0.5 and
  157.5), are the coverage of the footprint inside them (`picture_cover`), a hard edge
  anti-aliased over one output pixel, the JPLOGO edge of the 2026-11-19 border policy (TECHNO spec §4.6). The strip is not fogged and not lit: it shows its palette colours, as the
  original's blit does.
- **Compositing.** A segment that crosses the strip with coverage c returns
  `c·S + (1 − c)·C_rest`, where S is the strip colour (display units) and `C_rest` the segment's
  result without the box. Reflections carry it like any colour: a sphere adds its own shading on
  top, the water reflects it at 0.6 with its ripples (ruling candidate RS4).
- **Moving water** (ruling candidate RS5): `φ(t) = 0.2·t_s` (t_s in seconds), so the rings travel
  outward at one wavelength every 5 s (5 units/s). φ = 0 at tick 0. `RIPPLE_SPEED = 0.2`; 0 gives
  the original's still water.
- **The fades** act on the final display colour C (6-bit units, C·63) per channel, continuously:

  | time | displayed |
  |---|---|
  | t < 8 | black |
  | 8 ≤ t < 1987.5 | `(min(R, t − 8), min(G, (t − 9)/2), min(B, (t − 9)/2))`, each ≥ 0 |
  | 1987.5 ≤ t < 2052 | `(max(0, R − 2(t − 1987.5)), max(0, G − max(0, t − 1988)), max(0, B − max(0, t − 1988)))` |
  | t ≥ 2052 | black |

  At whole ticks this is classic's palette fade applied to colours instead of entries, without
  the 62 hold (ruling candidate RS8): the limits are 2k + 1 and k at the upload ticks, the
  subtractions 2i + 1 and i in the fade-out.
- Everything is formed in display units and decoded to linear (`srr_gpu::srgb`) once per sample,
  after the fade.

**Update (2026-11-26).** From 2026-11-20 a bundled `sword` replacement art (xBRZ 4x) was drawn
filtered in place of the strip; the reviewer asked for sharp square pixels, so that
art, its slot and `RayscrlPass::with_art` are gone. Smooth's strip is always the decoded 400 × 34
strip read as sharp pixels by `picture_pixels` (2026-11-19), in the direct view and in every
reflection.

**Update (2026-11-26, the squeeze).** Where a pixel covers more than one texel
on an axis, the hand-over above no longer goes to the mips at the larger axis's level. The
samples on the path are also fitted to a linear map (least squares over the rotated grid's
offsets), whose singular values are the footprint's extents along its major direction d (L) and
minor direction e (W), texels a pixel. While W < 1 each sample averages `STRIP_TAPS` = 3 sharp
boxes spread along d over its quarter of L, each box's footprint per axis the gradient length of
(L/12 along d, W/4 along e): the minor direction stays sharp. It blends to the mips as W goes
from 1 to 2 or a box's length from 1 to 2 texels (L from 12 to 24), and is the mips where fewer
than three samples share the path; the step from the single box of 2026-11-19 to all this is the old
hand-over (the larger per-axis footprint from 1 to 2). Pixels within a texel on both axes are
the single box's exactly. The filter is `effects/rayscrl/src/strip_filter.wgsl`, with no bindings, put
ahead of `rayscrl.wgsl`; `tests/strip_filter.rs` draws it on synthetic views.

### 4.8 Rendering

One WGSL module, `effects/rayscrl/src/rayscrl.wgsl`, assembled with `srr_gpu::with_wgsl`;
one full-screen pass per style, drawn single-sample into the target's resolved `view` (as
TECHNO's), recording and submitting its own encoder.

- **Uniforms**, written once a frame with `queue.write_buffer`: the reference-to-output
  transform; the style's time values (classic: T; smooth: t, N_s, φ, the fade limits and
  subtractions); the reference-grid origin and size (classic).
- **Classic resources**: `font` (`R8Uint`, 400 × 34); `grid_texel` (`R16Uint`, the grid:
  `0xFFFF` for none, else `m·8192 + band·158 + col`); `grid_bg` (`R8Uint`, the grid's background
  index); the faded palette, 256 linear `vec4<f32>` in a storage buffer, computed on the CPU per
  frame from §4.3. The grid textures are recreated only when the grid's extent changes. The
  shader computes `N_m`, `texel` and the key exactly as §4.2.
- **Smooth resources**: `font` (`R8Uint`) and the strip palette (256 `vec4<f32>`, decoded to
  linear on the CPU, alpha 1 for a non-zero index; the filter works on linear taps, and S is
  re-encoded to display units for compositing);
  the scene constants (camera basis, box O, eₐ, e_b and normal, the fit's 18 coefficients,
  spheres, light, materials) in a uniform block. In f32 the shader starts reflection and
  shadow rays 10⁻² off the surface and counts a hit beyond 10⁻⁴ (world units reach ~10³); the
  CPU model's f64 values are 10⁻³ and 10⁻⁶ (§4.4).
- **Cost**: at 3840 × 2160 × 4 samples, about 33 M camera rays a frame, most ending after two or
  three segments (water, then sky or nothing), each segment a handful of intersection tests. This
  should be well within the RTX 3090 at 120 fps; the budget is 8 ms a 4K frame, checked by hand.
  Reflections are capped at 5. If the check misses, `SMOOTH_SAMPLES` drops from 4 to 2 (then 1)
  for outputs above 2560 × 1440, and the spec records the measurement.
  Measured 2026-11-02 (Task 4, release, RTX 3090 through Dozen, mean of 30 awaited frames):
  4 samples at 3840 × 2160 take 3.9–4.0 ms during the scroll (2.4 ms at the hold, tick 500),
  3.5–3.6 ms at 2160 × 3840; classic 0.5 ms. No fallback is needed. The shader traces each
  sample alone with scalar state: per-sample arrays (a lockstep trace or a per-level stack)
  ran at 14.7 ms on Dozen, local memory.

### 4.9 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks: the three-map interleave, one shift every 3 ticks | continuous scroll, N_s = (t − 656)/3 |
| picture | `BKG.CLX` inside the frame; the model dithered between its 190 entries outside (RS-M1) | the ray-traced scene everywhere, 4 samples a pixel |
| strip | the lists inside, nearest texels; the model with the fog shift outside | a textured plane, sharp pixels (`picture_pixels`) |
| reflections | the spheres', as listed (shifted up to ≈ 10 columns by fog) | physical: spheres and water, with ripples |
| water | still | rings moving outward, 5 units/s |
| fades | the palette's, with the 62 hold and the jump at 1988 | continuous, per channel, no 62 hold |
| end | 2052 holds (black) | 2052 holds (black) |

### 4.10 Out of scope

- The release's patched `MIEKKA.SCI` (fidelity doc §6).
- The `pal[768]` alias (it touches `font[0]` only through entry 0's black, so nothing shows).
- The block-3 start (the gate's 22-tick wait at 86:58), and continuing MINVBALL's music; there is
  no demo timeline yet. (Since 2026-11-29 there is: the whole demo plays RAYSCRL's own run where
  stretch 2's continuing song matches RAYSCRL's: demo-sequence spec §2.)
- Shadows of the strip, soft shadows, HDR, bloom and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/rayscrl`):
  - the assets: hashes and sizes (§2); the lists' counts, disjointness, largest column (24) and
    offset (63,999); the palette's examples, the seven blue-63 entries, and the picture's and
    the strip's index sets; the strip's empty columns 360..399;
  - classic's index frame: SHA-256 at the ticks of §4.2's table, plus 0 and 2052 cases;
  - classic's palette at 0, 8, 9, 37, 133, 500, 1987, 1988, 2000, 2052 and 2100 (§4.3);
  - the model against the lists (§4.5): the path counts (±10 for each, as the epsilons may
    classify a few edge pixels differently), the fit (re-fitted from the lists and equal to the
    stored coefficients within 10⁻⁹), direct reds exact at ≥ 17,320 and rows exact at ≥ 17,150,
    near-sphere reds with k exact at ≥ 3,000 and all within ±1, far-sphere reds within −2..0 at
    ≥ 295; the four example pixels;
  - the model against the picture (§4.4), against frame 500's colours (the hold palette):
    mean ≤ 4.5/255, and ≥ 60,700 pixels whose mean |Δ| over R, G, B is below 16/255; quantised
    on P, ≥ 31,000 indices equal to `BKG.CLX`'s and mean `|P[q] − P[bkg]|` ≤ 2.0 6-bit units;
  - smooth's strip coordinates against classic at T = 1001 and 1499 (§4.7's counts, ≥ 16,700
    and ≥ 17,150, all within one);
  - the classic grid outside the frame: built for the 16:9 and 9:16 extents, and at the 4:1 and 1:4
    clamp limits in under 0.25 s in release; at the frame's edge cells it agrees with the inside where the model does (sanity:
    a strip cell continues across the left and top edges at tick 1500);
  - smooth's fades at 8, 9, 37, 133, 135, 1987.5, 1988, 2000, 2052; `Timeline::at` at the §3
    boundaries.
- **Music** (`srr-music`): the §3.2 anchors and `musplus` facts; the ring is full after `new`.
- **Golden images:** ticks 20, 500, 1000, 1500 and 2010 at 320×180 and 180×320, in both styles:
  20 PNGs. Smooth's 1500 is taken at 1500.5 (named `1500.5`), between whole ticks.
  - Golden-free assertions:
    - black at 0, 6, 8, 2052 and 2100, both styles and shapes;
    - classic at 1600×1200 (5 × 6 output pixels per original pixel), at ticks 1000 and 1500:
      every cell's centre equals the CPU classic colour within 1/255;
    - smooth against the CPU model: at 320×240 (4:3), tick 500 (no strip, φ at 500), at least
      90 % of pixels within 8/255 of the model's colour at the pixel centre, and the mean within
      3/255 (the GPU takes 4 samples and works in f32; this is a requirement, set before
      measurement).
  - Every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
  - No black band (ruling RS-M3): at tick 500, 360×640 (9:16) and 160×640 (1:4), both styles,
    no run of output rows longer than 2 % of the height has every pixel below 4/255. (The
    fades are black by design and are not tested.)
- **Export:** the registry entry exports like any other; no new export test.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop; a 4K 120 fps export's
  frame time.

## 6. Ruling candidates

Each is a choice this spec makes; the cost if wrong is stated.

- **RS1 — music alignment.** The `--part` run's (order 86, 268 polls), no `skip`. The fidelity
  doc pins it to the reference; block 3 is the same music shifted 21–22 ticks by the gate. Cost
  if wrong: none audible (sub-tick row phase).
- **RS2 — smooth ray-traces the scene** from `KK.POV` and `R1.POV` instead of upscaling
  `BKG.CLX` and the lists, and recomposes by widening the camera. Cost if wrong: the pool's
  rings and highlights differ in detail from the 1993 picture (mean 3.9/255 at 320×200).
- **RS3 — physical reflections in smooth.** The strip's reflections use the same texel mapping
  as the direct view; the original's fog-shift (up to about 10 columns) is dropped. Cost if wrong:
  the reflected flame and sword sit a few columns ahead of the original's.
- **RS4 — the water reflects the strip in smooth** (reflection 0.6, rippled), which the original's
  row mask left out. (There is no switch: the shader composites the strip on every ray
  segment, the water's reflections included.) Cost if wrong: an extra, rippled flame and
  sword in the pool.
- **RS5 — moving ripples in smooth**, outward at 5 units/s (`RIPPLE_SPEED = 0.2` wavelengths per
  second; 0 = the original's still water). `SCRIPT` calls the part "vesisinus", water sine.
  Cost if wrong: the still hold and the scroll show moving water.
- **RS6 — classic outside the frame** continues with the model on the reference grid (background
  dithered between two of the picture's entries in its checker, ruling RS-M1; strip with the
  fog-shift and map 0's timing). Cost if wrong: a faint seam (≈ 1.75 6-bit units, and the
  picture's own darker column 0) and a strip whose three-map moiré stops at the frame edge.
  RS-M1's cost if wrong: the extension is slightly busier than a flat quantisation. The sides
  blend from the picture's edge tone over 6 columns (§4.6); cost if wrong: the first outside
  columns are a little darker than the model.
- **RS-M3 — tall shapes anchor at the top visible row** (replaces RS-M2, which accepted the
  black fog above the horizon as content). The view's top is `max(100 − rows/2, −66)`, with −66
  derived from the model as the highest row still visibly non-black (§4.1). Wide shapes are
  unchanged and the original stays wholly visible. Cost if wrong: in tall shapes the original's
  view is no longer centred; it sits in the upper part with more near water below.
- **RS7 — smooth's strip filter**: premultiplied Catmull-Rom with a crisp antialiased edge, so the
  near sword's big blocks become smooth shapes; unfogged and unlit, as the original's blit. Cost
  if wrong: the blocky pixel-art character near the camera is lost (classic keeps it).
  *Superseded on 2026-11-19* ("Sword has bicubic filtering still. That at least should be
  removed."): smooth's strip is sharp pixels (§4.7), unfogged and unlit as before.
- **RS8 — smooth's continuous fades and scroll** drop the 62 hold, the fade-out's first-tick
  jump and the `scp < 390` stop (invisible: the strip's last 40 columns are empty). Cost if wrong:
  none visible beyond one 6-bit step of the seven blue-63 and two green-63 entries during the
  hold.
