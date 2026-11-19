# Replacement art

PNGs in this folder replace the original pictures in the smooth style's picture effects. They
are embedded into `srr-picture` at build time (`build.rs`); without a file a picture is drawn
from its original pixels. Classic never reads them.

## What ships

Three files (review round 4, `docs/superpowers/rulings/2026-11-20-review-round4.md`), made by
`scripts/art/make.sh`:

| file                  | size        | what                                                       |
|-----------------------|-------------|------------------------------------------------------------|
| `sword.png`           | 1600x136 RGBA | RAYSCRL's strip cut out (alpha = index not 0), xBRZ 4x   |
| `hillback-leaves.png` | 1280x800 RGBA | MNTSCRL's leaves (alpha = leaf, the blue fringe clear), xBRZ 4x |
| `hillback-sky.png`    | 1280x800 RGB  | MNTSCRL's sky, filled under the leaves, de-dithered and upscaled 4x |

The two `hillback-*` files go together (one without the other is refused). MNTSCRL fades each
layer in the shader as the palette fades its group, so the art needs no palette.

## Convention

A file is the whole picture, named `<name>.png`, at a whole multiple k (2 to 8) of the picture
size below. 8-bit RGB or RGBA, sRGB. Alpha is read for `cred-*`, `sword` and `hillback-leaves`
(straight alpha; it is premultiplied on load); elsewhere it is ignored.

| name                      | picture size | allowed k            | alpha read |
|---------------------------|--------------|----------------------|------------|
| beglogo, endlogo, jplogo  | 320x400      | 2 to 8               | no         |
| troll                     | 320x400      | 2 to 8               | no         |
| lens                      | 320x200      | 2 to 8               | no         |
| hoi                       | 640x150      | 2, 4 or 8 only       | no         |
| sword                     | 400x34       | 2 to 8               | yes        |
| hillback-leaves           | 320x200      | 2 to 8               | yes        |
| hillback-sky              | 320x200      | 2 to 8               | no         |
| cred-00 ... cred-20       | 160x100      | 2 to 8               | yes        |

hoi: 2, 4 or 8x only (the canvas reads the band's 2x mip level). Smooth draws the band's stars
itself, at the positions found in `HOI.U` (`landscape::stars`), so a `hoi` must be painted without
its stars (sky where they were), or they show twice. The folder must hold only
`README.md` and lowercase `<name>.png` files; anything else fails `cargo test -p srr-picture`.

## Making the shipped files

`XBRZ=/path/to/xbrz-cli scripts/art/make.sh [REVIEW_DIR]` regenerates all three:

1. `cargo run -p picture-review --release -- DIR` writes the 1x sources to `DIR/art-src/`
   (`sword.png`, `hillback-leaves.png`, `hillback-sky.png`; the code is `rayscrl::art` and
   `mntscrl::art`). The script runs it into a temporary folder unless given `REVIEW_DIR`.
2. `sword` and `hillback-leaves`: `xbrz-cli -f 4`. It keeps the alpha channel and blends colour
   weighted by alpha, so the cut-out's edge has no dark or bright rim.
3. `hillback-sky`: plain xBRZ turns the dithered clouds into contour "worms", so the sky is first
   de-dithered: ffmpeg `nlmeans` (s=3, p=3, r=7) at 1x, `xbrz-cli -f 6`, a bilateral filter, an
   area downscale to 4x, then 35 % of the dither's own detail (lanczos 4x of the sky minus
   lanczos 4x of its de-dithered self) added back.

The shipped files were made with ffmpeg 8.0.1 and xbrz-cli 0.3.0; another ffmpeg may round a
filter differently.

**Licence.** xbrz-cli and the xbrz-rs library it uses are GPL-3.0-only. They are only run, offline,
as a tool; only the images they write are shipped, as data. No xBRZ code is linked into or copied
into this program, and none may be.

## Making another

1. Get the 1x picture: `cargo run -p picture-review --release -- DIR` writes
   `DIR/src/<name>.png` for every picture.
2. Upscale it, for example 4x with xBRZ (use `-f 4` for hoi; 6x is not allowed there):
   `xbrz-cli -f 4 -o assets/art/<name>.png DIR/src/<name>.png`
3. `cargo test -p srr-picture` validates the folder (known name, lowercase `.png`, 8-bit RGB or
   RGBA, allowed whole multiple), then rebuild to embed the files.
