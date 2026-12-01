# RAYSCRL: the 1993 scene, ray-traced again

RAYSCRL is the mirror-ball scroller: a dark blue pool of rippling water with two chrome spheres,
and a flame and then a jewelled sword scrolling past the camera, reflected in both spheres. It
starts at 6:53 in the remaster's run and is on screen for 29.5 seconds: its own 2,053 ticks, with
its last, black frame held 17 ticks until [3DSINFLD](3DSINFLD) begins. The original traces
nothing at run time: the pool is a 320x200 picture rendered offline with POV-Ray, and the strip
is copied to screen pixels through three precomputed lists. How that works is on the port's
[RAYSCRL page](https://github.com/waffleking32/SecondRealityRust/wiki/RAYSCRL).

What the remaster changes:

- Smooth ray-traces the 1993 scene again at every output pixel, from the scene files that are in
  the demo's source tree, instead of enlarging the 320x200 picture.
- The strip is a textured plane in that scene, so its reflections in the spheres are real
  mirror images, and the water reflects it too.
- The water's rings move slowly outward.
- The sword stays the original's square pixels, crisp at any size, in the direct view and in
  every reflection.
- The scroll and the fades are continuous.
- Wide and tall screens widen the camera: more pool, both spheres whole, more near water.

![RAYSCRL at 16:9 at tick 1450, the sword passing, classic on the left and smooth on the right: the same pool, spheres and sword; smooth's water also mirrors the sword below its hilt, and smooth's sphere reflections are finer](images/rayscrl-frame-pair.jpg)

Tick 1450, classic and smooth, scaled down.

## The pool, traced at every pixel

Enlarged to 4K, the picture is a 320x200 image in 190 palette colours with a checker dither:
each original pixel is a block of 9 by 10.8 output pixels at 16:9, the highlights and rings break
into steps, and the dither shows as a pattern. Its
pixels say nothing about what lies outside its frame either.

The demo's source tree has the scene the picture was rendered from, `WATER/KK.POV`: the camera,
two mirror spheres of radius 20, a rippled water plane, a sky plane, one light and fog. The
remaster rebuilt it as a small ray tracer (`scene.rs` on the CPU, `rayscrl.wgsl` on the GPU)
and measured it against the picture: rendered at 320x200, one sample a pixel, it differs from
the original picture by a mean of 3.9/255 a channel, and 95.4% of the pixels are within 16/255
on average over R, G and B. A test holds the model to a mean of at most 4.5/255 and at least
60,700 such pixels. The rest is mostly the original's palette quantisation and dither.

So smooth traces that model, in POV-Ray's own terms:

- the camera is POV-Ray's: location (10, 50, -50), looking at the origin, right length 1.33;
- each hit is shaded as POV-Ray does it, with ambient, diffuse, a phong highlight of size 80 on
  the lit side only, and a shadow ray tested against the two spheres;
- each segment is fogged, `C = min(1, (local + reflection · C_next) · exp(-t/250))`, with at
  most 5 reflections (the spheres reflect fully, the water at 0.6);
- the water's normal is the `ripples 0.4 frequency 0.04` pattern from one wave source at the
  origin: `n = normalize((0,1,0) + p · 0.4 · sin(2π(0.04·|p| - φ)) / |p|)`.

Each output pixel takes 4 samples on a rotated grid, at (±1/8, ±3/8) and (±3/8, ∓1/8) of a
pixel, averaged in linear light. The shader carries each sample's path as a composed function
from front to back instead of a stack, one sample at a time.

Upscaling the picture and the lists was the alternative; tracing was chosen because the 1993
files reproduce both the picture and the lists closely enough to stand in for them (next
section), and because a wider camera then recomposes the scene for any shape with nothing
invented.

## The strip as part of the scene

![The sword's guard at 4K, real pixels: on the left blocks of the original's pixels over the dithered pool, the guard's jewel a jagged green shape; on the right the same texels as crisp square blocks, turned with the strip, their edges clean, over a smooth pool](images/rayscrl-sword-pair.png)

Tick 1450 at 3840x2160, a crop at real pixels.

The original's lists were made by rendering the scene with a box in front of the camera whose
face carries a red ramp, then reading the red channel as the strip's column (`R1.POV` to
`R5.POV` and the converter `DATGEN.PAS`). The remaster traced those scene files too: the box's
face, through the camera and the spheres, accounts for 99.6% of the 20,858 listed pixels.
Because the ramp is not linear and the face is lit and fogged, the column and row are fitted to
the listed pixels as a small polynomial in the face's coordinates (a, b):

```
A = a/100, B = b/32
basis(a, b) = [1, A, A², A³, A⁴, B, AB, A²B, B²]
column = basis · Cc,  row = basis · Cr
```

Rounded, the fitted column is the list's at 17,330 of the 17,334 directly seen pixels, and the
row at 17,180, the rest off by one (`strip.rs`; the tests re-fit from the lists).

In smooth the face is a two-sided plane tested on every ray segment, the camera's and every
reflection's. Where a segment crosses it and the strip is inked, the strip's colour goes over
what lies behind with its coverage, `c·S + (1 - c)·C_rest`. The strip is neither lit nor fogged,
as the original's copy is not.

The strip is drawn as [sharp pixels](Sharp-pixels): each of its texels is a crisp square block
whose edges ramp over one output pixel, handing over to filtered mipmaps where a pixel covers
more than one texel. The strip is seen in perspective and, in the spheres, curved, and a pixel's
samples can take different paths, so the pixel's footprint on the strip comes from where its 4
samples land on the same path, not from screen derivatives. Where the strip is seen at a
grazing angle the footprint is squeezed along one direction; there each sample averages
`STRIP_TAPS = 3` sharp boxes along that direction, so the other direction stays sharp
(`strip_filter.wgsl`).

Two looks were tried and dropped: a bicubic strip with a crisp edge, which turned the near
sword's large blocks into smooth shapes, and an xBRZ-enlarged sword drawn filtered. Both were
replaced by the original's square pixels, which a GPU test checks: at tick 1500.5, every output
pixel that lies wholly inside one inked texel of the directly seen strip is that texel's palette
colour.

## Reflections

![The near sphere's reflection of the sword at 4K, real pixels: on the left the reflection is coarse blocks of the original's pixels; on the right a curved mirror image of the sword's hilt and guard, made of fine square texels, with the pool's rings reflected around it](images/rayscrl-sphere-pair.jpg)

Tick 1450 at 3840x2160, a crop at real pixels.

In the original, a reflected pixel's red was darkened by the fog of its longer path, so the
lists place the strip in the spheres up to about 10 columns behind where a mirror would show it
(fewer toward the window's high columns: about 4 where the red is 140). Smooth's reflections
use the same mapping as the direct view, so they are where a mirror puts them, and their texels
are as sharp as the direct view's.

![The water below the sword's hilt at 4K, real pixels: on the left the dithered pool with a bright ring and no strip; on the right the sword's reflection in the water, bent by the ripples and broken into arcs](images/rayscrl-water-pair.jpg)

Tick 1450 at 3840x2160, a crop at real pixels.

The original's row mask, `GREEN.CLX`, has no rows where the water would mirror the strip:
tracing the model finds about 2,100 such pixels, and about 1,100 more through the water and a
sphere, and none are in the lists. Smooth adds them. The water reflects the strip at its
reflection of 0.6, bent by the ripples.

## Moving water and continuous time

The original's water is a still picture. Smooth moves the ripples' phase with time,
`φ = RIPPLE_SPEED · t` with `RIPPLE_SPEED = 0.2` wavelengths a second, so the rings travel
outward one wavelength (25 units) every 5 seconds; `φ = 0` would be the original's still water.
The demo's planning file calls the part "vesisinus", water sine.

The original moves its 158-column window of the strip one column every third tick and draws one
of three in-between maps each tick, so the strip advances in a three-tick cycle. Smooth reads
the strip at the middle map's position and moves it continuously, `N = (t - 656)/3` columns: at
the whole ticks where every map agrees, the texel column under each directly seen pixel is
classic's at 16,752 of 17,334 pixels and within one at all of them (a test checks this at two
ticks).

The fades act on the final colour in 6-bit units, per channel, in continuous time: the fade-in
raises red twice as fast as green and blue, `min(R, t - 8)` against `min(G, (t - 9)/2)`, as the
original's does by a quirk of its loop, so the highlights glow orange on the way in; the fade-out
lowers red twice as fast again. At whole ticks this lands on the original's palette steps. The
original holds the seven full-blue and two full-green entries at 62 during the hold; smooth
shows them at 63. See [Smooth gradients](Smooth-gradients) for the output.

## Wide and tall screens

The camera simply widens. Both styles keep the original's 320x200 view wholly inside every shape;
16:9 widens the horizontal field from 67.2° to 83.1° and shows both spheres whole on the right
and more water and more of the strip's near end on the left.

Tall shapes stay centred until the view would reach above row -66 of the original's grid, the
water's far edge, above which the fog is black; from about 4:5 on the top stays there and the
rest of the height goes below. The row is computed from the model, not set by hand. 9:16 shows
rows -66 to 408: the far water above the frame and the lit near water below it, with a large
ring highlight and the near sphere's lower half (see [Any screen shape](Any-screen-shape)).

<img src="images/rayscrl-9x16-pair.jpg" width="300" alt="RAYSCRL at 9:16 at tick 1450, classic on the left and smooth on the right: the sword and spheres in the upper half, the near water with a bright ring below; smooth shows the sword's reflection in the water">

Tick 1450 at 9:16, classic and smooth.

## Classic

Inside the 320x200 frame classic is the original exactly: the picture, the three lists and the
window's shifts reduced to a closed form for any tick, and the palette's fades with their quirks.
Its 64,000-byte index frame hashes to the port's dumps at 18 ticks from 0 to 2,052, and once more
past the end to check that the last frame holds; on the GPU a test checks every cell's centre at
1600x1200 against the CPU frame at ticks 1000 and 1500.

Outside the frame there is no picture to show, so classic continues the scene on the original's
grid, one cell a reference pixel, from the same model smooth traces:

- the pool is the model's colour at the cell, dithered between two of the 190 palette entries
  the picture uses, in the picture's own checker phase along each edge (a flat quantisation
  showed a seam where the picture ends);
- at the 16:9 sides the first `SIDE_BLEND = 6` columns blend from the picture's edge tone into
  the model, because the picture's first column is darker than the model there;
- the strip is traced as the lists were made, with the fog shift of the reflections, and drawn
  with the first map's timing.

So the three-map pattern of the strip stops at the frame's edge, and a faint misalignment of the
rings can show there; inside, nothing changes.

## In the code

- [`effects/rayscrl`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/rayscrl):
  the scene model (`scene.rs`), the strip's fitted mapping (`strip.rs`), classic's closed form
  and palette (`classic.rs`), the view and classic's grid outside the frame (`grid.rs`),
  smooth's continuous scroll, ripples and fades (`smooth.rs`), and the shaders
  ([`rayscrl.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/rayscrl/src/rayscrl.wgsl),
  [`strip_filter.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/rayscrl/src/strip_filter.wgsl)).
- The design:
  [`2026-11-02-remastered-rayscrl-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-rayscrl-design.md),
  with its rulings in §6 and the notes in
  [`rulings/2026-11-02-rayscrl.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-rayscrl.md).
