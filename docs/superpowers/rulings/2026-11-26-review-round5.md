# Rulings made in review round 5 (2026-11-26)

The owner's notes on the round-4 Windows build. One section per note: the note, what was found
(the cause, with file and line), what was changed, what was deliberately not changed, and what
is left to the owner's eye. Classic is byte-identical throughout: no classic shader branch
changed and no `*-classic-*` golden was re-blessed. Measurements are on Dozen (RTX 3090) unless
stated; images are `--frames` exports (never dithered). "Before" is the build the owner
reviewed (`~/.cache/srr-scratch/round5/bin/remastered`).

## ENDLOGO 3D: the fillet and the letters' highlights (`endlogo-3d`, ruling R5-E1)

### The note

"For the new nut logo, there are some things to adjust. The fillet on the original is much
smaller. The 3d one should match. The original also has some nice highlights in the text. This
should also be in the 3d version."

### Found: the fillet

Four roundings were candidates; each was measured on the painting through the fitted pose
(`picrev/src/endlogo.png`, 320×400, a row 0.6 units) and on the render at the same 4:3 framing
(1280×960, tick 350). One picture pixel on the CREW nut is 0.0101 apothems.

| rounding | painting | round 4 | round 5 |
|---|---|---|---|
| Chamfer arc's dip below the end face, E W face, middle | 0.019–0.027 | 0.058 | 0.027 |
| … toward the corners (u = ±0.4 … 0.5) | 0.06–0.09 | 0.10–0.13 | 0.07–0.09 |
| … rms over u = −0.4 … 0.5 against the model | — | 0.036 | 0.0095 |
| Vertical corner C R \| E W, luma 10–90 % step | 0.010–0.012 | 0.031–0.034 (band 0.040) | band 0.008 |
| Side face to chamfer edge (band) | sharp, ≤ 1 px | 0.024 | 0.005 |
| Chamfer to end face edge (band) | a 1-px light line | 0.046 | 0.0097 |
| Bore rim, countersink to end face (band) | crisp, too low in contrast to measure | 0.021 | 0.0078 |
| Letters' rims and floors (band) | about 1 px | 0.0085 | 0.0085 (unchanged) |

A "band" is the width a blend `smax(a, b, k)` rounds between planes whose normals are φ apart,
`k / sin(φ/2)`. Causes:

- The chamfer: `TOP_RADIUS` 0.900 (`effects/logos/src/nuts.rs:27` before) came from a fit to
  the silhouette alone, which cannot see where the chamfer meets a side face. On the painting
  the light E W face meets the dark chamfer along an arc that hardly dips at the face's middle.
  That is the large rounding the owner saw: in the render the chamfer read as a wide sloped band
  between each side face and the end face.
- The fillets: `R_CORNER` 0.02, `R_CHAMFER` 0.012 and `R_BORE` 0.008 (`nuts.wgsl:28–31` before)
  rounded each edge over 0.02–0.046 apothems (2–4.6 picture pixels). The painted edges are sharp
  to the pixel. The chamfer-to-end-face edge was the widest: its planes are only 30° apart, so
  the same `k` rounds a band 3.9 k wide.

### Changed: the fillet (commit 602c20d)

- **Refit** (`round5/endlogo-3d/tools/fit7.py`, from round 4's `fit2_8_0.0005`):
  - Objective: round 4's (silhouette, three corner edges, the bore's rim) plus the painted arc on
    E W (points where the face's luma first stays under 3/4 of the face's, `arcpts.py`), with the
    end-face radius free.
  - The silhouette is scored both ways: as the CPU test samples it (pixel centres) and as the
    rendered test does (640×480, a pixel covered where any MSAA sample is, emulated by
    dilating the outline 0.18 units).
  - Result: end-face radius 0.900 → 0.953; height 0.738 → 0.718; focal 684.9 → 683.7; rim
    0.598 → 0.601; poses within 0.4°.
  - Silhouette IoU: 0.9803 → 0.9814 (CPU); 0.9791 → 0.9796 rendered (Dozen and lavapipe).
- **Letters.** Each letter's centre keeps its picture point: it was projected through the old
  fit and unprojected through the new one (`transfer.py`), so every centre moved by ≤ 0.03 on
  its face. Placement IoU: C R 0.70, E W 0.49, F U 0.49, T U 0.61, R E 0.50, all 0.56 (round 4:
  0.70, 0.50, 0.50, 0.64, 0.49, 0.56).
- **Contact.** `FUTURE_SCALE` 0.8935 → 0.8928. The nuts first touch at 0.8930; this is 0.0005
  inside.
- **Fillets** (`nuts.wgsl`): `R_CORNER` 0.004, `R_CHAMFER` 0.0025, `R_BORE` 0.003. Every band is
  now 0.005–0.0097 apothems: under one painted pixel, and at least 4.5 pixels at 4K on the CREW
  nut, so the fillets are still drawn and not aliased. `R_LETTER` was already at one pixel and
  is unchanged.
- **Tests** (`nuts.rs`):
  - `the_chamfer_is_the_paintings`: painted dips against the model, rms < 0.012. Round 4's
    radius fails it with 0.036.
  - `the_fillets_are_the_paintings`: the painted corner's step ≤ 2 px, and each band between
    0.004 apothems and one pixel.

### Found: the highlights

The painted letters at 1:1 and enlarged (`p_ew.png`, `p_tu.png`, `p_cr_re.png`):

- **The fill.** Dark violet-grey metal, faintly marbled.
- **The glows.** Soft, broad and mint-white: the 525 mint pixels ramp from (125,142,142) to
  (235,255,227). Each covers a stroke's width and fades along the stroke over a quarter to half
  a letter. They are not lines across the letters. Each lit face has one or two:
  - E W: the E's top bar, the brightest; the W's right inner stroke, low down.
  - T U: the left end of the T's bar; the top of the U's right stem; a fainter sheen down the
    T's stem.
  - C R: the foot of the R's leg; a lavender sheen on the C's upper left.
  - F U and R E: none, only a faint sheen.
- **The rims.** A thin light line (light beige on E W, light blue on T U) along the far edge of
  each stroke, where the wall's top catches the light. A dark navy line along the near, shadowed
  wall.

The cause in the render: the floors' chrome (`nuts.wgsl` `chrome_env`, `shade`) reflects only a
dim blue environment with thin mint noise veins. Nothing in it is bright enough or broad enough
to make a glow. Round 4's p98 luma inside the letters was 54–117, against the painting's
92–237. The walls were the same dark chrome.

Fitting the painted letter pixels (`band.py`, `spots.py`, `spots_lin.py`; 7,627 samples):

- A flat floor's reflection turns by only ±3.3–5.1° across a face.
- The five faces' reflections point 30–150° apart.
- One environment band across all faces explains little (correlation 0.37).
- One or two Gaussian lobes per face, in linear light, explain C R R² 0.57, E W 0.53 and
  T U 0.78. F U and R E fit poorly: they have no real glow.

So the painting's highlights are what a few soft lamps would give, each seen in the floor of
one face.

### Changed: the highlights (commit 302e97f)

- **Lamps** (`nuts.rs`): `Lamp`, `LAMPS` (six), `LAMP_COLOUR` (the painted peak, linear
  (0.83, 1.0, 0.77)) and `LAMP_TURN`.
  - Each lamp is placed where its face's floor reflects it at the painted glow
    (`Lamp::direction`).
  - Its width (0.75–1° radius, 6° for F U's sheen) and peak (0.05–0.72) come from the
    linear-light fit.
  - The lamps turn with the key light by a twentieth of its sweep, ±0.75°. Each glow glides
    0.16–0.42 apothems over its face during the hold and stays on it (tested).
- **Shader** (`nuts.wgsl`): `lamps()` adds the lobes to the floors' chrome. Each lobe is widened
  by the angle the reflection sweeps across the pixel, with its energy kept: on a flat floor
  that is the pixel's own angle, and on a fillet it smears the lobe to a faint band instead of
  sparkling.
- **The walls** take the body's satin, by how far the normal turns from the face's in the nut's
  frame. The lit wall reads as a light rim and the shadowed one as a dark navy line, as painted.
  The material id does not change, so the edge pass marks no new edges.
- **Tests:**
  - `the_letters_shine_as_painted` (`tests/nuts_3d.rs`): per face, the painting's classified
    letter pixels against the render at tick 358.
  - `each_lamp_lights_its_own_face`: no lamp comes within 4 lobe radii of another face's floor
    over the sweep.
  - `the_shader_has_room_for_the_lamps`.
  - The sparkle bound is tightened from 60 to 40.

Measured per face at tick 358 (painting → round 5; round 4 in brackets). Dozen; lavapipe is
the same within 1 except E W's p98 (197):

| face | mean colour | luma p98 (brightest streaks) | bright share (luma ≥ 120) | glows' centroid on the face |
|---|---|---|---|---|
| C R | (43,45,61) → (41,48,57) | 101 → 112 (63) | 1.2 → 1.3 % | (+0.44,−0.21) → (+0.44,−0.20) |
| E W | (64,69,81) → (77,86,90) | 237 → 196 (117) | 14.5 → 19.6 % | (+0.11,−0.01) → (+0.05,+0.04) |
| F U | (42,44,61) → (38,47,60) | 92 → 79 (54) | 0 → 0 % | — |
| T U | (66,71,85) → (65,72,80) | 200 → 176 (61) | 10.5 → 10.6 % | (+0.07,+0.14) → (+0.01,+0.12) |
| R E | (51,55,70) → (47,56,70) | 92 → 113 (102) | 0 → 0.9 % | — |

Sparks (luma more than 12/255 above all eight neighbours, tick 350): 23 at 1920×1080 and 23 at
1080×1920, on both adapters (round 4: 27 and 23; after the fillet commit alone: 37 and 33).

### Not changed

- **The noise veins in the chrome.** The painting's fill has faint marbling. Ours keeps round
  4's mint veins, which are stronger than painted. The note asked for the highlights, not a new
  fill.
- **The face lighting.** The painting's chamfer and end face are dark navy. Ours are lit almost
  like the side faces, so the smaller chamfer still reads less than it does in the painting.
  The E W face and the CREW end face are lighter than painted. Both are round 4's light
  placement (R4-E1, "left to the owner's eye").
- **No lamp for R E.** Its fit explained under 10 % of the variance. Its p98 is already near
  the painting's from the key's highlight.
- **The letter outlines and the engraving depth.** Placement IoU stays a placement check
  (≥ 0.45 per face).
- **The framing, the fades, the 9:16 rule, the switch.** With the experiment off, or in
  classic, the part is the picture byte for byte (`off_it_draws_the_picture`).

### Performance

Measured with the ignored `frame_time_at_4k` (release, Dozen). Another process kept the GPU
75 % busy today, so every number is higher than round 4's 6.21 ms. Main, measured the same hour,
is the comparison:

| frame | main (round 4) | round 5 |
|---|---|---|
| 3840×2160 mean | 8.48–8.84 ms | 8.15–8.32 ms |
| 3840×2160 median | 8.10–8.34 ms | 7.89–7.98 ms |
| 2160×3840 mean | 4.91 ms | 4.64 ms |

The change adds no cost. Whether it is under 8 ms on an idle GPU needs a quiet re-run.

### Gate

At 302e97f: `cargo test --workspace` 1,081 passed, 0 failed, 11 ignored, 0 warnings, on Dozen
and on lavapipe (`SRR_REQUIRE_GPU=1`). Clippy is clean in debug and release; rustfmt is clean.
No tolerance was loosened (the sparkle bound was tightened).

Re-blessed, the experiment only:

- `endlogo-3d-{96,300,576}-smooth-{320x180,180x320}`, in both commits.
- No other golden changed.

### Left to the owner's eye

Evidence is in `~/.cache/srr-scratch/round5/endlogo-3d/`:

- `sheet_169.png` and `sheet_916.png`: painting | before | after at tick 358.
- `letters_sheet_a.png` (C R, E W, T U) and `letters_sheet_b.png` (F U, R E): letter by letter
  at 4K, painting | before | after.
- `fillet_corner_1to1.png`: the CREW front corner and chamfer, 1:1 at 4K.
- `arc_overlay_ew.png`: the painted E W face with round 4's chamfer arc (red) and round 5's
  (yellow).
- `sweep_strip.png`: the glows at ticks 175, 358 and 542.
- `aspects_43_11_219.png`: 4:3, 1:1 and 21:9.

Fit data and tools are under `tools/` and `fit_round5.txt`. To see it:
`remastered --part endlogo --experiment endlogo-3d`.

- **Whether the fillet is now "much smaller" enough.** The chamfer is the painting's by
  measurement. The edges are as sharp as the 4K render can show without aliasing.
- **The glows.** Their placement follows the painting. They are softer and a little dimmer at
  the peak on E W and T U, and a little broader on E W (19.6 % of the fill is bright against
  14.5 %). Should they be sharper or brighter?
- **The glide.** Each glow slides a fifth to two fifths of an apothem over the hold. Should it
  be still, or slide more?
- **The veins.** Should they go, now that the glows carry the letters?

## LNS&ZOOM: the tilted floor becomes smooth's rotozoomer (ruling R5-L1)

### The note

"I like the new effect in the lens scene. :)"

The new effect is round 4's experiment `lnszoom-tilt` (R4-X2): the smooth rotozoomer's plane
tilting into a floor with a horizon and depth fog over k 264–1816. The owner approved the look
on 2026-11-26; this makes it the default.

### Found

The tilt was reached only through the switch: `Experiment::LnszoomTilt`
(`crates/srr-core/src/experiments.rs:13` before), read by `Lnszoom::with_experiments`
(`effects/lnszoom/src/effect.rs:32–38` before) into a `tilt` flag that
`pass::smooth_uniforms_with(.., tilt)` (`effects/lnszoom/src/pass.rs:103` before) turned into
the shader's `u.s.tilt` lanes; `smooth_uniforms`, the default, passed `false`. The shader
(`lnszoom.wgsl` `rotozoom_tilt`) needed no change: it already takes the tilted branch only when
`u.s.tilt.x > 0`, in the smooth rotozoomer phase only.

### Changed

- `pass::smooth_uniforms` is the tilted look; `smooth_uniforms_with(.., false)` stays as the
  flat mapping, the yardstick the tilt's tests measure against. `Lnszoom` lost its experiment
  switch (`Lnszoom::new` only; `tilt()` and `with_experiments` are gone), and the registry builds
  it with `new`.
- `Experiment::LnszoomTilt` and the name are gone: `--experiment lnszoom-tilt` is now the
  unknown-name error, which lists `endlogo-3d`. The mechanism and `endlogo-3d` stay. `--help`,
  README (option list; the part's description now says smooth's floor tilts), the PLZPART spec's
  CLI list and the LNS&ZOOM spec (§4.5, §4.9, §5) say so. Round 4's ruling has a pointer here.
- Tests kept meaningful under the new default (`effects/lnszoom/tests/tilt.rs`):
  - "the experiment changes only the tilted frames' uniforms" → the default uniforms equal
    `smooth_uniforms_with(.., true)` and differ from the flat mapping only in the tilt's lanes,
    only while tilted (16:9, 9:16, 4K, 1:1);
  - "flat frames are today's byte for byte" → the effect at flat ticks (20, 1000, 1200.5, 1459,
    1460, 3012, 3100, 3195.5) equals the flat mapping byte for byte; at 1500, 2448, 2796 it is
    the tilted pass and not the flat one; classic at 1500, 1896, 2448, 2796 equals its CPU grid
    drawn directly (classic is the original's flat rotozoom, tilted span included);
  - `lnszoom_golden.rs`'s sharp-pixel test of the flat mapping now picks the widest flat,
    magnified tick (3024, k 1828); the tilted floor's pixels are checked against the CPU
    reference by `the_tilted_floor_is_the_cpu_reference` as before;
  - the export's experiment test now carries `endlogo-3d` through an ENDLOGO export;
  - the CLI test checks `lnszoom-tilt` is refused and absent from `--help`.
- Goldens (`lnszoom` only; no `*-classic-*` golden changed):
  - re-blessed (inside the tilted span, now tilted): `lnszoom-1500-smooth-{320x180,180x320}`,
    `lnszoom-2448-smooth-{320x180,180x320}`;
  - renamed, bytes unchanged, into the normal smooth goldens (smooth-only ticks in
    `lnszoom_golden.rs`): `lnszoom-tilt-{1896,2796}-smooth-{320x180,180x320}` →
    `lnszoom-{1896,2796}-smooth-{320x180,180x320}`.

### Not changed

- The look itself: the angle schedule, horizon placement, fog (0.35), Z_MAX and sampling are
  round 4's exactly. The default export now equals the owner's build run with
  `--experiment lnszoom-tilt` byte for byte, at ticks 1500, 1896, 2448, 2796 and 3100 in
  1920×1080 and 1080×1920, and at 2448 in 3840×2160 and 2160×3840; flat ticks (3100) are the
  owner's build's default frames byte for byte.
- Classic: byte-identical to the owner's build at all five ticks in both shapes.

### Left to the owner's eye

Evidence in `~/.cache/srr-scratch/round5/lnszoom-default/`: `sheet-16x9-before-after.png` and
`sheet-9x16-before-after.png` (owner's build default | this build, ticks 1500, 1896, 2448,
2796), `sheet-aspects-after.png` (4:3, 1:1, 21:9 at 1896 and 2448), frames under `frames/`.

- In 21:9 the near floor's sides stretch more (a wide view of the same plane); unchanged from
  the approved experiment.

