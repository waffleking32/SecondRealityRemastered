# Any screen shape

The original demo has one screen: 320x200 pixels, or 320x400 in some parts, shown on a 4:3
monitor, so its pixels are not square. The remaster renders at whatever size it is given, from a
4:3 window to a 21:9 ultrawide or a 9:16 phone held upright. It never stretches or squeezes the
picture, and in every shape it shows all that the original frame shows, at most less a black
border, with one exception explained below (TUNNELI's smooth portrait). Each part is laid out for
the shape it is given. This page explains the rules all parts share and the layouts some parts
were given for tall frames.

![RAYSCRL at 21:9 in smooth, a yellow outline marking where the original's 4:3 frame lies: the ray-traced pool and spheres continue on both sides](images/shape-rayscrl-21x9.jpg)

RAYSCRL at 2520x1080 (21:9). The outline is the original's 4:3 frame; everything outside it is
the same ray-traced scene, seen with a wider field of view.

## Reference units

All layout is done in square **reference units**: the original's 4:3 screen is 320 x 240 units
(`SCREEN_W`, `SCREEN_H` in
[`crates/srr-core/src/framing.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-core/src/framing.rs)).
A pixel is one unit wide, so a row of the 200-line mode is `ROW_200 = 1.2` units tall and a line
of the 400-line mode `ROW_400 = 0.6`. A circle in these units is a circle on the original's
monitor, and it stays one on any output, because the output's pixels are square too.

## The rule: fit the original inside

The output frame is described by `Framing`, its size in pixels. Its main helper finds the
smallest extent, in reference units, that contains a reference rectangle at the output's aspect:

```rust
pub fn fit_inside(&self, ref_w: f64, ref_h: f64) -> (f64, f64) {
    let a = self.aspect();
    if a >= ref_w / ref_h { (ref_h * a, ref_h) } else { (ref_w, ref_w / a) }
}
```

Most parts call `fit_inside(320.0, 240.0)` and centre the result on the original's centre. Then
the original frame is always wholly on screen, as large as it can be, and the output adds to it:

| output | extent in units | what is added |
|---|---|---|
| 4:3 | 320 x 240 | nothing: the original frame exactly |
| 16:9 | 426.7 x 240 | 53.3 units at each side |
| 21:9 (2520x1080) | 560 x 240 | 120 units at each side |
| 9:16 | 320 x 568.9 | 164.4 units above and below: rows -137 to 337 of the 200-row screen |

Some parts fit something else. ALKU, U2A, PAM and U2E draw a band of the screen, rows 25-174
of 200 (lines 50-349 of ALKU's 400), which is 320 x 180 units, exactly 16:9; they call
`fit_inside(320.0, 180.0)`, so 16:9 shows exactly the band, 4:3 the original's whole screen, and
9:16 adds 194.4 units above and below it
([`effects/landscape/src/lib.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/landscape/src/lib.rs)
`band_transform`). A part that shows one picture with a black border fits the painted area only:
TECHNO's troll fits its painted columns 44-276 (233 units) and ENDLOGO its columns 12-305, and
CRED and ENDSCRL fit the area their text's ink covers.

## What the margins show

In smooth, nothing in the margins is stretched from the original frame. Each part fills them
from its own model of what lies there:

- **Formulas that are defined everywhere** simply continue: PLZPART's plasma, TECHNO's rings and
  bars and LNS&ZOOM's rotozoomer are evaluated at every output pixel, so a wider frame shows more
  of the same field.
- **Dots the original clipped** come back: TUNNELI's near rings reach up to about 243 units
  either side of the centre, so a wide frame shows their dots past the 4:3 screen's edge
  ([TUNNELI](TUNNELI)).
- **3D scenes** widen the field of view of the original camera: U2A and U2E keep the original's
  projection and simply see more of the scene, U2E with a road plane and a night sky where the
  original's city ends; RAYSCRL's ray tracer and 3DSINFLD's terrain do the same.
- **Pictures** that the original painted to the screen's edge are continued: ALKU's landscape by
  more sky above and more ice below; MNTSCRL's tree and sky by a mirror image that blurs and
  darkens with distance from the frame.
- **Pictures inside a black border** are handled one of two ways in smooth. TECHNO's troll (and
  PANICEND, which collapses it) is shown whole on a stage, where the original shows black: the
  picture's own light, blurred and darkened ([Sharp pixels](Sharp-pixels)). LNS&ZOOM's face is
  shown whole with its black border, on the same black beyond it.
- **Star fields** are tiled: DDSTARS draws copies of its field, 1024 units apart in the star
  field's own coordinates, so the margins are as dense as the centre.

<img src="images/shape-alku-9x16.jpg" width="270" alt="ALKU at 9:16 in smooth: the credit text over a tall starry sky, the landscape band below it, and the ice continued toward the viewer">

ALKU at 9:16: the credits stay on their original lines, the sky continues above the band and the
ice below it.

## Tall frames

A 9:16 frame is the hardest case: a demo composed for a wide screen gets more than twice the
height and keeps its width. Fitting inside always works, but for some parts the centred result
left large empty areas, or cut a moving object in an awkward place. Those parts have a portrait
layout of their own. Most change only where the original frame sits in the output, and it stays
on screen whole; where a part changes more, the item says so.

<img src="images/shape-mntscrl-9x16.jpg" width="270" alt="MNTSCRL at 9:16 in smooth: a dark night sky fills the top, the tree and the lilac lettering stand at the bottom of the screen">
<img src="images/shape-rayscrl-9x16.jpg" width="270" alt="RAYSCRL at 9:16 in smooth: the pool fills the screen from the far water at the top to the near water at the bottom, the sword and the two spheres in the upper half">
<img src="images/shape-techno-troll-9x16.jpg" width="270" alt="TECHNO's troll at 9:16 in smooth: the painting spans the screen's width, with its blurred light around it above and below">

MNTSCRL, RAYSCRL and TECHNO's troll at 9:16.

- **MNTSCRL** stands its frame on the bottom of the screen and continues the night sky above it.
  How far it moves is a share `a` of the extra height, a smoothstep of the height-to-width ratio
  from 1 (square, `a = 0`, centred) to 4/3 (3:4, `a = 1`, on the bottom), so every shape between
  is a continuous mix and nothing up to square changes (`portrait_anchor` in
  [`effects/mntscrl/src/pass.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/mntscrl/src/pass.rs)).
- **RAYSCRL** keeps its columns centred and its rows centred unless that would show rows above
  the highest row in which the scene is still visible; then the top sits at that row and the rest
  goes below. That row is computed from the scene model, not set by hand: row -66, the far edge
  of the water. 9:16 shows rows -66 to 408, the lit near water filling the bottom
  ([`effects/rayscrl/src/grid.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/rayscrl/src/grid.rs)
  `top_row`, `place`).
- **TECHNO's troll** is fitted to its painted columns, so at 9:16 the painting spans the width
  exactly, 320/233 = 1.3734 times its 4:3 size, centred on its own centre. A helper,
  `slide_centre`, keeps the picture on the original's centre x = 160 while the output still shows
  all its painted columns, and slides it toward their middle when it does not:

  ```rust
  pub fn slide_centre(centre: f64, painted: (f64, f64), ew: f64) -> f64 {
      centre.max(painted.1 - ew / 2.0).min(painted.0 + ew / 2.0)
  }
  ```

  Classic ENDLOGO's picture follows the same rule; PANICEND collapses the troll from where
  TECHNO left it.
- **JPLOGO** in smooth centres the settled picture, so the floor it lands on is mid-frame with as
  much stage below it as above, and at 9:16 the jelly's flight above row 0 stays on screen. Classic
  stands the picture on the frame's bottom edge, as the original stands it on the screen's floor
  ([`effects/logos/src/pass.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/src/pass.rs)
  `jp_frame`).
- **GLENZ** in a frame narrower than 4:3 shows space above row 0, where the original's first
  solid starts its fall. Smooth drops it instead from just above the frame's top edge, with a
  constant acceleration chosen so that it meets the original's path before the first bounce at
  the original's moment and speed; from there on everything is the original's
  ([`effects/glenz/src/entry.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/glenz/src/entry.rs)).
- **LNS&ZOOM's** tilted floor puts its horizon 5% of the height below the top in landscape and
  28% in a tall frame, easing between height-to-width ratios 0.75 and 1.5
  ([`effects/lnszoom/src/tilt.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/lnszoom/src/tilt.rs)
  `horizon_fraction`).
- **ENDSCRL** keeps its bottom edge at the original's row 400 and scrolls at a rate fitted to the
  frame's height, `(H + last - 1) / (last + 400 - 1)` for an output `H` rows tall and the text's
  last ink row `last`, so the last line leaves the top on the original's tick in every shape
  ([`effects/credscrl/src/endscrl.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/credscrl/src/endscrl.rs)
  `rate`; 1.0438 at 9:16).

### TUNNELI: one ring shape in every frame

![TUNNELI at 9:16, classic on the left and smooth on the right: classic's tunnel is turned a quarter turn, its rings taller than wide; smooth's rings are upright and wider than tall](images/shape-tunneli-9x16-pair.jpg)

TUNNELI at 9:16, classic and smooth. The original's rings are ellipses 1.417 times wider than tall.
Classic turns the whole tunnel a quarter turn clockwise in a portrait frame; the path's larger
wander, the vertical one, then crosses the screen's narrow axis, as it does in landscape. Smooth
keeps the tunnel upright, with one scale for both axes, so the rings have the same shape in every
frame: its portrait extent is the square frame's height, `SMOOTH_PORTRAIT_H = 320` units, and
`320 * w / h` wide, so the framing meets the landscape one at 1:1 (`view_transform` in
[`effects/tunneli/src/pass.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/tunneli/src/pass.rs)).
So at 9:16 smooth shows less than the original's width, 180 x 320 units: when the path bends far,
the tunnel's mouth runs off the side. Showing the area of the 16:9 frame instead, 240 x 427 units,
would cut fewer of the far dots but leave about 13% of the height unlit at the top and at the bottom
([TUNNELI spec §4.4](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-tunneli-design.md)).

### Transitions turned on their side

TECHNO's four wipes clear the screen in four columns, each falling from the top; U2E's intro
starts from a column (which grows out of JPLOGO's whitened picture, [U2E](U2E#the-opening)). In a tall frame, four columns a quarter of a narrow width each look like stripes. Smooth
lays such a transition out on the frame lying on its side and shows it turned a quarter turn
clockwise: the columns become four strips across the frame, the first at the top, and what fell
down a column now runs from right to left. Only the geometry turns; the timing is the same, and
the picture that is revealed stays upright. Classic keeps the columns in every shape.

<img src="images/shape-techno-wipe-9x16.jpg" width="270" alt="TECHNO's first wipe at 9:16 in smooth: the top quarter of the frame is being cleared to black from the right edge, the rest still light blue">

The rule lives in one place, `StripLayout`
([`crates/srr-core/src/framing.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-core/src/framing.rs)),
which maps an output pixel into the turned layout:

```rust
pub fn place(&self, x: f64, y: f64) -> (f64, f64) {
    if self.turned { (y, f64::from(self.frame.height) - x) } else { (x, y) }
}
```

`turned` is true for a smooth frame one pixel taller than wide or more.

## Very wide and very tall frames

Parts that draw classic on a grid of the original's cells make a texture covering the output.
Past the GPU's largest texture side, `middle_cells` keeps the middle cells of the grid; only
frames wider or taller than about 50:1 lose any. An export at a size beyond what the GPU can
render is refused before anything is written.

## Choosing the shape

- **In a window** the shape is the window's: 16:9 by default, `--aspect W:H` for another, and the
  parts lay themselves out again whenever the window is resized.
- **Fullscreen**, the default, fills the display in its own shape. With `--aspect`, the picture
  is the largest rectangle of that shape that fits the display, centred, with black bars around
  it; the part is rendered at that rectangle's size and drawn into it one to one, never scaled
  (`picture_rect` in
  [`bins/remastered/src/app.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/app.rs)).
  So `--aspect 9:16` on a landscape monitor plays the portrait demo between two bars.
- **Exports** take `--size WxH`, any size the GPU can render: `--size 2160x3840` is the portrait
  demo at 4K.

```sh
remastered --windowed --aspect 21:9
remastered --aspect 9:16
remastered --export portrait.mp4 --size 2160x3840 --fps 60
```
