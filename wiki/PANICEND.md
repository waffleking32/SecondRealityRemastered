# PANICEND: the fake ending

PANICEND is the demo's fake ending. TECHNO's troll has just settled; then the picture squashes
into a band that brightens as it thins, like an old CRT switching off, the band becomes one bright
line, the line shrinks from both ends, a dot pulses twice and fades, and the screen stays dark
long enough to make the viewer think the demo is over. It starts at 3:48 in the remaster's run
and lasts 6.3 seconds; its own run is 452 ticks, 6.45 s, because the remaster counts the dark
wait for the next music cue as part of it (ruling PE2), and the whole run cuts it 7 ticks early
where MNTSCRL begins. The part draws no picture of its own: it works on the screen and palette
TECHNO leaves. How the original squeezes that screen with the CRTC and rewrites the palette with
fade tables is on the port's
[PANICEND page](https://github.com/waffleking32/SecondRealityRust/wiki/PANICEND).

What the remaster changes:

- Smooth collapses the whole screen TECHNO leaves, the painting and its stage, across the full
  width of any frame, as continuous curves of time instead of 13 stepped frames.
- The squeeze is filtered: the band shows the whole painting compressed, averaged over the rows
  under each pixel, instead of every so many rows picked out.
- The line shrinks continuously from the frame's edges, and the dot is a round spot with a
  continuous pulse.
- A soft glow surrounds the band, the line and the dot.
- The one-tick white flash becomes a short plateau that every frame rate shows.

![PANICEND at 16:9 at tick 4, classic on the left and smooth on the right: classic's band is the width of the painting, black beside it, with dark lines across; smooth's band runs the full width, the squeezed painting in its middle on grey, with a soft glow above and below](images/panicend-frame-pair.jpg)

Tick 4, early in the collapse, classic and smooth.

## The collapse

The original's collapse is 11 frames: the band's half-height `a` goes 32, 26, 21, 17, 14, 11, 9, 7,
5, 4, 3 rows (`a = a·5/6`), with the palette switched each frame to fade table `63 − a`, closer to
white, and the band picks every so many of the picture's rows. On a fast display each step holds for
whole frames, and at 4K the band is a stack of whole picture rows, with some rows dropped and others
doubled.

Smooth makes each of the original's shapes a continuous function of time (`timeline.rs`):

- **The band's half-height** `H(t)`, in picture rows, runs through the original's values, from the
  full output at tick 0 to one row at tick 13. Because `a = a·5/6` is geometric, it is
  interpolated linearly in `ln H`, so the squeeze slows as the original's does. Its centre moves
  from the picture's middle to the original line's row as it thins.
- **The fade** `f(t)` runs through the original's fade-table steps, 3 at tick 1, 20 at 2, then
  `63 − a` up to 60, the nearly white line. A 6-bit value `v` shows
  `(f·63 + v·(64 − f))/64`, without truncation; the stage around the painting whitens with it, so
  the line is near-white across the whole width.
- **The squeeze.** A point inside the band shows the source row
  `200 + (y − c)·R/H` of TECHNO's whole resting frame, where `R` is the frame's half-height: the
  painting, and the stage where the original shows black.

![The band's left end at 4K, real pixels: on the left blocks of the picture's rows with black lines between some of them; on the right the squeezed painting, smooth, and to its left the grey stage](images/panicend-band-pair.jpg)

Tick 4 at 3840x2160, a crop at real pixels. The left edge of the painting runs through both halves;
classic's band begins at the painting's edge, smooth's continues across the stage.

The squeeze reaches 200 to 1, so a pixel can cover many source rows. While the band is at least
half the frame's height, smooth samples the painting as TECHNO does, with the texture's mip level
raised by the squeeze. Below a quarter it takes a box average of the source rows under each pixel,
read from prefix sums: a running sum of each column's colours, so any run of rows costs two reads.
Between the two the results are mixed, `m = clamp((0.5 − H/R)/0.25, 0, 1)`. The troll is
[TECHNO](TECHNO)'s upscaled painting, and the sums are taken over the art's own texels, so the
squeezed band is the same picture TECHNO showed; the averaging is done in 6-bit display units
before the fade, which it commutes with. The band's top and bottom edges are anti-aliased over
one output pixel. Smooth's first frame is TECHNO's last: a test holds the two equal within the
golden-image tolerance, with the art and without it.

Tick 0's off-centre quarter-height squash in the original is left out: smooth's band starts from the
full frame, which continues TECHNO's last frame.

## The flash

At tick 1 the original sets palette entry 0 to white for one tick, so everything black flashes
white behind the band. A one-tick flash as a triangle in time never got above half brightness at
120 frames a second, or a third at 60. Smooth makes it a plateau: white over ticks 1 to 2, with
ramps of a quarter tick on either side (ruling PE-M3), so every frame rate shows at least one
full-white frame. The stage takes the flash as the original's black border does.

## The line and the dot

![PANICEND at 16:9 at tick 30, classic on the left and smooth on the right: classic's thin white line covers the middle of the frame; smooth's is longer, reaching further toward the edges, with a soft glow](images/panicend-line-pair.jpg)

Tick 30, the line shrinking, classic and smooth.

From tick 13 the band is one row, 234 pixels long in the original, and from tick 20 an eraser takes
3 pixels a tick from each end until they meet at tick 59.5. Smooth's line runs from the frame's
own edges and shrinks toward the centre continuously: each half is the fraction

```
ℓ(t) = clamp((136.5 − 3(t − 14)) / 120.5, 0, 1)
```

of the distance from the centre to that side's edge, 1 until the original's eraser first reaches
the line's end and 0 when the two erasers meet. Its ends are anti-aliased.

The dot is one pixel in the original, pulsing as palette entry 1 takes
`⌊cos((t − 61)/120·6π)·31 + 32⌋`. Smooth draws a round spot of radius 0.6 units at that pixel's
centre and takes the same pulse without the truncation.

![The dot at 4K, enlarged twice: on the left a small white rectangle, one original pixel; on the right a small round white spot in a soft halo](images/panicend-dot-pair.png)

Tick 61 at 3840x2160, a 215x180 crop enlarged twice.

## The glow

Smooth adds a glow outside each shape, in linear light, `colour·k·exp(−(d/σ)²)` for the distance
`d` in units to the band's rectangle or the dot's disc (`panicend.wgsl`):

- around the band and the line, the painting's mean colour under the fade, with
  `k = 0.5·f/60` and `σ = 3` units, so it grows as the band whitens; it fades out with the line's
  last tenth instead of switching off when the line is gone;
- around the dot, its grey, with `k = 0.8` and `σ = 1.5` units.

The original has no glow. This one is a liberty taken for the CRT feel (ruling PE5).

## Wide and tall screens

![PANICEND at 9:16 at tick 4, classic on the left and smooth on the right: both bands span the frame's width; smooth's has a glow](images/panicend-9x16-pair.jpg)

Tick 4 at 9:16, classic and smooth.

Both styles place the part exactly where TECHNO's troll was. Smooth's band, line and stage span the
full output width in every shape, and above and below the band is black: the black is the effect,
not a border (ruling PE4). Classic shows the original's frame there. From tick 4 its band and line
light columns 40-276, four more than the painting's 44-276, so where TECHNO's placement would crop
them, as at 9:16, classic fits those columns to the width instead (ruling PE-M2), a 1.7% jump in
scale at the cut from TECHNO.

## Classic

Classic replays the original's arithmetic from TECHNO's hand-over: the troll's indices in the right
half of a 640x400 surface, its palette as the DAC, the fade tables, the line copies that duplicate
pairs of rows, the CRTC's views, the eraser and the pulse, for the part's 121 ticks
(`replay.rs`). The replay's frames hash to the port's own frames of the whole demo's run, SHA-256
for SHA-256, at 12 ticks from 0 to 120, with the DAC values and all 60 pulse values. On the GPU,
classic shows the replay's frame of the whole tick nearest-neighbour, and a test checks every
cell's centre at 1600x1200 against the replay's colours at six ticks. The original's dot is one
cell, so in a tiny window classic's dot can fall between pixels (ruling PE-M1).

## In the code

- [`effects/panicend`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/panicend):
  the classic replay (`replay.rs`), smooth's curves (`timeline.rs`), the prefix sums and the glow's
  colour (`sums.rs`), and the full-screen shader
  ([`panicend.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/panicend/src/panicend.wgsl)).
- The design:
  [`2026-11-02-remastered-panicend-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-panicend-design.md),
  with the decisions in
  [`rulings/2026-11-02-panicend.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-panicend.md).
