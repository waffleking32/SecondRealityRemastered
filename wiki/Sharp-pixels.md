# Sharp pixels: hand-drawn pictures at any size

Several parts of Second Reality show a picture someone drew pixel by pixel: BEGLOGO's title,
JPLOGO's rider, the sword in RAYSCRL, the troll, the demon face, the tree in MNTSCRL. Most are
320 x 200 or 320 x 400 pixels. On a 4K screen one of those pixels covers 9 columns and 10.8
rows (5.4 rows for a 320 x 400 picture), and none of the obvious ways to draw it at that size
looks right. This page explains what smooth does instead: a sampler that shows the picture as its
own pixels, crisp square blocks whose edges are anti-aliased over one screen pixel, at any size,
position and angle. Many pictures were since replaced by an upscale made offline, BEGLOGO's
title and JPLOGO's rider among them; that is [Replacement art](Replacement-art), and those are
drawn filtered. The pictures on this page are BEGLOGO's title as smooth draws it without its
art (`SRR_ART=off`), the clearest case of the rule; the sampler stays the path for any picture
without a file.

In short:

- Each source pixel is a flat block; an output pixel shows the exact average of the
  nearest-neighbour picture over its own area, in linear light, taken with one bilinear texture
  read.
- The area, the output pixel's *footprint* in source pixels, is computed per axis: analytically
  where the view is a plain scale or a rotation, from the GPU's screen derivatives where the map
  is curved.
- Where the picture is shrunk, the sampler hands over to a filtered, mip-mapped picture.
- The palette is applied to every source pixel before any of this, so mixing happens between
  colours, never between palette indices.

![The C of SECOND in BEGLOGO's title at 4K, real pixels, four ways: blocks of uneven height; a blurred letter; a slightly sharper blurred letter; even blocks with soft one-pixel edges](images/sharp-methods.png)

BEGLOGO's title at 3840x2160, a 212x260 crop at real pixels of each. From the left: classic
(nearest neighbour, as the player draws it), a plain ffmpeg bilinear and a plain ffmpeg bicubic
enlargement of the original picture (neither is how the player draws these pictures), and
smooth's sharp pixels, rendered without the title's replacement art (smooth now draws the
title from its art).

## The problem

A picture enlarged by a whole number is easy: every source pixel becomes a k x k block. A demo
picture on a modern screen is never enlarged by a whole number. BEGLOGO's 400 rows fill 2160
output rows, 5.4 each; ALKU's landscape band is 12 x 14.4 output pixels a texel at 4K.

- **Nearest neighbour** gives each output pixel the source pixel under its centre. At 5.4 rows a
  pixel the blocks come out 5 or 6 rows high in an irregular rhythm, and at 2.7 (1080p) 2 or 3,
  so a picture's even rows become a mix of thin and thick ones. When the picture moves by a
  fraction of a pixel, or zooms, which output rows get the extra row changes from frame to frame
  and edges jump a whole output pixel at a time: the picture crawls. This is what classic draws,
  on purpose ([Smooth and classic](Smooth-and-classic)).
- **Bilinear** filtering blurs every edge across a whole source pixel, 9 output pixels at 4K: the
  hand-placed pixels become soft smears, and a diagonal edge's staircase becomes a wave.
- **Bicubic** filters are sharper, but overshoot at hard edges (ringing: a light halo beside a
  dark edge and the other way round), and still turn the staircases of the lettering into wavy
  outlines.

![BEGLOGO's creature at 1920x1080, a 107x90 crop enlarged four times: on the left blocks alternately two and three pixels high; on the right blocks of even size, with one mixed row or column where an edge falls inside a pixel](images/sharp-edge-pair.png)

At 1920x1080 a row of the title is 2.7 output rows. Classic on the left (rows of 2 and 3), smooth
without the title's art on the right: each block is its true size, with the output row it shares
with the next block mixed in proportion. Enlarged four times by nearest neighbour to show the
output pixels.

Where a picture's pixels are the look, smooth keeps them as blocks: crisp, even, and steady in
motion.

## The rule

Take the picture as a nearest-neighbour image: source pixel `i` covers `[i, i + 1)` on each axis
and is one flat colour. An output pixel at source position `x` with a footprint of `w` source
pixels (`w <= 1` when the picture is enlarged) covers `[x - w/2, x + w/2]`. That touches at most
two source pixels, `i = floor(x - w/2)` and `i + 1`, and the share in `i + 1` is

```
a = clamp((x - w/2 - i - (1 - w)) / w, 0, 1)
```

The output is `mix(P[i], P[i + 1], a)`: the exact box filter of the block picture over the output
pixel, so an output pixel inside a block is exactly the block's colour, and one that straddles an
edge is mixed by its coverage. Both axes at once is the product of the two mixes, which is
exactly what the GPU's bilinear filter computes for one read at the shifted position
`(i + 0.5 + a)` on each axis. So the whole sharp sample is a single `textureSampleLevel` at mip
level 0, and the sampler's own wrapping (clamp, mirror, repeat) keeps working:

```wgsl
fn picture_edge(x: f32, fw: f32) -> vec2<f32> {
    let w = clamp(fw, PICTURE_MIN_FOOTPRINT, 1.0);
    let lo = x - 0.5 * w;
    let i = floor(lo);
    return vec2<f32>(i, clamp((lo - i - (1.0 - w)) / w, 0.0, 1.0));
}
// in picture_pixels: one bilinear read at level 0
c = textureSampleLevel(t, s, (vec2(ex.x + ex.y, ey.x + ey.y) + 0.5) / size, 0.0);
```

What this gives:

- At a whole-number enlargement with pixel centres aligned, `a` is 0 or 1: exact blocks.
- At 5.4 rows a pixel, across any edge at most one output pixel per axis is mixed, and its value
  is its true coverage; total brightness is conserved.
- `a` is linear in `x`, so an edge moves continuously with a sub-pixel scroll, and a one-pixel
  star moving along a row keeps the same total brightness at every phase. Nothing crawls. (Some
  GPUs store the bilinear weight with 8 fractional bits, so the ramp has 256 steps.)
- At exactly one source pixel per output pixel, `w = 1` and the rule is plain bilinear. It never
  sharpens a picture that is not enlarged.
- `PICTURE_MIN_FOOTPRINT = 1/1024` keeps the division finite when a footprint is zero.

## The footprint

The footprint is an argument, per axis, in source pixels per output pixel. Where it comes from
depends on how the part maps the screen onto the picture:

- **A plain scale** (MNTSCRL's sky; BEGLOGO, the troll and CRED's pictures compute it too,
  although with the shipped art they are drawn filtered): it is known from the part's uniforms,
  for example `fw = vec2(u.view.x, u.view.y / ROW_UNITS)` in `logos.wgsl`, units per output
  pixel across and rows per output pixel down. This is exact, and the same on every GPU.
- **A rotation** (LNS&ZOOM's rotozoomer computes its footprint this way, although with the
  shipped art it is drawn filtered): the length of each texture axis's screen gradient,
  `picture_footprint_of(dst_dx, dst_dy)`, also computed from the uniforms. Using the length rather
  than `|d/dx| + |d/dy|` (the shader built-in `fwidth`) keeps the ramp one output pixel wide
  measured across the edge at any angle; `fwidth` would make a 45° ramp about 1.4 pixels wide.
- **A curved map** (JPLOGO's rider as the jelly squashes it, and LNS&ZOOM's face seen through the
  glass ball, when they are drawn from their original pixels): the hardware derivatives of the source position,
  `dpdxFine` and `dpdyFine`, through `picture_footprint`. Derivatives are differences between
  neighbouring pixels, so the position is computed for every pixel, from the continuous mapping,
  before any wrap, clamp or branch; otherwise a neighbour on the other side of a seam would make a
  nonsense footprint. JPLOGO takes 4 samples a pixel on a rotated grid, and each takes a quarter of
  the pixel's footprint: the grid's offsets are a quarter pixel apart on each axis, so the four
  quarter boxes add up to the one-pixel box.
- **Ray-traced** (RAYSCRL's sword, seen in perspective and in the curved mirrors of the spheres):
  a pixel's samples can follow different reflection paths, so its footprint comes from where its
  4 samples land on the same path. Where the sword is seen at a grazing angle, each sample
  averages `STRIP_TAPS = 3` sharp boxes along the squeezed direction, so the other direction
  stays sharp ([RAYSCRL](RAYSCRL)).

![RAYSCRL's sword at 4K, real pixels: on the left classic's frame, the sword in coarse blocks; on the right the same pixels as square blocks, the sword lying at an angle in the 3D scene](images/rayscrl-sword-pair.png)

RAYSCRL at 3840x2160, a crop at real pixels: smooth's sword is the original's pixels as sharp
blocks, at an angle and in perspective.

## When the picture is shrunk

The rule only sharpens; once an output pixel covers more than one source pixel the footprint is
clamped to 1 and the read would be plain bilinear, which aliases when it shrinks a picture. So
the sampler hands over to the filtered picture, `picture_sample`, as the picture's level of
detail rises:

```
lod = log2(source pixels per output pixel, on the denser axis)
k   = clamp(lod / PICTURE_HANDOVER, 0, 1)       // PICTURE_HANDOVER = 1.0
c   = mix(sharp, picture_sample(uv, lod), k)    // in linear light
```

At `lod <= 0` (enlarged) the picture is all sharp pixels; at `lod >= 1` (two source pixels an
output pixel) it is the filtered picture alone. The mix is continuous, so a window being resized
or a picture that zooms out passes through it without a jump.

`picture_sample` is a Catmull-Rom (bicubic) filter, written as nine bilinear reads, over the two
nearest mip levels. It is *de-ringed*: each result is clamped, per channel, to the range of the
2 x 2 source pixels it lies between, which removes the overshoot. The mip levels are 2 x 2 box
averages in linear light, down to one pixel.

The level of detail is one number, the denser axis's. A 320 x 400 picture's rows are 1.67 times
denser than its columns, so in a window about 240 to 400 pixels tall its columns soften with its
rows while they are still slightly enlarged. That is continuous and accepted; a per-axis hand-over
would need a per-axis filter.

Where the map is curved the level varies across the screen (the rim of the glass ball, a
squashed jelly). There `picture_pixels_lod` raises the level to the footprint's own,
`max(lod, log2(max(fw.x, fw.y)))`, so the pixels where the map itself shrinks the picture hand
over to the mips while the rest stay sharp.

![BEGLOGO in a 320x240 window, enlarged twice: on the left the title and creature grainy, rows of the picture missing; on the right the same picture smooth and complete](images/sharp-small-pair.png)

BEGLOGO at 320x240, where the picture's 400 rows fall on 240: classic drops 160 rows; smooth's
(without the title's art) level of detail is `log2(400/240) = 0.74`, mostly the filtered picture.
A 215x180 crop of each, enlarged twice.

## Colours, cut-outs and coverage

A picture is a grid of palette indices. Interpolating indices would be meaningless (index 40 and
42 need not be related colours), so smooth first decodes the picture through its palette into a
texture of colours, `Rgba16Float` in linear light, and every filter above works on colours:

```
out(x, y) = srgb_decode(palette[index(x, y)] / 63) * (cutout ? mask : 1),   alpha = mask
```

The palette is in 6-bit units but may hold fractions, so a smooth fade passes real values. The
decode runs again, with the mip chain, whenever the palette changes, for example whenever
BEGLOGO's fade moves (`PictureDecoder::run` in `crates/srr-picture`).

Some pictures are drawn over something else. The decode's mask rule says which pixels belong to
the picture (`MaskRule`: everything, a channel, or a range of indices), and there are two ways to
keep it:

- **Cut-out** (RAYSCRL's sword, CRED's pictures): the colour is premultiplied by the mask. A mixed
  edge pixel is then `(coverage * colour, coverage)`, which composites over the background with
  no dark or bright fringe.
- **Coverage** (PAM's explosion frames, MNTSCRL's leaves when no art is present): colour and
  alpha are kept separately, because the part needs the colour under the mask too: MNTSCRL draws
  the sky's colour under its lettering and uses alpha only to hide the letters behind leaves, so
  premultiplying would blacken the sky.

## Where it is used, and where not

Most smooth pictures go through one function, `picture_pixels`. It decides by the texture's
size: a texture of the picture's own size holds the original pixels and is drawn sharp; a larger
one can only be replacement art and is drawn filtered. The landscape band and PAM's explosion
frames call the filtered `picture_sample` directly (below).

| picture | part | in smooth |
|---|---|---|
| the title, 320 x 400 | [BEGLOGO](BEGLOGO), [GLENZ](GLENZ) | replacement art, filtered (sharp pixels without it, footprint from the view) |
| the rider, 320 x 400 | [JPLOGO](JPLOGO) | replacement art, filtered through the jelly's curved map (sharp pixels without it) |
| the sword, 400 x 34 | [RAYSCRL](RAYSCRL) | sharp pixels in the ray-traced scene |
| the sky under the lettering | [MNTSCRL](MNTSCRL) | sharp pixels: the letters' shading follows the sky's blocks |
| the troll | [TECHNO](TECHNO), [PANICEND](PANICEND) | replacement art, filtered |
| the face and the rotozoomer | [LNS&ZOOM](LNS-ZOOM) | replacement art, filtered |
| the tree and the sky | [MNTSCRL](MNTSCRL) | replacement art, filtered |
| the credit pictures | [CRED](CRED) | stills of the remaster, filtered |
| the landscape band | [ALKU](ALKU), [U2A](U2A), [PAM](PAM) | filtered (replacement art) |
| the explosion's frames | [PAM](PAM) | filtered (original frames) |

Without their replacement files, the title, the rider, the troll, the face, the tree and the credit pictures would be
drawn as sharp pixels; the landscape would stay filtered.

Two pictures are filtered although they are not replaced:

- **The landscape band.** At 4K a band texel is 12 x 14.4 output pixels, and its sharp blocks
  read as a mosaic where the filtered band reads as the painted landscape. The canvas is drawn
  with `picture_sample` at every size (`landscape_canvas_at` in `landscape.wgsl`), and since the
  band itself is now replacement art, that is the art's filter too.
- **PAM's explosion.** The cloud is 40 frames of small pixels shown large, and its blocks looked
  pixelated. Its frames are filtered at every tick, key frames and the in-betweens smooth adds
  alike, so the cloud does not pulse between crisp and soft ([PAM](PAM)).

## Decided against

The first enhancer for these pictures was the opposite approach: per pixel, a large colour jump
counted as an edge and was enlarged with xBR, an edge-directed pixel-art scaler, and a small jump
counted as shading and was de-banded with a bilateral filter before a Catmull-Rom enlargement,
the two blended at 4 times the picture's size. It was dropped for every hand-drawn picture in
favour of the original pixels, on the judgement that pixelation is not a fault here and fits the
original's style. Of it, the decode in linear light, the mips and the de-ringed Catmull-Rom
remain, as the filtered path. Where a picture gains from more than its pixels, the remaster now
uses an upscale made offline instead ([Replacement art](Replacement-art)).

## In the code

- [`crates/srr-picture/src/picture.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/src/picture.wgsl):
  `picture_edge`, `picture_footprint_of`, `picture_footprint`, `picture_pixels`,
  `picture_pixels_lod`, and the filtered `picture_sample`.
- [`crates/srr-picture/src/decode.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/src/decode.wgsl)
  and [`decoder.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/src/decoder.rs):
  the palette decode, the masks and the mip chain.
- [`crates/srr-picture/tests/pixels.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/tests/pixels.rs):
  GPU tests of the sampler against the box average of the block picture computed on the CPU.
- The design:
  [sharp-pixels spec](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-13-sharp-pixels-design.md)
  (§2 the sampler, §4 each part) and its
  [rulings](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-13-sharp-pixels.md).
