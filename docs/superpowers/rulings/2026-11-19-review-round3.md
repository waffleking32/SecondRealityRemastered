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
