# Smooth and classic

Every part of the remaster is drawn in one of two styles. **Smooth**, the default, is the
remaster: the original's effects carried to any resolution and frame rate, with the liberties
this wiki describes. **Classic** is the original look: the 1993 demo's frames, with its pixels,
palette and arithmetic, shown on a modern screen. Both play the same demo to the same music; only
the pictures differ.

```sh
remastered                    # smooth
remastered --style classic    # classic
remastered --style classic --export classic.mp4 --size 1920x1080 --fps 60
```

The style is chosen on the command line, for the player and for exports alike
([`crates/srr-core/src/style.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-core/src/style.rs));
every part takes it when it is made
([`bins/remastered/src/registry.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/registry.rs)).

![TUNNELI at 3840x2160, a crop at real pixels: square grey blocks of the original's pixels on the left, small round anti-aliased points on the right](images/styles-tunneli-pair.png)

TUNNELI at 4K, a 430x360 crop at real pixels: classic's dots are the original's pixel cells;
smooth's are round points placed from the continuous formula, so they do not sit where classic's
do.

## What classic promises

Classic draws what the original draws. Each part keeps the original's screen, 320x200 or, in the
parts that used it, 320x400, its palette indices and its 6-bit palette, and computes them with the
original's integer arithmetic, as the [port](https://github.com/waffleking32/SecondRealityRust)
transcribes it. Most parts step on whole ticks of the original's 70.086 Hz clock, as the original
did; a few interpolate some motion between ticks (the ships of U2A and U2E, GLENZ's solids,
TUNNELI's rings and camera). In the pictures and the parts drawn on the original's grid, each
output pixel shows the original pixel under its centre, so the picture is the original's pixels
enlarged, without filtering. The polygon parts, U2A, U2E and GLENZ, draw the original's faces,
colours and painter's order at the output's own resolution with one sample a pixel, so their
edges are aliased in steps of one output pixel rather than in enlarged blocks.

Inside the original frame that is checked: tests compare most parts' classic frames with the
port's frames at sampled ticks, byte for byte or within 1/255
([How it is verified](How-it-is-verified)).

In the window, classic is shown without the output dither that smooth uses
([`bins/remastered/src/cli.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/cli.rs):
temporal for smooth, off for classic, unless `--dither` says otherwise), so its pixels stay
exactly the original's colours.

## Classic outside the original frame

A 16:9 or 9:16 frame shows more than the original's 4:3 screen had. The remaster never stretches
the picture to fill it ([Any screen shape](Any-screen-shape)), so classic, too, needs something
to draw in the margins. The rule is that the original region stays exactly the original, and the
margins continue it in the original's own terms. Each part decides what that means:

- **The picture's edge continued.** LNS&ZOOM's classic shows, outside the frame, the face's
  painted edge: each cell outside takes the cell clamped to the painted bounds, x 47-282 and
  y 6-189
  ([`effects/lnszoom/src/classic.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/lnszoom/src/classic.rs)).
  TECHNO's troll repeats the picture's top and bottom rows above and below it in a tall frame.
- **The scene continued.** RAYSCRL's classic fills the margins from the model of the 1993 scene
  that smooth ray-traces, quantised to the picture's own palette entries and dithered in its
  checker pattern, so no seam shows where the original picture ends
  ([`effects/rayscrl/src/grid.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/rayscrl/src/grid.rs)).
  DDSTARS continues its star field with tiled copies, drawn only into cells outside the original
  region.
- **A background without the action.** MNTSCRL's classic continues the sky and leaves as smooth
  does, mirrored, blurred and darkened, in the tick's integer palette, but keeps the lettering
  inside the frame, where the original's position lists put it.

![MNTSCRL at 16:9, classic on the left and smooth on the right, a yellow outline marking the 4:3 frame: in both the tree and sky continue past the 4:3 frame as a blurred mirror; in classic the lilac lettering stops at the frame's edge, in smooth it runs on](images/styles-mntscrl-pair.jpg)

MNTSCRL at 16:9; the outline is the original's 4:3 frame. Classic's lettering ends at the frame's
left edge; smooth's continues.

Some parts lay classic out differently from smooth in a portrait frame. Classic TUNNELI turns the
tunnel a quarter turn, so its ellipses' long axis runs down the tall screen; classic JPLOGO
stands the picture on the frame's bottom edge, as the original stands it on the screen's floor
([Any screen shape](Any-screen-shape) has both).

## What smooth may change

The brief for the remaster was that each effect should resemble its original, with creative
liberties allowed
([foundation spec §1](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md)).
In practice smooth changes how a picture is made, in four kinds of ways:

- **The same mathematics, continuous.** Where the original evaluated a formula on a 320x200
  grid at whole ticks, smooth evaluates it at every output pixel and at the exact time. PLZPART's
  plasma and TECHNO's rings are the original's formulas in real numbers; where the two styles
  can be compared, tests check that smooth lands on classic at whole ticks (for example
  `smooth_is_continuous_and_agrees_at_whole_ticks` in
  [`effects/techno/src/rings.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/techno/src/rings.rs)
  and `smooth_is_classic_unfloored_on_whole_ticks` in
  [`effects/logos/src/fade.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/logos/src/fade.rs)).
- **Finer rendering of the same thing.** Dots, stars and letters become anti-aliased shapes;
  polygons get a depth buffer and 4x multisampling; palettes, fades and fog lose their 6-bit
  steps ([Smooth gradients](Smooth-gradients)); hand-drawn pictures keep their pixels crisp at
  any size ([Sharp pixels](Sharp-pixels)) or are replaced by an upscale made offline
  ([Replacement art](Replacement-art)).
- **Scenes rebuilt.** Where the original showed a picture of something three-dimensional, smooth
  may build the thing: RAYSCRL's pool and spheres are ray-traced from the 1993 scene, ENDLOGO's
  painted nuts are ray-marched geometry, LNS&ZOOM's lens is a glass sphere.
- **More to see.** Wider and taller frames are composed, not cropped or stretched: U2E's city
  gains a road plane and a night sky beyond the original's buildings, 3DSINFLD a night sky over
  its terrain, CRED and JPLOGO an ambient backdrop.

Some things are deliberately kept as the original has them, even in smooth. RAYSCRL's sword is
drawn as its own square pixels. U2A and U2E keep the original projection's vertical stretch of
about 5%, so the picture matches the original's frame. PAM's explosion keeps its own frames,
filtered, rather than an upscale. Each part's page says what was kept and why.

## What smooth never changes

- **The timing.** Both styles play the same sequence
  ([`bins/remastered/src/sequence.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/sequence.rs)):
  the same parts, starting on the same ticks, cut or held in the same places. Within a part,
  every event stays on the original's tick; cues are kept as integer ticks of 70.086 Hz.
- **The music.** The two modules play through the port's player at 48 kHz, unchanged, and
  nothing in the music depends on the style.
- **The choreography.** Where things are and how they move is the original's: the same paths,
  camera flights, model poses and replays of the original's simulations, read by both styles.
  MINVBALL's balls, for example, come from one replay of the port's simulation that classic
  draws as the original's sprites and smooth as lit spheres
  ([`effects/minvball/src/lib.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/minvball/src/lib.rs)).

## In the code

- The style: [`crates/srr-core/src/style.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-core/src/style.rs);
  each part's crate under
  [`effects/`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects)
  branches on it.
- The design documents of the parts (all but PLZPART's, which describes its styles inline) have
  a table, "The styles, side by side", that lists what each style does
  ([`docs/superpowers/specs/`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/docs/superpowers/specs)).
