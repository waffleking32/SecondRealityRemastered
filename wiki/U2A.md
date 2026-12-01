# U2A: the first ships

U2A keeps ALKU's night landscape on screen, still, for about 15 seconds; then, on a music cue, a
huge flat-shaded craft slides in overhead and recedes, and three Gouraud-shaded ships burst past
the camera, bank and shrink into the distance. It starts at 1:19 in the remaster's run and lasts
22.1 seconds. It is the first of the two parts built on Psi's VISU vector engine; the other is
[U2E](U2E), and the remaster shares one engine crate between them. How the original stores its
animation as deltas, sorts polygons without a depth buffer and paces itself with a four-page ring
is on the port's [U2A page](https://github.com/waffleking32/SecondRealityRust/wiki/U2A).

What the remaster changes:

- The ships keep their models, their animation and the original's light, but smooth draws them
  with a depth buffer, 4x multisampling and the light evaluated per pixel in floating point.
- The animation plays one state a tick on a straight line through the original's display,
  instead of the ring's uneven 1-7-tick pages; between states the poses are interpolated.
- The landscape is ALKU's, sampled where ALKU ends, so the hand-over is seamless.
- The ships are not clipped to the original's 150-row window, and those that start partly in a
  taller view fly in from behind the camera instead of appearing.
- At the end, smooth fades the last tiny ships into the landscape instead of cutting them.

![U2A at 16:9, classic on the left and smooth on the right: two blue ships with red markings bank over the starry sky and the mountains](images/u2a-frame-pair.jpg)

Tick 1320, the ships close to the camera, classic and smooth.

## Time: one state a tick

The original's animation is a stream of 521 frames. Its page ring shows only 117 of the states,
each for 1 to 7 ticks, mostly 4 or 5 (about 15 frames a second), after a start-up that skips 8,
8 and 4 states. The remaster plays the stream at one state a tick on the line

```
s(t) = t − 1048        // STATE_ZERO in effects/u2a/src/timeline.rs
```

which passes through the middle of each page the original holds: over ticks 1069-1550 it is
within −2 to +4 states of the state on screen, −0.25 on average. Both styles use it (ruling
UA2). Between whole states the poses are interpolated entry by entry, matrix and position, and
never across a state where an object is switched on or off. Classic takes its decisions, the
painter's order and the shades, at the whole state `⌊s⌋`, but places the geometry at `s`, so its
ships move smoothly too.

## The ships

At 4K a 320-pixel screen is magnified 12 times. Drawn as the original draws them, the ships show
three things that were invisible at 320x200: stair-stepped edges, Gouraud shading as visible
bands of palette entries, and the painter's algorithm's mistakes, where a face drawn later by
list order covers one that is nearer.

![A ship's hull at 4K, real pixels, contrast stretched: on the left the blue hull shows stepped bands of shade; on the right the shade is a continuous gradient](images/u2a-hull-pair.jpg)

A ship's hull at 3840x2160, a crop at real pixels, its contrast stretched (codes 120-230 to 0-255)
in both halves alike, so the palette's steps show clearly.

Smooth uses the original's renderer as far as what is drawn and changes how it is drawn
(`effects/visu`):

- **Which faces.** The faces are those of the original integer pipeline's draw list at the
  whole state: the same objects and the same pre-sorted face lists, placed at the interpolated
  pose and culled by their facing in floating point.
- **Visibility.** A reversed-Z depth buffer (`512 / Z`) decides what is in front, instead of the
  painter's order. Faces that lie in one plane and overlap would flicker under a depth test, so
  each gets a tiny depth nudge in the order the original's lists would paint them
  (`visu::coplanar`); no face of U2A's or U2E's scenes needs one, so only the per-object nudge
  is in use.
- **Edges.** 4x multisampling (`srr_gpu::target::SAMPLES`).
- **Light.** The original's light, one fixed direction `(12118, 10603, 3030)` in 1.14 fixed
  point, computed in floating point. For a Gouraud face the normal is interpolated and the light
  evaluated at every pixel:

  ```wgsl
  b = clamp(128 + dot(n, LIGHT) / 2^21, 0, 255)
  s = clamp(b / 2^k, 1, 30)          // k = 5, 4 or 3 by the face's shade bits
  colour = mix(pal[base + floor(s)], pal[base + floor(s) + 1], fract(s))
  ```

  The shade is the original's palette ramp, read between neighbouring entries, so the colours
  are the original's and only the steps between them are gone.

![A ship's engine at 4K, real pixels: on the left a dark slot with a small blue cylinder shows through a blue face; on the right the blue face covers it and its shade is smooth](images/u2a-engine-pair.jpg)

The engine of the near ship at 3840x2160. Classic paints faces in the original's order; smooth's
depth buffer decides by distance, so here a face the painter's order shows is hidden.

The large craft, called *Sippi* in the scene file, needed one extra rule. Its underside is a
shallow V of two large faces with 65 lighter panels painted after them. The panels are tilted by
about a degree and sit up to about 570 units inside or outside the hull. The painter's order
shows every one; a plain depth test hid about half. Smooth finds such *decals* (faces within
about 3.6 degrees of an earlier face's direction, within 1024 units of its plane and inside its
outline) and gives each the depth of the surface under it, 8 units out (`LIFT` in
`effects/u2a/src/decals.rs`), keeping its shape where the original draws it (ruling UA-M3).
A decal can therefore cover only geometry within 8 units in front of the hull.

![The Sippi overhead at 16:9, classic on the left and smooth on the right: a grey underside with lighter panels fills the top of the sky; every panel shows in both](images/u2a-sippi-pair.jpg)

Tick 1150: the Sippi's underside, every panel present in both styles.

The vertical stretch of the original's projection is kept: its focal lengths are 360 across and
316 down, and since a row is 1.2 units tall the picture is about 5% taller than a square
projection would make it. The remaster keeps it in both styles, so the ships match the
original's frame.

## The landscape

U2A's background picture is ALKU's panorama cut at column 320, exactly where ALKU's pan ends.
So U2A draws no picture of its own: it samples ALKU's landscape at a pan of 320, through the same
shader functions, in both styles. In smooth that is the upscaled band, the stars as twinkling
points, more sky above and the ice continued toward the viewer below; the
[ALKU page](ALKU) explains all of it. The stars' clock runs on from ALKU's, so the twinkle does
not jump. A test compares ALKU's last frame with U2A's first in both styles and three shapes.

## The end

The original cuts the ships at the stream's end, when they are tiny specks at the vanishing
point. At 4K that cut would make a cluster about 60 pixels across vanish in one frame. From tick
1535 to the end at 1551, smooth draws the landscape again over the whole frame with a constant
blend `f = (t − 1535) / 16` (`FADE_OUT` in `effects/u2a/src/timeline.rs`), so every ship pixel
fades into the landscape behind it while the landscape itself is unchanged (ruling UA6). Classic
cuts, as the original does.

## Wide and tall screens

![U2A at 9:16, classic on the left and smooth on the right: the Sippi's grey underside fills the top of the frame; below the band classic is black and smooth shows the ice continuing toward the viewer](images/u2a-9x16-pair.jpg)

Tick 1080 at 9:16, classic and smooth: the Sippi above the band.

U2A frames the band as ALKU does ([Any screen shape](Any-screen-shape)), and keeps the original's
projection, so a wider or taller frame simply sees more of the scene. The original clips the
ships to its window, rows 25-174; the remaster does not (ruling UA3), so in 9:16 and 4:3 the
Sippi is seen above the band, and at 16:9 nothing changes. Two objects are switched on while
they are already partly inside a taller view: the Sippi at state 17 and one ship at state 260.
Before those states their poses are extrapolated back along the line through their first two
states, to where they are wholly behind the camera (states 2 and 253), so they fly in instead of
appearing at the top of a 9:16 frame (ruling UA4). Classic keeps the original's black above and
below the band, and the ships fly over it.

## Classic

Classic draws the original's frame: the landscape's palette indices nearest-neighbour, then the
ships in the painter's order with the original's integer flat and Gouraud colour indices, one
sample, no depth. A CPU reference built from the port's VISU code reproduces the port's frames
exactly, SHA-256 for SHA-256, at twelve states of the stream. On the GPU, classic is compared with
that reference on the original grid: the landscape is exact, and the differing pixels lie on object
edges, where the original truncates vertices to whole pixels, and in Gouraud faces, where its block
filler quantises the colours. They are at most 1.5% of the frame (with the Sippi overhead), and each
state is held to its measured share plus half a point, and to 2%. Two more tests catch a one-pixel
shift of the projection and a bias in the Gouraud indices. The one thing classic changes is the
cadence: it plays one state a tick, as smooth does, rather than the ring's held pages.

## In the code

- [`effects/u2a`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/u2a):
  the timeline (`timeline.rs`), the lead-ins (`poses.rs`), the decals (`decals.rs`) and the
  landscape pass (`u2a.wgsl`, `pass.rs`).
- [`effects/visu`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/visu):
  the VISU engine shared with U2E: the fixed-point pipeline that decides the faces
  (`src/fixed`), the mesh, the coplanar layers and the object shader
  ([`visu.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/visu/src/visu.wgsl)).
- [`effects/landscape`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/landscape):
  ALKU's landscape.
- The design:
  [`2026-11-02-remastered-u2a-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-u2a-design.md),
  with U2E's for the object renderer,
  [`2026-11-02-remastered-u2e-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-u2e-design.md),
  and the decisions in
  [`rulings/2026-11-02-u2a.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-u2a.md).
