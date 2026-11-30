# Rulings made in review round 3 (2026-11-19)

The user watched every section of the Windows build in the smooth style at 16:9 and 9:16 and wrote
notes per section, ending: "Please use your judgment to propose and implement a fix." One section
below per note: the note verbatim, what was found, what was changed, what was deliberately not
changed, and what is left to the user's eye. Classic is byte-identical throughout unless a section
says otherwise. Measurements are of `--frames` exports (never dithered) on Dozen, an RTX 3090.

## TUNNELI: "Dots are too big."

### Found

- The smooth dot was a disc larger than the original's pixel. `effects/tunneli/src/dots.rs:80`
  (before) gave it the diameter `1.2 · √(z(d) / z(80))` reference units, 1.2 at the far end and
  2.31 at d = 6, where one unit is an original pixel's width and the original's dot is one pixel,
  1 × 1.2 units. Measured in exported frames (the width at half the peak, in linear light, of
  isolated dots at the model's centres; near = the rings at d 5.6 and 6.6 of frame 21 at 5 fps,
  far = the lone ring at d 79.98 of frame 20 at 70 fps):

  | output | near, before | far, before | near, after | far, after |
  |---|---|---|---|---|
  | 3840×2160 | 20.4 – 21.0 px | 10.8 px | 5.1 – 5.2 px | 2.6 px |
  | 2160×3840 | 20.4 – 21.0 px | 10.8 px | 5.1 – 5.2 px | 2.6 px |
  | 1920×1080 | 10.2 – 10.5 px | 5.4 px | 2.5 – 2.6 px | 1.6 px (the floor; 1.35 unfloored) |

  At 4K the original pixel is a 9 × 10.8 px block, so the far dot was as large as the pixel it
  replaced and the near dot twice that.
- The frame's mean linear light (frame 21, 3840×2160): classic 0.0090, smooth before 0.0186
  (twice classic), smooth after 0.0022.

### Changed

- Ruling: the diameter is `0.3 · √(z(d) / z(80))` units (`DOT_DIAMETER_FAR`, `smooth_diameter` in
  `effects/tunneli/src/dots.rs`): 0.3 at the far end, 0.58 at d = 6, 0.59 at the camera, a quarter
  of what it was and at every depth well under the original pixel. 0.3 is a quarter of the
  original pixel's height; it puts the far dot at 2.7 output pixels at 4K and at 1.35 at 1080p,
  just under the floor below. The square-root growth with nearness is kept as it was — cost if
  wrong: one constant.
- Ruling: the floor is 1.5 output pixels (`FLOOR_DIAMETER_PX` in `tunneli.wgsl`; it was a radius of
  0.7, written inline). A narrower dot is drawn 1.5 pixels across with its alpha scaled by the
  area ratio, so it keeps its light and not its size. 1.5 is the smallest diameter at which the
  one-pixel coverage ramp holds a moving point steady: over all positions on the pixel grid the
  summed coverage is 1.94 to 2.17 pixel areas (±6%) and the brightest pixel is covered by at least
  0.54; at 1.0 these are ±10% and 0.29 — cost if wrong: one constant.
- Ruling: a linear gain `(D(5) / D(d))² = z(5) / z(d)` on the colour (`smooth_gain`; 1 at the
  camera, 3.89 at the far end), a new instance field `Dot::gain`. A point this fine is seen by
  its light, colour × area, and the dot shrinks with depth; without the gain the far half of the
  tunnel would fall off faster than the original's fog. With it every dot gives the same share
  (0.23) of the light of the original's pixel of the same grey, so the fog and the 8-bright,
  8-dim bands keep the original's ratios. The brightest gained colour is 0.979 (a bright ring at
  d = 13.9): nothing clips. Tried without the gain in a prototype: the far wall was markedly
  fainter (mean light 0.0012 against 0.0022) — cost if wrong: set the gain to 1.
- The mean light does not depend on the output size beyond the coverage ramp's own excess:
  3840×2160 0.00223, 2160×3840 0.00223, 1920×1080 0.00238, 1280×720 0.00250 (frame 21).
- Tests (all failed before for the reason they name): the diameter at d = 80, 40 and 5 and its
  bounds; `gain · diameter²` constant and the brightest gained colour; on the GPU, the measured
  diameter of a ring's dots at 1600×1200 (6.0 px before at d = 80, 1.5 px now), the floor (centre
  `(size/1.5)²`, four neighbours a quarter of it), the gain, and the full smooth tunnel lighting
  fewer than half the pixels classic lights (before: 217,481 against 117,720).
- Re-blessed: the eight `tunneli-*-smooth-*` goldens. Classic: the 30 frames of a 5 fps, 6 s
  export are byte-identical before and after at 3840×2160 and at 2160×3840.

### Deliberately not changed

- The overall light is not kept: it is a quarter of classic's and an eighth of what smooth had.
  A white point a quarter of a pixel's area cannot give a pixel's light, and brightening the far
  dots further (full compensation against the original pixel) clips every bright ring nearer
  than d ≈ 58 to white and erases the bands there.
- No glow, bloom or halo around the points (the spec's §4.6 excludes post effects).
- The one-pixel coverage ramp is the repo's convention (DDSTARS, MINVBALL) and is kept; it gives a
  small window up to 15% more light than a large one (12% at 1280×720 against 3840×2160).
- DDSTARS's comets are 0.74 to 0.94 units across; they drew no remark and are left alone.
- Positions, timing, the fades, the portrait rotation and classic.

### Left to the user's eye

- Whether 0.3 to 0.59 units (2.7 to 5.3 px at 4K) is the right fineness: `DOT_DIAMETER_FAR` is
  the one number, and the light scales with its square.
- Whether the darker, sparser tunnel that fine points give reads right in motion, and whether the
  far wall around the mouth, now thin spokes of faint points where classic has a grey haze, is
  enough.

### After review: the size raised to 0.6

- Review found the first choice overcorrected: in fresh 4K exports (frame 14 at 2 fps) the tunnel
  had a fifth of classic's light and, seen at about 960 × 540, the far wall and the outer rings
  faded into black. The user asked for smaller dots, not a darker tunnel.
- `DOT_DIAMETER_FAR` (`effects/tunneli/src/dots.rs:85`) is now 0.6: 0.6 units at the far end, 1.18
  at the camera, 5.4 to 10.6 output pixels at 3840 × 2160 and 2160 × 3840 (the old discs were 10.8
  to 21; classic's pixel is 9 × 10.8). The gain is unchanged (it is a ratio of sizes). Each dot
  now gives 0.91 of the original pixel's light; the frame gives 0.95 of classic's (new GPU test
  `smooth_keeps_about_classics_light`, ticks 300, 490 and 800, 0.95 at each; it failed at 0.25
  before). Mean linear light of 4K frame 14: classic 0.0105, smooth 0.0032 before this, 0.0100 after.
- The tests that pinned 0.3 follow: `smooth_dots_are_fine_points` (0.6, 0.743, 1.1826),
  `smooth_dots_measure_as_fine_points` (3.0, 3.72, 4.86 px at 1600 × 1200) and
  `smooth_lights_fewer_pixels_than_classic` (now under three quarters of classic's lit pixels:
  74,447 against 117,720).
- The 1.5-pixel floor now acts only below about 1280 × 720. Re-blessed: the eight
  `tunneli-*-smooth-*` goldens again. Classic: 31 frames of a 5 fps export byte-identical at
  3840 × 2160 and 2160 × 3840.
- Left to the user's eye: the dots are now about the original pixel's width near the camera and
  half of it far away, round and anti-aliased. If they still read too big, 0.5 gives 0.66 of
  classic's light and 0.55 gives 0.8.

## 3DSINFLD: "This seems to have the same color banding issues that were fixed in PLZPART."

### Found

The window already dithers the final 8 (or 10) bits (`crates/srr-gpu/src/tonemap.wgsl`), so these
bands were made inside the effect. Smooth's colour path, end to end (`fs_terrain`,
`effects/sinfld/src/sinfld.wgsl:171-196` before): real heights (the tables averaged over 256
words, interpolated), a real palette index, two neighbouring palette entries interpolated by it,
a relief light from the tables' slope, a far fade, an sRGB decode into the linear `Rgba16Float`
target. Two of those steps were quantised:

- **The palette entries were the port's 6-bit integers** (`effects/sinfld/src/pass.rs:311-318`
  before, uploading `palette()`). The formula (`COMAN/MAIN.C:127-149`) has five truncating integer
  divisions, and they leave its ramps as stairs: over entries 14–127, 91 (R), 84 (G) and 73 (B) of
  the 113 neighbouring pairs are equal and the others step by up to 2, 3 and 2 six-bit units
  (green around entry 100: 27, 27, 27, 30, 30, 30, 30, 33). Interpolating between such entries
  draws each stair as a flat band and then a ramp of up to 12 8-bit codes: the contour bands.
- **The light's slope was one value a table word** (`sinfld.wgsl:106-122` before:
  `vec2(a + f·(b − a), b − a)`), and a rough one: neighbouring words of an averaged table differ
  by `(W[i + 128] − W[i − 128])/256`, the difference of two raw words. From one word to the next
  it jumped by up to 8/256 in W1 and 2/256 in W2, which moves the light by up to 5% (8 codes at
  display value 160; 1.5 codes rms): fine streaks along the corrugations.
- Not quantised, checked: the heights (multiples of 1/256, 1/512 of a palette step), the index
  (no nearest entry), `zwave`, the depth `j`, the fade; no 8-bit intermediate (the target is
  float); no nearest-sampled lookup other than the slope.

Measured on frame 20 of `--part 3dsinfld --frames … --fps 2` (tick 700.86), one hillside:

| line | before | after |
|---|---|---|
| 3840×2160, column 2400, rows 1200–1679, green 145→40 | 57 steps back, steps to 3 codes, 100 of 106 codes | none back, steps of 1, 105 of 105 |
| same, blue 255→172 | 105 steps back, steps to 5, 81 of 84 codes | none back, steps of 1, 85 of 85 |
| 3840×2160, row 1440, columns 2160–3059, blue 190→231 (after: 194→233) | 92 steps back, steps to 6 | none back, steps of 1, 40 of 40 |
| 1280×720, column 800, rows 400–559, green 144→40 | 18 steps back, steps to 4, 67 of 105 codes | none back, steps of 1, 105 of 105 |

Over a whole 3840×2160 frame (every 16th row and column), pixels whose second difference is 2
codes or more, per channel: 2.0%, 5.3%, 18.3% before; 0.10%, 0.19%, 0.22% after (the hills'
outlines). The same on frames 10, 35 and 50 and at 2160×3840.

### Changed

- Ruling: smooth draws `palette::smooth_palette()`, the same construction in real arithmetic,
  every division centred on the mean of what its truncation dropped (PLZPART's rule for `ease`,
  rulings of 2026-11-13): `a = (224 − e)·26/22 − ½`; R and B less ¾ after the `·9/6`, G less 13/16
  with its sine term shrunk toward zero by 31/64 (it truncates toward zero from either side);
  zero stays zero, 63 the ceiling, entries 0–7 black. Against the classic entries 8–127: within
  0.87, 1.76 and 1.0 six-bit units, mean 0.00, −0.11 and −0.04, rms 0.35, 0.57 and 0.47. Equal
  neighbours 91/84/73 → 57/41/11 (the constant runs only); largest step 2/3/2 → 0.59/0.79/0.59;
  distinct levels 14/28/41 → 57/73/103 — cost if wrong: the tone moves by under 2 six-bit units
  somewhere.
- Tried first: one constant for green too (13/16, no shrinking of the sine). It left green 0.92
  below the classic over entries 56–114 and 0.57 above it from 115, because the sine term is
  negative below entry 115 and its truncation toward zero raises it there. Shrinking it toward
  zero follows the truncation on both sides (mean −0.22 and −0.05).
- Ruling: the light's slope at word i is the averaged table's mean slope over the 256 words around
  it, `(Ws[i + 128] − Ws[i − 128])/256` (`world::slopes`), interpolated between words like the
  heights; the storage buffers hold a (height, slope) pair a word. It moves by at most 15/65,536
  a word (12 in W2). It is the heights' own central difference a window wide, so nothing new is
  filtered into the picture: the steepest slope is 0.84 of the plain difference's in W1 (whose
  largest values were its roughness) and 0.96 in W2 — cost if wrong: the relief light is a
  little softer on the shortest waves.
- The palette is written into the uniform block with each draw, by style; classic's values are
  what they were.
- Tests: `the_smooth_palette_has_ramps_where_the_classic_has_stairs`,
  `the_smooth_palette_stays_on_the_classic`, `the_lights_slope_is_continuous`, and on the GPU
  `smooth_gradients_have_no_bands` (the 1280×720 lines above: no step back, no step over one
  8-bit code, every code present; it failed before on "column green: steps back").
- Re-blessed: the eight `3dsinfld-*-smooth-*` goldens. Against the old ones the mean moves by at
  most 0.43 of an 8-bit code in any channel (green, −0.12 to −0.43); 4% to 12% of the pixels move
  by more than 3 codes, at most 12. Classic: the 58 frames of a 2 fps, 29 s export are
  byte-identical before and after at 3840×2160 and at 2160×3840.

### Deliberately not changed

- The heights. They stay the tables averaged once over 256 words; only the light's slope takes
  the mean over the window again.
- The palette's real kinks: red's peak at entry 37, the entries where red and green reach zero
  and blue reaches 63. They are the original formula's own clamps.
- The clamp of the lit colour at 63 (blue is already 63 from entry 116, so the light cannot
  brighten it further there).
- The sky's gradient, the far fade, the mesh, the timing and classic.
- Exports and `--frames` stay undithered 8 bits (ruling of 2026-11-13): a slow gradient there
  still shows its 8-bit steps, one code at a time. The sky is the slowest: 6-bit (0, 0.25, 1) to
  (2, 3, 10) over half the frame.

### Left to the user's eye

- Whether any banding is still seen in the live window at 4K, where the dither covers the last
  bit; the dim night sky is the place to look.
- Whether the slightly softer relief light (no streaks) is the look wanted.

## TECHNO: "Maybe smoother color gradients in the first part."

### Found

The first part is the rings: the blue ring level of the first pass (ticks 3–258) and the
interference of the second (259–1249). The gradients are the second pass's. Smooth's colour path
there (`rings_smooth`, `effects/techno/src/techno.wgsl:160-171` before): a real distance, a real
phase `φ = r^1.4/16`, a real shift `k`, then **`entry = ⌊φ − k⌋`** (`techno.wgsl:162` before) and
one of eight table colours (`ring_colour`, `techno.wgsl:132-135`), decoded into the linear
`Rgba16Float` target. The floor is the only quantisation on the path: every ring is eight flat
bands.

- The tables (`KOEA.ASM:442-476`; `PAL1`, `PAL2` in `effects/techno/src/rings.rs:27-47`) are
  ramps: `PAL1`'s red is 30, 60, 50, 40, 30, 20, 10, 0 and `PAL2`'s 0, 10, 20, 30, 40, 50, 60, 30.
  Read around the table each is eight samples of a triangle wave: `PAL1` rises 0 → 30 → 60 over
  two entries and falls 10 an entry over six; `PAL2` is its mirror image. The 30 is the midpoint
  of the short side, not a ninth colour.
- Measured on frame 10 of `--part techno --frames … --size 3840x2160 --fps 2` (tick 350.43), row
  1080: 3,840 pixels in 421 runs of one colour, the longest 115 pixels; 89% of neighbouring
  pixels equal. The bands are up to 115 pixels wide and 40 or 41 8-bit codes apart (6-bit 10:
  0, 40, 81, 121, 162, 202, 243), with two steps of 121 and 122 at the ring's edge. The same down
  column 1080 of the 2160×3840 frame: 509 runs, the longest 117 pixels, 87% equal.
- Not ramps, checked:
  - the first pass's `PAL0` (`KOEB.ASM:39-55`) is one blue entry and seven black: one level;
  - the overlay's ring bit `⌊r/12⌋ mod 2`, which picks the table: one bit, the interference
    itself;
  - the bars (1438–3395): the colour is the count of the four planes that cover the pixel, 0 to
    4, five flat colours by construction (`bars_smooth`, `techno.wgsl:230-256` before); the beat's
    pulse is already continuous in time (`bars::colour`);
  - the wipes: two flat colours, the flash continuous in time (`wipe::colours`).
- No other quantisation: the fade and the flash are real in smooth (`rings::smooth_params`), the
  wobble's power is real, there is no 8-bit intermediate and no nearest-sampled lookup.

### Changed

- Ruling: smooth's second pass reads its tables as ramps (`ring_ramp` in `techno.wgsl`,
  `rings::ramp`): entry e's own colour in the middle of its band, at `φ − k = e + ½`, and a
  straight line in 6-bit display units from each entry to the next, around the table (PLZPART's
  rule: `mix(palette[i], palette[i + 1], fract)`). Every table colour is still drawn, where the
  middle of its band was, so the design, the colours and the timing are the classic's; between
  them the triangle wave is drawn instead of its eight samples. This overrules "smooth rings
  keep crisp moving bands" of ruling TC2 (2026-11-02) for the second pass — cost if wrong: one
  function in the shader.
- The knots are the tables' integers. The greens are `v·8/9` and `v·7/9` truncated by the
  assembler (26 for 26.67, 53 for 53.33), up to 0.89 of a 6-bit unit under the real product;
  they are kept, so smooth and classic agree at every band's middle.
- The flash (1247–1249) flashes the tables first, as before, and ramps the result.
- Measured after, the same lines: row 1080 of 3840×2160 has 3,757 runs, the longest 10 pixels,
  3.5% of neighbours equal; 89% of the steps are 1 to 8 codes; the 36 steps over 32 codes are
  the overlay's ring edges. Column 1080 of 2160×3840: 3,758 runs, the longest 9, 3.1% equal.
- Tests: `the_ramps_pass_through_their_entries`, `the_second_pass_tables_are_triangle_waves`,
  `the_smooth_model_keeps_the_first_pass_and_ramps_the_second` (CPU), and on the GPU
  `smooth_rings_are_the_cpu_model` (1600×1200 at ticks 100.5, 350.43, 1000 and 1248 against
  `rings::smooth_point`, within 2 codes; it failed before at tick 350.43 with 202 for 216) and
  `the_second_pass_has_no_flat_bands` (1280×720: under 5% of neighbours equal; 68% before).
- Re-blessed: `techno-1000-smooth-320x180`, `techno-1000-smooth-180x320`,
  `techno-1248-smooth-320x180`, `techno-1248-smooth-180x320`.

### Deliberately not changed

- The first pass. Its one blue level on black stays a crisp band (a ramp would turn it into a
  soft pulse twice as wide): the 3840×2160 frames 0–7 of the 2 fps export (ticks 0–245) are
  byte-identical before and after.
- The overlay's ring edge, which stays hard: the picture keeps its hard-edged checker of two
  tables, and only the shading inside each cell is continuous.
- The bars' five flat colours and the wipes' two.
- The four samples a pixel, the motion, the fade, the flash, and classic.

### Left to the user's eye

- The ring's leading edge. With the ramp it is a soft rise over two bands (the table's own
  0 → 30 → 60), where the eight flat bands had two hard steps of 121 codes. A harder reading (a
  cut from 0 to 60 in the middle of the 30 band, one straight ramp between cuts) was mocked up
  and not done, because it drops the 30 and makes a larger step than the original has anywhere:
  the right panel of `A_rings_t350_alternative_1to1.png`.
- Whether the shaded-tube look this gives at 4K is the "smoother" that was meant.

## TECHNO and U2E: "In 9:16 aspect the transition that splits the screen in four sections weird. I think in this case we'd want to rotate the effect 90 degrees and start the animation with a strip at the top of the screen. There is a similar transition at the beginning of U2E that would also benefit from this."

### Found

- **TECHNO's four wipes, ticks 1303–1435** (`effects/techno/src/wipe.rs`; the white page from
  1250, bands from 1303, 1339, 1371 and 1404, beats at 1335, 1367, 1400 and 1432, white again at
  1436–1437, the bars from 1438). The shader split the *output's width* into four columns and
  cleared each from the output's top over `z/200` of the output's height, in every shape
  (`wipe`, `effects/techno/src/techno.wgsl:192-196` before; spec §4.1).
  - 3840×2160: each column is 960 × 2160 (1 : 2.25; the original's is 80 × 200 at 4:3, 1 : 3)
    and its edge falls 2160 pixels in 20 ticks (0.28 s).
  - 2160×3840: each column is 540 × 3840, a sliver 1 : 7.1, and its edge falls 3840 pixels in the
    same 20 ticks. Measured on frame 376 of a 20 fps export (tick 1317.6): column 0 is x 0–539,
    black down to row 2491 (64.9%). The four sections run along the frame's long side, so each
    beat drops one thin sliver the whole height: the picture reads as tall slats, not as the
    screen going in four parts.
- **U2E's intro, ticks 0–98** (`effects/u2e/src/u2e.wgsl:64-83` before; spec §4.2): a white
  column u ∈ [68, 253) of 320 at full height fades in over ticks 0–31, the sides on either hand
  brighten over 68–98, and the frame is white from 99 to 281. Three upright sections.
  - 3840×2160: the column is 2,220 × 2,160, nearly square, the sides 816 and 804 pixels wide.
  - 2160×3840: the column is 1,248 × 3,840 (x 459–1707), 1 : 3.1, between two slivers 459 and
    452 pixels wide and 3,840 tall. Again the sections run along the long side.
- Classic has no geometry of its own for either in portrait: the same columns in every shape.

### Changed

- Ruling: one rule for both, `srr_core::StripLayout` (`crates/srr-core/src/framing.rs`). A
  landscape or square frame (width ≥ height) is its own layout. In a portrait frame (height >
  width) smooth takes the layout of the same frame lying on its side, `height × width`, and
  shows it turned a quarter turn clockwise, the way TUNNELI turns its tunnel: the layout's left
  edge is the output's top edge, its top edge the output's right edge; output (x, y) is layout
  `(y, width − x)`. Only the transition's geometry turns; the timing, the flash and the colours
  are the same — cost if wrong: one function.
- TECHNO (`wipe_smooth` in `techno.wgsl`, the flag in `size.z`): in portrait the four wipes are
  four strips across the frame, each a quarter of the height, the first at the top, each cleared
  from the right edge toward the left. 2160×3840 is 3840×2160's wipe on its side: strips of
  2160 × 960, the edge travelling 2160 pixels. Measured on the same frame 376: the top strip is
  rows 0–959, black from the right edge to x = 759 (64.9% of the width); the three strips below
  are still the page.
- U2E (`fs_intro_smooth` in `u2e.wgsl`, the uniform `strip`): in portrait the column is a band
  across the frame and the sides are the strips above and below it. 2160×3840: the band is rows
  816–3035 (2,160 × 2,220), the strips 816 pixels above and 804 below.
- The direction is the turn's own: a clockwise quarter turn puts the first strip at the top, as
  asked, and makes "down" in landscape "leftward" in portrait. The other turn would start at the
  bottom.
- Unchanged, checked byte for byte between the build before and the build after
  (`--frames`, SHA-256 of every frame):
  - classic, 3840×2160 and 2160×3840: TECHNO ticks 0–1444 (207 frames at 10 fps), U2E ticks
    0–294 (43 frames at 10 fps);
  - smooth 3840×2160, 1600×1200 and 1200×1200: TECHNO's wipes (ticks 1251–1447, 57 frames at
    20 fps), U2E's intro (43 or 44 frames at 10 fps).
- The end states are the same in portrait: TECHNO all black at 1425 and all white at 1436, equal
  to classic's frames; U2E white from 99.
- Tests: `a_portrait_smooth_frame_lays_strips_out_on_its_side` (srr-core),
  `the_wipes_take_the_strip_layout`, `the_intro_takes_the_strip_layout`, and on the GPU
  `the_portrait_wipe_starts_with_a_strip_at_the_top` (every pixel at ticks 1312 and 1350 in
  180×320, 240×320 and 240×244; it failed before on pixel (0, 0)),
  `landscape_and_classic_wipes_keep_their_columns` (smooth 320×180, 320×240, 240×240; classic
  those and 180×320), `the_portrait_wipe_ends_as_before`,
  `the_portrait_intro_is_a_band_across_the_frame` (rows 68–252 of 320 at ticks 40, 85, 99 and
  200; it failed before) and `landscape_and_classic_intros_keep_their_column`.
- Re-blessed: `techno-1320.5-smooth-180x320` and `u2e-85-smooth-180x320`, the two smooth
  portrait goldens inside these transitions.

### Deliberately not changed

- Classic, in every shape: it is the original's picture recomposed, and stays byte-identical.
- Landscape, 4:3 and square frames in smooth.
- TECHNO's other motions in portrait: the bar field's slide off to the right (3348–3395) and the
  troll's pan in from the right (3445–3497) carry a picture or a field that must stay upright;
  the note is about the split into sections.
- U2E's first city frame at 282 and its fade to white: they have no geometry to turn.

### Left to the user's eye

- The sweep's direction inside a strip. A true quarter turn clears each strip from the right
  toward the left. If left to right reads better, it is one sign in `StripLayout::place` (a
  mirror, no longer a turn).
- Whether a frame just taller than square should already turn (it does: the rule is height >
  width, as `Framing::is_portrait`).

## TECHNO: "Leave the black border on the image. Same for all static images." and JPLOGO: "The way the black border is handled in this section is excellent! Please use this method when black boarders are needed."

(TECHNO's note goes on: "Maybe experiment upscaled versions of the image." That is another
section's.)

### Found

What every static picture's own edge is, and what each style showed at it and beyond it, read
from 3840×2160 and 2160×3840 `--frames` exports of the build before this change:

| picture | its own outermost rows and columns | classic, around it | smooth, around it (before) |
|---|---|---|---|
| BEGLOGO, `SRTITLE.UP` 320×400 | background index 1, white (three near-white texels on column 0); no frame | white, the picture's background continued (ruling BL3) | the same white |
| ENDLOGO, `PIC.UH` 320×400 | index 0, black; painted box 12–305 × 72–364 | black (BL3) | the same black |
| JPLOGO, `ICEKNGDM.UP` 320×400, strip columns 70–253 | painted to the edge: a white frame line two texels wide left (columns 70, 71) and right (column 253 and the original's added white byte), painting on rows 0 and 399; **no black frame** | black stage: 0 | the ambient backdrop of ruling JL-M2, 15–39 of 255 |
| TECHNO's troll, `TROLL.UP` 320×400 | columns 0–43 and 277–319 are index 0, black; the painting is columns 44–276 of every row, with no index 0 in it | 16:9: black, x 0–875 and 2973–3839 of 3840 (the border and beyond); 9:16: the top and bottom rows repeated, (65, 28, 69) above and (117, 101, 101) below (ruling TC4) | 16:9: columns 44 and 276 smeared to the frame's edges over the border, in streaks ((61, 81, 105) along row 1080; ruling TC6); 9:16: the repeated rows, as classic |
| PANICEND | the screen TECHNO leaves | the port's frames, black border | the band squeezed the smeared frame across the full width |
| LNS&ZOOM's face, `LENS.EXB` 320×200 | index 0, black, outside x 47–282, y 6–189 | inside the 4:3 frame the black border (x 480–902 of 3840 on row 150); outside the frame the painted edge smeared ((85, 93, 121), x 0–479; ruling LZ9) | the painted edge smeared over the border and the frame alike, x 0–902 on row 150 (ruling LZ8): the stones on columns 47 and 282 read as pipes to the sides, row 189's neck as two bars down a portrait frame |
| MNTSCRL, `HILLBACK` 320×200 | painted to every edge | a mirrored, blurred, darkened continuation (rulings MS3, MS-M3) | the same |
| CRED, 21 pictures of 160×100 | painted to the edge, or a render letterboxed or cut out on black | black: 0 | the ambient backdrop of ruling CR-M1 (JL-M2's), 1–20 of 255; the picture's edge an analytic rectangle |

- **What "the black border" is in JPLOGO.** The picture has no black frame of its own. The
  `BORDER` slot of `logos.wgsl` (`jelly_sample`, `effects/logos/src/logos.wgsl:190-192`;
  `STRIP_BORDER`, palette entry 65) is the original's white byte at the strip's right edge,
  part of the picture's white frame line. What is black around the picture in the original,
  and what the user saw handled well, is the stage: 28% of a 16:9 frame on each side, 44% of a
  9:16 frame above.
- **"The JPLOGO method", precisely** (`logos.wgsl:175-269`, `effects/logos/src/backdrop.rs`,
  rulings JL5, JL-M2, A6, SP8):
  1. The picture is drawn whole at one isotropic fit, its own pixels, sharp.
  2. Its edge is a hard edge anti-aliased over one output pixel at any size (four rotated-grid
     samples of the silhouette test).
  3. Nothing of the picture is repeated past its edge: the sample position stays half a
     footprint inside it, so a sample's box never reaches a texel outside.
  4. Where the original shows black around it, smooth shows the stage: the picture's colours
     in linear light, box-reduced 2×, blurred by a Gaussian of σ = 16 texels, stretched about
     the picture's centre, per axis, by the least factor ≥ 1 that covers the frame, keeping 70%
     of its chroma and 20% of its display brightness; and scaled by the square root of the
     share of the picture on screen while it enters.
  The stage is how JPLOGO meets the foundation's "no bars" rule (the final review's I1 called
  its black stage a bar, and JL-M2 answered it). So the two notes read together: no more smear
  over a picture's border, and where the original has black around a picture, JPLOGO's stage.
- **The cause of TECHNO's streaks.** Smooth replaced the border by the painting's edge
  columns: `troll` mixed in `picture_pixels` at x clamped to 44.5–276.5 by the weight `troll.z`
  (`effects/techno/src/techno.wgsl:332-335` before; `troll::rest`,
  `effects/techno/src/troll.rs:143-150` before; the sampler's clamp repeated the rows). The
  painting's edge columns are not flat, so the extension is horizontal streaks: at 4K each is a
  row 5.4 pixels tall and up to 876 pixels long.
- PANICEND squeezed the same extension: `troll_at` clamped x to 44.5–276.5
  (`effects/panicend/src/panicend.wgsl:103` before) and `box_column` clamped the column
  (`:132`).
- LNS&ZOOM: `face` clamped its position to the painted bounds
  (`effects/lnszoom/src/lnszoom.wgsl:101` before), and the texture's border held the clamped
  edge (`effects/lnszoom/src/textures.rs:28-38` before).

### Changed

- Ruling: one policy for every static picture in smooth. **The picture is shown whole, its
  own pixels, and nothing of it is repeated, mirrored or clamped past its painted edge. What
  the original shows black around it is, for a picture painted to its edge, JPLOGO's stage
  behind a hard edge one output pixel wide; for a picture that is a cut-out on a plain
  background, that background continued (BL3).** The stage is not flat black: it is what the
  user praised, and flat black would be the bars the foundation forbids — cost if wrong: one
  constant, `PICTURE_STAGE_GAIN` in `crates/srr-picture/src/picture.wgsl` (0 is black).
- The shared pieces (`crates/srr-picture`): `stage::build` is JPLOGO's backdrop builder,
  moved, and `logos::backdrop::build` calls it (its bytes are pinned by SHA-256, and JPLOGO's
  frames are byte-identical: 45 + 45 frames at 3840×2160 and 2160×3840); `picture_stage`
  (the map and the tone) and `picture_cover` (the share of an output pixel inside an edge) in
  `picture.wgsl`; `Stage::display`, the CPU twin the tests compare against.
- **TECHNO** (`troll_smooth`, `effects/techno/src/techno.wgsl:335`; spec §4.6). The painting,
  columns 44–276, on its stage, in every shape:
  - 16:9 (3840×2160): the stage is x 0–875 and 2973–3839, 20–31 of 255 on row 1080; the
    painting starts at x 876 with no pixel between ((28, 23, 21) then (61, 81, 105)).
  - 9:16 (2160×3840): the painting spans the width as before; above row 807 and below row
    3032 is the stage, with one blended pixel at each edge.
  - 4:3 and 1:1: the border's 44 and 43 columns are the stage.
  - The pan: the painting slides in whole, its left edge an edge; the stage's light is the
    square root of the share of the painting inside the frame (`troll::stage_shown`), black
    until it shows.
  - The flash: the stage takes the 6-bit offset as the original's border does (index 0 takes
    it too), so the whole frame flashes.
  - The decoded texture's border holds each row's edge texels (`troll::painted_indices`), so
    no filter tap or mip level along the edge blends in the border's black; none of it is
    shown. `Scene::Troll::rest` and `troll::rest` (TC6's weight) are gone.
- **PANICEND** (`band`, `stage_at`; spec §4.3). The band squeezes the frame TECHNO leaves, the
  painting on its stage: the painting's columns stay where they were, its rows squeeze with
  the rest, and its edges are edges in the band. The stage whitens with the fade as a painted
  texel does, so the band and the line stay near-white across the whole width, and it takes
  the flash as the original's index-0 border does, so at ticks 1–2 the band is the painting on
  white, as the original's tick 1 is. Smooth at tick 0 is still TECHNO's last frame.
- **LNS&ZOOM** (`face`, `effects/lnszoom/src/lnszoom.wgsl:101`; spec §4.7; rulings LZ7 and LZ8
  withdrawn for smooth). The face is the picture, whole, with its black border; beyond the
  picture the frame is the same black, the picture's own background. The stones end where the
  painting ends, as on the original's screen. No stage: the picture is a cut-out on black
  (every texel of its outermost rows and columns is index 0), so there is no edge and nothing
  to light. Row 150 of 3840×2160 is black to x 902; before, (85, 93, 121) to there.
- Already right, unchanged: BEGLOGO and ENDLOGO (the background continued, the same pixels as
  classic outside the picture), JPLOGO (the method itself), CRED (JL-M2's backdrop and an
  analytic edge since CR-M1).
- Tests (each failed before for the reason it names): `the_smooth_troll_keeps_its_border`
  (1600×900, 1200×900, 900×900, 900×1600: every pixel outside the painting's box is the
  stage's CPU value within 2 codes and at most 52, every pixel inside one painted pixel its
  palette colour, including the pixels beside the edge; before, pixel (0, 0) was
  (65, 28, 69) for a stage of 13), `the_smooth_trolls_border_flashes_with_it`,
  `the_smooth_troll_slides_in_on_its_stage`, `the_band_squeezes_the_border_too` (PANICEND, tick
  4, 1600×900 and 900×1600), `the_border_flashes_white_in_the_band`,
  `smooth_starts_where_techno_ends` (the seam, unchanged, failed in between),
  `the_smooth_face_keeps_its_black_border` (four shapes, ticks 20, 300 and 1000: every pixel
  outside the painted bounds and not under the ball is black), and on the CPU
  `the_painting_is_columns_44_to_276`, `the_stage_is_the_painting`,
  `the_stage_comes_up_as_the_painting_enters`, `the_face_keeps_its_black_border`,
  `the_backdrop_is_what_it_was` and `srr-picture`'s four stage tests.
- Re-blessed (14): `techno-3505-smooth-{320x180,180x320}`,
  `panicend-{1.5,4,30}-smooth-{320x180,180x320}`,
  `lnszoom-{20,530,1000}-smooth-{320x180,180x320}`.
- Classic, checked byte for byte between the build before and after (`--frames` at 3840×2160
  and 2160×3840): TECHNO's troll (37 frames at 4 fps, ticks 3329–3960), PANICEND (28 frames at
  70 fps), LNS&ZOOM (36 frames at 2 fps). Untouched smooth parts likewise: JPLOGO (both
  shapes), CRED (16:9), MNTSCRL (9:16).

### Deliberately not changed

- Classic, everywhere. It keeps the original's black border inside the 4:3 frame and its own
  earlier answers outside it: TECHNO's repeated top and bottom rows in 9:16 (TC4) and
  LNS&ZOOM's painted edge smeared outside the frame (LZ9). The user watched smooth; classic
  stays byte-identical. In `techno.wgsl` the classic function `troll_texel` lost a branch only
  smooth could take; classic's output is the same bytes.
- MNTSCRL's mirrored, blurred, darkened continuation (MS3). It is a scrolling landscape painted
  to every edge with no border of its own, the continuation is deliberate and documented, and
  the user's note on it is about the scene, not its border.
- The troll's fit: 9:16 still scales the painting to the frame's width.
- PANICEND's band still spans the whole width and its line runs from the frame's edges
  (ruling PE4), although the original's band is only as wide as the painting.
- The stage's blur, saturation and gain are JL-M2's numbers. CRED keeps its own builder (it
  weights by the artwork and raises the gain for its night pictures).

### Left to the user's eye

- The troll's stage is dark (20–31 of 255 in 16:9) and takes the painting's colours: warm
  beside the rock, bluish beside the sky. If plain black reads better there, it is the one
  constant above, which CRED and JPLOGO do not share.
- LNS&ZOOM in 16:9: the stones now end 47 and 37 columns short of the 4:3 frame, as in the
  original, with black to the frame's edge; the "pipes" are gone because they were smear, not
  artwork. In 9:16 the ball enters and leaves over black, where only its tint, glint and rim
  show.
- PANICEND's flash: for the two ticks of the flash the band is now the painting on a white
  frame; before, the band's sides were the smear, in its colours.
- Classic still shows the smears outside the 4:3 frame in LNS&ZOOM and TECHNO (9:16). If the
  note was meant for classic too, they are rulings LZ9 and TC4.

## JPLOGO: "In 9:16 the image end up at the bottom of the screen. Would be nice if it ended up centered."

### Found

- JPLOGO's frame was anchored at the floor in every shape: `transform` put the output's bottom
  edge at unit 240, row 400 (`Kind::Jp => REF_H - eh`, `effects/logos/src/pass.rs:85` before;
  ruling JL2). The fit is `fit_inside(240, 240)`, so a frame no taller than it is wide is 240
  units tall and the picture's 400 rows fill it; a portrait frame is taller than the picture,
  and all the spare height was above it.
- Measured on the 2160×3840 export at rest (frame 40 at 4 fps, tick 701): the picture is rows
  1680–3839, 2,160 tall: 1,680 rows of stage above it (43.8% of the frame), none below.
  Classic is the same.
- The spring never passes the floor: `y2` is at most 400 (`spring_tables`,
  `effects/logos/src/jelly.rs:92-98`), and `y1` reaches −132 at counter 91 (tick 175).
- The entry's scale `k` was the output's height in rows over 400 (`entry_scale`,
  `pass.rs:98-101` before; ruling JL3), 1.778 in 9:16, so the falling picture started just
  above the frame and landed on the bottom edge at tick 83.

### Changed

- Ruling: in smooth the settled picture, rows 0–400, is centred between the frame's top and
  bottom edges (`jp_frame`, `effects/logos/src/pass.rs`). In a portrait frame the floor is
  mid-frame, with as much stage below it as above the settled picture; the picture drops onto
  it, squashes, bounces and settles there. The spring, the bounce, the squash, the widths and
  every tick are what they were: only the frame around them moved — cost if wrong: one line,
  the `Style::Smooth` arm of `jp_frame`.
- What follows from it: the entry's scale is the rows from the frame's top edge to the floor
  over 400, `(height + 400) / 800` for smooth: 1.389 in 9:16 (it was 1.778). The picture still
  starts just above the frame at tick 0 and lands at tick 83; it falls 556 rows instead of
  711, so a little slower, nearer the original's 400. The backdrop follows the jelly as
  before, and now lights the stage below the floor too.
- 9:16 shows rows −155.6 to 555.6, so the top's flight to row −132 is still inside the frame,
  23 rows (2.9% of the height) from the top edge.
- Measured after, same frame: the picture is rows 840–2999, with 840 rows above and 840
  below.
- Landscape, 4:3 and square frames are unchanged, to the byte: there the fit is 240 units
  tall, so centred and floor-anchored are the same frame. Checked on `--frames` exports, 45
  frames at 4 fps each: smooth 3840×2160, 1600×1200 and 1200×1200; classic 3840×2160 and
  2160×3840.
- Tests: `the_settled_picture_is_centred_in_portrait` (180×320, 360×640, 300×400 at ticks 464
  and 700; it failed before with "140 rows above the picture, 0 below"),
  `the_portrait_entry_lands_on_the_centred_floor`,
  `the_classic_picture_rests_on_the_bottom_edge`,
  `the_settled_picture_fills_a_landscape_frame`, and `the_transforms` (both styles' frames and
  entry scales).
- Re-blessed (5): `jplogo-{40,100,235,300,635}-smooth-180x320`. Every landscape golden and
  every classic golden holds.

### Deliberately not changed

- Classic. It has the same off-centre rest position in portrait (ruling JL2) and keeps it,
  byte for byte.
- The floor's height in the animation: the jelly still lands on row 400 and never passes it.
  No floor is drawn; in landscape it is the frame's edge, in portrait now only the place
  where the picture stops.
- The fit: the picture is the same size in every shape.
- Portrait frames less tall than 1 : 1.66. A portrait frame of width w and height h now shows
  `200·(h/w − 1)` rows above row 0, and the flight needs 132. 9:16 has 155.6; 3:4 has 66.7, so
  there the top 65 rows of the jelly leave the frame at the peak of the bounce (tick 175),
  where classic's floor-anchored frame shows them. That is the price of a centred rest
  position at a fixed size, and it is what landscape has always done (all 132 rows, ruling
  JL-M3); no rule that keeps the flight in such a frame also centres the settled picture.

### Left to the user's eye

- The landing in portrait. The picture now stops and squashes on a floor that is not a screen
  edge, three quarters of the way down the frame. If that reads as landing on nothing, the
  alternatives are a drawn floor (a line or a shadow) or keeping the bottom-edge landing and
  easing the settled picture up to the centre afterwards; neither was built.
- The top of the bounce comes within 23 rows of the top edge in 9:16 (it was 179).

## ALKU: "Fonts have sharp edges but are wave and look a bit odd."

Ruling **R3-T1**: the shared glyph builder traces each glyph to a vector outline and stores the
exact distance to it. The parts sample it once.

### Found

- The text in all three smooth parts is drawn through one path. `crates/srr-text` builds a
  signed-distance atlas from each font's coverage bitmap. The parts draw a one-pixel ramp of it:
  ALKU in `effects/alku/src/glyphs.wgsl`, CRED and ENDSCRL in
  `effects/credscrl/src/credscrl.wgsl`'s `fs_glyph`. No other part draws text through it (MNTSCRL
  only borrows its f16 helper).
- The edge was the 0.5 iso-line of a Catmull–Rom upsampling of the coverage
  (`crates/srr-text/src/lib.rs:139-187`, the threshold at `:178`, before). Three faults followed
  from that:
  - **Ringing.** Catmull–Rom overshoots about 7% past a step. Every stroke end and serif swelled
    into a knob, so the F's serifs and the ends of r, e and C read as dog-bones.
  - **Wobble.** The iso-line followed the pixel art's staircases and its grey levels. These are
    hand-placed 10/63 and 30/63 pixels, not a smooth edge, so the bowls of u, o, d and C waved and
    bulged. The 0.5 cut ran close to ALKU's half-tone (30/63 = 0.476).
  - **Smoothing.** The shaders' 9-tap disc average over 0.3 units (`glyphs.wgsl:31,61-74`,
    `credscrl.wgsl:19,106-118`, before; ruling AK-S2) rounded the notches. It also rounded every
    corner and could not remove the knobs.
- The mechanism is pinned by a test. The new `a_bowl_turns_one_way` (`effects/alku/src/lib.rs`)
  walks the outer edge of ALKU's o at 2° steps. Against the old builder it found the edge turning
  back at over 30 of 180 points, the worst by 0.019 units². The new builder turns one way only.
  `a_stem_is_straight` (the left edge of F's stem, at 12 samples per unit, which is 4K) was
  already straight before and is kept as a guard.

### Changed

- **`crates/srr-text/src/outline.rs`** (new): the tracer. Steps:
  1. The ink is the pixels of coverage at least `INK` = 0.4. That is ALKU's level 2 and up,
     CRED's 4/9 and up, and ENDSCRL's 2/3 and up. At 0.5, CRED's 4/9 would be out, and the slit
     that opens its A's counter became a black notch.
  2. The boundary loops are cut into pieces. A run whose turns bend the same way is a flat side of
     its own and stays on the pixel edge. The runs between are cut into the fewest regular
     staircases. An end step longer than every step between it is a flat, not part of the slope
     (otherwise ENDSCRL's X lost its foot serif).
  3. Each piece's line is fitted through its unit steps. Each step is moved out along the
     piece's normal by its two pixels' shares of the grey excess. That excess is coverage − 1 for
     ink and coverage for outside, shared between the steps a pixel borders, and it is
     `a + b − 1` for a straight anti-aliased edge. So the lines keep the glyph's area, and a run
     leans where its greys lean (CRED's A).
  4. Bends of 70° or more stay corners when the corner pixel is full (convex) or empty (concave).
     Bends of 110° or more stay corners in any case: those are acute stroke ends. A bend between
     two staircases never stays a corner: it is a bowl turning fast, and C's counter came to a
     point without this.
  5. Every other bend is a quadratic fillet over up to half of each side. Each loop then moves out
     by the area its fillets cut, divided by its perimeter, so round letters keep their weight.
  6. Holes of at most 2 pixels, all of them grey, are shading and are filled. ALKU's r has one in
     its ball terminal, and it showed as a black dot.
- **`crates/srr-text/src/lib.rs`**:
  - The field is now the exact distance from each 8× sample to the outline (inside by non-zero
    winding, segments bucketed per unit cell), clamped to ±2 as before.
  - The atlas layout, pad rule and cells are unchanged, so the parts' passes are too.
  - New `Atlas::field_at` samples the atlas as the GPU does, for tests.
  - `THRESHOLD` became `INK`.
- **Shaders**: `glyphs.wgsl` and `credscrl.wgsl` take one bilinear sample. `SMOOTH_RADIUS` and
  the unused `per_unit` varying are removed. Fades and dissolves are untouched: they act on the
  coverage target after this pass.
- **Measured**, as Σ area / Σ coverage, overall and per glyph:

  | font | before | after |
  |---|---|---|
  | ALKU | 0.986 (0.969 – 1.002) | 0.999 (0.981 – 1.062) |
  | CRED | 1.0007 (0.80 – 1.014) | 1.009 (0.93 – 1.06) |
  | ENDSCRL | 1.0028 (0.95 – 1.021) | 1.003 (0.97 – 1.05) |

  The heaviest glyph is v, at +6%: its diagonals.
- **Tests**:
  - new: `a_stem_is_straight` and `a_bowl_turns_one_way` (ALKU, real font), and in srr-text
    `a_grey_edge_is_placed_by_its_coverage` (a 0.25-grey column moves a straight edge to 5.25 ± 0.01),
    `a_grey_pinhole_is_shading_and_an_empty_one_a_counter`, and three tracer unit tests;
  - `a_square_has_a_signed_field` is now exact, to f16 precision, corners included;
  - the parts' mask-statistics tests carry the new measured values.
  - Two checks were loosened, each with its reason in the test:
    - ALKU: "every cell within 1/3" became 99.1%. Where a diagonal meets a serif, the line takes
      the corner pixel (M, v and the Dolby logo; a few cells flip whole).
    - CRED and ENDSCRL: "every full-ink pixel's centre at least 0.2 inside" became "at most 8 per
      font within 0.05 of the edge, none past +0.5". The worst is ENDSCRL's N at its top serif,
      +0.46 units of a 1.2-unit pixel. CRED's K, R, Y and / lose a little of their last full
      pixel to the fillet at the bottom row.
- **Specs**: ALKU §4.7 (steps 2–4), §4.7.1, AK6 and AK-S2 (marked superseded), and CRED/ENDSCRL
  §4.4.

### Deliberately not changed

- The fonts' metrics, placement and advance, and the 1 × 0.6 (1 × 1.2) pixel shape. The atlas
  resolution (8× per font pixel) and the ±2 clamp are unchanged as well.
- The coverage convention c = palette brightness (T/63, v/9, v/3). This is what classic shows,
  and the weight test compares against it.
- Classic: it draws the bitmaps and never touches this path. No classic golden moved.
- Vector-quality fitting à la potrace (curve optimisation, corner penalties). The line-and-fillet
  tracer is simple, deterministic and fast (both CRED/ENDSCRL atlases in under 0.5 s in a debug
  build), and it removed the defect.

### Left to the user's eye

- A few interpretations of the pixel art are now visibly deliberate rather than blurred:
  - the t's ascender is a sharp wedge;
  - CRED's A has a narrow, flask-shaped counter (classic shows a one-pixel slit that widens in
    grey);
  - the d has a small knob where its bowl meets the stem at the foot;
  - diagonals that meet serifs (M, N, X) are cut on the slope, a pixel shorter at the corner.
- Bowls are drawn from a few straight pieces joined by fillets, which can read faintly faceted at
  4K: the o, and the bowls of CRED's 6 and 9.

## ALKU: "Landscape background is too blocky."

Applies to the landscape canvas (`effects/landscape`), which ALKU, U2A and PAM share.

### Found

- Since the sharp-pixels work (spec 2026-11-13 §4.9, ruling SP5), smooth drew the 1× canvas
  (640 × 950: the star-field sky, the 640 × 150 `HOI.U` band, the mirrored ground) through
  `picture_pixels` at `effects/landscape/src/landscape.wgsl:74-77` (before): every original pixel
  a crisp block, 12 × 14.4 output pixels at 3840 × 2160 and 6.75 × 8.1 at 2160 × 3840. The rock,
  the purple dither of the horizon glow and the stars all read as blocks.
- The ground was already blurred toward the viewer (`LANDSCAPE_GROUND_BLUR`, ruling AK-M2), but its
  first rows below the band edge were the same blocks, with a sheared footprint (SP14) to keep their
  edges one pixel wide.
- Pinned by the new test `the_smooth_landscape_is_the_filtered_canvas`
  (`effects/landscape/tests/landscape_gpu.rs`): on the old shader it failed at 4K magnification
  ("band, lod -3.58, pixel 1361": a block's flat colour against the filtered value).

### Changed

- `landscape_canvas_at(pos, lod)` is `picture_sample` (de-ringed Catmull-Rom over the canvas's
  mips) at every magnification, for the 1× canvas and for the 2× canvas of `hoi` art alike. The
  hand-over of the sharp sampler is not forced: the landscape no longer calls it. The canvas stays
  1×: a 2× canvas of doubled pixels filters to the same picture.
- The ground keeps its level and blur floor (`l = max(own − magnified, BLUR·magnified)`). Its
  footprint `fwg` and the shear term were only for the sharp rule and are removed (SP14 void).
- PAM: the delta `s.a·(s − b)` now samples the background page `b` with `picture_sample` too
  (`effects/pam/src/pam.wgsl`, `pam_delta`). Without that, the filtered base minus a sharp `b`
  would have drawn full-contrast slivers of the landscape's block edges inside the explosion. The
  explosion frames `s` stay sharp (the PAM note is a separate item).
- Tests: `the_smooth_landscape_is_the_panorama_pixels` (the sharp rule) became
  `the_smooth_landscape_is_the_filtered_canvas`. Part 3 of `the_ground_runs_on_from_the_band`
  (the sheared footprint) and its helpers `interior`/`canvas_texels` were deleted.
  `smooth_at_a_whole_frame_is_the_frames_pixels` (PAM) now checks the frame's pixels only inside the
  explosion: 12,440 interior pixels, 0 off by more than 2/255. Outside the explosion smooth shows
  the filtered landscape.
- Specs: sharp-pixels §4.9 carries a reversal note; rulings SP5 and SP14 are annotated (the user
  reversed this for the landscape on 2026-11-18).

### Deliberately not changed

- Classic: it reads the index panorama and never touches the canvas. No classic golden moved.
- `picture_pixels` and its hand-over stay for every other picture that uses them, PAM's explosion
  frames included.
- The canvas's star field. Item B below replaces the stars.

### Left to the user's eye

- The rock and the horizon dither are now soft at 4K, as they were before sharp pixels. They are
  not upscaled. An upscaled `hoi` (replacement art, the 2× path) would be the next step if the
  filtered 1× picture reads too soft.

## ALKU: "Stars are too blocky. Maybe we can generate nice sharp twinkling stars?"

Applies to every user of the landscape canvas: ALKU, U2A and PAM (hold and explosion).

### Found

- The stars were pixels of the canvas: the band's own (`HOI.U` entries 1–11 and 48–52) and the
  star field above it (`canvas::sky_index`, entries 1–11). Under sharp pixels each was a
  12 × 14.4 px block at 3840 × 2160; under the filtered sampler of item A each became a soft
  12-px blob. Either way the size is the source pixel's, not a star's.
- The star texels are unambiguous in the data: in the band they lie only above the ridge, in
  clusters of 1–4 texels (8-connected: 1,037 single, 86 pairs, 9 triples, 2 quads), and the palette
  gives them a near-grey colour no rock or sky entry has.

### Changed

- **Detection** (`effects/landscape/src/stars.rs`, `stars::find`, run at load in
  `canvas::build`): a star texel is near-grey (channels within 3/63) and at least 6/63 bright;
  star texels cluster 8-connected; a cluster of at most 4 texels whose every neighbour is sky
  (entry 47, the glow 22–46, or black) is a star. The star field's two larger clusters (5 and 6
  texels, made by the hash) are split into their texels. Result, pinned by `the_stars_are_found`:
  **1,131 stars in the band** (1,241 of its 1,244 star texels), **5,452 in the star field**, 11 with
  a glint. Deliberately not caught: the three single texels that touch the rock at (628, 65),
  (376, 93) and (282, 98); they stay picture detail. The band has no horizon lights; the text is
  never in the picture.
- **Removal**: each star texel takes the index of the nearest non-star texel of its row (left on a
  tie), so the canvas and PAM's background page (`pam::pass::starless_page`) are plain sky there
  and the filtered sampler shows no ghost. Classic's index panorama and PAM's frame masks keep the
  original pixels.
- **Drawing** (`landscape.wgsl`, `landscape_stars_at`, inside `landscape_smooth` for the sky and
  band): each output pixel looks up a star map (`R32Uint`, 640 × 550, a star's index at the texel
  under its centre) in the 1–3 texels per axis a star can reach and reads the stars from a storage
  buffer. Each star is a Gaussian integrated over the output pixel (its light is the same at every
  sub-pixel position, so a pan does not shimmer), peak about its brightest texel's colour through
  the landscape's own palette (HOI's or PAM's grade), full width at half maximum
  `0.8·√(px per unit)` within 1.5–3.2 px: 2.8 px at 3840 × 2160, 2.1 at 2160 × 3840, 2.0 at
  1920 × 1080, 1.5 at 320 × 180; per star ×0.8–1.2 by brightness and cluster size. The 11 stars of
  at least 1.3 white texels of light get two thin arms at 15% of the peak, about 6 px long at 4K.
  The light fades to 0 at a fixed reach (2.25 diameters) on every side.
- **Twinkle**: brightness `1 − depth·(½ + ½ sin 2π(rate·clock + phase))`, from a hash of the star's
  index: rate 0.5–3 Hz, any phase, depth 20–40%, never off. The clock is one landscape clock in
  ticks, so the hand-overs stay seamless: ALKU `t` (held from 5549), U2A `5549 + t` (held from
  1551), PAM `7100 + t` (`landscape::stars::{ALKU,U2A,PAM}_CLOCK`, checked against
  `alku::timeline::END` and `u2a::timeline::TEARDOWN` in the hand-over tests). It is set per draw
  with `LandscapeGpu::set_clock`; export, goldens and seeking are deterministic.
- **In front of the stars**: ALKU's titles and fades are composited after the landscape; U2A's
  ships are drawn after it; PAM takes the stars out by the explosion frames' mask coverage
  (`base − a·stars + D`), as the frames cover the picture's stars.
- **Cost**: measured on the RTX 3090 (Dozen), ALKU smooth at 3840 × 2160 with 4× MSAA: 0.49 ms a
  frame, 0.41 ms with the stars switched off (2160 × 3840: 0.54 and 0.40 ms).
- **Tests**: `the_stars_are_found`, `the_twinkle_is_gentle_and_varied` (unit);
  `a_star_is_a_sharp_point_on_dark_sky` (a lone white star at 4K: peak 0.59 at its dimmest
  twinkle, depth 0.375; from 6 px out the frame is the starless canvas, which is dark sky),
  `a_star_twinkles_in_place` (half a period apart: light ratio 0.62496 against 1 − depth =
  0.62494, the same shape; the same clock gives the same frame), `the_stars_do_not_shimmer_under_a_pan`
  (rewritten for the points: within 1% at 1:1 and at 4K), `the_starless_page_is_b_without_the_stars`
  (PAM). `the_hold_is_u2as_last_frame` now compares PAM's tick 0 with U2A's last frame and checks that
  the hold changes only at the stars (`stars::on_screen`); U2A's tests that compare the landscape at
  two ticks pin the clock (`smooth_at_clock`).
- The art README: a `hoi` replacement must be painted without its stars.

### Deliberately not changed

- Classic: the picture's star pixels, untouched. No classic golden moved.
- The star field's statistics and hash (`STAR_COUNTS`, `sky_index`): the stars are where they were.
- The stars' peak brightness is the source colour. A dim star (entry 1, 10/63) stays faint.

### Left to the user's eye

- The sky carries much less light than with blocks: a star is now ~3 px, not 155 px of colour. The
  faint ones (entries 1 and 4–11) are barely visible at 4K, and nearly gone in PAM, whose grade
  is darker. If the sky reads too empty, the next step is to lift the dim stars' peaks.
- The twinkle depth (20–40%) and the glint (11 stars, 15%) are restrained guesses.

### After review: a rich star field

The first batch over-corrected. At 1:1 the points looked right, but at viewing distance the sky
was nearly empty: a star that had been a 12 × 14 px block kept about 5% of its light, and the dim
grey stars vanished, in PAM's grade almost entirely. The user asked for nice sharp twinkling
stars, not for fewer stars.

**Found** (3840 × 2160 smooth, boxed down 4× in linear light to 960 × 540; "lit" = sky pixels
whose brightest channel is more than 10/255 over the darkest of their 7 × 7 neighbourhood;
"light" = mean linear luminance of the sky rows; original look = `main` before this round, block
stars):

| frame (sky rows at 960) | original look lit / light | first batch | now |
|---|---|---|---|
| ALKU 45 s (0–320) | 9,754 / 0.003812 | 935 (10%) / 0.000402 (11%) | 6,390 (66%) / 0.001746 (46%) |
| U2A 8 s (0–210) | 5,886 / 0.005277 | 721 (12%) / 0.000465 (9%) | 5,008 (85%) / 0.002219 (42%) |
| PAM 4 s (0–200) | 2,457 / 0.000477 | 69 (3%) / 0.000272 (57%) | 2,032 (83%) / 0.000419 (88%) |

Also ALKU 45 s at 2160 × 3840 (boxed 2× to 1080 × 1920, rows 0–1000): 70% lit, 44% light; at
1920 × 1080 (2×, rows 0–320): 66%, 46%. The stars' light is dominated by the 835 white ones
(two thirds of it in the block picture): a white block at 4K is 168 px of full white, which no
fine point can carry, so the light ratio is bounded by how large the white stars may grow.

**Changed** (`effects/landscape/src/landscape.wgsl`, `stars.rs`, `gpu.rs`):

- **Size**: the core is 0.38 of a source pixel across at half maximum (`LANDSCAPE_STAR_D`,
  `/px` instead of `0.8·√(1/px)`): 4.6 px at 3840 × 2160, 2.6 at 2160 × 3840, 2.3 at 1920 × 1080,
  within 1.8–6 px (floor 1.6 px for a small star). Per star `Star::size` is 0.85 (dimmest) to
  1.35 (a white texel), up to 1.45 for the brightest clusters: bright stars a little larger.
- **Lift**: the peak colour is the star's colour through the landscape's palette times the gain
  that lifts its HOI luminance L to L^0.5 (`stars::lift`, `LIFT`), hue kept, no channel past 1:
  entry 1 (10/63 grey, L 0.022) peaks at 0.15, entry 2 (30/63, 0.19) at 0.44, white stays 1;
  the order of brightness is kept. The gain comes from HOI's luminance, so PAM's grade dims the
  stars as it dims the picture (an L^0.5 lift of PAM's own darker colours lit 139% of the
  original's pixels: dim stars brighter than they ever were).
- **Halo**: a second Gaussian at 10% of the core's peak, 2.2× as wide as the core's unclamped
  size, windowed to end smoothly at 3 of its deviations (`LANDSCAPE_HALO`, `_WIDTH`). At small
  windows the core is held at its floor but the halo is not, so it stays inside the star's texel
  (otherwise PAM's `smooth_at_a_whole_frame_is_the_frame` saw it 2 texels out).
- **Twinkle**: `1 − ½·depth·sin(…)`, about 1 instead of `1 − depth·(½ + ½ sin)`, which had
  dimmed every star by depth/2 (15% on average). Same depth, rate, phase and clock.
- **Glint** (the same 11 stars): arms at 25% of the peak (15% before), falling off over 0.8 core
  diameters (0.6), ending with the halo, so the brightest read as sparkles next to the larger
  core.
- **Lookup**: `stars::near` lists, for each texel of the sky grid, the star images (mirrored past
  the ends) within 3 units across and 2.5 rows down of it (321,739 entries, at most 8 a texel,
  0.91 on average); the star map texture now holds each texel's offset and count, and a new
  storage binding (8) the entries. A pixel does one lookup instead of a window of texels. The
  light is a round disc of the frame's reach (4.2 core diameters, at most 3 units), so nothing
  ends in a square.
- **Cost** (RTX 3090, Dozen, ALKU smooth at 45 s, 4× MSAA, 300 frames into one target, best of
  5): 3840 × 2160 0.36 ms a frame (first batch 0.38 ms; with this look on the old 7 × 7 window
  lookup it was 0.80 ms); 2160 × 3840 0.38 ms (0.51 ms).
- **Tests**: `the_sky_is_a_rich_star_field_at_a_distance` (ALKU, 1920 × 1080 at 45 s boxed 4×:
  smooth lights 0.753 of classic's sky pixels and carries 0.459 of its light on Dozen; bounds
  0.6–1.3 and ≥ 0.4. 9:16 is not compared: classic letterboxes its picture there).
  `the_near_lists_hold_the_stars_in_reach` (unit, brute force at seven texels, the ends among
  them). The GPU star tests draw the star alone through a new probe mode
  (`landscape_star_light`, factored out of `landscape_stars_at`) so the neighbours and the clamp
  do not enter: `a_star_is_a_sharp_point_on_dark_sky` (lone white texel at 4K: peak 0.88 at
  twinkle brightness 0.81, half-maximum diameter 6.86 px against the core's 6.16, round: the 2%
  edge 17 × 17 px filling 0.83 of its box, a square would be 1; 89% of the light within the
  FWHM; the frame is the starless sky from 20 px out, and the canvas under it is dark),
  `a_star_twinkles_in_place` (ratio (1 − d/2)/(1 + d/2), the same shape),
  `the_stars_do_not_shimmer_under_a_pan` (the star alone, so stars at the probe's edge no longer
  count). PAM's `smooth_at_a_whole_frame_is_the_frame` checks pixels whose 5 × 5 frame
  neighbourhood is uniform (3 × 3 before): smooth's stars are about 2 px across at 320 × 180 and
  their light reaches 2 texels.
- Specs: the ALKU spec's star note.

**Kept**: the positions, the pan, scroll and wrap (mirrored images), the 11 glints, the twinkle's
rate, phase and depth on the one landscape clock, the hand-overs ALKU → U2A → PAM (their tests
pass unchanged), hiding behind the titles, ships and the explosion, and PAM's per-frame star
visibility (`star_visibility`, unchanged).

**By eye** (`/home/ew/.cache/srr-scratch/round3/impl/stars/evidence/`): at 960 × 540 the field
reads as rich as the original's, the bright stars a little less dominant (the lift compresses
the dim-to-white contrast); at 1:1 every star is a round point with a soft edge, no square
corners, no ghost of the block, the glint stars sparkle.

Re-blessed (smooth only): `tests/golden/{alku-{2730,3550,4600,5200,5420,5551},
u2a-{500,1100,1250,1320,1400,1545},pam-{100,214,262,300,330,352}}-smooth-{320x180,180x320}.png`.

**Left to the user's eye**: the lift (L^0.5) and the white stars' size (1.35 × 4.6 px at 4K) are
the two knobs between richness and fineness; the light ratio sits at 42–46% of the blocks', just
over the 40% asked. Under PAM's explosion, a star's visibility is stored on its texels and their
8 neighbours: its halo past that (from about 1.5 texels, under 0.5% of its peak) is taken out by
the coverage with the frames.

## PAM: "Explosion effect is very pixelated."

### Found

- Since the sharp-pixels work (spec 2026-11-13 §4.10), smooth drew the 40 explosion frames through
  `picture_pixels` at `effects/pam/src/pam.wgsl:95` and `:97` (before), with the footprint `fw`
  of `:116-122`: every original pixel a crisp block, 12 × 14.4 output pixels at 3840 × 2160 and
  6.75 × 8.1 at 2160 × 3840. On in-betweens the two cross-faded layers, scaled by different pinned
  factors, laid two block grids over each other (the "grid ghost" of the sharp-pixels ruling). The
  remedy of soft in-betweens only had been turned down because it pulsed between soft and crisp.
- The background page `b` of the delta `s.a·(s.rgb − b.rgb)` was already filtered (the landscape
  item above), so only the frames `s` were blocks.
- Measured by the new test `the_explosion_has_no_block_edges` (`effects/pam/tests/gpu.rs`): inside
  the fireball (frames 15 and 16, eroded by 2 frame pixels; 54,300 output pixels) at
  1920 × 1080, Σ|Δ²| / Σ|Δ| along the rows was 2.000 at t = 261, the value of pure blocks.

### Changed

- `pam_delta` samples the frame slot with `picture_sample` (de-ringed Catmull-Rom with mips, the
  same call, position and level as the background page) at every tick, key frames and in-betweens
  alike. The footprint argument and its computation in `pam_smooth` are gone. The composite is
  unchanged: `base − a·stars + (1 − α)·D_k + α·D_k+1`, D = `s.a·(s.rgb − b.rgb)`, in linear light.
- Composition checked in the 4K export at t ≈ 263, a column through the cloud's lower edge into
  the sky: the summed codes fall monotonically from 485 to the sky's 12, with no dip below the sky
  and no bright step (before: the same descent in blocks of 6 rows). The mask's filtered coverage
  times the filtered difference squares the edge ramp (as the sharp-pixels spec already noted); it
  reads as a soft rim, not a halo. No rim was found in the 1:1 crops at 263, 301 and 339 (16:9) or
  301 (9:16).
- Tests: `smooth_at_a_whole_frame_is_the_frames_pixels` (the sharp rule) is deleted.
  New: `the_explosion_has_no_block_edges` (ratio ≤ 0.6 at t = 261, 262, 263, 264.3, 265; measured
  0.431, 0.461, 0.472, 0.471, 0.451) and `key_frames_and_in_betweens_are_equally_sharp` (the mean
  row gradient at α = ¼, ½, ¾ of frames 15→16 and 16→17 within 15% of the line between the key
  frames; measured 4–13% below it, see below). `rendering_is_a_pure_function_of_time` also renders
  the in-between t = 263 twice. `smooth_at_a_whole_frame_is_the_frame` (flat 3 × 3 areas equal
  classic within 2/255) still holds with the filter.
- Docs: sharp-pixels spec §4.9's and §4.10's reversal notes, and the sharp-pixels ruling on the grid
  ghost, are annotated.

### Deliberately not changed

- Classic: it reads the index frames and never the slots. No classic golden moved.
- No extra improvement was kept. The brief allowed one (a wider reconstruction filter or a bloom on
  the core) if blockiness still dominated; with the filter there is no block structure left in
  stills at t ≈ 215, 247, 263, 283, 301, 323 and 339 (16:9) and 283 and 301 (9:16). A wider filter
  would only blur further, and a bloom changes the artwork's look rather than its sampling, so
  neither was built. The earlier interrupted attempt's Python mock-ups (B-spline, bloom, xBR,
  hqx, procedural detail; `/home/ew/.cache/srr-scratch/round3/pam/proto/`) were not verified and
  not used.
- The cross-fade between layers and the pinned scales (ruling PM5): the in-between keeps
  cross-fading two warped frames.

### Left to the user's eye

- At 4K the fireball is now soft: 320 × 200 artwork filtered to 12 output pixels a source pixel.
  It is coherent and has no grid, but it is not detailed. An upscaled frame set (replacement art)
  would be the next step if it reads too soft.
- Mid-way between two key frames the row gradient is up to 13% lower than at the key frames
  (frame 15 → 16 at α = ½: 3.64 against 4.19 and 3.90). That is the cross-fade of two different
  frames, not the filter: both layers are equally sharp at every tick. In motion this might read as
  a faint 17.5 Hz softening; it was judged from stills only.

### After review: the stars under the explosion

- Review found that the filtered frames brought the picture's star texels back as soft blobs
  (about 15 px at 4K, sometimes two side by side) and, next to a mask edge, as a grey-white halo
  about 30 px across. Confirmed in a 10 fps 4K export (frames 38 and 41 around x 2050, y 990) and a
  4 fps one (frame 15, x 1900-2100, y 1180-1290).
- Two causes, the second the larger. (1) `frame_texels` (`effects/pam/src/pass.rs:154`) uploaded
  the frames with the picture's star indices while the background page had them taken out
  (`starless_page`), so near a mask edge the filter mixed a star texel into `s.rgb` where `s.a` > 0:
  the halo. (2) The original's frames themselves keep the stars, at their place in the sky, as
  star-coloured pixels inside the mask (mask 1): in frame 39, 607 of the page's 640 star texels are
  still at least half as bright over their sky as in B. Smooth scales each frame to meet the next
  (ruling PM5), so those texels moved off the star, blurred at 12×, and doubled where two frames
  blend at different scales; meanwhile `base − a·stars` took the sharp drawn star out. So clearing
  only the mask-0 texels, as review proposed, removes the halo but leaves the blobs (checked: the
  blob at frame 38 was unchanged).
- Changed: `smooth_frame_texels` (`pass.rs`) takes every star texel out of every frame (outside the
  mask the starless page's index, inside it the frame's nearest non-star texel of its row, the
  canvas's rule); classic still reads `frame_texels`. `star_visibility` records, per frame and
  star, how much of the star's contrast the frame leaves (0 to 8, in an `R8Unorm` array at binding
  3), and `pam_smooth` (`pam.wgsl`) draws `base − a·(1 − v)·stars + D`, v read at the unscaled
  position (the sky does not move) and blended as the frames are. The star stays a sharp point in
  its place, fading where the dust covers it and brightening where the explosion's light lifts it.
- Tests: `smooth_frames_are_starless` and `star_visibility_is_what_each_frame_leaves_of_a_star`
  (CPU, `effects/pam/tests/gpu.rs`), and the GPU test `stars_under_the_explosion_stay_sharp_points`
  (`effects/pam/tests/stars.rs`): at ticks 266.5, 276 and 287.3 (α between 0.2 and 0.8), 2560 ×
  1440, 88 covered stars, the centre stands above the ring 4 px out by a median 0.0125 linear
  luminance (85 of 88 above 0.004); with the previous code the median was 0.0002 and most
  were negative. Re-blessed: `pam-{214,262,300,330,352}-smooth-{320x180,180x320}` (10 files).
  Classic: 28 frames of a 5 fps export byte-identical at 3840 × 2160 and 2160 × 3840.
- Deliberately not changed: the stars above the band (canvas rows above the page) and past the
  page's columns are not in the frames and keep `base − a·stars`; the explosion still covers them.
- Left to the user's eye: in the late frames most stars are lifted (by up to 7×) because the
  original's star pixels stand out more against the lit dust than against the night sky. They read
  as faint sharp points at 4K; whether they should be fainter still is a taste call
  (`VISIBILITY_MAX` caps it).

## MNTSCRL: "Before the background fades in, the tree image has blue fringes."

### Found

- Reproduced at 3840×2160, smooth, τ ≈ 105 (leaves at full, sky still black): one-pixel dark
  blue rims round the leaves, 9 × 10.8 px blocks at 4K. Classic at the same tick shows the same
  rims: they are in the original, not made by the sampler.
- Cause: the artwork. HILLBACK's leaf range (index ≥ 32) has 16 blue entries (blue above red and
  green: 68–70, 89–91, 93–97, 103–107), 1,029 pixels. 933 of them touch a sky pixel (index < 32)
  and 975 are joined to the sky through other blue leaf pixels: the artist's blends of each
  leaf's edge into the blue sky. The palette fades the leaves in from tick 2 (`τ − 1`) and the
  sky band from 137 (`(τ − 137)/2`), `effects/mntscrl/src/smooth.rs:24-28`
  (`classic.rs:98-109` for classic), so from about tick 10 to 173 these sky-blended pixels are
  shown at their full blue on a black sky.
- Not the cause, checked: the sharp sampler (`picture_pixels`, `mntscrl.wgsl:279-282`) blends
  only the texels of an output pixel's footprint; with the sky black those are leaf colours and
  black. The decode (`pass.rs` `decode`, `MaskRule::IndexAtLeast(32)`, cutout false) and the
  composite use the same tick palette; there is no straight-alpha mix and no separately faded
  layer (the leaves and the sky are one picture).
- End fade (τ ≥ 1979): every entry falls one step a tick from its target, leaves and sky alike;
  no mismatch. There are no other palette changes in the part.
- CRED's cut-outs (verified, not the same bug): the screens are decoded premultiplied
  (`effects/credscrl/src/pass.rs:713-723`, `cutout: true`) and composited `c.rgb·cov +
  backdrop·(1 − c.a·cov)` (`credscrl.wgsl:207-209`); the pictures are not faded apart from their
  backdrop, and their edges were painted against black, which the dim backdrop stands in for.
  No change. No other effect masks a picture by index.

### Changed (ruling MS-F1 in the MNTSCRL spec)

- `smooth::fringe` marks the 975 fringe pixels; `smooth::picture_index` moves each to index
  e + 128 (160..235, unused by HILLBACK and clear of the band 128..159), still a leaf for the
  mask. `smooth::picture_palette` gives entry e + 128 entry e's colour capped at the sky band's
  level `(τ − 137)/2` (uncapped in the common fade-out). The pass decodes this index texture
  through this palette (`MntscrlState::picture_palette`; the decode re-runs when it changes).
- So at every fade level a fringe pixel shows no more than the sky behind it shows: black until
  137, rising with the sky, its own colour from τ ≈ 173 on, and every pixel is as before once
  the sky is up. Classic is untouched.
- Test `leaf_edges_show_only_the_leaf_and_the_visible_sky` (1500×1125, τ 100, 150, 170): every
  output pixel whose footprint holds a blue leaf texel next to the sky may show no more blue
  than the non-blue leaf texels of its footprint or the brightest sky entry at that tick. Before
  the change it failed at τ 100 by 73 codes; now it passes. `the_smooth_picture_is_its_pixels`
  now expects the picture palette at the picture index.

### Deliberately not changed

- The 54 blue pixels inside the leaves (not joined to the sky) keep the leaves' fade: they sit
  against dark leaf, not sky, and fading them with the sky would punch dark holes.
- The fringe's leaf part is not unmixed: before the sky a fringe pixel is black, not "its leaf
  share of green". The pixels are mostly sky (their colours are near the sky's), so the leaf
  loses at most a one-pixel ring of dark blue-green.
- The letters' mask: fringe pixels stay leaves (L = 1), as before.

### Left to the user's eye

- Whether the leaves look a touch thinner before the sky: the outermost ring of the original's
  leaf edge is gone until the sky arrives. Evidence:
  `/home/ew/.cache/srr-scratch/round3/impl/mntscrl-rayscrl/A1-mnt-fringe-t105-before-after.png`
  (τ 105) and `A2-mnt-fringe-t150-before-after.png` (τ ≈ 150, sky mid-fade), 1:1 at 4K.

## RAYSCRL: "Sword has bicubic filtering still. That at least should be removed. Sword is also a good candidate for upscaling."

### Found

- The sword is the scroll strip (`MIEKKA.SCI`, 400 × 34 indices), the only picture smooth
  samples in the part (the background `BKG.CLX` is classic-only; smooth ray-traces the scene).
- Cause: `strip_filter` (`effects/rayscrl/src/rayscrl.wgsl:340-368` before) was a premultiplied
  16-tap Catmull-Rom of the palette colours, and `strip_colour` (`:376-387` before) turned its
  alpha into a `smoothstep` edge round 0.5 (ruling RS7). Inside the sword every texel boundary was
  a bicubic blend; the silhouette was a smoothed iso-line of the bicubic alpha, not the pixel
  art's staircase.
- Reproduced at 3840×2160 and 2160×3840, tick ≈ 1542, 1:1 crops (paths below).

### Changed

- The strip is decoded once through srr-picture's `Enhancer` (`MaskRule::IndexIsNot(0)`, cutout:
  premultiplied, with mips; `effects/rayscrl/src/pass.rs`), bound with a linear clamping sampler,
  and sampled by `picture_pixels` (`strip_pixels` in `rayscrl.wgsl`).
- Footprint (sharp-pixels spec §2.4): the map is perspective, and curved in the sphere
  reflections, and the ray path branches per sample, so screen derivatives are unusable. The
  footprint per axis is the spread of (u, v) over the pixel's four samples on the same path,
  divided by the samples' 0.75 px extent: the derivative of the continuous strip position. Each
  of the four rotated-grid samples takes a quarter of it (`SAMPLE_FOOTPRINT`): the samples are a
  quarter pixel apart on each axis, so their four quarter-pixel boxes add up to exactly the
  one-output-pixel box of the sharp rule along either axis. The pixel's whole footprint sets the
  hand-over to the filtered mips (`picture_pixels_lod`), so the far, minified strip and its
  reflections are filtered, not aliased.
- Borders, per the round-3 border ruling (the JPLOGO method): nothing past the strip's 400 × 34 is
  sampled; its rectangle and the window's two ends (w = −0.5, 157.5; before, a ramp one strip
  column wide) are the coverage of the footprint inside them (`picture_cover`), a hard edge
  anti-aliased over one output pixel. The strip has no black frame of its own (index 0 is
  transparent), so there is no black border to keep.
- Removed: `cr_weights`, `strip_filter`, `CR_SLOPE`, `EDGE_MIN`, `EDGE_MAX`.
- Test `the_strips_interior_pixels_are_its_texels` (1600×1200, tick 1500.5): every output pixel
  whose four samples see the strip directly (the CPU `strip_path`, `Path::Direct`), inside the
  window and inside one inked texel at least 0.15 texel from its edges, is that texel's palette
  colour within 2/255. Before: 84,236 of 118,305 such pixels were off, by up to 126; after: none
  (worst 1).
- Specs: RAYSCRL §4.7, the styles table and RS7 (superseded); the sharp-pixels spec §4.11 note.

### Deliberately not changed

- Upscaled sword art: no replacement art was made. The strip is now an `Enhanced`, so the art slot
  pattern (`Enhanced::from_art`, as CRED/TECHNO) could be wired later; that is a separate task.
- Classic: it reads the reference grid and never the strip texture. No classic golden moved.
- The strip stays unlit and unfogged (RS7's other half).

### Left to the user's eye

- The near sword is now big crisp blocks (up to about 55 output pixels a texel near the camera at 4K, measured in the hilt crop),
  the pixel-art look RS7 had smoothed away. Its dissolving tip shows the art's scattered single
  texels as small crisp squares where before they were soft blobs.
- Evidence (1:1, 4K, tick ≈ 1542):
  `/home/ew/.cache/srr-scratch/round3/impl/mntscrl-rayscrl/B1-ray-sword-far-t1542-before-after.png`,
  `B2-ray-sword-hilt-t1542-before-after.png`, `B3-ray-sphere-reflection-t1542-before-after.png`.

## MNTSCRL: "Kind of odd at 9:16. Not sure what would be better. Recreate the whole scene in 3D like RAYSCRL if you feel ambitious."

Documentation only: the layout is not changed in this round. Rendered at 2160×3840, smooth,
ticks 350 and 1402.

### What is odd

- Geometry (`effects/mntscrl/src/pass.rs` `view_transform`, `Framing::fit_inside(320, 240)`): the
  view is 320 × 568.9 reference units; the 4:3 frame (the 320×200 picture) is the full width,
  2160 × 1620 px (6.75 × 8.1 px a source pixel), centred at y 1110–2730. That is 42% of the
  height. The other 58% is the extension of spec §4.6 (rulings MS3, MS-M3): 1110 px above and
  1110 px below, the picture mirrored about the frame's edge, blurred (`log2(1 + d/8)` levels) and
  darkened (up to 40% over 96 units).
- Above, the mirror shows the picture's top rows: almost flat darkest sky (row 0 is index 1 except
  the top-right tree's 29 leaf pixels, x 275–319) and, further up, the mirrored blurred mountain
  ridge and sky gradient. A second, upside-down soft horizon appears above the real one.
- Below, the picture's bottom row is 46% leaves, so the mirror grows a blurred, upside-down copy
  of the forest under the real one: a "reflection in water" that is not in the scene, with a
  visible seam where crisp leaf pixels meet their own blurred mirror image (evidence C2).
- The lettering's surface continues past the frame (MS3), so the pink letters leave the crisp
  frame and run on, with crisp edges, over the blurred extension; the leaves that hide them inside
  the frame are blurred outside it. Sharp letters on a soft mirror world read as two layers that do
  not belong together.
- Net effect: a sharp 4:3 band in the middle of two large out-of-focus mirror images; the eye reads
  the frame's edges as seams, not as the edges of a world.

### Proposal (for the user to choose; nothing built)

**P1 — Grounded: the forest stands on the bottom of the screen, the night sky above.**
- Frame at full width, 2160 × 1620, anchored to the bottom (y 2220–3840) instead of centred.
- Above it, 2220 px (274 units) of sky continued, not mirrored: the picture's top-row sky colour
  (palette entry 1, fading with the sky band as now) carried up flat, darkening smoothly toward
  black near the top (for example 1 − 0.6·smoothstep over the first 200 units). The top-right
  tree's cut at row 0 (x 275–319, about 300 px wide) keeps the existing mirror-and-blur, but only
  over a short distance (≈ 16 units) and faded into the sky, so it reads as foliage going out of
  focus, not as a copy.
- Nothing below the frame: no mirrored forest, no seam at the bottom.
- The lettering keeps its fitted surface; where it leaves the frame upward it is over the sky,
  where letters have a natural reading; it can keep continuing past the frame as now.
- Cost: 58% of the screen is near-empty dark sky (intentional "night sky", but empty); the picture
  stays at 6.75 px a source pixel.

**P2 — Cover: the picture fills the height, cropped at the sides.**
- Scale the 4:3 frame to the full height: 240 units → 3840 px (16 px a unit; a source pixel
  16 × 19.2 px). The picture is then 5120 px wide; 2160 px of it (135 of the 320 columns) are on
  screen, with no extension anywhere.
- Window: x 92.5–227.5 fixed (the central trees), or a slow pan following the scroll from
  x ≈ 20–155 at the start of the lettering (τ 136) to x ≈ 165–300 at the fade-out (τ 1979), about
  0.08 columns a tick, so the whole picture is seen once.
- The lettering crosses the visible window in 42% of its 4:3 time; each letter is 2.4 times
  larger.
- Cost: 58% of the picture is off screen at any moment; the pixels are 2.4 times larger (blockier
  under the sharp rule); a pan is a camera move the original does not have.

**Not proposed now:** rebuilding the scene in 3D (as RAYSCRL). HILLBACK is one painted 2D picture
with no depth data; a 3D scene would be new artwork, not a remaster of this picture.

### Evidence

- `/home/ew/.cache/srr-scratch/round3/impl/mntscrl-rayscrl/C1-mnt-916-layout-t350-t1402.png`:
  whole 9:16 frames at τ ≈ 350 and 1402, downscaled, the 4:3 frame boxed in yellow.
- `/home/ew/.cache/srr-scratch/round3/impl/mntscrl-rayscrl/C2-mnt-916-bottom-seam-t1402-1x1.png`:
  1:1 at the frame's bottom edge: crisp leaves meeting their blurred mirror image, and a letter
  crossing the seam.

## GLENZ flaky test

`glenz_golden::the_coverage_texture_follows_the_target` failed now and then in full
`cargo test --workspace` runs on Dozen (RTX 3090, WSL2) and passed on rerun.

### Found

- Reproduced: 4 failures in 150 runs of the whole `glenz_golden` binary alone (default threads),
  6 in 100 while two other loops ran the workspace's other GPU test binaries. Every failure was the
  same: smooth, the third render (320×180 after 180×320) against the first, exactly 6 pixels,
  row 141, x 144–149, `[51, 17, 34]` where the first render (and the golden) has `[60, 38, 46]`.
- Which sample: a near-horizontal edge of the first solid's face 8 runs from (98.88, 140.47) to
  (155.24, 141.46) in pixels. In x 144–149 sample 0 (y 141.125) is 0.14–0.22 px above it and
  samples 1–3 below; the good pixel is 1 sample above + 3 below, and the bad pixel equals row 142
  (all 4 below). In x 150–151 samples 0 and 1 are both above, so a "sample 0 reads sample 1's
  value" fault changes nothing there, and x 143 is outside the run: the fault fits one wrong
  sample in the 8-pixel-aligned run x 144–151 of one row. The geometry puts no sample within
  0.1 px of the edge there, so it is not a rasterization tie.
- Not our resize path: an in-process probe rendering the same frame 300 times differed 42 times
  with a resize between renders, with no resize at all, and with a fresh `GlenzPass` each time;
  always the same 6 pixels, in blocks of 6 consecutive iterations every 41 (iterations 30–35,
  71–76, 112–117, …).
- Not a missing barrier or early readback: submitting the coverage pass on its own, and also
  waiting for it on the device before recording the composite, gave the same failing iterations.
- The trigger is texture creation the effect never uses. Keeping one `Target` for all iterations:
  0 of 300 differ. Keeping it but creating, per iteration, an unused 4-sample `Rgba16Float`
  texture: 0; an unused `Depth32Float` texture, 4-sample, 1-sample, or 8×8: 36–42 of 300, at the
  same iterations. Keeping everything and creating 8×8 depth textures on a second device in
  another thread: 39–42 of 300, at the same iterations. Each `Target::new` makes a depth texture
  (`crates/srr-gpu/src/target.rs:55`) that GLENZ never binds.
- Our code reads only what it wrote: the coverage pass clears its attachment
  (`effects/glenz/src/pass.rs:393`), the composite clears and covers the whole target (`:415`),
  the tonemap clears and covers its output (`crates/srr-gpu/src/tonemap.rs:234`), all of it is one
  submit, and the readback waits for that submit before mapping (`crates/srr-gpu/src/readback.rs:119`).
  The CPU side (`Timeline::at`) is pure.
- lavapipe: 0 of 300 in the same probe.

So the fault is in the driver stack (Dozen or the D3D12 driver below it): an identical command
stream on an identical, fully cleared coverage texture reads one wrong sample depending on depth
textures created elsewhere in the process. Alone, the test's own sequence lands on a good phase of
that cycle every time (0 of 100 single-test runs); the other tests of the binary, running in
parallel on their own devices, move the phase.

### Changed

- `effects/glenz/tests/glenz_golden.rs`: its six GPU tests take one process-wide lock
  (`one_device_at_a_time`), so no other device in that binary allocates while one renders. The
  assertion is unchanged (exact equality, no retry, no tolerance). Measured: the unlocked binary
  failed 10 of 250 runs (150 alone, 100 under load from other test binaries); the locked one 0 of
  150 under the same load, and the unlocked one with `--test-threads=1` or `2` 0 of 100 each.
  The binary's wall time stays about 1.5 s.

### Not changed, and what this does not prove

- It is a workaround in one test binary, not a fix: the fault is outside our code. A player or
  export that creates a depth texture while GLENZ's coverage texture lives could in principle show
  one wrong sample in one 8-pixel run for one frame; never seen, and no product change is made.
- Other binaries that compare two renders exactly could meet the same fault; none was seen to.
- The lock removes the observed trigger (parallel devices in the process). It does not stop other
  processes; under two loops of other test binaries the locked test still passed 150 of 150.
- Probe and evidence: `/home/ew/.cache/srr-scratch/round3/impl/glenz-flake/tools/flake_probe.rs`
  (the in-process probe, not committed), `…/glenz-flake/fails/*.txt` (the failing runs' output),
  `…/glenz-flake/tools/diff.py` (the pixel diff), `…/glenz-flake/results.txt` (the loop counts).

### Later: the same class of fault in DDSTARS (2026-11-29)

- DDSTARS smooth blends overlapping comets into 4 samples, as GLENZ's coverage pass blends
  overlapping faces. On Dozen, two renders from identical commands and data differed by 1/255 at
  a few pixels: 13 of 100 at tick 5,169.999 with `Max` blending in a fixed order, 64 of 100 with
  additive blending in a fixed order, 0 of 100 with 1 sample, 0 of 40 on lavapipe, 0 of 30 in each
  other part. The comets used to be drawn in atomic append order, which made it far more frequent
  (95 of 100 there); they are now drawn in star order (ddstars spec §4.8), which made the preload
  test's two instants exact (0 of 600 renders, also under load).
- GLENZ's lock stays: under load from other GPU test binaries the locked binary passed 66 of 66
  runs. The export test binary's one SIGSEGV at process exit did not recur in 50 runs under load;
  every thread that holds GPU objects (the export writer is scoped, the preload worker and the
  audio pump are joined on drop) ends before `main` returns.
