# Second Reality Remastered: TUNNELI

Date: 2026-11-02. Status: implemented (merged 2026-11-02); the smooth dot's size and gain (§4.5)
revised 2026-11-19 at the reviewer's note "Dots are too big.". Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface, §3 time, music and output, §5 testing, §6 rules). The one change outside the
new effect is a field added to `srr_music::Start` (§3.2).

## 1. Intent

TUNNELI is the dot tunnel: you fly down a winding tunnel made only of dots, 64 to a ring. The
far rings fade into a black mouth that swings across the screen as the path bends. Bands of
8 bright and 8 dim rings travel toward you. The tunnel builds from the far end, runs for about
12 s, and then empties from the far end.

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- a resemblance to the original, with creative liberties allowed;
- the effect is a pure function of time.

### Choices made for this effect (stated, not asked)

- **The music is the demo's, not the port's `--part tunneli` music.** The port's
  `music_for_part("tunneli")` returns MUSIC1 order 0, and its comment says that order "is not
  measured". In the demo (block 2), TUNNELI begins when GLENZ ends. The music keeps playing from
  13:49 and reaches 18:55 when TECHNO takes over (measured, §3). TUNNELI reads no music cue: its
  picture depends only on its own frame count. So the music choice cannot move any visual event,
  and the remaster plays the music the demo plays. This needs one small, general addition to
  `Start` (§3.2).
- **The picture is the port's frame for frame.** Ticks, tables and colours come from
  `parts/tunneli.rs`. The two quirks of the original's erase-only-what-you-drew loop are dropped
  (§4.6), because they are bugs of the method, not of the look.
- **A tunnel ring is a chain record at a continuous depth.** In the original, each tick shifts
  the chain one record toward the camera. Treating each record as a ring whose depth decreases
  continuously reproduces every whole-tick frame exactly. Between ticks it moves the rings
  smoothly toward you (§4.2).
- **The rings keep one shape in every frame shape (smooth).** The original's rings are 1.7 : 1.2
  on its 4:3 display, 1.417 times wider than tall. Smooth shows them so at every output aspect:
  a portrait frame is upright with one scale for both axes and shows the square frame's height of
  tunnel, cropping the sides (§4.4; 2026-11-26). Classic portrait keeps the
  earlier quarter turn: the tunnel's geometry rotated 90° clockwise, reference x running down the
  screen and reference y right to left, its rings 1.417 times taller than wide.
- **The two styles.** `classic` draws each dot as one original pixel, a hard-edged cell on the
  320×200 grid, with the original's integer tables and 6-bit grey ramps. `smooth` draws
  fine anti-aliased points from the continuous formulas, a fraction of the original pixel across,
  with sub-pixel motion, sizes that grow gently with nearness, and continuous fog and fades.

### Success criteria

1. `remastered --part tunneli` plays TUNNELI with its music, live, at any refresh rate,
   landscape or portrait. `--style classic` and `--style smooth` both work.
2. `--part tunneli --export out.mp4 --size 3840x2160 --fps 120` writes the whole part
   deterministically, and so does `--size 2160x3840`. The part is 1,061 ticks (15.14 s).
3. The first rings, the full tunnel, the emptying and the black end fall on the port's ticks
   (§3). In `classic`, a whole-tick frame drawn on the 320×200 grid lights every pixel the port
   lights, with the same grey (§5).
4. The music at effect tick k is the music of the demo's block-2 run at TUNNELI's tick k
   (§3.2).
5. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/tunneli.rs`: `draw` and `sync` (the ring
  loop and the chain step), `dac_writes` and `second_ramp` (the palette), and `ring_colour`;
- `SecondRealityRust/wiki/TUNNELI.md` and `docs/fidelity/tunneli.md` (the timeline, the
  data files, the shipped 3/5 ramp);
- the original source: `upstream/SecondReality/TUNNELI/TUN10.PAS`, `BALLGEN2.PAS` (the ellipse
  table) and `SINGEN.PAS` (the sine tables);
- the assets `assets/TUNNELI/TUNNEL.DAT` (35,328 bytes, SHA-256 `7ae9ab3c…8e33`) and
  `SINIT.DAT` (12,292 bytes, SHA-256 `282ac11e…31a3`).

## 3. Timeline and music

Ticks are counted from the part's start. Tick n is the port's `--part tunneli` frame index n. A
whole-tick frame n is the port's draw at tick n, made before that tick's chain step.

Each row was **measured from the port** on 2026-11-02 in one of three ways:

- the dumped frames and positions CSV of
  `secondreality --part tunneli --headless --no-audio --dump-frames … --positions …`;
- `--block 2 … --frames 4600 --positions …`;
- a Python model of `draw`/`sync` that reproduces the port's frames 0–1060 byte for byte, with
  0 differing pixels at 17 dumped ticks.

Rows marked *derived* follow from the chain arithmetic.

| tick | event | how it is known |
|---|---|---|
| 0–19 | black: no record has a colour yet | measured: frames 0 and 19 have no ink |
| 20 | record 0 appears at ring 80, the far end (64 lit pixels) | measured |
| 20–96 (port), 20–94 (remaster, rings 6..80) | the tunnel forms, one ring a tick toward the camera (1,406 px at tick 60) | measured |
| 96 (port), 94 (remaster) | record 0 reaches ring 4 (port: all 77 rings drawn), or ring 6 (remaster: all 75 drawn rings) | derived |
| 96–977 (port), 94–977 (remaster) | the full tunnel; 8 bright and 8 dim rings travel toward you | measured |
| 978 | the far end starts to empty: record 958, the first uncoloured one, would be at ring 80 | derived from `:220` (`veke − 102 = 958`) |
| 1051 | the last ink (6 px) | measured |
| 1052–1060 | black | measured |
| 1060 | the last frame (`veke`); TECHNO follows at 1061 in block 2 | measured: block-2 index 4782 |

The effect lasts **1,061 ticks** (15.14 s). After that, its last frame (black) holds.

### 3.1 What the demo plays

Block 2 is BEGLOGO, then GLENZ, TUNNELI and TECHNO, on one MUSIC1 player started at index 404.
GLENZ ends on the first tick of 13:49. TUNNELI's tick 0 is block-2 index 3721, and its tick 1060
is index 4781. Shifted by 408 indices, block 2's positions equal a `--part glenz` run's positions
at every one of its 4,400 indices (0 mismatches). So **TUNNELI's music at tick k is a fresh
MUSIC1 player's music at GLENZ tick 3313 + k.** 3,313 is the length of the `--part glenz` run,
whose index i is block-2 index i + 408. (GLENZ's picture in block 2 is indices 576–3720, because
BEGLOGO's wait precedes it; the music, not the picture, is what the shift aligns. See GLENZ draft
§3.)

### 3.2 `Start` gains `skip`

```rust
pub struct Start {
    pub song: &'static str,
    pub order: u8,
    /// Polls run right after `play_song`, with their samples discarded and not counted in
    /// `polls`: the music before the effect, which is not heard.
    pub skip: u32,
    pub pre_roll: u32,
    pub tick_offset: i64,
}
```

`Music::new` does `play_song(order)`, then runs `skip` polls and takes and discards their
samples after each poll, then runs `pre_roll` counted polls as before. Every existing `Start`
gets `skip: 0`: `PLZPART_START`, and `GLENZ_START` if it has landed. Their behaviour is
unchanged.

- `TUNNELI_START = Start { song: "MUSIC1", order: 0, skip: 3313, pre_roll: 0, tick_offset: <measured> }`.
- `tick_offset` is found the PLZPART way: search 0..=20 for the one value under which every
  anchor below holds. It should equal GLENZ's offset (expected 1), because
  `effect_tick = polls − tick_offset` and the skipped polls are GLENZ's 3,313 ticks.
- The skip costs 3,313 polls of enhanced mixing (47 s of audio) once, in `Music::new`, before
  the live clock starts. That is the same work GLENZ's own anchor tests already do.
- There is no fade-in. The music starts mid-song, as an unaltered cut.

Anchors: effect tick, then the published (order, row). An entry marked *first* is the first tick
of a new row, so the anchors pin the offset uniquely. They come from the block-2 CSV, and the
`--part glenz` CSV agrees at 3313 + k.

| effect tick | published (order, row) |
|---|---|
| 0 | (13, 49) |
| 2 | (13, 49) |
| 3 | (13, 50), first |
| 59 | (13, 63) |
| 60 | (15, 0), first (order 14 is skipped by the song's order list) |
| 1057 | (18, 54) |
| 1058 | (18, 55), first |
| 1060 | (18, 55) |

## 4. TUNNELI remastered

### 4.1 The tables

All three tables are computed in Rust from their generators. They are verified against the
shipped files, which are copied into `assets/TUNNELI/` for the tests.

- `sinit[i] = R(sin(i·π/128) · (3i div 128))` for i = 0..=4096, and
  `cosit[i] = R(cos(i·π/128) · (4i div 64))` for i = 0..=2047 (`SINGEN.PAS`).
- `pcalc[r][a] = (160 + R(sin(a·π/32) · R(1.7·z)), 100 + R(cos(a·π/32) · z))`, with z = r + 10,
  for r = 0..=137 and a = 0..=63 (`BALLGEN2.PAS`).
- `sade[x] = 16384 div (7x + 95)` for x = 0..=100.

**R rounds half to even** (`f64::round_ties_even`, the 8087's FISTP default), computed in `f64`.
With round-half-away, 286 of `TUNNEL.DAT`'s 17,664 words differ. The ties are at
`1.7·z = k + ½` with even k (z = 25, 45, …, 145; for example `R(42.5) = 42`). With
round-half-even, all words of both files match. (The wiki's "every pair matches the formula" is
true only with this rounding.)

Values used below: `sade[4] = 133`, `sade[5] = 126`, `sade[80] = 25`; `pcalc[25][0] = (160, 135)`,
`pcalc[25][16] = (220, 100)`, `pcalc[15][16] = (202, 100)` (the tie), `pcalc[133][16] = (403, 100)`.

### 4.2 The chain as records

The port's chain step runs once at the end of each tick j, from 0. It writes the head
`H(j)` into `putki[99]` and gives it a colour. Because `sx = sy = j` always, the two `cosit`
terms of the x formula cancel:

```
H(j).x = cosit[j & 2047] − sinit[3j & 4095] − cosit[j & 2047]   (= −sinit[3j & 4095])
H(j).y = sinit[2j & 4095] − cosit[j & 2047] + sinit[0]
```

The arithmetic is 16-bit wrapping, as the port does it, and the result is read as `i16`. Within
the run nothing wraps: 3j ≤ 3180 and the values stay in x −73..70, y −94..87. `H(0..=14)` is
(0, 0). Further values: `H(15) = (−1, 0)`, `H(100) = (−6, 1)`, `H(205) = (−8, −9)`,
`H(500) = (27, −43)`, `H(605) = (−22, −4)`, `H(1000) = (69, −94)`, `H(1060) = (−35, 6)`.
Records with j < 0 are the zeroed chain: H = (0, 0), with no colour.

**The record's ramp.** Record j's ramp is `Dim` when `((j + 1) & 15) > 7`, otherwise `Bright`.
It has no colour (it is never drawn) when j < 0 or j ≥ 958. For example: 0 and 6 are Bright,
7 and 14 Dim, 15 Bright, 957 Dim, and 958 none.

**At whole tick n** the port draws ring x (4..=80) from record `j = n − 100 + x`, at
`H(j) − H(n − 95)`. Ring 5's record is the camera. The ellipse is `pcalc[sade[x]]` and the
colour is `c(j) + round(x / 1.3)`.

**Continuous form.** At time s, in fractional ticks, record j sits at depth

```
d(j, s) = j + 100 − s
```

at offset `H(j) − O(s)`, where `O(s)` is the camera, the chain point `s − 95` interpolated
between records. Its ellipse has radius `z(d)`. At whole ticks this is exactly the port's frame.
Between ticks, each record moves toward the camera and grows; `H(j)` itself is a fixed point and
is never interpolated.

| | classic | smooth |
|---|---|---|
| camera `O(s)` | linear between `H(⌊s⌋ − 95)` and `H(⌊s⌋ − 94)` | Catmull–Rom through the integer `H`, exact at whole ticks |
| radius z(d) | `16384 div (7d + 95) + 10`, that is `⌊16384 / (7d + 95)⌋ + 10` | `16384 / (7d + 95) + 10` |
| dot (x, row) | `pcalc[z − 10][a] + H(j) − O(s)`, rounded to the nearest original pixel | `160 + 1.7·z·sin(aπ/32)`, `100 + z·cos(aπ/32)`, plus `H(j) − O(s)`, unrounded |
| drawn while | 5.85 ≤ d ≤ 80, that is k ≥ 5 | 5 ≤ d < 81, with the fades of §4.3 |

In classic a record lives over d ∈ [5.85, 80]. At whole ticks those are rings 6..=80, the
75 rings the port puts on screen. **Rings 4 and 5 are not drawn in either style.** Measured over
the whole run, they put no dot on the 320×200 screen. Ring 5's grey is the black entry 68 or 132,
because it is the camera's ring, and ring 4 is larger than the screen. A wider output would show
ring 4's dots at the sides, which the original never showed.

At whole ticks, smooth's unrounded dots are within 2.31 pixels in x and 1.31 rows in y of the
table's (the rounding of `1.7·z`, of the sines and of `sade`).

### 4.3 Grey: the fog and the bands

The palette is two 65-entry grey ramps (`TUN10.PAS:121-128`, with the shipped second ramp,
D12/A6). For depth level k:

- Bright: entry `64 + k`, grey `64 − k`;
- Dim: entry `128 + k`, grey `(64 − k)·3 div 5`.

Both are 6-bit display values. Each channel is `grey / 63`, decoded from sRGB to linear in the
shader with `srgb_decode` (ruling R12).

- **classic:** `k = ⌊d / 1.3 + ½⌋` (the port's `round(x/1.3)`, which is never a tie at whole
  rings), with the integer greys above. Reference values: d = 80 gives k = 62, Bright 2 and
  Dim 1; d = 40 gives k = 31, Bright 33 and Dim 19; d = 6 gives k = 5, Bright 59 and Dim 35.
- **smooth:** `grey_bright = 64 − d/1.3` and `grey_dim = 0.6 · grey_bright`, both continuous,
  with two linear fades:
  - `clamp(81 − d, 0, 1)` at the far end, on the grey (a record fades in over its first tick,
    instead of popping in at grey 2). A grey fade is right here: the farthest ring is drawn
    first, over black, so it occludes nothing;
  - `clamp(d − 5, 0, 1)` at the camera, on the **opacity**, not the grey (it fades out over its
    last unit of depth, instead of the original's black ring 5). The nearest ring is drawn last,
    over the far rings, so a grey fade would paint near-black opaque dots across them (ruling
    T3). At d = 5.5 a dot has its un-faded grey and alpha ½. Classic dots are always opaque.

The bands are per record, so a ring's grey never blends with its neighbour's band.

### 4.4 Screen and recomposition

- **The reference frame.** Mode 13h is 320×200 shown at 4:3, so a row is 1.2 pixel-widths tall.
  The reference frame is 320 × 240 square units, and original (x, row) sits at (x, 1.2·row).
  Pixel (X, Y) is the cell [X, X+1) × [1.2Y, 1.2Y+1.2), and its centre is the dot's position.
- **Landscape and square** (`!frame.is_portrait()`), both styles: `fit_inside(320, 240)`,
  centred. A 16:9 screen gains 53 units at each side. The near rings fill it, because their
  ellipses run up to ±243 pixels wide (ring 6: ±219 + offset), and they show dots that the
  original clipped at x 0..319. The vertical extent is the original's.
- **Portrait, smooth** (2026-11-26, so the rings keep one shape in every frame shape): upright, one scale for both axes, so a ring
  is 1.417 times wider than tall on screen, as on the original's 4:3 display and in every other
  frame shape. The extent is `320·w/h × 320` units, centred: the square frame's height, so the
  framing meets the landscape one at 1:1. At 9:16 that is 180 × 320 units (12 output pixels a
  unit at 2160×3840). Over ticks 120–1000 the near rings leave on average 1.5% of the height
  unlit at the top and at the bottom (as at 1:1; 0 at 4:3 and 16:9), and 17% of the dots of the
  rings at d ≥ 50 fall outside the side edges (7.3% at 4:3, 6.5% at 16:9): the mouth runs off
  the side when the path bends far. Showing the 16:9 frame's area instead (240 × 427) would cut
  only 5.8% of them but leave 13% unlit bands at the top and the bottom.
- **Portrait, classic**: the tunnel is rotated 90° clockwise about the reference centre (160,
  120). Reference x runs down the screen, and reference y from right to left. Being a rotation,
  not a transpose, keeps the handedness of the bends. The extent is `fit_inside(240, 320)` in
  screen axes, centred:

  ```
  ndc_x = −(y − 120) · 2 / ew        ndc_y = −(x − 160) · 2 / eh
  ```

  The ellipses' long axis is vertical. The path's y wander is the larger one (standard deviation
  57 units, against 20 for x, over the run). It crosses the screen's narrow axis, the width,
  just as in landscape it crosses the narrow axis, the height. (Smooth used this too until
  2026-11-26.)
- The mapping is an affine map from reference units to NDC (scale, offset, and a rotate flag), in
  `view_transform(frame, style)`. Dot sizes are in reference units, so they scale with the frame.

### 4.5 The dots

Dots are drawn **far to near** (descending d; within a ring in table order a = 0..63). This is
the port's painter's order: a near ring's dot covers a far ring's dot.

- **classic:** the original pixel cell. At whole pixel (X, Y), with
  `X = ⌊x + ½⌋, Y = ⌊row + ½⌋`, it is a flat, opaque rectangle, 1 × 1.2 units. A cell that would
  be narrower or shorter than one output pixel is widened to one pixel about its centre, so the
  tunnel does not drop out at low output sizes. There is one sample a pixel, aliased at native
  resolution: at 4K a dot is a 9 × 10.8-pixel block.
- **smooth:** a fine, round, anti-aliased point at the unrounded position.
  - **Size.** The diameter is `D(d) = 0.6 · √(z(d) / z(80))` units (`DOT_DIAMETER_FAR`,
    `smooth_diameter`): 0.6 at the far end, 1.16 at d = 6 and 1.18 at the camera, a mild
    perspective cue: half the original pixel's width far away, about its width at the camera
    (the original pixel is 1 × 1.2 units). At 3840×2160 and 2160×3840 that is 5.4 to 10.6 output
    pixels, at 1920×1080 2.7 to 5.3. (Until 2026-11-19 the factor was 1.2: discs of 10.8 to
    20.8 pixels at 4K, larger than the original's pixel. The request: "Dots are too big." The first
    answer, on 2026-11-19, set 0.3, which left the tunnel a quarter of classic's light, its far wall lost in black
    at viewing size; the review raised it to 0.6. Light goes with the factor's square.)
  - **Gain.** A point this fine is seen by its light, colour × area, and the dot shrinks with
    depth. Its linear colour is therefore multiplied by `G(d) = (D(5) / D(d))² = z(5) / z(d)`
    (`smooth_gain`): 1 at the camera, 3.89 at the far end. Every dot then gives the same share,
    `π·D(5)²/4 / 1.2` = 0.91, of the light of the original's pixel of the same grey, so the fog
    and the bands keep the original's ratios in light. The brightest gained colour is 0.98 (a
    bright ring at d = 14); nothing clips. The frame's light is about 0.95 of classic's (it was
    twice classic's with the old discs).
  - **Coverage.** Analytic, `clamp((R − dist)/p + ½, 0, 1)`, where p is one output pixel in
    units. A dot narrower than 1.5 output pixels (`FLOOR_DIAMETER_PX`) is drawn 1.5 pixels across
    with its alpha scaled by the area ratio: it keeps its light and not its size, so the tunnel's
    light does not depend on the output size, and a moving point neither drops out between pixel
    centres nor twinkles. At 1.5 pixels the summed coverage stays within ±6% wherever the dot
    sits on the pixel grid and its brightest pixel is covered by at least 0.54; at 1.0 these are
    ±10% and 0.29. (The one-pixel ramp carries the light of `π(R² + p²/12)`, so a small window
    is up to 15% brighter than a large one: 12% at 1280×720 against 3840×2160, measured.)
  - The colour is premultiplied and blended "over" (`One`, `OneMinusSrcAlpha`) in linear light,
    in the far-to-near order, with the dot's opacity (§4.3) multiplying its coverage. The gain
    multiplies the colour only, never the alpha.

One instance a dot: at most 76 records × 64 = 4,864. The CPU builds them per frame (24 bytes
each: x, y, size, grey, alpha, gain) into a fixed instance buffer, and one draw renders them as quads. Neither
style needs MSAA, so the pass draws single-sample straight into the target's `view`. The cost is
negligible at 4K and ≥ 120 fps.

### 4.6 What is not reproduced

- **The erase holes.** The original never clears the screen; each dot erases its slot's previous
  position just before plotting. A near ring's erase can land on a far ring's dot plotted earlier
  in the same frame, and that leaves a hole. This costs 36–447 pixels a frame against a clean
  draw over the full tunnel (ticks 97–977): 234 at tick 300, 296 at 700, 90 at 1000 (measured: every pixel the port lights is lit
  identically by the clean model; the clean model lights more). The remaster draws the clean set.
- **The unchecked read past `rows`** (`bugs.md` §22). Every out-of-range read lands off screen
  in the port (measured over the whole run), so it is equivalent to discarding dots with a row
  outside 0..199. The remaster recomposes those dots instead: they are drawn where the frame
  extends.
- **Stale dots during the emptying.** The slot shift there would strand ring 4's dots. They are
  off screen in the port, and the remaster does not draw ring 4.
- `waitr`'s Scroll Lock blue, the self-modified colour immediate (a variable in the port, and a
  value here), and the block-1 seam (TUNNELI starts 7 frames early in block 1).
- A fade-in at the music cut, HDR, bloom and other post effects.

### 4.7 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| ellipses | `pcalc` rows chosen by integer `sade(d)` | continuous `z(d)` and exact sines |
| camera between ticks | linear | Catmull–Rom |
| dot | the original pixel cell, opaque, snapped to the 320×200 grid | a fine round point, AA, sub-pixel, 0.6 to 1.18 units across, growing with nearness; at least 1.5 output pixels, light kept below that |
| grey | integer k, 6-bit ramps, 3/5 dim ramp | continuous; far end fades the grey, camera end the opacity; linear gain `z(5)/z(d)` for the dot's size |
| rings drawn | d ∈ [5.85, 80] | d ∈ [5, 81) |

## 5. Testing

- **CPU unit tests** (`effects/tunneli`):
  - the generated `sinit`, `cosit` and `pcalc` equal `SINIT.DAT` (its first 4,097 + 2,048 words)
    and `TUNNEL.DAT` word for word; round-half-away would not (the z = 25 tie: `pcalc[15][16].x`
    is 202, not 203). `sade` at 4, 5 and 80;
  - `H(j)` at the values of §4.2, and its range over 0..=1060;
  - the ramps of the records of §4.2;
  - the classic greys at d = 80, 40 and 6, in both ramps;
  - **the port's exact geometry at whole ticks** (classic):
    - tick 300, records 280, 240 and 210 at offsets (−11, 7), (23, −13) and (5, −4), on
      `pcalc` rows 25, 43 and 99, with dot 0 at (149, 142), (183, 140) and (165, 205);
    - tick 700, records 680, 640 and 610 at (31, 56), (22, 44) and (−12, 4), dot 0 at
      (191, 191), (182, 197) and (148, 213);
  - **the classic raster** (a CPU rasterization on the 320×200 grid, painter's order) lights
    0, 64, 256, 1,417, 3,924, 3,814, 2,768, 345, 6 and 0 pixels at ticks 19, 20, 30, 60, 300,
    700, 1000, 1040, 1051 and 1052. The port's own frames light 1,406 (tick 60), 3,690 (300),
    3,518 (700) and 2,678 (1000), a subset with the same greys; the gap is the erase holes
    (§4.6);
  - at whole ticks, smooth's dots are within 2.5 pixels and 1.5 rows of classic's unrounded
    positions;
  - continuity: in smooth, no dot moves more than 0.5 units between s and s + 0.01, over
    s ∈ [20, 1050];
  - smooth's diameter is 0.6 at d = 80, 0.743 at d = 40 and 1.1826 at d = 5, falls with depth
    and stays inside (0.59, 1.2) over the window; `gain · diameter²` is the camera's at every
    depth, the gain is 1 at d = 5 and 3.885 at d = 80, and the brightest gained colour is 0.979;
    classic's dots have gain 1;
  - at most 4,864 dots at any time;
  - `view_transform`: the reference centre maps to NDC (0, 0) in both orientations; in 16:9
    the reference x range 0..320 maps inside ±0.75; in classic 9:16 (rotated) reference x 0
    maps to NDC y +0.75 (top) and reference y 0 to NDC x +1.0 (right edge). Landscape and square
    frames are the same in both styles. Smooth portrait is unrotated, one scale for both axes,
    and 320 units tall (2026-11-26).
  - ring aspect (2026-11-26, `tests/ring_aspect.rs`): a lone smooth ring's width:height,
    from the second moments of its 64 dots, is 1.7/1.2 within 1% at 3840×2160, 2160×3840,
    1440×1080, 1080×1080 and 2560×1080, projected (d = 6, 20, 80) and drawn on the GPU at half
    of those sizes (d = 50, 80, unclipped; each dot's centre is the centroid of its pixels, and
    the 64 centres count alike);
  - (GPU) a classic cell is never smaller than one output pixel: a single classic dot of grey 63
    drawn at 160×90 (0.375 px per unit) at any of several sub-pixel positions lights at least one
    pixel.
  - (GPU) smooth's dots measure as fine points: at 1600×1200 (5 output pixels a unit) the light
    of a whole ring, divided by its 64 dots and their gained colour, gives a diameter of 3.0 px
    at d = 80, 3.72 at d = 40 and 4.86 at d = 15, within 5%.
  - (GPU) a smooth dot under the floor keeps its light, not its size: at one output pixel a unit,
    a dot 0.25, 0.5 or 1.0 pixels across, centred on a pixel, lights that pixel at `(size/1.5)²`
    and its four neighbours at a quarter of that, and nothing else; at five positions within the
    pixel, sizes 0.25 to 1.5 carry 1.05 to 1.3 times the light of a hard disc of their own area.
  - (GPU) a smooth dot's gain multiplies its linear light and leaves it opaque; classic ignores
    it.
  - (GPU) the full smooth tunnel at tick 300 lights fewer than three quarters of the output
    pixels classic lights at 1600×1200 (before 2026-11-19 it lit nearly twice as many).
  - (GPU) smooth keeps about classic's light: at 1600×1200 and ticks 300, 490 and 800 the
    frame's summed linear light is within 0.7 to 1.3 of classic's (0.95 measured).
- **Music** (`srr-music`):
  - the §3.2 anchors;
  - the skip is silent and uncounted (`polls() == 0` after `new`, and nothing is pending);
  - the skipped music is GLENZ's music continued: the samples drained over the first 3 polls of
    `TUNNELI_START` (about 4,100 i16; one enhanced poll is about 1,370) equal, exactly and in
    full, those a skip-0 order-0 player drains over its polls 3,314–3,316, after 3,313 polls whose
    samples are dropped.
- **Golden images:** ticks 60 (forming), 300 (full), 700 (bent, mouth low right) and 1000
  (emptying), at 320×180 and 180×320, in both styles: 16 PNGs. Smooth at 320×240 at ticks 300
  and 700 (2026-11-26): 2 PNGs, blessed before the smooth portrait change so it provably
  leaves 4:3 alone.
  - Golden-free assertions:
    - the frame is black at ticks 10, 1055 and 1100;
    - classic at 1600×1200 (5 × 6 output pixels per original pixel) at tick 300: the centre of
      every cell is lit exactly where the CPU classic raster is, with its grey within 1/255.
  - Every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
- **Export:** the registry entry exports like any other; no new export test.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.
