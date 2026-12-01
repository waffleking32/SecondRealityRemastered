# TECHNO: rings, bars and the troll

TECHNO is the hard-edged centre of the demo's first half, in three scenes: a blue ring level
travelling out through concentric rings, then two ring systems sliding over each other in lilac
and pink; a white flash, four columns wiping away on the beat, and stripes of rotating bars that
pile up and pulse pink on the beat; and a painting of a troll that slides in from the right,
shudders as it lands, flashes and stays. It starts at 2:51 in the remaster's run and lasts 56.6
seconds. How the original draws its rings from two pictures, its bars into a 1-bit buffer with an
eight-page time machine, and its troll with the CRTC's start address is on the port's
[TECHNO page](https://github.com/waffleking32/SecondRealityRust/wiki/TECHNO).

What the remaster changes:

- The two ring pictures turn out to be exact formulas of the distance from their centre, so the
  rings are computed at every output pixel, past the original's screen, at continuous positions.
- In the second ring scene, smooth reads the 8-entry colour tables as ramps: a shaded wave instead
  of eight flat bands.
- The bars are exact parallelograms, anti-aliased, moving between ticks, with the original's
  layering schedule; the beat's pink pulse decays continuously.
- The troll is a learned 4x upscale of the painting, on a stage of its own blurred light where the
  original shows black.
- Every fade and flash is continuous, and smooth samples the rings, wipes and bars 4 times a pixel.
- In a portrait frame the four wipes are turned on their side, and the troll fills the width.

![TECHNO at 16:9 at rest on the troll, classic on the left and smooth on the right: classic's painting has black on both sides; smooth's sits on a dim blurred version of its own colours](images/techno-frame-pair.jpg)

Tick 3748, the troll at rest, classic and smooth.

## The rings

The original builds its rings from two pictures: a phase picture whose eight values the palette
rotates, so one colour level travels outward, and a 1-bit ring picture laid over it at another
centre, which picks one of two colour tables. At 4K a picture pixel is 9 x 10.8 screen pixels,
and the rings are staircases of blocks.

Both pictures are exact formulas of the distance `d` from their centre, true for all 64,000
pixels of each:

```
phase = ⌊d^1.4 / 16⌋ mod 8          // PIC.EGA
ring  = ⌊d / 12⌋ mod 2              // CIRCLE2.EGA
```

So smooth evaluates them at every sample in floating point, with continuous `d`, and the rings are
round at any size and continue past the original's 640x400 virtual screen to the edges of any
frame. The centres' sine paths, the overlay's wobble and the palette's shift are the original's
formulas taken at continuous time, and everything is sampled 4 times a pixel on a rotated grid.
Classic reads the same formulas from a lookup table built on the CPU in double precision, because
some values of `d^1.4 / 16` lie within 1.2·10⁻⁴ of a whole number and a GPU's `pow` would put them
in the wrong band.

![The second ring scene at 4K, real pixels: on the left staircases of flat lilac, pink, grey and black blocks; on the right smooth curved bands shaded from black through lilac to white](images/techno-rings-pair.jpg)

Tick 1000 at 3840x2160, a crop at real pixels.

The second scene's tables are eight samples of a triangle wave: the first rises from 0 to 60 over
two entries and falls back over six, the second is its mirror image. Drawn as eight flat bands, they
are wide flat stripes at 4K with steps of 10 to 30 6-bit levels between neighbours. Smooth puts each
entry's own colour in the middle of its band and draws a straight line from each entry to the next,
around the table (`ring_ramp` in `techno.wgsl`):

```
x = φ − k − ½      i = ⌊x⌋      colour = mix(PAL[i mod 8], PAL[(i + 1) mod 8], x − i)
```

Every table colour is still drawn where the middle of its band was, so the design, the colours
and the timing are classic's; between them the wave is drawn instead of its samples. The overlay's
ring edge, which picks the table, stays a hard edge. The first scene keeps its crisp bands: it is
one blue level on black, with nothing to blend between, and a ramp would only blur it. A harder
reading of the second scene's tables, a cut from 0 to 60 in the middle of the 30 band, was tried
and not used: it drops the 30 and makes a larger step than the original has anywhere.

The fade-in, the whitening and the three-frame flash to white are the original's arithmetic in
real numbers, continuous in time, and the overlay's wobble grows continuously where the original
steps it every 16 frames.

## The wipes

After the flash the screen is white, then light blue, and four columns are cleared to black from the
top, one on each beat, with a flash of their own. Smooth lets each column's cleared height run
continuously, `z = n(n + 1)/2` for a fractional iteration `n`, and the flash through the original's
values.

![TECHNO's first wipe at 9:16, classic on the left and smooth on the right: classic clears a narrow column at the left from the top; smooth clears a strip across the top of the frame from the right edge](images/techno-wipe-9x16-pair.png)

Tick 1320 at 9:16, classic and smooth.

In a portrait frame, four columns each a quarter of a narrow width look like stripes. Smooth lays
the wipe out on the frame lying on its side and shows it turned a quarter turn clockwise
(`StripLayout` in `srr-core`): four strips across the frame, each a quarter of its height, the
first at the top, each cleared from the right edge. A 9:16 frame shows 16:9's wipe on its side;
the timing, the flash and the colours are the same. U2E's opening uses the same layout.

## The bars

A stripe is 11 boxes about a centre, rotating and breathing in width; the original fills them
into four bit planes and the palette counts how many planes cover a pixel. Its eight pages keep
the last stripes written, so each frame shows the newest stripe over three older ones.

![Bar edges at 4K, real pixels: on the left the edges between lilac shades step in blocks; on the right they are straight anti-aliased lines](images/techno-bars-pair.png)

Tick 2750 at 3840x2160, a crop at real pixels.

Smooth draws a stripe as what it is, exact parallelograms. For a point `p`, write
`p − centre = a·h + b·v` along the stripe's two axes; the point is inside when

```
|a| ≤ 1   and   |b| ≤ 21   and   (b + 1) mod 4 < 2
```

and the colour is the palette's entry for the number of stripes covering it, sampled 4 times a
pixel. The original's page schedule is replayed exactly, so the right four stripes are layered
in every frame; between ticks each layer's angle, width and centre move linearly toward the next
stripe of the same sequence. The bars are drawn unclipped over the whole output, so a wide frame
shows them to its edges.

The beat's pulse tints the palette pink and fades back over 16 ticks in whole steps; smooth
decays it continuously from the beat and interpolates the colours. At the end the field slides off
to the right; classic keeps the jitter the CRTC adds (the start byte from this tick's position, the
pixel pan from the previous tick's), and smooth slides it smoothly, without the jitter.

## The troll

The troll is a 320x400 painting, 233 columns wide inside its own black border. At 4K one of its
pixels is 9 x 5.4 screen pixels.

![The troll's face at 4K, real pixels: on the left blocks of brown and orange with dithered shading; on the right a smooth painted face with clean outlines](images/techno-troll-pair.jpg)

The troll's face at 3840x2160, tick 3748, a crop at real pixels.

Smooth draws `assets/art/troll.png`, the painting upscaled 4 times offline by a learned upscaler,
Real-CUGAN, after a light de-dither; the border was first filled with each row's edge colour so
that the model does not darken the painting's edge. [Replacement art](Replacement-art) has the
recipe. The art is drawn with a de-ringed Catmull-Rom filter, and its edge with the painting's box
is a ramp one output pixel wide. The flash as the troll lands is the palette's: the original adds
a 6-bit offset to every palette entry, and smooth adds it to the art's own 6-bit display value,
`min(63·encode(c) + f, 63)`, so the art flashes exactly as the palette would. Without the art
file, smooth would draw the painting as its own pixels ([Sharp pixels](Sharp-pixels)).

Where the original shows black, the painting's border and the frame beyond it, smooth shows a
stage (`srr_picture::stage`): the painting's colours blurred by a Gaussian of 16 texels,
stretched about the painting's centre until they cover the frame, keeping 70% of their chroma and
20% of their display brightness. JPLOGO uses the same stage. While the troll slides in, the
stage's light is the square root of the share of the painting already inside the frame, so it is
black until the painting shows. The slide and the ripple's shake are interpolated between ticks,
and the fade continuous.

## Wide and tall screens

The rings and the bars are defined everywhere and simply fill any frame. The four wipes turn on
their side in portrait (above).

![TECHNO at 9:16 on the troll, classic on the left and smooth on the right: both fill the width with the painting; classic repeats the picture's top and bottom rows as vertical streaks above and below it, smooth shows its dim blurred stage](images/techno-troll-9x16-pair.jpg)

Tick 3748 at 9:16, classic and smooth.

The troll is fitted to its painted columns, not to its 320-pixel picture: at 16:9 and 4:3 it is
shown at the original's height, centred, and at 9:16 the painting spans the width exactly,
320/233, about 1.37 times its 4:3 size (ruling TC2). Above and below it smooth shows the stage;
classic extends the picture's top and bottom rows (ruling TC4). The bar field leaves, and the
painting enters, through the output's own right edge, on the original's ticks.

## Classic

Classic is the original's integer arithmetic on the 320x200 grid, one sample a pixel: the rings
from the lookup table with the original's sine table and 8-step palette, the wipes in whole rows,
the bars as the 11 integer-cornered boxes tested at each original pixel's centre, the pulse in 16
whole steps, the scroll with its jitter, and the troll's pixels nearest-neighbour with its black
border. The ring scenes are checked by hash: all 64,000 colour indices of the frames at ticks 600
and 1000 match the SHA-256 of the port's dumps, and a GPU test checks every cell's centre at
1600x1200 against the CPU's classic colours. The bars' layers were matched to the port's planes at
three ticks, differing only on box edges, where the original's line-drawing and XOR fill fall on
different pixels; the troll's pan and ripple reproduce the port's at all 103 ticks of them.

The port's frame 259 is a one-frame artefact of the original, the second ring scene drawn with
the first's window and its overlay at offset 0; both styles draw that frame by the closed form
instead (ruling TC1).

## In the code

- [`effects/techno`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/techno):
  the timeline (`timeline.rs`), the rings and their ramps (`rings.rs`), the wipes (`wipe.rs`), the
  bars, their motion and schedule (`bars.rs`), the troll, its pan and its stage (`troll.rs`), and
  the one full-screen shader
  ([`techno.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/techno/src/techno.wgsl)).
- [`crates/srr-picture`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-picture):
  the stage and the picture sampling.
- The design:
  [`2026-11-02-remastered-techno-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-techno-design.md),
  with the decisions in
  [`rulings/2026-11-02-techno.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-techno.md);
  the art's recipe in
  [`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md).
