# Second Reality Remastered: GLENZ

Date: 2026-11-02. Status: implemented (merged 2026-11-02); the opening over BEGLOGO's picture
added 2026-12-02 (ruling G4). Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface, §3 time, music and output, §5 testing, §6 rules). Nothing here changes the
foundation; GLENZ is the second effect in the player.

## 1. Intent

GLENZ is the "glenz vector" part: a glassy faceted solid drops onto a checkered plate, bounces and
wobbles like jelly, spins; the plate goes away, and a second, red glass solid grows around the
first. Every face is see-through: you see the back faces and the other solid through the front
ones.

The binding decisions of the foundation apply unchanged: 4K, ≥ 120 fps, 16:9 and 9:16 recomposed
natively (no bars, no crop), continuous time, the music unchanged (48 kHz enhanced), the look
chosen per effect with `--style smooth|classic`, a resemblance with creative liberties allowed,
and the effect a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run being remastered is the port's `--part glenz` run**: MUSIC1 from order 0, a fresh
  player. Its timing is measured from the port (§3); what is on screen before the plate is the
  demo's, BEGLOGO's inherited picture (next point). In the full demo, block 1
  restarts MUSIC1 while MUSIC0's channel volumes linger, which shortens order 0 to 4 rows and opens
  the music gate 239 ticks earlier; that variant is out of scope. (Since 2026-11-29 the player
  runs the whole demo, and it keeps GLENZ as this `--part` run there too: ruling DS4.)
- **BEGLOGO's title picture under the opening** (2026-12-02, ruling G4, at the owner's note that
  the title went black too soon). In the demo GLENZ keeps BEGLOGO's finished picture on screen
  while it waits for its music, and the wipe closes over that picture while its palette greys. The
  remaster does this in every run (the whole demo, `--start`, the menu and `--part glenz` alone),
  in both styles and every shape: ticks 0–708 show BEGLOGO's last frame, the same pixels, and
  ticks 709–755 the wipe over it (§4.2). The picture is drawn by BEGLOGO's own pass
  (`logos::TitlePicture`), so it follows whatever BEGLOGO draws, replacement art included. (The
  port's stand-alone `--part glenz` run has nothing to inherit and shows black, then a field
  fading from black to grey; that was this design until G4.)
- **Classic is the faithful look; smooth is the remaster.** Both share one model, the original's
  palette-index arithmetic (§4.5), so the translucency looks the same in both. Classic evaluates
  it with the original's 6-bit integer maths, its palette quirks and one sample a pixel; smooth
  evaluates it in floating point, with 4 samples a pixel and continuous fades.
- **One creative liberty in smooth's final fade** (ruling G2): the original fades only the low
  palette, so the first solid's glass groups stay at full brightness while everything else goes
  black (F 2071–2119). In 4:3 and 16:9 that solid is mostly above the frame by then; in 9:16 it
  would hang unfaded above the 4:3 frame. `smooth` fades the groups with everything else;
  `classic` keeps the original's unfaded groups, so in 9:16 classic shows the first solid
  unfaded above the 4:3 frame during F 2071–2119.

### Success criteria

1. `remastered --part glenz` plays GLENZ with its music, live, at any refresh rate, landscape or
   portrait; `--style classic` and `--style smooth` both work.
2. `--part glenz --export out.mp4 --size 3840x2160 --fps 120` and `--size 2160x3840` write the
   whole part (3,313 ticks, 47.27 s) deterministically.
3. The wipe, the plate's first bounce, the solid's entry, its three landings, the plate's fade,
   the red solid's arrival, the final fade and the end land on the ticks of §3, which are the
   port's.
4. The gate passes (tests, clippy `-D warnings` in debug and release, goldens).

## 2. Reference

The port is the reference for the maths, timing and data, and wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/glenz/` — `mod.rs` (`MainState::step`, the
  phases, the palette phases), `math.rs` (`matrix_yxz`, `rotate`, `project`, `clip_y`),
  `poly.rs` (`EPOLYS`, `EPOLYSB`, `cross`, `ColourState::face`), `intro.rs` (`Zoomer`, `Bounce`),
  `span.rs` (the XOR compositor);
- `SecondRealityRust/wiki/GLENZ.md` and `docs/fidelity/glenz.md`;
- the original `upstream/SecondReality/GLENZ/MAIN.C`, `ZOOMER.C`, `VEC.ASM`, `NEW.ASM`;
- the asset `assets/GLENZ/FC.UH` (64,784 bytes: a 16-byte `Uh1` header, a 768-byte 6-bit palette
  at offset 16, then 320×200 index pixels at offset 784).

## 3. Timeline

Ticks are counted from the part's start, which is the port's `--part glenz` frame index (its dump
numbering, 0-based). One main-loop frame `F` is displayed at tick `1159 + F`. Every row below was
**measured from the port** (`secondreality --part glenz --headless --no-audio --frames 4000
--positions …`, 2026-11-02), from its per-tick positions CSV and its dumped frames, or derived from
a measured anchor and the source's frame counter (marked *derived*).

| tick | main frame F | event | how it is known |
|---|---|---|---|
| 0–708 | | music wait: BEGLOGO's title picture, held (G4). MUSIC1 plays from order 0 | measured: frames 0–708 identical (black in the stand-alone run) |
| 709 | | `musplus` reaches −19 (published 2:45 first at 709); wipe body 1: rows 0 and 399 go black, the fade step is 0 | measured: CSV (in the stand-alone run body 3, 711, is the first visible frame) |
| 709–755 | | wipe bodies 1–47 (body n at 708 + n); the 47th caps `zy` at 260 | measured: 47 bodies end on 755 |
| 756 | | mode 13h; bounce body 1: only the plate's 8-row front edge, at rows 130–137 | measured: frame 756 has 2,560 lit pixels |
| 756–932 | | bounce bodies 1–177 (body n at 755 + n) | derived from 756 and the 177-body recurrence |
| 933–1159 | | the plate rests at rows 153–199 (`y1 = 153`, `y2 = 200`); the `getmframe` waits pass invisibly | measured: frames 920–1202 identical |
| 1160 | 1 | main frame 1 (the solid is still above the screen) | derived from 1203 |
| 1203 | 44 | the first solid's first pixels at the top of the screen | measured (port test: 8 px, x 172–179, row 0) |
| 1309, 1567, 1829 | 150, 408, 670 | the solid's three landings (`yposa` turns negative); jelly squash | derived from the replay |
| 1861 | 702 | the plate's fade first shows (`pal` after frame 701, ×63/64) | measured: plate pixel 53→49 at 1861 |
| 1924 | 765 | low palette black (`pal` after 764); the plate erase starts at row 150 | derived |
| 1948 | 789 | the erase reaches rows 198–199 | measured: row 199 clears at 1948 |
| 1950 | 791 | the rebuilt red low palette shows (`pal = backpal` at frame 790) | derived |
| 1962 | 803 | the red solid appears (`bscale` 6 > 4); grows 2 a frame to 180 at F 890 (tick 2049) | derived; port test `second_on = 803` |
| 2017 | 858 | `lightshift` 10: shades ×¾, blue faces' R base 10 | derived; port test |
| 2060 | 901 | both solids start drifting on `sin1024` paths (guard `frame > 900`) | derived |
| 2960 | 1801 | the solids rise (`oyp −= b²/2`) and the red one recedes | derived |
| 3169 | 2010 | all scales shrink by 1 a frame | derived |
| 3230 | 2071 | the final fade first shows (`pal` after 2070) | derived |
| 3279 | 2120 | the first solid is gone (`xscale` 4) | derived; port test `first_off = 2120` |
| 3292 | 2133 | the screen is black (`pal` after 2132 is ×1/64 = 0) | measured: frame 3292 all black |
| 3312 | 2153 | last frame: the published position first reads 13:49, `musplus = −15`, and `−16 < musplus < 0` ends the part (`MAIN.C:411`) | measured: CSV 13:49 first at 3312; in a block-2 run the same 13:49 tick hands over to TUNNELI |

The effect's duration is **3,313 ticks** (47.27 s). After it, the last frame (black) holds.

### Music Start

- `GLENZ_START = Start { song: "MUSIC1", order: 0, pre_roll: 0, tick_offset: <measured> }`.
- `order 0` is the port's `music_for_part("glenz")`. `pre_roll` is 0: unlike PLZPART, the port's
  GLENZ has no part pre-roll, and a `--part` run starts its music with frame 0 (`MusicStart::for_part`
  with no anchor).
- `tick_offset` is pinned the PLZPART way: search 0..=20 for the value under which every anchor
  below holds. The anchors are transitions, the first tick of a new published row, so they pin it
  uniquely. Expect 1 (the engine polls once before tick 0's frame).

| effect tick | published (order, row) | `musplus` |
|---|---|---|
| 13 | (0, 0) | |
| 14 | (0, 1) — first | |
| 17 | (0, 1) | |
| 18 | (0, 2) — first | |
| 267 | (0, 63) | |
| 268 | (1, 0) — first | |
| 708 | (2, 44) | −20 |
| 709 | (2, 45) — first | −19 (the gate) |
| 3311 | (13, 48) | −16 |
| 3312 | (13, 49) — first | −15 (the exit) |

Measured from the port's positions CSV. Also asserted: over effect ticks 1159–3311, `musplus` is
never in (−16, 0), so 3312 is the first exit cue the main loop can see.

The wipe's `getmframe` waits (zframe 300 and 333 after `setmframe(0)` at 709) are subsumed by the
measured main-loop origin (1159); the remaster reads no `zframe`.

## 4. GLENZ remastered

### 4.1 Screen and recomposition

- **The reference frame.** Mode 13h is 320×200 shown at 4:3, so a row is 1.2 pixel-widths tall.
  The reference frame is **320 × 240 square units**; reference pixel (x, row) sits at
  (x, 1.2·row). The wipe's 320×400 screen is the same 4:3 frame with rows 0.6 units tall.
- **Every phase uses `Framing::fit_inside(320.0, 240.0)`, centred.** 16:9 gains space at the
  sides, 9:16 above and below; nothing of the original frame is cut.
  - The plate is a finite object: in 16:9 its front corners sit at the 4:3 frame's sides, with
    black beyond, as a real plate would show.
  - In 9:16 the output spans reference rows −137 to 337 (in 200-line rows). The plate's front
    edge (rows 200–207, off-screen in the original) and the 8 black rows under it become visible
    below the frame until the erase (ruling G1: once the erase reaches the band's bottom, at
    F 789, it removes everything below the band to the output's bottom edge, so no strip of the
    edge survives into the red half).
  - The red solid at `bscale` 180 spans rows −50 to 243 (F 1239: −49.4; F 1983: 242.7). 16:9
    keeps the original's cut at rows 0 and 200 (it is the original's frame); 9:16 shows it whole.
  - The first solid enters from row −182 (F 1–30). 9:16 shows its last part of the fall (from
    row −137); 16:9 and 4:3 show it from row 0, as the original does.
- **The wipe's bands are anchored to the output's edges.** With `s = zy/260` and `s₂ = zy2/125`
  (§4.2), the top band covers everything above `lerp(out_top, row 261, s)` and the bottom band
  everything below `lerp(out_bottom, row 274, s₂)`, in 400-line rows. In a 4:3 output this is the
  original within one row; in other shapes the bands start at the output's own edges and close on
  the same strip, rows 261–273, where the plate's edge then appears (rows 130–137 of 200).
  `classic` takes `s = (zy + 1)/261` and `s₂ = (zy2 + 1)/126` instead, in a form exact in floating
  point, so that in a 4:3 output its bands are the original's rows exactly (G4).

### 4.2 The wipe (ticks 709–755)

- Body n (1–47) at tick 708 + n: `zya += 1; zy += zya/4; zy = min(zy, 260)`, from 0;
  `zy2 = 125·zy/260` (integers, `ZOOMER.C:41-58`). The top band covers rows 0..=zy, the bottom
  band rows 399−zy2..=399, both black (index 255).
- Everything else is the screen GLENZ inherited: BEGLOGO's title picture (ticks 0–708 show it
  unchanged). Its palette fades toward grey 30: `pal2[a] = (pal1[a]·(32 − c) + 30·c) >> 5` for
  entries 0–127, with `c = min(n − 1, 32)` (`ZOOMER.C:59-65`); entries 128–255 keep their colour.
  The title picture uses entries 1–79 only (its background is 1), so every pixel of it fades, and
  at body 47 it is flat grey 30 between the bands. The title's replacement art (shipped since
  2026-12-02, LOGOS ruling LG-A1), which has no palette, fades whole by the same affine map of
  its display values, `mix(30/63, v, 1 − c/32)`.
- `classic`: whole bodies, integer `zy`, `zy2` and `pal2` (the port's `Zoomer` over BEGLOGO's
  screen and DAC), rows on the 400-line grid, band edges as §4.1.
- `smooth`: `zy` interpolated linearly between bodies (n = tick − 708, fractional),
  `zy2 = 125·zy/260` and the step `c = clamp(n − 1, 0, 32)` without truncation; the faded palette
  `(v·(32 − c) + 30·c)/32` is real and goes on the art's display values (`fade::art_fade`;
  without art, smooth BEGLOGO's pixels are decoded through it again for each new `c`, as BEGLOGO
  does for each step of its own fade); band edges continuous and anti-aliased by 4 samples.
- The picture is BEGLOGO's own pass (`logos::TitlePicture`, BEGLOGO's `LogoPass` at its last
  tick under the grey step), drawn first; the composite then draws only the bands, black where a
  sample is in a band, blended premultiplied over the picture. It is built the first time a frame
  before tick 756 is drawn (release, RTX 3090 through Dozen: about 100 ms in classic, 250 ms in
  smooth with the art's decode and mips, on the preloading worker in a run), and it costs
  0.4–0.5 ms a frame at 3840×2160 while held, 0.56 ms (classic) and 1.0–1.1 ms (smooth) in the
  wipe.
- Tick 756 clears everything (`ZOOMER.C:70-80`, mode set).

### 4.3 The plate and its bounce (ticks 756–1159)

**The bounce.** Body n (1–177) at tick 755 + n: `ya += 1; yy += ya; if yy > 768 { yy −= ya;
ya = −ya·2/3 (toward zero); if −4 < ya < 4 { stop } }`, from `yy = ya = 0` (`MAIN.C:320-351`).
Then `y = yy/16`, `y1 = 130 + y/2`, `y2 = 130 + 3y/2`, in 200-line rows. From body 177 on,
`yy = 767`, so `y1 = 153`, `y2 = 200`, held to the end of the plate.

What the band shows, in picture coordinates (x 0–320, picture row p):

- rows [y1, y2): picture rows 0–99 stretched over the band (`fcrow[c/256]`, `c += 25600/(y2−y1)`);
- rows [y2, y2+8): picture rows 100–107 at 1:1 (`fcrow2`): row 100 is the checks' last row,
  rows 101–107 the front edge; then 8 black rows;
- the 4 rows above y1 are black; nothing else is drawn. The resting picture (the port's
  `--part glenz` frames 933–1159) has no leftovers above row 153, so the remaster draws nothing
  above the band.

`classic` uses the integer recurrence and the original's integer row mapping on the 200-line
grid, with `yy` interpolated linearly between bodies before the integer `y`, `y1`, `y2` are taken;
`smooth` interpolates `yy` and uses continuous `y = yy/16`, `y1 = 130 + y/2`, `y2 = 130 + 1.5y`,
`p = 100·(row − y1)/(y2 − y1)`.

**The plate picture.**

- `classic` samples `FC.UH`'s index at (⌊x⌋, ⌊p⌋), the original pixels including their hand-drawn
  hatching. Indices: 0 outside the plate, 1–7 the checks, 12–14 the front edge.
- `smooth` draws it procedurally, as an analytic perspective checkerboard fitted to `FC.UH`:
  - the plate's top edge is picture row 1, its front edge row 100; its sides meet at the horizon
    row `p_h = −140` above x = 160 (row 1 spans x 66–254, row 100 spans 0–320);
  - 10 × 6 checks. At (x, p): `u = 5 + 5·(x − 160)/(160·(p − p_h)/240) − 0.14`;
    `v = 6·(1/141 − 1/(p − p_h)) / (1/141 − 1/240)`;
  - a light check where `⌊u⌋ + ⌊v⌋` is odd, else dark. This agrees with `FC.UH`'s light (5–7)
    and dark (1–3) classes on 91.3% of the pixels of picture rows 2–99 (89.9% over rows 1–100;
    the rest is the hatching);
  - representative indices: light 6, dark 2 for p in [1, 101); the front edge, p in [101, 108),
    12; else 0;
  - with 4 samples a pixel, check boundaries and plate edges are antialiased.
  The plate keeps an index, not a colour, because the solids' back faces OR bits into it (§4.5).

**Low palette during the plate.** `backpal` is `FC.UH`'s entries 0–15:
(0,0,0) (13,9,13) (16,11,16) (18,13,18) (20,15,20) (22,16,22) (24,18,24) (26,20,27) (24,18,27)
(22,16,25) (20,15,23) (18,14,21) (16,13,19) (14,11,17) (12,10,15) (11,9,13), in 6-bit units.

### 4.4 The main loop (ticks 1160–3312)

**State replay.** `MainState::step` (`MAIN.C:417-591`) is replayed on the CPU once, at
construction, for F = 1..=2200, in the port's 16-bit arithmetic (`i16`, `wrapping_mul`,
truncating division). The physics depend on one wrapping product, `−yposa·boingm`, which wraps
three times (F 667–669, the third landing); `oyp −= b²/2` never wraps. The replay keeps `i16`
maths throughout all the same. Each frame keeps `ypos`, `yposa`,
`jello`, `xscale`, `yscale`, `zscale`, `bscale`, `oxp…ozb`, `lightshift`, `pal`, `backpal`.
The effect then evaluates time `t` at `F(t) = ticks − 1159`, interpolating every geometric
quantity linearly between frames ⌊F⌋ and ⌊F⌋ + 1. Angles are closed forms: `rx = 32F`, `ry = 7F`,
`rz = 0` (tenths of a degree, so a turn is 3600).

Reference values from the replay (and the port's tests): landings at F 150, 408, 670;
`xscale = 115`, `zscale = 125`, `ypos = −2799`, `jello = −123` at F 800 (the 16-bit wrap at
the third landing makes it 115, not what unbounded `int`s give); the red solid on from 803;
`lightshift` 10 from 858; the first solid off from 2120 (`xscale` ≤ 4); the red one off from 2185.

**The solids.** Both are a cube with a low pyramid on each face: 14 vertices, 24 triangles
(`MAIN.C:60-74`, `135-149`, `176-240`).

- First: corners ±5000, apexes ±8500 (`ZZZ = 50`). Colour words `0x4002..=0x4030` step 2 in
  table order (`EPOLYS`); bit 1 of the word alternates blue and grey facets.
- Second: corners ±5940, apexes ±10395 (`QQQ = 99`). Words alternate `0x4004`, `0x4002`
  (`EPOLYSB`).

**Transform**, in floating point, keeping the source's axis layout (`math.rs`: `matrix_yxz`
places its second argument in the X slot; `rotate` takes y from words 12/14/16 and z from 6/8/10,
and the scale matrix swaps them back). With θ in tenths of a degree, `(sX, cX)` of the X slot
angle `a1`, `(sY, cY)` of `a0`, `(sZ, cZ)` of `a2`:

```
row_x     = (cY·cZ − sZ·sX·sY,   cZ·sX·sY + cY·sZ,   −cX·sY)
row_vert  = (−cX·sZ,             cX·cZ,              sX)
row_depth = (sX·cY·sZ + sY·cZ,   sY·sZ − cY·cZ·sX,   cX·cY)

X = xscale/512 · row_x·p     + ox
Y = zscale/512 · row_vert·p  + ypos + 1500 + oy        (screen-down)
Z = yscale/512 · row_depth·p + 7500 + oz
```

- The first solid: `(a0, a1, a2) = (rx, ry, rz)`, offsets `(oxp, oyp, ozp)`. While F < 800,
  `Y = min(Y, 1500)` per vertex (`ccliplist`): the solid flattens on the floor. So the vertical
  scale is `zscale = 120 − jello/30` and the horizontal and depth scales `120 + jello/30`: the
  jelly squashes vertically on landing.
- The second solid: angles `3600 − rx/3`, `3600 − ry/3`, `3600 − rz/3` (classic: integer
  division; smooth: continuous), uniform scale `bscale`, offsets `(oxb, oyb, ozb)`, no clip.
- At whole angles, `32768 ×` these rows match the port's `matrix_yxz` words within ±4 (the port
  uses its 16-bit tables and `>> 15` products).

**Projection**, in reference coordinates: `sx = 160 + 256·X/Z`, `row = 130 + 213·Y/Z`
(`INIT_320X200`). In square units that is a symmetric focal length of 256 (213 × 1.2 = 255.6),
with the centre 30 rows below the frame's middle. The output maps reference units through
`fit_inside(320, 240)`, so the projection is the same perspective at every shape. Z stays above
3,300 over the whole run, far above the original's `projminz` 128, which is not modelled.

**Front, back and shade.** For each triangle, `cross = (x0−x1)(y0−y2) − (y0−y1)(x0−x2)` over
its projected (sx, row) points: twice its signed area in original pixels. Negative is a back face
(`checkhiddenbx`). The shade of a front face is `cross/128` clamped to 0–63 with
`lightshift` 9, and `cross/256 + cross/512` with `lightshift` 10 (`VEC.ASM:430-446`).
`classic` takes the integer forms `cross >> 7` and `(cross >> 8) + (cross >> 9)`; `smooth` keeps
the fractions. `classic`'s facing and shade (not its drawn geometry) come from the source's integer
path at the whole frame: the `MATHSIN.INC` matrix words, `rotlist`, `cliplist`, `projlist` and the
word-pixel cross, with the `shrd` form of the second shift (a float projection lands some faces a
shade step or two off, e.g. F 841 face 2: float 38 where the source's integer path gives 36).

**Smooth's one clean-up.** Over F 744–800 the replay's `ypos` hunts between −2799 and −2815 on
alternate frames (it steps by 16 toward −2800 and never lands). `smooth` holds it at −2799 there
(the value it keeps from F 800 on);
`classic` keeps the hunt.

**Smooth's fall-in in a tall frame** (2026-11-26, at the reviewer's note on tall frames; `entry.rs`). The source drops
the first solid from rest at `ypos = −9000`, which projects just above row 0: hidden in 4:3 and
wider, but inside the view of a frame narrower than 4:3, whose top edge is at row
`(240 − eh)/2.4` (−137.0 at 9:16, −33.3 at 1:1; `eh` from `fit_inside(320, 240)`). In such a
frame `smooth` replaces the source's fall before F 149 by one fall of constant acceleration from
rest, starting where the solid's bounding sphere (radius `5000·√3·120/512`) lies just above that
top edge, and reaching the source's lowest point before the first bounce (F 149, `ypos −413`)
at the source's moment and speed (115 a frame). From F 149 on everything is the source's: the
landing at F 150, the bounces, the rest. The longer drop starts before the main loop, during the
plate's rest (never before tick 932, the plate's last bounce body; a taller frame would start
already moving, still hidden), and falls at a lower acceleration than the source's 0.775 a
frame²: 9:16 starts at tick 1069 (F −90.0) from `ypos −14158` at 0.481; 1:1 at tick 1145
(F −14.4) from −9809 at 0.704; as the frame widens to 4:3 the fall tends to the source's. The
source's fall below row 0 could not be kept with extra height added above it: it starts from
rest, so the only fall of its gravity through any of its points at its speed is its own, and
meeting it from higher means a fall at 1/8 of its gravity for 5 s (9:16) and then a jump to full
gravity mid-frame. `Timeline::at_in(ticks, style, frame)` gives the state for a frame shape;
`Timeline::at` is the 4:3 view. 4:3 and wider frames and `classic` are unchanged.

### 4.5 Translucency: the palette-index model

The original never blends. A pixel's palette index is the **XOR of the colour of every triangle
covering it, ORed with the background index** (`NEW.ASM`, `fillmacro`):

```
index = (c(tri₁) ^ c(tri₂) ^ …) | bg
```

| covering triangle | contributes |
|---|---|
| first solid, front face | its group: high nibble `16k` (k from the slot allocator) |
| first solid, back face | 4 if its word has bit 1 set, else 0 |
| second solid, front face | `(word >> 1) & 1`: 0 or 1 |
| second solid, back face | its word's low byte: 2 or 4 |
| background | the plate's index (0–15), or 0 once erased |

Each solid is convex, so a pixel has at most one front and one back face of each. The fields hardly
overlap: bits 0–2 carry the back faces and the red solid (bit 2 is shared, so it is a parity), the
high nibble names the first solid's front face.

**Colours.** The DAC's entries 0–15 are the low palette `pal`. A front face's group entries are
`DAC[16k + j] = min(63, base + backpal[j]/4)` per channel (`VEC.ASM:486-501`), with `j` the low
nibble: the face's tint over whatever lies behind it. Note `backpal`, not the faded `pal`: the
groups never fade.

- `base` is (R₀, shade/2, shade) when bit 1 of the word is set (blue facets), else
  (shade, shade, shade) (grey facets). R₀ = 7 while `lightshift` is 9, else 10.
- `classic` reproduces the allocator's first-frame quirk: a face that turns visible gets a fresh
  slot. Faces are processed in table order, interleaved: a hidden face frees its slot when the
  walk reaches it, and a newly visible face takes the lowest even slot 2–30 free at that moment
  (`poly.rs:343-372`). On that frame its base is shade 0 with R₀ = 16 − slot/2 (`ColourState::visible_face`; the
  port keys slots by the colour word's low byte, A37). The slot replay runs at whole frames, on
  the replay's visibility. At most 12 faces are visible at once, so the 15-slot pool never runs
  out and slot 32 never occurs (asserted).
- `smooth` has no first-frame quirk.

**The low palette, by frame** (`MAIN.C:538-590`; the port's
`the_palette_phases_have_the_source_boundaries`). Frame F's surface shows `pal` as it was after
frame F − 1 (`bugs.md` §23):

| F (computed) | `pal` |
|---|---|
| ≤ 700 | `backpal` (the plate) |
| 701–764 | `backpal · (764 − F) / 64` |
| 765–789 | black; rows `150 + 2(F − 765)` and the next are erased from the plate; at 786–789 `backpal` is rebuilt |
| 790–2069 | the rebuilt `backpal` |
| 2070–2133 | rebuilt · (2133 − F) / 64 |
| ≥ 2134 | black |

The rebuilt `backpal` (`MAIN.C:557-584`): R = 10·bit0 + 30·bit1 + 20·bit2, plus 16 grey for
bit 3, clamped to 63:
(0,0,0) (10,0,0) (30,0,0) (40,0,0) (20,0,0) (30,0,0) (50,0,0) (60,0,0) (16,16,16) (26,16,16)
(46,16,16) (56,16,16) (36,16,16) (46,16,16) (63,16,16) (63,16,16).

- `classic`: integer fades with truncation, whole-frame steps.
- `smooth`: fade factors continuous in F (`b = clamp(765 − F, 0, 64)/64` for the first and
  `clamp(2134 − F, 0, 64)/64` for the second, the one-frame display lag folded in), the erase line
  continuous. In the second fade the group colours are multiplied by the same factor (§1, G2).
- **The erase** hides the plate on rows `150 ≤ row < erase_row`, with `erase_row` 152 at F 765
  rising 2 a frame. Once it reaches 200 (F 789) it is infinite: everything from row 150 to the
  output's bottom edge is cleared, in every shape (ruling G1).

All palette values are 6-bit display values: divide by 63 and decode sRGB to linear in the shader
(PLZPART ruling R12), with srr-gpu's shared snippet: the WGSL is assembled with
`srr_gpu::with_wgsl`, and CPU-side checks use `srr_gpu::srgb::decode`. Classic's group sum floors `backpal[j] >> 2` and clamps at 63 before the
decode.

### 4.6 Rendering

One effect, two passes a frame, both in `effects/glenz/src/glenz.wgsl`:

1. **Coverage pass.** The 48 triangles, projected on the CPU to the output, drawn with no depth
   and no culling into an effect-owned `Rgba16Float` coverage texture with additive blending
   (4× MSAA in `smooth`, 1 sample in `classic`). `front_facing` chooses what a triangle adds.
   A front face (`cross ≥ 0` in the original's y-down rows) is clockwise in NDC, so the
   pipeline uses `FrontFace::Cw`:
   - R: the first solid's front face, `face + 1` (at most one per sample);
   - G: one per triangle toggling bit 2 (first solid's tinted back faces, second solid's word-4
     back faces);
   - B: one per triangle toggling bit 0 (second solid's word-2 front faces);
   - A: one per triangle toggling bit 1 (second solid's word-2 back faces).
   The rasterizer's top-left rule partitions samples exactly between triangles sharing an edge,
   as the original's boundary toggles do, so the XOR never sees a seam.
2. **Composite pass**, full screen, into the target's `view`. Per sample (4 for `smooth` at the
   standard 4× positions, 1 for `classic`): `j = (G&1)<<2 | (A&1)<<1 | (B&1) | bg(sample)`;
   colour = `face > 0 ? group_fade · min(63, base[face] + backpal[j]/4) : pal[j]` (`group_fade`
   is 1 except in smooth's second fade); decode to linear; average
   the samples, opaque. The same pass draws the plate phases (no coverage then) and the wipe's
   bands: black with the share of samples in a band as alpha, blended premultiplied over the title
   picture (§4.2); in the music wait it does not run.

The CPU builds one uniform block a frame: phase, wipe edges, plate band, erase row,
`pal[16]`, `backpal[16]`, `base[24]`, and the reference-to-output transform; the vertex buffer
holds the 144 projected corners with their face ids. `FC.UH`'s indices are an `R8Uint` texture.
The cost is two cheap passes; 4K at ≥ 120 fps has ample headroom on the RTX 3090.

### 4.7 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| title picture (ticks 0–755) | BEGLOGO's classic last frame | BEGLOGO's smooth last frame |
| wipe | whole bodies, 400-line rows, the original's integer `pal2` (exact rows at 4:3) | continuous bands and grey step, the real fade on the title's art |
| plate | `FC.UH`'s pixels, 200-line rows, nearest | procedural checks, 4× AA |
| geometry | interpolated between frames; integer second-solid angles | interpolated; continuous angles |
| shades | integer `cross >> 7` (or `>> 8 + >> 9`) | fractional |
| palette | 6-bit integer fades, `>> 2` tint, per-frame steps | float, continuous fades |
| first-frame group quirk | yes | no |
| glass groups in the final fade | unfaded (original) | faded with the rest |
| `ypos` hunt F 744–800 | kept | held at −2799 |
| first fall in a frame narrower than 4:3 | the source's (pops in at tick 1160) | from above the top edge, landing as the source (§4.4) |
| edges | 1 sample, aliased at native resolution | 4× MSAA through the model |

### 4.8 Out of scope

- The block-1 music variant (§1): the music wait is the stand-alone run's 709 ticks, not the
  whole demo's shorter one.
- The compositor's own quirks: boundaries clamped to columns 1–319, the never-firing same-x merge,
  the unpainted pixel 63,999, `ng_pass3`'s two-list walk (A39).
- 16-bit coordinate wraps in the projection and the cross product (never reached: Z > 3,300,
  coordinates small), `projminz`, and the slot pool's exhaustion (never reached, asserted).
- The capture's surface/DAC phase (A36) and ESC paths inside the part (the player handles ESC).
- HDR, bloom and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/glenz`):
  - the wipe: 47 bodies, `zy(47) = 260`, `zy2(47) = 125`; the fade step at bodies 1–3 is 0, 1, 2;
    classic's band edges at 4:3 are the original's rows for every body;
  - the opening (`tests/title.rs`, G4): GLENZ at ticks 0, 300 and 708.999 equals BEGLOGO's last
    frame byte for byte in both styles and four shapes; classic at 1600×1200 is, cell for cell
    within 1/255, the port's `Zoomer` over BEGLOGO's screen and DAC at the held picture and bodies
    1, 2, 23 and 47, a reference whose `.rgb` hashes to the port's whole-demo (`--block 2`)
    frames 576, 1117, 1118, 1139 and 1163; at body 47 both styles are flat grey 30 between the
    bands;
  - the bounce: 177 bodies, `yy` 1, 3, 6, 10 for bodies 1–4, final `yy = 767`, band (153, 200);
  - the replay against the port's oracles: F 800 values, switch frames, landings, palette phases
    (§4.4, §4.5);
  - the transform: `32768 ×` rows against the port's `matrix_yxz` words within ±4;
  - the first solid's entry: its lowest vertex is above row 0 at F 43 (−0.95) and at or below at
    F 44 (+0.44), matching the port's first pixels at 44;
  - smooth's fall-in (`tests/fall_in.rs`, `entry.rs`): at 9:16, 1:1, 3:4 and 5:8 the first
    drawn solid lies wholly above the frame's top edge, its centre falls monotonically and
    continuously (under 2 rows per ⅛ tick) to F 149, and from F 149 on the state equals the 4:3
    one; 16:9, 4:3, 21:9 and classic at every shape equal `Timeline::at`;
  - a cross-check with the port's frames: at F 141 the first solid's vertices span x 92.4–226.8,
    rows 79.4–180.7 (the port's front faces: x 93–225, rows 81–179);
  - at most 12 visible faces, and Z > 3,000, over the whole run;
  - the procedural plate agrees with `FC.UH`'s light and dark classes on ≥ 90% of the plate
    pixels of picture rows 2–99 (measured 91.3%);
  - the timeline constants and `Timeline::at`'s phases at the §3 ticks, the erase (including its
    reach to the output's bottom), and smooth's interpolated wipe, band, edge-anchored band
    edges and fades at fractional ticks.
- **Music** (`srr-music`): the §3 anchors and the exit-cue sweep.
- **Golden images:** ticks 300 (the title held), 720 and 740 (the wipe over it), 850 (bounce),
  1300 (solid on the plate), 2000 (red solid growing) and 2700 (both), at 320×180 and 180×320,
  both styles, through the whole effect: 28 PNGs. Golden-free assertions:
  the frame is black at tick 3300; at tick 1300 the plate's pixels are not black below
  the solid; at tick 1960 in 180×320 everything below reference row 210 is black (the erase).
  Every blessed PNG is looked at and compared by eye with the port's frame at the same tick (the
  port dumps ticks 709–756 at 320×400 and the rest at 320×200).
- **Export:** the registry entry exports like any other; no new export test is needed.
- **One device at a time** (`tests/common/mod.rs`, `one_device_at_a_time`). The golden binary's
  GPU tests, and `tests/effect.rs`'s, take one process-wide lock, so no other device in the
  binary allocates while one renders. Without it,
  `glenz_golden::the_coverage_texture_follows_the_target` failed now and then on Dozen (RTX 3090,
  WSL2): 10 of 250 runs of the binary, always the smooth third render (320×180 after 180×320) at
  tick 2700 with 6 pixels of row 141, x 144–149, `[51, 17, 34]` for `[60, 38, 46]`: one wrong
  coverage sample in one 8-pixel run. The fault is in the driver stack, not in this code: an
  in-process probe rendering the same frame 300 times differed 36–42 times, in a fixed cycle,
  whenever a depth texture (which GLENZ never binds; every `Target` makes one) was created
  elsewhere in the process, on this device or another, and 0 times otherwise; every pass clears
  what it reads, all is one submit, and the readback waits for it; lavapipe gave 0 of 300. With
  the lock: 0 of 150 under load from other test binaries. The assertion stays exact (no retry, no
  tolerance). It is a workaround in the tests, not a fix: a player or export that creates a depth
  texture while GLENZ's coverage texture lives could in principle show one wrong sample for one
  frame; never seen. DDSTARS's 4-sample comets met the same class of fault and are drawn in star
  order for it (DDSTARS spec §4.8).
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.
