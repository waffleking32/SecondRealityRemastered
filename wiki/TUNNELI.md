# TUNNELI: the dot tunnel

TUNNELI flies down a winding tunnel made only of dots, 64 to a ring. The far rings fade into a
black mouth that swings across the screen as the path bends, and bands of 8 bright and 8 dim rings
travel toward the viewer. The tunnel builds from the far end, runs for about 12 seconds and empties
from the far end. It starts at 2:36 in the remaster's run and lasts 15.4 seconds, the last 20 ticks
of them its black last frame held. How the original keeps the path as a chain of offsets and draws
each ring from a precomputed ellipse table is on the port's
[TUNNELI page](https://github.com/waffleking32/SecondRealityRust/wiki/TUNNELI).

What the remaster changes:

- Each ring is a record at a continuous depth, so the rings glide toward the viewer between ticks;
  at whole ticks the rings are at the original's depths.
- Smooth computes the ellipses from their formulas, with exact sines, instead of reading a table
  of whole pixels, and moves the camera on a smooth curve between ticks.
- Smooth's dots are fine round points, anti-aliased, at sub-pixel positions, a little larger near
  the camera; their light is kept close to the original pixel's.
- The fog and the bands are continuous greys, and the rings fade in at the far end and out at the
  camera instead of popping.
- The original's erase-what-you-drew holes are gone in both styles.
- Smooth's rings keep the original's shape in every frame shape, portrait included.

![TUNNELI at 16:9 at tick 700, classic on the left and smooth on the right: the dot tunnel bends toward the lower right, its black mouth low and right of centre](images/tunneli-frame-pair.jpg)

Tick 700, the path bent, classic and smooth.

## The rings between ticks

The original moves the tunnel one ring a tick: every tick, each record of the chain shifts one
place toward the camera and is drawn on the next ellipse of the table. Played at 120 frames a
second, the tunnel would move in steps of 70 a second, each a ring's spacing.

The remaster treats each record `j` as a ring at a depth that falls continuously with time `s` (in
ticks):

```
d(j, s) = j + 100 − s          // the record's depth
z(d)    = 16384 / (7d + 95) + 10   // its ellipse's radius (classic: integer division)
```

At whole ticks `d` is the original's ring number, so classic draws the original's frame there and
smooth the same rings without the original's rounding; between ticks every record moves toward the viewer and grows. A record's own place on the path,
`H(j)`, is a fixed point and is never interpolated. The camera is the chain point `s − 95`:
classic moves it linearly between records, smooth on a Catmull-Rom curve through them
(`camera` in `chain.rs`), so the bends turn without a kink at every tick. Both pass through the
original's points at whole ticks.

Where classic reads the ellipse from the original's table of whole pixels, smooth evaluates it:

```
x = 160 + 1.7·z·sin(aπ/32) + H(j).x − O(s).x
y = 100 +     z·cos(aπ/32) + H(j).y − O(s).y      // O: the camera; nothing rounded
```

At whole ticks these points are within 2.31 pixels across and 1.31 rows down of the table's,
which rounded `1.7·z`, the sines and the depth table. This part is the original's mathematics
evaluated without its rounding.

## The dots

In the original a dot is one pixel. At 4K that pixel is a block 9 pixels wide and 10.8 tall, and
the tunnel's far wall, where the dots crowd, becomes a mosaic of grey squares.

![The tunnel's mouth at 4K, real pixels: on the left grey square blocks, dim and crowded at the mouth; on the right small round dots, brighter, with black between them](images/tunneli-mouth-pair.png)

The left rim of the mouth at 3840x2160, tick 300, a crop at real pixels.

Smooth draws each dot as a round point with an anti-aliased edge one output pixel wide,
`clamp((R − dist)/p + ½, 0, 1)` for a radius `R` and an output pixel `p`, at its unrounded
position (`tunneli.wgsl`). Three choices shape it:

- **Size.** The diameter is `0.6·√(z(d)/z(80))` reference units (`DOT_DIAMETER_FAR` in
  `dots.rs`), where a unit is the width of an original pixel: 0.6 at the far end, 1.18 at the
  camera, so 5.4 to 10.6 pixels at 3840x2160. The square root gives a mild cue of nearness: the
  ellipse grows 3.9 times from the far end to the camera, the dot under 2 times. The first
  smooth dots were discs twice this size, larger than the original pixel; a quarter of the
  present area left the far wall lost in black at viewing size.
- **Light.** A point this fine is seen by its light, colour times area, and it shrinks with depth.
  So its linear colour is multiplied by `z(5)/z(d)` (`smooth_gain`), 1 at the camera and 3.9 at
  the far end, and every dot gives the same share, 0.91, of the light of the original's pixel of
  the same grey. The fog and the bands keep the original's ratios; the brightest gained colour is
  0.98, so nothing clips, and the whole frame has about 0.95 of classic's light.
- **A floor.** A dot narrower than 1.5 output pixels (`FLOOR_DIAMETER_PX`) is drawn 1.5 pixels
  across with its alpha scaled down by the area ratio: it keeps its light, not its size. At 1.5
  pixels a moving point's total coverage stays within ±6% wherever it sits on the pixel grid; at
  1.0 it is ±10%, and the point twinkles as it moves. The floor acts only below about 1280x720.

The dots are drawn far to near and blended "over" in linear light, which is the original's
painter's order: a near dot covers a far one.

## Fog, bands and the ends

The original's grey is one of two 6-bit ramps, bright `64 − k` and dim `(64 − k)·3/5`, for the
ring's depth level `k = round(d / 1.3)`. Smooth takes the same ramps in real numbers,
`64 − d/1.3` and `0.6` of that (`grey` in `rings.rs`), so the fog deepens continuously; a ring's
band, bright or dim, belongs to its record, so neighbouring bands never blend.

At the far end a new record appears at grey 2 in the original. Smooth fades its grey in over its
first tick, `clamp(81 − d, 0, 1)`; the farthest ring is drawn first, over black, so a grey fade is
right there. At the camera the original's last ring is black. Smooth fades the nearest ring's
opacity out over its last unit of depth, `clamp(d − 5, 0, 1)`: it is drawn last, over the far rings,
and a grey fade would paint near-black dots across them (ruling T3).

Some of the original's behaviour is a side effect of its method and is left out in both styles.
The original never clears the screen; each dot erases its own previous position before plotting,
and a near ring's erase can land on a far ring's dot drawn earlier in the same frame. Over the full
tunnel that leaves 36 to 447 pixels a frame unlit. The remaster draws the clean set: every pixel the
original lights, lit with the same grey, and those holes filled.

## Wide and tall screens

Landscape frames fit the original's 4:3 frame and widen it: at 16:9 there are 53 units more at each
side, which the near rings fill, since their ellipses reach up to about 243 units either side of the
centre. They show dots the original clipped at its screen's edge. The two nearest rings are not
drawn in either style: the original's ring 5 is black and its ring 4 is wider than its screen, so
neither ever put a dot on it.

![TUNNELI at 9:16, classic on the left and smooth on the right: classic's tunnel is turned a quarter turn, its rings taller than wide; smooth's rings are upright and wider than tall](images/shape-tunneli-9x16-pair.jpg)

At 9:16 the two styles differ. The original's rings are 1.417 times wider than tall. Smooth keeps
the tunnel upright with one scale for both axes, so the rings keep that shape in every frame; its
portrait view is the square frame's height of tunnel, 320 units, and `320·w/h` wide
(`SMOOTH_PORTRAIT_H` in `pass.rs`), which at 9:16 is 180 x 320 units. When the path bends far, the
mouth runs off the side. Showing the 16:9 frame's area instead would cut fewer far dots but leave
about 13% of the height unlit at the top and at the bottom. Classic turns the whole tunnel a
quarter turn clockwise, a rotation rather than a mirror so the bends keep their handedness
(ruling T1); the path's larger, vertical wander then crosses the screen's narrow axis, as it does
in landscape. [Any screen shape](Any-screen-shape) has more on this choice.

## Classic

Classic draws each dot as the original's pixel cell, a flat opaque rectangle 1 x 1.2 units on the
320x200 grid (widened to one output pixel if the output is smaller than the original), with the
original's ellipse table, the integer depth table and the 6-bit greys. Its rings move continuously
too, snapped to the grid, and the camera moves linearly between records.

The tables are generated from the original's generator formulas and match the shipped
`TUNNEL.DAT` and `SINIT.DAT` word for word, which holds only with round-half-to-even, the FPU's
default; round-half-away gets 286 words wrong. Classic's positions are checked against the port's
dots at two ticks, and a CPU raster of classic on the 320x200 grid lights every pixel the port's
frames light, with the same grey, plus the erase holes (measured; a test pins its counts). A GPU
test at 1600x1200, where each original pixel is a 5x6 block, checks the centre and the corners of
every cell against that raster (`classic_at_4_3_is_the_ports_grid`).

## In the code

- [`effects/tunneli`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/tunneli):
  the generated tables (`tables.rs`), the chain and the camera (`chain.rs`), the rings' depths,
  greys and fades (`rings.rs`), the dots' size and light (`dots.rs`), the view for each frame shape
  (`pass.rs`) and the dot shader
  ([`tunneli.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/tunneli/src/tunneli.wgsl)).
- The design:
  [`2026-11-02-remastered-tunneli-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-tunneli-design.md),
  with the decisions in
  [`rulings/2026-11-02-tunneli.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-tunneli.md).
