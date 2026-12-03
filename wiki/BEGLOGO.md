# BEGLOGO: the title picture

BEGLOGO is the demo's title card: out of PAM's white, the *Second Reality* picture, the
lettering and the crouching creature, fades in over about two seconds and holds. It starts at
1:46 in the remaster's run and lasts 2.5 seconds, over PAM's music. The picture then stays up
for about ten seconds more: [GLENZ](GLENZ#the-opening) keeps it on screen while its music starts
and closes its wipe over it, drawing it with BEGLOGO's own code. The picture is 320 x 400
pixels, and the original does nothing but rewrite the palette from white to the picture's
colours; the port's
[BEGLOGO page](https://github.com/waffleking32/SecondRealityRust/wiki/BEGLOGO) explains the
fade and the 400-line screen.

What the remaster changes:

- The picture is shown as its own pixels, crisp at any size, with each block's edges
  anti-aliased over one screen pixel.
- The fade is continuous, without the palette's 6-bit steps.
- In a frame that is not 4:3 the picture's white background continues to the edges.

What it keeps: the picture itself, the timing to the tick, including nine white ticks before the
fade that the original's source does not explain, and its 4:3 composition.

![BEGLOGO at 16:9 halfway through the fade, classic on the left and smooth on the right: the pale blue title and creature on white, white at both sides](images/beglogo-fade-pair.jpg)

Tick 100, halfway through the fade, classic and smooth: at this size the two are the same
picture.

## The picture as sharp pixels

At 3840x2160 the 4:3 picture is 2880 pixels wide and 2160 tall, so one of its pixels covers 9
columns and 5.4 rows of the screen. A smooth filter would blur the hand-placed pixels; drawn
nearest-neighbour, the 5.4 rows round to blocks of 5 and 6 rows and the edges step unevenly.

Smooth draws the picture with the remaster's sharp-pixel sampler, `picture_pixels` in
`crates/srr-picture`: each output pixel shows the exact average of the nearest-neighbour picture
over its own area, taken with one bilinear texture read at a shifted position. Inside a block an
output pixel is exactly the block's colour; across an edge at most one output pixel per axis is
mixed, in proportion to its coverage. Since the view is a plain scale, the footprint of an output
pixel in picture pixels is known exactly, `(units per pixel across, rows per pixel down)`, so it
does not depend on the GPU's screen derivatives. In a small window, where the picture is shrunk,
the sampler hands over to a filtered, mip-mapped picture. [Sharp pixels](Sharp-pixels) explains
the rule and where else it is used.

![The creature's face at 1080p, enlarged four times: on the left blocks of blue and white, alternately two and three pixels high; on the right the same blocks at their true size, the output row they share mixed by coverage](images/beglogo-face-pair.png)

The creature's face at 1920x1080, where a row of the picture is 2.7 output rows, a 107x90 crop
enlarged four times by nearest neighbour to show the output pixels: classic's nearest neighbour
and smooth's sharp pixels.

An edge-directed picture enhancer was tried on the title and dropped in favour of the original
pixels ([Sharp pixels](Sharp-pixels#decided-against) tells why); the title is also not among the
pictures replaced by an upscale made offline ([Replacement art](Replacement-art)).

## The fade

The original fades in 129 palette steps, one a tick, every channel of every entry set to

```
pal = ((128 − c)·63 + p·c) / 128          // c = 0 (white) .. 128 (the picture)
```

with an integer division, so each colour climbs in steps of a whole 6-bit level. Smooth uses the
same formula in real numbers, `c = clamp(t − 42, 0, 128)` without truncation (`smooth_c` in
`effects/logos/src/fade.rs`); a test checks that on whole ticks its values floor to classic's.
The faded palette is applied to the picture's indices and decoded into a linear-light texture
again whenever `c` changes; the sampler then reads that. Every entry still arrives at the same
moment and moves in proportion to its distance from white, as in the original, so the picture
looks washed out until near the end of the fade. See [Smooth gradients](Smooth-gradients) for how
the remaster shows such slow ramps.

## Wide and tall screens

BEGLOGO fits the original 4:3 screen inside the output and centres it
([Any screen shape](Any-screen-shape)): 16:9 adds white at the sides, 9:16 white above and below.
Outside the picture both styles show the picture's background colour, index 1, pure white
(ruling BL3), rather than stretching its edge pixels. Every edge pixel of the picture is that
white except three faint mist pixels at its left edge, which an edge stretch would have drawn out
as streaks. The lettering's S, cut by the picture's own left edge, stays cut.

## Classic

Classic shows the original's 400 rows nearest-neighbour, under the original's integer palette
of the whole tick. The white before the fade is pure white, as the port's stand-alone run shows
it (ruling BL2). In the demo's run the original shows the first 32 of those ticks through PAM's
last palette, 62 of 63, so in classic the white steps from 251 to 255 where PAM hands over;
smooth's PAM ends at pure white and meets it. The palettes of five ticks, rendered over the
picture, hash to the port's frames by SHA-256, and on the GPU every cell of the classic frame at
1600x1200 equals the CPU model's colour within 1/255 at tick 100.

## In the code

- [`effects/logos`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/logos),
  shared with JPLOGO and ENDLOGO: the fades (`fade.rs`), the transforms and the decode
  (`pass.rs`) and the picture mode of
  [`logos.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/src/logos.wgsl).
- The sampler: `picture_pixels` in
  [`crates/srr-picture/src/picture.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/src/picture.wgsl).
- The design:
  [`2026-11-02-remastered-logos-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-logos-design.md)
  and, for the pixels,
  [`2026-11-13-sharp-pixels-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-13-sharp-pixels-design.md),
  with the decisions in
  [`rulings/2026-11-02-logos.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-logos.md)
  and
  [`rulings/2026-11-13-sharp-pixels.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-13-sharp-pixels.md).
