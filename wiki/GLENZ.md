# GLENZ: glass solids

GLENZ is the "glenz vector" part: a faceted glass solid drops onto a checkered plate, bounces and
wobbles like jelly, and spins; then the plate goes, and a second, red glass solid grows around the
first. It starts at 1:49 in the remaster's run, opens the second stretch of music, and lasts 47.3
seconds. For its first 10 seconds, while the music starts, it keeps [BEGLOGO](BEGLOGO)'s title
picture on screen, then closes two black bands over it as the picture greys
([The opening](#the-opening)). How the original makes glass without blending a single
pixel, by XORing palette indices and letting a palette of tinted groups do the mixing, is on the
port's [GLENZ page](https://github.com/waffleking32/SecondRealityRust/wiki/GLENZ).

What the remaster changes:

- The palette-index model is kept and evaluated per sample: four samples a pixel in smooth, each
  with its own XOR index and colour, averaged in linear light. The glass looks as the original's,
  with anti-aliased edges.
- The wipe over the title, the plate's bounce and the animation run between the original's frames: positions,
  scales and angles are interpolated, the shades are real numbers, and the fades are continuous.
- The checkered plate is drawn as an exact perspective checkerboard instead of the hatched picture.
- In a frame taller than 4:3, the first solid falls in from above the top edge instead of
  appearing in mid-air.

![GLENZ at 16:9, classic on the left and smooth on the right: the blue and white glass solid resting on the purple checkered plate, the checks visible through its lower faces](images/glenz-frame-pair.jpg)

Tick 1300, the solid on the plate, classic and smooth.

## The opening

GLENZ draws nothing of its own for its first 709 ticks. The original leaves BEGLOGO's screen and
palette alone while it waits for its music, so the title picture stays up: BEGLOGO's 2.5 seconds of
fade-in are followed by 10 seconds of the finished picture. Then `zoomer2` (`ZOOMER.C`) runs 47
frames: a black band grows down from the top and a narrower one up from the bottom, and each frame
the palette's entries 0 to 127 move toward grey level 30 of 63,

```
pal2 = (pal1·(32 − c) + 30·c) >> 5          // c = frame, at most 32
```

The title picture uses entries 1 to 79 only, so all of it greys, and by the last frame the strip
between the bands is a flat grey. The next frame clears the screen and the plate bounces in.

![GLENZ at 16:9 at tick 300, classic on the left and smooth on the right: BEGLOGO's title picture, the same as BEGLOGO's last frame](images/glenz-title-pair.jpg)

Tick 300, the music wait: BEGLOGO's last frame, unchanged.

![GLENZ at 16:9 at tick 730, classic on the left and smooth on the right: the title picture faded to a grey-blue, between a black band at the top and a thinner one at the bottom](images/glenz-wipe-pair.jpg)

Tick 730, wipe frame 22: the picture two thirds of the way to grey, the bands closing.

The picture is drawn by BEGLOGO's own code (`TitlePicture` in `effects/logos/src/title.rs`), the
same pass and the same state as BEGLOGO's last frame, so the change of part is invisible, in
both styles and at any shape, and the picture GLENZ holds is whatever BEGLOGO draws. GLENZ's
composite then draws only the bands over it. Classic is the original's integers at whole frames:
at 4:3 every cell of the 320x400 screen is the port's within 1/255, the bands on the original's
rows. Smooth moves the bands and the grey continuously between frames and puts the real fade
on the title's learned upscale, as BEGLOGO puts its own fade from white ([BEGLOGO](BEGLOGO));
the bands' edges are anti-aliased. As everywhere in GLENZ, the bands start at the output's own edges, so a tall or wide
frame closes on the same strip (ruling G4).

The port's stand-alone `--part glenz` run has nothing to inherit, so it shows black and then
bands over a field fading from black to grey; the remaster showed that too until the owner, after
watching the whole demo, missed the title (ruling G4).

## Glass with anti-aliased edges

The original's pixel is a palette index built by XOR: every triangle that covers the pixel toggles
some bits, and the background ORs in its own. The high nibble names the first solid's front face,
whose 16 palette entries are that face's tint over each of the 16 possible things behind it. Run as
it is at 4K, this has one problem: an index cannot be averaged. Half of index 0x23 and half of 0x05
is not a colour, so the usual ways to smooth an edge, multisampling a colour or blending, do not
apply.

Smooth keeps the model and moves the averaging after it. A frame is two passes
(`effects/glenz/src/glenz.wgsl`):

1. **Coverage.** The 48 triangles of the two solids, projected on the CPU, are drawn with no depth
   test and no culling, additively, into a 4-sample `Rgba16Float` texture (`SMOOTH_SAMPLES` in
   `pass.rs`). Each sample counts the triangles that cover it: R holds the first solid's front face
   (its number plus one; a convex solid has at most one front face at a point), and G, B and A count
   the triangles that toggle bits 2, 0 and 1. Whether a triangle is a front or a back face is the
   GPU's `front_facing`.
2. **Composite.** For each of the 4 samples, the shader rebuilds the original's index and colour:

   ```wgsl
   j = (G & 1) << 2 | (A & 1) << 1 | (B & 1) | bg      // the XOR, then the background's OR
   colour = face > 0 ? min(63, base[face] + backpal[j] / 4) : pal[j]
   ```

   then divides by 63, decodes sRGB to linear, and averages the 4 samples.

So each sample sees exactly the colour the original would give a pixel there, and an edge pixel is
a mix of the original's colours in proportion to its area. The rasteriser's rule for shared edges
gives every sample to exactly one of two triangles that meet, as the original's boundary toggles
do, so the XOR never shows a seam inside a solid.

![The red solid's edge at 1080p, enlarged eight times: on the left a stair-stepped edge against black, on the right the same edge with a soft one-pixel ramp](images/glenz-edge-pair.png)

The red solid's edge at 1920x1080, tick 2700, a 54x45 crop enlarged eight times by nearest
neighbour. Classic draws the solids at full output resolution too, but with one sample, so its
edges step; the two solids are not at quite the same place, since classic keeps the original's
integer arithmetic and row grid.

The face colours are the original's too. The shade of a front face is its projected area, the
original's cross product measured in original pixels, `cross / 128` (`cross / 256 + cross / 512`
once the red solid has outgrown the first), with a blue or grey base. Smooth keeps the fraction
where the original shifts it to an integer, so a face brightens continuously as it turns toward
the viewer. Because the area is measured in original pixels, a face is as bright at 4K as at
320x200.

## Between the original's frames

The original's main loop runs once per tick, in 16-bit integers whose overflow the motion depends
on: the third landing's spring wraps. The remaster replays that loop once on the CPU, frame for
frame in the same 16-bit arithmetic (`physics.rs`), and keeps each frame's state. Both styles then
read the part at any time between ticks: positions, scales and the jelly squash are interpolated
between neighbouring frames, and the angles are closed forms, `rx = 32F` and `ry = 7F` tenths of a
degree for frame `F`, and `3600 − rx/3` and `3600 − ry/3` for the red solid, which smooth takes
without the original's integer division. The transform and the projection, `sx = 160 + 256·X/Z` and
`row = 130 + 213·Y/Z`, are the original's in floating point.

The palette phases follow the same frames. The plate's colours fade out over 64 frames, and the
whole picture over the last 64; smooth's fade factors, `clamp(765 − F, 0, 64)/64` and
`clamp(2134 − F, 0, 64)/64`, run continuously, with the original's one-frame palette lag folded
in, where classic steps a 6-bit level a frame. The plate's erase, two rows a frame in the
original, is a continuous line in smooth.

One thing smooth leaves out on purpose. Between frames 744 and 800, while the solid rests, the
replay's height alternates between −2799 and −2815, so the solid twitches by 16 units every frame;
smooth holds it at −2799, the value it keeps from frame 800 on (`HELD_YPOS` in `geometry.rs`).

## The plate

The plate is the picture `FC.UH`, 100 rows of checks in perspective and 8 rows of front edge,
stretched over a band that bounces into place. The checks are hand-drawn, with a hatching of
lighter and darker pixels, and at 4K one picture pixel is 9 x 10.8 screen pixels: the hatching
becomes a coarse texture of blocks, and the checks' boundaries step.

![The plate under the solid at 4K, real pixels: on the left the checks are made of visible blocks with a hatched texture, on the right flat checks with clean straight boundaries; the glass solid's corner is over both](images/glenz-plate-pair.png)

The plate and the bottom of the solid at 3840x2160, tick 1300, a crop at real pixels. The checks
show through the glass in both.

Smooth draws the plate as an analytic perspective checkerboard fitted to the picture
(`procedural_index` in `plate.rs`): 10 x 6 checks, the sides meeting at a horizon 140 rows above
the plate's top edge, and

```
u = 5 + 5·(x − 160) / (160·(p − p_h)/240) − 0.14      // across
v = 6·(1/141 − 1/(p − p_h)) / (1/141 − 1/240)          // deep, with p_h = −140
light where ⌊u⌋ + ⌊v⌋ is odd
```

On the plate's rows 2-99, its light and dark checks agree with the picture's light and dark pixels
on 91.3% of them; the rest is the hatching, which the checkerboard drops. It still returns a
palette index (6 for a light check, 2 for a dark one, 12 for the front edge), not a colour,
because the solids' back faces OR their bits into it: the glass over the plate keeps the
original's colours. Its edges are anti-aliased by the same four samples as the solids'.

## Wide and tall screens

![GLENZ at 9:16 at tick 1155, classic on the left and smooth on the right: the plate in the lower half in both; at the top, only smooth shows the blue solid falling into view](images/glenz-9x16-pair.jpg)

Tick 1155 at 9:16: classic has no solid yet; smooth's is falling in from above the frame.

GLENZ is fitted whole in every shape, its 4:3 frame centred ([Any screen shape](Any-screen-shape)).
At 16:9 the plate is a finite object, black beyond its corners, and the red solid is cut at the
top and bottom as in the original. At 9:16 the frame reaches 137 rows above the original's and
below it; there the red solid is seen whole, and the plate's front edge shows under the band until
the erase, which clears everything below the band down to the frame's bottom edge (ruling G1).

The original's first solid starts its fall at rest just above row 0, so in a tall frame it would
appear hanging in the air at tick 1160. In a frame narrower than 4:3, smooth starts it instead
where its bounding sphere is just above the frame's top edge, and drops it with one constant
acceleration chosen to reach the original's lowest point before the first bounce, frame 149, at
the original's moment and speed (`entry.rs`). At 9:16 the fall starts at tick 1069 and its
acceleration is 0.481 a frame squared, against the original's 0.775; from frame 149 on, the
landing, the bounces and the rest are the original's. Meeting the original's fall part way down
instead was decided against: that fall starts from rest, so joining it from higher up would take a
fall at an eighth of its gravity for about five seconds and then a sudden jump to full gravity.

At the end, the original fades the low palette and leaves the first solid's glass groups at full
brightness. In landscape that solid is mostly above the frame by then; at 9:16 it would hang
unfaded above the 4:3 frame for about 0.7 seconds, so smooth fades the groups with everything else
(ruling G2).

## Classic

Classic is the original's arithmetic: the wipe and the bounce in whole bodies on the integer row
grid (the wipe's palette with the original's integer fade), the plate as `FC.UH`'s pixels nearest-neighbour, the second solid's angles with integer
division, the 6-bit fades in whole frames, the `>> 2` tint, the height's twitch, the original's
first fall, and the unfaded groups at the end. The face shades and which faces are front come
from the original's integer path at the whole frame (its 16-bit matrix words and projection),
including the quirk that a face shows shade 0 on the frame it becomes visible. The solids
themselves are drawn at output resolution, one sample a pixel. Where the GPU's floating-point
winding calls a nearly edge-on face front and the integer path calls it back, the face keeps a
black base and shows a dim sliver; forcing the integer facing would break the one-front-face
count in R (ruling G3).

There is no frame-for-frame hash for GLENZ after its opening. The opening is checked against the
port's whole-demo frames (`classic_wipe_is_the_ports` in `effects/glenz/tests/title.rs`). The
tests check the rest by its pieces against the port: the
16-bit replay's values at chosen frames, the three landings and the palette phases, the matrix
words within ±4, every visible face's palette base at whole frames
(`classic_bases_are_the_ports_at_whole_frames`), the frame the solid first shows, and the
golden images in both styles.

## In the code

- [`effects/glenz`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/glenz):
  the opening over BEGLOGO's picture (`effect.rs`, with `TitlePicture` from `effects/logos`), the 16-bit replay (`physics.rs`), the transform, shade and smooth's hold (`geometry.rs`),
  classic's integer facing (`fixed.rs`) and slots (`slots.rs`), the palettes (`palette.rs`), the
  plate (`plate.rs`), the fall-in (`entry.rs`), the part as a function of time (`timeline.rs`) and
  the two passes
  ([`glenz.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/glenz/src/glenz.wgsl),
  `pass.rs`).
- The design:
  [`2026-11-02-remastered-glenz-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-glenz-design.md),
  with the decisions in
  [`rulings/2026-11-02-glenz.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-glenz.md).
