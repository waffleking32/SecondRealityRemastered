# PAM: the explosion

PAM is the last scene of the opening. U2A's bare landscape holds for 2.8 seconds; on a music cue
the screen flashes white, and the landscape returns with a planet-sized explosion at the horizon,
a bright core and a flat ring that spreads across the sky and swells into a cloud, until
everything washes out to white for [BEGLOGO](BEGLOGO). It starts at 1:41 in the remaster's run
and lasts 5.4 seconds. The explosion is a 40-frame animation rendered in 1993 and shown at 17.5
frames a second, and every flash is done in the palette; the port's
[PAM page](https://github.com/waffleking32/SecondRealityRust/wiki/PAM) explains the player.

What the remaster changes:

- Smooth separates the explosion from the landscape: it draws the landscape, upscaled and in
  PAM's colours, and adds each frame's difference from its background on top.
- Between the 40 frames, smooth draws in-betweens that grow the explosion instead of
  cross-fading it.
- The white washes are continuous and reach pure white.
- Taller frames show the sky and ice above and below, with the cloud over them.

The explosion's own pixels are not replaced by an upscale: they stay the original frames,
filtered.

![PAM at 16:9, classic on the left and smooth on the right: a wide band of bluish cloud with an orange core crosses the sky above the mountains](images/pam-frame-pair.jpg)

Tick 300, the ring spread across the sky, classic and smooth.

## The explosion over the landscape

The animation was rendered over U2A's landscape, re-graded darker: through PAM's palette, frame 0
is U2A's picture with every index passed through a measured map (`LUT` in
`effects/pam/src/grade.rs`), except for a 20-pixel spark at the centre. Simply magnifying the
frames would show the landscape as 12 x 14 pixel blocks and cut it off at the original's frame
edge, while the parts on either side of PAM show the upscaled landscape.

Smooth therefore splits the picture in two:

- **The background** is ALKU's landscape canvas in PAM's grade: the same pixels through the
  graded palette, drawn from its own upscale, `assets/art/hoi-pam.png`, made by the same recipe as
  the band ALKU and U2A use ([Replacement art](Replacement-art)). A colour mapping of the RGB art
  could not reproduce a re-grade done by palette index, so the graded band is its own file.
- **The explosion** is each frame's difference from the background page `B` (frame 0 without
  its spark), added in linear light. Frame and page are both filtered the same way, a de-ringed
  Catmull-Rom with mip levels, and the difference is weighted by the frame's mask, where its
  index differs from `B`'s:

  ```wgsl
  D = mask * (frame - B)               // both picture_sample'd at the same position and level
  colour = landscape + D
  ```

  Outside the explosion the mask is 0 and the landscape shows exactly; inside the band, where the
  landscape is the same picture, the sum is the filtered original frame.

Over the art, that sum would let the upscale's detail show through the densest cloud, which the
1993 frames were never drawn over. Where the cloud is dense, smooth swaps the art for the plain
filtered landscape the frames were drawn on, by a cover that is the mask times a smoothstep of
the frame's local difference from the page, measured at a coarse mip level (`pam_cover` in
`pam.wgsl`); where the cloud is thin, the art shows.

![The explosion's core at 4K, real pixels: on the left blocks of orange and blue; on the right the same picture filtered smooth, with a few sharp stars](images/pam-core-pair.jpg)

The core at 3840x2160, tick 262, a crop at real pixels. Smooth's frames are the original's,
filtered, not redrawn.

### The stars

The landscape's stars are drawn as points (see [ALKU](ALKU)), so they are taken out of the
background page and out of every frame before filtering; otherwise each scaled frame would carry
its own soft copy of each star off its place. Instead each frame records how much of each star it
leaves: the star's contrast against the sky that frame fills it with, over its contrast in `B`,
clamped to 0-8. Where the dust passes over a star it dims; where the explosion's light lifts it,
up to 7 times in the late frames, it brightens, as the original's star pixels do, but as a point
in its place.

## In-betweens

At 17.5 frames a second, each frame of the explosion is on screen for four ticks, which at 120 Hz
is about seven refreshes of the same picture, and the ring jumps outward between them. A plain
crossfade blurs the jump into a double image. The explosion mostly grows about the screen's
centre, so smooth scales each frame toward the next:

```
D(t, p) = (1 − a)·D_k(c + (p − c) / S_k^a) + a·D_{k+1}(c + (p − c) / S_k^(a − 1))
```

with `c = (160, 100)` the explosion's centre in frame pixels, `a` the position between frames k
and k+1, and `S_k` a per-pair scale across and down (`SCALES` in `effects/pam/src/warp.rs`).
The scales were fitted offline (`effects/pam/tools/fit_scales.py`): for each pair, the point on
a 0.01 grid that best predicts frame k+1 from frame k. They run from 1.96 x 1.72 for the first
pair, where the core grows fastest, through 1.00 for pairs 5 and 6, to about 1.1 a step while the
ring spreads. Fitted on each pair and judged on the 37 interior frames, the in-betweens'
error is 0.61 times a crossfade's and 0.46 times that of holding the frame
(`effects/pam/tools/midframe.py`); a test requires better than 0.7142 times the crossfade. After
the last frame, frame 39 keeps growing at the last pair's rate for the four ticks to full white,
so the cloud does not stop dead (ruling PM7).

## The washes

The original's washes are 64 palette copies, each colour moved toward white, chosen by a table
for each of the 45 steps: white at the cue, halving every four ticks to the true colours, then
rising again to white. Classic shows them as the original does, whole steps, and its white is
62 of 63 in every channel, 251 of 255. Smooth draws the same curve continuously, piecewise linear
through the table's values, `w = a_s(t) / 63`:

```
display = w + (1 − w) · d
```

It reaches pure white, so PAM's end meets BEGLOGO's white field without a step (ruling PM6). One
detail: palette copy 1 is identical to copy 0 under the original's integer arithmetic, so smooth
counts the table's 1s as 0 (`effective` in `effects/pam/src/wash.rs`). See
[Smooth gradients](Smooth-gradients) for how a slow wash is shown without 8-bit bands.

## Wide and tall screens

![PAM at 9:16, classic on the left and smooth on the right: classic shows the band with flat grey above and below; smooth shows a starry sky above and the ice below, all under the white wash](images/pam-9x16-pair.jpg)

Tick 335 at 9:16, the wash rising: classic and smooth.

PAM uses ALKU's and U2A's view of the band ([Any screen shape](Any-screen-shape)), so its
landscape hold is pixel for pixel U2A's last frame in every shape. The explosion is centred on
the output's centre in every shape. Its last frames reach rows 14 to 185 of the 200-row screen, so
at 9:16, which shows rows −137 to 337, the whole cloud is on screen, over smooth's sky and ice.
Classic shows outside the frame what the original screen has there, index 0 through the wash of
the moment: black in true colours, grey to white in the washes.

## Classic

Classic is the port's picture exactly: the 40 frames, each held four ticks, through the
original's integer palette copies, from whole ticks. A CPU reference reproduces the port's index
plane at every tick from the cue to the end and its RGB at 14 ticks, compared by SHA-256. On the
GPU, classic at 1600x1200, where each original pixel is exactly 5 x 6 output pixels, matches that
reference within 1/255 in every cell at five ticks, including the hold.

## In the code

- [`effects/pam`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/pam):
  the grade (`grade.rs`), the washes (`wash.rs`), the in-between scales (`warp.rs`, fitted by
  `tools/fit_scales.py` and checked by `tools/midframe.py`), the star visibility and the pass
  (`pass.rs`,
  [`pam.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/pam/src/pam.wgsl))
  and the CPU reference (`reference.rs`).
- The landscape is ALKU's,
  [`effects/landscape`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/landscape).
- The design:
  [`2026-11-02-remastered-pam-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-pam-design.md),
  with the decisions in
  [`rulings/2026-11-02-pam.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-pam.md).
