# Replacement art

PNGs dropped in this folder replace the original pictures in the picture-enhanced effects.
They are embedded into `srr-picture` at build time (`build.rs`); an empty folder is fine and
every picture then falls back to the enhancer working on the original.

## Convention

A file is the whole picture, named `<name>.png`, at a whole multiple k (2 to 8) of the picture
size below. 8-bit RGB or RGBA, sRGB. Alpha is used only for `cred-*`; elsewhere it is ignored.

| name                      | picture size |
|---------------------------|--------------|
| beglogo, endlogo, jplogo  | 320x400      |
| troll                     | 320x400      |
| lens                      | 320x200      |
| hoi                       | 640x150      |
| cred-00 ... cred-20       | 160x100      |

## Making one

1. Get the 1x picture: `cargo run -p picture-review --release -- DIR` writes
   `DIR/src/<name>.png` for every picture.
2. Upscale it, for example 6x with xBRZ:
   `xbrz-cli -f 6 -o assets/art/<name>.png DIR/src/<name>.png`
   (xbrz-cli is GPL-3 and is used offline for its output only; it is not part of this program.)
3. `cargo test -p srr-picture` validates the folder (known name, 8-bit, whole multiple), then
   rebuild to embed the files.
