# MINVBALL: spheres for sprites

MINVBALL is the mini vector balls: 512 small cyan balls over a grey floor, each with a dot of
shadow. A stream of balls pours from a looping curve and bounces, rings of balls are thrown up, a
fountain sprays from a ring that swells and shrinks, and finally the balls are scattered through
a box while gravity runs down to nothing and the floor spins faster, before the screen flashes
white and fades to black. It starts at 6:16 in the remaster's run and is on screen for 37.1
seconds: its own 2,580 ticks, with its last, black frame held 19 ticks until
[RAYSCRL](RAYSCRL) begins. How the original's particle system, camera and sprites work is on the
port's [MINVBALL page](https://github.com/waffleking32/SecondRealityRust/wiki/MINVBALL).

What the remaster changes:

- Smooth draws each ball as a lit, anti-aliased sphere whose size follows perspective, sorted
  back to front, instead of a 4x3-pixel sprite in one of two shades.
- Each ball casts a soft shadow on the floor whose size and darkness follow its height.
- The motion is the original's simulation, replayed exactly, and smooth interpolates between its
  frames, with new balls growing in at the emitter.
- The floor's grey ramp and the fades are continuous.
- Wide and tall screens show more floor and sky, and the balls that the original freezes and hides
  off its screen are drawn there.

![MINVBALL at 16:9 at tick 1432, the fountain, classic on the left and smooth on the right: classic's balls are small crosses of cyan pixels with faint dots beneath; smooth's are round shaded spheres with soft dark shadows on the floor](images/minvball-frame-pair.jpg)

Tick 1432, the fountain, classic and smooth, scaled down.

## The motion

The original is a particle system whose state builds up frame after frame: a never-seeded
Microsoft C `rand()`, 16-bit wrapping arithmetic, and a bug that freezes a ball while its
shadow is off the screen. None of that has a closed form. So the remaster runs the port's physics
and bookkeeping once, when the part is prepared, and stores every ball's position for all 2,450
frames of the main loop (`replay.rs`); any moment is then looked up, as the remaster's parts must
be functions of time.

Smooth interpolates each ball's position, and the camera's rotation, linearly between two stored
frames. Two cases are not interpolated:

- the ball that is relaunched at the next frame would otherwise slide across the screen from its
  old place to the emitter; instead it is drawn at the emitter from the start of that frame, its
  radius and shadow growing from zero over the frame, and its old self is gone;
- in the last act, once gravity is 0, five balls rise until their 16-bit height wraps; each then
  shows for one frame far below the floor, which only a tall frame can see. Smooth hides a ball
  while its height is past the wrap and never interpolates across such a jump. Classic keeps the
  five one-frame flashes.

## The balls

![Balls at 4K, real pixels: on the left crosses of cyan pixel blocks in two shades, overlapping in a flat jumble; on the right round spheres lit from the upper left with a highlight, nearer ones larger and brighter, overlapping in depth order](images/minvball-balls-pair.png)

Tick 1432 at 3840x2160, a crop at real pixels.

The original's ball is a sprite of 4x3 pixels, the same size near and far, in one of 16 depth
groups that pick its two shades; drawn in array order, a far ball's sprite or shadow can cover a
near one. At 4K a sprite is a cross of pixel blocks about 36 output pixels wide.

Smooth draws a sphere (`smooth.rs`, `minvball.wgsl`):

- it has a radius of `BALL_RADIUS = 250` world units, so at the scene's centre it is as wide as
  the 4-pixel sprite, and projects through the original's camera, so it is 0.6 to 2.8 times that
  size over the depths of the run;
- its colour is the original's two shades with the depth group made continuous,
  `g = 15 − clamp((w/1024 − 31)·0.75 + 8, 0, 15)`; the sphere's normal mixes the sprite's edge
  shade into its middle shade by `max(n·L, 0)` for a light at the upper left, and adds a highlight
  `18·max(n·H, 0)^32`, in 6-bit display units;
- its rim is anti-aliased over one output pixel, on top of 4x multisampling;
- the balls are sorted by depth every frame and drawn back to front.

Smooth's spheres rest on the floor: a ball at the bounce height touches it, which puts it about
2.5 of the original's rows higher than the sprite at the scene's centre, up to about 3 over the
run.

## The shadows

![Shadows at 4K, real pixels: on the left a floor of grey bands with small dark pixel pairs and a few cyan sprites; on the right a smooth floor with soft dark ellipses under the balls](images/minvball-shadows-pair.jpg)

Tick 1432 at 3840x2160, a crop at real pixels.

The original marks each ball's shadow with two pixels of one fixed grey on the floor. That grey
is lighter than the floor far away and darker near, so distant shadows are light dots.

Smooth draws a disc on the floor plane under every visible ball, as a perspective-correct quad,
so it is an ellipse on screen. Its radius is `R·(1 + h/4000)` and its strength
`0.6/(1 + h/2000)`, with `h` the height of the ball's bottom above the floor and a smoothstep
falloff over its outer half: a ball on the floor casts a small dark shadow, a high one a wide,
faint one. A shadow always darkens the floor. Where shadows overlap, as under the emitter and the
fountain, a pixel is darkened by the strongest one only (the blend keeps the largest alpha), not
by the product of all of them, which would turn those clusters black; a test checks that two
overlapping shadows darken exactly as much as the stronger alone.

## The floor and the fades

The original's floor is 100 rows of palette greys, a depth fog: row `100 + a` shows
`c²/64/4` with `c = 64 − 256/(a + 4)`, in whole 6-bit steps. Smooth evaluates the same curve at
each pixel's own row, `c²/256` with `a = row − 100.5`, so the floor is a continuous ramp from
black at the horizon.

Smooth draws everything in the original's 6-bit display values into its own texture first, then
one full-screen step applies the palette effect of the moment to each pixel and decodes to linear
light. So the fade-in from black, the flash (red and green rising by 3 a tick, blue by 4) and the
fade from white to black act on the shaded colours as the original's act on its palette entries,
in continuous time instead of whole steps. See [Smooth gradients](Smooth-gradients) for the
output.

## Wide and tall screens

Both styles keep the original's 4:3 frame in the middle of every shape: 16:9 gains floor and sky
at the sides, 9:16 sky above and floor below. The floor continues below the original's last row
(classic at its brightest grey, smooth along the same curve), and above the horizon is black.

![MINVBALL at 9:16 at tick 2200, the scatter, classic on the left and smooth on the right: the balls spread over the sky and the floor fills the lower half; smooth's balls vary in size with depth and have soft shadows](images/minvball-9x16-pair.jpg)

Tick 2200 at 9:16, classic and smooth.

In the last act the original neither draws nor moves a ball whose shadow is outside its 320x200
screen. The replay keeps the freeze, because it is part of the motion, but both styles draw those
balls where they fall inside a wider or taller output: at most 50 are frozen at once, of which at
most 44 fall inside a 16:9 output and 36 inside a 9:16 one. They hang still while the others
move, up to 44 still balls in the margins of a 16:9 frame. See
[Any screen shape](Any-screen-shape).

## Classic

Classic is a CPU raster of palette indices drawn through the original palette on the GPU: the
port's drawing replayed for one frame from the stored positions, in array order with its
erase-before-draw quirks, the original's 4x3 sprites and two-pixel shadows, at whole ticks. At
4:3 its 64,000-byte index frame hashes to the port's dumps, SHA-256 for SHA-256, at seven ticks
from 0 to 2,579, and on the GPU a test checks every cell's centre at 1600x1200 against the CPU
frame at tick 1432. In a wider or taller output it draws the same sequence on a larger grid of the
original's cells; inside the original frame that equals the 4:3 frame, except where sprites
entering at the top straddle its first row early on, and in the scatter, where the frozen balls
are drawn.

## In the code

- [`effects/minvball`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/minvball):
  the replay of the simulation (`replay.rs`, `msrand.rs`), classic's raster (`raster.rs`),
  smooth's interpolation, spheres and shadows (`smooth.rs`), the palette and fades
  (`palette.rs`), and the shader
  ([`minvball.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/minvball/src/minvball.wgsl)).
- The design:
  [`2026-11-02-remastered-minvball-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-minvball-design.md),
  with its rulings in §6 and the notes in
  [`rulings/2026-11-02-minvball.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-minvball.md).
