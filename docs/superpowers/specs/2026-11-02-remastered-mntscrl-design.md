# Second Reality Remastered: MNTSCRL

Date: 2026-11-02. Status: implemented. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface, §3 time, music and output, §5 testing, §6 rules). Nothing here changes the
foundation. The only change outside the new effect is a new constant, `srr_music::MNTSCRL_START`,
and five original files copied into `assets/FOREST/`.

## 1. Intent

MNTSCRL ("Vuori-Scrolli", the mountain scroller) is the view up through a tree. Dark oak leaves
fill the right of the screen, a cloudy night-blue sky sits behind them, and a band of pale lilac
lettering sweeps across the sky on a wavy, receding surface, passing behind the leaves.

- **The leaves** fade in alone, over a black sky.
- **The sky and the lettering** then fade in together while the text starts to scroll: it enters
  far away at the upper right, behind the leaves, and runs toward the viewer at the lower left.
- **The fade-out** to black starts on a music cue.

The original's lettering is a forward texture map baked offline: for each texel of a 237×31
window of the 640-column strip `O2.SCI`, three lists (`POS1-3.DAT`) name the screen pixels it
covers. The blit adds the biased texel value to the background index, and the palette's
128..159 ramp turns "sky brightness + letter brightness" into a translucent lilac. The port's
wiki page (`wiki/MNTSCRL.md`) explains the trick in full.

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- a resemblance to the original, with creative liberties allowed;
- the effect is a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run being remastered is the port's `--part mntscrl` run**: MUSIC1 restarted at order 42
  with the port's 11-poll head start. It is also exactly the port's `--block 3` run (`SECOND 3`
  starts the demo here), which the port matches to the reference's `second3` trace. No
  `Start::skip` (§3.1, ruling MS1). Every tick below is the port's dump index.
- **Classic is the original's picture, computed in closed form.** The index at any pixel and
  tick is a closed form of the three lists, the strip and the tick (§4.3). It was checked
  against the port's dumps: 0 differing indices and 0 differing RGB pixels at 27 ticks from 0 to
  2043. Classic draws it on the 320×200 grid, nearest, with the port's integer palette steps.
- **Smooth renders the curved surface at full resolution.** The lists are a sampled inverse map
  from screen pixels to texel cells. The remaster fits a smooth forward map from the surface's
  (u, v) to the screen, a bicubic B-spline (§4.4), and draws it as a mesh. The letters are then
  sampled from the strip at any resolution, scroll continuously, and continue past the
  original's frame edges in 16:9 and 9:16 (ruling MS2).
- **The picture is the original artwork** (`HILLBACK.CLX`), Catmull-Rom filtered in smooth and
  nearest in classic (smooth now draws the bundled upscaled art, filtered, and without it sharp
  pixels: §4.6). Outside the 4:3 frame both styles continue it as a blurred, darkened
  mirror image (rulings MS3, MS-M3); only smooth's lettering continues over it.

### Success criteria

1. `remastered --part mntscrl` plays MNTSCRL with its music, live, at any refresh rate,
   landscape or portrait. `--style classic` and `--style smooth` both work.
2. `--part mntscrl --export out.mp4 --size 3840x2160 --fps 120` writes the whole part
   deterministically, and so does `--size 2160x3840`. The part is 2,044 ticks (29.16 s).
3. Every event in §3 lands on its tick. In `classic` the CPU index frame equals the port's `.idx`
   dump byte for byte (SHA-256) at the ticks of §5, and the GPU's classic colour at 4:3 equals
   the CPU's at every cell.
4. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/mntscrl.rs`: `Phase`, `setup`,
  `fade_in_tick`, `finish_fade`, `pre_roll_tick`, `main_tick`, `scr`, `ramp`, `black_bands`,
  `apply_bias`, `pos_list`, and the constants (`FONT_OFFSET = 104`, `SCP_START = 133`,
  `SCP_MAX = 640`, `RELEASE_WAIT_TICKS = 71`, `CUE = -11`, `MUSIC_PRE_ROLL = 11`);
- `SecondRealityRust/wiki/MNTSCRL.md` and `docs/fidelity/mntscrl.md` (timeline, A17's 71-tick
  wait, D24's `scp` bound 640, the 62 shortfall of `bugs.md` §15.3);
- `shell/music.rs`: block 3's `restartmus` row (MUSIC1, order 42) and `music_for_part`;
- the original source: `upstream/SecondReality/FOREST/READ2.PAS`, `ROUTINES.ASM`, and
  `READMSK2.PAS` (how the lists were made: a pixel enters list n where the rendered column
  index changes between mask n and mask n + 1; `GREEN.CLX` holds the row field);
- the assets, copied from the port's `assets/FOREST/`:

| file | bytes | SHA-256 | what |
|---|---|---|---|
| `HILLBACK.CLX` | 64,778 | `505186e04211e0588beb187fa03f8a34a1e339c5dba5e186e49aa16415cf3ac4` | RIX3 320×200; 6-bit palette at 10, picture at 778 |
| `O2.SCI` | 21,258 | `81693b533a77bca4ededc840042486693920b108e1d032d46cab6f81df40386e` | RIX3 640×32; values 0..7; rows 0..30 used |
| `POS1.DAT` | 25,088 | `1ccaefce6474102a4cb2c9b094946a5daf8cd88061af3bb8f53ef2775ea4b5d7` | 7,347 columns, 5,197 positions |
| `POS2.DAT` | 25,064 | `73f6a5db6cd580352ba96ea29045149be49500e986e831a369ddda48b8be4980` | 7,347 columns, 5,185 positions |
| `POS3.DAT` | 25,114 | `6ae248adaf228f35cb39644f699d6d0f25bcbe80d14a98fe41cbe945755f3b84` | 7,347 columns, 5,210 positions |

The hashes are the port's `assets/PROVENANCE.md` rows. Decoding uses `sr_assets::load_any`
(RIX3) and `sr_assets::poslist::PosList`, both at the pinned tag.

Facts about the data (measured 2026-11-02 with a Python decoder of the files):

- The three lists share no pixel: together they cover 15,592 distinct pixels, the sum of their
  sizes. The largest offset is 63,870. In each list about 5,500 of the 7,347 texels have a
  count of 0 (5,517 / 5,503 / 5,506), and the largest count is 17.
- `GREEN.CLX`'s non-zero pixels (15,594) contain every listed pixel, and at every listed pixel
  its value is the texel row + 1. So rows are fixed per pixel; only the column moves.
- The picture uses indices 1..126. The sky is indices 1..18 (39,380 pixels), the leaves 32..126
  (24,620 pixels). The brightest channel of any leaf colour is 24.
- Palette: entry 1 = (2, 2, 7), 18 = (34, 45, 62); entries 19..31 repeat 18; 42 = (6, 16, 6);
  128 = (0, 0, 0), 138 = (22, 17, 25), 151 = (57, 54, 63), 159 = (62, 62, 62); 160..255 repeat
  32..127.
- 646 listed pixels (212 / 231 / 203) lie on leaf indices: there the original adds the letter to
  a leaf colour.
- `O2.SCI`: 9,110 of the 19,840 used bytes (rows 0..30) are 0. Inked columns run from 2 to 639 in 15 runs;
  column 0 is blank in every row. Row 31 has ink but is never read.

## 3. Timeline and music

Tick T is the port's `--part mntscrl` frame index T. All rows were **measured on 2026-11-02**
from the port's release binary:

```
secondreality --part mntscrl --headless --no-audio --dump-dir … --dump-frames … --positions …
```

The measurements came from its per-tick CSV, its dumped `.idx`/`.rgb` frames, and a Python model
of the closed forms of §4.3 that reproduces all 27 dumped frames (ticks 0, 1, 30, 64, 65, 100,
135–139, 200, 262–265, 500, 681, 1000, 1281, 1600, 1881, 1978–1980, 2010, 2043) with 0 differing
indices and 0 differing RGB pixels.

| tick | event | how it is known |
|---|---|---|
| 0, 1 | black: the picture is in video memory under a black DAC; tick 1 uploads fade step 0 | measured |
| 2–64 | **leaves fade in**: non-band entries show `min(T − 1, target)`. Every leaf colour is at its target from 25. The sky (0..31) and the lettering ramp (128..159) are black | measured: 30 = 64 = 135 RGB |
| 65–135 | held: leaves only (the release's 71-tick wait, A17) | measured: identical `.idx` 0–135 |
| 136, 137, 138 | **the scroll starts**: `scr` blits list 0, 1, 2 in turn; 138 also makes the first shift. A list's pixels show the background until its first blit | measured |
| 137–261 | **sky and lettering fade in**: band entries show `min(s, target)`, s = `min((T − 137) div 2, 62)`. First visible at 139 (s 1). Final s 62 from 261 | measured: 139, 200, 261, 262 |
| 263 | the main loop: the same scroll, one list a tick | measured |
| ≈ 1,656 | `scp` reaches 640; from here the appended column is blank (column 640 is the next row's blank column 0) | port §7; no visible event |
| 1,979 | **the cue** (`musplus == −11`, published 45:53): the fade-out's first upload, every entry at its target (entry 151's blue now 63) | measured |
| 1,980–2,043 | fade-out: every entry `max(0, target − (T − 1979))`; 2,043 is black. The scroll keeps moving | measured: 1980, 2010, 2043 |
| 2,044 | the effect ends (`--block 3` starts LNS&ZOOM here) | measured: block-3 CSV |

The effect lasts **2,044 ticks** (29.16 s). After that, its last frame (black) holds.

### 3.1 What the demo plays

- **`SECOND 3`** starts the demo at MNTSCRL with MUSIC1 restarted at order 42. The port's
  `--block 3` run publishes the same (order, row) as `--part mntscrl` at every one of its 2,044
  MNTSCRL ticks. The port's `docs/fidelity/mntscrl.md` §6 ties that start to the reference's
  `second3` trace (42:10 at boot 500, tick 81).
- **The full demo** reaches MNTSCRL after PANICEND's cue wait, with GLENZ's MUSIC1 still playing.
  In the port's full demo (`--block 1`) MNTSCRL draws 16,633–18,668 (2,036 ticks); its music
  equals `--part`'s at k + 8 at 1,958 ticks and the cue fires at its tick 1,971. In `--block 2`
  it draws 9,222–11,258 (2,037 ticks): k + 7 at 1,998 of 2,037 ticks, cue at 1,972. With A53's
  seam (MNTSCRL's first frame 7 frames after the cue wait's exit in the original, 1 in the
  port), the original's music leads `--part` by about 13–14 ticks (derived, not measured).
- **Ruling MS1.** The remaster keeps the `--part` (`SECOND 3`) alignment, which is measured
  against the reference, and adds no `skip`. In either alignment the fade-out is tied to the
  music; what differs is only how long the scroll runs before it (by 7–14 ticks). PANICEND's
  draft ends at 42:1; a demo timeline that chains the two is out of scope.

### 3.2 Music Start

- `MNTSCRL_START = Start { song: "MUSIC1", order: 42, skip: 0, pre_roll: 11, tick_offset: <found> }`.
- The port's `Mntscrl::init` polls 11 times on a fresh start (`MUSIC_PRE_ROLL`, the polls the
  reference's player made between the music clock's start at 408 and tick 0 at boot 419), then
  once a tick.
- `tick_offset` is found the PLZPART way: search 0..=24 for the one value under which every
  anchor holds. Expect 12.
- The 11 polls are inside the player's 0.2 s ring (about 14 polls), so the pre-roll does not
  overflow; `Music::opening` handles it as for any part.

Anchors: effect tick, then the published (order, row). Each pair is the last tick of one row and
the first tick of the next.

| effect tick | published | | effect tick | published |
|---|---|---|---|---|
| 6 | (0, 0): nothing published yet | | 1978 | (45, 52) |
| 7 | (42, 1), first | | 1979 | (45, 53), first: the cue |
| 78 | (42, 9) | | 2043 | (45, 60) |
| 79 | (42, 10), first | | 2044 | (45, 61), first |
| 135 | (42, 16) | | | |
| 136 | (42, 17), first: the scroll starts | | | |

Also asserted: `musplus` is −11 at tick 1,979 and never −11 over ticks 263–1,978 (the main
loop's cue checks). Rows of order 42 take about 8.1 ticks; order 46 is skipped (45:63 at 2,060,
47:0 at 2,068).

The remaster reads no music at run time. These tests tie its fixed ticks to the player.

## 4. MNTSCRL remastered

### 4.1 Screen and recomposition

- **The reference frame** is the original 320×200 screen shown at 4:3: a row is 1.2 units tall
  and the frame is **320 × 240 units**. Everything uses `Framing::fit_inside(320.0, 240.0)`,
  centred on reference (160, row 100), as TECHNO.
  - 16:9 gains 53.3 units at each side (x from −53.3 to 373.3).
  - 9:16 gains space above and below: rows −137 to 337 (classic, and smooth before
    2026-11-20).
  - **Smooth in portrait** (2026-11-20, ruling MS-P1): the frame moves down by a share
    a of the extra height, `cy = 120 − eh/2 − a·(eh − 240)/2` (`pass::view_transform`), with
    the anchor `a = smoothstep` of the height-to-width ratio from 1 (1:1, a = 0) to 4/3
    (3:4, a = 1) (`pass::portrait_anchor`). From 3:4 on the frame stands on the bottom of the
    screen at full width (9:16: rows −274 to 200); 1:1, 4:3 and every landscape shape are
    unchanged; between 1:1 and 3:4 it is a continuous mix.
- **Inside the frame** both styles show the original's picture and lettering.
- **Outside the frame** (rulings MS2, MS3, MS-M3):
  - classic shows smooth's continuation of the picture (below, and §4.6), in the tick's
    integer palette, background only (ruling MS-M3: clamp-to-edge streaks covered about 40 % of
    a 9:16 frame). The lettering stays inside the frame, where the lists put it, and inside the
    frame classic is unchanged.
  - smooth continues the picture as a mirror image (reflect about each frame edge) that blurs
    and darkens with distance from the edge (§4.6), and the lettering's surface continues past
    the edge on the fitted map (§4.4). The near end of the band leaves through the frame's
    bottom-left. In a centred 9:16 it would continue down into the lower extension, where about
    40 % of the continuation is hidden by the mirrored leaves; in 16:9 only a sliver enters the
    left extension, and the band leaves through the bottom edge. Smooth's portrait (ruling MS-P1)
    has no lower extension: the band leaves through the screen's bottom edge as at 4:3, and
    above the frame the extension blends, by the anchor a, into the continued night sky of
    §4.6.

### 4.2 Coordinates

- A list pixel p has list k (0, 1, 2 for `POS1-3`), font column c (0..236) and row r (0..30),
  from its column index `j = r·237 + c` in the file.
- The surface coordinate of a texel cell: **u** across the strip's columns, **v** across its rows.
  List pixel p covers the cell `u ∈ [c + (2 − k)/3, c + (3 − k)/3)`, `v ∈ [r, r + 1)`: each list
  holds the band a third of a texel further along, and a pixel enters list k where its column
  changes between mask k and mask k + 1 (`READMSK2.PAS`). With u = c + (2 − k)/3 the field is
  smoothest: mean |Δu| between same-row neighbours is 0.320, against 0.574 for c + k/3.
- **Strip column.** Font column c after q shifts holds strip column `c − 104 + q`
  (`READ2.PAS:150`, `:86-88`). So the text moves toward smaller u, from the upper right toward
  the lower left.

### 4.3 Classic: the closed form

**The index.** For tick T (integer) and pixel p with background index `bg[p]`:

```
T < 136, or p in no list:   index = bg[p]
otherwise, n = T − 136:
  n < k:                     index = bg[p]                (list k not yet blitted)
  q = (n − k) div 3          (shifts done before list k's last blit)
  jj = c + q
  f = jj < 104 ? 0 : S(r, min(jj − 104, 640))
  index = (bg[p] + f) mod 256
S(r, col) = biased O2 value: 0 if the byte is 0, else byte + 128
S(r, 640) = S(r + 1, 0) for r < 30 (the next row's column 0, blank), and 0 for r = 30
```

- The shift is per row: `READ2.PAS:86`'s one-byte move of the packed font crosses row
  boundaries, but `:87` overwrites every seam byte, so each row shifts on its own.
- `min(jj − 104, 640)` is `scp`'s release bound (D24). Since column 0 is blank, every appended
  column after the cap is blank; the text runs out. At the cue (q = 614) the last inked column
  639 sits at font column 129.
- This reproduces the port's `.idx` at all 27 dumped ticks (§3). SHA-256 of the port's dumps:

| tick | `.idx` SHA-256 |
|---|---|
| 0–135 | `7be5af378a454a4d715e88bd5db721ef38e325c7060d618febaaaeb20a0ca5da` (the background) |
| 136 | `49e87921435ab14dfdfd3dd6221ecbca7da2f0bd4a739da58efb1c91c21e1c51` |
| 137 | `686bc3e6f2257ee070c1dc2ec4bc57a2fdf75b3054f9793ad31260965da263cc` |
| 138 | `275921346f1d0b185da860b7eab3ca0663e08d71b18d3ef2d14867d884f00db4` |
| 139 | `e483793575bbd1bae40add232e9dbf4464a081433878e55879a1bfcb66225168` |
| 262 | `9684f985220b4106508f3f40f9cc3db5995171d870f855e18cdd58a3e9a782fb` |
| 500 | `0568d35b835556231b5b07ffac9c4195d02036ed4d7c5fade31a2d1900e736a3` |
| 1000 | `e433961632550f26110d62b0a763c682f036ae3798319a4270126b01ccf0023e` |
| 1881 | `042a0550607a8d13b58ecf7dd39e41abae5ee2ed3253f96d42ef16170c4a54fd` |
| 1979 | `3b295d5f42c44c8d7c220cd8e8464fbd91b07cca2b171ef14de1cebad80b3838` |
| 2043 | `34df4bb7eca3b8ba7e8764f066d62cc7dace8818393e98144acf3987c5b91d99` |

**The palette** (6-bit, `pal` the file's, `band` = entries 0..31 and 128..159):

```
T ≤ 1:            every entry black
2 ≤ T ≤ 63:       band black; others min(T − 1, pal)
64 ≤ T ≤ 136:     band black; others pal
137 ≤ T ≤ 1978:   band min(s, pal), s = min((T − 137) div 2, 62); others pal
1979 ≤ T ≤ 2043:  every entry max(0, pal − (T − 1979))
```

Each `min`/`max` is per channel. Examples: entry 42 is (1, 1, 1) at 2, (6, 11, 6) at 12 and
(6, 16, 6) from 25; entry 151 is (1, 1, 1) at 139, (31, 31, 31) at 200, (57, 54, 62) at
261–1978, (57, 54, 63) at 1979, (56, 53, 62) at 1980 and (26, 23, 32) at 2010. The 62 cap is the
source's last-upload shortfall (`bugs.md` §15.3); entry 151's blue is the only band channel it
touches.

Classic draws `pal_T[index]` per reference cell, nearest, at integer T = ⌊τ⌋.

### 4.4 Smooth: the fitted surface

**The fit.** A forward map F(u, v) → (x, y) in reference pixels (x right, y down, rows not
units), a uniform bicubic B-spline:

- knot spacing 2 in u and 2 in v, over u ∈ [−60, 238] and v ∈ [0, 31]: 152 × 19 control points
  per coordinate (`n = ⌈range/2⌉ + 3`). Basis index `i = clamp(⌊(u + 60)/2⌋, 0, 148)` and
  `t = (u + 60)/2 − i`; the same for v with `j = clamp(⌊v/2⌋, 0, 15)`;
- one sample per list pixel: the pixel centre (x + 0.5, y + 0.5) at the cell centre
  (c + (2 − k)/3 + 1/6, r + 0.5); 15,592 samples;
- least squares with a second-difference penalty λ = 0.1 on the control points, along u and
  along v, for x and y alike. The penalty makes the map continue linearly where there is no
  data: behind the leaves and past the frame;
- solved once at construction. The normal matrix is banded (half-bandwidth 3·19 + 3 = 60 with
  index i·19 + j), so a banded Cholesky solve is milliseconds.

**How well it fits** (Python model, measured 2026-11-02): forward RMS 1.420 px (the floor is
the pixel-in-cell spread: a texel covers up to 17 pixels). Inverting F by Newton's method at each
list pixel's centre, starting at its cell centre, 85.98 % of the 15,592 pixels land in their own
cell and 98.49 % within half a column and one row of its centre. Finer fits score higher
(knots 2 × 2, λ 0.01, domain from u = −1: 88.81 % / 99.30 %) but collapse the unconstrained near
end into the frame's bottom edge, so they do not extend.

**Where it goes** (x in pixels, y in rows). F(0, 0) ≈ (−22, 171) and F(0, 31) ≈ (65, 266), so
in 9:16 the band's near part runs down into the lower extension. F(−30, 0) ≈ (−112.5, 310.0)
and F(−30, 31) ≈ (−131.8, 345.1); at all 63 points F(−30, v), v = 0, 0.5, …, 31, the map is
outside both the 16:9 view (x ∈ [−53.3, 373.3], y ∈ [0, 200]) and the 9:16 view
(x ∈ [0, 320], y ∈ [−137, 337]), and outside smooth's grounded 9:16 and 3:4 views (y ≤ 200,
ruling MS-P1).
The far end F(237, ·) is near (226–284, 22–27), behind the leaves.

**The mesh.** The effect draws u ∈ [−30, 237], v ∈ [0, 31] as a grid at a step of 0.5 (535 × 63
vertices), positions from F on the CPU at construction, in reference pixels; the vertex shader
applies the reference-to-output transform (y × 1.2 to units).

- Folds: of 37,548 grid samples (step 0.5) over the full fit domain, 3,937 have a negative
  Jacobian: 3,262 at u < −30 (not drawn) and 658 at u ∈ [119, 237] (529 of them over sky, on
  the wave crests; the rest behind the leaves). Depth is u (nearer is smaller u), so where the surface overlaps itself the nearer
  part wins.
- Far end: the letters fade out over u ∈ [224, 237] (weight `clamp((237 − u)/13, 0, 1)`), where
  a texel is about a pixel wide, instead of stopping at the window's last column.
- Near end: at u < 0, past the original window's first column, the strip continues (§4.5): text
  that has left the window keeps travelling off the screen.

### 4.5 Smooth: the letters

- τ is the continuous tick. For τ ≥ 136 the strip coordinate at surface point (u, v) is

  ```
  s = u + (τ − 136)/3 − 2/3 − 104
  ```

  A strip texel (col, row) covers [col, col + 1) × [row, row + 1); the strip is blank for
  s < 0 and s ≥ 640, and for v outside [0, 31). At integer T and a list pixel's cell centre,
  ⌊s⌋ is exactly classic's strip column `c − 104 + (n − k) div 3` (the 1/6 offset never crosses
  an integer). The scroll is 1/3 column a tick, 23.4 columns a second, continuous.
- Before 136 there are no letters. At 136–138 classic fills in list by list; smooth shows the
  whole band from 136, under the band's black ramp, so nothing pops: classic's step s is 0 until 139; smooth's
  level (τ − 137)/2 is above 0 from τ > 137 and reaches 1 at 139.
- **The letter value** f̃(s, v) is the strip's values 0..7, Catmull-Rom filtered (clamped at 0),
  with mipmaps at minification. The letter's edge is the level f̃ = 0.5, antialiased over one
  output pixel (`α = clamp((f̃ − 0.5)/w + 0.5, 0, 1)`, w the screen-space width of one f unit),
  so the letters stay crisp however close they come.
- **The letter colour** is the ramp at sky brightness plus letter brightness, as in the
  original: `R(b̃ + max(f̃, 1))`, where `R(x)` interpolates palette entries 128 + ⌊x⌋ and
  128 + ⌊x⌋ + 1 in 6-bit units and b̃ is the sky level under the pixel (§4.6). The letters keep
  the clouds' texture, translucent and lit from behind.
- **Over the leaves** the letters are hidden (ruling MS4): the picture's own leaves (index ≥ 32)
  occlude the surface everywhere, including at the 646 listed pixels where the original adds the
  letter to a leaf colour.

### 4.6 Smooth: the picture, the leaves and the extension

Three per-pixel quantities at a reference point:

- **B**: the picture's colour in the tick's palette, linear light; in smooth the leaves' blue
  fringe in the sky's fade instead (ruling MS-F1, §4.7);
- **L**: leaf coverage, 1 where the index is ≥ 32;
- **b̃**: the sky level: the index on sky pixels (1..18); on leaf pixels, the average of the
  surrounding sky levels, at construction (ruling MS-M1): each leaf pixel starts from its
  nearest sky pixel's level (a breadth-first fill over 4-neighbours), then Jacobi diffusion
  with the sky pixels fixed runs until the largest change in a step is below 1e-3 (2,977
  steps; capped at 20,000). Every leaf level is then within [1, 18]. (256 steps from 0, the
  first definition, left leaf levels from 0.226 and leaf edges up to 6.1 index steps too
  dark.) It is used only where a leaf edge partly covers a letter.

Inside the frame each is Catmull-Rom filtered from the 320×200 grid, with each tap's palette
colour decoded to linear before weighting (as TECHNO's troll). *Since 2026-11-13 smooth reads
them with `picture_pixels` instead (sharp pixels, handing over to this filter when minified:
sharp-pixels spec §4.8, ruling SP6); since 2026-11-20 B and L come from the art, filtered (the
update below), and b̃ stays sharp pixels.* Outside the frame (ruling MS3;
classic too, ruling MS-M3), with d the distance from the frame rectangle in reference units:

- the same three are sampled mirror-repeated (`AddressMode::MirrorRepeat`) from their mip chains
  at level `λ = log2(1 + d/8)`, blending the two nearest levels, so the mirror image goes out of
  focus. Each level is read with the same Catmull-Rom as inside (nine bilinear taps through the
  mirror sampler), not bilinearly, so at d = 0 the extension equals the inside exactly and the
  frame edge leaves no seam (Task 4);
- the result is darkened by `1 − 0.4·smoothstep(0, 96, d)` (B only).

Starting values for the two constants (8, and 0.4 over 96 units) are tuned by eye on the
goldens; the mirrored leaves read as nearer, out-of-focus foliage around the view, and the
mirrored sky as more cloud.

The final colour is

```
out = mix(B, R(b̃ + max(f̃, 1)), α · (1 − L) · far_weight · covered)
```

with `covered` 0 outside the mesh. The letters are drawn sharp in the extension too: they are
on the far surface, behind the blurred leaves.

**Update (2026-11-20, the reviewer's choice of upscaled art for the tree and the sky).** When
`assets/art/` holds `hillback-leaves` and `hillback-sky` (both bundled since then; recipes in
`assets/art/README.md`), smooth draws them in place of the decoded picture:
B is the leaves layer (premultiplied, filtered on its own texels) over the sky layer, each faded
in the shader as its palette group fades (`smooth::group_fade`: the leaves capped at τ − 1, the
sky at (τ − 137)/2, then the common fade-out), and L is the leaves' alpha. The fringe is
transparent in the leaves layer, so it shows the sky and the lettering behind it; ruling MS-F1's
fringe entries apply only without art. b̃, the surface, the lettering and the extension are
unchanged (the extension maps its blur level into the art's texels, `art_lod`). Without the two
files the decoded path above stands; one without the other is refused (`MntscrlPass::new`
panics). The art is filtered at its own level, not drawn as sharp art texels: drawn sharp, a 4×
file showed its own staircase on every diagonal at 4K. The fade is applied per sample after
filtering, not per texel before it as the palette path does; mid-fade a filtered texel near a
strong edge is capped after mixing, within 10/255 of the palette path at 1×
(`the_group_fade_is_the_palette` checks the fade itself for every index every 0.75 tick).

**Update (2026-11-20, ruling MS-P1): the night sky above a portrait frame.** In smooth with
anchor a > 0 (§4.1), above the frame (y < 0) the composite's B, L, b̃ are
`mix(extension, sky, a)`, where the sky at distance d (reference units) is

```
w   = 1 − smoothstep(0, 16, d)                       (the tree's short mirror)
B   = mix(E1, B_mirror(λ = log2(1 + d/4)), w) · (1 − 0.6·smoothstep(0, 200, d))
L   = L_mirror · w
b̃   = mix(1, b̃_mirror, w)
```

E1 is palette entry 1 (the flat sky of the picture's top rows, fading with the sky as the
palette does; it is the art's top-row colour too, (8, 8, 28)), and the mirror terms are the
picture read mirrored as in the extension. At d = 0 this is the picture's top row, so the join
has no seam (measured step 0 on both paths, `smooth_portrait_sky_continues_and_darkens`); the
top-right tree cut at row 0 goes out of focus over 16 units and fades into the sky; letters
leaving the frame upward are over sky. Below and beside the frame, and with a = 0, the
extension above stands. Classic is unchanged.

### 4.7 Palettes and colour

All colours are 6-bit display values. A 6-bit value is divided by 63 and decoded from sRGB to
linear with srr-gpu's shared snippet (PLZPART ruling R12): WGSL through
`srr_gpu::with_wgsl`, CPU checks through `srr_gpu::srgb::decode`. The port's dumps convert
6 to 8 bits by `round(v·255/63)`, which matters only when comparing with them.

Smooth's palette is classic's with continuous steps (ruling MS5):

```
τ < 1979:  band  min(Lb, pal), Lb = clamp((τ − 137)/2, 0, 63)
           other min(clamp(τ − 1, 0, 63), pal)
τ ≥ 1979:  every entry max(0, pal − (τ − 1979))
```

Smooth reaches the full ramp (no 62 shortfall) and is continuous at 1979. Interpolation is in
6-bit units, then decoded.

Smooth's picture is decoded through a *picture palette* (ruling MS-F1, `smooth::picture_palette`).
The fringe is every blue leaf pixel (index ≥ 32, blue above red and green) joined to the sky
through blue leaf pixels (8-neighbours): 975 of HILLBACK's 1,029 blue leaf pixels, the artist's
blends of a leaf's edge into the sky. Smooth's picture indices move each fringe pixel e to
e + 128 (160..235, unused by HILLBACK and outside the band); picture palette entry e + 128 is
entry e capped at the band's level Lb (no cap from 1979, where every entry fades alike). So a
fringe pixel is black while the sky is, rises with it, and is its own colour once the sky has
reached it (τ ≈ 173). Entries 0..127 are the palette above. Classic is unchanged.

### 4.8 Rendering

`effects/mntscrl/src/mntscrl.wgsl`. Static resources, built once:

- `HILLBACK`'s indices, `R8Uint` 320×200;
- classic's list map, `R32Uint` 320×200: `k << 16 | r << 8 | c`, or `u32::MAX` for no list;
- classic's strip, `R8Uint` 641×31: the biased bytes S(r, col), column 640 included;
- smooth's strip, `R16Float` 640×31 of raw values 0..7, with a CPU-built mip chain;
- smooth's sky level b̃, `R16Float` 320×200 with a CPU-built mip chain;
- the mesh's vertex buffer (position in reference pixels, u, v) and index buffer;
- a uniform block a frame: the reference-to-output transform, T or τ, the 256 palette entries
  (6-bit, as `vec4<f32>`), and the style.

Passes:

- **classic**: the picture and its mips (smooth's step 1, in classic's palette), then one
  full-screen pass into the target's `view`, single-sample: inside the frame the reference
  cell, the closed-form index of §4.3 and the palette; outside it the picture's continuation
  of §4.6 (same constants, same Catmull-Rom mip reads, ruling MS-M3).
- **smooth**:
  1. *picture*: a 320×200 `Rgba16Float` with a full mip chain: level 0 is the tick's picture-palette
     colour (linear, §4.7) and L, written by srr-picture's decode from smooth's picture indices; the levels below by
     a 2×2 box-filter chain of passes. Recreated never; rewritten each frame.
  2. *surface*: the mesh into an output-sized `Rgba32Float` (u, v, mip level, 1), cleared to
     zeros, with a `Depth32Float` depth `(u + 30)/267` (u ∈ [−30, 237] → [0, 1], compare `Less`). The fragment shader writes the strip mip level from
     its own derivatives of (s, v), which are valid inside a triangle. Both textures are
     recreated only when the output size changes.
  3. *composite*: full screen into `view`. It reads the surface target with `textureLoad`
     (`Rgba32Float` is not filterable): B, L, b̃ (§4.6), the surface's (u, v) → s → f̃, α and
     the colour.

At 4K the composite is 16 taps of two textures plus 16 taps of the strip a pixel; the mesh is
66,216 triangles. Well within the RTX 3090 at 120 fps.

### 4.9 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks | continuous |
| lettering | the three lists, exact, list by list | fitted surface, full resolution, continuous scroll |
| letter edges | the 320×200 pixels | the f̃ = 0.5 level, antialiased, crisp at any size |
| picture | nearest | the bundled art, filtered (without it, sharp pixels); the sky level b̃ sharp pixels |
| leaves over letters | as the lists say (646 letter-on-leaf pixels) | always on top |
| outside the frame | blurred, darkened mirror, no letters (MS-M3) | blurred, darkened mirror; letters continue; portrait: frame on the bottom, night sky above (MS-P1) |
| palette | integer steps, the 62 shortfall | continuous steps, full ramp |
| far end | window's last column | fades over u 224–237 |

### 4.10 Out of scope

- The full demo's alignment (GLENZ's music continued from PANICEND) and a demo timeline joining
  PANICEND to MNTSCRL.
- ESC during the wait (A62) and the dead `veke` bound: the player handles ESC.
- The original's 1-pixel holes: sky pixels inside the band that no list reaches stay plain in
  classic, as in the original; smooth's surface covers them.
- HDR, bloom and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/mntscrl`):
  - the assets: SHA-256 of the five files; each list has 7,347 columns, sizes 5,197 / 5,185 /
    5,210, pairwise disjoint, largest offset 63,870; the palette examples of §2; O2's column 0
    blank and inked columns 2..639;
  - classic's index frame against the SHA-256 of the port's `.idx` dumps at every tick of the
    §4.3 table, and the background at 0, 1, 64 and 135;
  - classic's palette at the examples of §4.3 (ticks 1, 2, 12, 25, 64, 136, 137, 139, 200, 261,
    262, 1978, 1979, 1980, 2010, 2043);
  - the fit: forward RMS ≤ 1.43 px; ≥ 85.9 % of list pixels in their own cell and ≥ 98.4 %
    within half a column and one row; F(−30, v) outside every output shape for all v; the
    smooth `s` agrees with classic's strip column at every list pixel's cell centre at ticks
    138, 500 and 1881;
  - smooth's palette: continuous at 1979, equal to classic's at 12, 200 and 2010 within one
    6-bit step;
  - b̃'s diffusion leaves every sky pixel's level unchanged, and every leaf level is within [1, 18];
  - `Timeline::at` at the §3 boundaries (0, 1, 2, 25, 64, 135, 136, 137, 139, 261, 262, 263,
    1978, 1979, 2043, 2044);
  - the depth rule: where two mesh triangles cover the same point, the smaller u wins (a CPU
    check of the depth mapping, and a GPU check at a fold over sky);
  - the far fade: weight 1 at u ≤ 224, 0 at u ≥ 237, linear between.
- **Music** (`srr-music`): the §3.2 anchors and the two `musplus` facts.
- **Golden images:** ticks 12, 200, 681, 1281, 1881 and 2010, at 320×180 and 180×320, in both
  styles: 24 PNGs. Smooth's 1281 golden is at 1281.5, between whole ticks.
  - Golden-free assertions:
    - black at 0, 1, 2043 and 2100 in both styles and both shapes;
    - classic at 1600×1200 (5 × 6 output pixels per original pixel), at ticks 500 and 1881:
      every cell's centre equals the CPU classic colour within 1/255;
    - smooth's surface pass at 320×240, tick 1000: at every covered target pixel, the (u, v)
      written is within 0.05 of `Surface::invert` at that pixel's centre, at ≥ 99 % of pixels.
      (The cell-hit rate of §4.4 holds only at the original's pixel centres: target-pixel
      centres give 68.65 % at 320×240 and 81.83 % at 1600×1200, so it is not a GPU test.)
  - Every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
- **Export:** the registry entry exports like any other; no new export test.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.

## 6. Rulings to confirm

- **MS1.** Music: the port's `--part` run (= `SECOND 3`), MUSIC1 at 42 with 11 pre-polls, no
  skip. Cost if wrong: in the full demo the fade-out comes 7–14 ticks earlier relative to the
  scroll start, and the music's first notes have no tails from order 41.
- **MS2.** Smooth draws the lettering on a fitted B-spline surface instead of the lists: 86 %
  of the original's pixels land in the same texel cell, 98.5 % within half a column and a row;
  the surface extends past the frame and the strip continues past the window's first column.
  Cost if wrong: the wave of the band differs from the original's by about a pixel at 320×200.
- **MS3.** Outside the 4:3 frame: classic extends `HILLBACK`'s edge pixels with no lettering
  (TC4; superseded by MS-M3); smooth shows a mirrored, blurred and darkened continuation, with the lettering's surface
  continuing over it. Cost if wrong: mirror symmetry visible near the frame edges in 9:16, and about 40 % of the band's 9:16
  continuation hidden by the mirrored leaves.
- **MS-M3.** Classic's outside is smooth's mirrored, blurred and darkened continuation of the
  picture (§4.6, same constants and Catmull-Rom mip reads) in classic's palette, with no
  lettering, instead of TC4's clamp to edge, whose streaks covered about 40 % of a 9:16 frame.
  Inside the frame classic is byte-identical. Cost if wrong: classic's margins are less literal,
  and it differs from the TC4/LZ9 clamp precedent (a consistency question for maintenance).
- **MS-P1.** (2026-11-20.) Smooth in portrait stands the 4:3 frame on the bottom of the screen
  and continues the night sky above it (§4.1, §4.6), fully from 3:4 on, mixed between 1:1 and
  3:4, unchanged up to 1:1. The reviewer's note on 9:16 was "Kind of odd at 9:16. Not sure what
  would be better.": the centred frame was 42 % of the height between two blurred mirror images,
  an upside-down second horizon above and an upside-down forest below with a seam where crisp
  leaves met their own mirror, and the crisp letters running on over the soft mirror world. Of
  two proposals the reviewer chose this one over filling the height with the picture cropped at
  the sides (58 % of the picture off screen, pixels 2.4 times larger, a pan the original does
  not have). Rebuilding the scene in 3D was not proposed: the picture has no depth data, so it
  would be new artwork. Cost if wrong: 58 % of a 9:16 screen is near-empty dark sky.
- **MS4.** Smooth's leaves always hide the letters (the picture's own leaf mask); the 646
  letter-on-leaf pixels of the original are not reproduced. Classic keeps them.
- **MS-F1.** (2026-11-19, the reviewer's note "Before the background fades in, the tree image
  has blue fringes.") Smooth fades the leaves' blue fringe with the sky, not with the
  leaves (§4.7): before τ 137 the original shows these sky-blended edge pixels as blue rims on
  a black sky. Cost if wrong: before the sky, smooth's leaf edges lose a ring of dark blue
  pixels the original shows; the 54 blue pixels inside the leaves keep the leaves' fade.
- **MS5.** Smooth's palette steps are continuous and reach the full ramp (no 62 shortfall);
  smooth's letters are present from 136 under the black ramp instead of filling in list by list;
  the far end fades over u 224–237; letter edges are a crisp antialiased level. Cost if wrong:
  look differences only.
