# Replacement art

PNGs dropped in this folder replace the original pictures in the smooth style's picture effects.
They are embedded into `srr-picture` at build time (`build.rs`); an empty folder is fine and
every picture then is drawn from its original pixels.

## Convention

A file is the whole picture, named `<name>.png`, at a whole multiple k (2 to 8) of the picture
size below. 8-bit RGB or RGBA, sRGB. Alpha is used only for `cred-*`; elsewhere it is ignored.

| name                      | picture size | allowed k            |
|---------------------------|--------------|----------------------|
| beglogo, endlogo, jplogo  | 320x400      | 2 to 8               |
| troll                     | 320x400      | 2 to 8               |
| lens                      | 320x200      | 2 to 8               |
| hoi                       | 640x150      | 2, 4 or 8 only       |
| cred-00 ... cred-20       | 160x100      | 2 to 8               |

hoi: 2, 4 or 8x only (the canvas reads the band's 2x mip level). Smooth draws the band's stars
itself, at the positions found in `HOI.U` (`landscape::stars`), so a `hoi` must be painted without
its stars (sky where they were), or they show twice. The folder must hold only
`README.md` and lowercase `<name>.png` files; anything else fails `cargo test -p srr-picture`.

## Making one

1. Get the 1x picture: `cargo run -p picture-review --release -- DIR` writes
   `DIR/src/<name>.png` for every picture.
2. Upscale it, for example 4x with xBRZ (use `-f 4` for hoi; 6x is not allowed there):
   `xbrz-cli -f 4 -o assets/art/<name>.png DIR/src/<name>.png`
   (xbrz-cli is GPL-3 and is used offline for its output only; it is not part of this program.)
3. `cargo test -p srr-picture` validates the folder (known name, lowercase `.png`, 8-bit RGB or RGBA, allowed whole multiple), then
   rebuild to embed the files.
