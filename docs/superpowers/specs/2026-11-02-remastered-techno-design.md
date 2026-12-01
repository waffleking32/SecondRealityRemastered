# Second Reality Remastered: TECHNO

Date: 2026-11-02. Status: implemented (branch `remaster-techno`, 2026-11-02). Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface, §3 time, music and output, §5 testing, §6 rules). Nothing here changes the
foundation. The only change outside the new effect is a new constant, `srr_music::TECHNO_START`.

## 1. Intent

TECHNO is the hard-edged centre of the demo's first half. It has three scenes:

- **The rings.** A single blue ring level travels outward through concentric rings and fades to
  white. Then two ring systems on different orbits slide over each other in lilac and pink: an
  interference pattern. The second system starts as plain rings and bends into waves.
- **The bars.** A white flash, then four white columns fall away on the beat. Then stripes of
  rotating bars pile up in lilac, each frame layered over the ones before it, and pulse pink on
  the beat. At the end they slide off to the right.
- **The troll.** A 320×400 painting of a troll slides in from the right, shudders as it lands
  and flashes, and stays.

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- a resemblance to the original, with creative liberties allowed;
- the effect is a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run being remastered is the port's `--part techno` run.** That is MUSIC1 from order 18
  with the port's measured entry pre-roll. TECHNO needs no `Start::skip` (§3.2). Every tick
  below is the port's dump index.
- **The rings are analytic.** Both ring pictures turn out to be exact closed forms of the
  distance from their centre (§4.2): `PIC.EGA`'s phase is `⌊d^1.4 / 16⌋ mod 8`, and
  `CIRCLE2.EGA`'s ring bit is `⌊d / 12⌋ mod 2`. Each holds for all 64,000 pixels, and
  recomposition extends them past the original's 640×400 virtual screen. The two files are
  copied in for the tests only.
- **The bars are analytic parallelograms**, drawn unclipped over the whole output. The
  original's 1-bit buffer, XOR edge fill and polygon clipper are not modelled. Its eight-page
  time machine is modelled exactly as a schedule: which past stripe sits in each of the four
  planes (§4.4).
- **The troll is the original picture** (`TROLL.UP`), used as a texture: nearest in `classic`,
  bicubic in `smooth` (since 2026-11-28 smooth draws the bundled `troll` art, filtered; without
  it, its own pixels, sharp: §4.6). Artwork parts are skipped for now, but this picture belongs to an
  algorithmic part, so it is used rather than dropped.
- **Classic is the faithful look; smooth is the remaster.** Classic uses the original's integer
  maths, tables and per-tick steps on the 320×200 grid, one sample a pixel. Smooth uses the same
  model in floating point: continuous motion, continuous fades and pulses, 4 samples a pixel, and
  bicubic filtering for the troll (now its art's filter, §4.6).

### Success criteria

1. `remastered --part techno` plays TECHNO with its music, live, at any refresh rate, landscape
   or portrait. `--style classic` and `--style smooth` both work.
2. `--part techno --export out.mp4 --size 3840x2160 --fps 120` writes the whole part
   deterministically, and so does `--size 2160x3840`. The part is 3,968 ticks (56.62 s).
3. Every event in §3 lands on its tick. In `classic` at 4:3, a ring frame's colour index equals
   the port's at every pixel. This was measured with 0 differing pixels at ticks 100, 600, 1000
   and 1245.
4. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/techno/`:
  - `mod.rs`: the phases, `flash_apply`, the pre-roll and `extra_polls`;
  - `interference.rs`: `init_interference`, the two passes and `interference_draw`;
  - `bars.rs`: `mode16`, the wipes, `waitborder` (`upload_bar`/`bar_read`), `doit_tick`,
    `doit3_*`;
  - `boxes.rs`;
  - `tables.rs`: `PAL0/1/2`, `power_table`, `bar_palette`, `troll_fade`;
  - `troll.rs`;
- `parts/sin1024.rs`;
- `SecondRealityRust/wiki/TECHNO.md` and `docs/fidelity/techno.md`. That doc's "white at the
  201st iteration" is true but not the first: every entry is white from iteration 160, tick 162
  (§3);
- the original source: `upstream/SecondReality/TECHNO/KOE.C`, `KOEA.ASM`, `KOEB.ASM`;
- the assets:
  - `assets/TECHNO/TROLL.UP` (70,718 bytes, SHA-256 `6a9fe2c5…07032e`);
  - `assets/DDSTARS/PIC.EGA` (24,000, `c42cf006…b0`);
  - `assets/TECHNO/CIRCLE2.EGA` (8,000, `3920a4fe…94d7`).

## 3. Timeline and music

Tick n is the port's `--part techno` frame index n. All rows were **measured on 2026-11-02**
from the port's release binary:

```
secondreality --part techno --headless --no-audio --dump-frames … --positions …
```

The measurements came from its per-tick CSV, its dumped `.idx`/`.rgb` frames, and Python
models of the source's loops checked against those frames. The port's state-machine
transitions (`the_sections_land_on_the_reference_ticks`) record the phase *after* a tick. So a
phase listed there at tick T draws first at T + 1, except where a wait ends in the same frame
(1303, 3445, 3498), which draws at T.

| tick | event | how it is known |
|---|---|---|
| 0–2 | black. The gate (`musplus ≥ −4`) passes at 0, and 1–2 are the mode resets | measured |
| 3–258 | **first pass**, iteration n = T − 2 (1–256). The fade is `d = min(512, 2n)`. The first ink is at 6. Full colour at 130 (n 128). Whitening from 131. All white from 162 (n 160) to 258 | measured: 0 differing px at 3, 4, 130, 131, 160–164, 257, 258 |
| 259–1246 | **second pass**, k = T − 259 (0–987). The overlay's wobble power is 0 to k 365, then rises one step every 16 frames: 1 at k 366 (tick 625), 15 from k 590 (tick 849) | measured: 0 differing px at 600, 1000, 1245 |
| 1247, 1248, 1249 | flash 32, 64, 192 toward white, over the frozen k = 987 picture | measured |
| 1250–1302 | white. The gate `musplus ≥ −3` passes at 1295, then the row wait | measured |
| 1303–1437 | **the four wipes** (§4.5). Bands start at 1303, 1339, 1371 and 1404. Beats at 1335, 1367, 1400 and 1432. 1436 and 1437 are white | measured: 1305, 1306, 1310, 1320, 1322, 1336–1341 |
| 1438–1857 | **doit1** draws g = T − 1438 (0–419), on eight pages | measured: planes of 1480 are stripes 42, 34, 26, 18 |
| 1858 | holds 1857 (doit2's first tick presents nothing) | measured: byte-identical |
| 1859–2698 | **doit2** draws m = T − 1859 (0–839). Its pages still hold doit1 stripes until m 24 | measured: 1864 = doit2 5 over doit1 397, 405, 413 |
| 2699 | black (doit3's mode set) | measured |
| 2700–3395 | **doit3** draws j = T − 2700 (0–695) on four pages. 2701 is black: stripe 1's centre is at row 639 | measured: 2750 = stripes 50, 46, 42, 38 |
| 3348–3395 | doit3's scroll to the empty left half. The countdown's first step is at 3347 | measured: offsets at 3351–3395 |
| 3396–3444 | black: the troll's mode set, then the order wait. 35:49 first shows at 3445 | measured |
| 3445–3497 | **troll pan**: `xpos` 0 → 320. The painted area is first visible at 3465 (`xpos` 45) | measured: 0 mismatches over 3445–3547 |
| 3498–3547 | **ripple**, 50 frames. Fade tables 0–15 (`+45 − 3y`) at 3498–3513 | measured |
| 3548–3967 | hold. 3967 is the last frame: the 420-frame timeout. `musplus` is −14 there, so the music condition `−6 < musplus < 16` never fires | measured: CSV, trace `zplus` 1 at order 37 |

The effect lasts **3,968 ticks** (56.62 s). After that, its last frame holds.

### 3.1 What the demo plays

`--block 2` starts TECHNO at block index 4782, at 18:55. Its first gate waits 17 ticks for
18:60. From there on, the block-2 picture is the `--part` picture shifted:

- 17 ticks for everything timed by the music frame counter, which `setmframe(0)` started at
  the gate: the second pass's end and doit3's cut at 3396. So in the demo doit3 ends 3 ticks
  earlier relative to the music.
- 20 ticks for the row- and order-gated cues: the second gate, the wipes, the beats and the
  troll.

The remaster keeps the `--part` timing.

The block-2 music at TECHNO tick k + 20 equals the `--part` music at tick k at 3,746 of 3,968
ticks. On the other 222, a row starts one tick earlier or later. That is the sub-tick phase of
the player's 4.042-tick rows, not a different song position.

So the `--part` start is the demo's music to within a tick. Unlike TUNNELI's unmeasured order 0,
its order and pre-roll are measured against the reference (`docs/fidelity/techno.md` §2).
TECHNO therefore needs no `skip`.

### 3.2 Music Start

- `TECHNO_START = Start { song: "MUSIC1", order: 18, pre_roll: 255, tick_offset: <found> }`.
  If TUNNELI's `Start::skip` has landed by then, add `skip: 0`.
- The port polls 253 times in `init`, once a tick, and once more on each of ticks 1 and 2
  (`extra_polls`). So at tick k ≥ 2 the player has polled 256 + k times.
- The remaster folds the two extra polls into the pre-roll: 255, then one poll per effect tick.
  Only tick 0 differs: it reads 18:61 instead of 18:60. No cue reads it.
- `tick_offset` is found the PLZPART way: search 250..=262 for the one value under which every
  anchor holds. Expect 256.
- The pre-roll fills the player's 0.2 s ring: 19,660 samples, about 14 polls
  (`sr-audio` `Mixer::for_options`). Its last ≈14 polls are heard first, live and in export, so
  the picture runs about 0.2 s ahead of the sound, as in the port.
- TECHNO is the first part whose pre-roll exceeds the ring. `Music::new` polls 255 times
  without draining, and the ring drops the oldest samples on overflow (`Player::take_samples`'
  policy). Export and live start the same way, `Music::opening`: drain exactly what the ring
  kept, then poll. `render_wav` writes that opening, and `Live` primes its ring with it before
  the audio thread's first fill. Polling first would push out one more poll's oldest samples
  (about 1,370, 14 ms). So export and live both start with the same 0.2 s, as the port's
  device does. Tests assert the overflow and that the primed ring's samples
  equal `render_wav`'s for TECHNO and PLZPART.

Anchors: effect tick, then the published (order, row). Each pair is the last tick of one row and
the first tick of the next.

| effect tick | published | | effect tick | published |
|---|---|---|---|---|
| 4 | (18, 61) | | 1463 | (28, 6) |
| 5 | (18, 62), first | | 1464 | (28, 7), first |
| 12 | (18, 63) | | 3444 | (35, 48) |
| 13 | (20, 0), first | | 3445 | (35, 49), first: the troll's order wait ends |
| 1294 | (24, 60), `musplus` −4 | | 3965 | (37, 49) |
| 1295 | (24, 61), first, `musplus` −3: the second gate | | 3966 | (37, 50), first |
| 1302 | (24, 62) | | | |
| 1303 | (24, 63), first: the first wipe | | | |

Also asserted:

- `musplus` is never in (−6, 16) over effect ticks 3548–3966.
- The first ticks of rows with `row & 7 == 7`, over ticks 1295–3395, are exactly the 65 beats
  of §4.4: the four wipe beats with 1303, then `BEATS`.

The remaster reads no music at run time. These tests tie its fixed ticks to the player.

## 4. TECHNO remastered

### 4.1 Screen and recomposition

- **The reference frame** is the original 320×200 screen shown at 4:3, so a row is 1.2 units
  tall and the frame is **320 × 240 units**. The rings, wipes and bars use
  `Framing::fit_inside(320.0, 240.0)`, centred on reference (160, row 100).
  - 16:9 gains space at the sides.
  - 9:16 gains space above and below: rows −137 to 337.
- **Rings** are analytic, so they fill any output (§4.2). In 9:16 the main field reaches
  distance 376 from its centre, inside the picture's own 377.4. The overlay's ring bit is
  exact at any distance.
- **Wipes** are four columns, each a quarter of the output's width. Each falls through the
  output's full height. A column's cleared fraction from the top edge is `z/200`, and the
  timing is unchanged. At 4:3 this is the original.
  - In a portrait frame (height > width) `smooth` lays them out on the frame's side
    (`srr_core::StripLayout`, 2026-11-19; §4.5): four strips across the frame, each a
    quarter of the height, the first at the top, each cleared from the right edge. `classic`
    keeps the columns in every shape.
- **Bars** are drawn unclipped over the whole output, about the original centre. Their long
  half-axis is 256–307 pixels, so in 9:16 an outer box's end can show near the top or bottom.
  The original shows box ends too, when the stripe is diagonal.
- **The doit3 scroll** slides the whole bar field right by `σ·(out_right − out_left)` in
  reference units, with `σ = (320 − offset)/320`. Everything left of the field's left edge is
  black. At 4:3 that is the original's `320 − offset`. In every shape the field leaves through
  the output's right edge exactly when the original's does.
- **The troll**: the picture is 320 × 240 units, with rows 0.6 units. Its painted columns are
  44–276, units [44, 277): 233 wide, centred on x 160.5; the rest is index 0, the picture's own
  black border. It is placed with `fit_inside(233.0, 240.0)`, centred on x 160 (the original)
  wherever the output's width covers the painted columns, sliding toward 160.5 where it barely
  does.
  - 4:3 and 16:9 show it at the original's height, centred on x 160.
  - 9:16 scales it so the painted area spans the width exactly, [44, 277) centred on 160.5:
    320/233 ≈ 1.3734 × the 4:3 size, so no border column shows. It is then about 185/320 of the
    height.
  - What surrounds the painting differs by style (§4.6). `classic` repeats the picture's top and
    bottom rows above and below it (clamp to edge, ruling TC4). `smooth` shows the painting
    whole on its stage.
  - The slide moves the picture right by `σ·(out_right − frame_left)`, with
    `σ = (320 − xpos)/320`. `frame_left` is the picture's x 0 at rest. At 4:3, σ·320 is the
    original's `320 − xpos`. The ripple overshoots with σ < 0.

### 4.2 The rings (ticks 3–1249)

**The two pictures.** The original builds a 640×400 virtual screen, mirroring a 320×200 quarter
into four. For a virtual pixel (X, Y), the distance terms are:

```
dX = X ≤ 319 ? 320 − X : X − 319
dY = Y ≤ 199 ? 200 − Y : Y − 199
d² = dX² + dY²
```

- **Phase picture** (planes 0–2, `PIC.EGA`): `phase = ⌊(d²)^0.7 / 16⌋ mod 8`.
- **Ring picture** (plane 3's source, `CIRCLE2.EGA`): `ring = ⌊isqrt(d²) / 12⌋ mod 2`.

Both match all 64,000 quarter pixels: 0 mismatches over the 27,873 distinct d². Some values of
`(d²)^0.7/16` lie within 1.2·10⁻⁴ of an integer. So `classic` does not use f32 `pow` on the GPU.
It reads a CPU-built `R8Uint` lookup texture: `phase | ring << 3` for d² < 1024²
(`rings::LUT_SIDE` = 1024), built in f64.
Smooth evaluates `φ = r^1.4 / 16` and `ρ = r / 12` in f32, with r the continuous distance.

**First pass** (T 3–258, n = T − 2). The window is fixed: X = 160 + x, Y = 100 + y. There is
no overlay.

- Entry e of `PAL0` is (0, 30, 40) for e = 0 and black for the other seven.
- A pixel's colour is `fade(PAL0[(phase − n) mod 8])`. With `d = min(512, 2n)`, `fade(v)` is
  `v·d >> 8` for d ≤ 256, else `min(63, v + d − 256)`.
- The blue level steps outward one phase a tick.

**Second pass** (T 259–1246, k = T − 259). These are closed forms of the port's
`second_pass_iteration`. Its MOVE runs after the draw, so frame k shows MOVE k − 1's values.

```
s = 5k mod 1024              scrnx = (SIN[s] >> 2) + 160     scrny = (SIN[s+256] >> 2) + 100
o = (211 + 7k) mod 1024      overx = (SIN[o] >> 2) + 160     oy    = (SIN[o+256] >> 2) + 100
sp = k < 366 ? 0 : min(15, (k − 350) div 16)
main:    X  = scrnx + x,                          Y  = scrny + y
overlay: X' = x + overx − 7 + power0(sp, SIN[(7(k+1) + 9(y+1)) mod 1024] >> 3),   Y' = y + oy
index = phase(X, Y) + 8·ring(X', Y')
colour = index < 8 ? PAL1[(phase − k) mod 8] : PAL2[(phase − k) mod 8]
```

- `SIN` is the shared `SIN1024`. `>>` is an arithmetic shift.
- `power0(sp, v)` is `v·sp/15`, truncated toward zero, and `v` itself at sp 15.
- `PAL1` is (30,26,30) (60,53,60) (50,44,50) (40,35,40) (30,26,30) (20,17,20) (10,8,10) (0,0,0).
- `PAL2` is (0,0,0) (10,7,10) (20,15,20) (30,23,30) (40,31,40) (50,38,50) (60,46,60) (30,23,30).
- The palette shifts every frame from k 0: `patdir` is set at the first MOVE, because row 20:60
  has `row & 7 == 4`.
- `x`, `y` are the reference pixel, which is integer in classic and can be outside 0..319 /
  0..199 when recomposed.
- This reproduced the port's indices with 0 differing pixels at 600 (k 341: scrn (105, 67),
  over (145, 37), sp 0) and 1000 (k 741: scrn (116, 53), over (223, 91), sp 15).

**Tick 259** (k 0) is drawn by the same closed form, with scrnrot 0 and overrot 211. The port's
frame 259 is a one-frame artefact: the first pass's window start 8,020, and an overlay drawn at
offset 0. It differs at 60,496 pixels and is not reproduced (ruling candidate TC1).

**The flash** (1247–1249): the k = 987 picture, frozen. Each colour C becomes
`(C·(256 − i) + 63·i) >> 8`, with i = 32, 64, 192.

**Smooth** uses the same formulas, continuous:

- k = t − 259 and n = t − 2, fractional;
- `scrnx = 160 + 64 sin(2π·5k/1024)`, `scrny = 100 + 64 cos(…)`, and the same for `over`;
- wobble `dx(y) = 32·sin(2π(7(k+1) + 9(y+1))/1024) · sp/15`, with `sp = clamp((k − 350)/16, 0, 15)`;
- `fade` without truncation, with `d = clamp(2n, 0, 512)`;
- the flash amount i piecewise linear through (1246, 0), (1247, 32), (1248, 64), (1249, 192),
  (1250, 256).
- so smooth's flash ramps across 1246→1247 and 1249→1250 (into the wipe's white) rather than
  cutting there. The spec wins over the "hard cuts" list first planned, which named both boundaries.

The first pass's bands stay crisp: colour = `PAL0[⌊φ − n⌋ mod 8]`. `PAL0` is one blue level on
black, with nothing to interpolate; a ramp would blur it.

The second pass reads its tables as ramps (2026-11-19; `rings::ramp`).
Entry e's own colour sits in the middle of its band, at `φ − k = e + ½`, and a straight line in
6-bit display units runs from each entry to the next, around the table:

```
x = φ − k − ½     i = ⌊x⌋     colour = mix(PAL[i mod 8], PAL[(i + 1) mod 8], x − i)
```

`PAL1` and `PAL2` are eight samples of a triangle wave, and this draws it: `PAL1` rises from 0
to 60 over two bands, through entry 0's 30, and falls back over six; `PAL2` is its mirror image.
The overlay's ring bit, which picks the table, stays a hard edge. Everything moves continuously
and is antialiased with 4 samples.

### 4.3 Palettes and colour

All colours are 6-bit display values. A 6-bit value is divided by 63 and decoded from sRGB to
linear with srr-gpu's shared snippet (PLZPART ruling R12). The WGSL is assembled with
`srr_gpu::with_wgsl`, and CPU checks use `srr_gpu::srgb::decode`. Smooth interpolates
in 6-bit display units, then decodes. The port's dumps convert 6 to 8 bits by
`round(v·255/63)`, which matters only when comparing with them.

### 4.4 The bars (ticks 1438–3395)

**A stripe** is 11 boxes about a centre (cx, cy). From `KOE.C:356-370`, with C integer division
(truncating):

```
hx = SIN[rot]·16·6/5      hy = SIN[rot+256]·16
vx = SIN[rot+256]·6/5·vm/100      vy = SIN[rot+512]·vm/100
for c in −10, −8, …, 10:  corners (±hx ± vx + 2c·vx)/16 + cx,  (±hy ± vy + 2c·vy)/16 + cy
  in the order (−h−v), (−h+v), (+h+v), (+h−v)
```

Example: rot 129, vm 50 (doit1 frame 42), c = 0 gives (−65, −73), (−51, −84), (385, 273),
(371, 284).

In smooth, a stripe is analytic. Write p − centre = a·h + b·v, with h = (hx, hy)/16 and
v = (vx, vy)/16 unrounded. A point is inside iff `|a| ≤ 1`, `|b| ≤ 21` and
`(b + 1) mod 4 < 2`. In classic, the reference cell's centre is tested against the 11
integer-cornered quads. The original's DDA edge pixels and XOR fill differ from this on box
edges only: 1,623 of 64,000 pixels for one stripe at tick 1480, and 107 of them on the clipped
column 319.

**The motion**, replayed once at construction (integers, as `bars.rs`):

- **doit1**, 420 frames: rot 45, +2 a frame. vm 50, vma 0, then `vm += vma`; if vm < 25,
  `vm −= vma; vma = −vma`; then `vma −= 1`. The centre is (160, 100). vm runs 50, 50, 49, 47,
  44, 40, … within 29–50.
- **doit2**, 840 frames: rot 50, rota 10, vm 6400, vma 0. Each frame draws with vm/64, then
  `rot += rota/10; vm += vma; if vm < 0 { vm −= vma; vma = −vma }; vma −= 1; rota += 1`.
  The width runs within 1–100.
- **doit3**, 696 frames: the doit2 motion from rot 45, rota 10, vm 6400.
  - The centre has `rot2 = 17j`. For j < 2 (rot2 < 32) it is
    `(SIN[rot2]·rot2/8 + 160, SIN[rot2+256]·rot2/8 + 100)`; from j = 2,
    `(SIN[rot2]/4 + 160, SIN[rot2+256]/4 + 100)`, truncating.
  - So j 0 is at (160, 100), j 1 at (215, 639) (off-screen) and j 2 at (173, 162).

**The schedule.** A displayed frame shows the page just written. Each of its four planes holds
the last stripe written to that (page, plane), so a pixel's colour is the count of layers that
cover it.

- **doit1 and doit2:** draw n (counted within its doit) writes page `n mod 8`, plane
  `(n div 8) mod 4`.
- **doit3:** the prologue clears memory. Draw j writes page `2j mod 8`, plane
  `(j div 4) mod 4`.

`Schedule` replays this once into, for each draw tick, `[Option<StripeId>; 4]`. In steady
state the layers are n, n − 8, n − 16, n − 24 (doit3: j, j − 4, j − 8, j − 12). Across the
doit1 → doit2 boundary they hold doit1 stripes. Verified by matching each port plane to the
nearest modelled stripe (1,165–3,052 differing pixels, all on box edges; the runner-up is 8,474 or more):

- 1480: 42, 34, 26, 18;
- 1864: doit2 5 over doit1 397, 405, 413;
- 2750: 50, 46, 42, 38.

**The palette.** The colour is block c's entry for the count of covering layers. The base is
6-bit (0,0,0), (21,19,25), (29,25,33), (38,35,42), (47,44,51) for 0–4 layers. Block c (0–15)
scales it: R by `(10 + c)/10`, G by `(10 + c·7/9)/10`, B by `(10 + c·5/9)/10`, integer and
clamped at 63 (`tables::bar_palette`). For example, block 15 with 1 layer is (52, 39, 45).

**The beat pulse.** `BEATS` is the 60 first ticks of rows with `row & 7 == 7` from 1464 to 3372:

```
1464 1497 1529 1561 1594 1626 1658 1691 1723 1755 1788 1820 1852 1885 1917 1949 1982 2014 2046 2079
2111 2143 2176 2208 2240 2273 2305 2337 2370 2402 2434 2467 2499 2531 2564 2596 2629 2661 2693 2726
2758 2790 2823 2855 2887 2920 2952 2984 3017 3049 3081 3114 3146 3178 3211 3243 3275 3308 3340 3372
```

- The block at tick T is `max(0, 15 − (T − B − 1))` for the latest B ≤ T − 1, and 0 before
  the first. The read arms 15 on the beat's tick, and the next tick uploads it.
- Measured: blocks 15, 14, …, 0 over 1465–1480; 13, 12, 11 at 2696–2698; 9 at 2700; 4 at 1864.
- The wipe's last beat (1432) is never read, so doit1 starts at block 0.
- Smooth decays continuously from 15 at B + 1 and interpolates the colours.

**The doit3 scroll.** It starts with `x = 320`, `xa = 0`. From tick 3347, each tick runs
`x −= xa/4`; if x < 0, `x = 0`, else `xa += 1`. The CRTC takes the start byte from this tick's
x and the pan from the previous tick's:

```
offset(T) = 8⌊x(T)/8⌋ + (x(T−1) & 7)
```

This gives 320 at 3348, 312 at 3351, 319 at 3352, 297 at 3360, 257 at 3370, 192 at 3380, 102
at 3390 and 40 at 3395. It is the port's first-ink column `320 − offset` at every tick
3351–3395. The music frame counter cuts doit3 at 3396, before x reaches 0. `classic` keeps
the lag jitter. `smooth` uses x interpolated between ticks, without it.

**Smooth interpolation.** Layer i shows its stripe id plus the tick fraction. Its rot, vm and
centre are interpolated linearly toward the next stripe of the same doit (held at a doit's last
stripe). doit3's centre is not interpolated for j < 2. 1437 holds 1436, and smooth holds the whole-tick 1857 state over [1857, 1859): no snap back
at 1858 and no interpolation into doit1 or doit2.

### 4.5 The wipes (ticks 1250–1437)

The page is index 15 everywhere. Band b clears column b to index 0 from the top. Its i-th
iteration (i = 0–20) runs at `S_b + i`, with S = (1303, 1339, 1371, 1404), and clears rows
`[0, (i+1)(i+2)/2)`. Column 0 is fully black from 1322.

The colours come from the flash value a:

- index 0 is `63a >> 8`, grey;
- index 15 is `((45, 52, 60)·(256 − a) + 63a) >> 8`, light blue to white.

| ticks | a |
|---|---|
| 1250 – S_0 + 1 | 256 (white) |
| S_b + i + 1, i = 0–20 | `max(0, 256 − 32i)`: 0 from S_b + 9 |
| W_b + 1, + 2, + 3 (beats W = 1335, 1367, 1400, 1432) | 32, 64, 192 |
| W_b + 4 = S_{b+1}, and 1436, 1437 | 256 |

Measured:

- 1305: index 15 is (60, 61, 62) and index 0 is 55, with rows 0–5 cleared;
- 1320: rows 0–170 cleared;
- 1336–1338: index 0 is 7, 15, 47.

In smooth, the iteration count `n = t − S_b + 1` is fractional, so `z = n(n+1)/2`. a is
piecewise linear through the table's points.
So smooth's first wipe starts falling during 1302→1303 (n runs 0 to 1), not as a cut at 1303;
the spec wins over the "hard cuts" first planned.

**The strip layout** (2026-11-19; `srr_core::StripLayout`). A
landscape or square frame (width ≥ height) is its own layout: the four columns. In a portrait
frame `smooth` takes the layout of the same frame lying on its side, `height × width`, and shows
it turned a quarter turn clockwise, as classic TUNNELI turns its tunnel: the layout's left edge is the
output's top edge and its top edge the output's right edge. An output position (x, y) is the
layout position `(y, width − x)`. So band b clears strip b, a quarter of the height, counted
from the top, from the right edge toward the left, over `z/200` of the width. The timing, the
flash and the colours are the same, and 9:16 is 16:9's wipe on its side. `classic` keeps the
four columns in every shape. U2E's intro uses the same layout (its spec §4.2).

### 4.6 The troll (ticks 3396–3967)

- **Picture.** `TROLL.UP`, decoded with `sr_assets::load_any`, is 320×400. It uses indices
  0–95 only, so the port's 170-entry upload quirk is invisible. Its 6-bit palette includes
  entry 23 = (28, 34, 40), 44 = (28, 13, 7) and 69 = (38, 34, 34). Index 0 is black.
- **Outside the painting, `classic`** (rulings TC4, TC6). The picture keeps its own black
  border, columns 0–43 and 277–319 (the original artwork). A texel outside 0–319 × 0–399 takes
  the nearest edge texel (clamp to edge), so 9:16 repeats the top and bottom rows and 16:9
  shows black beyond the border (grey under the fade).
- **Outside the painting, `smooth`: the stage** (2026-11-19; it replaces the
  edge extension of rulings TC4 and TC6 for smooth). The request: "Leave the black border on the
  image. Same for all static images", and of JPLOGO: "The way the black border is handled in
  this section is excellent! Please use this method when black boarders are needed."
  - The painting, columns 44–276 of every row, is drawn whole, its own pixels. Its edge is
    the overlap of the output pixel with the painting's box (`picture_cover`), a ramp one
    output pixel wide at any size. Nothing of the painting is repeated past its edge.
  - Everything else, the picture's black border and the frame beyond it, is the stage
    (`srr_picture::stage`, `troll::stage`): JPLOGO's method, ruling JL-M2. The painting's
    colours in linear light are box-reduced 2×, blurred by a Gaussian of σ = 16 texels, and
    stored sRGB-encoded. The painting's box, wherever the slide has it, is stretched about
    its centre, per axis, by the least factor ≥ 1 that makes it cover the frame; a pixel maps
    through that into the blurred painting, keeps 70% of its chroma and 20% of its display
    brightness (`picture_stage`).
  - During the pan the stage's light is scaled by the square root of the share of the
    painting's 233 columns inside the frame (`troll::stage_shown`): black until the painting
    shows, full from the tick it is all in, and through the ripple.
  - The stage takes the fade's flash as the original's border does (its index 0 takes the
    offset too): the 6-bit offset is added to the stage's 6-bit display value.
  - The texture smooth decodes is the painting with every row's border texels holding the
    row's edge texels (`troll::painted_indices`). None of that border is shown; it keeps the
    border's black out of the filter's taps and the mip levels along the painting's edge.
- **Pan.** From 3445, `xpos = 0` and `xa = 0`. Each tick runs `xpos += xa/4`; if `xpos > 320`,
  clamp it, else `xa += 1`. The values are 0 at 3445, 40 at 3464, 45 at 3465 (first paint), 144
  at 3480 and 320 at 3497. Before 3445, `xpos = 0`, so the picture is just off the right edge.
- **Ripple** (3498–3547). It starts with ripple 0 and ripplep 8. Each tick:

  ```
  ripplep = ripplep > 1023 ? 1024 : ripplep·5/4
  xpos = 320 + SIN[ripple & 1023] / ripplep   (C division)
  ripple += ripplep + 100
  ```

  The values are 320, 333, 336, 332, 323, 317, 313, 315 at 3498–3505, and 320 from 3512.
- **Fade.** At 3498–3513 every palette entry, index 0 included, gets `+f`, with
  `f = 45 − 3(T − 3498)`, clamped at 63. So the background flashes grey with the picture. From
  3514 it is the plain palette.
- **Hold** from 3548 at `xpos` 320.
- This model reproduced the port's shift at all 103 ticks 3445–3547.

Classic uses integer `xpos` and nearest texels on the original's 320×400 grid. Smooth
interpolates `xpos` linearly between ticks (the ripple's ~11 Hz shake stays) and makes f
continuous. *Replaced:* it sampled the picture bicubically (Catmull-Rom), each of the 16 taps a
palette lookup plus the fade in 6-bit units, decoded to linear before weighting. Since 2026-11-13
it draws the decoded picture with `picture_pixels` (sharp-pixels spec §4.3), and since
2026-11-28 the bundled `troll` art (`assets/art/README.md`), which is larger than the picture,
so `picture_pixels` draws it filtered (`picture_sample`, de-ringed Catmull-Rom over its mips);
the fade's 6-bit offset goes on the art's display value. Without the art it is sharp pixels.

### 4.7 Rendering

The effect is one full-screen pass, `effects/techno/src/techno.wgsl`, drawn single-sample into
the target's `view` with a per-phase branch. Its resources:

- one uniform block a frame, written with `queue.write_buffer`, holding:
  - phase;
  - the reference-to-output transform;
  - the rings' parameters and their 8 + 8 colours (after fade and flash);
  - the wipe heights and its two colours;
  - the bars' 4 layers. Classic gets 11 × 4 integer corners per layer; smooth gets centre, h
    and v. The current block's 5 colours come with them;
  - the doit3 scroll σ;
  - the troll's σ, scale and fade, and the stage's share of light;
- a storage buffer: `SIN1024` (i32) and the troll palette;
- textures:
  - the d² lookup, `R8Uint` 1024×1024 (`rings::LUT_SIDE`);
  - `TROLL.UP`'s indices, `R8Uint` 320×400;
  - for smooth, the troll decoded by `srr-picture` (or the bundled `troll` art) and its stage,
    `Rgba8Unorm` 117×200.

Classic evaluates one sample a pixel, at the reference cell its centre falls in. Smooth takes
4 rotated-grid samples a pixel for rings, wipes and bars; the troll's filter (§4.6) is
already smooth. The heaviest case is classic bars: 44 quad tests a pixel. At 4K and 120 fps
that is well within the RTX 3090.

### 4.8 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks (k, n, g, j integer) | continuous |
| rings | lookup texture; `SIN1024` integer maths; 8-step palette | analytic `r^1.4/16`, `r/12`, `sin`; continuous shift; the second pass's tables read as ramps (§4.2); 4× AA |
| wobble power | 16-frame steps | continuous ramp |
| first-pass fade, flashes | `>> 8` integer | continuous |
| wipes | integer rows, per-tick flash; four columns in every shape | continuous fall and flash; in a portrait frame four strips across, the first at the top (§4.5) |
| bars | integer corners, cell-centre test | analytic strips, 4× AA, interpolated motion |
| beat pulse | 16 whole blocks | continuous decay, interpolated colour |
| doit3 scroll | integer, with the CRTC lag jitter | interpolated, no jitter |
| troll | nearest, integer `xpos`, 16 fade steps; the picture's black border, its edge rows repeated in 9:16 | the `troll` art, filtered (without it, its own pixels, sharp); interpolated `xpos`, continuous fade; the painting on its stage (§4.6) |

### 4.9 Out of scope

- The port's frame 259 (TC1). The clipper's column-319 artefacts and the DDA's edge pixels.
  The original's 320×200 clip of the boxes, which recomposition replaces.
- The block-2 start (the 17-tick gate wait at 18:55), and continuing TUNNELI's music. There is
  no demo timeline yet. (Since 2026-11-29 there is: the whole demo plays TECHNO's own run where
  stretch 2's continuing song matches TECHNO's: demo-sequence spec §2.)
- The dead paths in `docs/fidelity/techno.md` §7, and ESC inside the part (the player handles
  ESC).
- HDR, bloom and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/techno`):
  - the ring formulas against `PIC.EGA` and `CIRCLE2.EGA`, over all 64,000 pixels each;
  - the lookup texture's agreement with the f64 formula;
  - the second pass's parameters at 600 and 1000;
  - classic indices against the port at 8 points of ticks 100, 600 and 1000, and all 64,000
    indices at 600 and 1000 against the SHA-256 of the port's `.idx` dumps;
  - the troll's 9:16 scale;
  - colours: the first-pass fade at 130, 131, 161, 162, the flash at 1247, the wipe at 1305;
  - stripe motion, the corner example, the schedule at 1480, 1864, 2750, layer counts at chosen
    pixels, the pulse, the scroll offsets, the troll pan and ripple;
  - `Timeline::at` at the §3 boundaries.
- **Music** (`srr-music`): the §3.2 anchors, the two `musplus` facts, and the 65 beats.
- **Golden images:** ticks 100, 1000, 1248, 1320, 1480, 2750, 3370 and 3505, at 320×180 and
  180×320, in both styles: 32 PNGs.
  - Golden-free assertions:
    - black at 1 and 3420;
    - white at 200 and 1280;
    - classic at 1600×1200 (5 × 6 output pixels per original pixel), at ticks 100 and 1000:
      every cell's centre equals the CPU classic colour within 1/255;
    - classic troll at 1600×1200 (5 × 3 per pixel) at 3600: every cell equals its palette
      colour;
    - smooth troll at rest in 16:9, 4:3, 1:1 and 9:16, in the flash (3498) and in the pan
      (3480): every pixel outside the painting's box is the stage's CPU value
      (`Stage::display`) and at most a fifth of full brightness without the flash, and every
      pixel inside one painted pixel is its palette colour, up to the pixels beside the edge.
  - Every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
- **Export:** the registry entry exports like any other; no new export test.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.
