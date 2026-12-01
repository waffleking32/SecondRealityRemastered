# PLZPART: the plasma and the cube, evaluated per pixel

PLZPART is two effects in a row: a full-screen plasma in red, blue and violet that drops off the
bottom of the screen three times (it comes back in green, cyan and yellow, then in grey, and the
third drop ends it), and then a cube with rippling plasma textures on its faces, flying on a
spline path. It starts at 5:10 in the remaster's run and is on screen for 66.3 seconds: its own
4,643 ticks, with its last frame held 3 ticks until [MINVBALL](MINVBALL) begins. PLZPART was the
remaster's first part, and its design document is also the foundation of the whole program. How
the original
builds the plasma from sine tables and copper tricks is on the port's
[PLZPART page](https://github.com/waffleking32/SecondRealityRust/wiki/PLZPART).

What the remaster changes:

- The plasma's formula is evaluated at every output pixel, with its sine tables as continuous
  functions, so the plasma has no 4-pixel bytes and no lines at any size.
- Smooth blends the two interleaved plasmas the original alternates on a checkerboard.
- Smooth's palettes are real-valued, interpolated between entries, and fade without rounding.
- The cube's face textures are evaluated in texture space at full resolution, with the colour
  bands interpolated; the cube is drawn with 4x multisampling and a depth buffer.
- The plasma fills any screen shape; the cube's 4:3 frame is fitted inside it.

![PLZPART at 16:9 at tick 1500, the green and yellow plasma, classic on the left and smooth on the right: the same pattern; classic looks darker and finely striped, smooth is clean](images/plzpart-frame-pair.jpg)

Tick 1500, classic and smooth, scaled down. Classic's checkerboard (below) is averaged here in
display values, which makes it look darker and shifts its hues; on a screen its two plasmas are
seen as separate cells.

## The plasma's formula, per pixel

The original computes one palette index per byte, four pixels wide, and per line of its 320x400
screen, from four sine tables stored as integers. At 4K a byte is a block 48 output pixels wide,
and the integer tables add their own steps.

Smooth evaluates the same formula at the output pixel's own continuous coordinates, `r` the byte
column and `y` the line (`plasma.wgsl`):

```
b = lsini16(c2 + 320 − 4r + y)
d = lsini4 (c4 + 16r + y)
v = psini(c1 + 8r + b) + psini(c3 + 320 − 4r + d + 2y)   (mod 256)
```

The tables are sums of three sines each, evaluated in the shader with `θ = 2πa/4096`, for
example `psini(a) = 55 sin θ + 5 sin 6θ + 4 sin 21θ + 64`. Truncated toward zero they are the
original's `.INC` tables except in 3, 2 and 2 entries, which a test checks. The four phases of
each plasma walk a fixed step per tick and are evaluated in continuous time. This is the
original's mathematics, unchanged, evaluated where the original sampled it; the smoothness comes
from not sampling.

One thing the original does is not reproduced: its table reads are 16-bit addresses, so where an
`lsini16` address goes below zero it reads the tail of the next table. The analytic tables wrap
around their own period instead, in both styles.

## Two plasmas, blended

![The plasma at 4K, enlarged twice: on the left a sharp checkerboard of green and violet cells, one cell per original pixel; on the right an even green](images/plzpart-checker-pair.png)

Tick 1500 at 3840x2160, a 215x180 crop enlarged twice.

The original computes two plasmas with different phases, `k` and `l`, and interleaves them on a
checkerboard of its pixels, swapping the two every tick, a cycle of 35 Hz. Enlarged on a sharp
screen it is a visible checkerboard of two unrelated colours, and it flickers.

Smooth computes both plasmas at every pixel and averages their colours, 50/50, in linear light.
Classic keeps the checkerboard and its swap, as the original has it.

## Palettes and fades

The plasma looks up 256 palette entries. The original builds its palettes from an ease table,
`ptau`, of whole 6-bit values, and fades them in with an 8.8 fixed-point accumulator whose
leftover fraction carries from one fade to the next. Shown on a large screen, slow gradients
of 64 levels per channel break into bands; the grey palette was the worst, with 65 of its 127
ramp intervals flat.

Smooth builds the same palettes in real numbers (`palette.rs`):

- `ptau` is the formula the original's generator truncated, `cos(a·2π/128 + π)·31 + 32`
  (truncated, it gives every table entry; a test checks it), and the halving for the grey palette
  is real;
- each smooth entry is the real value less half a step, so it stays within half a 6-bit step of
  the classic entry (a test holds this) and is not brighter on average, and `ptau[0]` stays 0, so
  black stays black;
- the shader interpolates between neighbouring entries, wrapping from 255 to 0;
- the fades are continuous functions of time and end exactly on the real target, without the
  accumulator's leftover.

The grey ramps went from 65 flat intervals to 1. What happens to these values on the way to an
8-bit or 10-bit screen, the dither and the 10-bit window, is on
[Smooth gradients](Smooth-gradients); the grey plasma is where those were first needed.

## The drops

At each palette switch the plasma falls: its top edge moves down along the original's curve
`⌊⌊c²/4⌋·43/128⌋` from line 60 to past the bottom of the screen, the new parameters load while
nothing shows, and the new palette fades in from black. The remaster scales the fall to the
output's height: the edge starts at the top of the screen and leaves through the bottom where the
original's plasma left its view. Between ticks the edge moves continuously.

The old plasma keeps moving while it falls, and the new pattern appears only once it is hidden.
The port loads the new parameters at the switch, so its falling plasma cuts to the new pattern at
the first frame of the drop; the original's own binary loads them at the drop's 65th step, and
the remaster follows the original there.

The original's interleave also comes with a one-line vertical shimmer and a 4-pixel pan; both are
left out in both styles.

## The cube

![PLZPART at 16:9 at tick 2900, the cube, classic on the left and smooth on the right: the same cube in the same place, a red and yellow face on top and a dark green face below](images/plzpart-cube-pair.jpg)

Tick 2900, classic and smooth, scaled down.

The original's cube is a texture of plasma, `kuva`, with a ripple that shifts each row,
mapped onto six faces, each face shading one of three 64-entry colour bands by its angle to a
light. Its camera flies along a 4-point spline over 136 control points read from the original
`PLZPART.EXE`.

![A face of the cube at 4K, real pixels: on the left the texture as staircase blocks of colour along diagonal rows; on the right a smooth gradient from yellow to red](images/plzpart-texture-pair.jpg)

Tick 2900 at 3840x2160, a crop at real pixels.

Smooth evaluates the texture formula `sini(4y + sini(2x))/4 + 32`, with `sini` as a continuous
sine and the ripple `sini(8·row)/3` added to x, at the texture's lattice points, filters it
bilinearly between them, perspective-correct, and interpolates the face's colour band between
its entries (`cube.wgsl`). The shade is the original's per-face value, kept constant over each
face as the original does, applied to the band's display value and then decoded to linear light,
as the original scales the DAC's values. The spline is evaluated at a fractional control-point
position, so the camera moves continuously. The projection is the original's field of view,
`x·256/z` on its 320-pixel width, made symmetric with square pixels; the original's half-row
offset of the centre is ignored.

## Wide and tall screens

The plasma fills the whole output: it is a field, defined everywhere. The original shows it in
a band of 280 lines below a static 60-line band, which is left out. The remaster fits that 280-line
band inside the output in square units (a line is 0.6 of a pixel's width at 4:3), so 16:9
shows all 320 pixels and more plasma above and below; only outputs wider than about 1.9:1 show
more than the original's width. In portrait the 320 pixels span the width and the plasma goes on
above and below. Fitting the band's height instead would have cut about 10.7 pixels from each
side at 16:9.

![PLZPART at 9:16 at tick 1500, classic on the left and smooth on the right: the plasma fills the tall frame in both](images/plzpart-9x16-pair.jpg)

Tick 1500 at 9:16, classic and smooth.

The cube's 4:3 frame is fitted inside the output: a wide screen gains space at the sides, a tall
one above and below, and the cube keeps its size relative to the 4:3 frame: to the height in a
wide screen, to the width in a tall one. See
[Any screen shape](Any-screen-shape).

## Classic

Classic draws the original's pixels: one plasma value per byte and line, from the analytic tables
truncated to integers, the nearest palette entry, the `k` and `l` checkerboard swapping every
tick, and the original's integer palettes with the fade accumulator's leftover fraction; on the
cube, the nearest texel with the original's integer ripple, the nearest band entry and the shade
truncated as the original does. PLZPART was built before the later parts' rule of holding each
whole tick, and its classic moves continuously: the plasma's phases, the drop and the cube's
spline are interpolated between ticks, while each tick's palette step and checkerboard swap
stay whole.

There is no frame of the port to hash it against, because the analytic tables differ from the
original's in seven entries. Instead its pieces are checked against the port's: the copper
timeline replayed per tick, the fade accumulator, the palette tables, the cube's texels with the
ripple, the shades at whole frames, the spline at whole frames and the projection at 4:3; and
goldens hold the frames.

## In the code

- [`effects/plzpart`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/plzpart):
  the timeline and drops (`timeline.rs`), the palettes and fades (`palette.rs`), the analytic
  tables (`tables.rs`), the plasma's framing (`plasma.rs`) and shader
  ([`plasma.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/plzpart/src/plasma.wgsl)),
  the cube's model, shading and spline (`cube_model.rs`, `spline.rs`), and its pass and shader
  ([`cube.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/plzpart/src/cube.wgsl)).
- The design: §4 of the foundation spec,
  [`2026-11-01-remastered-plzpart-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md),
  with the decisions in
  [`rulings/2026-11-01-plzpart.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-01-plzpart.md)
  and the palette and drop fixes in
  [`rulings/2026-11-13-plasma-fixes.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-13-plasma-fixes.md).
