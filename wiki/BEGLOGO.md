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

- The picture is a learned upscale made offline, four times the original's size, drawn filtered
  at any size ([Replacement art](Replacement-art)); its flat white is exactly the white beyond
  it.
- The fade is continuous, without the palette's 6-bit steps.
- In a frame that is not 4:3 the picture's white background continues to the edges.

What it keeps: the picture itself, the timing to the tick, including nine white ticks before the
fade that the original's source does not explain, and its 4:3 composition.

![BEGLOGO at 16:9 halfway through the fade, classic on the left and smooth on the right: the pale blue title and creature on white, white at both sides](images/beglogo-fade-pair.jpg)

Tick 100, halfway through the fade, classic and smooth, scaled down.

## The picture: a learned upscale

At 3840x2160 the 4:3 picture is 2880 pixels wide and 2160 tall, so one of its pixels covers 9
columns and 5.4 rows of the screen. Drawn nearest-neighbour, as classic does, the 5.4 rows round
to blocks of 5 and 6 rows and the edges step unevenly.

Smooth draws a learned upscale of the picture instead (`assets/art/beglogo.png`, 1280 x 1600,
since 2026-12-02): its pixels made square (5 wide by 3 tall, then reduced by area to 533 x 400),
enlarged four times by the Real-ESRGAN model `realesr-animevideov3`, and brought back to the
picture's shape, four times its size, with a Lanczos filter. The owner chose this look from six
on comparison sheets. The model draws the lettering's bevels, the creature's muscles and the
mist as clean shapes and smooth shading; it also invents a little detail of its own.

![The creature's mane under the lettering at 4K, real pixels: on the left classic's blocks of blue and white in rows of uneven height; on the right the same shapes drawn smoothly, the strands shaded and the letters' bevel clean](images/beglogo-face-pair.png)

The creature's mane under the lettering at 3840x2160, tick 171, a 430x360 crop at real pixels:
classic and smooth.

One step is added after the model. The picture's background is palette entry 1, pure white, and
smooth continues that white to the frame's edges; the model leaves about 8% of the flat white a
few levels grey, which would show as a faint mottle and a join at the picture's edge, and GLENZ
holds the picture for ten seconds. A small script (`scripts/art/flat_white.py`) sets every pixel
of the source's white more than 1.25 pixels from any other colour to exact white, feathered into
the model's over the next pixel; a test checks that the white on screen is exactly (255, 255, 255)
there and beyond the picture. The upscale keeps the picture's place to a tenth of an output pixel
and its mean brightness within about 1/255 ([Replacement art](Replacement-art)).

Without the file, smooth would draw the picture as [sharp pixels](Sharp-pixels), the original's
blocks with anti-aliased edges, as it did until 2026-12-02. An edge-directed enhancer tried
earlier was dropped ([Sharp pixels](Sharp-pixels#decided-against) tells why).

## The fade

The original fades in 129 palette steps, one a tick, every channel of every entry set to

```
pal = ((128 − c)·63 + p·c) / 128          // c = 0 (white) .. 128 (the picture)
```

with an integer division, so each colour climbs in steps of a whole 6-bit level. Smooth uses the
same formula in real numbers, `c = clamp(t − 42, 0, 128)` without truncation (`smooth_c` in
`effects/logos/src/fade.rs`); a test checks that on whole ticks its values floor to classic's.
The upscale has no palette, so the same fade is applied to its display values: each colour
`p` becomes `((128 − c)·63 + p·c)/128` in 6-bit units, exactly what the palette does to an entry
(`art_fade` in `fade.rs`). Every colour still arrives at the same moment and moves in proportion
to its distance from white, as in the original, so the picture looks washed out until near the
end of the fade. GLENZ's grey wipe goes on the art the same way ([GLENZ](GLENZ#the-opening)). See [Smooth gradients](Smooth-gradients) for how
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
- The art: [`assets/art/beglogo.png`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/beglogo.png),
  its recipe in
  [`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md),
  drawn by `picture_sample` in
  [`crates/srr-picture/src/picture.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/src/picture.wgsl).
- The design:
  [`2026-11-02-remastered-logos-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-logos-design.md)
  and, for the pixels,
  [`2026-11-13-sharp-pixels-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-13-sharp-pixels-design.md),
  with the decisions in
  [`rulings/2026-11-02-logos.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-logos.md)
  and
  [`rulings/2026-11-13-sharp-pixels.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-13-sharp-pixels.md).
