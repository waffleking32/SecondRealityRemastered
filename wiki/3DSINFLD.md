# 3DSINFLD: the height field as a mesh

3DSINFLD is the "3D sinus field": a low flight over rolling blue and cyan hills with dark
purple-red hollows, the camera swinging slowly left and right. The terrain rises into view from
the bottom of the screen and at the end sinks away until the screen is black. It starts at 7:23
in the remaster's run and is on screen for 28.9 seconds: its own 2,015 ticks, with its last,
black frame held 11 ticks until [JPLOGO](JPLOGO) begins. The original marches a ray up each
screen column over two wave tables; how is on the port's
[3DSINFLD page](https://github.com/waffleking32/SecondRealityRust/wiki/3DSINFLD).

What the remaster changes:

- Smooth draws the same landscape as a 3D mesh, depth-tested and multisampled, through the same
  camera as the original's march, instead of 2-pixel columns in whole rows.
- The heights are smoothed, so the random speckle of the original's tables is gone, and the
  colour and a gentle relief light are evaluated per pixel through a real-valued palette.
- The flight is continuous: the camera is the original's, replayed, and interpolated between its
  frames.
- The far edge fades out instead of ending in stairs, and the black sky becomes a dim night sky.
- Wide and tall screens show more terrain, more sky above and more foreground below.

![3DSINFLD at 16:9 at tick 1000, classic on the left and smooth on the right: the same hills and hollows; classic's are made of visible blocks under a black sky, smooth's are smooth shaded surfaces under a dark blue sky](images/sinfld-frame-pair.jpg)

Tick 1000, classic and smooth, scaled down.

## The landscape as a mesh

The original marches 160 screen columns, each 2 pixels wide, and paints whole rows up the
column as its ray advances, with a coarser stride past its 64th step. At 4K an original column is
18 output pixels wide and a row 10.8 tall: the hills become a mosaic of tall blocks, and their
outline against the sky a staircase.

The remaster first worked out what world the march describes. Its two tables are walked along
different directions, and that turns out to be a rigid camera flying over a fixed world, the
height being the sum of two corrugations crossing each other:

```
h(X, Y) = W1(P/2) + W2(Q/2),   P = X,   Q = -sin φ·X + cos φ·Y,   φ = 2π·177/1024
```

For every heading the part uses and every column, stepping that world from the camera reproduces
the march's own per-column steps within 2 bytes (a test checks it). The march's quirks are kept as
geometry: its slightly lowered rays become a ground that bends up with distance, `d(n)` height
units at depth n, and its `zwave` ripple is added at the same depth. The ground is then

```
Z = 15.36 · (h - 240 + zwave(j) + d(j))      j: the forward depth in steps of 160 bytes
```

seen through the march's pinhole, `x_ref = 161 + 320·L/F` and `row = 79.5 + shift - (320/1.2)·Z/F`.

Smooth draws that ground as a mesh anchored in the world: squares of 48 bytes, in instanced
patches of 32 x 32 quads, which the CPU picks to cover the view out to the far end. The vertex
shader reads the two tables for each vertex; the depth buffer and the 4 samples of the target
take care of overlapping hills and their edges (`sinfld.wgsl`, `world.rs`).

![A hillside at 4K, real pixels: on the left blocks 18 pixels wide in many shades of blue, speckled; on the right a smooth blue gradient](images/sinfld-hill-pair.png)

Tick 1000 at 3840x2160, a crop at real pixels.

## Smoother hills

The tables are not pure waves: one of them carries `rand()` roughness and a small noise ramp, and
the original samples that roughness as speckle. Drawn as a surface at 4K, it would be a field of
small bumps. Smooth averages each table over 256 words (`AVERAGE_WORDS`), circularly, and
interpolates linearly between words. The waves lose at most 2% of their height. This is a
deliberate departure: smooth's hills are a little cleaner than the original's.

## Colour and light

The original colours each pixel by its height and its distance, `((bx + 140 - j/8) & 0xFF) >> 1`,
an index into a palette ramp from the dark red hollows to the cyan crests. Smooth evaluates the
same formula at each fragment's own world point, with the continuous height and depth, and takes
a real index between two palette entries.

The palette is the original's formula with its five truncating divisions made real and centred
on what the truncation drops on average, so each entry stays within about 1.8 6-bit steps of the
original's. The original's ramps are stairs: over the entries the hills use, it has 14, 28 and
41 distinct levels of red, green and blue; smooth's has 57, 73 and 103. With a real index, the
stairs would otherwise show as contour bands on every slope. A GPU test reads a hillside down a
column and along a row and requires green and blue to pass through every 8-bit code between the
ends, never stepping back. See [Smooth gradients](Smooth-gradients) for the palette and the
output.

A gentle relief light comes from the tables' slopes, from up, to the left and behind the viewer:

```
colour · (0.6 + 0.4 · max(0, n·L) / L_up)      L = normalize(-0.4·right + 0.8·up - 0.45·forward)
```

so flat ground keeps exactly the palette's value. The slope is each smoothed table's mean slope
over the same 256 words, interpolated between words; the plain difference of neighbouring words
was tried first and showed streaks along the corrugations, because it is as rough as the raw
table.

## Continuous flight

The original's camera is built up render by render: a heading driven by a sine of a sine and
positions advanced by truncated integer steps, which over the part drift by about a third of a
hill. The remaster runs the port's loop once when the part is prepared, 1,006 renders, and keeps
each one's heading, position and rise. Classic shows them as the original does, a new picture
every 2 ticks. Smooth places each picture at the tick it first appears and interpolates the
heading, the position and the rise between neighbours; the heading is the full-precision
`rot/8` instead of the original's `rot >> 3`, which turns in steps of 1/1,024 of a turn.

## The far edge and the sky

![The far hills at 4K, real pixels: on the left blocky hills ending in a staircase against a black sky; on the right a smooth crest that darkens to a silhouette against a dark blue sky](images/sinfld-edge-pair.png)

Tick 1000 at 3840x2160, a crop at real pixels.

The original's march stops at step 192, so the farthest hills end in a hard, stepped edge.
Smooth fades the terrain to black over steps 168 to 192, `1 - smoothstep(168, 192, j)`, and
draws nothing beyond. Behind it, where the original is black, smooth paints a dim night sky: a
gradient from near-black at the top of the screen (6-bit (0, 0.25, 1)) to a faint deep blue
(6-bit (2, 3, 10)) at the horizon, falling off over about 45 of the original's rows. The sky
dims with the terrain's rise and sink, `max(0, 1 - sr/112)`, so it is black whenever the original
screen is. Against that glow the faded far crests read as a dark silhouette line.

## The black notch

![A near crest at 4K, real pixels, tick 1046: on the left a bright cyan hilltop with a black notch cut into its lower edge; on the right the same hilltop, smooth and unbroken](images/sinfld-wrap-pair.png)

Tick 1046 at 3840x2160, a crop at real pixels.

On the highest near crests the colour formula overflows its byte and wraps to palette entries
that are black: a black notch cut into the brightest hilltop, in five of the original's pictures
(ticks 1018 to 1051). Classic keeps it. Smooth clamps the index at entry 127, the brightest.

## Wide and tall screens

16:9 gains terrain at the sides, 9:16 sky above and foreground below; the original's 4:3 frame
stays in the middle of every shape. The rise and the sink are anchored to the bottom of the
output, `shift = sr·(B - 70)/130`, with B the output's bottom edge in the original's rows: at 4:3
and 16:9 this is the original exactly, and at 9:16 the terrain climbs over the whole taller
frame, its first pixels showing at tick 42 instead of 48 and the screen black from 1958 instead
of 1948 (classic, measured). See [Any screen shape](Any-screen-shape).

<img src="images/sinfld-9x16-pair.jpg" width="300" alt="3DSINFLD at 9:16 at tick 1000, classic on the left and smooth on the right: the horizon at the middle, black sky above in classic and a dark blue gradient in smooth, the hills filling the lower half">

Tick 1000 at 9:16, classic and smooth.

## Classic

Classic runs the original's fixed-point march on the CPU, step for step, one cell an original
column and row, and draws the cells through the original palette. At 4:3 its 320x200 index frame
hashes to the port's dumps at 8 ticks from 0 to 1,948, and on the GPU a test checks every cell's
centre at 1600x1200 at tick 500 against the CPU frame.

In a wider or taller output classic marches the extra columns the same way, and the extra rows
below the original's last row with a second march that starts lower, so the original region is
unchanged. The black notch is kept only inside that region: in the extra rows and columns a
wrapped cell takes entry 127, as smooth does, since at 9:16 the wrap would otherwise cut a large
black hole into the near foreground. Classic's sky stays black.

## In the code

- [`effects/sinfld`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/sinfld):
  the replay of the camera (`replay.rs`), classic's march and grids (`march.rs`, `raster.rs`),
  the continuous world, the smoothed tables, their slopes and the patches (`world.rs`), both
  palettes (`palette.rs`), the interpolation (`timeline.rs`), and the shader
  ([`sinfld.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/sinfld/src/sinfld.wgsl)).
- The design:
  [`2026-11-02-remastered-3dsinfld-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-3dsinfld-design.md),
  with its rulings in §6 and the notes in
  [`rulings/2026-11-02-3dsinfld.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-3dsinfld.md).
