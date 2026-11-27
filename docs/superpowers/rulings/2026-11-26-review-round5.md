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

### Polish: the floors, the streaks and the faces' tones (commit 56a88a5)

A side-by-side with the painting after the first pass showed three things still off: the
letter floors read as marble (round 4's mint veins), the highlights were dim, broad, mint-grey
blobs where the painting has crisp near-white streaks, and the CREW nut's end face and chamfer
were lit almost like the side faces where the painting has them dark navy.

Measured on the painting (`round5/endlogo-polish/tools/streaks.py`, the painted letter pixels
unprojected onto each face):

- **The floors.** Violet-grey metal, mean (44, 47, 63), luma p10 29 to p90 73–92 within a face:
  a soft gradient, faint lighter brushing, no veins.
- **The streaks** (luma ≥ 120; centre on the face, axis, σ along × across, peak luma): the E's
  top bar (−0.23, +0.16), 2°, 0.072 × 0.013, 249; the W's right stroke, low (+0.38, −0.13),
  63°, 0.040 × 0.018, 249; the T's bar, left end (−0.48, +0.18), 4°, 0.035 × 0.010, 249; the
  U's right stem, top (+0.41, +0.14), 78°, 0.035 × 0.016, 200; the R's leg, foot (+0.44,
  −0.21), 0.018 × 0.015, 162. Sheens under 120: along the C, down the T's stem, low on F U's U.
- **The faces.** 13 surfaces classified by ray-casting the fitted solids (side faces without
  their letters, end faces, upper and lower chamfers, what is seen through each bore). The
  painting has the CREW end face (19, 49, 72) as dark as C R (18, 49, 72), its upper chamfer
  (45, 69, 90) darker than the lower ones (63–67, 84–87, 103–108); round 5's first pass had the
  end face at (62, 76, 97) and T U and R E 44–48 too light.

Changed (`nuts.wgsl`, `nuts.rs`, `nuts_pass.rs`):

- **Floors** (`floor_tone`): the veins and `chrome_env` are gone. A mean tone `FLOOR`, a soft
  gradient (noise in the nut's frame, a stroke or two across) and brushed lines along the
  strokes (iso-lines of the letters' distance `g`, ±8 %, filtered by the pixel's footprint).
  The walls are the same dark metal plus the body's satin light (`WALL`) and a broad sheen of
  the fill (`RIM`), the painted thin light rims. The key light's own sharp highlight on the
  floors is dropped (the lowered key lies almost where E W's floor reflects).
- **Streaks** (`Lamp`, `Lamp::frame`, `lamps`): each lamp is a long narrow lobe. `Lamp::frame`
  carries the streak's centre, direction, σ along and σ across on its face to the lobe's axis
  and angular σ's (the floor's reflection's rate of turn, by finite differences). The core
  falls off faster than a Gaussian (`exp(−k^1.5/2)`) inside a glow 2.2 times as wide at 0.08
  of the peak. Eight lamps: the five streaks above, the three sheens. Each lamp's centre, size
  and peak were tuned until the render's streak measures as painted. The streaks fade out over
  the last 0.025 apothems to the walls, and an edge pixel's normal spread now counts its five
  samples: without both, the crisp cores left seams of single bright pixels along the floors'
  fillets (53 sparks).
- **Face tones**: a light basis (key, fill, bounce, the studio's base/front/sky, each rendered
  alone and measured per surface) fitted to the 13 painted means.
  - The key is lowered to `[0.92, −0.2, 0.38]`: it grazes the CREW end face and lights the
    lower chamfers.
  - The satin's diffuse darkens toward a grazing view (Minnaert 0.3): R E darker than E W.
  - A bounce from below.
  - Two studio colour sets: the body reflects a deep blue sky only; the bore's steel a pale grey
    one, and only along the ways out of the bore (`bore_light` on the reflected ray, which
    darkens the FUTURE bore seen from below), damped on the thread's crest edges (`nl`^32).
  - `AMBIENT` and the old `studio` front light on the body are gone.
- **Cost**: the lowered key grazes C R at the sweep's centre, where the soft shadow's 0.0015
  minimum step crept along the surface (+1.2 ms at 4K). The minimum step is 0.004 apothems
  (about five 4K pixels on the CREW nut); no banding seen at ticks 358 and 520.

Measured, Dozen (lavapipe the same within 1 unless noted). Faces, mean colour, painting →
after (round 5's first pass):

| surface | painting | after | first pass |
|---|---|---|---|
| CREW side C R | (18, 49, 72) | (16, 50, 73) | (32, 50, 76) |
| CREW side E W | (133, 135, 143) | (122, 133, 145) | (141, 146, 155) |
| FUTURE side F U | (24, 55, 78) | (18, 51, 75) | (23, 49, 80) |
| FUTURE side T U | (67, 87, 108) | (78, 95, 111) | (115, 122, 137) |
| FUTURE side R E | (98, 111, 126) | (103, 113, 125) | (142, 147, 156) |
| CREW end face | (19, 49, 72) | (21, 48, 71) | (62, 76, 97) |
| CREW upper chamfer | (45, 69, 90) | (43, 70, 93) | (87, 100, 121) |
| CREW lower chamfer | (67, 87, 108) | (68, 86, 106) | (33, 46, 64) |
| FUTURE lower end face | (13, 39, 62) | (23, 47, 68) | (10, 25, 44) |
| FUTURE lower chamfer | (63, 84, 103) | (51, 75, 97) | (30, 44, 64) |
| FUTURE upper chamfer | (44, 69, 91) | (40, 63, 86) | (104, 113, 129) |
| CREW bore | (113, 122, 132) | (108, 115, 121) | (85, 101, 122) |
| FUTURE bore | (35, 61, 83) | (27, 50, 70) | (37, 52, 74) |

Worst channel 13/255 (FUTURE bore), every pair of surfaces whose painted lumas differ by 10 or
more in the painted order, the bore's luma spread p10→p90 187 (97 before; the thread stays
legible).

Letters per face, painting → after (bright area: luma ≥ 120 as a share of the letters' whole
area; the first pass's table above counted only the painting's classified pixels):

| face | luma p98 | bright area | streaks' centroid |
|---|---|---|---|
| C R | 101 → 93 | 1.1 → 0.8 % | (+0.439, −0.206) → (+0.441, −0.205) |
| E W | 237 → 224 | 9.1 → 8.0 % | (+0.112, −0.008) → (+0.128, −0.015) |
| F U | 92 → 91 (lavapipe 90) | 0 → 0.6 % | — |
| T U | 200 → 193 | 8.0 → 7.6 % (lavapipe 7.5) | (+0.074, +0.139) → (+0.057, +0.131) |
| R E | 92 → 80 | 0 → 0 % | — |

Per streak, painting → after: R's leg 0.004 apothems off, peak 162 → 148; E's bar 0.004,
249 → 235, axis 2° → 1°; W's stroke 0.001, 249 → 250, 63° → 70°; T's bar 0.023, 249 → 250,
4° → 5°; U's stem 0.018, 200 → 199, 78° → 92°. The T's and U's streaks sit at the very ends of
their painted strokes, which our outlines end a little lower; their lamps sit just inside, and
the measured centres stay 0.02 low.

Sparks (tick 350): 14 at 1920×1080 and 19 at 1080×1920, both adapters (first pass 23 and 23).

Frame time (`frame_time_at_4k`, release, Dozen, GPU idle at 0 %), against the previous
branch state built and measured in the same session:

| frame | previous | after |
|---|---|---|
| 3840×2160 mean | 7.39–7.40 ms | 7.37–7.43 ms |
| 3840×2160 median | 6.94–6.97 ms | 6.64–6.73 ms |
| 2160×3840 mean | 4.50–4.51 ms | 4.53–4.59 ms |

Tests:

- `the_faces_take_the_paintings_tones` (new): every surface within 15/255 a channel and in the
  painted order; the thread's spread ≥ 40.
- `the_highlights_are_the_paintings_streaks` (new): each streak within 0.03 apothems, its peak
  within 12 %, drawn out along the painted axis (within 20°, at least 1.5:1).
- `the_letters_shine_as_painted`, tightened: p98 within 12 % (15 % on F U and R E, which have
  only sheens), mean within 12 a channel, bright area within 3 points, centroid within 0.05
  apothems. Before: 30 %, 20, 8 points, 0.1.
- `a_lamps_lobe_is_its_streak` (new); `each_lamp_lights_its_own_face` for the new lobes
  (another face's floor at least four of the widest σ away; drift 0.17–0.42 apothems).
- The sparkle bound stays 40.

Gate at 56a88a5: `cargo test --workspace` 1,102 passed, 0 failed, 11 ignored, 0 warnings on
Dozen and on lavapipe (`SRR_REQUIRE_GPU=1`); clippy clean in debug and release; rustfmt clean.
Re-blessed: `endlogo-3d-{96,300,576}-smooth-{320x180,180x320}`; no other golden changed, no
classic shader branch touched.

Not changed: the geometry and the small fillets, the experiment switch, the fades, the framing
and the 9:16 rule, the sweep (±15°) and the lamps' share of it (`LAMP_TURN`).

Left to the owner's eye (`~/.cache/srr-scratch/round5/endlogo-polish/`):

- `sheet_169.png` (painting / previous / after, 16:9, tick 358) and `sheet_916.png` (9:16).
- `letters_sheet_a.png` (C R, E W, T U) and `letters_sheet_b.png` (F U, R E): 4K crops,
  painting | previous | after.
- `sweep_strip.png`: ticks 175, 358, 542.
- **The bore.** Its mean is the painting's within 11, but it reads differently: a bright
  countersink ring over a dark, banded thread, where the painting has a smooth bright wall.
- **The streaks.** They are crisp and placed as painted, a little less bright at the R's leg
  (148 against 162). The painted ones are noisier (dithered); ours are clean.
- **F U's sheen.** It shows as a thin light crescent low in the U's bowl, brighter to the eye
  than the painted reddish sheen.
- **The faces.** T U is a little lighter than painted (+11), the FUTURE lower chamfer a little
  darker (−12). The key now comes from slightly below.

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


## The player: `--aspect` holds with `--fullscreen` (ruling R5-A1)

### The note

> The `--aspect` setting should still work with `--fullscreen`. Right now when using fullscreen
> the aspect of the display is used no matter the aspect setting.

### Found

- `--aspect` only ever sized the window: `window_size(self.options.aspect, ..)`
  (`bins/remastered/src/app.rs:243`, before) gave the inner size, and
  `with_fullscreen(Some(Fullscreen::Borderless(None)))` (`app.rs:247–248`) then replaced it with
  the monitor's.
- Everything after used the surface's whole size: `play` prepared the effect at
  `gfx.config.width × height` (`app.rs:302`), `redraw` remade the target and the `Framing` at
  the surface size (`app.rs:458–464`), `Tonemap::run` covered the whole swapchain
  (`app.rs:472`), and the menu was laid out for and blitted over the whole window
  (`app.rs:367–369`, `483–490`). So fullscreen always had the display's shape.
- `--aspect` defaulted to `16:9` (`cli.rs:67–69`, before), so the player could not tell "no
  `--aspect`" from an explicit `--aspect 16:9`.
- The player has no fullscreen toggle (no key or menu entry switches it), so "in and out of
  fullscreen" does not arise.

### Changed (commits d1aba72, b5d6d0e)

- **CLI:** `--aspect` is optional (`Option<(u32, u32)>`). In a window, none means 16:9 as
  before (`app::DEFAULT_ASPECT`). `--fullscreen` without it fills the display as before.
  `--help` and README say so.
- **`app::picture_rect(display, aspect)`** (pure, unit-tested): the largest `W:H` rectangle of
  the display in whole physical pixels, centred: full height when the display is wider than
  `W:H`, else full width; the other side rounded to the nearest pixel, clamped to 1..display;
  an odd bar total puts the extra pixel right or at the bottom (9:16 in 3840×2160 is 1215×2160
  at x 1312; 4:3 in 2560×1440 is 1920×1440 at x 320; 21:9 in 3840×2160 is 3840×1646 at y 257).
  `Options::letterbox()` is `--aspect` only with `--fullscreen`; otherwise the rectangle is the
  whole surface, as before.
- **Every redraw** recomputes the rectangle from the surface's current size, so a resize, a
  monitor change or a scale change gets a new one. The effect is prepared and rendered at the
  rectangle's size (a 9:16 request on a landscape monitor is the portrait layout of every
  part), and the menu is laid out at that size.
- **Presentation** (`srr_gpu::Tonemap::run_at`, `menu::MenuBlit::draw_in`): the pass clears the
  whole swapchain to black, then draws with the viewport and scissor set to the rectangle. The
  tonemap reads texel `pos - origin` through two new override constants, `ORIGIN_X`/`ORIGIN_Y`
  in `tonemap.wgsl` (default 0); pipelines for a non-zero origin are built when the origin
  changes and kept. The picture is copied one to one (no scaling, no filtering); the dither
  is computed from the picture's own pixel position, so the letterboxed picture is the same
  bytes as a plain render at that size, dithered or not, and the bars are exactly black on
  the 8- and 10-bit surfaces.
- **Tests:** `picture_rect` (the brief's cases, odd sizes, extreme shapes, a sweep that
  checks fit, centring and half-pixel rounding); `Tonemap::run_at` in `srr-gpu/tests/headless.rs`
  (a 2-D pattern placed at five origins/sizes, `Rgba8Unorm` and `Rgb10a2Unorm`, dither off and
  two phases: inside equals `run` at the picture's size byte for byte, bars exact black; an
  out-of-bounds rectangle panics); and in `bins/remastered/src/app.rs` the player's own
  `draw_effect`/`draw_menu` (GLENZ smooth, RAYSCRL classic, TUNNELI smooth, menu; 9:16, 21:9,
  4:3, 16:9 in a 320×180 display) against plain renders at the rectangle's size.

### Not changed

- The `(0, 0)` tonemap pipelines are the ones there always were (the override constants are
  not passed for them), and `Tonemap::run` records exactly what it did. Exports, goldens and
  classic are unaffected: no golden changed.
- A window keeps today's behaviour: `--aspect` shapes the window, and a window the user
  resizes is filled in its new shape (no bars in a window).
- Whether to letterbox follows the command line (`--fullscreen`), not the window's reported
  state.

### Left to the owner's eye

A real fullscreen window cannot be opened here (WSLg). The logic is tested headlessly as above;
`~/.cache/srr-scratch/round5/aspect-fullscreen/` has `sheet-{glenz,tunneli}-3840x2160-before-after.png`:
the owner's build in fullscreen on a 3840×2160 display (the display's shape, whatever
`--aspect` said) next to this build's `--fullscreen --aspect 9:16` and `--aspect 4:3`. The
"after" panels are `--frames` exports at the rectangle's size (1215×2160, 2880×2160) placed
into a black 3840×2160 frame, which the tests show is what the presented frame holds; and
`display-{glenz,tunneli}-9x16-in-3840x2160.png` at full size. In both parts the bars meet a
black background, so the rectangle's edge does not show in a still.
To check on Windows: `remastered --fullscreen --aspect 9:16 --part glenz` (portrait in the
middle, black sides), the same from the menu, and Alt-Tab or a move to another monitor.

## GLENZ: the blue solid falls in from above a tall frame's top (ruling R5-G1)

### The note

> In GLENZ in 9:16 the blue polyhedra pops into existance at the top of the screen. It should
> fall in from the top.

### Found

- The source drops the first solid from rest at `ypos = −9000` (`physics.rs:103`,
  `MainState::new`; `MAIN.C:273`). Its projection then spans rows −140…−24 (200-line rows):
  just above row 0, so hidden in 4:3, 16:9 and 21:9, where the frame's top edge is row 0.
- A frame narrower than 4:3 shows more above: `fit_inside(320, 240)` keeps the width at 320
  units and extends the height (`pass.rs:36` `view_transform`), so its top edge is row
  `(240 − eh)/2.4`: −137.0 at 9:16, −33.3 at 1:1. There the solid is drawn from main frame 1
  (tick 1160, `timeline.rs` `main`, before) hanging just under the top edge, still at rest:
  the pop. It is not a clip: nothing cuts the solid; it simply did not exist before F 1.
- In 4:3 the solid's lowest vertex first crosses row 0 between F 43 and 44 (spec §5); the
  first landing is F 150 (the source's lowest point is F 149, `ypos −413`, speed 115 a frame).
- Classic has the same pop in portrait (it draws the same pose from F 1); left as it is.

### Changed (commit 0cac0dd)

- **`effects/glenz/src/entry.rs`** (new): the frame's top row; the row of the solid's
  bounding-sphere tangent (radius `5000·√3·120/512` = 2030) at a `ypos`; the highest-hidden
  `ypos` by bisection; and `Fall`: from rest at that `ypos`, one constant acceleration that
  reaches `ypos −413` at F 149 at 115 a frame. `None` when the source's own start is already
  hidden (4:3 and wider).
- **`Timeline::at_in(ticks, style, frame)`**: smooth with a `Fall` replaces the first solid's
  `ypos` before F 149 (also during the plate's rest, where the fall starts; colours as at
  F 0); everything else is `Timeline::at`, which stays the 4:3 view. `Glenz::render` uses
  `at_in`; the golden test renders through it.
- Measured: 9:16 starts at tick 1069 (F −90.0) from `ypos −14158`, acceleration 0.481 a
  frame² (the source's 31/40 = 0.775); 3:4 at tick 1113 (0.588); 1:1 at tick 1145 (F −14.4)
  from −9809 (0.704). As the frame widens to 4:3 the fall tends to the source's (from −9000
  over 149.3 frames, 0.770). The fall never starts before tick 932 (the plate's last bounce
  body); a frame tall enough to need an earlier start (far taller than 9:16; tested at 1:4)
  starts there already moving, still hidden.
- **Which option, and why.** The brief preferred keeping the source's fall wherever 4:3 shows
  it and adding the height above. That is not a natural fall: the source's fall starts from
  rest, so the only fall at its gravity through any of its points with its speed there is its
  own (extended backwards it rises again). Meeting it at its 4:3 entry (F 43, 34 a frame)
  from 9:16's height needs, at best, 0.098 a frame² (1/8 of its gravity) for 345 frames
  (4.9 s, from tick 857, during the plate's bounce) and then a jump to full gravity at the
  middle of the frame. A higher start with the same landing (moment, place and speed) is one
  plain fall instead, at a gentler but constant gravity; it differs from 4:3 only while the
  solid is in the air (at F 43 it is 1,600 units, about 45 rows, higher than in 4:3; at F 141
  6 units). So: higher start, same landing time and speed, starting earlier. The landing at
  F 150, the bounce timing, the rest position and the music sync are unchanged.
- **Tests** (`effects/glenz/tests/fall_in.rs`, written first; the first one failed before the
  change with "2160x3840: first drawn at tick 1160 reaching row −24.2, top edge −137.0"):
  at 9:16, 1:1, 3:4 and 5:8 the first drawn solid lies wholly above the top edge; its centre
  falls monotonically, never more than 2 rows per ⅛ tick, down to F 149; from F 149 on the
  state equals the 4:3 state; the centre goes down into F 149 and up after F 150; 16:9, 4:3,
  21:9 and classic at all five shapes equal `Timeline::at` every ⅜ tick from 756 to F 152.
  Unit tests in `entry.rs` pin the top rows, the join (F 149, −413, 115) and the start from
  rest above the edge.
- **Golden:** `glenz-1300-smooth-180x320.png` re-blessed (F 141, the solid 6 units higher:
  295 pixels). No other golden moved; `glenz-2700-smooth-180x320.png` re-blesses 4 pixels
  different on Dozen with or without this change, so it was left as it was.

### Checked, not changed

- **The second (red) solid** grows in from `bscale` 6 at F 803 at the frame's centre, the same
  in every shape: no edge entry.
- **The plate** and the erase are laid out per shape already (ruling G1); nothing enters.
- **The end:** in 4:3 and 21:9 the blue solid rises out through the top (`oyp −= b²/2` from
  F 1800) while it shrinks; in 9:16 and 1:1 it stays in view and shrinks to nothing (off at
  F 2120): no pop, but in a tall frame it does not leave through the top. Left as the source
  moves it; the owner may prefer otherwise.
- **The sides:** a frame narrower than 4:3 keeps 4:3's width in units, so the red solid's wide
  swings (F 1800 on) are cut at the left and right as in 4:3; 21:9 shows more at the sides and
  nothing new enters there. No pops at any edge at 9:16, 1:1 or 21:9 (exports at 7 fps from
  tick 2900 to the end).
- Classic, 4:3 and wider: unchanged (tested state for state; no classic golden changed).

### Left to the owner's eye

- Whether the gentler fall (9:16: 0.48 against 0.775, 240 frames, 3.4 s, from rest above the edge to
  the landing, against the source's 150 frames, 2.1 s) reads as a natural drop.
- The end in a tall frame (above).
- Evidence in `~/.cache/srr-scratch/round5/glenz/`: `glenz-9x16-4k-entry-before-after.png`
  (2160×3840, ticks 1100–1240), `glenz-9x16-entry-before-after.png` (540×960, ticks
  1050–1246), `glenz-1x1-entry-before-after.png`, `end-p-sheet.png` (9:16 end) and
  `end-w-sheet.png` (21:9 end).

### Review fix: the plate-phase part of the fall was never drawn

- **Found by review:** commit 0cac0dd put the falling solid into `state.solids[0]` during the
  plate's rest (`timeline.rs` `at_with`, `Phase::Plate`, from tick 1069 at 9:16), but
  `GlenzPass::draw` uploaded and drew solids only in `Phase::Main` (`effects/glenz/src/pass.rs:375`,
  `let any_solid = state.phase == Phase::Main && ...`). So everything before tick 1160 was
  thrown away and the solid still appeared at tick 1160, about 43 rows below the top edge:
  the same pop, smaller. `fall_in.rs` tested only the state, so it passed. The evidence
  sheets above start at tick 1100 at 4K and never showed a frame before 1160 with the solid.
- **Changed:** `any_solid` is true in `Phase::Plate` as well as `Phase::Main`. Only smooth's
  fall puts a solid into the plate phase, and only in frames narrower than 4:3, so classic
  and 4:3-and-wider frames draw exactly as before (all goldens pass unchanged; none
  re-blessed). The colours need nothing new: `params` maps Plate and Main to the same
  composite phase, `state.base` comes from `smooth_bases`, and the plate phase's `pal` and
  `backpal` are the picture's palette, which smooth's `low_pal` and frame 0's `backpal`
  still are at F 1.
- **Test (written first, failed before with "360x640 at 1097.25: not drawn"):**
  `in_a_tall_frame_the_drawn_solid_falls_in_from_the_top_edge` (`effects/glenz/tests/glenz_golden.rs`)
  renders smooth through `GlenzPass` every ¼ tick from just before the fall's first tick to
  tick 1170 at 360×640, 360×360 and 300×400. Above the reference frame's top, the lowest lit
  row must be within 2 pixels of the projected lowest vertex, lit from the top edge down,
  enter at most 3 pixels below the edge, and move at most 3 pixels between samples; nothing
  is lit there while the projection is above the frame. (The lowest corner may rise a little
  while the solid spins, so the drawn bottom is not required to be monotone; the centre's
  fall is `fall_in.rs`'s.)
- **Measured** (1080×1920, 70 fps, from tick 1040; `remastered` export, the owner's build
  against this one): before, the top 700 rows are black until tick 1159 and the solid appears
  at 1160 reaching row 457. After, the tip enters at tick 1097 at row 2 (12 lit pixels), grows
  smoothly (lit area +1.4–1.9 k pixels a tick around 1160, centroid 62.3 → 64.1 from 1159 to
  1160, the same step as its neighbours). At 1:1 the tip enters at tick 1167, row 1, and moves
  3–7 pixels a tick.
- **Evidence:** `~/.cache/srr-scratch/round5/fix/glenz-916-fall-before-after.png` (top 700 rows
  of 9:16 frames at ticks 1100, 1130, 1159, 1160, 1170; before above, after below), with
  per-frame data in `gz-before-top.txt` and `gz-after-top.txt` (tick, lowest lit row, lit
  pixels).

## TUNNELI: the rings keep one shape in every frame shape (ruling R5-T1)

> "The aspect of the circle in TUNNELI should not change. The circle aspect should not change
> with the display."

### What was found

- **The original's ring** is `round(1.7·z)` pixels wide and `z` rows tall (`BALLGEN2.PAS`, in
  `effects/tunneli/src/tables.rs:41`), drawn in mode 13h: 320×200 shown on a 4:3 display, so a
  pixel is 1 wide and 1.2 tall. On that display a ring is **1.7 : 1.2 = 1.417** times wider
  than tall. Classic at 4:3 shows it so (far ring, integer tables: 1.433; near rings 1.417).
- **Smooth's reference units** are square: dot `(x, 1.2·row)` (`effects/tunneli/src/dots.rs:137–141`),
  ellipse `1.7·z` by `1.2·z`. Every frame shape mapped them with one scale for both axes
  (`fit_inside`), so nothing was ever stretched.
- **The cause** was the portrait quarter turn: `view_transform` (`effects/tunneli/src/pass.rs:46–55`
  before) turned the tunnel 90° clockwise in any frame taller than wide (`rotate: true`), so
  in 9:16 the rings stood 1.417 times *taller* than wide. The owner's display change (or
  `--aspect 9:16`) flipped the ring's shape.
- Measured ring width:height before (each ring's 64 dot centres, second moments; far ring from
  `--frames` exports at tick 20, where it is the only ring; near rings from the projected dots
  and the GPU test, `effects/tunneli/tests/ring_aspect.rs`):

  | frame | smooth before | smooth after | classic (unchanged) |
  |---|---|---|---|
  | 3840×2160 (16:9) | 1.4167 | 1.4167 | — |
  | 2160×3840 (9:16) | **0.7059** | 1.4167 | 0.6978 (turned) |
  | 1440×1080 (4:3) | 1.4167 | 1.4167 | 1.4330 |
  | 1080×1080 (1:1) | 1.4167 | 1.4167 | — |
  | 2560×1080 (21:9) | 1.4167 | 1.4167 | — |

  Near ring d = 6 (projected): 1.4167 everywhere before except 9:16, 0.7059. Drawn on the GPU
  alone at half those sizes, after: d = 50 1.4165–1.4168, d = 80 1.4158–1.4167, on Dozen and
  lavapipe alike.

### What was changed

- **Smooth portrait is upright** with one scale for both axes (`view_transform(frame, style)`,
  `effects/tunneli/src/pass.rs`): `320·w/h × 320` reference units, centred. That is the square
  frame's height, so the framing is continuous with landscape at 1:1. At 9:16: 180 × 320 units,
  12 output pixels a unit at 2160×3840 (it was 9), so the dots are a third larger in pixels.
- **Why this extent** (9:16, ticks 120–1000; "unlit" is the share of the height above the
  topmost / below the lowest dot, "cut" the share of the dots of rings at d ≥ 50 outside the
  frame):

  | extent at 9:16 | unlit top / bottom | far dots cut |
  |---|---|---|
  | 240 × 427 (16:9's area, same pixels a unit as before) | 13.3% / 13.4% | 5.8% |
  | 205 × 364 (corners as far out as 1:1's) | 7.1% / 7.1% | 11.1% |
  | **180 × 320 (1:1's height, chosen)** | 1.5% / 1.2% | 17.0% |
  | for comparison: 4:3, 16:9, 1:1 | 0, 0, 1.5% | 7.3%, 6.5%, 2.2% |

  A wide ring in a tall frame cannot both fill the top and bottom and keep the mouth in view.
  The brief ruled out empty bars where the original had tunnel, so the near rings fill the
  frame as at 1:1, and the sides are cropped: when the path bends far, the mouth runs partly
  off the left or right edge (tick 700).
- **Landscape and square frames** (4:3, 16:9, 1:1, 21:9) are unchanged in both styles:
  `--frames` exports at ticks 20, 300 and 700 are byte-identical to the owner's build, and two
  new goldens (`tunneli-{300,700}-smooth-320x240.png`, blessed before the change) pass.
- **Tests:** `effects/tunneli/tests/ring_aspect.rs` (failed before: 9:16 measured 0.7059); unit
  tests in `pass.rs` pin landscape for both styles and smooth portrait's extent and square
  pixels.
- **Re-blessed:** `tunneli-{60,300,700,1000}-smooth-180x320.png`. Spec
  `2026-11-02-remastered-tunneli-design.md` summary, §4.4 and §5; "the way TUNNELI turns its
  tunnel" in `framing.rs` and the TECHNO spec now says classic.

### Deliberately not changed

- **Classic portrait** keeps its quarter turn (rings 1.417 tall in 9:16): classic stays
  byte-identical, as required. The owner's note applies to it too; a classic fix would need
  the owner's go-ahead.
- **TECHNO's and U2E's portrait transitions** still turn their strip layouts a quarter turn;
  they only cited TUNNELI as the model. They are not rings.
- 21:9 keeps its wide black sides beyond the near rings (it always had them).

### Left to the owner's eye

- The crop in 9:16: the tunnel is larger on screen than before (12 against 9 pixels a unit) and
  the mouth leaves the side edge on far bends. If the owner prefers seeing more of the bend at
  the cost of dark bands at the top and bottom, the 205- or 240-unit extents above are a
  one-line change in smooth's portrait arm of `view_transform`.
- Evidence in `~/.cache/srr-scratch/round5/tunneli/`: `sheet-9x16-t{20,300,700}-before-after.png`
  (2160×3840), `shapes-after-t300.png` (16:9, 4:3, 1:1, 21:9, 9:16 side by side),
  `golden/goldens-before-top-after-bottom.png`, `cand/cand-{300,700,900}.png` (the three
  extents), and the frames in `before/` and `after/`.

## RAYSCRL: the sword as sharp square pixels again (ruling R5-R1)

> "Sword in RAYSCRL still looks odd with whatever filtering is going on. We should keep sharp
> square pixels on this on."

### What was found

- **The owner has only seen the filtered sword.** Review round 3 (commit 10b48e4) drew the strip
  (`MIEKKA.SCI`, 400×34) as sharp pixels through `picture_pixels`. Round 4 (commits 3cd5523 and
  9bf7f7e, ruling R4-A1) shipped `assets/art/sword.png` (the strip xBRZ'd 4x, 1600×136 RGBA) and
  drew that instead.
- **The cause:** `RayscrlPass::new` loaded the art (`effects/rayscrl/src/pass.rs:272` before:
  `with_art(gpu, timeline, art::lookup("sword"))`; `Enhanced::from_art` at `pass.rs:329`).
  `picture_pixels` (`crates/srr-picture/src/picture.wgsl:129–131`) treats any texture larger
  than the picture as replacement art and returns `picture_sample` alone, a de-ringed
  Catmull-Rom. `strip_pixels` (`effects/rayscrl/src/rayscrl.wgsl:346–351` before) passed it the
  level in the art's texels. The result was xBRZ's rounded shapes, then bicubic smoothing.
- **Reproduced as a test:** `the_strips_interior_pixels_are_its_texels` ran only on the index path
  (`Rig::with_art(None)`). On the pass the player builds, 27,012 of 118,305 interior pixels were
  not their texel's colour (worst 168/255).

### What was changed (commit 33ad5cc)

- **Round 3's code, restored exactly:** `effects/rayscrl/src/{pass.rs, rayscrl.wgsl, lib.rs}` and
  `tests/rayscrl_golden.rs` are back to 10b48e4.
  - Smooth's strip is always the decoded 400×34 `Enhanced` read by `picture_pixels`.
  - Each texel is a crisp block whose edges ramp over one output pixel. Each of the four samples
    takes a quarter of the pixel's footprint.
  - Blocks hand over to the mips only where a pixel covers more than one texel.
  - This holds in the direct view, in the water's reflection and in both spheres'.
- **Removed:**
  - the art: `assets/art/sword.png` and `effects/rayscrl/src/art.rs`;
  - `RayscrlPass::with_art`;
  - the 'sword' slot in srr-picture (`NAMES` goes from 30 to 29 names; `expected_size` and
    `has_alpha` lose it);
  - the tests: art path against index path, the shipped sword at 1x, and the 'sword' lines of
    `the_round_four_*`;
  - picture-review's sword source and its `rayscrl` dependency;
  - the sword lines of `scripts/art/make.sh`, `assets/art/README.md` and `README.md`.
- **Tests:**
  - `the_strips_interior_pixels_are_its_texels` runs on `Rig::new()` (the player's pass). After
    the change: 0 of 118,305 pixels off, worst 1, on both Dozen and lavapipe.
  - New `the_sword_has_no_art_slot` (srr-picture): `sword.png` can no longer be shipped or
    accepted.
- **Goldens:** the six smooth RAYSCRL goldens are restored to their 10b48e4 bytes, and a fresh
  `SRR_BLESS=1` on Dozen writes exactly those bytes (byte-identical, not just within tolerance).
  The six files are `rayscrl-{1000,1500.5,2010}-smooth-{320x180,180x320}.png`. No classic golden
  or classic code changed.
- **Specs:**
  - RAYSCRL §4.7: the round-4 update is replaced.
  - picture-enhancer §5 and sharp-pixels §5 updates.
  - A pointer under R4-A1 in round 4's ruling.
- **Executable** (`target/release/remastered`):
  - 28,923,096 bytes for the owner's build;
  - 28,934,064 at the previous commit on this branch;
  - 28,870,168 now (−63,896; the PNG was 59,382).
- **Frame time at 4K** (Dozen, `frame_time_at_4k`): smooth 3.81 ms at 16:9 and 3.56 ms at 9:16;
  classic 0.41 ms and 0.40 ms.

### Deliberately not changed

- **MNTSCRL's art** (`hillback-leaves`, `hillback-sky`) and the shared helpers it and the credits
  use (`picture_art_scale`, `art::nearest_png`, `ArtLevels`) stay.
- **The sharp rule itself** is unchanged:
  - the handover to the mips between 1 and 2 texels a pixel (`PICTURE_HANDOVER = 1`);
  - the level taken from the larger axis of the footprint;
  - the 4-sample rotated grid.

### Left to the owner's eye

- **Near sword** (4K 16:9 and 2160×3840): every texel is a flat block with a one-pixel edge, no
  blur. Because the strip is tilted in perspective, the blocks are skewed quads on screen, not
  axis-aligned squares. The original's blocks are squares only because the original never tilts
  them.
- **Reflections:**
  - In the water, the blocks follow the ripples, so their rows waver slightly.
  - In the spheres, the blocks are 4–8 output pixels wide at 4K and stay crisp.
- **Far away, where it can still read as "filtering":**
  - In the upper sphere's small reflection, the strip is squeezed hard along one axis.
  - There, a pixel covers more than one texel on that axis. The level comes from the larger axis,
    so those pixels go to the isotropic mips, which also soften the other axis.
  - The grip there looks soft and slightly mushy, and the blade is thin slivers. See
    `sheet-far-16x9.png`.
  - Pixels that are smaller than a texel cannot be blocks. Anisotropic sampling would sharpen the
    uncompressed axis; it is a change to the shared sharp rule and was not made.
- **Evidence** in `~/.cache/srr-scratch/round5/rayscrl/`, labelled before (owner's build) | after,
  4K crops at 1:1 or nearest-neighbour enlarged:
  - `sheet-near-16x9.png` and `sheet-near-16x9-zoom.png` (tick 1540);
  - `sheet-sphere-16x9.png`, `sheet-water-16x9.png` and `sheet-far-16x9.png`;
  - `sheet-near-9x16.png`, `sheet-far-9x16.png` and `sheet-far-9x16-1400.png`;
  - `ov916.png` (9:16 at ticks 1400, 1540 and 1610) and `ov-shapes.png` (21:9, 1:1 and 4:3 after).

### Follow-up: the squeezed sword stays sharp (commits 8f68d43, 216abcb)

The far look left above ("pixels that are smaller than a texel cannot be blocks"; the upper
sphere's small reflection soft and mushy) is changed inside RAYSCRL only; the shared sharp rule
in srr-picture is untouched.

- **Found:** `strip_pixels` gave `picture_pixels` the level of the footprint's larger axis, so a
  pixel squeezed along one direction went to the isotropic mips (level log2 of the squeeze) and
  lost the other direction too. A survey on the CPU model (`scene::strip_path`, every second
  pixel of every second row of a 4:3 2880×2160 frame, ticks 1400, 1540, 1610; not committed): the
  direct view and the first sphere's reflection never pass a texel a pixel; one reflection in the
  second sphere (`Path::S1`) has 786 such pixels whose minor extent stays under a texel, with the
  major direction 10 to 50 degrees off u, and in 504 of them both per-axis spans exceed a texel;
  two or more reflections have 1,188 more, 20 to 90 degrees off u.
- **Changed** (`effects/rayscrl/src/strip_filter.wgsl`, new; `rayscrl.wgsl:330–339` and
  `:416–437`; `pass.rs:37–39`, `:275–283`):
  - `trace` fits the samples on the strip's path to a linear map as it gathers their spread:
    `StripSpread` keeps a mask and Σp, Σp·o.x, Σp·o.y (6 floats; the offsets' sums follow from
    the mask). A 12-float version cost 0.7 ms a 4K frame (registers live across the other samples'
    traces); a second, lazy loop cost more.
  - `strip_filter`: where round 3's hand-over weight k (the larger per-axis footprint from 1 to 2
    texels) is above 0, the far look replaces the mips: three sharp boxes along the major
    direction over the sample's quarter of L, each box's per-axis footprint the gradient length of
    (L/12 along d, W/4 along e), each box's own coverage of the strip's edges, premultiplied
    colour averaged. It blends to the mips as W goes from 1 to 2 texels (minified on both axes) or
    as a box's length goes from 1 to 2 (L from 12 to 24 texels a pixel); with fewer than three
    samples on the path (silhouettes) it is the mips, as before. Every step is a blend. No
    derivatives are used (the path branches per sample), so no uniform-control-flow constraint
    arises.
- **Why the major direction, not two per-axis counts:** the squeezes are off the texture's axes (above).
  Measured on the probe against the exact box filter of the pixel (mean absolute error, linear):
  for the view u = 5x, v = 1.2x + 0.25y, the major-direction taps 0.0057, per-axis taps with the
  samples' box as the minification test 0.0078, round 3 0.0242; for u = 3.5x − 0.2y,
  v = 3x + 0.25y: 0.0023, 0.0075 (no better than round 3), 0.0075. Per-axis taps with the fit's
  minor extent as the test match the major-direction taps (0.0057, 0.0023), but need up to
  n_u × n_v boxes; along d the count is fixed at three.
- **Tests** (`effects/rayscrl/tests/strip_filter.rs`, a probe with the pass's four samples and fit):
  - `a_squeezed_stripe_keeps_its_contrast`: 5 texels a pixel along u, v magnified 4x, a one-texel
    white stripe across v: inside it 0.9995 (round 3: 0.4146), beside it 0.
  - `an_oblique_squeeze_keeps_more_contrast`: the stripe's mean column peak 0.8876 against the exact
    box filter's 0.8683 (round 3: 0.4870).
  - `the_near_strip_is_unchanged`: three views within a texel a pixel (one rotated): 0 difference
    from round 3's filter.
  - `the_squeeze_hands_over_without_a_pop`: columns sweeping 0.6 to 40 texels a pixel (1.7 % a
    column), largest neighbour step 0.0139–0.0283 (round 3: 0.0117–0.0176).
  - `the_strips_interior_pixels_are_its_texels` still passes: 118,305 pixels, 0 off, worst 1.
- **Goldens re-blessed** (the intended look): `rayscrl-1000-smooth-320x180` (1.18 % of pixels
  past 3/255), `-180x320` (1.17 %), `rayscrl-1500.5-smooth-320x180` (1.85 %), `-180x320` (1.97 %):
  at 320 px the whole strip is squeezed, and the grip's bands and the small reflections come out
  crisper. The `2010` smooth goldens move by at most one pixel and were left as they were. No
  classic golden or classic code changed.
- **Frame time at 4K** (Dozen, `frame_time_at_4k`, two runs each): 16:9 smooth 3.78–3.83 ms before,
  4.07 ms after; 9:16 3.55–3.58 ms before, 3.83 ms after (+0.25–0.3 ms; budget 8 ms). Classic
  0.40 ms, unchanged.
- **4K stills, previous build against after** (`--at` 1400, 1540, 1610, 16:9): 0.10–0.15 % of
  pixels change by more than 3/255, all in the spheres' reflections; the direct far blade and the
  water reflection are byte-for-byte the same, already within a texel a pixel at 4K. At 9:16, tick
  1540: 0.17 %. Mean frame-to-frame change over ten 70 fps frames (9:16, from tick 1540): sphere rim
  2.198 → 2.235, upper sphere 0.968 → 1.013 (8-bit luma): no added shimmer to speak of.
- **Credit still:** `cargo run -p cred-stills --release` rewrites only `cred-15.png` (1,133 pixels
  past 3/255, worst 28: the flame's reflections in the spheres keep their texels); the other 20
  are byte-identical.

#### Left to the owner's eye

- The upper sphere's reflection (`sheet-small-3.png`, ticks 1400, 1540, 1610, 3x): the pommel's
  end and the blade's far end are blocks instead of a smear, the grip's twist reads.
- At the spheres' rims, where the reflection is squeezed hardest, the strip is now a dotted line
  of texels rather than a soft streak (`sheet-rim-916-1540.png`). It is what "as sharp as the
  geometry allows" gives there; in motion it measured no busier, but it is the place to look.
- The water reflection's thin waist (`sheet-farwater-1540.png`, lower half) is unchanged and
  still soft: the ripples bend the four samples' map so much that the fit's minor extent passes a
  texel, and it stays on the mips.
- Evidence in `~/.cache/srr-scratch/round5/rayscrl-aniso/`: `sheet-sphere-1540.png`,
  `sheet-small-{1400,1540,1610}.png`, `sheet-small-3.png`, `sheet-far-{1400,1540,1610}.png`,
  `sheet-water-{1400,1540,1610}.png`, `sheet-farwater-1540.png`, `sheet-rim-916-1540.png`,
  `golden-1000-cmp.png`, `golden-1500-cmp.png`, `sheet-cred-15.png`, `diffs.png` (where previous
  and after differ, ticks 1400, 1540, 1610); the frames in `prev-*` and `after-*`.

### Review of the follow-up: the water's waist (task polish-fix)

A reviewer read the water reflection's thin waist at tick 1540 as blur from the mips: the ripples
bend the four samples' fit, the fit's minor extent passes a texel, `km` hands the pixels to the
mips. The same was said of that reflection seen again in the upper sphere. The fix proposed was a
residual test on the fit. The follow-up's own last note above said the same.

**Rejected after measuring: no code changed.** Measured with a temporary debug build that wrote
each pixel's per-axis footprint `fw`, the fit's L and W, the fit's residual (the four samples'
checkerboard part) and `k`/`km` into the frame. The build was not committed; `target/release` is
back to the branch head's bytes.

- **The water waist at 4K never leaves round 3's single sharp box.**
  - Region: x 1700–2000, y 1300–1720 at 3840×2160, tick 1540, between the two highlight bands.
    It has 75,326 pixels with all four samples on the path; `k > 0` in none of them.
  - Footprint: `fw` at most 0.52 (u) and 0.63 (v) texels a pixel. The fit's L is at most 0.85 and
    its W at most 0.23. The residual is at most 0.001 texels a sample: the fit holds.
  - The rest of the water reflection is the same: k = 0 at ticks 1400 and 1610, and at
    2160×3840 tick 1540. The k > 0 pixels near the water lie outside the strip's texels.
  - So the waist is magnified, not squeezed. A texel there is about 5 pixels across and 11 to 20
    along the ripple. Row profiles are flat runs with one-pixel steps, for example y 1500:
    `11 11 53 53 53 53 53 25 11 … 38 44 44 44 14 53 53 53 53 53 53 38 11`.
  - It is byte-identical between the builds because that code path did not change this round.
  - The "grey smear bands with a soft orange streak" are the blade's near-equal greys and the
    grip's orange. The ripples draw each texel out into a long curved streak.
- **The water reflection seen again in the spheres** (the inner sphere inside the upper one;
  the reviewer's lower-left streak at about x 2615–2695, y 770–910):
  - 1,391 pixels pass a texel (k > 0). 1,179 of them are fully on the sharp taps along the
    major direction (km = 0). 212 blend part-way to the mips, with km at most 0.51.
  - Their residual is a median 0.0025 texels a sample, and above 0.05 in only 5 pixels. Their W
    is 1.0 to 1.4 texels: the pixel really does cover more than a texel in every direction.
  - Over the whole upper-sphere reflection (x 2100–3100, y 300–1000), 2,538 pixels blend to the
    mips at all. A residual above half of W picks 72 of them.
- **Why the residual test was not made:**
  - Where the residual is large, the four samples land on scattered texels. That pixel's own box
    filter is an average, so sharp taps there would only add sparkle.
  - Capping W by the smaller per-axis box changes nothing where the fit holds: each per-axis
    extent is at least about 0.94 W there.
- **What the owner sees:** the 4K water waist is unchanged and already as sharp as the strip's
  texels are drawn anywhere; its softness is the stretched texels' own shading. The small
  reflections-of-reflections soften only where a pixel spans more than a texel both ways.
- **Evidence** in `~/.cache/srr-scratch/round5/polish-fix/`:
  - `sheet-water-kmap-1540.png`: the frame | where k > 0 (red) or k = 0 (blue), 1:1.
  - `sheet-waist-4x-1540.png`: the waist, 4x nearest.
  - `sheet-inner-kmap-1540.png`: the inner sphere at 2x | its k map.
  - `kmap-sheet.png`: k > 0 in red at ticks 1400 and 1610 (16:9) and tick 1540 (9:16).
  - `w1400-zoom5.png`: the water reflection at tick 1400, 5x nearest.

## The credit stills, refreshed for this round's smooth looks (ruling R5-C1)

Not an owner's note: a consequence of the others. The credits' 21 pictures are stills of the
remaster (`tools/cred-stills`, ruling R4-C1), snapshots that go stale when a part's smooth look
changes. This round changed LNS&ZOOM's rotozoomer (R5-L1, slot 11), TUNNELI's portrait rings
(R5-T1, slot 05), RAYSCRL's sword (R5-R1, slot 15) and GLENZ's fall-in in tall frames (R5-G1,
slot 04).

### Found

`cargo run -p cred-stills --release` at the branch head (after R5-R1), on Dozen, rewrote 19 of
the 21 files byte for byte; only two differ:

- **cred-04 (GLENZ) and cred-05 (TUNNELI):** unchanged. The stills are rendered at 4:3, which R5-G1
  and R5-T1 leave byte-identical (their changes are for frames narrower than 4:3 and for portrait).
  Slot 05's soft closing needed no retuning.
- **cred-15 (RAYSCRL, tick 1020):** the sword is now its sharp pixels instead of round 4's
  xBRZ art. The moment and crop still make a good picture; kept at tick 1020.
- **cred-11 (LNS&ZOOM, tick 2561):** now the tilted floor. At 2561 the faces lie flat and sideways
  in the near foreground, half cut by the frame's bottom, and read as a floor of loaves rather
  than of faces.

### Changed

- **Slot 11 moved to tick 2667** (`tools/cred-stills/src/table.rs`): the faces stand upright in
  rows and recede to the horizon, the nearest looking at the viewer, the floor's grid reading
  as the original picture's field of faces laid down. Candidates rendered and compared: 2387 (one
  face close up; fails the share check at 65 % transparent against the original's 52 %), 2422, 2457
  (sideways faces), 2632, 2667, 2702 (all three rows-to-the-horizon; 2667 the most frontal).
  Transparent share 55.3 % (original background 52.0 %, limit 12 points). Mask unchanged (edge
  black): the black sky above the horizon goes, the dim haze at the horizon stays and fades into
  CRED's dark backdrop without a visible contour.
- **cred-15.png** re-made, same slot.
- `assets/art/README.md`'s slot table: slot 11's tick and both rows' notes.
- No CRED golden changed: the smooth goldens (ticks 50, 200, 330, 3417) show screens 0 and 9
  only; `cargo test -p credscrl` passes without a bless.

### Left to the owner's eye

- Slot 11's moment: 2667 against 2702 (the same floor 0.5 s later, faces a little smaller) is
  taste. Contact sheets in `~/.cache/srr-scratch/round5/cred-refresh/` (`cand.png`,
  `cand-stills.png`, `cred-11-in-cred.png`, `sheet-11.png`, `sheet-15.png`, `contact-after.png`).
