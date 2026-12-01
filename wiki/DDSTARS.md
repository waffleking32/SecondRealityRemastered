# DDSTARS: the hidden starfield, as comets

DDSTARS is the demo's hidden part: blue-white stars rushing at the viewer, drawn into a ring of
64 buffers that are never cleared, so the sky fills from sparse points to a dense haze, while
twice a text box rises from a slot in the lower middle ("A hidden part? No, just an experiment
we left out..."). It is not in the remaster's run: it plays alone, from the menu or with
`--start ddstars`, on the first music module from order 70, and lasts 73.8 seconds. The
original draws one-pixel stars into bit planes on a 16-colour, 400-line screen; the port's
[DDSTARS page](https://github.com/waffleking32/SecondRealityRust/wiki/DDSTARS) explains how.

What the remaster changes:

- The part has an end: tick 5,170, where the music loops back.
- Smooth draws every star as an anti-aliased disc with a faint comet tail, at continuous depth,
  tuned to keep the original's overall brightness.
- The star square is repeated so that wide and tall frames are as full of stars as the
  centre.
- The text scrolls out of its slot continuously, on a dimmed panel instead of black scanlines.
- Classic is the original's frame, cell for cell, at 4:3.

![DDSTARS at 16:9 at tick 1600, classic on the left and smooth on the right: the first text block, blue serif lines, over a field of stars; classic's text and stars on alternate scanlines, smooth's text solid on a darker panel](images/ddstars-frame-pair.jpg)

Tick 1600, classic and smooth, scaled down.

## One star model, two renderings

The original keeps a 1,024-entry star table, a random number generator, a gate that lets stars
in gradually, and the ring of 64 never-cleared buffers; a frame is whatever that state has
accumulated. The remaster reduces it to a closed form (`stars.rs`): a star's depth after any
pass is a formula of its slot and the pass, and only the random `(x, y)` of each of a star's
lives needs a replay, run once when the part is built: 36,784 lives for passes −100 to 5,169.
A test checks that the closed form writes exactly the original's star events for every pass.

Since no buffer is ever cleared, a frame is then the union of whole passes of the star field:
the current pass and the ones 64, 128, ... ticks earlier, on the top half, plus the delayed
copies the ring holds for the mirrored bottom half and for the second buffer each pass writes
from tick 1,200 on (`frame.rs`). By the last tick these four families hold 280 passes. The
haze of the late part is not a static fog: it is the field's own earlier copies, all moving.
Both styles draw that union; they differ in how a star looks.

## Stars as comets

In the original a star is one pixel on every second scanline, in one of three colours by depth,
and moves in whole steps once a tick. Drawn the same way at 4K, a star is a block 9 pixels
wide and 5.4 tall between black lines, and the late frames become rows of short bars.

Smooth draws each star at continuous time: a member made at pass `s` is drawn at depth
`z − 2f`, with `f` the fraction of the tick, so it moves on toward where the next pass puts it.
Each star is

- an anti-aliased disc of radius `0.37 + 0.10·(1 − z/255)` units (`RADIUS_FAR`,
  `RADIUS_NEAR`), a little larger when near;
- with a dim tail back to where it was one pass earlier along its ray, of intensity
  `0.08·(1 − u)²` (`TAIL_GAIN`, `u` from 0 at the head to 1 at the tail), so a far star is a
  dot and a near one trails a faint streak;
- coloured by blending the three depth colours over ramps 16 depth steps wide at the band
  edges instead of switching at them;
- faded in over one pass where the original's gate admits it; the gate's jump at tick 1,499,
  where the field thins to almost nothing and refills, stays a hard cut, as in the original.

Stars combine with `Max` per channel, the smooth counterpart of the original's OR of bit planes:
it does not depend on drawing order, and a dense haze saturates at the brightest star colour
instead of blowing out.

![Stars at 4K, real pixels, at tick 1000: on the left one-cell stars as short horizontal blocks in three blues on black; on the right small round dots, the nearer ones with faint streaks](images/ddstars-stars-pair.png)

Tick 1000 at 3840x2160, a crop at real pixels.

The size of the dots is a decision with a measurement behind it. The first shape (radius
`0.45 + 0.35·(1 − z/255)` and a full-strength tail) made the late field read as noise: its mean
brightness was 1.8 to 4.2 times classic's. The rule now is that smooth's mean linear luminance
stays within 15% of classic's at ticks 1,000, 2,900 and 5,000, at 1280x720 and 720x1280; the
shape above measures 0.87 to 1.08, and a GPU test holds it there.

## Drawing 1.7 million stars

At the last tick the four families hold 280 passes, so a frame has 280 x 1,024 x 6 tiles, about
1.72 million star evaluations. A compute pass evaluates every one on the GPU and culls those
absent, gated, respawning or off screen; at 16:9 91,450 survive (160,815 in 9:16), and only
they are rasterized, one quad each, into the multisampled target. The design document records the
cost at 4K near the last tick: a median of 3.8 ms a frame at 16:9 and 5.5 ms at 9:16.

The survivors keep their place in star order in the buffer, culled ones as empty quads. An
earlier design appended them through an atomic counter; in a changing order, multisampled
renders of the same frame differed by 1/255 at a few pixels from frame to frame, and the effect
must be a pure function of time.

## The text

The text block rises out of a slot and later sinks into it. The original shows it on the odd
scanlines between the star lines, revealed a source row at a time.

Smooth moves the band's height `A` continuously, so the text scrolls out of the slot with
sub-pixel motion, its rows full height. Over the text window a 50% black panel dims the stars
in place of classic's interleaved black rows, its sides feathered over 16 units (`FEATHER`) so
that a frame wider than 4:3 shows no hard-edged box. The 2-bit text picture is drawn with
sharp-bilinear coverage, `α = smoothstep(0.5 − w, 0.5 + w, ink)` with `w` one output pixel in
source pixels, in the original's three text colours.

![Text at 4K, real pixels, at tick 1600: on the left a word in interleaved rows of blue cells among star cells; on the right the word here, in solid blue serif letters with soft edges over round stars](images/ddstars-text-pair.jpg)

Tick 1600 at 3840x2160, a crop at real pixels.

The palette fade at the start is continuous in smooth, `b(τ) = clamp(8(τ + 1), 0, 255)·min(τ, 1)`
without truncation; see [Smooth gradients](Smooth-gradients).

## Wide and tall screens

The original's projection only covers its 320 x 200 view, and even inside it the far stars
reach only a central box. Shown in a wider or taller frame, the new area would be a sparse rim
around a dense box: at tick 2,900, measured on the model, 4.7% of the cells in the rows a 9:16
frame adds are lit, against 38% in the centre. So the remaster repeats the star square with a
period of 1,024 in x and y (`grid.rs`), which gives 6 tiles in 4:3, 16:9 and 9:16, and the
added rows reach 37%.

- Smooth draws every tile everywhere, in 4:3 too, which also fills the original's thinner edges.
- Classic draws the original region exactly as the original does and adds tiles only outside
  it; late in the part, in 16:9, the original's own falloff at its side edges shows as a small
  step in density.

The text stays in the original 4:3 frame in every shape. See [Any screen shape](Any-screen-shape).

<img src="images/ddstars-9x16-pair.jpg" width="300" alt="DDSTARS at 9:16 at tick 1600, classic and smooth: stars over the whole tall frame, the text block across its middle">

Tick 1600 at 9:16, classic and smooth.

## Classic

Classic projects the same events with the original's integer tables onto the original's grid
of 320 columns and 400 scanlines, stars on even scanlines and text on odd ones, through the
original's truncating palette fade. It keeps the original's quirk at the band's first and last
two ticks, when the text routine blanks star scanline 298. At 4:3 the CPU frame hashes to the
port's at 15 ticks from 0 to 5,169, and on the GPU every cell at 1600x1200 equals the CPU frame
at ticks 1,486 and 2,697.

## In the code

- [`effects/ddstars`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/ddstars):
  the closed form and the lives (`stars.rs`), the four families (`frame.rs`), the grid and tiles
  (`grid.rs`), the text wipe (`text.rs`), the CPU mirror of the cull (`comets.rs`), the passes
  (`pass.rs`) and the shader
  ([`ddstars.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/ddstars/src/ddstars.wgsl)).
- The design:
  [`2026-11-02-remastered-ddstars-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-ddstars-design.md)
  §4 (rulings DS1 to DS6), with the notes in
  [`rulings/2026-11-02-ddstars.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-ddstars.md).
