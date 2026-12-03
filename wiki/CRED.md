# CRED: the credits, pictured by the remaster

CRED is the credits: 21 screens, each a small 160 x 100 picture, most of them scenes from the
demo's parts, that slides in from the right while a centred caption ("GRAPHICS - PIXEL", "MUSIC -
PURPLE MOTION") rises from the bottom; both hold for 200 ticks and leave again, the picture to
the left and the caption back down. It starts at 9:07 in the remaster's run, after
[ENDLOGO](ENDLOGO), and lasts 108.8 seconds: 21 screens of 363 ticks, 7,623 in all. The
original moves nothing in memory; it slides and splits the screen with display registers. The
port's [CRED page](https://github.com/waffleking32/SecondRealityRust/wiki/CRED) explains how.

What the remaster changes:

- Smooth shows each credit picture as a still of the remaster itself, the same scene from the
  remastered part at 8 times the original picture's size.
- The captions are drawn as outlines from the font's 30 authored rows, crisp at any size; the
  original shows only every other row.
- The slide and the rise are continuous curves instead of integer steps.
- Around the picture, smooth shows a dim, blurred backdrop made from the picture; classic keeps
  the black.
- Every motion is anchored to the output's edges, so a picture enters from the right edge of
  any frame.

![CRED at 16:9, screen 10 held, classic on the left and smooth on the right: the bald head with a glass ball on its forehead, the caption SKETCH - SKAVEN, GRAPHICS - PIXEL, MUSIC - PURPLE MOTION, CODE - PSI below; classic on black, smooth on a dark brown backdrop](images/cred-frame-pair.jpg)

Screen 10 at tick 3830, held, classic and smooth, scaled down.

## The pictures: the remaster's own stills

Most credit pictures are small copies of scenes from the demo: GLENZ's polyhedron, TUNNELI's
dots, the LNS&ZOOM face, the U2E city, the ENDLOGO logo. At 3840x2160 one of their pixels covers
9 output pixels across, and since each part now looks different in smooth, the old picture of
it would no longer match what the viewer has just seen.

So smooth's credit pictures are stills of the remaster: `assets/art/cred-00.png` to
`cred-20.png`, 1280 x 800 each, made by a tool in the repository, `tools/cred-stills`. For each
screen it renders the matching part at a chosen tick in the default smooth look, 4:3 at
2560x1920, reduces it by area in linear light to 1280 x 800 (a picture row is 1.2 units tall,
so circles stay round), and cuts it out with a mask. The table of parts, ticks and masks is in
[`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md),
"The credit stills". A few entries:

- screen 12 (PLZPART) and 18 (U2E) are the full 4:3 frame, where the original picture is
  letterboxed;
- screens 3 and 17 show BEGLOGO's title and JPLOGO's jelly with their learned upscales (taken
  again on 2026-12-02, when those parts got their art);
- screen 19 shows ENDLOGO's 3D nuts at the painting's pose, tick 358;
- screen 20 is CRED's own last screen, rendered six times, each render showing the previous one
  in its picture.

The stills are committed snapshots, not made at build time: when a part's smooth look changes,
the tool is run again and the files and CRED's smooth goldens are renewed. They are
[replacement art](Replacement-art), sampled with the shared de-ringed Catmull-Rom filter, over
two mipmap levels where the picture is shrunk; at 4K in 16:9 a still's pixel is about 1.1 output
pixels. The edges of the picture's rectangle are anti-aliased by analytic coverage. A screen
without a still would fall back to its original picture as [sharp pixels](Sharp-pixels).

![The glass ball of screen 10 at 4K, real pixels: on the left the original picture's pixels, 9 output pixels wide, with a faint painted pentagram in the ball; on the right the smooth LNS&ZOOM render, a clear lilac sphere with a soft highlight](images/cred-picture-pair.jpg)

Screen 10 at 3840x2160, a crop at real pixels. The still is LNS&ZOOM's smooth render, which
leaves out the pentagram that the original credit picture has painted into the ball.

## The backdrop

A 160 x 100 picture and its caption sit in a lot of black: wide black sides at 16:9, where
full-width black bands also take 6.4% of the rows, and about a quarter of the height above and
below in 9:16. Smooth puts the same
kind of ambient backdrop behind it as [JPLOGO](JPLOGO)'s (`backdrop.rs`):

- the screen's picture in linear light, blurred with a Gaussian of 14 units (`SIGMA_UNITS`),
  weighted by where the artwork is, and stretched about the centre to cover the output;
- desaturated to 70% and scaled by a gain of 0.2, raised for dark pictures until the
  backdrop's mean display luma reaches 0.06 (`TARGET_MEAN`), at most 0.5 (`MAX_GAIN`);
- multiplied by the share of the picture's width that is on screen, so it rises as the picture
  slides in and fades as it leaves, and the screen is black between screens.

With a still, the backdrop is built from the still. Pure black that touches a picture's edge
counts as the screen's background, not artwork, so the backdrop shows there; black inside the
artwork stays (the stills' masks do the same for their near-black). Classic keeps the
original's black surround.

## The captions

The caption font is a strip of glyphs drawn with 10 grey levels and 30 rows a glyph, but the
original's screen mode shows every second memory line, so only the even 15 rows ever reach the
screen, each doubled. The font's odd rows are real artwork: of the odd-row cells in or next to
ink, 3,812 lie between their even neighbours and 29 do not, so the font was drawn at twice the
height the screen shows.

Smooth uses all 30 rows, each in its own 0.6-unit slot. As in [ALKU](ALKU), the glyphs become
signed distance fields (the shared crate `crates/srr-text`): the pixels of at least 0.4 coverage
are traced to straight lines and fillets, each line placed by the grey levels along it, and the
exact distance to that outline is stored at 8 times the font's resolution. Over the 47 glyphs
the traced area is 1.009 times the font's summed coverage. Each output pixel then takes

```
α = clamp(0.5 − d / s, 0, 1)        // d: the field's distance, s: units per output pixel
```

so the outline is anti-aliased over one output pixel at every size. The text is the ramp's
white, 63, blended in display units over the picture and backdrop.

![Letters of GRAPHICS at 4K, real pixels: on the left blocky letters, each row of the font two rows of 5.4 pixels; on the right the same letters as smooth outlines with rounded corners](images/cred-caption-pair.png)

RAPH of GRAPHICS on screen 10 at 3840x2160, a crop at real pixels.

## The motion

Each screen opens with `y` multiplied by 12/13 a tick from 25,600 and closes with a velocity
growing by 15 a tick; the picture moves by `y/80` pixels and the caption by `y/256` rows, both
whole numbers. Smooth uses real-valued forms of the same curves (`cred.rs`), with `u` the
ticks since the curve began:

```
open:  y(u) = 25600 · (r^u − r^101) / (1 − r^101)     r = 12/13, u in [0, 101]
close: y(u) = 7.5 · u · (u − 1)                        u ≥ 1
```

The open curve is normalised to reach exactly 0 at step 101, where the integer ramp stops;
at every whole step it is within 2.78 of the integer `y` (0.035 pixels of slide). The close
curve is the closed form of `y += v, v += 15` and exact at every step.

## Wide and tall screens

Both styles fit 256 x 240 units of the 320 x 240 screen inside the output, centred
(`fit_inside(256, 240)`): 256 units hold the captions' ink, columns 38 to 279, with margin. 4:3
and 16:9 are fitted by height and show what a 320-wide fit shows; 9:16 is fitted by width, 1.25
times larger than a 320-wide fit.

The motions are scaled so that they start and end at the output's edges, as the original's
start and end at its screen's:

- the slide by `k_x = max(1, (W/2 + 160)/320)`, 1.1667 at 16:9, so a picture enters from the
  output's right edge and leaves past its left;
- the rise by `k_y = max(1, (H/2 − 9.6)/110.4)`, 1.974 at 9:16, so the caption's first line
  starts on the output's bottom edge.

![CRED at 16:9 at tick 3642, screen 10 sliding in, classic and smooth: the head entering at the right edge, the caption rising below; smooth's backdrop still faint](images/cred-slide-pair.jpg)

Tick 3642, ten ticks into screen 10's slide, classic and smooth.

<img src="images/cred-9x16-pair.jpg" width="300" alt="CRED at 9:16, screen 10 held, classic and smooth: the head and the four caption lines across the middle of the frame; classic on black, smooth on a dark backdrop">

Screen 10 at 9:16, classic and smooth.

## Classic

Classic follows the original's integer ramps tick by tick: the picture nearest-neighbour, the
caption's even rows, each screen's repaired palette. In wide and tall frames the scaled offsets
are rounded away from the hold, so a frame never shows more of the picture or the caption than
the real offsets do; at 4:3 they are whole and nothing changes. At 4:3 its index frames hash to
the port's at every tick tested, from the parked black to the last screen, and its colours at
nine of them; on the GPU every cell's centre at 1600x1200 is within 1/255 of the CPU model at
ticks 50, 330 and 3417.

## In the code

- [`effects/credscrl`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/credscrl),
  shared with ENDSCRL: the screens and curves (`cred.rs`), the backdrop (`backdrop.rs`), the
  glyphs (`glyphs.rs`, with
  [`crates/srr-text`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-text)),
  the passes and the stills' loading (`pass.rs`) and the shader
  ([`credscrl.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/credscrl/src/credscrl.wgsl):
  `cred_classic`, `cred_smooth`).
- The stills: [`tools/cred-stills`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/tools/cred-stills)
  and its table in `src/table.rs`.
- The design:
  [`2026-11-02-remastered-credscrl-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-credscrl-design.md)
  §3.1, §4.2 and §4.4, with the decisions in
  [`rulings/2026-11-02-credscrl.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-credscrl.md).
