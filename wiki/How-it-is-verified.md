# How it is verified

The remaster makes two different promises, and they are checked differently. Classic promises to
be the original, so it is compared with a reference that is known to be the original. Smooth
promises to be the same demo, better drawn, which no reference can define; its checks pin down
what it must keep (the timing, the music, the layout rules, what agrees with classic) and catch
any change of look that was not meant. This page describes the layers, from the reference to the
CI runner, and ends with what is not covered.

## The reference: the port

The remaster does not compare itself with the 1993 binary directly. It compares itself with the
[faithful CPU port](https://github.com/waffleking32/SecondRealityRust), which reproduces the
original's frames and is checked against the original release running in an emulator, frame by
frame (the port's [How it is verified](https://github.com/waffleking32/SecondRealityRust/wiki/How-it-is-verified)
describes how). The remaster depends on a fixed tag of the port, and its code may adapt the port's;
each adapted file names the port file it comes from. Where a test of the remaster disagrees with
the port, the port wins; where the port disagrees with the original source or binary, the
original wins
([`CLAUDE.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/CLAUDE.md)).

## Classic against the port

Most parts' classic style has a CPU side: the original's frame as palette indices, computed with
the original's integer arithmetic, adapted from the port. That CPU frame, or for the rest the
pieces the frame is made of, is checked against the port in one of two ways:

- **By hash.** Tests compute the frame at sampled ticks and compare its SHA-256 with the hash of
  the port's own dump of that frame (for example
  `secondreality --part u2e --headless --no-audio --dump-frames ...`, in
  [`effects/u2e/tests/port_oracle.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/u2e/tests/port_oracle.rs)).
  Tests of this kind (named like `classic_frames_hash_to_the_ports`) exist for ALKU, U2A, PAM,
  the three logos, TECHNO's rings, PANICEND, MNTSCRL, LNS&ZOOM, MINVBALL, RAYSCRL, 3DSINFLD, U2E,
  CRED, ENDSCRL and DDSTARS. Two openings that inherit the previous part's screen, GLENZ's and
  U2E's, are checked against the port's whole-demo run (`--block 2`, `--block 3`), where that
  screen is on display.
- **By its pieces.** For other parts the tests compare what the frame is made of: GLENZ's matrix
  words, timeline, per-frame palette bases and the solid's projected extent at one frame,
  PLZPART's camera spline, TUNNELI's rings at whole
  ticks, TECHNO's bar layers and coverage counts, and, for every part, the decoded data
  (`the_pictures_are_the_ports`, `the_assets_are_the_ports`, ...).

Then the GPU's classic is checked against the CPU frame. Typical forms: at an output size where
each original pixel is a whole block, the colour at each block's centre and corners must be the
CPU frame's (TUNNELI's `classic_at_4_3_is_the_ports_grid` checks every cell at 1600x1200, where a
cell is 5x6 output pixels); for ALKU and PAM, the GPU's frame on the original's own grid must
match the CPU reference within 1/255 in every pixel. U2A's landscape hold is held the same way;
its frames with ships are held to a pinned share of differing pixels (at most 2%), because the
original truncates vertices and quantises its Gouraud colours in ways a GPU rasteriser does not
repeat pixel for pixel ([U2A](U2A#classic)).

## Golden images

Every part is also rendered at chosen ticks, in both styles, in one landscape and one portrait
frame, `SHAPES = [(320, 180), (180, 320)]` (TUNNELI adds two smooth frames at 320x240), and
compared with a PNG in
[`tests/golden/`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/tests/golden)
([`crates/srr-gpu/src/golden.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-gpu/src/golden.rs)).
A frame passes when at most 0.5% of its pixels (`PIXEL_SHARE_PER_MILLE = 5`) differ from the
golden by more than 3/255 (`CHANNEL_TOLERANCE = 3`) in any channel, which leaves room for the
small differences between GPUs and drivers in rasterisation and arithmetic. On a failure the
test writes the frame it got to the system's temporary directory. After an intended change of
look, `SRR_BLESS=1 cargo test -p CRATE` rewrites that crate's goldens.

The goldens are rendered through the same path as the player and the export: the part's pass,
into a 4-sample target, through the output pass, read back. They test that nothing changed, not
that the picture is right: whether a smooth frame looks right was decided by eye when it was
blessed.

## Checks without a golden

Many tests check a property rather than a picture, so they hold at any size and do not need
blessing. Examples:

- smooth agrees with classic at whole ticks where both compute the same quantity
  (`smooth_is_continuous_and_agrees_at_whole_ticks` for TECHNO's rings,
  `smooth_is_classic_unfloored_on_whole_ticks` for the logos' fades);
- the layout rules: the portrait wipe starts with a strip at the top, the erase reaches the bottom
  in a tall GLENZ frame, TUNNELI's smooth portrait is upright with one scale for both axes, the
  letterboxed picture is the part rendered at the rectangle's size;
- black where the original is black, and white where it is white;
- the demo's sequence: the parts tile the run with no gaps, each part's length is its effect's
  duration, the cuts and holds are the ones the music asks for
  ([`bins/remastered/src/sequence.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/sequence.rs));
- the music: each part's music starts on the song position the port gives it; the live player's
  samples are the export's, sample for sample; a part's exported audio is pinned by hash; and in
  an exported video the decoded sound lines up with the frames at a lag of 0 samples
  ([`bins/remastered/tests/export.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/tests/export.rs));
- exports are deterministic: the same command writes the same frames;
- a part made ready on the preload worker renders byte for byte as a freshly made one.

## Continuous integration

Every push to `main` and every pull request runs the
[*Build* workflow](https://github.com/waffleking32/SecondRealityRemastered/blob/main/.github/workflows/build.yml)
on Linux, Windows and macOS: formatting, `clippy` with warnings as errors (in debug and release),
and the whole test suite. The GPU tests need a GPU, and CI runners have none, so on Linux they
run on lavapipe, Mesa's software Vulkan driver, and must run (`SRR_REQUIRE_GPU=1` turns a missing
adapter into a failure). On Windows and macOS a GPU test without an adapter prints
`skipped: no adapter` and passes. The goldens match lavapipe from Mesa 26, which CI installs from
a PPA; Ubuntu 24.04's own Mesa 25.2 rasterises MNTSCRL's smooth lettering differently, on 0.8%
of its pixels, past the goldens' tolerance.

## What is not covered

- **The look of smooth.** No test can say that a smooth frame is good; the goldens only hold it
  where it was approved. The design documents record what was decided and why.
- **Most sizes.** Goldens are 320x180 and 180x320 (TUNNELI adds two at 4:3). Larger sizes are
  covered by the property checks and by the fact that every part is a function of the frame size,
  not by pictures.
- **Classic where there is no hash.** GLENZ (after its opening, which is checked against the
  port's whole-demo frames), PLZPART and TUNNELI are checked by their pieces and their goldens,
  not against whole frames of the port.
- **Classic outside the original frame.** The margins of a wide or tall classic frame have no
  original to compare with; they are held by goldens.
- **Real time.** Frame rates, the live audio device, presentation and fullscreen on real
  displays are not tested in CI; the timing logic behind them (the clock, the sequence, the
  letterbox rectangle, the choice of surface format) is.
- **Other GPUs.** CI renders on one software driver. Run locally, the same tests use whatever
  GPU the machine has.
