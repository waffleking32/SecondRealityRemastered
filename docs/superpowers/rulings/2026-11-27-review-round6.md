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

The camera (task "camera") comes first; the rough texture of the nuts and the letters (task
"texture") is under "Texture" below.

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

### Texture (task "texture", commit 9bb448a)

The note's other two points: "The problem is the nuts are very smooth. I think some rough
texture could help. Maybe bring back just a little bit of the texture in the letters too."

#### Found

The painting's bodies, enlarged (`picrev/src/endlogo.png`; `round6/texture/tools/grain.py`,
each pixel against its 3×3 mean, in clean boxes away from letters and edges):

| surface | mean luma | grain (rms) | lag-1 correlation (x, y) |
|---|---|---|---|
| CREW E W face, lit | 149 | 3.8 | +0.19, −0.18 |
| CREW C R face, fill only | 36 | 2.8 | −0.08, −0.03 |
| CREW end face | 33 | 1.5 | +0.03, −0.10 |
| CREW bore | 129 | 2.1 | −0.26, +0.07 |

- The grain is an isotropic speckle one picture pixel across: the painting's own resolution,
  0.0101 apothems on the CREW nut, about nine 4K pixels. The neighbours hardly correlate, in
  either direction.
- No direction anywhere: no brushing on the side faces, no turning on the end face or the
  chamfer. That is cast or sand-blasted metal.
- It is about as strong in contrast on the lit face as on the dark ones. It is weaker on the
  end face, and the bore is smoother, banded along its axis by its reflections.
- The letters' fill shows thin, lighter, crack-like veins and a soft mottling. Round 4's
  marbling had the veins, in mint, and much stronger (`round4/fix/ov.png`).

The round-6 render had none of it: inside a plain face at 4K, the rms of each pixel against its
5×5 mean was 0.00–0.02 levels.

#### Changed (`nuts.wgsl` `relief`, `shade`, `floor_tone`, `marble`; `nuts.rs` `grain_*`; `nuts_pass.rs` `grain_texture`)

- **A micro-relief fixed in each nut's own frame**, so it moves with the nut:
  - Four octaves of value noise, wavelengths 0.0035, 0.007, 0.014 and 0.028 apothems
    (`GRAIN_WAVE`). Each is turned against the last (`TURN3`), so no lattice shows.
  - Each tilts the shading normal (`GRAIN_SLOPE` 0.16–0.03 times the noise's gradient) and
    shades the albedo a little (`GRAIN_TONE`, at most ±5 % an octave).
  - The finest is a third of a picture pixel, so the 4K frame shows the grain the painting
    could only hint at; the 0.014 octave is the painting's speckle.
- **A broad unevenness** (`UNEVEN_*`, 0.35 apothems): the big faces tilt by a degree or two,
  their tone varies ±4 % and their roughness ±15 %, so no face is flat in tone.
- **Turning marks** on the end faces and chamfers: rings 0.006 apothems apart about the axis,
  wavering, at a slope of 0.014. They are faint by design; the painting shows none.
- **The bore** takes 4 % of the slopes and 30 % of the tone (`THREAD_GRAIN`). With more, the
  sharp edges of its reflected bands frayed (0.35 of the slope did, visibly) and its crest
  lines broke into sparks. **The letters** keep their polished floors; their walls are
  untouched.
- **Band-limited.**
  - Each octave fades out between four and two pixel footprints a wavelength (`keep`). The
    footprint is the pixel's on the surface, stretched where the face is seen edge on.
  - What fades out goes into the highlight's roughness (Toksvig: `ex / (1 + ex·σ²)`).
  - The satin's base lobe is sharpened by the grain's whole slope variance. So the drawn grain
    spreads the highlight as much as the faded grain widens it, and a face keeps its tone at any
    size. Without this, Toksvig alone left the E W face 3 levels darker at 640×480.
  - `NOISE_SLOPE2` (0.135) is the texture's measured mean square slope along a surface
    (`the_grain_texture_is_the_shaders_noise`).
- **The noise is a texture.** The first version hashed the noise in the shader, eight hashes an
  octave. It cost 0.39 ms at 4K and put the frame at 8.17 ms, over the 8 ms budget.
  - Now: a 64³ `Rgba8Snorm` texture (`nuts::grain_texels`) holding the value and the gradient
    of a periodic value noise, a cell every two texels. It is made once on the CPU and fetched
    once an octave with trilinear filtering.
  - The texture repeats every 32 cells (0.11 apothems for the finest octave). The four turned
    octaves never line up, and no repeat is visible in the crops.
- **The letters' marbling** (`marble`):
  - Round 4's three octaves of noise, a vein where they cross their middle.
  - Fixed to the letters. Round 4 also looked them up by the reflected ray, so they swam.
  - Softer edged (`smoothstep(0.88, 0.985)` against round 4's 0.93–0.99).
  - A light violet-grey (`MARBLE`, linear (0.027, 0.029, 0.036)) where round 4's were mint
    (0.10, 0.14, 0.125).
  - Their mean (0.158, measured on a CPU copy, `tools/noise_stats.py`) is taken out, so the
    floors keep their tone.
  - They give way to that mean where a vein nears a pixel's footprint.

#### Tests

- `the_bodies_are_rough_metal`. At 3840×2160, tick 358, 40-pixel patches on five plain
  surfaces (E W above and below its letters, C R, T U and the CREW end face):
  - The grain (rms of each pixel against its 5×5 mean) must lie within 0.6–6 levels.
  - Each patch's mean at 960×540 must be the 4K mean within 2.5 levels.
- `the_grain_is_fixed_to_the_nut`. A patch on E W is tracked by its projection from tick 300 to
  tick 416, where it has moved 71 pixels. Its grain must correlate ≥ 0.6 with the first, and
  the patch left in place ≤ 0.3.
- `the_letters_keep_a_faint_marbling`. At 4K, on the floors of C R and T U, at least 0.03
  apothems in from the walls and 0.15 from any streak, the marbling (3×3 mean against 21×21
  mean) must lie within 1.5–5 levels rms, and no floor pixel may reach a streak's luma 120.
- `the_grain_texture_is_the_shaders_noise` (`nuts.rs`): the noise is periodic, the texels are
  the noise, and the trilinear slope variance is `NOISE_SLOPE2` within 5 %.
- Unchanged and passing, with no bound loosened: `the_faces_take_the_paintings_tones`,
  `the_letters_shine_as_painted`, `the_highlights_are_the_paintings_streaks`, the silhouette,
  `the_letters_chrome_does_not_sparkle` (bound 40).

#### Numbers

Before is the camera task's build (b07d503 + 640db96), measured in the same session.

| 4K, tick 358 | grain rms before → after | patch mean before → after | after at 960×540 |
|---|---|---|---|
| E W above its letters | 0.02 → 1.38 | 132.3 → 133.5 | 132.9 |
| E W below its letters | 0.02 → 1.37 | 131.4 → 133.0 | 132.9 |
| C R above its letters | 0.00 → 0.83 | 45.2 → 44.6 | 44.8 |
| T U above its letters | 0.00 → 1.38 | 92.7 → 93.2 | 93.3 |
| CREW end face | 0.00 → 2.59 | 46.6 → 46.3 | 46.7 |

- **The painting's faces** at 640×480: every surface within 1 level a channel of the camera
  task's means (E W (122, 133, 145) → (122, 134, 145)). The worst channel against the painting
  is unchanged at 13.
- **Tracking:** the tracked patch correlates 0.773, the one left in place 0.079.
- **The letters' marbling,** rms at 4K:
  - Before: C R 0.29 and T U 0.32 (the brushed lines only).
  - After: 3.16 and 2.85; brightest floor pixel 66 and 85.
  - Round 4's veins at full strength, measured the same way (its colour and edges put back in
    the same code): 12.7 and 10.9. So the marbling is back at about a quarter of round 4's.
- **Letters against the painting** (`the_letters_shine_as_painted`, painting → before → after):

  | face | luma p98 | bright area |
  |---|---|---|
  | C R | 101 → 93 → 95 | 1.1 → 0.8 → 0.9 % |
  | E W | 237 → 224 → 223 | 9.1 → 8.0 → 8.2 % |
  | F U | 92 → 91 → 99 | 0 → 0.6 → 0.8 % |
  | T U | 200 → 193 → 197 | 8.0 → 7.6 → 9.1 % |
  | R E | 92 → 80 → 82 | 0 → 0 → 0 % |

  The streaks (`the_highlights_are_the_paintings_streaks`) are 0.002–0.020 apothems from the
  painted ones (bound 0.03), peaks 149–251 against 162–249 painted.
- **Sparks** (tick 350): 14 at 1920×1080 and 9 at 1080×1920, before and after, the same
  pixels.
- **Flicker.** One second at 120 fps from tick 300 at 4K (`round6/camera/tools/flicker.py`), the
  same frames from both builds. These six 512-pixel regions are not the camera task's (its
  coordinates were not recorded), so its numbers and these do not compare:

  | region (top left at 4K) | bounces ≥ 10/255, before → after | mean change a frame |
  |---|---|---|
  | A: CREW silhouette and C (600, 1200) | 0 → 6 | 0.02 → 0.08 |
  | B: T's rims (2160, 480) | 10 → 26 | 0.13 → 0.28 |
  | C: CREW bore (1000, 1000) | 172 → 185 | 0.09 → 0.18 |
  | D: FUTURE bore from below, E W's right edge (2400, 1040) | 5,932 → 6,794 | 0.19 → 0.26 |
  | E: E W face and letters (1720, 1280) | 4,946 → 4,402 | 0.33 → 0.58 |
  | F: CREW upper chamfer and end face (640, 1040) | 59 → 67 | 0.05 → 0.10 |

  - The mean change doubles: the grain moves under the pixels with the nut, as it should.
  - The large reversals barely move. The flicker maps of D, before and after, are the same
    picture: the FUTURE thread seen from below and the W's wall. Region D's 5,932 is the camera
    task's and is not about the texture.
  - On a plain patch of the lit E W face (300×60 pixels at (2000, 1190)) there are no bounces
    of 10/255. The largest change in a frame is 4 levels (3 before). There are 280 reversals
    of 3/255 or more, on 38 of the 18,000 pixels (none before): the grain is still at the
    edge of resolving there.
- **Frame time** (`frame_time_at_4k`, release, Dozen, GPU otherwise idle; the before build,
  0246e07, measured in the same session):

  | frame | before | first version (noise hashed in the shader) | after (noise texture) |
  |---|---|---|---|
  | 3840×2160 mean | 7.77–7.81 ms | 8.17–8.19 ms | 7.85–7.98 ms |
  | 3840×2160 max | 8.3–8.8 ms | 9.3–9.4 ms | 8.8–9.2 ms |
  | 2160×3840 mean | 5.70–5.85 ms | 6.11–6.15 ms | 5.82–6.01 ms |

  The texture costs 0.05–0.2 ms at 4K. That is within the half millisecond allowed, but the
  4K mean is now 7.9 ms, with very little margin under 8.

#### Gate

At 9bb448a: `cargo test --workspace` 1,114 passed, 0 failed, 11 ignored, 0 warnings, on Dozen
and on lavapipe (`SRR_REQUIRE_GPU=1`). Clippy is clean in debug and release, and rustfmt is
clean. Re-blessed: `endlogo-3d-{96,300,358,576}-smooth-{320x180,180x320}`. They had passed
unblessed, being within tolerance. No other golden changed. With the experiment off, or in
classic, the part is the picture byte for byte (`off_it_draws_the_picture`).

#### Deviations

- **The noise is a texture, not computed in the shader.** The frame budget needed it (above).
  It is made on the CPU at start-up: 1 MB, no asset.
- **Turning marks on the end faces and chamfers,** though the painting shows none. The task
  asked for them where a real nut has them, kept very low. They read as faint ripples at a
  grazing view and are invisible face on.
- **No machining marks along the bore.** The thread is itself the turned surface, and grain on
  the polished bore frayed its reflections and added sparks along the crest lines, so the bore
  keeps only 4 % of the slopes.
- **The grain is finer than the painting's.** The painting's speckle is its own pixel, 0.01
  apothems; ours runs from 0.0035 up, which a 4K frame can show. Its contrast (1–2.6 levels at
  4K, against 1.5–3.8 in the painting's pixels) is a little lower, so it stays subtle seen
  whole.

#### Left to the owner's eye

The evidence is in `~/.cache/srr-scratch/round6/texture/`. "Before" is the build the owner
reviewed.

- `sheet_358_1920x1080.png` and `sheet_358_1080x1920.png`: painting | before | after, tick 358.
- `crops_1to1.png`: 1:1 at 4K, before | after, for the lit E W face, the CREW end face and
  bore, the CREW chamfer, and the T U letters.
- `grain_2x.png`: painting | before | after, E W and C R faces, 2× at 4K.
- `strip_169.png` and `strip_916.png`: ticks 180, 270, 358, 450 and 540.

To see it: `remastered --part endlogo --experiment endlogo-3d`.

- **How rough.** The grain reads as cast or sand-blasted steel up close. On faces seen at a
  grazing angle (the chamfers, the R E face) it shows as relief, which reads as stucco at 1:1.
  Seen whole, it is subtle. Every strength is one constant: `GRAIN_SLOPE`, `GRAIN_TONE` and
  `TURN_SLOPE`.
- **The turning marks** on the end faces and chamfers read as faint ripples at a grazing view.
  Keep them, or drop them (`TURN_SLOPE` 0)?
- **The veins.** They are back at about a quarter of round 4's strength, in violet-grey. They
  are most visible on the C R and T U letters.
- **Shimmer.** The grain moves with the nut and adds no flicker of 10/255 or more on the plain
  faces. The finest octave is at the edge of resolving at 4K: a few pixels reverse by 3–4
  levels.

### The bore lip's twinkle (task "fix", commit ea69533)

The reviewers of the moving camera and the textures found one important fault: the CREW
bore's right tip flickered strongly as the camera moved, where the countersink's lip meets the
end face. At 4K, 120 fps from tick 330, about 30 pixels swung 15 to 20 levels from frame to
frame for about 8 frames each time; pixel (2071, 1096) read 40, 53, 32, 44, 32, 48, 37, 22, 34,
21. It was there before the texture commit too.

#### Found

- **Confirmed.** Re-exported from c7e5aba: 607 bounces (a change of 10/255 or more that the
  next change reverses; `round6/camera/tools/flicker.py`) in one second in the 300×250 window at
  (2000, 1000), on 287 pixels; pixel (2071, 1096) read 41, 41, 37, 37, 40, 53, 32, 44, 32, 48.
- **Not the all-or-nothing edge weight.** A debug render of the edge weights showed every pixel
  of the tip already taking the full five-sample mean (weight 1, from the turn between the
  countersink's and the end face's normals). Blending by the share of samples on another
  material, the review's option (a), would change nothing there, and at silhouettes it would
  undo antialiasing that is right.
- **The bore's polished reflection of the sky on the lip.** With the reflection switched off the
  pixel was steady; with the key's highlight or the diffuse switched off it still flickered.
  The brightest sample was on the lip's rounding (`R_BORE`, its normal 25° from the end face's),
  where the reflection through the bore's way out (`bore_light`) is a line thinner than the
  lip. One sample of five caught it in one frame (luma 0.05–0.13 linear) and none in the next
  (0.01).
- **The crests' damping did not reach it.** `pow(nl, 32)` already applies to the lip, which is
  the bore's material on its countersink half. But the five samples' normals lie within about
  30° of each other there, so it damps only a little.
- **More samples, option (b).** 16 more samples in every edge pixel of the bore that straddles
  a depth or material step: 304 → 164 bounces in half a second. 64 samples: 5 bounces, but the
  4K frame took 14.4 ms.
- **The same at 1920×1080, and worse.** There the lip is narrower than a pixel all round the
  bore. At c7e5aba the whole CREW bore had 1,813 bounces in a second, most of them a twinkling
  line along the far lip.

#### Changed

`nuts.wgsl` `lip_keep`, used in `shade`:

- On the lip (the end face and the countersink within 1–1.5 `R_BORE` of each other, the band
  that `nut_map`'s `smax` rounds), the bore's polished reflection fades out as the pixel's
  footprint grows from a quarter to half of `R_BORE` (`keep`).
- It is the crest damping carried through to the lip, by the lip's own size instead of the
  samples' normals.
- Elsewhere nothing changes. The body's half of the lip keeps its satin.

Tried and dropped:

- **The lip's mean over its rounding** (3, then 8 normals across the turn, weighted by how much
  of each the eye sees). It flickered as little at 4K. But it lit lip pixels that a 256-sample
  render has dark: the left tip at 1920×1080 read 99 and 91 where the reference reads 15 and
  12.
- **A footprint box filter across the lip.** At 1920×1080 the CREW bore still had 879
  bounces.
- **The same filter blended by the share of polished metal.** 790 bounces.
- **Letting `bore_light` ignore the lip's own small overhang past the countersink.** No change
  (307 bounces against 304).

#### Numbers

Bounces in one second from tick 330, release build, Dozen. Before is c7e5aba, after is
ea69533:

| window | before | after |
|---|---|---|
| CREW tip at 4K, 300×250 at (2000, 1000) | 607 on 287 px | 21 on 20 px |
| whole CREW bore at 4K, 1100×250 at (1000, 1000) | 688 | 102 |
| whole CREW bore at 1920×1080, 700×150 at (400, 480) | 1,813 on 876 px | 76 on 71 px |
| CREW bore at 2160×3840, 1000×200 at (300, 1840) | 766 | 106 |
| FUTURE bore and the E W edge at 4K, 500×250 at (2400, 1100) | 2,640 | 2,642 (untouched) |

- **Reference:** a 64-sample-per-pixel bore gives 5 bounces in the tip window in half a second;
  after gives 11.
- **Frame time** (`frame_time_at_4k`, three interleaved pairs in one session): before
  8.00–8.04 ms mean at 3840×2160 and 5.94–6.00 ms at 2160×3840; after 7.97–8.04 ms and
  6.00 ms (one run 6.28 with a 38 ms outlier). No difference within the noise. The machine ran
  about 0.1 ms slower than in the texture task, so the 8 ms target is at its edge, as before.
- **Look at tick 358.** At 1920×1080, 0.065 % of the pixels differ from before by more than
  3/255 (1080×1920: 0.045 %; 4K: 0.045 %), all on the bores' lips; the most, up to 206 levels,
  are single lip pixels that caught the glint. The lip's polished line is
  thinner and dimmer where the lip is narrower than a pixel: at 1080p and at the tips at 4K.
  Against a 256-sample render of the old shading (0.14 % differ), the new one differs on 0.17 %,
  along the far lip, where the reference keeps a faint steady line.
- **Tests:** the painting checks, the face tones, the streaks and the grain tests pass
  unchanged; sparks 14 and 8 (were 14 and 9). No golden needed re-blessing.

`the_bore_lip_does_not_twinkle` (`tests/nuts_3d.rs`) renders 24 frames from tick 330 at 120 fps
and counts bounces:

| window | before | after | limit |
|---|---|---|---|
| tip at 4K | 100 | 2 | 20 |
| whole bore at 1920×1080 | 360 | 10 | 40 |

#### Not fixed here

The FUTURE bore seen from below, by E W's right edge, still has about 2,600 bounces a second in
its 500×250 window at 4K. That is the thread's crests, not a lip. The texture task measured it
too (its region D). It was not in this finding.

#### Left to the owner's eye

The evidence is in `~/.cache/srr-scratch/round6/fix/`:

- `tip_frames_38_41.png`: the CREW tip, 2× at 4K, frames 38–41 from tick 330, before (top) and
  after.
- `bounces_1080_crew_bore.png`: where the CREW bore bounces at 1920×1080 over a second, before
  and after.
- `still_358_1920x1080_bore.png`: the CREW bore at 1:1 at tick 358 in the build the owner
  reviewed, before and after.
- `still_358_1920x1080_full.png` and `still_358_1080x1920_full.png`: the whole frame in the same
  three builds.
- `farlip_4k_before_after_ref64.png`: the far lip at 4K: before, after, and 64 samples a pixel.

The question for the owner: the lip's thin bright line is gone where the lip is narrower than a
pixel. Is the bore's rim too plain without it?

### The FUTURE bore and the letters' outlines (task "stability")

Two places still twinkled as the camera moved: the FUTURE nut's bore seen from below, by the
E W face's right edge, and the letters' outlines. A full-frame scan found the outlines worse than
the bore: at 3840 × 2160, one second at 120 fps from tick 330, the E W letters held 8,225
bounces in one 500 × 250 window, the bore 2,647.

#### Found

Each shading term switched off in turn in a scratch build (an environment switch in the uniform
block, reverted), counting bounces in fixed windows:

- **The FUTURE bore: the polished sky reflection on the thread's corners.** With the bore's
  reflection off the window fell from 909 to 22 bounces in 48 frames; the key's highlight and
  the diffuse changed nothing. The thread's profile has sharp corners, and the normal's finite
  differences (`normal_at`, a pixel wide) round each one by about a pixel at any size. Where that
  rounding turns the normal through the bore's narrow way out to the sky (`bore_light`), it drew
  a glint along the crest, never wider than a pixel: thin bright lines that a sample caught in
  one frame and missed in the next. The thread itself is resolved there (a pitch spans many
  pixels; several turns fall in one pixel only at the far tip), so its geometric aliasing was not
  the cause.
- **E W's outlines: the top fillet changed its shading where its material changes.** The fillet
  from a face down into a letter's wall is the body's material down to 0.002 apothems and the
  letter's below. The body's part was shaded as satin, the letter's as the wall (`tone + WALL ·
  satin + RIM`). On the walls turned from the key, the body's part lies past the key's terminator:
  a dark line two pixels wide between the lit face and the wall's lighter rim, moving a third of a
  pixel a frame. With the rim off, 2,735 bounces fell to 266; with the body's part shaded as the
  wall, the window fell to 88 (48 frames).
- **C R's outlines: the lamps widened by another surface's normals.** Pixel (1477, 1632) went
  36, 36, 46, 35 as the R's outline passed. Only the five-sample edge pass did it (the centre alone
  dips, 35, 28, 25). The streaks' lobes were widened by the pixel's normal spread, with their
  energy kept, and in an edge pixel that spread is the whole pixel's, its wall samples' included.
  Its flat floor samples took the widened lobe, brighter in its tail, for the one frame the wall
  was inside the pixel. The lamps are faded out over the fillets anyway (from 0.008 apothems to
  the wall), so the widening served nothing. Not the edge weight (forced to 0 or 1: the same),
  not the rim, not the streaks' fade at the walls.

#### Changed (`nuts.wgsl`)

- **The top fillet** (`shade`, `let body = mat < 0.5`): on a lettered face, a body point within
  0.01 of the face's plane, within `R_LETTER` of a letter and with its normal turned toward a wall
  takes the wall's shading by the same `wall` weight as the letter's side of the fillet. The
  fillet's tone is one smooth function across the switch. `letters` and `floor_tone` keep one call
  site: with two, the 4K frame cost 0.3 ms more (register pressure), with one, nothing measurable.
- **The lamps** (`lamps`): widened by the pixel's own angle only, no longer by `spread`.
- **The thread's reflection** (`thread_normal`, `on_thread`, `bore_light_soft`,
  `THREAD_ROUND`, `THREAD_ROUND_MAX`):
  - On the thread (not the countersink, which keeps `pow(nl, 32)` and `lip_keep`), the
    reflection takes the profile's analytic normal with the grain's tilt.
  - Its corners are rounded 5 pixel footprints wide along the axis (`fa`, stretched as the wall
    turns edge on), at most 0.012 apothems.
  - About each rounding the reflection keeps the energy the one-pixel rounding gave it
    (`w_old / w`), out to 0.8 of a rounding's width so that the glint at the rounding's ends is
    damped too.
  - Its way out to the sky is softened (`bore_light_soft`, penumbra steepness `w / 8 fa`, at
    least 1 against 6) so that the glint spreads over the rounding instead of a line within it.
  - So a crest's glint is a soft band a few pixels wide at about its old mean, and the bore keeps
    its tone at the painting's size.
  - Tried and dropped:
    - The sharp profile alone (no glint at all) was the calmest. But at 640 × 480 the bores lost
      13–14 levels (CREW 108 against the painting's 121, below R E), because there the old
      one-pixel rounding was a wide band.
    - The thread's mean normal where several turns fall in a pixel made more bounces, not fewer.
    - A softer floor (0.3) put the FUTURE bore 18 levels over the painting at 640 × 480.

#### Numbers

Bounces in one second at 120 fps from tick 330 (`round6/stability/tools/scan.c`, the rule of
`round6/camera/tools/flicker.py`, checked against it: 2,647 both). Windows are 500 × 250 at 4K
and 9:16 and the same scene's 250 × 125 at 1920 × 1080, scanned at steps of a tenth of a window
(top five, not overlapping). Before is ab95656 (`prev-remastered`), after this commit.

| 3840 × 2160 | before | after |
|---|---|---|
| whole frame | 21,185 | 731 |
| FUTURE bore, (2400, 1100) | 2,647 | 267 |
| E W letters, (2000, 1350) | 7,526 | 141 |
| C R's R, (1400, 1625) | 2,050 | 3 |
| CREW tip, 300 × 250 at (2000, 1000) | 21 | 1 |
| top five | 8,225 (2000, 1525); 6,071 (2050, 1275); 2,050 (1400, 1625); 1,242 (1550, 1275); 1,227 (2300, 1025) | 348 (2300, 1050); 164 (1950, 1375); 112 (950, 925); 42 (2750, 800); 20 (1600, 850) |

| | before: whole, top five | after: whole, top five |
|---|---|---|
| 2160 × 3840 | 11,959: 6,165, 2,562, 1,646, 561, 265 | 887: 559 (1200, 2050), 94, 89, 22, 18 |
| 1920 × 1080 | 7,936: 3,712, 1,358, 915, 753, 233 | 359: 125 (1150, 528), 94, 68, 42, 7 |

Against supersampled references, rendered larger and box-reduced. Twice the size works at
1920 × 1080. At 4K and 9:16 the edge buffer's binding limit (128 MiB) stops at 26 M pixels, so
those are rendered at 1.75 times the size (6720 × 3780, 3780 × 6720):

| | old shading, reference | new shading, reference | new, at size |
|---|---|---|---|
| 4K whole frame | 1,165 | 141 | 731 |
| 4K FUTURE bore window | 190 | 2 | 267 |
| 4K E W letters window | 487 | 74 | 141 |
| 9:16 whole frame (top window) | 603 (324) | 73 (43) | 887 (559) |
| 1080p whole frame (top window) | 113 (94) | 28 (27) | 359 (125) |

- The new shading is calm in its own reference. What is left at size is sampling:
  - At 4K, short streaks where the thread's bands meet the CREW nut's moving silhouette, and the
    lower lip's tip.
  - In 9:16, one band edge in the FUTURE bore swinging between 25 and 35 levels.
  - At E W, a few horizontal fillets at the W's notches.
- The target of about 150 a window is met at 1920 × 1080 and on the letters. It is not met in
  the FUTURE bore's upper window at 4K (348) or in 9:16 (559).

`tests/nuts_3d.rs` (24 frames from tick 330, frames shared by `frames_from_330`, Dozen;
lavapipe in brackets where it differs):

| test | before | after | limit |
|---|---|---|---|
| `the_future_bore_does_not_twinkle`, 4K, 1080p | 306, 131 | 24, 11 | 60, 30 |
| `the_letters_outlines_do_not_crawl`, three windows | 961, 703, 500 | 38 (39), 11 (10), 0 | 60 |
| `no_part_of_the_frame_twinkles`, worst 4K window | 974 | 46 | 60 |
| `the_bore_lip_does_not_twinkle` (now on rounded lumas) | | 0, 11 | 20, 40 |

**Look at tick 358 against before** (`tools/diff.py`):

| size | pixels differing by more than 3/255 | of the nuts' pixels | worst tile |
|---|---|---|---|
| 3840 × 2160 | 0.84 % | 2.6 % | FUTURE bore, (2500, 1000) |
| 2160 × 3840 | 0.61 % | 2.8 % | (750, 1750) |
| 1920 × 1080 | 1.07 % | 3.3 % | CREW bore, (750, 500) |

- In the bores, the crests' thin broken lines are now continuous soft bands.
- The letters' outlines on the faces turned from the key are lighter, with no dark seam.
- At 640 × 480 the bores move toward the painting: CREW 114 → 127 (painting 121) and FUTURE
  47 → 63 (57).
- The painting tests pass unchanged: silhouette IoU 0.9796, faces, streaks, letters, grain and
  marbling. Sparks are 4 and 6 (were 14 and 8).
- **Goldens re-blessed:** all eight `endlogo-3d-{96,300,358,576}-smooth-{320x180,180x320}`.
  At these sizes 1.7–3.9 % differed (the lamps no longer widened by the walls' normals, the
  bores' glints, the fillets). No other golden changed. With the experiment off or in classic the
  part is the picture byte for byte (`off_it_draws_the_picture`).

**Frame time** (`frame_time_at_4k`, release, Dozen, three interleaved pairs in one session):

| | before | after |
|---|---|---|
| 3840 × 2160 mean | 7.97, 8.02, 7.98 ms | 7.98, 8.03, 8.02 ms |
| 2160 × 3840 mean | 5.99, 6.03, 6.00 ms | 5.99, 5.93, 6.03 ms |

No difference within the noise. The 4K mean stays at the 8 ms edge.

**Gate:** `cargo test --workspace` 1,118 passed, 0 failed, 11 ignored, 0 warnings on Dozen and
on lavapipe (`SRR_REQUIRE_GPU=1`). Clippy is clean in debug and release, and rustfmt is clean.

#### Left to the owner's eye

The evidence is in `~/.cache/srr-scratch/round6/stability/`:

- `worst_358_3840x2160.png` and `worst_358_1920x1080.png`: before | after | difference × 10,
  tick 358.
- `ov_before_E.png`, `ov_a4k.png`, `ov_b_ew.png`, `ov_916.png`: where pixels bounce over the
  second, in red.
- `before4k`, `after4k`, `refnew4k` and the others: the frames.

To see it: `remastered --part endlogo --experiment endlogo-3d`.

- **The bores' crests** are now soft bands where they were thin broken lines. Is the thread still
  crisp enough?
- **The letters' edges** turned from the key now read as a lighter rim all the way to the face,
  as the painting's "thin light rims along the strokes' upper edges", where a dark seam was.
- **The remaining shimmer:** where the CREW nut's silhouette slides across the FUTURE bore's
  bands, and in 9:16 on one band edge.

## ENDLOGO: the 3D nuts are smooth's default (R7-E1)

### The note

The owner (2026-11-28), after the stability round above: "Looks good! Let's use the new 3d nut
scene."

### Ruling

The ray-marched nuts that sat behind `--experiment endlogo-3d` (R4-E1, R5-E1, R6-E1) are smooth
ENDLOGO. Classic ENDLOGO stays the original picture, byte for byte; BEGLOGO and JPLOGO are
untouched in both styles. `endlogo-3d` was the last experiment (`lnszoom-tilt` became LNS&ZOOM's
default in round 5, R5-L1), so the switch is retired with it: an option with no valid value is
dead weight.

### Changed (commits 57c7a78, 8ab51cb, 8125317)

- **The effect** (`effects/logos/src/effect.rs`). `Logo` builds one of two things on first use
  (`enum Draw`): the picture pass with its timeline (every part in classic, BEGLOGO and JPLOGO in
  smooth) or the nuts' pass (`Logo::draws_nuts`: ENDLOGO in smooth). The nuts are drawn at the
  tick clamped to [0, 607] under `fade::smooth_c(Part::End, tick)`, the fade the picture had.
  Smooth ENDLOGO no longer decodes the picture, builds a timeline or runs the enhancer.
  `Logo::endlogo_with` is gone; `Logo::endlogo(style)` is the part in either style.
- **The switch, removed.** The player's `--experiment` option and its `--help` text
  (`bins/remastered/src/cli.rs`); `crates/srr-core/src/experiments.rs` (`Experiment`,
  `Experiments`, `ParseExperimentError`); the registry's `make` is `fn(Style)`;
  `app::Options::experiments`, `export::Job::experiments`, and tools/cred-stills' use of them.
  Nothing of it was kept. README: the option's entry is gone and the part list says what smooth
  ENDLOGO shows.
- **Dead code, removed.** `LogoPass` keeps BEGLOGO's and JPLOGO's smooth picture (the enhancer,
  the decoded picture or art, its index texture and fade key) in a `SmoothPicture` that
  ENDLOGO's pass has none of: it builds no enhancer and decodes nothing, binds a 1×1 stand-in,
  and draws in classic only (a smooth state there is a defect and panics). The draw's End/Beg
  fade-part choice went with it. Kept: ENDLOGO's framing (`pass::transform`, the painted
  columns 12–305), which classic draws with and the nuts' pass reads, and the smooth fade
  (`fade::smooth_c`, `fade::art_fade`), which the nuts use. The `endlogo` replacement-art slot
  is gone from `srr_picture::art` (28 names), from `assets/art/README.md` and from
  tools/picture-review's sources: nothing read it, and no `endlogo.png` was ever shipped.
- **The credit still.** Slot 19 renders ENDLOGO in smooth, so it shows the nuts now; its tick
  moved from 544 to 358 (below).

### Goldens

- Moved onto the normal names, same bytes (`git mv`): `endlogo-3d-{96,300,576}-smooth-
  {320x180,180x320}` onto `endlogo-{96,300,576}-smooth-*` (replacing the picture's six), and
  `endlogo-3d-358-smooth-{320x180,180x320}` to the new `endlogo-358-smooth-*`. No
  `endlogo-3d-*` file is left. The nuts' golden test is `endlogo_smooth_frames_match_their_goldens`
  in `effects/logos/tests/nuts_3d.rs`; the pass's golden test draws ENDLOGO in classic only.
- No classic golden changed, and no other golden changed. The smooth cred goldens show screens
  0 and 9, not 19; re-blessing them wrote the same bytes.

### Tests

- `nuts_3d.rs`: `only_endlogo_smooth_draws_the_nuts` (smooth ENDLOGO only; BEGLOGO and JPLOGO
  never), `classic_draws_the_picture` (the effect's classic frame equals `LogoPass`'s draw of
  the timeline's classic state, byte for byte) and `smooth_draws_the_nuts` (the effect's smooth
  frame equals `NutsPass`'s draw at the tick, byte for byte), each at ticks 20, 96, 200.5, 300,
  358, 576 and 607 in 320×180 and 180×320. They replace `only_endlogo_smooth_with_the_experiment_is_3d`
  and `off_it_draws_the_picture`. Every test that pins the nuts to the painting, the stability
  (twinkle) tests, the determinism tests and the ignored 4K timing are kept, now on
  `Logo::endlogo(Style::Smooth)`.
- `logos_golden.rs`: ENDLOGO through `LogoPass` in classic only (goldens, whites and blacks,
  the black side columns, the 4K dump); the sharp-pixel check is BEGLOGO's;
  `endlogos_pass_decodes_no_smooth_picture` pins that ENDLOGO's pass runs the enhancer 0 times.
  `tests/effect.rs`: the classic-between-smooth-draws check is BEGLOGO's.
- `bins/remastered`: `there_is_no_experiment_switch` (`--experiment` in any form is an unknown
  argument; `--help` never says "experiment"); `an_endlogo_export_draws_the_nuts_in_smooth`
  (the smooth export's frame is the nuts' frame, and differs from classic's) replaces
  `an_export_carries_the_experiments`.
- `srr-picture`: `endlogo_has_no_art_slot`.

### Byte identity with the approved build

The approved build (`~/.cache/srr-scratch/round7/bin/remastered`) against this branch's release
build, `--frames` exports of three frames at 120 fps from each of ticks 20, 96, 200, 300, 358,
450, 576 and 607, at 320×180, 180×320, 1280×720 and 720×1280:

- the approved build's `--experiment endlogo-3d --style smooth` = this build's
  `--style smooth`: identical, all 92 PNGs;
- the approved build's `--style classic` = this build's `--style classic`: identical, all 92;
- BEGLOGO (ticks 20, 100, 171) and JPLOGO (40, 235, 300, 635), both styles, 320×180 and
  720×1280: identical, all 80.

### The credit still (cred-19)

`cargo run -p cred-stills --release` at the branch head rewrote only `cred-19.png`; the other 20
are byte-identical. The tick is now 358, in the hold, where the moving camera passes through the
painting's pose (`logos::nuts::FIT_TICK`): the nuts read as the painting's logo at full
brightness (544, the old tick, is the picture's first fade-out tick; the nuts orbit only a few
degrees, so every hold tick reads, but 358 is the painting's own framing). Mask unchanged,
edge black: 56.6 % transparent against the original picture's 56.1 % background (within the
12-point check). The cut-out is clean: the black around the nuts goes, the bores' dark insides
stay (not edge-connected), and the edge has no dark rim over a light backdrop. 1280×800 RGBA,
539,888 bytes (was 151,043: rendered metal and marbling compress less than the flat picture).
In CRED at 3840×2160 and 2160×3840 (tick 7066) it sits above "GRAPHICS - PIXEL / MUSIC -
SKAVEN" as the picture did. The slot table (`tools/cred-stills/src/table.rs`,
`assets/art/README.md`) says so.

### Numbers

- Executable (`target/release/remastered`): 29,026,000 bytes before, 29,397,424 bytes after. The
  larger cred-19 (+388,845 bytes embedded) outweighs the removed code.
- Gate: `cargo test --workspace` 1,119 passed, 0 failed, 11 ignored on Dozen and the same on lavapipe
  (`SRR_REQUIRE_GPU=1`), 0 warnings; clippy clean in debug and release; rustfmt clean.
- One unexplained event: in the first full run on Dozen the `remastered` export test binary
  passed its 8 tests and then died with SIGSEGV as the process shut down. It exited normally in
  36 of 36 runs on its own, in the full re-run on Dozen, and in both lavapipe runs. Not
  reproduced, cause unknown; if it recurs, look at teardown order on Dozen first (compare the
  GLENZ note in the round-3 ruling).

### Left to the owner's eye

- **cred-19**: tick 358 (the painting's pose). Another hold tick (200 to 530) would show the
  orbit's other angles; the difference is small.
- To see it: `remastered --part endlogo` (smooth is the default); `--style classic` is the
  original picture.
