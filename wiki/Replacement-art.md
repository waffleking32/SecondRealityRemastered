# Replacement art: pictures upscaled offline

Most of the remaster's pictures are computed, so they gain detail at 4K by themselves. A
hand-drawn picture does not: its 320 x 200 pixels are all the detail there is. Smooth can show
those pixels as they are, crisp ([Sharp pixels](Sharp-pixels)), and does for the few whose
pixels are the look. For most, the remaster ships a larger version made offline, with a
pixel-art scaler or a learned upscaler, and smooth draws that instead. Those files are the replacement art. This page says which
pictures were replaced and why, how each file was made, and how the player uses them. Classic
never reads them.

In short:

- Eight pictures are upscales: BEGLOGO's title, JPLOGO's rider, the troll, the demon face, the
  tree's leaves and the sky behind them, and the landscape band (twice, once in PAM's colours). The 21 credit pictures are
  re-rendered as stills of the remaster itself.
- The upscalers are run once, offline, as tools; only the images they write ship, as data.
- The art is embedded in the executable, drawn with a filter, and faded exactly as the original
  fades the palette entries it replaces.

![The demon face's right eye at 4K, real pixels, three ways: square blocks; a soft blur of the same blocks; a clean drawing with smooth shading and a crisp crease above the eye](images/art-lens-methods.jpg)

LNS&ZOOM's face at 3840x2160, a 286x330 crop at real pixels of each. From the left: classic, a
plain ffmpeg bicubic enlargement of the original picture (not something the player does), and
smooth with the replacement art. The learned upscaler draws the crease and the eye's rim as
clean shapes; it also redraws them a little.

## What a learned upscaler does

A filter (bilinear, bicubic) can only spread the pixels it has, so an enlarged picture is soft.
An edge-directed pixel-art scaler such as xBRZ finds the edges in the pixel pattern and redraws
them as smooth lines, keeping flat areas flat. A learned upscaler, a neural network trained on
pairs of small and large images, goes further: it replaces the pixel pattern with the detail a
picture like it would plausibly have. That detail is invented. It looks like the original at its
own size, but it is not what the artist drew, and a model also changes what it should leave
alone: the recipes below record a flat sky shifted in colour, small details erased and a
painting's edge darkened.

That is the trade-off behind each choice below. Where the pixels themselves are the look (a
pixel-art sword, a logo), they are kept. The pictures replaced are paintings that the
eye reads as shapes and shading, whose pixel blocks fill a 4K screen, and for each the upscale
was compared by eye with the original pixels and with other recipes before it was chosen.

## Which pictures, and why those

| picture | part | what ships | made with |
|---|---|---|---|
| the troll, 320 x 400 | [TECHNO](TECHNO), [PANICEND](PANICEND) | `troll.png`, 4x | light de-dither, then Real-CUGAN |
| the demon face, 320 x 200 | [LNS&ZOOM](LNS-ZOOM) | `lens.png`, 4x | pixels made square, then Real-ESRGAN `realesr-animevideov3` |
| the title, 320 x 400 | [BEGLOGO](BEGLOGO), [GLENZ](GLENZ) | `beglogo.png`, 4x | pixels made square, then Real-ESRGAN `realesr-animevideov3`; flat white restored |
| the rider, 320 x 400 | [JPLOGO](JPLOGO) | `jplogo.png`, 4x | the painting alone, pixels made square, then Real-ESRGAN `realesr-animevideov3`; set into the original's frame lines |
| the tree's leaves, 320 x 200 | [MNTSCRL](MNTSCRL) | `hillback-leaves.png`, 4x, with alpha | xBRZ |
| the sky behind the tree | [MNTSCRL](MNTSCRL) | `hillback-sky.png`, 4x | pixels made square, then Real-ESRGAN `realesr-animevideov3` |
| the landscape band, 640 x 150 | [ALKU](ALKU), [U2A](U2A), [PAM](PAM) | `hoi.png`, 2x, without its stars | rows stretched, then Real-ESRGAN `realesrgan-x4plus`, reduced to 2x |
| the band in PAM's colours | [PAM](PAM) | `hoi-pam.png`, 2x | the same recipe |
| the 21 credit pictures, 160 x 100 | [CRED](CRED) | `cred-00.png` ... `cred-20.png`, 8x | stills of the remaster, `tools/cred-stills` |

Every recipe was chosen by eye: for the troll, the face, the sky and the band, from comparison
sheets of two learned upscalers, Real-CUGAN and Real-ESRGAN; for the title and the rider, on
2026-12-02, from sheets of six looks, of which the owner chose the face's recipe ("Let's use D
for these two images."). The title and the rider had been shown as sharp pixels until then. The leaves are the one picture done
with xBRZ: they are cut out over the sky, and xBRZ keeps their outlines sharp and blends colour
by alpha, so a leaf's edge has no dark or bright rim.

The pictures that keep their pixels, and why:

- **RAYSCRL's sword** had an xBRZ file for a while; it was removed, by decision, to bring back
  the sword's sharp square pixels ([RAYSCRL](RAYSCRL)).
- **ENDLOGO's nuts** have no slot: smooth builds them as 3D geometry ([ENDLOGO](ENDLOGO)).
- **PAM's explosion** keeps its original frames, filtered, by decision ([PAM](PAM)).

![MNTSCRL's leaves at 4K at tick 130, real pixels, three ways: square blocks with blue fringe pixels; a soft blur of the same; leaves with smooth sharp outlines and no blue fringe](images/art-leaves-methods.jpg)

MNTSCRL's leaves at 3840x2160, tick 130, a 286x330 crop of each: classic, a plain ffmpeg bicubic
enlargement of the original picture, and smooth with the xBRZ leaves over the learned sky. The
two styles also fade the leaves in on their own schedules, so their brightness differs here.

## The recipes

Each file's recipe is written down step by step in
[`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md),
and [`scripts/art/make.sh`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/scripts/art/make.sh)
runs them. Its inputs, the 1x pictures, come from `tools/picture-review`, which decodes them from
the original data. A few steps recur:

- **Pixels made square.** The original's pixels are not square: a 320 x 200 picture fills a 4:3
  screen, so each pixel is 5 wide and 6 tall in shape (9 x 10.8 output pixels at 4K). An upscaler
  assumes square pixels, so the face and the sky are first enlarged by nearest neighbour to
  1600 x 1200 and reduced by area to 320 x 240, then upscaled 4x to 1280 x 960, and brought back
  to the picture's 4x shape, 1280 x 800, with a Lanczos filter. The 320 x 400 title and rider
  have pixels 1 wide by 0.6 tall, so they are enlarged 5 x 3 and reduced to 533 x 400 (the rider's
  painting alone, 197 columns with its padding, to 328 x 400).
  ```
  scale=iw*5:ih*6:flags=neighbor, scale=320:240:flags=area      # before the model
  scale=1280:800:flags=lanczos                                   # after it
  ```
  The landscape band has its own factors: it is stretched 12 times down by nearest neighbour and
  reduced by area to 640 x 360 before `realesrgan-x4plus`
  (`scale=iw:ih*12:flags=neighbor, scale=640:360:flags=area`), and the model's 2560 x 1440 is
  brought to the 2x size the canvas reads, 1280 x 300, with a Lanczos filter.
- **The model's own changes taken back.** A model changes what it should not: it lifted the
  landscape's flat night sky from (0, 0, 12) toward (0, 3, 17), which would show as a seam under
  the sky the remaster draws above the band, and it erased or tinted three star-coloured texels
  on the ridges. A small script (`scripts/art/hoi_sky.py`) puts the flat sky back to the source's
  values, keeps the model's smooth horizon glow but matches each row's mean colour to the
  source's, and restores the ridge texels; the mountains stay the model's, byte for byte. The
  same kind of fix restores MNTSCRL's flat sky at the top (`scripts/art/sky_top.py`) and the
  title's flat white (`scripts/art/flat_white.py`: the model left about 8% of it a few levels
  grey, and smooth continues that white to the frame's edges, so it is set to exact white more
  than 1.25 pixels from any other colour), and the face's file is black outside the painted
  area, as the picture's border is.
- **No black border for the model to see.** The troll's black border made the model darken the
  painting's edge columns, so each row's border takes the row's edge pixel before the upscale, and
  again after it. The rider's painting is upscaled alone, with 8 of its edge columns repeated on
  each side, and the result is set into a nearest-neighbour enlargement of the original, so the
  white frame lines the jelly shows and the black beside them are the original's own pixels.
- **Light de-dither for the troll.** ffmpeg's `nlmeans` at strength 2, at 1x, before Real-CUGAN.
- **Stars left out of the band.** Smooth draws the band's stars itself, as points
  ([ALKU](ALKU)), so the band is upscaled without them; upscaled with the rest, a one-pixel
  star would be a soft square.
- **PAM's own band.** PAM re-grades the landscape by palette index, which no colour mapping of
  an RGB file can reproduce, so the graded band is its own file, made by the same recipe.

The README records, for each step added after the chosen recipe, how many pixels it changed and
by how much.

## Tools and licences

The upscalers are not part of the program. They are run offline, once, by the script; only the
images they write are committed, as data, and none of their code or model weights is in the
repository or the executable:

- **xBRZ**: `xbrz-cli` 0.3.0 from crates.io, on the xbrz-rs library, GPL-3.0-only. It is only
  run as a tool, and no xBRZ code is linked into or copied into the program.
- **Real-CUGAN**: `realcugan-ncnn-vulkan` release 20220728 with its `models-se` weights, both MIT.
- **Real-ESRGAN**: `realesrgan-ncnn-vulkan` release 20220424 with its `realesr-animevideov3` and
  `realesrgan-x4plus` weights, BSD-3-Clause.

The art files themselves are MIT, as the code is, and derived from Future Crew's pictures, which
are public domain.

## How the player uses the art

**Embedded.** `crates/srr-picture/build.rs` lists the PNGs in `assets/art/` at build time and
includes each with `include_bytes!`, so the executable needs nothing beside it. Each file must be
one of the known slots (`art::SLOTS`), 8-bit RGB or RGBA, and a whole multiple of its picture's
size (2 to 8 times; the band 2, 4 or 8 times, since the landscape canvas reads it at its 2x
level). The tests reject anything else.

**Decoded once.** The PNG is decoded on the CPU to linear light, premultiplied by alpha where the
slot reads alpha (the leaves and the credit pictures), and given a mip chain of 2 x 2 box
averages, then uploaded as an `Rgba16Float` texture. The CPU half is separate from the upload,
so a caller may run it off the render thread.

**Drawn filtered.** The same sampler draws art and original pixels (`picture_pixels`). It tells
them apart by the texture's size: one larger than the picture can only be art, and is drawn with
the de-ringed Catmull-Rom filter over two mip levels, at the level of detail measured in the
art's own texels (the footprint in picture pixels times the art's multiple). At 4K a pixel of
the face is 9 x 10.8 output pixels, so the 4x file is enlarged 2.25 times across and 2.7 down;
it is never drawn as blocks.

**Faded like the original.** The original fades a picture by rewriting its palette; art has no
palette. Each part applies the original's fade to the art's display value instead, the same
arithmetic the palette applies to an entry:

- BEGLOGO's and ENDLOGO's fade is an affine map of the display value, `mix(k, v, t)` with `k` the
  colour faded toward (0 black, 1 white) and `t` how much of the picture shows (`art_fade` in
  `effects/logos/src/fade.rs`); for a palette entry it is exactly the original's fade. (No
  BEGLOGO file ships; smooth ENDLOGO's 3D nuts fade by it.)
- MNTSCRL fades its two layers as their groups of palette entries fade: per channel, the 6-bit
  value is capped at the group's level, less the fade-out's step (`smooth::group_fade`). The
  leaves are premultiplied, so a leaf's edge mixes its own faded colour with the faded sky.
- TECHNO's flash adds the original's 6-bit offset to the troll's display value, as the palette
  adds it to an entry, and PANICEND's fade toward white works the same way; PANICEND's squeeze
  sums the art's own texels, so the troll is one picture from TECHNO's slide-in to PANICEND's line.
- LNS&ZOOM's glass ball tints the face by the original's arithmetic on the art's display value,
  and the rotozoomer's tile is cut from the art at the art's scale, with the original's crop and
  row mapping, so the lens, the rotozoomer and its tilted floor show the same face.

![The glass ball of the LNS&ZOOM credit screen at 4K, real pixels: on the left the original picture's pixels with a faint painted pentagram in the ball; on the right the smooth LNS&ZOOM render, a clear lilac sphere](images/cred-picture-pair.jpg)

CRED's screen 10 at 3840x2160, a crop at real pixels: the original credit picture, and smooth's
still of its own LNS&ZOOM.

## The credit stills

CRED shows a small picture with each screen of credits, most of them scenes from the parts.
Upscaling those 160 x 100 pictures
would show the original parts; smooth shows the remaster's instead. `tools/cred-stills` renders,
for each of the 21 screens, the part at a chosen tick in the default smooth look, 4:3 at
2560 x 1920, reduces it by area in linear light to 1280 x 800 (8x the picture, the shape a
160 x 100 picture with rows 1.2 units high has), cuts it out with the slot's mask (black
connected to the edge, a sky over a landscape, a rectangle, or none, among others), and writes
the PNG. The README's table lists each screen's part, tick and mask, and [CRED](CRED) shows them.

They are snapshots: when a part's smooth look changes, the tool is run again and the files are
committed again. A full re-run wrote all 21 files byte for byte as committed.

## In the code

- [`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md):
  every file, its recipe, the tools and their licences, the credit stills.
- [`scripts/art/`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/scripts/art):
  `make.sh` and the two sky fixes.
- [`crates/srr-picture/src/art.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/src/art.rs)
  (the slots), [`texture.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/src/texture.rs)
  (decoding and checking a file) and
  [`build.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-picture/build.rs)
  (embedding).
- [`tools/cred-stills`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/tools/cred-stills):
  the credit stills; its table of screens is `src/table.rs`.
