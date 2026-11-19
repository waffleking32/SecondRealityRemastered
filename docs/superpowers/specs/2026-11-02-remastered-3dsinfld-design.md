# Second Reality Remastered: 3DSINFLD

Date: 2026-11-02. Status: implemented (branch `remaster-3dsinfld`, 2026-11-02; approved by controller under the user's autonomy grant); smooth's palette (§4.7) and the light's slope (§4.6) revised 2026-11-19, review round 3. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface, §3 time, music and output, §5 testing, §6 rules). Nothing here changes the
foundation. The only change outside the new effect is a new constant, `srr_music::SINFLD_START`.

## 1. Intent

3DSINFLD is the "3D sinus field": a low flight over a rolling landscape of blue and cyan hills
with dark purple-red hollows, under a black sky. The camera swings slowly left and right. The
terrain rises into view from the bottom of the screen at the start; at the end it sinks away
(the camera "climbs") until the screen is black. The original (`COMAN/`, after the helicopter game
*Comanche*) is a voxel-style height-field ray march, one screen column at a time.

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- a resemblance to the original, with creative liberties allowed;
- the effect is a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run being remastered is the port's `--part 3dsinfld` run**: MUSIC1 from order 91 with the
  port's 527-poll entry pre-roll, so tick 0 is the order-93 row-0 crossing where the music gate
  opens. Every tick below is that run's dump index. No `Start::skip` is needed (§3.1).
- **The motion is replayed, not re-derived.** The camera is accumulated per render (a heading
  driven by a sine of a sine, cursors advanced by truncated integer steps); over the part the
  truncation moves the cursors by thousands of bytes, about a third of a hill. The effect replays
  the port's loop once at construction (1,006 renders, a few KB) and evaluates any time from it.
- **Each picture is a pure function of one render's state.** Measured with a Python model of the
  port: rendering every iteration from a zeroed buffer gives the port's frames exactly at all
  2,015 ticks, so the original's leftover-buffer state never shows: the march's highest painted
  row is 72 and every column repaints rows 96–199 each render, so the rows `docopy` does not
  clear (98–199) are always fresh.
- **Classic is the faithful look; smooth is the remaster.**
  - `classic` runs the original's fixed-point march on the CPU, one cell per original column
    (2 pixels wide) and row, through the original palette. In a 4:3 output its index frame is the
    port's, byte for byte (§5).
  - `smooth` draws the same landscape as a real 3D height-field mesh with a depth buffer and
    4× MSAA, the original's height-and-distance colouring evaluated per pixel, gentle relief
    lighting and a distance fade, at continuous time.

### Success criteria

1. `remastered --part 3dsinfld` plays 3DSINFLD with its music, live, at any refresh rate,
   landscape or portrait. `--style classic` and `--style smooth` both work.
2. `--part 3dsinfld --export out.mp4 --size 3840x2160 --fps 120` writes the whole part
   deterministically, and so does `--size 2160x3840`. The part is 2,015 ticks (28.75 s).
3. Every event in §3 lands on its tick. Classic's CPU index frame in the original grid equals the
   port's `.idx` dump (SHA-256) at the ticks of §5.
4. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/coman.rs` (`Coman`, registered as `3dsinfld`):
  `wflip`, `zwave`, `labels`, `palette`, `wave_word`, `theloop`, `docol`, `docopy`, `compose`,
  `Coman::render`, `Coman::iteration`, `MUSIC_PRE_ROLL = 527`;
- `parts/sin1024.rs` (`SIN1024`);
- `SecondRealityRust/wiki/3DSINFLD.md` and `docs/fidelity/3dsinfld.md`;
- the original source: `upstream/SecondReality/COMAN/MAIN.C`, `ASM.ASM`, `THELOOP.INC`, `DOLOOP.C`;
- the assets `assets/COMAN/W1DTA.BIN` and `W2DTA.BIN` (65,536 bytes each: 32,768 signed
  little-endian words).

## 3. Timeline

Tick n is the port's `--part 3dsinfld` frame index n. All rows were **measured on 2026-11-02**
from the port's release binary:

```
secondreality --part 3dsinfld --headless --no-audio --frames 2100 --dump-dir … --positions …
```

from its per-tick CSV and all 2,100 dumped `.idx` frames, and from a Python model of the port
(the march, the loop, the flip and the copy) that reproduces every one of them with 0 differing
pixels.

**Renders and pictures.** Render k (k = 0..=1005) runs on tick `tick(k) = 2k` for k ≤ 2 and
`2k + 2` for k ≥ 3: two vblanks a render, plus the two extra waits of the frame-4 palette
re-upload (`MAIN.C:69-72`; port `the_iterations_run_every_second_tick_and_the_frame_four_waits_add_two`).
The pages flip, so picture k is shown from `tick(k + 1)` until `tick(k + 2)`. Ticks 0–1 show the
cleared page. At tick 2014 the break fires before render 1006, so picture 1004 holds through the
end. In whole ticks T: picture `shown(T) = m(T) − 1`, with `m(T) = min(⌊T/2⌋, 2)` for T < 8 and
`min(⌊(T − 2)/2⌋, 1005)` from 8 on; none for T < 2.

**The rise.** `startrise` (`sr`) shifts the copied picture down by `sr` rows (§4.3). It starts at
160 and falls one a vblank while `frame < 400`; it rises one a vblank while `−30 < musplus < 0`,
capped at 160. Per picture: `sr(0) = 159`; `sr(k) = max(0, 159 − 2k)` for 1 ≤ k ≤ 916 (0 from
k = 80); `sr(k) = min(160, 2(k − 916))` from k = 917 (160 from k = 996).

| tick | picture k | event | how it is known |
|---|---|---|---|
| 0–47 | –, 0–21 | black: the cleared page (0–1), then the terrain below the bottom edge (`sr` 159–117) | measured: frames 0–47 all index 0 |
| 48 | 22 | the first ink: 4 pixels on row 199 (`sr` 115) | measured |
| 48–163 | 22–79 | the terrain rises two rows a picture | measured: top ink row 199 → 85 |
| 164 | 80 | fully risen (`sr` 0): the far hills' top edge near row 85, black sky above, picture rows 70–199 | measured |
| 164–1837 | 80–916 | the flight. The heading `r = rot >> 3` swings over 0–165 of 1,024 (0°–58°); the camera moves four centre-column steps (640 bytes of table) a render | model |
| 1018–1051 | 507, 520–523 | near crests above the colour formula's range wrap to entries 1–2, which are black (§4.4): 4, 72, 96, 80 and 16 pixels | measured |
| 1835 | | the published row first reads MUSIC1 96:35, `musplus` −29 | measured: CSV |
| 1836 | 917 | render 917 reads −29: `sr` rises 2 a render | model |
| 1838 | 917 | the sink first shows: top ink row 85 → 87 | measured |
| 1948 | 972 | the screen is black (`sr` 112): the terrain's top is below row 199 | measured: frames 1948–2099 all 0 |
| 2013 | | the published row first reads 96:57, `musplus` −7 | measured: CSV |
| 2014 | (1004) | render 1006 would run; it reads −7 and `−8 < musplus < 0` breaks the loop (`MAIN.C:59-60`) | port `the_part_ends_on_the_music_break_not_the_dead_frame_cap` |

The effect lasts **2,015 ticks** (28.75 s); the screen is black for its last 67. After that the
last frame (black) holds.

### 3.1 What the demo plays, and the music Start

**Block 3.** `secondreality --block 3 --headless --no-audio --dump-frames 16800 --positions …`
starts 3DSINFLD at block index 14,598 with MUSIC1 at 91:61. The music gate opens on the first tick
of 93:0, block index **14,615**, and from there the block is the `--part` run shifted by 14,615:
pictures `.idx`-identical at part ticks 48, 500, 1046, 1946 and 2014 (block 14,663, 15,115,
15,661, 16,561, 16,629); the published row equal at 1,959 of the 2,015 ticks and one tick late at
the others (the 8.08-tick row's sub-tick phase); JPLOGO first at block 16,630 = part tick 2,015.
The 17 black gate-wait ticks at the block's head (14,598–14,614) are the demo's, not the part's.

**The original.** `docs/fidelity/3dsinfld.md` §5–§6: the reference's MUSIC1 traces put the
order-93 crossing at boot 15,031–15,038, and the port's tick 0, mapped per keyframe, at boot
15,028–15,036 (all four reference keyframes exact). So tick 0 at the order-93 crossing is the
original's alignment, within the A26 drift, and no `skip` is needed.

- `SINFLD_START = Start { song: "MUSIC1", order: 91, skip: 0, pre_roll: 527, tick_offset: <found> }`.
- Order 91 is the port's `music_for_part("3dsinfld")` (derived there, not measured); 527 is the
  port's `MUSIC_PRE_ROLL`, which `Coman::init` polls on a fresh start, before the engine's tick-0
  poll.
- `tick_offset` is found the PLZPART way: search 520..=535 for the one value under which every
  anchor holds. Expect 528 (pre-roll + 1, as PLZPART's 8 → 9 and GLENZ's 0 → 1).
- The pre-roll exceeds the player's 0.2 s ring, as TECHNO's and MINVBALL's do; the same
  ring-capacity check applies. The 527-poll pre-roll keeps only the ring's last ~14 polls, so the
  picture runs about 0.2 s ahead of the sound, as in the port (live and export alike).

Anchors: effect tick, then the published (order, row). Each pair is the last tick of one row and
the first tick of the next. Order 92 is the song's `254` marker.

| effect tick | published | | effect tick | published |
|---|---|---|---|---|
| −1 | (91, 63) | | 1551 | (95, 63) |
| 0 | (93, 0), first | | 1552 | (96, 0), first |
| 7 | (93, 0) | | 1834 | (96, 34) |
| 8 | (93, 1), first | | 1835 | (96, 35), first |
| 516 | (93, 63) | | 2012 | (96, 56) |
| 517 | (94, 0), first | | 2013 | (96, 57), first |
| 1034 | (94, 63) | | | |
| 1035 | (95, 0), first | | | |

Also asserted (port `the_entry_pre_roll_lands_the_gate_on_order_93_row_zero`, the frames):

- `musplus` is −1 at tick −1 and 0 at tick 0 (the gate);
- over ticks 0–1834 `musplus` is never in (−30, 0); it is −29 at 1835 (the sink's cue);
- over ticks 0–2012 it is never in (−8, 0); it is −7 at 2013 (the break's cue).

The remaster reads no music at run time; these tests tie its fixed ticks to the player.

## 4. 3DSINFLD remastered

### 4.1 The replay

`replay()` runs the port's loop once, deterministically (`Coman::render` and `Coman::iteration`):

- `rot2 = rot = xwav = ywav = 0`, `sr = 160`, `frame = 0`, `frepeat = 1`.
- For k = 0..=1005: `frepeat` inner bodies (the rise while `−30 < musplus < 0`, which holds for renders 917–1005 (−29 down to −8), else no rise;
  the fall while `frame < 400 && sr > 0`); then `rot2 += 4`, `rot += SIN1024[rot2 & 1023] / 15`
  (C truncation), `r = rot >> 3`; record the shot; then advance the cursors with the centre
  column's step: `xa = 160·SIN1024[r & 1023] / 256`, `ya = 160·SIN1024[(r + 433) & 1023] / 256`
  (truncating), `xwav += 4·xa`, `ywav += 4·ya`; `frame += 2`, `frepeat = 2`.

A shot is `(k, tick, rot2, rot, r, xw, yw, sr)`: what render k uses (`xw`/`yw` are the cursors
before render k's own advance, `MAIN.C:84`). Reference values (model, equal to the port):

| k | tick | rot | r | xw | yw | sr |
|---|---|---|---|---|---|---|
| 0 | 0 | 0 | 0 | 0 | 0 | 159 |
| 1 | 2 | 0 | 0 | 0 | 296 | 157 |
| 3 | 8 | 2 | 0 | 0 | 888 | 153 |
| 22 | 46 | 101 | 12 | 252 | 6,220 | 115 |
| 80 | 162 | 944 | 118 | 13,192 | 10,364 | 0 |
| 500 | 1,002 | 18 | 2 | 147,020 | −10,108 | 0 |
| 917 | 1,836 | 1,235 | 154 | 269,024 | −18,600 | 2 |
| 972 | 1,946 | 444 | 55 | 290,432 | −24,976 | 112 |
| 996 | 1,994 | 129 | 16 | 293,592 | −20,948 | 160 |
| 1005 | 2,012 | 54 | 6 | 293,956 | −18,644 | 160 |

The cursors are unbounded `i32`; the march masks them (`& 0xFFFE`, 16-bit).

### 4.2 Screen and recomposition

- **The reference frame** is the 320×200 screen at 4:3, a row 1.2 units tall: **320 × 240
  units**. Everything uses `Framing::fit_inside(320.0, 240.0)`, centred on (160, row 100). 16:9
  gains terrain at the sides (x −53.3 to 373.3); 9:16 gains sky above and foreground below (rows
  −137.0 to 337.0).
- **The camera, as the original has it.** The march is a pinhole over a ground that bends up
  with distance. Column `a` (x = a − 80) covers pixels 2a and 2a + 1 and its ray leaves at
  lateral/forward = x/160; vbuf row R's ray has slope `(69 − R)·2560/65536` height units a step
  and shows on screen row `R + 10 + sr`. So the principal point is (161, 79.5 + sr) in 320×200
  pixel-edge coordinates, and the focal length is 320 reference units both ways (§4.5). But
  `_@seeko`'s `adc ax,−1` (port: `adc_ax(eax as u16, 0xFFFF, carry)`) lowers every ray by one
  height unit a label on top of its slope: a no-hit ray from row 199 is at −389 after 64 steps,
  not −325. Equivalently the ground is raised by `d(n)` units at forward depth n steps:
  `d(n) = n` for n ≤ 64 and `64 + (n − 64)/2` beyond (one unit a label; past 64 a label is two
  steps). Check: flat ground `bx = −200` is first painted at label 100 on vbuf row 100 (the
  model gives the ray-row 99.2: rows below it are painted); the pure pinhole would say 120.7.
  Flat-ground marches with `bx` −120..−340 agree with this model within about 1 row at the far
  end (model: top rows 69, 79, 85, 98 against 67.9, 78.6, 83.9, 97.3).
- **The rise is anchored to the output's bottom edge.** The shift in rows is
  `shift = sr·(B − 70)/130`, with B the output's bottom edge in 200-line rows (200 in 4:3 and
  16:9; 337.04 in 9:16; classic uses its grid's bottom edge, 338, and integer division). At
  `sr = 130` the picture's top row (row 70 + shift) is at the output's bottom, as it is at row 200
  in the original; with B = 200 this is the original exactly (ruling candidate SF2). Measured with
  the model, classic: the first ink is at tick 48 in 4:3 and 16:9 and 42 in 9:16; the screen is
  black from 1948 in 4:3, 1950 in 16:9 (the extra columns show slightly higher hills) and 1958 in
  9:16.
- Above the terrain the sky is black in classic, in every shape; smooth has a dim night sky
  (§4.6, ruling SF8).

### 4.3 Classic

Classic is a CPU raster of index bytes plus a GPU palette pass. For tick T it shows picture
`shown(T)` (§3) at whole ticks.

**The grid.** `Grid::for_framing` is the smallest rectangle of reference cells covering the output
under `fit_inside(320, 240)`: a cell is one original column (2 units wide) by one row. 214 × 200
cells from column −27 at 16:9, 160 × 476 from row −138 at 9:16, exactly 160 × 200 from (0, 0) at
4:3 (`Grid::ORIGINAL`).

**The march** is the port's `theloop`, step for step: the swapped 16.16 ray state, the two
carries, `_@seek1a`'s carried compare flag, 64 single steps then 64 double ones (labels 0..63 and
64, 66, …, 190), `zwave[j] = (int)(16·sin(2π·3j/192))`, the ground
`bx = W1[si] + W2[di] + zwave[j] − 240` (16-bit wrapping), and the colour
`dl = ((bx + 140 − j/8) & 0xFF) >> 1`. `docol`'s `& 0xFFFE` applies to the cursors and the
directions. Per column, `xa = (x·rcos + 160·rsin)/256` and `ya = (160·rcos2 − x·rsin2)/256`
(truncating) with `rsin, rcos = SIN1024[r], SIN1024[r + 256]` and `rsin2, rcos2` at `r + 177`.
The remaster writes a column array indexed by vbuf row instead of the 64 KB `vbuf` (the march
never paints above row 72, so the 16-bit `bp` never wraps).

**The picture.** Screen row s of column a shows `col[a][s − 10 − shift]` when that index is in
`0..=R_max`, else 0. In the original grid this is exactly the port's `docopy` + `compose`: copy
rows 60..199, the 18-row clear, rows 0..51 never written (model: 0 differing pixels over all
2,015 ticks).

**Extended grids** (ruling candidate SF6):

- extra columns (16:9) are marched like the others, with x from −107 to 106;
- extra rows below (9:16) need vbuf rows down to `R_max = s_end − 11` (327): a second march per
  column starts at row `R_max` with slope `−(R_max − 69)·2560` (the same swapped form) and paints
  only rows above 199; the original march paints rows ≤ 199 as before.

So the cells of the original 320×200 region equal original mode by construction (model: equal at
ticks 500, 1046 and 1900 in 16:9, 500 and 1046 in 9:16).

The GPU pass draws the grid as an `R8Uint` texture, nearest, one sample a pixel, through the
palette (§4.7).

### 4.4 The colour wrap

`bx + 140 − j/8` lies in −228..20 over the tables' range, so the `& 0xFF` maps almost every pixel
to `(v + 256) >> 1`, entries 14–127, higher ground brighter. Where a near crest makes it ≥ 0 it
wraps to entries 1–2, which are black (palette entries 1–7 are pure black): a black notch on
the brightest hilltop, in pictures 507 and 520–523 only (ticks 1018–1051). `classic` keeps it. `smooth` clamps the index at 127 instead
(ruling candidate SF3). Classic keeps the wrap only inside the original 320×200 region; in the
extra rows and columns of SF6 a wrapped cell clamps to entry 127, as smooth does (ruling SF7).

### 4.5 The world, in continuous form

The march's two tables are walked along different directions: `p` (through W1) by
`x·cos r + 160·sin r` bytes a step and `q` (through W2) by `160·cos r₂ − x·sin r₂`, with
`r₂ = r + 177/1024` of a turn. That is a rigid camera in a fixed Euclidean world:

- World coordinates (X, Y) in bytes. `P = X` and `Q = −sin φ·X + cos φ·Y`, with
  φ = 2π·177/1024 (62.23°). The height is `h(X, Y) = W1(P/2) + W2(Q/2)` (word index, period
  32,768): two corrugations crossing at 152°.
- Heading ψ = 2π·r/1024. Right is (cos ψ, −sin ψ), forward (sin ψ, cos ψ). Column x's step is
  `x·right + 160·forward`, which reproduces the march's `(xa, ya)` within 2.0 bytes for every
  r in 0–165 and x in −107..106 (the `SIN1024` rounding and the truncating division).
- The cursor (xw, yw) is the world point `X = xw`, `Y = (yw + sin φ·xw)/cos φ`.
- Vertical: one height unit is `Z_PER_H = 15.36` bytes. The camera is at height 0; the ground is
  at `Z = 15.36·(h − 240 + zwave(j) + d(j))`, with j the forward depth in steps (160 bytes a
  step) and `d` the march's drop (§4.2), applied like `zwave` as a function of view depth. With
  this scale the pinhole has the same focal length vertically and horizontally: a point at
  lateral L, forward F and height Z (eye-relative, bytes) lands at
  `x_ref = 161 + 320·L/F` and `row = 79.5 + shift − (320/1.2)·Z/F`
  (check: the march's column 40 at label 100 over flat `bx = −200`: L 4,000, F 16,000,
  Z = 15.36·(−200 + 82) = −1,812.48 gives x 241.0, row 109.708; the march paints screen row 110
  (vbuf 100), the first pixel row whose centre, 110.5, lies below it).
- The march samples the ground at step j + 1 (j + 2 past 64) while its ray, and its drop `d`, are
  at label j; smooth places its eye one step (160 bytes) ahead of the cursor, which matches the
  near field, and evaluates `d` and `zwave` at the eye's forward depth. The nearest ground any
  output shows is about 10 steps (1,600 bytes) away (9:16's bottom row, slope −10.1 against
  `bx − d` with `bx` ≥ −345), the farthest 192 steps (30,720 bytes): near and far planes 50 and
  31,000 bytes hold.

### 4.6 Smooth

Smooth evaluates a continuous picture index κ(t): picture k is reached at `tick(k + 1)` and κ is
linear between: κ = (t − 2)/2 on [2, 4), 1 + (t − 4)/4 on [4, 8), (t − 4)/2 from 8, clamped to
1004; black for t < 2. Shots ⌊κ⌋ and ⌊κ⌋ + 1 are interpolated linearly: `rot` (so ψ = 2π·rot/8192,
continuous, not `>> 3`), the cursors and `sr`.

- **The mesh.** A world-anchored grid of 48-byte squares, drawn as instanced patches of 32 × 32
  quads (1,536 bytes) whose origins are multiples of 1,536 in world X and Y; the CPU lists the
  patches that overlap the view wedge out to the far cut. The vertex shader samples the heights and
  adds `zwave(j) + d(j)` at the vertex's forward depth. Positions reach the GPU eye-relative (f32); the
  eye's (P, Q) is reduced mod 65,536 in f64 on the CPU, so precision does not depend on the
  cursors' size (they reach 294,000).
- **The heights.** Each table circularly averaged over 256 words (window i − 128 ..= i + 127),
  sampled with linear interpolation. This removes W1's `rand()` roughness and its 256-word noise
  ramp (residual rms 0.94 and 0.46 height units against the raw tables), while the waves lose at
  most 2% (W1's 14-cycle harmonic 8.85 → 8.68; W2's 10-cycle 20.74 → 20.53) (ruling candidate
  SF4). Reference values: W1s[0] 1.0703125, W1s[1000] 2.44140625, W2s[0] 0.6640625,
  W2s[1000] 2.3828125.
- **The colour**, per fragment at its world point: `v = h + zwave(j) − 240 + 140 − j/8`
  (continuous `zwave` and `j`), index `min((v + 256)/2, 127)`, interpolated between neighbouring
  entries of smooth's real-valued palette (§4.7).
- **Light.** Normal from the tables' gradient (`∇h = W1'·(1, 0) + W2'·(−sin φ, cos φ)` per byte,
  scaled by 15.36). L points toward a light up, to the left and behind the viewer:
  `normalize(−0.4·right + 0.8·up − 0.45·forward)`. The colour is multiplied by
  `0.6 + 0.4·max(0, n·L)/L_up`, so flat ground keeps the palette's value; clamped at 63.
- **The light's slope** (review round 3). `W1'` and `W2'` at word i are the averaged table's mean
  slope over the 256 words around it, `(Ws[i + 128] − Ws[i − 128])/256`, interpolated linearly
  between words like the heights (`world::slopes`; the shader reads a (height, slope) pair a
  word). Until round 3 the slope was the difference of the two words a point lies between: one
  value a word, and as rough as the raw table, because neighbouring words of an averaged table
  differ by `(W[i + 128] − W[i − 128])/256`. It jumped by up to 8/256 from one word to the next in
  W1 and 2/256 in W2, 5% of the light (8 codes at display value 160), which showed as streaks
  along the corrugations. The mean slope moves by at most 15/65,536 a word (12 in W2); it is the
  heights' own central difference a window wide, so the waves keep their slope (the steepest is
  0.84 of the plain difference's in W1, which is mostly roughness, 0.96 in W2).
- **Nothing on smooth's colour path is quantised**: real heights, a real index, real palette
  entries, a continuous slope, a linear `Rgba16Float` target. What reaches the screen is cut to 8
  (or 10) bits once, by the final pass, with the window's dither.
- **The far edge.** The original stops at step 192 with a hard, stair-stepped edge against the
  black sky. Smooth fades to black over j 168–192 (`smoothstep(192, 168, j)`) and discards beyond
  192. The LOD's double stride past step 64 is not reproduced.
- **The sky** (ruling SF8). Before the terrain, in the same pass, a full-screen triangle (no depth
  test or write, so the terrain draws over it) paints a night-sky gradient in every shape:
  near-black (6-bit (0, 0.25, 1)) at the output's top edge rising to a faint deep-blue glow
  (6-bit (2, 3, 10)) at the horizon row `79.5 + shift` (the principal-point row, mapped through
  the view transform) and held below it. The glow falls off as `exp(−a/45)·smoothstep(0, 1,
  1 − a/A)`, with a the rows above the horizon and A the horizon's distance from the top edge, so
  the top edge is always the near-black colour. The sky is scaled by `max(0, 1 − sr/112)`: full
  when risen, black from `sr` 112 (the original's black-out, §3) and above, so it is black at
  ticks 20 and 1990 and through the end, as the terrain is.
- **Antialiasing and depth:** the target's 4 samples and its depth buffer (`Depth32Float`), near
  plane 50 bytes, far 31,000.
- **The rise:** the principal point moves down by `shift` (§4.2), continuous.

Ruling candidate SF5 covers the eye offset, the continuous heading, the lighting, the fade and the
dropped LOD stride.

### 4.7 The palette

The port's `palette()` (`MAIN.C:127-164`): for a = 0..255, entry `223 − a·22/26` gets
R `(40 − min(|a − 220|, 40))/3`, G `clamp((230 − a)/4 + SIN1024[(4a) & 1023]/32, 0, 63)`,
B `min((255 − a)/3, 63)`; then entries 0..239 are scaled by 9/6 and clamped at 63; the dark-red
bar writes 255..232 with `((a − 4).max(0)/2, 0, 0)` for a = 0..23; entry 0 is black; 240..255 are the
`combg` overrun, zeros. Only entries 0–127 are ever drawn. Examples: 8 (1, 0, 0), 30 (15, 0, 12),
37 (19, 0, 16), 50 (12, 0, 24), 70 (0, 7, 36), 100 (0, 27, 54), 117 (0, 39, 63), 127 (0, 46, 63);
1–7 and 224–231 black. The port's `.rgb` dumps are `round(v·255/63)` of these (checked at tick
1000).

**Smooth's palette is the same construction in real arithmetic** (`palette::smooth_palette`,
entries 0–127; review round 3). The integer formula has five truncating divisions, and they leave
its ramps as stairs: over entries 14–127, 91, 84 and 73 of the 113 neighbouring pairs (R, G, B)
are equal, and the others step by up to 2, 3 and 2. Smooth interpolates between entries, so a
stair is drawn as a flat band and then a steep one: the contour bands of the first smooth build
(the user: "the same color banding issues that were fixed in PLZPART"). As PLZPART's `ease` does,
each division is made real and centred on what its truncation dropped on average, so the entries
stay on the original's:

- entry e is written last by the largest integer a below `(224 − e)·26/22`, on average
  `a = (224 − e)·26/22 − ½`;
- R is `(40 − min(|a − 220|, 40))/3`, B `(255 − a)/3`, G `(230 − a)/4 + T(8·sin(2πa/256))`, where
  `T` shrinks its argument toward zero by 31/64 (the mean of what `sin1024[4a]/32`, truncating
  toward zero from either side, drops) and is zero within it;
- then `·9/6 − L`, clamped to 0..63, with L the mean of what the channel's first division and the
  `*9/6` drop together: `9/6·⅓ + ¼ = ¾` for R and B, `9/6·⅜ + ¼ = 13/16` for G;
- entries 0–7, which the loop never writes, stay black.

Against the classic entries 8–127, in 6-bit units: within 0.87 (R), 1.76 (G, whose stairs are the
tallest) and 1.0 (B); mean difference 0.00, −0.11 and −0.04; rms 0.35, 0.57 and 0.47. The only
equal neighbours left are the constant runs (R = 0 from entry 70, G = 0 to 55, B = 63 from 116);
a step is at most 0.59, 0.79 and 0.59 and bends by at most 0.68 (R's peak at entry 37). Distinct
levels over entries 14–127: 57, 73 and 103, where the classic has 14, 28 and 41. Examples:
8 (1.864, 0, 0), 37 (19, 0, 16.5), 70 (0, 6.498, 36), 100 (0, 26.254, 53.727),
127 (0, 45.915, 63).

All values are 6-bit display values: divide by 63, then decode sRGB to linear (PLZPART ruling
R12), with `srr_gpu::srgb::with_wgsl` in WGSL and `srr_gpu::srgb::decode` on the CPU. There are
no fades: the part's palette is constant.

### 4.8 Rendering

`effects/sinfld/src/sinfld.wgsl`, assembled with `srr_gpu::srgb::with_wgsl`:

- **classic**: one full-screen pass into the target's `view`, 1 sample. Per pixel: the cell
  `(⌊x_ref/2⌋ − a0, ⌊row⌋ − row0)` of the `R8Uint` grid texture (re-uploaded when the picture
  changes, recreated when the grid's size changes), the palette entry, `/63`, decode.
- **smooth**: the sky (SF8), then the terrain patches, into the target's `msaa_view` (or `view`
  with 1 sample) with `depth_view`, cleared to black, resolved into `view`. The heights live in two read-only storage
  buffers of 32,768 `vec2<f32>` (the averaged tables: a height and the light's slope a word, §4.6),
  shared by the vertex and fragment stages. The palette's first 128 entries are in the uniform
  block: the integers for classic, the real-valued entries for smooth, written with each draw.

Per frame the CPU writes one uniform block (style, the reference-to-output transform, the eye's
(P, Q) and heading, `shift`, the grid origin and size) and, in smooth, the patch instance list.
The cost is small at 4K and ≥ 120 fps: 2,048 triangles a patch (32 × 32 quads) and a few hundred patches.

### 4.9 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks, a picture every 2 ticks | continuous, interpolated between renders |
| terrain | the original march, 2-pixel columns, 1-row steps | a 3D mesh, 4× MSAA, depth-tested |
| heights | the raw tables, with their noise | the tables averaged over 256 words |
| heading | `rot >> 3`, steps of 1/1,024 turn | `rot/8`, continuous |
| colour | `(v & 0xFF) >> 1`, integer, the crest wrap kept in the original region (SF7) | `min((v + 256)/2, 127)`, interpolated |
| palette | the port's 6-bit integers | the same formula in real arithmetic, centred on the integers (§4.7) |
| geometry | the march: pinhole plus the drop `d(n)` of one unit a label | the same pinhole and `d(n)`, continuous |
| lighting | none (height and distance only) | relief light, flat ground unchanged; the slope is the mean over 256 words, interpolated |
| far edge | hard cut at step 192; double stride past 64 | faded over steps 168–192 |
| sky | black | a dim night-sky gradient, near-black to deep blue at the horizon (SF8) |
| rise and sink | integer `shift`, whole rows | continuous `shift` |

### 4.10 Out of scope

- The demo's 17 black gate-wait ticks before tick 0 (§3.1) and the A26 drift.
- The dead `combg` background, `cameralevel`, the frame cap, the `CALCW12` generator.
- ESC inside the part (the player handles ESC).
- HDR, bloom, motion blur and other post effects; a sky beyond SF8's gradient (stars, moon).

## 5. Testing

- **CPU unit tests** (`effects/sinfld`):
  - `wflip` and `FIRST_RAY_DIR = 0xEC00_FFFA` (port `wflip_swaps_the_halves`); `zwave` at the
    labels;
  - the replay's shots of §4.1, `tick(k)`, `shown(T)` at T 0, 1, 2, 3, 4, 7, 8, 9, 10, 2012, 2014
    (–, –, 0, 0, 1, 1, 2, 2, 3, 1004, 1004);
  - the palette entries of §4.7 (port `the_palette_is_the_formula_with_the_bar_and_the_unreachable_overrun`);
  - **classic against the port**: the 320×200 frame (each cell doubled) hashes (SHA-256) to the
    port's `.idx` dumps at ticks 0, 48, 164, 500, 1046, 1838, 1947 and 1948;
  - the grids at 16:9, 9:16 and 4:3; extended grids' original-region cells equal original mode;
    the black-from and first-ink ticks of §4.2;
  - smooth: the world basis against `(xa, ya)` (within 2.0 bytes), the projection check of §4.5,
    the averaged tables' values, κ(t) and the interpolated `sr`;
  - smooth's palette (§4.7): the flat pairs, largest steps and bends and the distinct levels of
    the classic and of the smooth entries, side by side; the smooth entries' distance from the
    classic's (worst, mean, rms) and five entries' values;
  - the light's slope (§4.6): its definition at four words (two across the wrap), the largest
    move from one word to the next (15 and 12 in 1/65,536, against 2,048 and 512 for the plain
    difference), and the gradient against the heights' central difference over the window.
- **Music** (`srr-music`): the §3.1 anchors, the `musplus` facts and the ring-capacity check.
- **Golden images:** ticks 100, 500, 1046 and 1880, at 320×180 and 180×320, both styles: 16
  PNGs. Golden-free assertions:
  - black at ticks 20 and 1990, all styles and shapes;
  - classic at 1600×1200 (10 × 6 output pixels a cell), tick 500: every cell's centre equals
    `decode(pal[index]/63)` of the CPU original mode within 1/255;
  - in 9:16 at tick 500, both styles: the rows below reference row 300 are terrain (no black
    pixel in classic; fewer than 1% black in smooth).
  - smooth's sky (SF8), 180×320 at tick 500: the top rows are not all black but stay within 6-bit 3
    a channel; the rows just above the horizon are brighter than the top rows; classic's top rows
    are black.
  - smooth has no bands (review round 3): at tick 700.86, 1280×720, down column 800 (rows
    400–559) and along row 480 (columns 720–1019), all on one hillside, green and blue each cross
    39 to 104 8-bit codes with no step back and no step of more than one code, so every code
    between the ends appears. (Before: 18 to 68 steps back a line, steps of up to 6 codes.)
  - Every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
- **Export:** the registry entry exports like any other; no new export test.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.

## 6. Ruling candidates

- **SF1.** No `Start::skip`: tick 0 at the order-93 crossing is both the `--part` run's and the
  demo's alignment (block 3 is the part shifted by 14,615, music within one tick of row phase).
  Cost if wrong: none measurable; a future demo timeline adds the 17-tick gate wait itself.
- **SF2.** The rise and the sink are anchored to the output's bottom edge
  (`shift = sr·(B − 70)/130`). 4:3 and 16:9 are the original; 9:16 rises and sinks over its taller
  frame (first ink at 42, black from 1958). Cost if wrong: the 9:16 terrain enters 6 ticks early
  and leaves 10 ticks late.
- **SF3.** Smooth clamps the colour formula at entry 127; classic keeps the near-crest wrap to
  black entries 1–2 (five pictures, ticks 1018–1051). Cost if wrong: smooth lacks a black notch the
  original shows for half a second.
- **SF4.** Smooth averages the tables over 256 words, removing the `rand()` roughness the
  original samples as speckle. Cost if wrong: smooth is slightly cleaner than the original;
  the waves change by ≤ 2%.
- **SF5.** Smooth is a pinhole over a continuous world bent up by the march's drop `d(n)`: the eye
  one step ahead of the cursor,
  continuous heading, relief lighting that leaves flat ground unchanged, a fade over the last 24
  steps instead of the hard far edge, no double stride. Cost if wrong: look differences only.
- **SF6.** Classic in recomposed outputs marches extra columns and extra rows with the original
  algorithm (rows below 199 by a second, lower-starting march), so the original region stays
  exact. Cost if wrong: none in 4:3; the extension is the march's natural continuation.
- **SF7.** Classic keeps the crest wrap (SF3) only inside the original 320×200 region. In SF6's
  extra rows and columns a wrapped cell (`v ≥ 0`, flagged by the march in bit 7) clamps to entry
  127, as smooth does. Otherwise the near foreground of 9:16 shows a black hole of about
  55 × 95 px at ticks 1018–1051. Cost if wrong: the recomposed classic frame lacks a wrap the
  original's algorithm would produce there; the original region is unchanged (the port's hashes hold).
- **SF8.** Smooth replaces the black sky with a dim night-sky gradient in every shape (§4.6):
  near-black at the top of the output, a faint deep-blue glow (6-bit (2, 3, 10)) just above the
  horizon row `79.5 + shift`, drawn under the terrain and scaled by `max(0, 1 − sr/112)` so it
  rises and sinks with the terrain and is black whenever the terrain's black-out is. Classic stays
  black. Cost if wrong: smooth's sky differs from the original's black; look only.
