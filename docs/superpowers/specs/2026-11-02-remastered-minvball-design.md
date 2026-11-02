# Second Reality Remastered: MINVBALL

Date: 2026-11-02. Status: implemented (branch `remaster-minvball`, 2026-11-02; approved by controller under the user's autonomy grant). Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface, §3 time, music and output, §5 testing, §6 rules). Nothing here changes the
foundation. The only change outside the new effect is a new constant, `srr_music::MINVBALL_START`.

## 1. Intent

MINVBALL is the "mini vector balls" part: 512 small cyan balls, each with a dark dot of shadow,
over a grey floor that darkens toward the horizon. A stream of balls pours from a looping curve and
bounces; rings of balls are thrown up; a fountain sprays from a ring that swells and shrinks; then
the balls are scattered through a box, gravity runs down to nothing and the floor spins faster and
faster. The screen flashes bluish white and fades to black.

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- a resemblance to the original, with creative liberties allowed;
- the effect is a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run being remastered is the port's `--part minvball` run**: MUSIC1 from order 75 with the
  port's 256-poll entry pre-roll. Every tick below is that run's dump index. MINVBALL needs no
  `Start::skip`: its start is measured against the original's own trace (§3.1).
- **The motion is the port's simulation, replayed once.** The original is a particle system whose
  state is accumulated per frame, with a never-seeded Microsoft C `rand()`, 16-bit wraps, and a
  bug that freezes a ball while its shadow is off screen. None of it has a closed form. The
  effect replays the port's physics and `drawdots` bookkeeping exactly, once, at construction
  (2,450 frames × 512 balls of 12 bytes, about 15 MB), and evaluates any time from it, as GLENZ does.
- **Classic is the faithful look; smooth is the remaster.**
  - `classic` draws the original's 4×3 sprites and 2-pixel shadows on the 320×200 grid, in the
    original's array order with its erase-before-draw quirks, through the original palette. In a
    4:3 output its index frame is the port's, byte for byte (measured: all 2,450 main-loop frames,
    §5).
  - `smooth` draws real shaded spheres with perspective size, soft contact shadows, depth-sorted,
    antialiased, with motion interpolated between frames and continuous fades.
- **The frozen balls are drawn.** A ball whose shadow is outside the original 320×200 screen is
  neither drawn nor moved by the original (`bugs.md` §18.3). The replay keeps the freeze (it is
  part of the motion), but recomposed outputs draw those balls where they fall inside the output.
  It only happens from frame 1,701 on (the scatter); at most 50 balls at once (frame 2,209), of
  which at most 44 fall inside a 16:9 output and 36 inside a 9:16 one (ruling M1).

### Success criteria

1. `remastered --part minvball` plays MINVBALL with its music, live, at any refresh rate,
   landscape or portrait. `--style classic` and `--style smooth` both work.
2. `--part minvball --export out.mp4 --size 3840x2160 --fps 120` writes the whole part
   deterministically, and so does `--size 2160x3840`. The part is 2,580 ticks (36.81 s).
3. Every event in §3 lands on its tick. Classic's CPU index frame in the original grid equals the
   port's `.idx` dump (SHA-256) at the ticks of §5.
4. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/minvball.rs`: `setup_dots`, `build_palette`,
  `build_depth_tables`, `physics`, `fade`, `main_tick`, `project_xz`, `project_y`, `integrate`,
  `drawdots`, `INITIAL_J = 88`;
- `parts/msrand.rs` (`MsRand`, Microsoft C 6.0's `rand()`, seed 1) and `parts/sin1024.rs`;
- `SecondRealityRust/wiki/MINVBALL.md` and `docs/fidelity/minvball.md`;
- the original source: `upstream/SecondReality/DOTS/MAIN.C`, `ASM.ASM`, `SIN1024.INC`.

There are no assets: the floor, palette and depth tables are all built in code.

## 3. Timeline

Tick n is the port's `--part minvball` frame index n. All rows were **measured on 2026-11-02**
from the port's release binary:

```
secondreality --part minvball --headless --no-audio --frames 2700 --dump-dir … --positions …
```

from its per-tick CSV and all 2,700 dumped `.idx`/`.rgb` frames, and from a Python model of the
port (physics, `drawdots`, palette) that reproduces every one of the 2,450 main-loop `.idx` frames
with 0 differing pixels. Main-loop frame `F` (the source's `frame` counter after its increment) is
drawn at tick `129 + F`.

| tick | F | event | how it is known |
|---|---|---|---|
| 0–100 | | the floor is drawn but the DAC is zero (tick 0) and then faded from black, `pal − b`; the floor's brightest entry is 6-bit 15, so nothing shows while b ≥ 15 | measured: frames 0–100 all black; `.idx` 0 and 50 are the bare floor (SHA-256 `cef95dca…740397`) |
| 1–129 odd | | fade upload `b = 64 − (t − 1)/2`, held over the next even tick | port `fade`; measured: max 8-bit value 4 at 101 (b 14), 8 at 103, …, 61 at 129 (b 0) |
| 101 | | first visible frame: the floor's far rows | measured |
| 130 | 1 | the main loop's first frame. Every ball starts at `(0, −19,440, 0)` and falls under gravity as one clump at x 160 until it is relaunched; until 188 only shadows are on screen | measured: `.idx` changes from 130 |
| 188 | 59 | the first ball pixels: the clump's 454 not-yet-relaunched balls enter at row 0 (`y` −14,130), all on one spot | measured: max 8-bit value 61 → 125 at 188; model: the 454 |
| 130–628 | 1–499 | **act 1**: the emitter traces the Lissajous curve `(40 sin 11f, 10 cos 13f − dropper, 40 sin 17f)`, launch velocity 0. `dropper` falls 100 a frame from 22,000 to 4,000 (reached at F 180) | port `physics` |
| 629–1028 | 500–899 | **act 2**: `f` resets; a ring of radius 55·256 at height `dropper`, thrown up at −260 | port; F 500 relaunches ball 75 |
| 1029–1828 | 900–1699 | **act 3**: the fountain, a ring of radius `sin(F)/8·256` on the floor (y 8,000), thrown up at −300 | port |
| 1829–2488 | 1700–2359 | **act 4**: three `rand()` calls place each launch in the box `x, z ∈ [−16384, 16383]`, `y = 8000 − rand/2`, velocity 0. Balls first freeze at F 1,701 | port; model |
| 2030 | 1901 | the physics switches the sway (`rot = sin(rots)`, ±256 of 1,024) to the spin: `rot += rota/64`, `rota −= 1` from −64; first drawn at F 1902 (tick 2031) | port; model: rot used −248 at F 1901, −249 at 1902, −250 at 1903; also 0 at F 1, −249 at F 403, −1,103 at F 2200 (tick 2329), −2,885 at F 2450 |
| 2049, 2081, 2113 | 1920, 1952, 1984 | gravity steps 3 → 2 → 1 → 0 (`F > 1900 && F & 31 == 0`) | model |
| 2489 | 2360 | no more launches; the balls drift on their last velocities | port |
| 2491–2529 | 2362–2400 | the ramp: palette after frame `F − 1`, `a = T − 2490`: R, G `+3a`, B `+4a`, clamped at 63. Everything is white from 2511 (a 21) | measured: (12,12,16) at 2491, (24,24,32) at 2492, (243,243,255) at 2510, (255,255,255) at 2520 |
| 2530–2561 | 2401–2432 | every entry `63 − 2(T − 2530)`: white to black | measured: 255 at 2530, 174 at 2540, 12 at 2560; black from 2562 |
| 2562–2579 | 2433–2450 | black | measured |
| 2579 | 2450 | the last drawn frame; the frame cap ends the loop on the next tick | measured: frames 2579–2699 identical |

The effect lasts **2,580 ticks** (36.81 s). After that its last frame (black) holds.

**Five 16-bit wraps.** In act 4, once gravity is 0, balls that left the floor upward keep rising.
Five of them reach `y = −32,768` and wrap: each shows for one frame at `y ≈ +32,750`, below the
floor, then bounces and wraps back on the next frame. The frames and balls are F 2,253 (ball 339),
2,339 (384), 2,362 (58), 2,383 (333) and 2,446 (8). Their one-frame rows are 461, 266, 333, 264
and 285: off screen in 4:3 and 16:9, and four of them inside a 9:16 output. Classic keeps them.
Smooth hides a ball while its `y > 16,384` and never interpolates across a jump of more than
16,384 (ruling M2).

### 3.1 What the demo plays, and the music Start

**Block 3.** `secondreality --block 3 --headless --no-audio --dump-frames … --positions …` starts
MINVBALL at block index **9,943**. Its pictures are the `--part` pictures at the same part tick
(measured: block 10,044 is part 101, the first ink; block 10,475's `.idx` equals part 532's; block
12,505 is black like part 2,562; RAYSCRL starts at 12,524 = part tick 2,581). Its music is the
`--part` music **three ticks later**: over part ticks m = 3–2,580, block index 9,943 + m publishes
the `--part` position of tick m − 3 at 2,383 of 2,578 ticks, and the other 195 are one tick off
(the 4.04-tick row's sub-tick phase). The block publishes 75:60 at the part's ticks 0–2 and 75:61
first at 9,946.

**The original.** The port's entry pre-roll (256 polls) was fitted to the original's block-3
trace: that trace publishes 75:61 (`zplus` 1, `musplus` −3) at boot 10,368, the part's tick 0
under the mapping `boot = 10,368 + tick` that makes all four reference keyframes exact
(`docs/fidelity/minvball.md` §3, §5). The port's chain starts MINVBALL 3 ticks early, because it
does not model the loader's frames between two EXEs (`APPROXIMATIONS.md` A53; `FULLRUN_SEAMS`
row minvball: original 26,673, port 26,670, −3). So the `--part` run is the original's alignment
and the port's block chain is the one that is off. Unlike TUNNELI, no `skip` is needed.

- `MINVBALL_START = Start { song: "MUSIC1", order: 75, skip: 0, pre_roll: 256, tick_offset: <found> }`.
  This plan starts from `main` after TUNNELI and TECHNO have merged, so `Start::skip` exists.
- Order 75 is the port's `music_for_part("minvball")`; 256 is the port's `MUSIC_PRE_ROLL`, which
  `Minvball::init` polls on a fresh start, before the engine's tick-0 poll.
- `tick_offset` is found the PLZPART way: search 250..=265 for the one value under which every
  anchor holds. Expect 257 (pre-roll + 1, as PLZPART's 8 → 9 and GLENZ's 0 → 1).
- The pre-roll exceeds the player's 0.2 s ring (about 14 polls), as TECHNO's does. The plan adds
  its own check that draining right after `Music::new` yields `ring_capacity()` samples.

Anchors: effect tick, then the published (order, row). Each pair is the last tick of one row and
the first tick of the next. Order 76 is skipped by the song's order list.

| effect tick | published | | effect tick | published |
|---|---|---|---|---|
| 3 | (75, 61) | | 2340 | (85, 63) |
| 4 | (75, 62), first | | 2341 | (86, 0), first |
| 11 | (75, 63) | | 2578 | (86, 58) |
| 12 | (77, 0), first | | 2579 | (86, 59), first |
| 270 | (77, 63) | | | |
| 271 | (78, 0), first | | | |

Also asserted:

- tick 0 reads (75, 61) with `musplus` −3 (port `the_music_pre_roll_puts_the_reference_state_at_tick_zero`);
- `musplus` is never in the cue window (−4, 0) over the main loop's ticks 130–2579, so the frame
  cap, not the cue (`MAIN.C:191-195`), ends the part. This is what the port's own run shows: it
  reaches the cap with the real player.

The remaster reads no music at run time; these tests tie its fixed ticks to the player.

## 4. MINVBALL remastered

### 4.1 The replay

`Replay::new()` runs the port once, deterministically:

- `setup_dots`: the 500-swap shuffle of `dottaul` over seed-1 `MsRand`, then 1,000 more `rand()`
  calls (the dot scramble, which moves nothing); every ball at `(0, 2560 − 22000, 0)`, yadd 0,
  `old1 = old2 = 0`; `j = 88`.
- For F = 1..=2450: `physics` (the launch of ball `dottaul[j]`, the gravity countdown, `dropper`,
  the rotation), then the bookkeeping half of `drawdots` for each ball in array order:
  `project_xz` and its on-screen test; on screen, `integrate` and the stored offsets `old1`,
  `old2` (only when the ball row is on screen); off screen, no integration and `old1 =` the
  `bgpic` word at `old2 + 640` (`bugs.md` §18.2). The pixels are not drawn.
- Arithmetic is the port's: `i16` wrapping, truncating division, the high-word depth `bp`.

Each frame stores the `rot` its draw used, `grav`, the launched ball (`None` from F 2,360), and per
ball `(x, y, z, yadd, old1, old2)` after its draw. Frame 0 is the initial state.

Reference values (Python model, equal to the port at every frame): `dottaul[88] = 97` is launched
at F 1; F 403 has balls 0–2 at (9280, −1967, −9080), (5760, 6349, −9560), (7680, 2720, 6440),
ball 0's `(old1, old2) = (46940, 28700)`; F 500 launches ball 75; F 1303 launches 366; F 1903
launches 21 with 13 balls frozen; F 2200 (tick 2329) launches 239, `grav` 0, 45 frozen. The act
boundaries launch balls 85, 75 (F 499, 500), 54, 289 (899, 900), 401, 251 (1699, 1700) and 398
(2359); F 2360 launches none.

### 4.2 Screen and recomposition

- **The reference frame** is the 320×200 screen at 4:3, a row 1.2 units tall: **320 × 240
  units**, horizon at row 100 (y 120). Everything uses `Framing::fit_inside(320.0, 240.0)`,
  centred. 16:9 gains floor and sky at the sides (x −53.3 to 373.3); 9:16 gains sky above and floor
  below (rows −137.0 to 337.0).
- **The camera, in continuous form.** With θ = 2π·rot/1024, a ball (X, Y, Z) projects as
  `w = 36000 + Z cos θ − X sin θ` (four times the source's `bp`),
  `u = X cos θ + Z sin θ`, `x = 160 + 288·u/w`, `row = 100 + 256·Y/w`, and its shadow at
  `Y = 8192`. This is `drawdots`' `sx = 160 + 72u/bp`, `row = 100 + 64Y/bp`,
  `shadow = 100 + 524288/bp` (wiki §"The camera"). In square units the vertical focal length is
  307.2 against 288 horizontally; smooth folds that into world space as `Y' = 16Y/15`, so its
  spheres are round. Over the run `bp` stays in 3,252–14,763.
- **The floor** is a function of the row alone (`row − 100 = 524288/bp`, a depth fog): entry
  `64 + a` for row `100 + a`, `c = 64 − 256/(a + 4)`, value `c²/64/4` in 6-bit units, 0 at the
  horizon and 15 from row 182 down (a ≥ 82). Recomposed outputs extend it: rows below 199 keep 15 (classic
  uses index 163, whose value is 15), rows above 100 are black (index 0).

### 4.3 Classic

Classic is a CPU raster of index bytes plus a GPU palette pass. For tick T it shows frame
`F = min(T − 129, 2450)` (none before 130) under the palette of §4.5.

**The grid.** `Grid::for_framing` is the smallest whole-cell rectangle of reference cells covering
the output under `fit_inside(320, 240)`: 428 × 200 cells from (−54, 0) at 16:9, 320 × 476 from
(0, −138) at 9:16, exactly 320 × 200 from (0, 0) at 4:3. Its background is the floor of §4.2.

**Original mode** (the grid is exactly 320 × 200): the port's `drawdots` replayed for one frame
from the background, using frame F's balls and rot, and frame F − 1's `old1`/`old2`, in array
order, on a 64 KB linear buffer (writes past 64,000 land in a tail that is dropped, `bgpic` reads
past it are 0). The gravity step is not rerun: the stored `y` is already post-integration. This is
exact because every pixel a ball draws in frame F − 1 is restored by that ball in frame F; so the
frame depends only on frames F − 1 and F. The model confirmed it at all 2,450 frames: 0 differing
pixels against the port's `.idx`, with the restores at stale `old2` and garbage `old1` included.

**Extended mode** (any other grid): the same order and the same erase-then-draw sequence per ball,
in 2-D cells clipped to the grid (no linear wrap):

1. restore the background under the ball's frame-F − 1 shadow (2 cells);
2. draw its shadow, index 87, at `(sx, shadow)` and `(sx + 1, shadow)`;
3. restore the background under its frame-F − 1 sprite box (4 × 3 cells from `(sx, row)`);
4. draw its sprite: row 0 cells +1, +2 edge; row 1 edge, middle, middle, edge; row 2 cells +1, +2
   edge, with edge `4g + 2` and middle `4g + 3`.

Positions come from projecting frames F − 1 and F with the source's integer `project_xz` and
`project_y`. Frame 1 erases nothing. Every ball is drawn wherever its cells fall inside the grid,
frozen or not (M1). In the original 320 × 200 region this equals the original mode at ticks 532, 832 and 1432
(0 differing cells in both 428 × 200 and 320 × 476 grids); F 57–159 differ by at most 33 cells
where entering sprites straddle row 0 (drawn, per M1);
from then on frozen balls and their stale/garbage restores differ (29 cells at tick 2032, 111 at
tick 2200 = F 2071, 26 frozen balls).

**The depth group.** `a = bp >> 8`, `c = clamp(trunc((a − 31)·3/4) + 8, 0, 15)` with C's
truncating division, `g = 15 − c`: near balls bright, far ones dim.

The GPU pass draws the grid as an `R8Uint` texture, nearest, one sample a pixel, through the 256
palette entries.

### 4.4 Smooth

Smooth evaluates `F(t) = clamp(t − 129, 1, 2450)` for t ≥ 130 and draws no balls before 130.

**Interpolation.** A ball's (x, y, z) and the rotation are interpolated linearly between frames
⌊F⌋ and ⌊F⌋ + 1, unwrapped (`rot` is unbounded already). Two exceptions:

- the ball launched at frame ⌊F⌋ + 1 is not interpolated: for t in that frame it is drawn at its
  launch position (frame ⌊F⌋ + 1's state) with radius × `fract(F)`, so it grows in at the emitter;
  its old self disappears at ⌊F⌋;
- a jump in y of more than 16,384 is not interpolated (the five wraps, M2), and a ball with
  `y > 16,384` is hidden.

**The spheres.** Radius `R = 250` world units horizontally (4 reference units across at w 36,000,
the sprite's width at the scene's centre), `234.375` in Y (the 16/15 fold). The centre is
`(X, y − 147.375, Z)`: the sphere's bottom is at `y + 87`, so a ball at the bounce line
`y = 8105` touches the floor at 8,192. This draws a resting ball about 2.5 rows higher than
classic's sprite at the scene's centre, and up to about 3 rows (≈ 2.6 px) away over the run's
depths (ruling M3). On screen a sphere is a disc of
radius `288·R/w` units at its projected centre; the size follows perspective, 0.6× to 2.8× the
centre size over the run's depths.

- Colour, in 6-bit display units: the depth group is continuous,
  `g = 15 − clamp((w/1024 − 31)·0.75 + 8, 0, 15)`, `k = (100 + 9g)/256`; the middle shade is
  `(16, 55k, 60k)` and the edge shade `(8, 40k, 45k)`.
- Shading: normal `n` from the disc, light `L = normalize(−0.4, −0.6, 0.7)` (upper left, toward
  the viewer, y down). `colour = mix(edge, middle, max(n·L, 0)) + 18·max(n·H, 0)^32` per channel,
  with H the half vector to the viewer, clamped at 63.
- Antialiasing: coverage `clamp((1 − r)·radius_px + 0.5, 0, 1)` at the rim, over the raw texture's
  4× MSAA (effect-owned, §4.6; not the target's).
- Order: back to front by w (CPU-sorted, 512 items), alpha-blended, no depth buffer. The original's
  array order, where a farther ball's shadow can cover a nearer ball, is classic's.

**The soft shadows.** A disc on the floor plane `Y = 8192` under each visible ball, drawn as a
perspective-correct quad, so it is an ellipse on screen. With `h = max(0, 8105 − y)` (the
bottom's height above the floor), radius `R·(1 + h/4000)` and strength
`0.6/(1 + h/2000)`, with a smoothstep falloff over the outer half. The floor's colour is multiplied
by `1 − α`, where α is the **largest** `strength·falloff` of the shadows over the pixel: overlapping
shadows are bounded, never multiplied toward black (ruling M5). The shadow quads write
`max(α)` into the raw texture's alpha (the floor's α is 0; colour untouched, blend `Max`), then one
full-screen step sets `colour = dst·(1 − dst α)` and α back to 0, before the spheres. The original's fixed 2-pixel dot of index 87 is lighter than the floor
above row 123 and darker below; smooth's shadow always darkens (part of M3).

**The floor**, continuous: `a = row − 100.5` at the pixel centre (row r spans [r, r + 1)),
`c = 64 − 256/(a + 4)` for a ≥ 0, value `c²/256`; black above.

**Two stages.** Everything above is drawn in raw 6-bit display values (divided by 63) into an
effect-owned `Rgba16Float` texture at the target's size, 4 samples, resolved. A full-screen
composite applies §4.5's palette effect to each pixel, decodes sRGB to linear with srr-gpu's
snippet (`srr_gpu::srgb::with_wgsl`; CPU checks with `srr_gpu::srgb::decode`) and writes the
target's `view`. So the fades act on the shaded colour exactly as the original's act on palette
entries.

### 4.5 Palettes and fades

`pal` is the port's `build_palette`: 16 groups of 4 at 0–63 (black, then `(4,25,30)`,
`(8,40,45)`, `(16,55,60)` with G and B × `(100 + 9g)/256`, truncated), the floor at 64–163, entry
255 = (31, 0, 15), and 164–254 black (in the port they are the live DAC; never drawn). Examples:
entry 2 (8, 15, 17), 3 (16, 21, 23), 62 (8, 36, 41), 63 (16, 50, 55), 87 (11, 11, 11),
100 (13, 13, 13), 163 (15, 15, 15).

The palette effect at tick T, in 6-bit units per channel v:

| ticks | classic | smooth |
|---|---|---|
| 0 | black (`b = 64`) | the same |
| 1–129 | `max(0, v − b)`, `b = 64 − ⌊(T − 1)/2⌋` | `b = clamp(64 − (t − 1)/2, 0, 64)` |
| 130–2490 | `v` | `v` |
| 2491–2529 | R, G `min(63, v + 3a)`, B `min(63, v + 4a)`, `a = T − 2490` | `a = t − 2490` |
| 2530–2579 | every entry `max(0, 63 − 2(T − 2530))` | `t` continuous |

Classic applies it to the 256 entries on the CPU; smooth applies it per pixel in the composite.
All values are 6-bit display values: divide by 63, then decode sRGB to linear (PLZPART ruling R12).
The port's dumps expand 6 to 8 bits by `round(v·255/63)`, which matters only when comparing with
them.

### 4.6 Rendering

`effects/minvball/src/minvball.wgsl`, assembled with `srr_gpu::srgb::with_wgsl`:

- **classic**: one full-screen pass into the target's `view`, 1 sample: the grid texture
  (`R8Uint`, `Grid`-sized, re-uploaded each frame, recreated when the grid's size changes) and the
  256-entry palette in the uniform block.
- **smooth**: the raw texture (4 samples, resolved, recreated when the target's size changes, never
  per frame) receives a full-screen floor, the shadow quads (instanced, 512 at most, max α), the
  full-screen darkening step (M5) and the sphere quads (instanced, sorted); then the composite into
  `view`.

Per frame the CPU writes one uniform block (style, the reference-to-output transform, the grid's
origin and size, the palette or the effect parameters `b`, `a`, the white level) and, in smooth,
the two instance buffers. The CPU cost is measured at 6–17 µs a frame; the GPU cost at 4K and ≥ 120 fps is expected to be small but awaits the native-desktop check.

### 4.7 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks, frame `T − 129` | continuous, interpolated between frames |
| balls | 4×3 sprites, 2 depth-group shades | perspective spheres, continuous depth colour, lit, 4× AA |
| shadows | 2 cells of index 87 | soft ellipses on the floor that darken it, size and strength by height |
| order | array order, erase-then-draw quirks | back to front by depth |
| floor | 100 integer grey rows | continuous ramp |
| launches | pop in at the emitter | grow in over one frame |
| 16-bit wraps | one-frame flashes kept | hidden |
| fades | per-entry integer steps, the 2-tick fade-in steps | continuous |

### 4.8 Out of scope

- The block-3 chain's 3-tick-early start (A53) and the music cue, which never fires (§3.1).
- `bgpic`'s undefined bytes past 64,000 (the port's zero fill is used), and writes past 64,000.
- ESC inside the part (the player handles ESC). The source's non-demo branch (mode 3h).
- HDR, bloom, motion blur and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/minvball`):
  - `MsRand`'s first values (41, 18,467, 6,334, 26,500) and the shuffle's first entries
    (223, 464, 331, 287, …), `dottaul[88] = 97`;
  - the replay's reference values of §4.1, the act boundaries' launches, the gravity steps at F 1,920,
    1,952, 1,984, the first frozen frame 1,701, the rotation used at F 1, 403, 1,903, 2,200,
    2,450, and the wraps of §3;
  - the palette entries of §4.5 and the depth groups;
  - **classic against the port**: the 64,000 original-mode indices hash (SHA-256) to the port's
    `.idx` dumps at ticks 0, 130, 532, 1432, 2032, 2200 (F 2071, 26 frozen balls) and 2579;
  - the grids at 16:9, 9:16 and 4:3, and that an extended grid's cells inside the original frame
    equal the original mode at ticks 532, 832 and 1432, in both recomposed shapes (measured with
    the model: 0 differing cells; before the scatter no ball is drawn in the 16:9 side margins;
    at 2032 and 2200 the frozen balls make 29 and 111 core cells differ);
  - the palette effect at ticks 100, 101, 129, 2491, 2510, 2530, 2540, 2560, 2562 against the
    port's dumped `.rgb` values (§3);
  - smooth: interpolation at fractional frames, the grow-in, the wrap rule, the sort order.
- **Music** (`srr-music`): the §3.1 anchors and the two `musplus` facts.
- **Golden images:** ticks 120, 532, 832, 1432, 2032 and 2510, at 320×180 and 180×320, both
  styles: 24 PNGs. Golden-free assertions:
  - black at ticks 50 and 2570, all styles and shapes;
  - white (every channel ≥ 254) at tick 2530;
  - classic at 1600×1200 (5 × 6 output pixels a cell), tick 1432: every cell's centre equals
    `decode(pal[index]/63)` of the CPU original mode within 1/255;
  - in 9:16 at tick 1432, every pixel below reference row 290 has a channel ≥ 16/255 (the floor
    is 6-bit 15 there; smooth's darkest shadow leaves 6).
  - smooth (M5): two shadows over the same pixels darken exactly as much as the stronger alone.
  - Every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
- **Export:** the registry entry exports like any other; no new export test.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.

## 6. Rulings (accepted 2026-11-02)

- **M1.** Recomposed outputs draw the balls the original freezes and hides (shadow off the
  320×200 screen), in both styles; the replay keeps the freeze. Cost if wrong: up to 44 still
  balls in the 16:9 side margins during the scatter.
- **M2.** Smooth hides the five one-frame 16-bit wraps of rising balls; classic keeps them. Cost if wrong: smooth lacks a one-tick flash only a 9:16
  output can show.
- **M3.** Smooth's spheres rest on the floor (centre `y − 147.375`, radius 250) and their shadows
  always darken; classic keeps the sprite's position and the shadow's fixed grey. Cost if wrong:
  smooth's balls sit about 2.5 rows higher than the original's at the scene's centre, up to
  about 3 rows over the run.
- **M4.** No `Start::skip`: the `--part` run is the original's music alignment; the port's block
  chain is 3 ticks early (A53). Cost if wrong: the remaster's music is 3 ticks (43 ms) off a
  future demo-timeline seam.
- **M5.** Smooth's shadows are bounded: a pixel is darkened by the strongest shadow over it
  (max α), not by the product of all of them, so the dense clusters under the emitter (tick 532)
  and the fountain (1432) stay grey, never black. Cost if wrong: overlapping shadows are lighter
  than a multiplicative model would make them.
