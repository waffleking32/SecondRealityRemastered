# Rulings made in review round 3 (2026-11-19)

The user watched every section of the Windows build in the smooth style at 16:9 and 9:16 and wrote
notes per section, ending: "Please use your judgment to propose and implement a fix." One section
below per note: the note verbatim, what was found, what was changed, what was deliberately not
changed, and what is left to the user's eye. Classic is byte-identical throughout unless a section
says otherwise. Measurements are of `--frames` exports (never dithered) on Dozen, an RTX 3090.

## TUNNELI: "Dots are too big."

### Found

- The smooth dot was a disc larger than the original's pixel. `effects/tunneli/src/dots.rs:80`
  (before) gave it the diameter `1.2 · √(z(d) / z(80))` reference units, 1.2 at the far end and
  2.31 at d = 6, where one unit is an original pixel's width and the original's dot is one pixel,
  1 × 1.2 units. Measured in exported frames (the width at half the peak, in linear light, of
  isolated dots at the model's centres; near = the rings at d 5.6 and 6.6 of frame 21 at 5 fps,
  far = the lone ring at d 79.98 of frame 20 at 70 fps):

  | output | near, before | far, before | near, after | far, after |
  |---|---|---|---|---|
  | 3840×2160 | 20.4 – 21.0 px | 10.8 px | 5.1 – 5.2 px | 2.6 px |
  | 2160×3840 | 20.4 – 21.0 px | 10.8 px | 5.1 – 5.2 px | 2.6 px |
  | 1920×1080 | 10.2 – 10.5 px | 5.4 px | 2.5 – 2.6 px | 1.6 px (the floor; 1.35 unfloored) |

  At 4K the original pixel is a 9 × 10.8 px block, so the far dot was as large as the pixel it
  replaced and the near dot twice that.
- The frame's mean linear light (frame 21, 3840×2160): classic 0.0090, smooth before 0.0186
  (twice classic), smooth after 0.0022.

### Changed

- Ruling: the diameter is `0.3 · √(z(d) / z(80))` units (`DOT_DIAMETER_FAR`, `smooth_diameter` in
  `effects/tunneli/src/dots.rs`): 0.3 at the far end, 0.58 at d = 6, 0.59 at the camera, a quarter
  of what it was and at every depth well under the original pixel. 0.3 is a quarter of the
  original pixel's height; it puts the far dot at 2.7 output pixels at 4K and at 1.35 at 1080p,
  just under the floor below. The square-root growth with nearness is kept as it was — cost if
  wrong: one constant.
- Ruling: the floor is 1.5 output pixels (`FLOOR_DIAMETER_PX` in `tunneli.wgsl`; it was a radius of
  0.7, written inline). A narrower dot is drawn 1.5 pixels across with its alpha scaled by the
  area ratio, so it keeps its light and not its size. 1.5 is the smallest diameter at which the
  one-pixel coverage ramp holds a moving point steady: over all positions on the pixel grid the
  summed coverage is 1.94 to 2.17 pixel areas (±6%) and the brightest pixel is covered by at least
  0.54; at 1.0 these are ±10% and 0.29 — cost if wrong: one constant.
- Ruling: a linear gain `(D(5) / D(d))² = z(5) / z(d)` on the colour (`smooth_gain`; 1 at the
  camera, 3.89 at the far end), a new instance field `Dot::gain`. A point this fine is seen by
  its light, colour × area, and the dot shrinks with depth; without the gain the far half of the
  tunnel would fall off faster than the original's fog. With it every dot gives the same share
  (0.23) of the light of the original's pixel of the same grey, so the fog and the 8-bright,
  8-dim bands keep the original's ratios. The brightest gained colour is 0.979 (a bright ring at
  d = 13.9): nothing clips. Tried without the gain in a prototype: the far wall was markedly
  fainter (mean light 0.0012 against 0.0022) — cost if wrong: set the gain to 1.
- The mean light does not depend on the output size beyond the coverage ramp's own excess:
  3840×2160 0.00223, 2160×3840 0.00223, 1920×1080 0.00238, 1280×720 0.00250 (frame 21).
- Tests (all failed before for the reason they name): the diameter at d = 80, 40 and 5 and its
  bounds; `gain · diameter²` constant and the brightest gained colour; on the GPU, the measured
  diameter of a ring's dots at 1600×1200 (6.0 px before at d = 80, 1.5 px now), the floor (centre
  `(size/1.5)²`, four neighbours a quarter of it), the gain, and the full smooth tunnel lighting
  fewer than half the pixels classic lights (before: 217,481 against 117,720).
- Re-blessed: the eight `tunneli-*-smooth-*` goldens. Classic: the 30 frames of a 5 fps, 6 s
  export are byte-identical before and after at 3840×2160 and at 2160×3840.

### Deliberately not changed

- The overall light is not kept: it is a quarter of classic's and an eighth of what smooth had.
  A white point a quarter of a pixel's area cannot give a pixel's light, and brightening the far
  dots further (full compensation against the original pixel) clips every bright ring nearer
  than d ≈ 58 to white and erases the bands there.
- No glow, bloom or halo around the points (the spec's §4.6 excludes post effects).
- The one-pixel coverage ramp is the repo's convention (DDSTARS, MINVBALL) and is kept; it gives a
  small window up to 15% more light than a large one (12% at 1280×720 against 3840×2160).
- DDSTARS's comets are 0.74 to 0.94 units across; they drew no remark and are left alone.
- Positions, timing, the fades, the portrait rotation and classic.

### Left to the user's eye

- Whether 0.3 to 0.59 units (2.7 to 5.3 px at 4K) is the right fineness: `DOT_DIAMETER_FAR` is
  the one number, and the light scales with its square.
- Whether the darker, sparser tunnel that fine points give reads right in motion, and whether the
  far wall around the mouth, now thin spokes of faint points where classic has a grey haze, is
  enough.
