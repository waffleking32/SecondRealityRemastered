# U2E: the city at any shape

U2E is the city flight near the end of the demo: JPLOGO's picture whitens into a white column, the
column widens into a white band, then
the camera dives into a city of flat-shaded tower blocks and Gouraud-shaded trees, chases a chrome
ship and cars between the buildings, climbs over the roofs and flies out to a 3D "Future Crew"
logo lying on the ground, before the screen fades to white. It starts at 8:03 in the remaster's
run and lasts 55.6 seconds, 3,899 ticks, with the music starting again from order 18 of MUSIC0.
It is the second part built on Psi's VISU vector engine, after [U2A](U2A), and shares the
remaster's engine crate with it. How the original plays its 3D Studio animation is on the port's
[U2E page](https://github.com/waffleking32/SecondRealityRust/wiki/U2E).

What the remaster changes:

- The objects are drawn as in U2A's smooth: a depth buffer instead of the painter's order,
  4x multisampling, and the original's light evaluated per pixel through its colour ramps.
- The flight plays in continuous time: the camera and the objects are interpolated between the
  animation's states, which the original shows for two ticks each.
- The black void becomes a dark road plane under a night sky.
- It opens on JPLOGO's picture and whitens it, as the demo does, in every run
  ([The opening](#the-opening)).
- The letterbox is gone: the city's window fills the screen in every shape, and the intro's
  column and band are recomposed to match.
- Where a tall or very wide screen sees beyond what the animation stored, the city is rebuilt
  from its other objects, with the vehicles' missing paths bridged.
- The fade to white is continuous.

![U2E at 16:9 at tick 1682, at street level in front of a building's entrance, classic on the left and smooth on the right: the same buildings and pavements; classic's street is black, smooth's is dark asphalt](images/u2e-frame-pair.jpg)

Tick 1682, classic and smooth, scaled down.

## The opening

When U2E starts, JPLOGO's settled picture is still on screen, and U2E does not clear it: it
reads the palette JPLOGO left and, over its first 33 ticks, brightens it,

```
for step n = 1 .. 33:  entries 1..253 += 2  (at most 63)      // step n shows at tick n
```

Entry 0, the black around the picture, is left alone. JPLOGO's picture uses only entries 1 to 65
(its own blacks were moved to entry 64), so the whole picture whitens and nothing else does: by
tick 32 every entry it uses is at 63, and the screen is a solid white column, the picture's 185
columns, on black. It holds for 16 ticks; at tick 49 `fadeset` redraws the same column in U2E's
own screen layout, and the intro below takes it from there.

![U2E at 16:9 at tick 16, classic on the left and smooth on the right: JPLOGO's painting of the rider half-way to white, the colours washed out; classic on black, smooth on a darkened backdrop](images/u2e-whiten-pair.jpg)

Tick 16, step 16: the picture half-way to white, classic and smooth.

The picture is drawn by JPLOGO's own code (`JellyPicture` in `effects/logos/src/jelly_picture.rs`),
the same pass and the same state as JPLOGO's last frame, so the change of part is invisible in
both styles and at any shape. Classic is the original's integers at whole ticks: at 4:3 every
cell of the 320x400 screen is the port's within 1/255. Smooth takes a real step, so the picture
brightens continuously; its learned upscale has no palette, so it gets the same rule on its
display value, `min(1, v + 2n/63)`, which keeps within 2% of the painting decoded through the
whitened palette. Smooth's blurred backdrop stands where the original has that untouched black,
so it fades out to black over the same 32 steps.

The original's column and the remaster's are not the same size: without the letterbox the
intro's column is laid out on the city's window, which fills the screen, while JPLOGO's picture
is laid out on its own. At 16:9 the white picture is 43% of the width and the column 58%; at
9:16 smooth's picture is centred, 77% of the width and 56% of the height, and the intro is the
band across the frame. Both styles grow the white from one to the other over ticks 49 to 67,
before the sides start to brighten; from tick 67 the intro is exactly what it was. Smooth moves
continuously with anti-aliased edges; classic moves at whole ticks on its own pixel grid, from its
picture standing on the floor to its upright column. At 4:3 the picture's columns are the
column's, so there classic is the original's frame throughout.

<img src="images/u2e-grow-9x16-pair.png" width="300" alt="U2E at 9:16 at tick 58, classic on the left and smooth on the right: classic shows a white rectangle standing on the bottom edge, rising toward a full-height column; smooth shows a white rectangle in the middle, most of the width and a little over half the height, growing toward a band across the frame">

Tick 58 at 9:16: the white half-way from the picture to the column (classic) and to the band
(smooth).

The port's whole-demo run shows this opening too. At the version the remaster is checked against
(tag `v2026-10-31.0`) it had one difference, which the remaster does not copy: it switched to
U2E's 200-line view as the part starts, so for those 49 ticks it showed the top half of JPLOGO's
screen doubled, where the original keeps JPLOGO's 400-line mode until just after `fadeset`. The
port has since been corrected (its commit `d010b86`).

## The intro without bars

The original's intro is a white column that becomes a white band between two black bars: the
column's ends fade to black above and below the city's window, rows 25 to 174, while its sides
brighten. The window is 320 x 150 of the original's tall pixels, which is exactly 16:9; the
remaster makes it fill the screen in every shape, so there are no bars to close in. The column
keeps its full height, and only the sides brighten, from tick 68 to 98, until the screen is white.

The column comes out of JPLOGO's whitened picture ([The opening](#the-opening)). Smooth draws
its edges by exact coverage of each pixel.

<img src="images/u2e-intro-9x16-pair.png" width="300" alt="U2E's intro at 9:16 at tick 85, classic on the left and smooth on the right: classic shows a white column down the middle between grey sides; smooth shows a white band across the middle between grey strips above and below">

Tick 85 at 9:16, the sides brightening, classic and smooth.

In a portrait frame smooth lays the intro on its side: the frame is treated as a landscape one
turned a quarter turn, so the column becomes a band across the frame, 68/320 to 253/320 of the
height at 9:16, which is the shape the city is about to take. Classic keeps the upright column.

## Continuous flight

The animation is a stream of 1,801 states, and the original shows each for two ticks, 35 a
second. The remaster runs the stream once when the part is prepared and keeps every state's
camera and object poses. At tick t the state is `s = (t - 280)/2`, a real number. The camera's
position is interpolated linearly and its rotation entry by entry, then made orthonormal again;
the largest turn between two states is about 4.5 degrees, and a test holds the result within
0.001 radians of a true spherical interpolation. An object's pose is interpolated only when it is
drawn at both states; nothing is blended across an object switching on or off.

Classic moves its geometry the same way, but takes its decisions, the painter's order, the face
lists and the shades, from the original's integer pipeline at the whole state, so its shades still
change 35 times a second.

## The objects

![A Gouraud-shaded tree at 4K, real pixels, at tick 1182: on the left diagonal bands of green, one palette step each; on the right a continuous green gradient](images/u2e-tree-pair.png)

Tick 1182 at 3840x2160, a crop at real pixels.

The renderer is U2A's (see the [U2A page](U2A#the-ships)): the faces the original's pipeline
would draw, at the interpolated pose; a reversed-Z depth buffer instead of the painter's order;
4x multisampling; and the original's light, fixed in camera space, computed in floating point,
per pixel for Gouraud faces, and read between neighbouring entries of each material's palette
ramp. So the colours are the original's, without the steps between them.

The painter's order needed hacks that the depth buffer does not: the original gives every object
whose name starts with `_` a fixed far distance, and forces the chrome ship's distance to 1 while
the frame counter is between 1800 and 2200 (states 901 to 1099). Smooth draws true occlusion
instead. Faces that lie in one plane and overlap would flicker under a depth test, so each gets a
tiny depth nudge in the original's drawing order; measured, no face of the scene needs one, so
only the per-object order of the nine `_` objects is in use.

The original's projection is kept in both styles: focal lengths of 446 across and 391 down, with
a row 1.2 units tall, so the picture is 5.2% taller than a true perspective, and its centre half a
pixel left of and above the window's. That keeps the picture on the original's frame.

## The road and the sky

![The Future Crew logo at the end at 16:9, tick 3700, classic on the left and smooth on the right: in classic the logo floats in black; in smooth it lies on dark blue-grey ground under a dim sky](images/u2e-logo-pair.jpg)

Tick 3700, classic and smooth, scaled down.

The original's city stands in a black void: the streets between the slabs, the ground beyond the
city and the sky are all black. At 4K, and with more of the scene in view, that reads as holes.
Smooth draws a full-screen pass before the objects (`fs_world` in
[`u2e.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/u2e/src/u2e.wgsl)):

- a road plane at world height `ROAD_Z = -152`, just under the lowest wheel of the cars, dark
  asphalt `(5, 5, 7)` in 6-bit units, hazing linearly to the horizon colour `(6, 8, 12)` between
  20,000 and 200,000 units away; it writes depth, so the slabs' bases and anything below the road
  are hidden behind it;
- a night sky by the view ray's elevation, from the horizon colour to black at 30 degrees
  (`SKY_TOP`).

So the streets are asphalt, and the logo at the end lies on the ground under a dim horizon. A
test checks that the bottom of a 9:16 frame at tick 1400 is less than 2% pure black. Classic keeps
the black void.

## Wide and tall screens

Every shape fits the window's 320 x 180 units inside the output, centred: 16:9 shows exactly the
original's window, 4:3 gains 30 units above and below, and 9:16 keeps the original's horizontal
field of view and widens the vertical one from 2 x 10.9 to 2 x 31.2 degrees. See
[Any screen shape](Any-screen-shape).

<img src="images/u2e-9x16-pair.jpg" width="300" alt="U2E at 9:16 at tick 1051, classic on the left and smooth on the right: the ship between tall buildings above a park with trees; the black sky above in classic, a dark gradient in smooth, and a dark road in smooth">

Tick 1051 at 9:16, classic and smooth.

Seeing more is not free here. The stream only carries an object while it had a visible pixel in
the frame the scene was exported with, which is the original's full 320 x 200 screen, the 4:3
extent; everything else is missing or frozen in a stale pose. Inside that extent, 16:9, 4:3 and
the shapes between, the remaster draws the stream as it is. Beyond it, 9:16's extra height and the
sides of shapes more than 2% wider than 16:9, it draws a rebuilt scene (`extended.rs`), in both
styles:

- the 51 objects that never move are present at every state, so the city is always there;
- two slowly moving objects hold their first and last poses outside their spans;
- the ship and the cars are bridged across gaps of up to 160 states: the position along a cubic
  Hermite curve between the poses either side, with tangents from the motion at both ends, and
  the rotation by spherical interpolation;
- a bridge must never pass through the export frame, since the stream says the vehicle was not
  visible there; that is checked at every bridged state and at quarter states between, and the
  states where it would are dropped, so the vehicle is absent there instead. Longer gaps are not
  bridged.

## The fade to white

The original fades the last picture to white by adding 4 to every palette entry each tick for 16
ticks, writing the palette shifted by one entry, so every colour also slides one step along its
ramp. Classic keeps that. Smooth adds `4n` to every colour in 6-bit units with a continuous `n`,
the road and the sky included, without the shift.

## Classic

Classic draws the original's frame: the painter's order with the original's object sort, name
hacks and face lists, the integer flat and Gouraud colour indices, one sample per pixel, over the
black void, after the opening's whitening of JPLOGO's picture with the original's integers
([The opening](#the-opening)). A CPU reference transliterated from the port's VISU code reproduces the port's frames
exactly, SHA-256 for SHA-256, at ten states of the stream (one of them pins the ship's
distance-1 hack), and the fade's palettes at three ticks. On the GPU, classic is compared with
that reference on the original's grid and held, state by state, to its measured share of
differing pixels plus half a point; the differences are the original filler's block-wise Gouraud
spans and its near-clip colour, as for [U2A](U2A#classic). Classic differs from the original in
moving its geometry continuously and, in 9:16 and very wide frames, in drawing the rebuilt scene.

## In the code

- [`effects/u2e`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/u2e):
  the timeline (`timeline.rs`), the rebuilt scene and the bridges (`extended.rs`), the CPU
  reference (`reference.rs`), and the intro and world shader
  ([`u2e.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/u2e/src/u2e.wgsl));
  the opening's tests against JPLOGO's last frame and the port's whole-demo frames
  ([`tests/opening.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/u2e/tests/opening.rs)).
- [`effects/logos/src/jelly_picture.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/src/jelly_picture.rs):
  JPLOGO's settled picture, drawn by JPLOGO's own pass under U2E's fade-in.
- [`effects/visu`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/visu):
  the VISU engine shared with U2A: the stream replay, the integer pipeline (`src/fixed`), the
  pose interpolation (`poses.rs`), the coplanar layers and the object shader
  ([`visu.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/visu/src/visu.wgsl)).
- The design:
  [`2026-11-02-remastered-u2e-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-u2e-design.md),
  with its rulings in §6 and the notes in
  [`rulings/2026-11-02-u2e.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-u2e.md).
