# ALKU: the opening credits

ALKU opens the demo: 16 seconds of black while the music starts, three title cards on black, then
a night landscape that pans slowly left while four batches of credits fade in and out over it.
It starts the remaster's run at 0:00 and lasts 79.2 seconds; its last frame is
[U2A](U2A)'s first. How the original pans a 640-pixel picture with the start address and moves
its text by XOR lists is on the port's
[ALKU page](https://github.com/waffleking32/SecondRealityRust/wiki/ALKU).

What the remaster changes:

- The letters and the Dolby logo are vector outlines traced from the original font, drawn with a
  one-pixel anti-aliased edge at any size.
- The landscape is an offline upscale of the painted band, and the pan is continuous instead of
  a pixel every 9 ticks.
- The stars are found in the picture and drawn as small round points that twinkle.
- Taller frames get more sky above the band and the ice continued toward the viewer below it.
- Fades are continuous, and the cards lose the original's one-frame flash.

![ALKU at 16:9, classic on the left and smooth on the right: the credits "Graphics, Marvel, Pixel" over the starry sky and the blue mountains, the same layout in both](images/alku-frame-pair.jpg)

Tick 3596, the first batch of credits held, classic and smooth.

## The text

The original's font is a strip of hand-drawn letters, 29 rows tall, with three levels of ink:
dark grey, grey and white, which the palette blends over the picture. At 4K a font pixel is
12 x 7.2 output pixels (the font is drawn on the 400-line screen), so classic's letters are
stacks of visible blocks, and the grey edge pixels read as a staircase.

Smooth keeps the font, its proportions and its placement, and redraws each letter as a shape:

1. Each pixel's ink level becomes a coverage, the text colour's brightness: `T_k / 63` for
   `T = (10, 30, 63)`, so 0.159, 0.476 and 1 (`COVERAGE` in `effects/alku/src/font.rs`).
2. The pixels of coverage 0.4 or more (`srr_text::INK`) are traced to closed outlines of
   straight lines and quadratic fillets. Flat sides stay on the pixel edges; a staircase becomes
   one line through the middles of its steps; each line is moved in or out by the grey levels of
   the pixels along it, so the shape keeps the ink's area. Sharp bends that the pixel art draws
   with a full corner pixel stay corners; gentler ones become fillets.
3. The exact signed distance to that outline is sampled 8 times per font pixel
   (`srr_text::UPSAMPLE`), clamped to 2 reference units, and stored in one `R16Float` atlas.
4. Each glyph is a quad that samples the atlas once, bilinearly, and writes a coverage

   ```wgsl
   a = clamp(0.5 - d / s, 0.0, 1.0)   // d: distance in units, s: units per output pixel
   ```

   so the edge is a ramp one output pixel wide at any size. `s` comes from the view transform,
   not from `fwidth(d)`: screen derivatives differ between GPUs, and on one golden image they
   moved 0.635% of the pixels between two Vulkan drivers (ruling AK-S1).

Measured over every glyph the texts use, the traced shapes hold 99.9% of the original's ink, and
26,576 of the 26,825 font cells, box-filtered back to the original grid, are within a third of their
original coverage (the misses are where a diagonal meets a serif and the line takes the corner
pixel); a test keeps both within bounds. The dark grey level-1 pixels fall under the threshold: they
are not drawn as faint dots but shift the outline they border.

![The word "Gr" at 4K, real pixels: classic's letters are blocks of white and grey; smooth's are clean serif shapes with sharp corners](images/alku-text-pair.png)

The first batch at 3840x2160, a crop at real pixels. The stars behind the text are drawn
differently too (below).

![The Dolby double-D at 4K, real pixels: on the left a stair-stepped curve with grey pixels, on the right a smooth curve](images/alku-dolby-pair.png)

The Dolby logo on the third card, at 3840x2160. The logo is part of the font strip, so it is
traced the same way; the small notch on each D's curve is in the pixel art.

The tracing replaced an earlier field, the bitmap upsampled 8 times with Catmull-Rom and cut at 0.5.
That overshot about 7% past each step, so stroke ends and serifs swelled into knobs, and it followed
the hand-placed grey levels, so round letters waved (ruling AK-T1, in the ALKU spec §4.7). The
traced outline needs no smoothing of its own; a test (`a_bowl_turns_one_way`) checks that the o's
outer edge turns one way only. The same builder, `crates/srr-text`, draws CRED's and ENDSCRL's text.

Cards are drawn as the coverage times the fade; over the landscape the text is the original's
blend, `T + P·(1 − T/63)`, evaluated in real numbers:

```
display = e + a · f_t · (1 − e)      // e: the landscape, encoded and faded; f_t: the text fade
```

The original's `>> 6` dims that blend by 63/64; smooth leaves the dimming out (ruling AK5).

## The landscape

The painted band is 640 x 150 pixels, each pixel 1 x 1.2 reference units, so at 4K one pixel covers
12 x 14.4 output pixels. Smooth draws it from `assets/art/hoi.png`, an upscale made offline with
Real-ESRGAN, shipped at twice the band's size, 1280 x 300, without its stars. Its flat sky was put
back to the original's colour so it meets the sky above it without a seam, and its horizon glow
keeps the model's smooth gradient in the original's colours; [Replacement art](Replacement-art) has
the recipe. The art is sampled with a de-ringed Catmull-Rom filter in linear light, which never
shows blocks at any magnification.

![The mountain ridge against the magenta horizon glow at 4K, real pixels: on the left blocks of blue and violet, on the right smooth rock with soft shading](images/alku-ridge-pair.jpg)

A ridge at 3840x2160, a crop at real pixels.

The original pans by one pixel every 9 ticks (`PAN_TICKS`), which at 4K is a 12-pixel jump about
eight times a second. Smooth pans continuously from the same start, `o = (t − 2669) / 9`
(`PICTURE` in `effects/alku/src/timeline.rs`). It equals classic's whole-pixel pan on every
step tick and leads it by less than a pixel between them, so both end on column 320 at tick
5549, where U2A's picture starts. The picture's 128-tick fade-in is linear in display units, as
the original fades the DAC, and the cards' fades are linear too
([Smooth gradients](Smooth-gradients)).

## The stars

In the original, a star is one palette pixel of the band. Upscaled with the rest, it would be a
soft square about 12 x 14 pixels at 4K. Smooth takes the stars out of the picture and draws them
itself (`effects/landscape/src/stars.rs`):

- **Found in the data.** A star is a cluster of at most 4 near-grey, not dark texels
  (channels within 3 of each other, the brightest at least 6 of 63), surrounded only by sky.
  This finds 1,131 stars in the band and keeps out three grey texels that sit on the ridge.
  Their texels are filled with the sky beside them, so the canvas is starless.
- **Drawn as points.** Each star is a Gaussian point at its cluster's centre, integrated over
  each output pixel's area so it does not shimmer as the pan moves it by fractions of a pixel,
  with a faint halo (10% of the peak, 2.2 times as wide). Its width at half maximum is 0.38 of a
  source pixel (`LANDSCAPE_STAR_D`), 4.6 pixels at 3840x2160, kept within 1.8 to 6 pixels, and
  scaled 0.85 to 1.45 by the star's brightness.
- **Lifted toward white.** Its colour is the brightest texel's, with the linear luminance `L`
  drawn as `L^0.5` and the hue kept. A first set of points in the source colour kept about a
  tenth of the blocks' light, and the sky looked nearly empty at viewing distance; the size and
  the lift were raised until, boxed down four times, the sky keeps about two thirds of the
  blocks' lit pixels and 40-46% of their light (spec §4.2; pinned by the test
  `the_sky_is_a_rich_star_field_at_a_distance`).
- **Twinkling.** Each star's brightness is `1 − ½·depth·sin 2π(rate·clock + phase)`, with a rate
  of 0.5 to 3 Hz and a depth of 20-40% from a hash of its index, so it is as bright on average
  as without the twinkle and never goes out. The 11 brightest get a faint four-point glint. The
  clock runs on through U2A and PAM, so the twinkle does not jump at either hand-over.

## Wide and tall screens

![ALKU at 9:16, classic on the left and smooth on the right: classic shows the band with black above and below; smooth continues the starry sky to the top and the ice to the bottom](images/alku-9x16-pair.jpg)

The first batch at 9:16, classic and smooth.

ALKU fits the band, lines 50-349 of the 400-line screen, which is exactly 16:9
([Any screen shape](Any-screen-shape)). 16:9 shows the band, 4:3 the original's whole screen, and
9:16 adds 194.4 units above and below it. The text stays where the original puts it, centred on
column 160 at its original lines, in every shape (ruling AK8).

- **Above**, smooth's canvas has 400 rows of sky (`EXTEND`): the sky colour with stars scattered
  by a fixed hash at the band's own rate, 959 in 40,430 sky cells, in the band's mix of
  brightnesses. They are drawn as points like the band's, 5,452 of them.
- **Below**, the ice continues toward the viewer. The canvas repeats band rows 149 down to 122,
  mirrored back and forth (the clean ice), each row scaled to row 149's mean brightness so the
  painting's darkening toward its edge does not reverse. Below the band's edge the ground is
  magnified in perspective, equally across and down, about the view's centre column:

  ```wgsl
  rho = 1 / (1 + s / 60)                 // s: band rows below the edge
  g   = 60 * log(1 + s / 60)             // canvas ground row, so dg/ds = rho
  x'  = centre + (x - centre) * rho
  ```

  At the edge `rho = 1`, so the band runs on with no line. At the bottom of 9:16, `s ≈ 162` and
  the ice is magnified about 3.7 times, drawn from coarser mip levels so it softens instead of
  turning blocky. Because the magnification centre moves with the pan, the near ice slides
  faster than the band, a gentle parallax. Where the mirrored rows turn, the ice shows a faint
  chevron; it reads as a path curving away and was left (ruling AK-M2b). An earlier ground, a
  constant per column, read as a striped, stretched slab and was replaced (ruling AK-M2).
- **Wider than 16:9**, both styles show the panorama's real neighbouring columns; smooth mirrors
  past its ends, classic repeats the edge column.

Classic keeps the original's black above and below the band.

## Classic

Classic draws the original's frames on its 320 x 400 grid: the panorama's palette indices
nearest-neighbour, the pan in whole pixels every 9 ticks, the 6-bit fades in their integer
steps, the text as the original's four-level pixels with the `palette2` blend, and the cards'
one-frame flash at the start of each fade-out (255 against 251 in the hold). A CPU reference,
`effects/alku/src/reference.rs`, reproduces the port's frames byte for byte at 19 ticks (their
SHA-256 values are in the test), and a GPU test draws classic on the original grid and requires
every pixel to be within 1/255 of that reference. ALKU's last frame and U2A's first are compared
in both styles at 16:9, 9:16 and a wider shape; in classic no pixel may differ by more than
3/255.

## In the code

- [`effects/alku`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/alku):
  the timeline as pure functions of time (`timeline.rs`), the font and texts (`font.rs`,
  `text.rs`), the composite and glyph shaders (`alku.wgsl`, `glyphs.wgsl`) and the CPU reference
  (`reference.rs`).
- [`effects/landscape`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/landscape):
  the panorama, canvas, stars and sampling shared with U2A and PAM; the ground and the star
  points are in
  [`landscape.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/landscape/src/landscape.wgsl).
- [`crates/srr-text`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-text):
  the outline tracer and distance-field atlas.
- The design:
  [`2026-11-02-remastered-alku-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-alku-design.md),
  with the decisions in
  [`rulings/2026-11-02-alku.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-alku.md)
  and, for the art's horizon glow,
  [`rulings/2026-11-29-hoi-glow.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-29-hoi-glow.md).
