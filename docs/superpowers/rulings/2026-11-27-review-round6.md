# Rulings made in review round 6 (2026-11-27)

The owner's notes on the round-5 Windows build. One section per task: the note, what was found,
what was changed, what was deliberately not changed, and what is left to the owner's eye.
Classic is byte-identical throughout. Measurements are on Dozen (RTX 3090) unless stated;
images are `--frames` exports (never dithered). "Before" is the build the owner reviewed
(`~/.cache/srr-scratch/round6/bin/remastered`).

## ENDLOGO 3D: texture and camera (R6-E1)

### The note

"Everything looks good except the nut logo needs a little more work. The problem is the nuts are
very smooth. I think some rough texture could help. Maybe bring back just a little bit of the
texture in the letters too. I think some subtle animation moving the camera would also be nice
here. That will make it really obvious this is a real-time render now."

This section covers the camera (task "camera"). The rough texture of the nuts and the letters
is a separate task.

### Found

- The camera was fixed at the pose fitted to the painting, and the renderer depended on it. The
  geometry (each pixel's surface, plus four samples on edge pixels) was marched once per output
  size, in 67 ms at 4K, and cached. Each frame only re-shaded it. A moving camera means the
  geometry has to be found every frame.
- A first version that marched every frame with the round-5 code took 25.8 ms a frame at
  3840×2160. The cost broke down like this:
  - The soft shadow, about 9 ms. It was one march through the whole scene, at steps of at
    least 0.004.
  - The letters, evaluated at every step near a lettered face.
  - Rays starting a hundredth of an apothem before a face seen at a grazing angle. Sphere
    tracing closes in on a plane by only `1 − cos` a step, so the CREW end face took twenty
    steps.
  - The edge pixels' four samples, marched inside the 8×8 edge workgroups. A few edge pixels
    held up the rest of their workgroup.
- The painting's framing rule crops 9:16 and 1:1 to the painted width (screen units 12 to 306).
  The fitted nuts already reach 11.9 and 307.9. A plain orbit pushes one nut out of the frame
  on one side of the fit.
- The streaks on the letters were placed for the fitted camera, as reflections of lamps at
  infinity. With the eye moving about 1 apothem over the part, those streaks would glide 0.8 to
  1.0 apothems and leave every letter.
- Measured on one second at 120 fps in the hold at 4K, after the geometry was moving: pixels
  next to a crease or a fillet flickered. The 3×3 edge test is all or nothing, and such a pixel
  switched between its centre's colour and its five samples' mean as the crease moved. This
  accounted for 498 of 534 large flickers in the bore and 255 of 266 at the contact.

### Changed (commit b07d503)

**The camera (`nuts.rs`, `Camera`, `Camera::at`, `pivot`, `path`).** It is a pure function of
the tick:

- It orbits the point between the two nuts' centres.
- Azimuth is −7°·`s(t)`, with `s(t) = sin(π (t − 358) / 900)`: −0.95 at tick 0, +0.76 at 607.
  It is fastest at the fit, and the eye moves 0.0018–0.0036 apothems a tick, so it never stops
  between the white and the black.
- Elevation is 1.2°·`sin(π (t − 358) / 1400)`.
- The push-in and a small aim follow both angles. Their factors (`PUSH_AZ`, `PUSH_EL`, `AIM_AZ`,
  `AIM_EL`) are solved so that the two nuts' outline keeps its left and right extremes to first
  order. As a result:
  - The FUTURE nut slides in behind the CREW nut while the camera moves 11 % nearer over the
    part.
  - Both sides of the outline recede a little either side of the fit.
- At tick 358 the camera is the fitted pose exactly.

**The light.** The key light's ±15° sweep is gone. The light now stays still in the world and
the camera moves, so the shading changes the way a real object's does. One motion is subtler
than two. At tick 358 the key is where the sweep had it, to within 0.06°.

**The lamps.** The lamps stand still in the world, 0.2 apothems off their streaks
(`LAMP_DISTANCE`). Each lobe is measured as the eye sees the lamp's mirror image in the floor
(`mirror_offset`), which is a mirror's exact reflection. Each lamp lights only its own face.
The streaks glide 0.050–0.095 apothems over the part and keep 58–100 % of their weight on their
letters; the W's stroke keeps the least, because the sideways move crosses it.

**The geometry, marched every frame (`nuts.wgsl`, `nuts_pass.rs`):**

- Each ray is marched only within the two nuts' prisms, found exactly. It starts on the prism,
  so on a flat face it hits at once. Steps are over-relaxed (ω 1.4) away from the bores and the
  contact.
- A letter far from the point is skipped by its cell box. The skip is exact where the result
  matters.
- The sector comes from dot products. `atan2` is used only in the bore.
- The normal comes from the hit nut alone.
- The soft shadow:
  - On the own nut, the shadow is sampled at five distances.
  - From a letter, it is followed out of the engraving in the face's plane, with steps to the
    letter's outline.
  - Against the other nut, it marches that nut's solid only within its widened prism.
- The edge pixels go through a list:
  1. `cs_edges` lists them.
  2. `cs_edge_rays` marches their samples, one invocation per sample.
  3. `cs_edge_shade` lights them, one invocation per pixel.
  4. `fs_shade` reads the colour.

  A sample on the centre's surface takes the centre's occlusion.
- Soft edges. A step in depth from 0.9 of the threshold, or a turn of the normal from 22°, eases
  the pixel from its centre's colour to the samples' mean. A silhouette, the other nut or
  another material counts in full only when one of the pixel's own samples meets it.

**Tests:**

- `the_camera_passes_through_the_fit`.
- `the_camera_moves_smoothly`: position and velocity continuity, the eye never stops, the
  camera is a pure function of the tick.
- `the_nuts_stay_in_frame`: 16:9, 9:16, 4:3, 1:1 and 21:9, every half tick.
- `the_nuts_slide_against_each_other`.
- `each_streak_stays_on_its_letter`, `each_lamp_lights_its_own_face` along the path,
  `a_lamps_lobe_is_its_streak`.
- `each_frame_has_its_own_geometry` replaces `the_geometry_pass_runs_once_per_size`: two ticks
  give different silhouettes (2,518 pixels at 320×180), and the same tick twice, or in a fresh
  pass, gives the same bytes.
- `the_edge_buffer_has_room` now runs at the path's ends and at the fit.
- `the_rendered_silhouette_fits_the_painting` is pinned to tick 358.
- `frame_time_at_4k` draws 120 frames, each at its own tick.

**Goldens.** `endlogo-3d-{96,300,576}-smooth-{320x180,180x320}` were re-blessed, and
`endlogo-3d-358-smooth-{320x180,180x320}` were added. No other golden changed.

### Numbers

**Frame time.** Measured with `frame_time_at_4k`, release build: wall time from submit to
completion, 120 frames 2.5 ticks apart through the hold, after 10 frames to warm up. The two
builds were measured in the same session; "before" is the round-5 code from f9433c9 with its
own test, where the shading reused the cached geometry.

| frame | before (geometry cached) | after (geometry every frame) |
|---|---|---|
| 3840×2160 mean | 7.88–8.04 ms | 7.62–7.82 ms |
| 3840×2160 median | 7.07–7.23 ms | 7.60–7.82 ms |
| 3840×2160 max | 15.5–16.2 ms | 8.2–8.5 ms |
| 2160×3840 mean | 4.72–4.77 ms | 5.86–5.87 ms |
| first frame at 4K | 88 ms (the geometry pass) | none apart |

**Tick 358 against the before build** (`tools/diff.py`):

- 3840×2160: 0.44 % of all pixels (1.36 % of the nuts' pixels) differ by more than 3/255.
- 2160×3840: 0.33 % (1.51 %).
- Most of the difference is in the CREW bore's countersink band. The before build drew small
  dark stair-steps along its upper edge; this build draws a smooth band
  (`worst_358_3840x2160.png`).
- At 640×480:
  - Rendered silhouette IoU 0.9796.
  - Faces within 13/255 of the painting, in its order.
  - Streaks within 0.020 apothems of the painted ones.
  - Sparks 14 and 9.

  These are the same tests and bounds as round 5, all passing.

**Flicker.** One second at 120 fps in the hold at 4K (`tools/flicker.py`). A "bounce" is a
change of 10/255 or more that the next significant change reverses. The reference is the same
second rendered at 7680×4320 and box-downscaled, so 4 to 20 samples a pixel.

| region (512 px) | bounces, first moving version | after | 8K reference |
|---|---|---|---|
| CREW silhouette and C | 317 on 210 px | 40 on 39 px | 0 |
| T's rims | 0 | 2 | 0 |
| CREW bore | 472 on 306 px | 69 on 42 px | 18 |
| contact | 275 on 162 px | 72 on 17 px | 2 |

### Deviations

- **The frame margin in 9:16 and 1:1.** The framing rule crops these shapes to the painted
  width. There, the fitted nuts already overhang it by 0.09 units on the left and 1.92 on the
  right. The test asks that no tick overhangs more than the fit does. It passes: the worst tick
  equals the fit. Other sides and shapes keep at least a fiftieth of the frame. The worst
  bottom margin at 16:9 is 16.9 of 240 units.
- **The parallax** is 2.1 % of the 16:9 width (8.9 screen units, FUTURE against CREW). The
  orbit is 7° per unit of the path, about 12° over the part. A wider orbit needs more push-in to
  keep the portrait frame.
- **The lamps** sit 0.2 apothems off their faces. This is an invisible studio light linked to
  one face, not a lamp in the room. A lamp farther out lets its streak leave the letter, and
  physically it would.
- **The thread's footprint filter** (flatten the profile where a pitch spans fewer than four
  pixels; round its corners by the footprint) was tried. It did not reduce the bore's flicker,
  and the rounding made it worse. The bore's flicker came from the edge test, fixed above, so
  the filter was dropped.
- **The 9:16 frame** costs 1.1 ms more than the cached version, but it stays under 6 ms.

### Left to the owner's eye

Evidence is in `~/.cache/srr-scratch/round6/camera/`:

- `strip_169.png` and `strip_916.png`: ticks 180, 270, 358, 450, 540.
- `sheet_358_1920x1080.png` and `sheet_358_1080x1920.png`: painting | before | after at
  tick 358.
- `crops_1to1.png`: a silhouette edge, the T's rims and the bore, 1:1 at 4K, ticks 250 and 470.
- `worst_358_3840x2160.png` and `worst_358_2160x3840.png`: the region that differs most from
  before at 358: before | after | difference × 10.

To see it: `remastered --part endlogo --experiment endlogo-3d`.

- **Whether the move is subtle enough, or too subtle.** The FUTURE nut slides about 9 screen
  units behind the CREW nut, and the camera closes in by 11 % over the 8.7 s.
- **The streaks.** They glide only a little and change shape as the view turns.
- **The light no longer sweeps.**
- **Residual shimmer.** There is some on a few crest lines in the bore and at the contact
  (about one pixel a frame flickers by 10/255 or more in each 512-pixel region).
