# Second Reality Remastered: LNS&ZOOM

Date: 2026-11-02. Status: implemented (branch `remaster-lnszoom`, 2026-11-02). Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface, §3 time, music and output, §5 testing, §6 rules). Nothing here changes the
foundation. Outside the new effect, the changes are a new constant, `srr_music::LNSZOOM_START`,
the registry entry, the root and `bins/remastered` `Cargo.toml` files, the README and
`assets/PROVENANCE.md`.

## 1. Intent

LNS&ZOOM is the bald demon face. It opens from a diagonal seam. A glass ball drops onto it, bounces
three more times, magnifying and tinting what is under it, and falls out through the bottom. Then
the face flashes white and starts to spin and zoom: in close, far out until it tiles the screen,
back in through a single texel, and out again while the picture fades to white. The original
credits it as `Lens (PSI)` + `Rotazoomer (PSI)`.

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- a resemblance to the original, with creative liberties allowed;
- the effect is a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run being remastered is the port's `--part lnszoom` run**: MUSIC1 from order 45 with the
  port's 490-poll entry pre-roll. Every tick below is that run's dump index. It needs no
  `Start::skip`, because its start is measured against the original's own trace (§3.1, ruling
  LZ1).
- **The face is the original picture, used as a texture.** The part is an algorithmic effect over
  one picture, `LENS.EXB` (the source tree's copy, as the port uses; A25). Classic shows its
  pixels. Smooth filters it (Catmull–Rom, mip-mapped) and applies the palette effects after
  filtering.
- **Classic is the port's frame, exactly.** At whole tick T, classic's 320×200 index frame and
  its palette are the port's (§4.2–§4.6). It holds each whole tick (ruling LZ6).
- **Smooth's ball is a ray-traced glass sphere** (ruling LZ2). Its refractive index is fitted to
  the original's centre magnification. The original's tint arithmetic is kept, and a highlight
  and a Fresnel rim are added.
- **Smooth's motion is the original's simulations, unrounded.** `LENS.EXP` holds two recorded
  paths. Both are exactly the `SAVEPATH` simulations in `LENS/MAIN.C`, run one step a frame and
  truncated to integers (measured: 0 mismatches over 715 and 2,000 frames). Smooth runs the
  simulations without the truncation and interpolates between frames (ruling LZ3).
- **Recomposition** keeps the original's 4:3 frame in the middle of every shape. In the face
  phases smooth shows the picture whole, with its own black border, on the same black (2026-11-19,
  at the reviewer's note "Leave the black border on the image", which withdrew rulings LZ7 and LZ8 for smooth); classic extends the
  picture's painted edge over the output outside the frame (ruling LZ9). The rotozoomer tiles
  the whole output (ruling LZ4).

### Success criteria

1. `remastered --part lnszoom` plays LNS&ZOOM with its music, live, at any refresh rate,
   landscape or portrait. `--style classic` and `--style smooth` both work.
2. `--part lnszoom --export out.mp4 --size 3840x2160 --fps 120` writes the whole part
   deterministically, and so does `--size 2160x3840`. The part is 3,196 ticks (45.60 s).
3. Every event in §3 lands on its tick. In `classic`, the 320×200 index frame hashes (SHA-256) to
   the port's `.idx` dump at every tested tick, and its RGB to the port's `.rgb`.
4. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/lnszoom.rs`: `build_palette`, `build_fades`,
  `build_rotpic`, `build_rotpic90`, `build_firfade`, `wipe`, `draw_lens`, `dorow`, `dorow2`,
  `dorow3`, `displacements`, `rotate`, and `frame` (the phases and the palette uploads);
- `SecondRealityRust/wiki/LNS-ZOOM.md` and `docs/fidelity/lnszoom.md` (the timeline, the tables,
  the preserved bugs);
- the original source: `upstream/SecondReality/LENS/MAIN.C` (the acts and both `SAVEPATH`
  simulations), `ASM.ASM` (the blitters and `rotate`), `CALC.C` (the lens tables' generator) and
  `LENS.U` (the four-colour lens mask `CALC.C` reads);
- the assets, copied byte for byte from the port's `assets/LENS/`:

| file | bytes | SHA-256 |
|---|---|---|
| `LENS.EX0` | 215 | `ab4e2ac886fd12bce80d6d5aa897d98b946b9f22485ba823d9ecba4595bcd4c3` |
| `LENS.EX1` | 19,588 | `dec0520aa182b7fffc2af9d346af363d63c1a83f740828522a8595dbe7989bbb` |
| `LENS.EX2` | 6,860 | `0fedf56cb2884a8856b1dbd711ba7051e7b8a608124776144bd48343837d9996` |
| `LENS.EX3` | 1,538 | `fe06ed50dfc9a44f157eb9db116561596336155f01c18f1ba8d4968984ebf9db` |
| `LENS.EX4` | 6,252 | `f7a480dc71739f44adf559ef348f976ceb7ab623241d5cd4432902220d7c29f5` |
| `LENS.EXB` | 64,784 | `4f76b23b3931ee15b4b348978bb5b51794a0137de76b6f40ea7d8644f1b267dc` |
| `LENS.EXP` | 18,864 | `052882cb6f6663782e7cb8c09fadc0f0fdc1cfdb5e8c9ac73762f43dacb7bdc2` |

`FILLER`, `LENS.U` and the `.LBM` files are not copied: the remaster reads none of them.

## 3. Timeline and music

Tick T is the port's `--part lnszoom` frame index T. All rows were **measured on 2026-11-02** from
the port's release binary:

```
secondreality --part lnszoom --headless --no-audio --dump-frames … --positions …
```

The measurements came from its per-tick CSV, its dumped `.idx`/`.rgb` frames, and a Python model
of the port's `frame`. That model reproduces **every** dumped tick 0–3199, index and RGB, with
0 differing bytes (all 3,200 ticks were dumped and compared).

| tick | event | how it is known |
|---|---|---|
| 0 | black. The first gate (`musplus ≥ −6`) passes at once: 45:59 is −5 | measured: frame 0 all index 0 |
| 1–33 | **the wipe**, wipe frame n = T. The face opens from a diagonal seam | measured: 1,053 px at 1, 2,177 at 2; model exact |
| 34–473 | the whole face. The wipe loop runs to 300 frames but has nothing left to draw; the lens gate waits for 48:44 | measured: 34 is the first frame equal to the picture; 300 and 473 identical |
| 473 | 48:44 first published (`musplus` −20): the gate passes | measured: CSV |
| 474–1188 | **the lens**, path frame f = T − 474 (0–714). The ball enters from the top (44 lens pixels at 474) | measured |
| 474–507 | the glass is the tint only (fade2 block 0, f 0–33) | derived from `MAIN.C:146-151`; RGB exact |
| 508–568 | the face shows through the glass: fade2 block `(f − 32) div 2`, 1–31 | RGB exact at 500, 505, 530, 560 |
| 559, 716, 858, 985 | the four floor bounces (sim frames 85, 242, 384, 511) | the simulation, which equals `LENS.EXP` |
| 665, 863, 1061 | the side walls (sim frames 191, 389, 587) | the same |
| 1074 | sim frame 600: the floor opens and the ball falls through | `MAIN.C:162` |
| 1140 | the last lens pixels (79) | measured |
| 1141–1194 | the plain face (the last lens draws are off screen, then the 5-frame hold, then the rotation setup) | measured: 1141 hashes like 300 |
| 1195 | black: `inittwk` clears the screen and the palette | measured |
| 1196–3195 | **the rotozoomer**, path frame k = T − 1196 (0–1999) | measured: 0 differing px at 13 dumped ticks |
| 1196–1210 | the flash: entries 0–63 get `+5·(14 − k)`, clamped at 63. 1196 and 1197 are all white, 1210 is normal | measured: RGB |
| about 1400 (k 200) | the closest zoom of the first descent, 0.41 texels a sample | the simulation |
| 2896 (k 1700) | the farthest zoom, 14.7 texels a sample: the face tiles the screen | the simulation |
| 3054–3057 | the zoom passes through zero: the whole screen is one texel (black) | measured: one index at each |
| 3068 | the fade's block 0 (no change). The whitening starts at 3069 | measured: RGB min 4 at 3069 |
| 3193 | all white (fade block 63) | measured |
| 3195 | the 2,000th frame; the part sets the white palette and ends | measured: CSV, held from 3195 |

The effect lasts **3,196 ticks** (45.60 s). After that, its last frame (white) holds. PLZPART,
which follows in the demo, starts with its own fade from white.

### 3.1 What the demo plays, and the music Start

**The port's `--part` run** seeks MUSIC1 to order 45 (`music_for_part("lnszoom")`), and the part's
`init` polls 490 more times on a fresh start (`MUSIC_PRE_ROLL`). The port fitted that pre-roll to
the original's block-3 trace (`reference/music/second3`). That trace resets `zframe` (the part's
`setmframe(0)`) at boot 2,452, at 45:59: the `--part` run's tick 0. The `--part` run follows the
trace within ±2 ticks: its row changes fall 0 to +2 ticks after the trace's (45:60 at 5 against
4, 48:45 at 478 against 477, 52:31 at 1197 against 1195, 60:45 at 3194 against 3193), and the
gate's 48:44 is exact at 473 (boot 2,925; `docs/fidelity/lnszoom.md` §7.1). Under that mapping two
of the five reference keyframes are exact and the other three differ only by the picture asset
(A25).

**The port's block 3** (`--block 3 --headless --positions`) starts LNS&ZOOM at block index 2,044,
already at 45:61, which the `--part` run reaches only at tick 13. Its music is the `--part` music
12 to 13 ticks later: 47:0 is first at block 2,068 (LNS tick 24) against `--part` tick 37. Its
lens gate passes 12 ticks earlier (first lens frame at block 2,506, LNS tick 462, against 474),
its last rotozoomer frame is block 5,227 (LNS 3,183), and PLZPART starts at 5,228. So the port's
block-3 chain reaches the part 12–13 ticks late against the music. (The full run's `lnszoom`
seam is +14, `APPROXIMATIONS.md` A53's `FULLRUN_SEAMS`: original 18,656, port 18,670, a residual
A53 does not attribute to the loader.) The `--part` run is the original's alignment within ±2
ticks, and no `skip` is needed (ruling LZ1).

- `LNSZOOM_START = Start { song: "MUSIC1", order: 45, skip: 0, pre_roll: 490, tick_offset: <found> }`.
- `tick_offset` is found the PLZPART way: search 480..=500 for the one value under which every
  anchor holds. Expect 491 (pre-roll + 1, as PLZPART's 8 → 9 and TECHNO's 255 → 256).
- The pre-roll exceeds the player's 0.2 s ring (about 14 polls), as TECHNO's does: draining right
  after `Music::new` yields `ring_capacity()` samples.

Anchors: effect tick, then the published (order, row). Each pair is the last tick of one row and
the first of the next. Order 46 is skipped by the song's order list.

| effect tick | published | | effect tick | published |
|---|---|---|---|---|
| 4 | (45, 59) | | 472 | (48, 43) |
| 5 | (45, 60), first | | 473 | (48, 44), first: the lens gate |
| 36 | (45, 63) | | 3193 | (60, 44) |
| 37 | (47, 0), first | | 3194 | (60, 45), first |

Also asserted:

- `musplus` is −5 at tick 0 (port `the_entry_pre_roll_lands_the_reference_position_at_tick_zero`);
- `musplus` is below −20 at tick 472 and exactly −20 at 473 (`MAIN.C:380`'s gate);
- `musplus` is at most −4 at every tick 1196–3195, so the rotozoomer's music break
  (`MAIN.C:213`) never fires and the 2,000-frame count ends the part.

The remaster reads no music at run time; these tests tie its fixed ticks to the player.

## 4. LNS&ZOOM remastered

### 4.1 The data

- **The picture.** `LENS.EXB` is an Origin `Uh1` file: a 16-byte header (width 320 and height
  200 at bytes 4 and 6), a 768-byte 6-bit palette at 16, and 64,000 index bytes at 784. The
  pixels use indices 0–63 only (64 distinct). Columns 0 and 319 and rows 0 and 199 are all 0
  (black); the painted area is x 47–282, y 6–189.
- **`back`** is 65,536 bytes: the picture, then `MAIN.C:302`'s copy of its last 1,536 bytes
  (all 0) at 64,000. The lens tables' 16-bit addresses reach into it.
- **The palette** `P` is the file's 256 entries, with entries 64–255 replaced by three tinted
  copies of 0–63: bank i (1–3) is `min(63, P[e] + t_i)` per channel, with `LENS.EX0`'s triples
  t1 = (0, 5, 15), t2 = (0, 7, 26), t3 = (0, 9, 37).
- **The lens tables** `LENS.EX1..4`: 116 drawn rows of `{u16 data_offset, u16 count}`, data from
  byte 480 (the port's `lens_row`/`lens_word`). `LENS.EX0` declares the lens 152×116.
- **The paths** in `LENS.EXP`: word 1 is 1,430 (`pathdata1`'s int count). `pathdata1` is 715
  `(x, y)` int pairs at byte 4, and `pathdata2` 2,000 `(x, y, xa, ya)` quadruples at byte 2,864.
- **`rotpic`** is 256×256: `rotpic[x + 256y] = back[x + 32 + 320a]`, `a = y·10 div 11 − 18`, and
  row 0 where a is outside 0–199. Rows 0–19 and 240–255 are therefore black, and the painted
  columns fall inside, so the tile's edges are black and it wraps seamlessly. **`rotpic90`** is
  `rotpic90[x + 256y] = rotpic[y + 256(255 − x)]`.

### 4.2 The wipe (ticks 1–33)

The source moves two edges along each row, six steps a frame, in 1/64-pixel fixed point, and
copies the picture pixel under each edge (`MAIN.C:96-130`). For row b (0–199):

```
f0  = 170·64 + (100 − b)·50                 (the seam: x 248 at row 0, 92 at row 199)
a1  = (19 + b div 5 + 4) & ~7                (16..56, rightward)
a2  = (−(19 + (199 − b) div 5 + 4)) & ~7     (−64..−24, leftward)
```

An edge moves at most one pixel a step, so it leaves no gap. **Closed form:** after n frames,
row b shows the picture at x in `[(f0 + (6n − 1)·a2) >> 6, (f0 + (6n − 1)·a1) >> 6]` (arithmetic
shifts, clipped to 0–319), and black elsewhere. Classic uses n = T. The source's edges also run
past the row's ends into the neighbouring rows, but those writes copy only pixels that are already
equal (the model with and without them gives identical frames at every tick). From n = 34 the
whole picture is shown.

**Smooth** uses the continuous form at s ticks: row b's span is
`[x0 + (6s − 1)·a2/64, x0 + (6s − 1)·a1/64 + 1)` with `x0 = f0/64`. Classic's integer bounds
are the floors of these ends, so the two match at whole ticks within one pixel. The span is empty
at s = 0, because `(a1 + |a2|)/64 > 1` makes its start lie past its end. The per-row speeds keep the original's five speed bands, which give
the edges their jogs. The edges are anti-aliased over one output pixel, and the row of a sample is
its continuous row coordinate's row. The face is whole from s = 34.

### 4.3 The lens (ticks 474–1188)

**The path.** `MAIN.C:155-168`'s simulation, which `LENS.EXP` records exactly:

```
x = 65·64, y = −50·64, xa = ya = 64, first = true          (1/64-pixel units)
each frame f = 0, 1, …:
    record (x div 64, y div 64)                             (C division: toward zero)
    x += xa;  y += ya
    if x > 256·64 or x < 60·64:  xa = −xa
    if y > 150·64 and f < 600:
        y −= ya
        ya = first ? −(ya·2 div 3) : −(ya·9 div 10);  first = false
    ya += 2
```

Measured: the recorded pairs equal `pathdata1` at all 715 frames. Classic reads `pathdata1`.
Smooth runs the state and uses `(x/64, y/64)` unrounded, interpolated linearly between frame
⌊f⌋ and ⌊f⌋ + 1, so the bounces stay sharp.

**Classic** draws the port's `draw_lens(x, y)` over a clean copy of `back` each frame. The source
never clears; its ring table (`LENS.EX4`) restores the picture under the previous frame's ball.
Measured: the port's frame equals "picture + one `draw_lens`" at all 715 lens frames (0 stale
pixels), so the clean draw is exact. `draw_lens` (`MAIN.C:49-76`) walks the 58 top rows down from
`u1 = (x − 76) + 320(y − 58)` and the 58 bottom rows up from `u2 = (x − 76) + 320(y + 57)`,
skipping a row whose u is outside 0–64,000. Per row, at `u & 0xffff`:

- `dorow` (EX1, count ≥ 4): `video[base + i] = back[base + offset_i] | 0x40`;
- `dorow2` (EX2 with `| 0x80`, then EX3 with `| 0xC0`): `video[base + dest_i] = back[base + src_i] | or`;
- `dorow3` (EX4): `video[base + o_i] = back[base + o_i]`;

with `base = u + data[0]` and every address 16-bit wrapping. A full ball is 9,451 lens pixels
(indices ≥ 64), the mask's colours 1–3.

**The palette over the lens** (`MAIN.C:146-151`). At lens frame f < 96, entries 64–255 are fade2
block `a = max(0, (f − 32) div 2)` (C division), which is
`P[e] − P[e mod 64]·(31 − a) div 31` per channel. Block 0 is the tint alone, so over black or
anywhere the glass is a plain blue disc; block 31 is `P`. From f = 94 the glass shows the face
plus its tint.

**Smooth: a glass sphere** (ruling LZ2). Reference units (§4.7), y down, z toward the viewer.

- Centre: `C = (X + 1.5, 1.2·(Y + 1.5))`, with (X, Y) the smooth path. The +1.5 puts the centre on
  the centroid of the mask's glass pixels, which is (77.0, 59.0) in the mask's coordinates
  against `draw_lens`'s (76, 58), plus half a pixel to the pixel centre.
- Radius `R = 60` units. The mask's glass reaches ρ = 59.7 in `CALC.C`'s (x, 9y/8) metric, which
  is 59.7 units across and 63.7 tall in reference units; the sphere is round.
- The ball rests on the picture: its centre is R in front of the picture plane z = −R.
- **Refraction.** For a pixel at distance ρ < R from C, the view ray (0, 0, −1) enters at height
  `h = √(R² − ρ²)` with normal `N = (d, h)/R`. It refracts with η = 1/n, crosses to the far
  side, refracts out with η = n, and meets the picture plane at S. The face is sampled at S. With
  **n = 1.235** the centre's gain is 0.619, which is `CALC.C`'s `250 / (59² + 50²)^0.69` = 0.619
  (1.61× magnification). The mapped radius peaks at 24.7 units for ρ = 50.3 (0.84 R). Beyond it
  the image folds over, which is a real ball's inverted rim (the original's table compresses
  smoothly to the outside instead).
- **The tint**, in 6-bit display units on the refracted face sample p:
  `g = min(63, p + t) − p·(1 − φ)`, per channel, then decoded. φ = `clamp((f − 32)/62, 0, 1)` is
  the continuous fade2 block a/31. The tint is
  `t = t1 + (t2 − t1)·rim + (t3 − t1)·spot`, with
  `rim = smoothstep(0.65, 0.98, ρ/R)` (the original's crescents lie at ρ 39–60) and
  `spot = max(0, N·H)^60`. H is the unit normal at the original's highlight spot, whose pixels'
  centroid is (+40.7, −21.7) from the lens centre: `H = normalize(0.68, −0.43, 0.59)`, right and
  up.
- **Added light**, in linear: a white glint `0.8·max(0, N·H)^400`, and a Fresnel rim
  `0.25·F(cos θ)·(0.6, 0.7, 1.0)`, with Schlick's F, F0 = ((n − 1)/(n + 1))² = 0.011 and
  cos θ = h/R.
- **Edges.** The ball's coverage is `clamp((R − ρ)/p + ½, 0, 1)`, with p one output pixel in
  units. It mixes the glass over the plain face. In every shape the ball is drawn whole, outside
  the picture too (it is visible only in 9:16, above and below the picture). Its effect is
  multiplied by `clamp(f/16, 0, 1)`, so in 9:16 it fades in over 16 ticks instead of appearing
  whole above the picture (ruling LZ4). The ball is drawn for f in [0, 715); in 9:16 it leaves the
  bottom at about f 704.

### 4.4 The hand-over (ticks 1189–1195)

1189–1193 is the source's five-frame hold, and 1194 the rotation of `rotpic90`: the plain face.
1195 is black: `inittwk` clears video memory and the DAC (the `setpalarea` just before it is
erased at once, `lnszoom.md` §5). Both styles show the face through 1194, black at 1195, and the
rotozoomer from 1196.

### 4.5 The rotozoomer (ticks 1196–3195)

**Classic** is the port's `rotate(k)`, k = T − 1196, with `(x, y, xa, ya) = pathdata2[k]`:

- `xpos = x << 16`, `ypos = y << 16`, `xadd = xa << 6`, `yadd = ya << 6` (texels in 16.16).
- If `|xadd| > |yadd|`, the source swaps to `rotpic90`:
  `(xadd, yadd) = (−yadd, xadd)` and `(xpos, ypos) = (−ypos, xpos)`.
- The in-row displacement of sample n (0–159) is
  `d(n) = (((n+1)·(−xadd) >> 16) & 255) << 8 | (((n+1)·yadd >> 16) & 255)`, in i64 with
  arithmetic shifts. This closed form equals the source's carry-chained accumulator (checked over
  every 7th frame of the path: identical).
- The row step is scaled by the aspect after the table: `xrow = 307·xadd >> 8`,
  `yrow = 307·yadd >> 8`. Row r (0–99) starts at
  `base(r) = ((ypos + (r+1)·yrow) >> 16 & 255) << 8 | ((xpos + (r+1)·xrow) >> 16 & 255)`.
- Sample (n, r) is `tex[(base(r) + d(n)) & 0xffff]`. The 16-bit add carries a u overflow into v:
  a one-texel seam the port keeps. It fills pixels x 2n, 2n+1 on rows 2r, 2r+1.

**Classic in recomposed shapes** extends the same integer walk to any sample: pixel (X, Y) of
the extended grid (any integers) is sample `(n, r) = (X div_euclid 2, Y div_euclid 2)`. Inside
0–319 × 0–199 this is the port's frame.

**The path.** `MAIN.C:216-247`'s simulation, in f64, which `LENS.EXP` records exactly:

```
d1 = 0, d2 = 0.00007654321, d3 = 0, scale = 2, scalea = −0.01
each frame k = 0, 1, …:
    x  = trunc(70·sin d1 − 30);    y  = trunc(70·cos d1 + 60);    d1 −= 0.005
    xa = trunc(−1024·sin(d2)·scale);  ya = trunc(1024·cos(d2)·scale)
    x −= xa div 16;  y −= ya div 16                    (C division)
    d2 += d3
    record (x, y, xa, ya)
    scale += scalea
    if k > 25 and d3 < 0.02:  d3 += 0.00005
    if k < 270:        if scale < 0.9 and scalea < 1:  scalea += 0.0001
    else if k < 400:   if scalea > 0.001:  scalea −= 0.0001
    else if k > 1600:  if scalea > −0.1:   scalea −= 0.001
    else if k > 1100:  scalea += 0.000001·min(k − 900, 100)   (when scalea < 256)
```

Measured: equal to `pathdata2` at all 2,000 frames. The closest a truncated value comes to an
integer, other than exact integers, is 1.7·10⁻⁶ (k 1,885), so ulp-level differences in `sin`
between platforms cannot change a record. Classic reads `pathdata2`. The zoom `|scale|` goes 2 →
0.41 (k 200) → 1.0 (k 552) → 14.7 (k 1,700) → through 0 (k ≈ 1,860, sign flip) → 14.0 (k 1,999).
The spin d2 accelerates to 0.02 rad a frame.

**Smooth** (ruling LZ5):

- The state `(d1, d2, scale)` at k (before the k-th record's truncation) is interpolated
  linearly between frames ⌊k⌋ and ⌊k⌋ + 1. Then, unrounded:
  `XA = −1024·sin(d2)·scale`, `YA = 1024·cos(d2)·scale`,
  `Xp = 70·sin d1 − 30 − XA/16`, `Yp = 70·cos d1 + 60 − YA/16`.
- A reference position (px, py), in pixels and rows of the original frame (continuous, unbounded),
  samples `rotpic` at

  ```
  U = Xp + ((py + 1)/2)·XA·(307/256)/1024 + ((px + 1)/2)·YA/1024
  V = Yp + ((py + 1)/2)·YA·(307/256)/1024 − ((px + 1)/2)·XA/1024
  ```

  in texels, at normalized `(U/256, V/256)` with repeat addressing. At whole frames, in the 4:3
  frame and at sample centres (px = 2n + 1, py = 2r + 1), this is classic's walk without the
  floors. It differs from the texel classic picks by at most 3 texels on each axis (the path's truncation of x,
  y, xa and ya, the floors, and `rotpic90`'s one-texel offset).
- Not kept: the `rotpic90` branch (it equals `rotpic` turned, one texel off), the carry seam, and
  the 2×2 sample blocks.

**Smooth's tilted floor** (built on 2026-11-20 as the experiment `lnszoom-tilt`; the reviewer
approved the look on 2026-11-26, and since then it is smooth's rotozoomer, with no switch: the
name `lnszoom-tilt` is gone). Classic is the flat walk above, unchanged.
`effects/lnszoom/src/tilt.rs`, `lnszoom.wgsl` `rotozoom_tilt`:

- The plane tilts by φ(k) about the frame's centre row (y_h = 120 units), viewer distance D:
  with d = r − (160, y_h), `w = D + d.y·tan φ`, `z = D / max(w, D/64)`,
  `p = (160, y_h) + z·(d.x, d.y / cos φ)`; p maps through `smooth_uv` as above. The centre row
  keeps today's scale.
- φ(k): 0 until k 264, 50° by k 522, +8° over k 1040–1299, back to 0 over k 1557–1816, each
  change a smoothstep over one order (the first ticks of MUSIC1's orders 54–60, tested against
  the music). So k < 264 and k ≥ 1816 draw the flat path, byte-identical.
- D puts the horizon at 58° a fraction f of the frame's height from its top: f = 0.05 up to 4:3,
  easing (smoothstep over height/width 0.75–1.5) to 0.28 in 9:16.
- Light: `exp(−0.35·max(z − 1, 0))` (fog to black) times the horizon's coverage
  `clamp(w / (tan φ · units_per_px) + 0.5, 0, 1)`. Then the flash and whitening as above.
- Sampling: `picture_pixels` with the footprint from the hardware derivatives of the unwrapped
  texel position and the level `picture_pixels_lod` (the larger axis), as the lens.

### 4.6 Colours

All palette values are 6-bit display values: divide by 63, then decode sRGB to linear (PLZPART
ruling R12). The port's dumps convert 6 to 8 bits as `round(v·255/63)`, which matters only when
comparing with them.

**Classic's palette at whole tick T** (every entry, 256 × 3):

| ticks | palette |
|---|---|
| 0–473 | `P` (with the tint banks) |
| 474–1194 | `P`, with entries 64–255 from fade2 block `max(0, (min(f, 95) − 32) div 2)`, f = T − 474; `P` again from 1189 |
| 1195 | all black |
| 1196–3194 | entries 64–255 black (unused); entries 0–63: `min(63, P + 5·(14 − k))` for k ≤ 14; then `P`; from k 1,872, fade block `a = min(63, (k − 1871) div 2)`: `(P·(63 − a) + 63a) div 63` |
| 3195 on | all 63 (white) |

The tick-1196 flash is the second white step (+70): the first (+75) is the upload `inittwk`
erases.

**Smooth's colour effects**, applied in display units to the filtered colour and then decoded:

- the lens tint and fade φ (§4.3);
- the flash: `min(63, c + 5·max(0, 14 − k))`, k continuous;
- the whitening: `a = clamp((k − 1871)/2, 0, 63)`, `c·(63 − a)/63 + a`;
- white from k = 1999.

At whole ticks these equal classic's integers before the truncations, within one 6-bit unit.

### 4.7 Screen and recomposition

- **The reference frame.** Mode 13h is 320×200 shown at 4:3, so a row is 1.2 pixel-widths tall.
  The reference frame is 320 × 240 square units, and pixel (X, Y) is the cell
  [X, X+1) × [1.2Y, 1.2Y+1.2).
- **Every shape** shows `fit_inside(320, 240)`, centred on (160, 120): 16:9 is 426.7 × 240 units
  (53.3 more on each side), 9:16 is 320 × 568.9 (164.4 more above and below). One mapping is used
  for all phases, so the face keeps its size through the hand-over to the rotozoomer.
- **The face phases** (wipe, face, lens; ticks 0–1194). The picture's own border is index 0,
  black: columns 0–46 and 283–319, rows 0–5 and 190–199 (the painted bounds are the first and
  last rows and columns that are not all index 0: x 47–282, y 6–189).
  - **Smooth** shows the picture whole (2026-11-19: "Leave the black border on
    the image. Same for all static images"). The painted area keeps its black border, and the
    frame beyond the picture is the same black: the picture is a cut-out on its own black
    background, which continues (LOGOS's rule BL3), so no edge shows and there is nothing for
    a stage to light. Nothing of the painted edge is repeated: the stones on columns 47 and
    282 end where the painting ends, as on the original's screen. The wipe mask is evaluated
    at the picture position (beyond the picture's rows, at the nearest row). The ball is drawn
    whole over it (§4.3), and its refracted samples read the same picture.
    - Before, smooth clamped its coordinates to the painted bounds (rulings LZ7, LZ8), which
      smeared the painted edge over the border and on to the frame's edge: the stones became
      pipes to the sides, row 189's neck two bars down a portrait frame.
  - **Classic** is exactly the original inside 0–319 × 0–199 (so the port's hashes and the 4:3
    output are unchanged, black margins included) and extends the painted edge outside it: cell
    (X, Y) outside the frame shows the cell (clamp(X, 47, 282), clamp(Y, 6, 189)). In the wipe it
    reads the wipe's frame there, so the extension is revealed with its edge; in the lens phase it
    reads the picture (`back`), not the composited frame, so classic's lens stays inside the
    picture, as on the original's screen (ruling LZ9).
- **The rotozoomer** fills every shape: classic by the extended integer walk, smooth by the
  continuous mapping, which is defined for any (px, py).
- Portrait is not rotated: the rotozoomer has no preferred axis, and the face is upright in the
  original.

### 4.8 Rendering

One full-screen pass, single-sample, straight into the target's resolved `view` (as TUNNELI
draws). It branches on a phase uniform.

- **Classic.** The CPU builds the index grid covering the output's reference extent (whole
  original pixels: up to 428 × 200 in 16:9, 320 × 476 in 9:16), and the 256-entry palette, for
  the whole tick. The grid is uploaded to an `R8Uint` texture (recreated when the framing
  changes) and the palette to a uniform array. The shader finds the output pixel's cell, fetches
  its index, and decodes `pal[index]/63`. One sample a pixel, aliased at native resolution: at
  4K a pixel is a 9 × 10.8-pixel block.
- **Smooth.** Two textures, built once in `prepare` from `P`'s entries 0–63 decoded to linear:
  the 320×200 picture and the 256×256 `rotpic`, both `Rgba16Float` with full mip chains (2×2 box
  filter in linear light). The picture is sampled where the output pixel falls, with a
  clamping sampler (its outermost rows and columns are black), and `rotpic` uses repeat. The
  picture texture is the picture itself, border included (2026-11-19; before, its border
  held the clamped painted edge, for LZ8). The shader samples them with Catmull–Rom (the 9-tap bilinear form) at a level of detail
  computed once a frame on the CPU, because both mappings are affine: the picture at
  `log2(units per output pixel)`, and `rotpic` at
  `log2(|(XA, YA)|/2048 · units per output pixel)`, both clamped at 0. It blends the two nearest
  levels. Over the lens, the refracted sample uses the picture's level. Per pixel, the cost is a
  ray-sphere test and at most 36 bilinear taps, under the ball's anti-aliased rim at a
  fractional level of detail (18 at level 0): the refracted sample and the face beneath it,
  9 taps a level each. Where the ball covers a pixel fully the shader skips the face beneath it,
  and off the ball it takes 18 (9 at level 0). Well within an RTX 3090 at 4K and ≥ 120 fps.
  (Since 2026-11-13 the 1× textures are drawn as sharp pixels, `picture_pixels`, handing over to
  this Catmull–Rom when minified: sharp-pixels spec §4.6, §4.7. The bundled art below is
  filtered.)
- The palette effects of §4.6 are uniforms.
- **With the `lens` art** (bundled since 2026-11-28; recipe in `assets/art/README.md`), smooth's
  picture texture is the art, filtered, and the ball's tint is the original's arithmetic on the
  art's display value. `rotpic` is built from the art at the art's scale
  (`textures::rotpic_from_art`, 1024 × 1024 for 4×): the original's crop and row mapping applied
  in the art's own rows, its edges the art's black border so it still repeats without a seam, its
  mips the CPU box chain. Without it the part would switch from the upscaled face to the
  original pixels at the flash. Through the ball the level of detail is measured in the art's own
  texels (`level_for` in `lnszoom.wgsl`), so the art is not sampled too fine where the ball's map
  minifies at its rim; `lod_rot` includes the art's scale. The 4× tile does not shimmer more on
  the tilted floor than the 1× one did (frame-to-frame change per depth band within 1 % of it at
  120 fps).

### 4.9 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks, held (70 Hz steps) | continuous |
| wipe | the original's spans per row | continuous edges with the original's per-row speeds, AA |
| face | the original pixels; its painted edge extended outside the frame | the `lens` art, filtered (§4.8; without it, its own pixels, sharp); whole, with its black border, on black |
| lens | `LENS.EX1..4` table blits at `pathdata1`'s whole pixels; clipped to the picture | ray-traced sphere (n 1.235) at the unrounded path, tint arithmetic, glint and Fresnel rim, AA edge; drawn whole |
| lens fade | fade2's 32 integer blocks | continuous φ |
| rotozoomer | `pathdata2`, integer walk, `rotpic90`, carry seam, 2×2 blocks, extended to the output; flat | the unrounded simulation, continuous mapping, filtered, wraps; the plane tilts into a fogged floor over k 264–1816 (§4.5) |
| flash and whitening | integer blocks per tick | continuous |

### 4.10 Out of scope

- The release's face picture (A25: the release differs from the source tree's `LENS.EXB` in
  2,058 forehead pixels; the port uses the tree's, and so does the remaster).
- The `a > 3` frame-skip clamp, `rotatez`, the Scroll Lock border timing and the music break
  (they never act in this run).
- `CALC.C`'s per-pixel random jitter: classic has it baked into the tables; smooth's sphere has
  none.
- HDR, bloom and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/lnszoom`):
  - the data of §4.1: the picture's 64 indices and black border, the triples, `P`'s tint banks at
    sample entries, the tables' rows drawn (EX1 103, EX2 102, EX3 43, EX4 116, as the port's
    `the_tables_are_bounded…` prints them in `lnszoom.md` §4), the paths' sizes, `rotpic` rows 0–19 black;
  - both simulations reproduce `LENS.EXP` at every frame;
  - the wipe's closed form: 0 at tick 0, 1,053 and 2,177 non-zero pixels at ticks 1 and 2, the
    whole picture from tick 34, and not at 33;
  - **classic against the port**: the 64,000-byte index frame hashes (SHA-256) to the port's
    `.idx` dumps at ticks 20, 300, 500, 530, 1000, 1140, 1141, 1196, 1500, 1748, 1860, 2448,
    3000, 3056, 3100 and 3193; and the RGB frame (indices through the palette, `round(v·255/63)`)
    to the port's `.rgb` at 500, 530, 1196, 1198, 3069 and 3193 (§5.1);
  - the extended grid equals the port frame inside the 4:3 window at ticks 1500 and 2448 in both
    recomposed shapes; outside the picture in the face phases (at 300, 500, 1000 and 1139) every
    classic cell is the picture clamped to the painted bounds, with no lens pixel, and not all
    black; in the wipe (tick 20) it is the wipe's frame at the clamped cell (LZ9);
  - smooth: the lens centre equals `pathdata1 + 1.5` within one pixel at whole frames; no jump
    over 0.5 units between s and s + 0.01 except at the bounces (floors 85, 242, 384, 511;
    walls 191, 389, 587), still under 1 there;
    the sphere's centre gain 0.619 ± 0.002, the fold at ρ 50.3 ± 0.5 with radius 24.7 ± 0.2; the
    rotozoomer's U and V each within 3 texels (per axis, on the 256 torus; the Euclidean distance
    reaches 3.24) of classic's texel at every sample of k 552 and 1,252; the colour functions against classic's at whole ticks within one unit.
- **Music** (`srr-music`): the §3.1 anchors, the `musplus` facts, and the ring overflow.
- **Golden images:** ticks 20, 530, 1000, 1500, 2448 and 3100, at 320×180 and 180×320, in both
  styles: 24 PNGs; and smooth only at 1896 and 2796 (the tilted floor; named
  `lnszoom-tilt-*` until 2026-11-26): 4 more. Smooth's 1500 and 2448 are tilted (1500 just starting, 2448 at
  58°).
  - The tilted floor (`tests/tilt.rs`): its uniforms differ from the flat mapping's only in the
    tilt's lanes and only while tilted; smooth at flat ticks equals the flat mapping byte for
    byte; classic at tilted ticks equals its CPU grid; no pop where the tilt starts and ends;
    the near floor is `rotpic`'s pixels where the CPU reference (`tilt::ground`) puts them, black
    above the horizon; the far floor darker than the near. The sharp-pixel check of the flat
    mapping (sharp-pixels §4.7) picks the widest flat tick (3024).
  - Golden-free assertions:
    - black at ticks 0 and 1195, all styles and shapes;
    - white (every channel ≥ 254) at 1196, 3195 and 4000;
    - classic at 1600×1200 (5 × 6 output pixels a pixel), ticks 1000 and 2448: every cell's
      centre, read back as 8-bit sRGB, equals `round(255·pal[index]/63)` of the CPU frame
      within 1/255;
    - smooth at 1600×1200, tick 300: the pixel at the centre of original pixel (160, 40), in the
      forehead's flat area (its 3×3 neighbourhood is indices 3–4), is within 6/255 of classic's;
    - smooth's black border (16:9, 4:3, 1:1 and 9:16; ticks 20, 300 and 1000): every output
      pixel outside the painted bounds, and not under the ball, is black;
    - classic's painted-edge extension in 9:16 (180×320, tick 300): every output pixel above
      the picture (row < 0) shows row 6's cells through the palette (within 1/255), and in at
      least one such column (x 266–276, the stone on row 6) it is not black (LZ9).
  - Every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
- **Export:** the registry entry exports like any other; no new export test.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.

### 5.1 The port's hashes (measured 2026-11-02)

| tick | `.idx` SHA-256 | `.rgb` SHA-256 |
|---|---|---|
| 20 | `df14901d8ff237e7d1b5e7b2b6b3277cc9fc3847ff40b1127bdad1dafe498f3a` | |
| 300 | `3e9096ad0f80064df39ddba41bb96a0dc643ffeb2ec23a126cd8413a34aab348` | |
| 500 | `5ff55fbc38c9141d2cac0597774059efb0d79b6ab791cb97c3ad16333db43f61` | `726a1b80433c33ee894c768780646c909e5afbcbff02ac28d2bccc84971c61cc` |
| 530 | `944ab44ad9f2143af40e7d36532961274f8409d43e31bea6bd0190ef1bb76859` | `304b3dd0047b21003b65a994b9697ecefd951e87699e4315c9f6876bf92895e0` |
| 1000 | `597de43a185c4e04a6992bd5180148e5efe40850c8aa088ac57f93bc8235cc16` | |
| 1140 | `5167a8fb47b2352a5d0672614e2dc9d6822f4a2fabe9533455f0844f4cc3c315` | |
| 1141 | `3e9096ad…aab348` (equal to 300) | |
| 1196 | `18a95ad8f79a5c5fd69593764488a43c6ed3c7515f8789e271813fa417997908` | `20f3d62fced3ac8938933a1f3aca1dbe92b058808f88bdea2937ce5d788f9df8` |
| 1198 | | `40351bd1402737c227e1329825e74b9ab4333cbc7ac2cd6d242feb6ab6dcad68` |
| 1500 | `e474515006301f72b1465d797c2e6ebabb9c8892c8185f9321aa5e8b92820726` | |
| 1748 | `f763ef1a6d7cb89bf38627afc1a12046d12cc4e71e06e6fdbea2f18d86e109d5` | |
| 1860 | `11042d5abaddd88adf4c07df6834db16addd1abcbc2a4852445d67c0cc5a51d7` | |
| 2448 | `73db1821a5b9a2fc904df49a98730e2dc1f04c1f42ac8220f66c0b0911a8e5bf` | |
| 3000 | `72cac98a76fe034e7275464d96a3b4e5e7a99dc47faa84eb04ec31c78fb71dfa` | |
| 3056 | `4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74` (all 0) | |
| 3069 | | `65d2d41d33644f78533383a5ccec39f9edba9f19912e484ff1246fbedf67f841` |
| 3100 | `5815021a06552328f672296742cb9ce8f1c5632b2b489f3de0b30854e1c51264` | |
| 3193 | `539421148beadd36a7c614cecb009dee0e8416759756825c6719b5eaecdf8e5e` | `20f3d62f…8f9df8` (all white, equal to 1196) |

## 6. Rulings

- **LZ1.** No `Start::skip`: the original's block-3 trace resets `zframe` at boot 2,452, at
  45:59, the `--part` run's tick 0, and the `--part` run follows the trace within ±2 ticks. The
  port's block-3 chain reaches the part 12–13 ticks late against the music (the full run's seam is
  +14, a residual A53 does not attribute to the loader). Cost if wrong: the
  remaster's music is 13 ticks (0.19 s) off a future demo-timeline seam.
- **LZ2.** Smooth's lens is a ray-traced sphere (n 1.235, fitted to the original's centre
  magnification), not `CALC.C`'s table map. Its rim folds the image over where the original's
  compresses it smoothly. The tint arithmetic is the original's, with its crescents turned into a
  symmetric rim band, its spot into a specular lobe, and an added glint and Fresnel rim.
  Alternative if rejected: `CALC.C`'s `lenscalc` without jitter as the refraction, with the same
  shading. Cost if wrong: look only.
- **LZ3.** Smooth runs the two `SAVEPATH` simulations unrounded (they regenerate `LENS.EXP`
  exactly when truncated), so its ball and camera move without the recording's one-pixel and
  one-texel jitter. Classic reads `LENS.EXP`. Cost if wrong: none visible.
- **LZ4.** Recomposition is `fit_inside(320, 240)` for every phase. In the face phases classic
  fills the output by edge extension (LZ9) and smooth shows the picture on its own black
  (2026-11-19). The rotozoomer tiles the whole output in both styles.
  Classic's lens stays inside the picture. Smooth draws the whole ball, fading its effect in over its first 16 ticks,
  which shows only in 9:16. Cost if wrong: a small face in 9:16 (320 of 569 units tall); fitting
  the painted columns 47–282 instead would put the ball's wall bounces off screen.
- **LZ5.** Smooth drops the `rotpic90` one-texel jumps, the u-carry seam and the 2×2 sample
  blocks. It filters both textures with mip-mapped Catmull–Rom and applies the palette effects
  after filtering, in display units. Cost if wrong: look only. *Since 2026-11-13 the original
  pixels are sharp (sharp-pixels spec §4.6, §4.7); the filter is the `lens` art's (§4.8).*
- **LZ6.** Classic holds each whole tick, 70 Hz steps with no interpolation, because the original's
  motion is whole pixels and whole texels a tick. Cost if wrong: classic judders on a 120 Hz
  display, as the original does.
- **LZ7**. No bars in the face phases either. The picture's own border is black
  (index 0), so the extended area must come from the picture, not from a black clamp. Cost if
  wrong: none beyond LZ8's look. **Withdrawn for smooth on 2026-11-19**: the
  user asked for the black border to be left on every static picture.
- **LZ8**. Smooth clamps the picture to its painted bounds (x 47–282, y 6–189)
  everywhere in the face phases and draws the whole ball over it. Classic's extension is LZ9
  (it was the picture's own black edge, which left black bands in 9:16 and 16:9).
  Cost if wrong: smooth streaks the edge pixels across the extended area: the stones on column
  47 (rows 11–19, 173–181) and 282 (rows 11–18, 172–179) leftward and rightward, row 6's stone
  (x 266–276) upward, row 189's chin and stones downward. The 4:3 margins change in smooth as well.
  **Withdrawn on 2026-11-19**: the cost was paid. Smooth shows the picture
  whole, with its black border, on black (§4.7); the ball is still drawn whole.
- **LZ9** (the binding no-bars rule). Classic also extends the painted edge outside
  the original 320×200 frame: a cell outside 0–319 × 0–199 shows the cell clamped to x 47–282,
  y 6–189, from the wipe's frame in the wipe and from the picture (`back`, without the lens) in
  the lens phase. Inside the frame classic stays exactly the original, so the port's hashes and
  the 4:3 output are unchanged. Cost if wrong: classic shows LZ8's streaks outside the frame
  (they are pixel blocks, not filtered), where the original screen had none.
