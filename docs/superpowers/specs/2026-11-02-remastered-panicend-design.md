# Second Reality Remastered: PANICEND

Date: 2026-11-02. Status: implemented. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface and lifecycle, §3 time, music and output, §5 testing, §6 rules) and on TECHNO
(`docs/superpowers/specs/2026-11-02-remastered-techno-design.md`, §4.1 and §4.6, rulings TC4–TC6).
Nothing here changes the foundation or `effects/techno`. Outside the new effect, the only changes
are one new constant, `srr_music::PANICEND_START`, and a registry entry.

## 1. Intent

PANICEND is the demo's fake ending. TECHNO's troll has just settled. Then the picture squashes
vertically into a band that brightens as it thins, like an old CRT switching off. The band
becomes one bright line, the line shrinks from both ends, a dot pulses twice and fades, and the
screen stays dark long enough to make the viewer think the demo is over. The part draws no picture
of its own: it works on the screen and palette that TECHNO left (`wiki/PANICEND.md`).

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`;
- a resemblance to the original, with creative liberties allowed;
- the effect is a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run being remastered is the port's block-2 chain, not `--part panicend`.** A standalone
  `--part panicend` run has no TECHNO screen to inherit, so its collapse and line frames are
  blank (the port's A63). Its music also starts at order 37 row 0, while the demo reaches
  PANICEND at 37:50 (§3). The pictures and the music therefore come from
  `secondreality --block 2`, where PANICEND's tick k is block index 8770 + k (ruling PE1).
- **The classic picture is the port's arithmetic, replayed in the effect.** The replay starts
  from TECHNO's hand-over: `TROLL.UP`'s indices in the right half of a 640×400 surface, an
  empty left half, and `TROLL.UP`'s 6-bit palette as the DAC. It runs the part's 121 ticks
  (fade tables, `copyline`'s latch duplication, the CRTC views, the line loop and the pulse).
  The asset, decoder and palette are TECHNO's (§2). A Python model of exactly this reproduces
  all 121 block-2 frames, in both `.idx` and `.rgb`, with 0 differing bytes (ruling PE3).
- **The effect includes the shell's cue wait** (ruling PE2). After the part retires, the
  original's shell waits for a music cue before MNTSCRL (`MAIN/U2.ASM:829-853`). The held
  screen and the music during that wait are part of the fake ending, so the effect lasts
  452 ticks (6.449 s). It ends on the tick before MNTSCRL's first frame.
- **Smooth is a CRT switch-off over the whole output** (ruling PE4). The whole screen TECHNO
  leaves at rest collapses toward the centre, across the full width: the painting on its stage
  (TECHNO's spec §4.6; 2026-11-19). Above and below the band is black. Smooth
  adds an analytic CRT glow around the band, the line and the dot (ruling PE5).
- **Classic is the port's frame**, placed exactly where TECHNO's troll sits. Outside it,
  clamp-to-edge applies: classic keeps the original artwork's own margins (TC6).

### Success criteria

1. `remastered --part panicend` plays PANICEND with the demo's music at this point: MUSIC1
   37:50 at tick 0, 42:1 at tick 451. It plays in a window or fullscreen, in any shape and
   style.
2. `--export` at 3840×2160 and 2160×3840 at 120 fps writes the 6.45 s part deterministically.
3. The classic replay's frames hash to the port's block-2 `.idx` dumps. Its DAC reproduces the
   dumps' `.rgb`.
4. The smooth effect's first frame matches TECHNO's smooth last frame (tick 3967) within the
   golden tolerance, in both shapes.
5. The gate passes: tests, clippy `-D warnings` (debug and release), and the goldens.

## 2. Reference, and what is reused

- The port: `bins/secondreality/src/parts/panicend.rs` (the `Part`, `fade_tables`, `copyline`,
  `collapse`, `first_copy`, `line_iteration`, `pulse_value`); `shell/idle.rs` (`CueWait`);
  `docs/fidelity/panicend.md`; `wiki/PANICEND.md`. The original is
  `upstream/SecondReality/PANIC/SHUTDOWN.C` and `ASMYT.ASM`.
- **Consumed from `effects/techno`, unchanged:**
  - `techno::troll::{decode, Picture, WIDTH, HEIGHT}`. `decode()` gives `TROLL.UP`
    (`assets/TECHNO/TROLL.UP`, already embedded and listed in `PROVENANCE.md`), decoded by
    `sr_assets::load_any` into 320×400 indices and the 256-entry 6-bit palette. Its pixels'
    SHA-256 is `1ce7e3d547db5b333c1d99c6a815cc3264273dc1427c846ac815e6d8c320900a`, which is
    byte-identical to the port's last TECHNO frame in block 2 (`techno_008769.idx`).
  - `techno::pass::troll_transform(&Framing) -> [f32; 4]`: the troll's placement,
    `fit_inside(233, 240)`, centred on x 160 or sliding toward 160.5 (TC2).
  - In tests only: `techno::timeline::Timeline` and `techno::pass::TechnoPass`, for the seam
    test (§5).
- **Not shared, and why:**
  - The painted-column bounds 44 and 276 are private in TECHNO's `pass.rs`. PANICEND defines
    its own constants, and a test checks them against `decode()`.
  - TECHNO's WGSL `catmull_rom` (11 lines) is copied with a provenance comment. TECHNO's shader
    exposes no module to share.
  - *Both now shared:* the bounds are `techno::troll::PAINTED` (and `PAINTED_*` in the WGSL,
    `techno::pass::with_wgsl`), and both shaders use `srr-picture`'s `picture.wgsl`
    (`picture_pixels`, `picture_catmull_rom`); nothing is copied.
- No new assets and no new dependencies. `sha2` is already a pinned workspace dev-dependency.

## 3. Timeline and music

Tick k is PANICEND's own tick: block-2 index 8770 + k in
`secondreality --block 2 --headless --no-audio --dump-frames … --positions …`. All values were
**measured on 2026-11-02** from the port's release binary.

| tick | what shows (classic; the port's frame) | 
|---|---|
| ≤ −1 | TECHNO's troll at rest, 320×400 (block 8766–8769 identical) |
| 0 | 320×400 view, start row 100: the troll decimated 4:1 (every fourth row) at display rows 50–149, in its own palette. The rest is black. Tick 0 is the only off-centre frame |
| 1 | 320×400 frame. Entry 0 is white (`:81`) and the palette is `fadepals[3]`: a white screen with the decimated troll at rows 150–249 |
| 2 | 320×200 from here (`09h = 41h`, offset 0xA0). Band rows 75–124 (50 rows), `fadepals[20]` |
| 3–13 | the collapse, `a = 32, 26, 21, 17, 14, 11, 9, 7, 5, 4, 3`, with `fadepals[63 − a]`. Lit rows: 84–115, 87–112, 90–110, 92–108, 93–106, 95–105, 96–104, 97–103, 98–102, 98–101, then row 100 alone at 13 |
| 13–19 | the line: row 100, 234 pixels at x 40–276, with a gap at 273–275. `fadepals[60]`, so nearly white. 13–19 are byte-identical |
| 20–59 | the line erodes, 3 pixels a tick from each end. Lit x at 20: 42–276; at 21: 45–272; at 40: 102–218; at 59: 159–161 |
| 60 | all black |
| 61–120 | the dot at (160, 100), index 1. DAC entry 1 = `⌊cos((k − 61)/120·6π)·31 + 32⌋`: 63, 62, 61, 59, 57, 53, 50, 46, 41, 36, 32, 27, 22, 17, 13, 10, 6, 4, 2, 1, 1, 1, 2, 4, …, 63 (at 101), …, 2, 1 (at 120) |
| 121–451 | the shell's hold: the tick-120 frame, byte-identical at all 331 ticks (block 8891–9221). The part retires at 121 and `CueWait` runs |
| 452 | MNTSCRL's first frame (block 9222), which is not part of this effect |

The effect lasts **452 ticks** (6.449 s). Its last frame holds after that.

Seconds: the collapse ends at 0.186 s (13), the line is gone at 0.849 s (59.5), the dot appears
at 0.870 s (61), the pulse ends at 1.712 s (120), and the cue comes at 6.449 s (452).

Classic's DAC per tick:

- ticks 0 and earlier: the troll palette;
- tick 1: `fadepals[3]` with entry 0 = (63, 63, 63);
- tick 2: `fadepals[20]`;
- ticks 3–13: `fadepals[63 − a]`;
- from tick 61: `fadepals[60]` with entry 1 = the pulse.

`fadepals[a][i] = ⌊(a·63 + pal[i]·(64 − a))/64⌋` for bytes 3–767. Entry 0 is black in every
table. The `.rgb` dumps convert 6-bit to 8-bit as `round(v·255/63)`.

### 3.1 Music Start

`--part panicend` publishes (0, 0) through tick 13 and 37:1 from tick 14. That is the port's
`music_for_part("panicend")` (order 37), which is not the demo's alignment. Block 2's music is one
unbroken MUSIC1 from order 0. `--part glenz`'s CSV, which keeps polling through its hold, equals
block 2 at GLENZ tick g = block index − 408. That holds at all 5,049 ticks of TUNNELI and TECHNO
(block 3721–8769), and at all 461 ticks of PANICEND and the cue wait (block 8770–9230).
PANICEND's tick 0 is therefore GLENZ tick 8362, as TUNNELI's is GLENZ tick 3313.

- `PANICEND_START = Start { song: "MUSIC1", order: 0, skip: 8362, pre_roll: 0, tick_offset: <found> }`.
  `tick_offset` is found by searching 0..=20 for the one value under which every anchor holds.
  The search is expected to give 1, as TUNNELI's did.
- The skip discards 8,362 polls' samples at start, 2.5 times TUNNELI's 3,313. Task 1 measures
  `Music::new`'s time in release. If it exceeds 1 s, the report says so; no change is planned.

Anchors (effect tick, published (order, row)). Each pair is the last tick of one row and the
first tick of the next:

| tick | published | | tick | published |
|---|---|---|---|---|
| 0 | (37, 50) | | 119 | (39, 15) |
| 2 | (37, 50) | | 120 | (39, 16), first |
| 3 | (37, 51), first | | 442 | (40, 31) |
| 54 | (37, 63) | | 443 | (42, 0), first |
| 55 | (39, 0), first | | 450 | (42, 0) |
| | | | 451 | (42, 1), first |

**The cue.** The part's last call is tick 121, which returns `Finished`. The port's `CueWait`
(`shell/idle.rs`, installed by `shell/sequence.rs:296-305` and `:395-404`) reads `musplus` from
tick 122, once a tick. While it has seen no negative value it waits; after one, it waits
while `musplus ≤ 0` and ends on the first positive. In block 2 it ends at 9221 (tick 451), and
MNTSCRL draws from 9222. A test runs this rule on the remaster's music from tick 122 and expects
it to end at 451. That ties `DURATION_TICKS = 452` to the player. The remaster reads no music at
run time.

## 4. PANICEND remastered

### 4.1 Screen and placement

Both styles use TECHNO's troll frame: units `(x, 0.6·row)` of a 320×400 picture, through
`techno::pass::troll_transform`. This places PANICEND exactly where TECHNO's troll was:

- 4:3 and 16:9: the original's height, centred on x 160;
- 9:16: the painted columns [44, 277) span the width, at 1.3734 × the 4:3 size.

Classic departs from this where it would crop its own lit pixels (ruling PE-M2, §4.2).

A 320×200 frame's row r covers troll rows 2r and 2r + 1, so 1.2 units. Let `R` be the output's
half-height in troll rows: `R = eh/(2·0.6)`, with `eh` from `fit_inside(233, 240)`. R is 200
for 4:3 and 16:9, and 345.2 for 9:16.

### 4.2 Classic

- **The replay** (`replay.rs`) adapts the port's `Panicend` without the engine.
  - Its input is a 640×400 index surface: `decode().pixels` in columns 320–639, zeros in
    0–319. The DAC is `decode().palette`.
  - It runs ticks 0..=120 with the port's segment order (§3), including `copyline`'s pair
    duplication and the two closing copies on tick 13.
  - It produces each tick's displayed frame as the port composes it:
    - tick 0: 320×400, memory row `(100 + r) mod 400`;
    - tick 1: 320×400, memory row r. The frame is sized from the view as the tick starts;
    - from tick 2: 320×200, memory row 2r.
  - Each frame comes with that tick's DAC.
  - The 121 frames are built once, in `Replay::new`. Ticks after 120 return frame 120.
- **Drawing.** Classic uploads the frame of tick `⌊t⌋` (clamped to 0..=120) as `R8Uint`
  320×400, with a 200-row frame's rows doubled. It uploads the DAC as 256 × 6-bit entries.
  - Each output pixel takes the cell its centre falls in, through the troll transform, with
    TECHNO's `TIE_BIAS`. Outside 0–319 × 0–399 it takes the nearest edge cell (clamp to
    edge, TC4).
  - Classic keeps the frame's own black margins (TC6, classic). Beyond the frame, the clamp
    repeats the frame's edge, which is index 0. So above, below and beside the band is black,
    except at tick 1, when entry 0 is white and the flash fills the whole output.
  - **No lit pixel is cropped** (ruling PE-M2). From tick 4 the band and the line light
    columns 40–276, four more on the left than the troll's painted 44–276. Wherever the troll
    transform's output already shows 40–276 (4:3, 16:9 and anything wider than 1:1), classic
    uses it unchanged. Otherwise classic fits the lit columns instead: `fit_inside(237, 240)`,
    centred on x 160 or sliding toward their centre, 158.5 (`pass::classic_transform`). In 9:16
    columns 40–276 span the width exactly. The cost is a 4-unit black sliver beside the tick-0
    strip, and a scale jump of 233/237 (1.7%) at the classic TECHNO→PANICEND cut, in 9:16
    only.
- **Colour:** each entry is divided by 63 and decoded with `srgb_decode`.

### 4.3 Smooth

Smooth keeps the classic's cues and shapes as continuous functions of t (`timeline.rs`). All
times are in ticks.

- **Band half-height `H(t)`** (troll rows). It is interpolated linearly in ln H through the knots
  (0, R), (2, 50), (3, 32), (4, 26), (5, 21), (6, 17), (7, 14), (8, 11), (9, 9), (10, 7),
  (11, 5), (12, 4), (13, 1), and is 1 after 13. Knots 3–12 are classic's `a` and tick 2 is its
  50-row band. The original's `a = a·5/6` is geometric, which is why the interpolation is
  log-linear.
  - At t = 0 the band is the whole output, so the first frame continues TECHNO's last.
  - Tick 0's off-centre quarter-height squash is not reproduced (ruling PE5).
- **Band centre `c(t) = 201 − H(t)/R`** (troll rows). It is 200 (the picture's centre) at t = 0
  and nears row 201, the centre of classic's line on rows 200–201, as the band thins.
- **The squeeze.** An output point at troll row `y` lies in the band when `|y − c(t)| ≤ H(t)`.
  It shows source row `200 + (y − c(t))·R/H(t)`: the whole TECHNO rest frame compressed into
  the band. That frame is the painting, columns 44–276 and rows 0–399, on its stage (TECHNO's
  spec §4.6; 2026-11-19):
  - inside the painting's columns and rows, the painting;
  - left and right of its columns, and in 9:16 above and below its rows, the stage
    (`picture_stage` at the source position, with TECHNO's box and frame);
  - the painting's edges are edges in the band too: its columns where they were
    (`picture_cover`), its rows by the share of the pixel's source rows inside 0–400.

  So the band spans the full output width in every shape, the painting in its middle. The
  band's top and bottom edges are antialiased over one output pixel.
- **Fade `f(t)`** (fade-table units, 0–60). It is interpolated linearly through (0, 0), (1, 3),
  (2, 20), and then `(k, 63 − a_k)` for k = 3..12: 31, 37, 42, 46, 49, 52, 54, 56, 58, 59. It
  reaches (13, 60) and stays 60.
  - A texel with 6-bit value v shows `(f·63 + v·(64 − f))/64`, without truncation. So does
    the stage, on its 6-bit display value: it whitens with the painting, and the line is
    near-white across the whole width.
  - The stage also takes the flash below, `+ w·63`: it stands where the original has its
    index-0 border, which is white for that tick. During the flash the band is the painting on
    white, as the original's tick 1 is.
  - Index 0 stays black, as the tables' entry 0 does.
- **Flash `w(t)`** (ruling PE-M3). This is classic's one-tick white entry 0, as a plateau
  with soft edges: `w = 1` on [1, 2], ramping linearly from 0 at 0.75 to 1 at 1, and from 1 at
  2 to 0 at 2.25. Index-0 texels and everything outside the band show `w·63`. A one-tick
  triangle never got above 0.5 at 120 fps or 0.34 at 60 Hz. With the plateau, every frame
  rate shows at least one full-white frame, and at 120 fps from t = 0 two do.
- **Sampling.** The squeeze can be 200:1, so a pixel covers many source rows.
  - **Catmull-Rom.** While `H/R ≥ 0.5`, smooth samples as TECHNO's smooth troll does: 4×4
    Catmull-Rom taps, each tap a palette lookup with fade and flash in 6-bit units, decoded
    before weighting. At t = 0 this is TECHNO's formula exactly. *Replaced with TECHNO's own
    change (sharp-pixels spec §4.4; TECHNO §4.6): `troll_at` samples through `picture_pixels`
    at TECHNO's level raised by `log2` of the squeeze, so it draws the bundled `troll` art,
    filtered, and without the art sharp pixels. It is still TECHNO's sample at t = 0.*
  - **Box.** While `H/R ≤ 0.25`, each column (4 Catmull-Rom columns horizontally) takes the box
    average of the source rows under the pixel's height. The box is at least one row wide. It
    is read from a prefix-sum texture.
  - Between the two, the results are mixed linearly in linear light, with
    `m = clamp((0.5 − H/R)/0.25, 0, 1)`.
  - Averaging happens in 6-bit display units, before the fade and the decode. The fade is
    affine in display units, so it commutes with the average; the decode does not, which is
    accepted.
  - The prefix sums hold, per painted column 44–276 and row boundary 0–400:
    - the running sum S of non-zero texels' 6-bit RGB;
    - the running count N of non-zero texels.

    With the `troll` art the sums are over the art's own texels instead (`sums::ArtSums`:
    932 × 1601 at 4×, each texel's 6-bit display value and a count of 1).

    A box's faded colour is `(N̄·f·63 + S̄·(64 − f))/64 + (1 − N̄)·w·63`, where S̄ and N̄ are its
    averages. A box is taken over the pixel's source rows inside the painting's 0–400 (at
    least one row); where it reads past them the edge rows extend, by at most the half row
    that least height adds. The stage needs no box: it is the blurred painting, read at the
    pixel's centre row.
- **The line** (t ≥ 13) is the band at `H = 1`.
  - Its half-length shrinks toward the dot's centre, unit x 160.5. Per side it is a fraction
    `ℓ(t) = clamp((136.5 − 3(t − 14))/120.5, 0, 1)` of the distance from 160.5 to that side's
    output edge.
  - ℓ is 1 until t = 19.33. That is when classic's eraser, which starts at x 20 and takes
    3 pixels a tick, first reaches the line's end at 40. ℓ is 0 at t = 59.5, where the two
    erasers meet.
  - The line's ends are antialiased over one output pixel.
- **The dot** (t ≥ 61) is a round spot of radius 0.6 units at unit (160.5, 120.6): pixel
  (160, 100)'s centre. Its edge is antialiased.
  - Its brightness is `b(t) = cos((t − 61)/120·6π)·31 + 32`, untruncated, in 6-bit grey, for
    61 ≤ t ≤ 120. It is `b(120) ≈ 1.38` after that.
  - From 59.5 to 61 the screen is black, as classic's tick 60 is.
- **Glow** (ruling PE5). An additive term in linear light, outside each shape only:
  `colour·k·exp(−(d/σ)²)`, where d is the distance in units to the shape's rectangle (the band
  or line) or disc (the dot).
  - Band and line: `colour` is the troll's mean 6-bit colour, faded by `f(t)` and decoded. The
    mean is the plain average of `palette[index]` over every texel in columns 44–276 and rows
    0–399, index-0 texels included (as black). That is the average a fully squeezed band
    shows, apart from the flash. `k = 0.5·f(t)/60·clamp(ℓ/0.1, 0, 1)` and `σ = 3` units. So the
    glow grows as the band whitens, and fades with the line's last tenth (from t ≈ 55.5)
    instead of popping off at 59.5.
  - Dot: `colour` is `b(t)/63` grey, decoded. `k = 0.8` and `σ = 1.5` units.
  - These constants are initial values. They may be tuned once while blessing the goldens; the
    final values go in the commit message.
  - The tonemap clamps to [0, 1].

### 4.4 Rendering

One full-screen pass, `effects/panicend/src/panicend.wgsl`, is drawn single-sample into the
target's resolved `view`. It is prepended with `srr_gpu::with_wgsl`, as TECHNO's pass is.

- **Uniforms**, one block a draw, written with `queue.write_buffer`:
  - the troll transform;
  - the style;
  - `R`, `H`, `c`, `f`, `w` and `ℓ`;
  - the dot's brightness and on/off state;
  - the mix `m`;
  - the glow colours and constants;
  - the output size.
- **Storage buffers:**
  - the troll palette (256 × `vec4<i32>`, 6-bit);
  - classic's DAC for the current tick (256 × `vec4<i32>`).
- **Textures:**
  - the troll's indices, `R8Uint` 320×400, its border filled as TECHNO's
    (`troll::painted_indices`), decoded by `srr-picture` (smooth; or the bundled `troll` art);
  - TECHNO's stage of the troll, `Rgba8Unorm` 117×200 (smooth);
  - the prefix sums, `Rgba32Float` 233×401 (with the art, its own: 932×1601), read with
    `textureLoad` (smooth);
  - classic's current frame, `R8Uint` 320×400. It is rewritten with `queue.write_texture` only
    when the whole tick changes.

The two smooth textures and the palette are built once. Smooth evaluates the band in closed form
per pixel, at most 16 taps and 8 prefix-sum loads. That is lighter than TECHNO's troll.

### 4.5 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks | continuous |
| collapse | the port's frames: tick 0 off-centre, then 50, 32, 26 … 4 rows, then the line | log-linear `H(t)` from full output to one row, centred |
| width | the frame's own pixels: band x 40–276 with the gap at 273–275, never cropped (PE-M2); black margins | full output width: the painting on its stage (TECHNO §4.6) |
| fade | `fadepals` steps | continuous `f(t)` |
| flash | entry 0 white for tick 1 | white on [1, 2], 0.25-tick ramps |
| line | erodes 3 px a tick from x 20 | continuous ends from the output edges to x 160.5 |
| dot | one cell, index 1, truncated pulse | round spot, continuous pulse |
| glow | none | band, line and dot |
| hold | frame 120 (entry 1 = 1) | dot at 1.38/63 |

### 4.6 Out of scope

- MNTSCRL, and the Ctrl and ESC skips of the cue wait.
- The original's 12-tick boot offset against the port (A53), and the DOS libm's rounding of the
  pulse's six exact angles (`docs/fidelity/panicend.md` §11).
- The tick-0 view's read past the port's 64,000-byte surface (fidelity §11). Rows 400–499 wrap to
  memory rows 0–99 of the left half, which are black in both the port and the replay.
- HDR, and any bloom beyond the analytic glow.

## 5. Testing

- **Music** (`srr-music`):
  - the §3.1 anchors;
  - the cue rule from tick 122 ends at 451;
  - the skip is silent and uncounted, as for TUNNELI;
  - the skipped music is GLENZ continued: the samples after the skip equal a fresh run's polls
    8,363–8,365, exactly.
- **CPU unit tests** (`effects/panicend`):
  - `decode()`'s pixels hash to the port's last TECHNO frame, and its painted columns are
    44–276;
  - the fade tables;
  - `copyline`'s pair duplication;
  - the replay's frames hash to the port's dumps (SHA-256 of the `.idx`) at ticks 0, 1, 2, 3,
    10, 13, 19, 20, 40, 60, 61 and 120, with the DAC values of §3 and the 60 pulse values;
  - the smooth curves at their knots;
  - ℓ at 19.33 and 59.5;
  - the prefix sums against a direct sum.
- **Golden images:** ticks 1.5, 4, 30 and 61, at 320×180 and 180×320, in both styles: 16 PNGs.
  - Every blessed PNG is looked at and compared by eye with the port's block-2 frame at the same
    tick.
- **Golden-free assertions:**
  - classic at 1600×1200 (4:3, 5 × 3 output pixels a 320×400 cell, 5 × 6 a 320×200 cell), at
    ticks 0, 1, 2, 10, 20 and 61: every cell centre equals the replay frame's palette colour
    within 1/255;
  - classic 9:16 at 468×832, ticks 4–20: every lit cell (columns 40–276) lands inside the
    output in its replay colour (PE-M2);
  - classic 9:16 at 466×828, tick 61: the dot's cell shows entry 1's colour;
  - smooth at 120 fps frame times from t = 0: at least two frames have `w = 1` (PE-M3);
  - black at 60, every pixel in both styles and shapes;
  - classic 320×180 at 1: every pixel outside the band is white;
  - the seam: smooth at t = 0 equals TECHNO's `TechnoPass` smooth at 3967, within the golden
    tolerance, at both shapes.
- **Effect:** pure function of time (cold render of 30.5 equals the render after 0, 2, 13 and 61);
  `duration()` is 452 ticks; after the end the last frame holds.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.

## 6. Rulings to confirm

- **PE1.** The music is block 2's: MUSIC1 from order 0 with 8,362 polls skipped (GLENZ
  continued), not the port's `--part panicend` order 37.
  - Why: `--part panicend` is unaligned (37:0 instead of 37:50) and draws blank frames (A63).
  - Cost if wrong: a slower start, from 8,362 discarded polls.
- **PE2.** The effect includes the post-PANICEND cue wait: 452 ticks, ending where MNTSCRL's
  first frame would be.
  - Cost if wrong: 4.7 s of a near-black screen with music at the end of a standalone play.
  - The alternative is 121 ticks.
- **PE3.** Classic is the port's block-2 chain, replayed from TECHNO's decoded troll and palette,
  and hashed against the block-2 dumps.
  - The port's own `--part` frames (blank) are not used.
  - The port's tick-1 frame (a 400-row frame showing memory rows 0–399, from the engine's
    sizing order) is kept as the port draws it.
- **PE4.** Recomposition.
  - Smooth: the CRT collapse covers the whole output. The band spans the full width: it
    squeezes TECHNO's whole rest frame, the painting on its stage (2026-11-19; before, the
    painted-edge extension of TC4 and TC6). The line runs from the output edges in to x 160.5.
  - Classic: the port's frame at TECHNO's troll placement, with clamp-to-edge and its own black
    margins.
  - Above and below the band is black in both styles. That black is the effect's content, not
    a bar.
  - Cost if wrong: look only.
- **PE5.** Smooth's liberties:
  - tick 0's off-centre squash is dropped;
  - the collapse is log-linear from the full output;
  - the flash is a plateau over ticks 1–2 with 0.25-tick ramps (PE-M3);
  - the vertical squeeze is box-filtered (prefix sums), mixed in from TECHNO's Catmull-Rom (now
    TECHNO's troll sampling, §4.3);
  - the dot is a round spot;
  - the analytic CRT glow, with tunable constants.

  Cost if wrong: look only.

## 7. Rulings from the final review

- **PE-M1.** Classic keeps nearest sampling. Where one unit is under one output pixel (e.g.
  180×320), the one-cell dot can vanish; at real output sizes it shows.
  - Cost if wrong: none at real sizes.
- **PE-M2.** Classic never crops its lit pixels: it fits columns 40–276 wherever TECHNO's troll
  transform would crop them (§4.2). 4:3 and 16:9 are unchanged.
  - Cost: a 4-unit black sliver beside the tick-0 strip, and a 1.7% scale jump at the classic
    TECHNO→PANICEND cut in 9:16.
- **PE-M3.** Smooth's flash is `w = 1` on [1, 2] with 0.25-tick ramps (§4.3), not a one-tick
  triangle, which never reached white at 120 or 60 Hz.
  - Cost if wrong: the flash is slightly longer than the original's.
