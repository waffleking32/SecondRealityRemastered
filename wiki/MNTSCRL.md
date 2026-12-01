# MNTSCRL: lettering on a fitted surface

MNTSCRL, the mountain scroller, is the view up through a tree: dark oak leaves on the right, a
cloudy night sky behind them, and a band of pale lilac lettering that sweeps across the sky on a
wavy, receding surface and passes behind the leaves. It starts at 3:54 in the remaster's run and
is on screen for 29.0 seconds; its own run is 2,044 ticks, and the whole run cuts it 13 ticks
before its end, 52 ticks into its fade-out, where [LNS&ZOOM](LNS-ZOOM) begins on its song
position. The original draws the
lettering with three baked lists of screen pixels and one 8-bit add per pixel; how that works is
on the port's [MNTSCRL page](https://github.com/waffleking32/SecondRealityRust/wiki/MNTSCRL).

What the remaster changes:

- Smooth draws the lettering on a smooth surface fitted to the original's lists, at full
  resolution: it scrolls continuously, its edges are crisp at any size, and it continues past the
  edges of the original's frame.
- The tree and the sky are [replacement art](Replacement-art), four times the original's
  resolution, each layer faded in the shader as the palette fades its colours.
- The blue rims round the leaves no longer show while the sky is still black.
- The leaves always hide the letters.
- The fades are continuous and reach the palette's full ramp.
- Outside the 4:3 frame the picture continues as a blurred, darkened mirror image; in a tall frame
  the picture stands on the bottom of the screen and the night sky goes on above it.

![MNTSCRL at 16:9 at tick 700, classic on the left and smooth on the right: the lettering curves across the sky behind the tree; a yellow outline marks the 4:3 frame; in classic the lettering's near end stops at the frame's left edge, in smooth it runs on into the blurred margin](images/mntscrl-frame-pair.jpg)

Tick 700, ten seconds in, classic and smooth. The outline is the original's 4:3 frame.

## The lettering's surface

The original's lettering exists only as three lists of 320x200 screen offsets, one list per
frame in rotation, each holding the band a third of a texel further along. Run at 4K, every listed
pixel is a block of 9 by 10.8 output pixels, the band's wave is a staircase, the scroll moves in
whole-pixel steps, and the band ends where the lists end, at the edges of the 4:3 frame.

Smooth reads the lists the other way round. Each listed pixel says "this screen pixel shows texel
(column c, row r) of the strip's window, in list k", so together the lists are 15,592 samples of
a map from the strip's surface to the screen. Smooth fits a forward map `F(u, v) → (x, y)` to
them once, when the part is prepared (`surface.rs`):

- `u` runs along the strip's columns and `v` across its 31 rows; a pixel of list k covers
  `u ∈ [c + (2 − k)/3, c + (3 − k)/3)` and `v ∈ [r, r + 1)`, and is fitted at the centre of that
  cell;
- `F` is a uniform bicubic B-spline with a knot every 2 texels in u and in v, over
  `u ∈ [−60, 238]`, 152 x 19 control points per coordinate;
- it is solved by least squares with a second-difference penalty `LAMBDA = 0.1` on the control
  points. Where there is no data, behind the leaves and past the frame, the penalty makes the
  surface continue straight on.

The fit lands 86% of the listed pixels back in their own third of a texel and 98.5% within half
a column and a row of it; its RMS error is about 1.4 pixels, the spread of pixels inside one
texel, which covers up to 17 of them. A test holds those three numbers. A finer fit scores higher
but folds the unconstrained near end of the band into the bottom of the frame, so it does not
extend; this one was kept for the extension.

The part draws the surface as a mesh, `u` from −30 to 237 at a step of 0.5 (535 x 63 vertices),
into an output-sized target that stores `(u, v)` per pixel. Where the fitted surface folds over
itself, on a few wave crests at the far end, the depth test keeps the nearer part, the smaller u.
At u = −30 the surface is off the screen in every shape.

## The letters

![The lettering at 4K, real pixels: on the left the original's blocks, letter and sky alike stepped; on the right a smooth sky and a letter with a clean curved edge, its inside still shaded in square blocks](images/mntscrl-letters-pair.jpg)

Tick 700 at 3840x2160, a crop at real pixels.

A surface point shows strip column

```
s = u + (τ − 136)/3 − 2/3 − 104
```

at continuous tick τ: a third of a column a tick, 23.4 columns a second, gliding where the
original steps. At whole ticks and at a listed pixel's cell centre, `⌊s⌋` is exactly the column
the original shows there; a test checks it at three ticks.

The strip's values 0 to 7 are filtered with Catmull-Rom, mip-mapped where the far end shrinks
them, and the letter's edge is the level 0.5 of that filtered value, anti-aliased over one output
pixel: `α = clamp((f − 0.5)/w + 0.5, 0, 1)` with `w` the change of `f` across a pixel. So a
letter's outline is a smooth curve however close it comes.

The colour keeps the original's arithmetic. The original adds the letter's value to the sky's
palette index and lets the ramp of entries 128 to 159 turn "sky brightness plus letter brightness"
into lilac; smooth looks up the same ramp at `b + max(f, 1)`, between entries, where `b` is the
sky's index under the pixel. So the letters stay translucent, lit from behind, and the clouds'
texture shows through them. `b` is read as the original's own pixels, sharp
([Sharp pixels](Sharp-pixels)), so the shading inside a letter follows the sky's pixel blocks
behind it, as the picture shows; a smooth ramp there was the alternative. Under the leaves, where
the original has no sky index, `b` is the average of the sky around, solved once by diffusion,
for the leaf edges that partly cover a letter.

Three more changes:

- The leaves hide the letters everywhere. In the original 646 listed pixels lie on leaves, where
  the letter is added to a leaf colour; smooth does not reproduce them.
- At the far end, where a texel is about a pixel wide, the letters fade out over u 224 to 237
  instead of stopping at the window's last column.
- The original fills the band in list by list over its first three ticks; smooth shows the whole
  band from tick 136, under a ramp that is still black, so nothing pops.

## The tree and the sky

Shown at 4K, the 320x200 painting is blocks, and its oak leaves have stepped edges. Smooth draws
two layers made from it offline instead (see [Replacement art](Replacement-art) for the
recipes): `hillback-leaves`, the leaves cut out with an alpha channel and enlarged four times
with xBRZ, which keeps their edges sharp, over `hillback-sky`, the sky filled in under the
leaves and enlarged four times with a learned upscaler.

![The leaves and the sky at 4K, real pixels: on the left the original's pixels as blocks, leaves, a branch and a dark shadow in the sky all in steps; on the right leaves with smooth sharp outlines, the branch clean, the shadow soft](images/mntscrl-leaves-pair.jpg)

Tick 700 at 3840x2160, a crop at real pixels.

The original fades its picture with the palette: the leaves' entries rise first, the sky's later
at half speed, then everything falls to black on the music cue. Art has no palette, so the shader
fades each layer as its group of entries fades (`smooth::group_fade`): per channel, the colour's
6-bit value is capped at the group's level, less the fade-out's step, then decoded. The leaves are
premultiplied by their alpha, so a leaf's edge mixes its own faded colour with the faded sky in
proportion to its coverage, with no dark or bright rim.

## The blue rims

The painter blended the leaves' edges into the blue sky by hand: 975 pixels of blue leaf colours
joined to the sky. The original fades them with the leaves, so for the first two seconds, while
the sky is still black, every leaf has a dark blue rim.

![The leaves at tick 100 at 4K, before the sky: on the left the original's leaves with dark blue pixels along their edges on black; on the right the same leaves with clean green edges](images/mntscrl-fringe-pair.jpg)

Tick 100 at 3840x2160, a crop at real pixels.

Smooth finds those pixels (blue leaf pixels connected to the sky through other blue leaf pixels)
and fades them with the sky instead. In the art they are transparent in the leaves layer, so the
sky shows through them as it fades in. The 54 blue pixels inside the leaves keep the leaves'
fade.

## The palette

Smooth's palette is the original's with continuous steps (`smooth::palette`): the leaves at
`min(τ − 1, target)`, the sky and the lettering at `min((τ − 137)/2, target)`, and from tick 1,979
every channel `target − (τ − 1979)`, in 6-bit units between steps, then decoded (see
[Smooth gradients](Smooth-gradients)). The original's last fade-in upload falls one step short,
so one lettering colour keeps a blue of 62 instead of 63 until the fade-out; smooth reaches the
full ramp. Classic keeps the shortfall.

## Wide and tall screens

Outside the 4:3 frame both styles continue the picture as its mirror image, reflected about each
frame edge, that goes out of focus and darkens with the distance `d` from the frame: it is read
from the picture's mip levels at `log2(1 + d/8)` and darkened by `1 − 0.4·smoothstep(0, 96, d)`
(units of the 320x240 frame). At `d = 0` it equals the inside exactly, so the frame's edge leaves
no seam. In 16:9 the margins read as more foliage and more cloud, and smooth's lettering runs on
over the left margin; classic draws no letters there, since the lists stop at the frame.

![MNTSCRL at 9:16 at tick 700, classic on the left and smooth on the right: classic's 4:3 frame sits in the middle between blurred mirror images of the tree and the sky; smooth's frame stands on the bottom of the screen with a dark night sky above it](images/mntscrl-9x16-pair.jpg)

Tick 700 at 9:16, classic and smooth.

A centred 9:16 frame takes 42% of the height, between an upside-down second horizon above and an
upside-down forest below. Smooth instead moves the frame down by a share `a` of the extra height,
where `a` is a smoothstep of the height-to-width ratio from 1 (square, `a = 0`) to 4/3 (3:4,
`a = 1`): from 3:4 on the frame stands on the bottom of the screen at full width, and the band
leaves through the screen's bottom edge as it does at 4:3. Above the frame, the sky goes on: the
flat colour of the picture's top rows, darkened by up to 0.6 over 200 units, with the tree that
the frame's top edge cuts going out of focus and fading into it over the first 16 units. Letters
that leave the frame upward are over sky. Filling the height with the picture cropped at the
sides was the other choice and was decided against: 58% of the picture off screen, its pixels 2.4
times larger, and a pan the original does not have. Up to the square, and in every landscape
shape, smooth keeps the centred frame; classic keeps it in every shape. See
[Any screen shape](Any-screen-shape).

## Classic

Classic draws the original's picture from a closed form instead of replaying the blits: the
palette index at any pixel and tick follows from the three lists, the strip and the tick
(`classic.rs`), with the original's integer palette steps, the 62 shortfall included, on the
320x200 grid, nearest-neighbour. Its index frames hash to the port's dumps, SHA-256 for SHA-256,
at ten ticks from 136 to 2,043. On the GPU, a test
checks every cell's centre at 1600x1200 against the CPU's colour at ticks 500 and 1,881. Outside
the frame classic shows smooth's mirrored continuation in its own palette, without letters;
stretching the frame's edge pixels outward, as some other parts' classic does, made streaks over
about 40% of a 9:16 frame.

## In the code

- [`effects/mntscrl`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/mntscrl):
  the closed form (`classic.rs`), the fitted surface and its mesh (`surface.rs`), smooth's
  palette, fringe and sky level (`smooth.rs`), the art's two layers (`art.rs`), the view and its
  portrait anchor (`pass.rs`), and the shader
  ([`mntscrl.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/mntscrl/src/mntscrl.wgsl)).
- The design:
  [`2026-11-02-remastered-mntscrl-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-mntscrl-design.md),
  with the decisions in
  [`rulings/2026-11-02-mntscrl.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-mntscrl.md);
  the art's recipes in
  [`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md).
