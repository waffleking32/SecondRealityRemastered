# ENDLOGO: the logo as two real nuts

ENDLOGO is the end picture: after [U2E](U2E)'s city the screen is white, the Future Crew logo,
the words FUTURE and CREW cut into two chunky hex nuts, fades in out of the white, holds, and
fades to black before the credits in [CRED](CRED). It starts at 8:59 in the remaster's run and
lasts 8.7 seconds, 608 ticks. The original draws its 320 x 400 painting once and only rewrites
the palette; the port's [ENDLOGO page](https://github.com/waffleking32/SecondRealityRust/wiki/ENDLOGO)
explains the fades and the wait on the music.

What the remaster changes:

- Smooth does not show the painting at all. It renders the two nuts as 3D geometry, ray-marched
  every frame, posed and lit to match the painting, with engraved letters, a threaded bore and
  a rough cast surface.
- The camera moves slowly through the part, so the scene reads as a real-time render; at the
  middle of the hold it passes through the painting's own view.
- The fades are continuous, and smooth's fade to black starts from the held picture.
- The fade-out is a fixed cue in the part's time, not a wait on the music.

![ENDLOGO at 16:9 at tick 358, classic on the left and smooth on the right: the painted CREW and FUTURE nuts on black; the same two nuts as a 3D render, with a threaded bore and engraved letters](images/endlogo-frame-pair.jpg)

Tick 358, the painting's pose, classic and smooth, scaled down.

## Why geometry, not the painting

At 3840x2160 the painting fills the screen's height, so one of its pixels covers 9 output pixels
across and 5.4 down. Shown as [sharp pixels](Sharp-pixels), as BEGLOGO's title is, it
would be a mosaic of hand-placed blocks; filtered, a soft painting. The logo is a picture of
machined metal, so the remaster builds the metal: smooth's ENDLOGO is a small 3D scene that
looks like the painting at its own size and holds detail at 4K. Classic keeps the painting.
ENDLOGO has no replacement art ([Replacement art](Replacement-art) lists the pictures that
do).

![The E on the CREW nut at 4K, real pixels, at tick 358: on the left the painting's pixels, a pale face with the E's floor in dark blocks and a mint highlight in steps; on the right a cast-steel face with a grain, the E cut into it with fine rounded rims, a dark violet floor with faint veins and a soft mint highlight along the top bar](images/endlogo-letter-pair.jpg)

The E on the CREW nut at 3840x2160, a crop at real pixels.

## The scene, fitted to the painting

The nuts were measured from the painting rather than modelled by eye (`nuts.rs`):

- Two identical chamfered hex nuts, in units of the apothem (centre to a flat face): height
  `HEIGHT` 0.718, a 30° chamfer at both ends meeting the end face at radius `TOP_RADIUS`
  0.953, fitted to the chamfer arcs painted on the E W face.
- A pinhole camera with the fitted focal length `FOCAL` 683.7 screen units, and each nut's
  position and three angles (`CREW_FIT`, `FUTURE_FIT`) fitted to the painting's silhouette,
  three corner edges and the bore's rim. Projected, the two silhouettes cover the painting's
  non-black pixels at an intersection-over-union of 0.981.
- The fit left the FUTURE nut floating 0.28 apothems behind the CREW nut. It is scaled about the
  camera by `FUTURE_SCALE` 0.8928, which leaves its projection unchanged and sets it on the CREW
  nut's rim, so the two touch and cast contact shadows.
- The bore is a 60° internal thread of pitch 0.12 (`PITCH`), root radius 0.58, under a 45°
  countersink from the fitted rim radius 0.601.
- The letters are cut 0.035 deep (`ENGRAVE_DEPTH`) on five faces, where the painting has them.
  Their outlines are hand-authored, each a union of convex pieces, plus "bridges": pieces inside
  the outline that straddle its joints (the U's stems on its bowl, the R's bars and leg, the W's
  crossing strokes), so the letter's distance bound stays close to the true depth and its floor
  shows no seams.
- The edges are rounded about as sharply as painted: every fillet is at most one of the
  painting's pixels wide on the CREW nut (`R_CORNER`, `R_CHAMFER`, `R_LETTER`, `R_BORE` in
  `nuts.wgsl`).

Tests hold the scene to the painting: the silhouette fit, the contact, the letter placement, the
chamfer and the fillets on the CPU, and on the GPU the rendered silhouette at tick 358 (IoU at
least 0.95), the faces' tones and the letters' highlights, face by face.

![The CREW nut's bore at 4K, real pixels, at tick 358: on the left a few bands of painted grey-blue in pixel steps; on the right the countersink's polished lip and the thread's crests as bright bands, above the grained top face](images/endlogo-bore-pair.jpg)

The CREW nut's bore at 3840x2160, a crop at real pixels: the painting's few bands, and the
thread they suggest.

## Light and surface

The lighting is fitted to the painting's faces rather than invented:

- a key light from the right, a little in front and below (`KEY`), fixed in the world, so the
  E W face is the brightest, as painted; a blue fill from the upper left and a studio
  reflection; soft shadows and five-tap ambient occlusion;
- the letters' floors are dark violet-grey metal with faint brushed lines along the strokes and
  a faint marbling. Their bright mint streaks come from eight small lamps (`LAMPS`), each placed
  where one face's floor reflects it at a glow the painting has: the E's top bar, the W's right
  stroke, the T bar's left end, the U's right stem, the R's leg, and fainter sheens. The lamps
  stand 0.2 apothems off their streaks (`LAMP_DISTANCE`); lamps at infinity would let the
  streaks glide off their letters as the camera moves;
- the bodies are rough cast steel, as the painting's speckle reads: a micro-relief fixed to
  each nut, four octaves of value noise with wavelengths from 0.0035 to 0.028 apothems
  (`GRAIN_WAVE`), a broad unevenness at 0.35, and faint turning rings 0.006 apart on the end faces
  and chamfers.

The noise is a 64³ texture made once on the CPU (`grain_texels`), one filtered read an octave.
It is band-limited: an octave fades out as a pixel's footprint grows from a quarter to half of
its wavelength,

```
keep = 1 − smoothstep(0.25, 0.5, footprint / wavelength)
```

and the slopes it no longer draws widen the highlight instead, so a face keeps its tone at
every size instead of shimmering. A test checks that the grain stays fixed to the nut as the
camera moves and that the tone does not change with the output size.

## Every frame, at any size

The camera moves, so nothing is cached: every frame is rendered from scratch in five passes.
A geometry pass marches one ray a pixel, only inside each nut's six-sided prism (found exactly),
and stores normal, occlusion, material and depth. A compute pass lists the pixels whose 3 x 3
neighbourhood shows a silhouette, a change of material, a depth step or a normal turn (about
1.7% of a 4K frame); those get four more rays on a rotated grid, and are eased from their
centre's colour to the five samples' mean by a soft edge weight, so edges are anti-aliased and
do not flicker as they move. The rest of the pixels are shaded once.

The design document records the cost: about 8 ms a frame at 3840x2160. Marching every frame
took 25.8 ms before the shortcuts: rays start at the prism's surface, steps are over-relaxed
(ω 1.4) away from the bores and the contact, letters far from the point are skipped by their
cell boxes, and the soft shadow tests the other nut only near it.

Detail narrower than a pixel twinkles under a moving camera, caught by a sample in one frame
and missed in the next. The thread's crests take an analytic normal rounded over 5 pixel
footprints (`THREAD_ROUND`), the countersink's thin lip fades its reflection where it is
narrower than a pixel (`lip_keep`), and the fillet into each letter takes the wall's shading.
Counting changes of 10/255 or more that the next change reverses over one second at 120 fps from
tick 330, these measures brought a 4K frame from 21,185 such bounces to 731. GPU tests bound
what is left around both bores, along the letters' outlines and over the whole frame.

## The camera

The camera is a pure function of the tick (`Camera::at`). It orbits the point between the
nuts' centres:

```
azimuth   = −7° · sin(π (t − 358) / 900)
elevation = 1.2° · sin(π (t − 358) / 1400)
```

and at tick 358 (`FIT_TICK`), the middle of the hold, it passes through the painting's pose.
Over the part the FUTURE nut slides in behind the CREW nut, and the camera closes in by 11%,
with its distance and aim solved so that the pair's outline keeps its left and right extremes,
so neither nut leaves a narrow frame. The light stays fixed in the world: an earlier sweep of
the key light was dropped when the camera started to move, since a still light on a moving
object shades as a real one does.

## The fades

Both styles keep the original's timeline: white for 47 ticks, the fade in over ticks 47 to 175,
the hold, and the fade to black ending at tick 606. Smooth runs the same formulas in real
numbers on the rendered colour's display value:

```
fade in:  white + (colour − white) · c/128      c = clamp(t − 47, 0, 128)
fade out: colour · c/64                         c = clamp(64 − (t − 542), 0, 64)
```

The original's fade-out starts at `c = 63`, so its first step already darkens the picture
(63 becomes 62); smooth starts at 64, the held picture. In the original the fade-out waits for
a cue in the music. The remaster plays ENDLOGO on U2E's music, continued, and starts the
fade-out at a fixed tick, 543; music tests tie that tick to the player's position. See
[Smooth gradients](Smooth-gradients) for how slow ramps are shown without bands.

## Wide and tall screens

Both styles frame the painted columns 12 to 305 (294 units of the 320-unit screen) inside the
output, centred (`END_PAINTED`). 16:9 shows the whole screen with black at the sides, the
painting's own background. In 9:16 the painted width fills the output, 1.088 times larger than
fitting the full 320 columns; only black columns leave the frame. The moving camera is solved to
stay inside that crop. See [Any screen shape](Any-screen-shape).

<img src="images/endlogo-9x16-pair.jpg" width="300" alt="ENDLOGO at 9:16 at tick 358, classic on the left and smooth on the right: the two nuts across the full width in the middle of a black frame">

Tick 358 at 9:16, classic and smooth.

## Classic

Classic draws the painting nearest-neighbour under the original's integer palette of each tick,
including the fade-out's first step at 63. Rendered over the picture, its palettes at ticks 48, 96,
175, 543, 576 and 605 hash to the port's frames, and a GPU test checks every cell's centre at
1600x1200 at tick 576 against the CPU model. The ten white ticks 37 to 46 before the fade in, which
the original's source does not explain, are kept in both styles.

## In the code

- [`effects/logos`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/logos),
  shared with BEGLOGO and JPLOGO: the scene, the camera and the lamps
  ([`nuts.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/src/nuts.rs)),
  the passes
  ([`nuts_pass.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/src/nuts_pass.rs)),
  the ray marcher and shading
  ([`nuts.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/src/nuts.wgsl)),
  the fades (`fade.rs`) and classic's picture (`pass.rs`, `logos.wgsl`).
- The tests:
  [`tests/nuts_3d.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/tests/nuts_3d.rs).
- The design:
  [`2026-11-02-remastered-logos-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-logos-design.md)
  §3.2, §4.4 and §4.4.1 (ruling EL-N1), with the notes in
  [`rulings/2026-11-02-logos.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-logos.md).
