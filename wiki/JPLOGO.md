# JPLOGO: the jelly in continuous time

JPLOGO is the jelly picture: a tall painting of an armoured rider on a white horse drops in from
the top, hits the floor and wobbles like jelly, squashing and bulging, springing up, stretching
thin, and settling. It starts at 7:52 in the remaster's run and lasts 11.2 seconds, 785 ticks.
The settled picture stays on screen when [U2E](U2E#the-opening) starts, which whitens it through
the palette into the white column its city flight grows from, drawing it with JPLOGO's own code.
The original scrolls the screen for the drop and redraws the picture row by row at a width that
follows a spring simulation; the port's
[JPLOGO page](https://github.com/waffleking32/SecondRealityRust/wiki/JPLOGO) explains how.

What the remaster changes:

- The drop and the spring are continuous: the picture's rows and widths are real numbers, not
  whole rows and even column counts.
- The jelly's curved sides are anti-aliased, and the painting inside is a learned upscale made
  offline, drawn filtered ([Replacement art](Replacement-art)).
- The black stage around the jelly becomes a dim, blurred backdrop made from the painting.
- In a portrait frame, smooth centres the settled picture; classic keeps it on the floor at the
  bottom edge.

![JPLOGO at 16:9 at tick 100, the jelly bulging after its landing, classic on the left and smooth on the right: the same bulging painting; classic on black, smooth on a dark grey blurred backdrop](images/jplogo-frame-pair.jpg)

Tick 100, classic and smooth, scaled down.

## The drop and the spring

The original's motion is all integers. The drop is 83 hardware scrolls that land on whole rows.
The spring is computed once, 200 steps of top and bottom positions, and each tick's rows come
from a table that interpolates it in thirds, so each spring step is held for two of the table's
entries. Each row then picks a source row by integer division and a width rounded down to an even
number of columns. At 4K a row of the 400-line screen is 5.4 output pixels tall and two columns
are 18 pixels wide, so the jelly's sides move in visible steps.

Smooth evaluates the same motion as functions of time:

- the drop is the closed form of the scroll loop,
  `s(t) = max(0, (25600 - 64t - 3t(t - 1)) / 64)` rows, landing at about tick 83;
- the spring's top and bottom are linear through its 200 steps at `f/4`, with `f = t - 84`, in
  sixteenths of a row and not truncated, which drops the held entries at a cost of at most one
  tick of phase;
- each output row maps to a real source row `v = (r - y1)·400/(y2 - y1)`, and the bulge is the
  original's width formula without rounding,
  `a(v) = 184 + 256·sin(2π·v·32/25/1024)·xsc/64`, with `xsc = (400 - (y2 - y1))/8`.

Smooth comes to rest at tick 464, one tick after classic's 463, because of the spring's last
step; a test asserts it.

## Edges and pixels

![The jelly's right side at 4K, real pixels, at tick 100: on the left a white border running down in steps of several pixels against black; on the right a smoothly curved, anti-aliased white border against the dark grey backdrop](images/jplogo-edge-pair.png)

Tick 100 at 3840x2160, a crop at real pixels.

Smooth takes 4 samples a pixel on a rotated grid and tests each against the jelly's silhouette,
`y1 ≤ r < y2` and `|x - 160.5| < (a + 1)/2`, so its curved sides, top and bottom are
anti-aliased against the stage.

Inside, since 2026-12-02, the painting is a learned upscale (`assets/art/jplogo.png`, 1280 x
1600, four times the picture), the look the owner chose from six: the painting alone, its edge
columns repeated so the model sees no black or white border, its pixels made square, enlarged
four times by the Real-ESRGAN model `realesr-animevideov3` and brought back to the picture's
shape with a Lanczos filter. Only the painting is the model's: the white frame lines on either
side of it, the black beyond and a small mark are the original's own pixels, enlarged by nearest
neighbour, so the strip the jelly shows (the painting and its two white lines) lines up with the
original's to the pixel and its white lines are pure white, crisp up to the anti-aliased side.
A test checks every one of those texels, and that the painting is registered to the original's
pixels with its mean level within 3/255.

The jelly's map is curved: each of the 4 samples reads the art with the filter at a level of
detail that rises where a squash shrinks the painting, so the squashed painting uses the art's
mipmaps instead of aliasing; the samples near the left white line stay far enough inside it that
the filter never reads the black beside it. Without the file the painting would be drawn as
[sharp pixels](Sharp-pixels), as it was until 2026-12-02.

![The rider's face at 4K, real pixels, at tick 100: on the left the painting's pixels in rows of uneven height; on the right the face drawn smoothly from the learned upscale, stretched by the bulge](images/jplogo-face-pair.jpg)

Tick 100 at 3840x2160, a crop at real pixels.

The original redraws a row only when its source row or width changed since it last drew it, even
if it was cleared in between; this leaves stale rows in 84 of its frames, up to 925 pixels at
tick 210. Classic keeps it. Smooth draws every row every frame.

## The backdrop

In 16:9 the jelly leaves black bands of about 28% of the width on each side, and at 9:16 a black
stage covers up to 44% of the height. The remaster does not show bars, so smooth puts a dim
backdrop behind the jelly, made from the painting itself:

- the painting's original pixels in linear light (the upscale's mean differs by about 2/255,
  which a blur this wide and a gain of 0.2 do not show), reduced to half size and blurred with a
  Gaussian of 16 of its pixels (`srr-picture`'s `stage.rs`: `LEVEL = 1`, `SIGMA = 16`), built once on the CPU, since
  smooth's painting never changes colour;
- per pixel, stretched through the jelly's current mapping about its centre, by the least factor
  that makes it cover the output, so it follows the jelly's rows, bulge and fall;
- kept at 0.7 of its saturation and 0.2 of its display brightness (`SATURATION`, `GAIN`), a dark
  grey field with the hair's warm glow above the jelly in a tall frame;
- during the drop, scaled by the square root of the share of the picture already on screen, so
  it rises from black with the painting.

Nothing inside the silhouette changes. A test checks held frames at 16:9 and 9:16 for any
full-width or full-height band of near-black. Classic keeps the original's black stage.

## Wide and tall screens

The picture is fitted by height in every frame no taller than it is wide, so 4:3 and 16:9 show
the original's 400 rows with the floor at the bottom edge; while the jelly's top flies above the
screen after the landing, it leaves the frame, as in the original. A portrait frame is fitted by
width, 240 units, enough for the widest bulge, and is taller than the picture:

- classic stands the picture on the bottom edge, the floor, so 9:16 shows 311 rows above it;
- smooth centres the settled picture, so 9:16 shows 155.6 rows above it and as many of stage
  below the floor, and the flight to 132 rows above the screen stays in view.

In both, the drop is scaled to the rows between the top edge and the floor, so the picture starts
wholly above the output and lands at the same tick. See [Any screen shape](Any-screen-shape).

<img src="images/jplogo-9x16-pair.jpg" width="300" alt="JPLOGO at 9:16, settled at tick 600, classic on the left and smooth on the right: classic's picture stands on the bottom edge under black; smooth's sits in the middle on a dark grey backdrop">

Tick 600 at 9:16, classic and smooth.

## Classic

Classic replays the original's drop and its row drawing once, on the CPU, including the stale
rows, into a table of what each screen row shows at each tick, and the shader reads the painting
through it with the original palette. At 4:3 its index frame hashes to the port's dumps at 13
ticks from 0 to 635, and a GPU test checks every cell's centre at 1600x1200 at ticks 235 and 435.
For a tall frame the replay also marches 160 rows above the original screen with the same rules,
so the flight shows there; the original's 400 rows are unchanged.

## In the code

- [`effects/logos`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/logos)
  holds BEGLOGO, JPLOGO and ENDLOGO: the spring and classic's row replay (`jelly.rs`), the
  continuous state (`timeline.rs`), the backdrop (`backdrop.rs`, with
  [`crates/srr-picture/src/stage.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/src/stage.rs)),
  and the shader
  ([`logos.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/src/logos.wgsl):
  `jelly_classic`, `jelly_smooth`, `backdrop`); `jelly_picture.rs` draws the settled picture
  for U2E's opening, whitened, with the same pass.
- The design:
  [`2026-11-02-remastered-logos-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-logos-design.md)
  (§3.3, §4.1 and §4.5, rulings in §7), the notes in
  [`rulings/2026-11-02-logos.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-logos.md),
  the art ([`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md),
  ruling LG-A1), and the jelly's sampling in
  [`2026-11-13-sharp-pixels-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-13-sharp-pixels-design.md)
  §4.2.
