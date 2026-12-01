# LNS&ZOOM: a glass ball and a tilted floor

LNS&ZOOM is the bald demon face. It opens from a diagonal seam, a glass ball drops onto it and
bounces, magnifying and tinting what is under it, and falls out through the bottom; then the face
flashes white and spins and zooms, in close, far out until it tiles the screen, back in through a
single texel and out again while the picture fades to white. The demo credits it as `Lens (PSI)`
and `Rotazoomer (PSI)`. It starts at 4:23 in the remaster's run and is on screen for 46.6
seconds: its own 3,196 ticks, then its white last frame held for 73 ticks until
[PLZPART](PLZPART) draws. How the original's lens tables and rotozoomer walk work is on the
port's [LNS&ZOOM page](https://github.com/waffleking32/SecondRealityRust/wiki/LNS-ZOOM).

What the remaster changes:

- The face is [replacement art](Replacement-art), four times the original's resolution, in every
  phase: the wipe, under and through the ball, and as the rotozoomer's tile.
- The ball is a ray-traced glass sphere, with the original's tint arithmetic, a highlight and a
  rim of reflected light, and an anti-aliased edge.
- The ball's bounces and the rotozoomer's camera are the original's own simulations run without
  rounding, so both move without the recorded paths' one-pixel jitter.
- The rotozoomer samples the tile continuously, without the 2x2 blocks, and for most of its run
  its plane tilts back into a fogged floor that recedes to a horizon.
- The wipe, the lens fade, the flash and the fade to white are continuous.
- The picture keeps its black border, on black, in every shape; the rotozoomer fills the whole
  screen.

![LNS&ZOOM at 16:9 at tick 700, classic on the left and smooth on the right: the face with the glass ball over one eye and cheek; classic's ball is a flat blue disc with a stepped edge, and grey bars stretch from the picture's stones to the frame's sides; smooth's ball is a round glass sphere with a highlight, the face on plain black](images/lnszoom-frame-pair.jpg)

Tick 700, the ball bouncing on the face, classic and smooth.

## The face

At 4K the 320x200 painting is blocks of 9 by 10.8 output pixels, and a rotozoomer closing in on
it shows ever larger blocks. Smooth draws `lens.png` instead, the painting with its pixels made
square and then enlarged four times with a learned upscaler (the recipe is on
[Replacement art](Replacement-art)). It is filtered at the level of detail the view asks for, and
it keeps the original's black border: everything outside the painted area is pure black, so the
face sits on its own black background in every shape. The rotozoomer's 256x256 tile is cut from
the same art at the art's scale, 1024x1024, with the original's crop and row mapping, so the face
does not change from the upscaled picture to the original pixels at the flash. Without the art
file, smooth shows the original's pixels as [sharp pixels](Sharp-pixels).

The wipe that opens the face moves two edges along each row at the original's per-row speeds;
smooth evaluates the spans in continuous time and anti-aliases the edges over one output pixel,
so the seam opens smoothly with the original's jogs between its speed bands.

## The glass ball

![The ball at 4K, scaled down: on the left the original's lens, the face magnified in square pixels, a blue crescent on its right and a stepped rim; on the right a round glass sphere, the face refracted inside it, a white highlight at upper right and a thin light rim](images/lnszoom-ball-pair.jpg)

Tick 700 at 3840x2160, a 1240x1240 region scaled to 430.

The original's lens is four tables made offline: which picture pixel each lens pixel shows, and
which of three tinted copies of the palette it uses. They are fixed at 152x116 pixels of the
original's screen. At 4K the magnified face inside is stepped, the rim is a staircase, and the
tables cannot be evaluated between their pixels.

Smooth traces a real sphere instead (`lnszoom.wgsl`, `lens_at`). The ball has radius
`RADIUS = 60` units and rests on the picture, its centre 60 units in front of it. For a pixel at
distance `ρ` from the centre, the view ray enters the sphere at height `h = √(R² − ρ²)`, refracts
in, crosses, refracts out, and samples the face where it meets the picture plane. The refractive
index is fitted to the original: with `IOR = 1.235` the gain at the centre is 0.619, the value
of the formula the original's lens generator uses there (a 1.61x magnification); a test holds
it. Near the rim the image folds over, as a real ball's does; the original's table compresses it
smoothly instead, and this difference was accepted.

The colour keeps the original's arithmetic in 6-bit display units: the tint `t` is added to the
face sample `p` and the fade takes back part of the face,
`g = min(63, p + t) − p·(1 − φ)`, with the original's three tints blended in place of its tinted
palette copies: the first everywhere, the second towards the rim
(`smoothstep(0.65, 0.98, ρ/R)`, where the original's crescents lie) and the third in a lobe
around the original's highlight spot. Then smooth adds light the original does not have: a white
glint `0.8·max(0, N·H)^400` and a Fresnel rim of reflected blue-white light. The ball's edge is
anti-aliased over one output pixel. The fade `φ`, which lets the face show through the glass from
about half a second after the ball enters, runs continuously instead of in 32 steps.

The ball's path is the original's simulation: it starts above the screen, falls, bounces on the
floor and the side walls, and at frame 600 the floor opens. The original recorded it truncated
to whole pixels; smooth runs the same simulation unrounded and interpolates between frames, so
the bounces stay sharp and the flight has no jitter. A test holds the smooth centre within a
pixel of the recorded path at whole frames.

## The rotozoomer

![The closest zoom at 4K, real pixels: on the left large square blocks, each two by two of the original's samples; on the right the same part of the face as soft continuous shapes](images/lnszoom-zoom-pair.jpg)

Tick 1400 at 3840x2160, the closest zoom of the first descent, a crop at real pixels.

The original walks the tile in integers: 160x100 samples, each drawn as a 2x2 block, a second
copy of the tile turned a quarter for steep angles that lands one texel off, and a 16-bit add that
carries across the tile's edge as a one-texel seam. At the closest zoom, 0.41 texels a sample,
one texel of the tile covers about five of the original's pixels, some 44 output pixels at 4K.

Smooth maps every output pixel to the tile in closed form (`rotozoom.rs`, `smooth_uv`): the
camera's angle, zoom and centre come from the original's simulation, unrounded and interpolated
between frames, and a reference position `(px, py)` samples the tile at

```
U = Xp + ((py + 1)/2)·XA·(307/256)/1024 + ((px + 1)/2)·YA/1024
V = Yp + ((py + 1)/2)·YA·(307/256)/1024 − ((px + 1)/2)·XA/1024
```

with repeat addressing. This is the original's walk without its floors; a test holds it within
3 texels of the texel classic picks on each axis at two frames. The 2x2 blocks, the turned copy
and the seam are left out.

## The tilted floor

![The rotozoomer at 16:9 at tick 2448, classic on the left and smooth on the right: classic's tiled faces lie flat on the screen; smooth's tile is a floor that recedes to a dark horizon near the top, the near faces large, the far ones small and fading into black](images/lnszoom-floor-pair.jpg)

Tick 2448, the floor near its steepest (57 of its 58 degrees), classic and smooth.

For most of its run smooth's rotozoomer tilts its plane back into a floor (`tilt.rs`,
`rotozoom_tilt`). The plane turns about the frame's centre row, which keeps the flat scale; below
it the floor comes nearer, above it recedes. A screen point at offset `d` from that row's centre
lands on the plane at

```
w = D + d.y·tan φ,   z = D / max(w, D/64),   p = centre + z·(d.x, d.y / cos φ)
```

and `p` then goes through the flat mapping above, so the original's angle, zoom, centre path and
timing are untouched. The floor is fogged to black with depth, `exp(−0.35·max(z − 1, 0))`, and its
horizon is anti-aliased over one output pixel. The level of detail comes from the screen
derivatives of the texel position, so the far floor is read from coarser mip levels instead of
shimmering.

The angle `φ` is 0 until rotozoomer frame 264, rises to 50 degrees by frame 522, 8 more over
frames 1040 to 1299, and falls back to flat over frames 1557 to 1816. Each change takes one
order of the music, from its first tick to the next order's, eased by a smoothstep; a test checks
those frames against the song. So the flash, the zoom through zero and the fade to white are the
flat rotozoomer, frame for frame. The viewer's distance `D` puts the horizon at the steepest
angle 5% of the frame's height from its top in landscape and at 4:3, easing to 28% from 2:3
portrait on. The floor is a liberty: the original's rotozoomer is flat throughout, and classic
keeps it flat.

## Colours

The original's palette moves in whole 6-bit steps a tick: the lens fade in blocks, the flash
stepping down by 5 a tick over 14 ticks, the fade to white in 64 blocks of two ticks each. Smooth
applies the same functions to the filtered colour with continuous `k`, in display units, then
decodes: the flash `min(63, c + 5·max(0, 14 − k))`, the whitening `c·(63 − a)/63 + a` with
`a = clamp((k − 1871)/2, 0, 63)`. A test holds them within one 6-bit unit of classic at whole
ticks (the flash exactly). The output's 8-bit steps are covered by
[Smooth gradients](Smooth-gradients).

## Wide and tall screens

Both styles keep the original's 4:3 frame in the middle of every shape at the same size, through
all phases, so the face keeps its size across the hand-over to the rotozoomer. In the face phases
smooth shows the picture whole, with its black border, on the same black. Extending the painted
edge outward instead was tried and decided against: it smeared the stones at the picture's sides
into pipes, and the neck into two bars down a portrait frame. Smooth does not clip the ball to
the picture, which matters only in a tall frame, where the ball is visible above the face as it
falls in; its effect fades in over its first 16 ticks, so it appears there gradually rather than
popping in whole. The rotozoomer fills the whole output in both styles.

![LNS&ZOOM at 9:16 at tick 2448, classic on the left and smooth on the right: classic's flat tile fills the tall frame; smooth's floor has its horizon about a quarter of the way down, a long floor of faces below it and black above](images/lnszoom-9x16-pair.jpg)

Tick 2448 at 9:16, classic and smooth.

At 9:16 smooth's horizon sits 28% of the way down the frame, so a tall screen shows a long floor.
See [Any screen shape](Any-screen-shape).

## Classic

Classic is the port's frame at each whole tick, held for the tick: the wipe's spans, the lens
tables drawn over a clean copy of the picture at the recorded path's whole pixels, and the
rotozoomer's integer walk with its 2x2 blocks, turned copy and seam, through the original's
integer palette. Its 320x200 index frames hash to the port's dumps, SHA-256 for SHA-256, at 16
ticks from 20 to 3,193, and its colours at six; on the GPU a test checks every cell's centre at
1600x1200 against the CPU frame at ticks 1000 and 2448. Outside the 4:3 frame classic extends
the painted edge: a cell outside shows the nearest cell of the painted area, so the stones on
the picture's edge stretch out as grey bars, and the lens stays inside the picture, as on the
original's screen. The rotozoomer continues the same integer walk over the whole output.

## In the code

- [`effects/lnszoom`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/lnszoom):
  the classic frames (`classic.rs`, `lens.rs`, `rotozoom.rs`), the sphere and its fitted index
  (`sphere.rs`), the tilted floor (`tilt.rs`), the tile cut from the art (`textures.rs`), the
  colour functions (`palette.rs`), and the full-screen shader
  ([`lnszoom.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/lnszoom/src/lnszoom.wgsl)).
- The design:
  [`2026-11-02-remastered-lnszoom-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-lnszoom-design.md),
  with its rulings in §6 and the notes in
  [`rulings/2026-11-02-lnszoom.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-lnszoom.md);
  the art's recipe in
  [`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md).
