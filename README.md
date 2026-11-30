# Second Reality Remastered

A GPU remaster of the 1993 Future Crew demo *Second Reality*. Each effect is re-rendered with wgpu
at any resolution, aspect ratio and refresh rate, keeping the original timing and music. The parts
are ALKU (the opening credits and the panning landscape), PLZPART (the plasma and cube),
GLENZ (the glass polyhedra), TUNNELI (the dot tunnel), TECHNO (the interference rings, the bars and
the troll), PANICEND (the fake ending), MINVBALL (the mini vector balls), 3DSINFLD (the sinus field
flight), DDSTARS (the hidden starfield, which the original plays only when started as `SECOND U`),
LNS&ZOOM (the glass ball over the demon face, and the rotozoomer; in smooth its plane tilts into
a floor that recedes to a horizon over the middle of the rotozoom), U2E (the city flight), U2A (the
ships over the landscape), PAM (the explosion over the landscape), MNTSCRL (the tree and the sky
scroller), RAYSCRL (the mirror-ball scroller), BEGLOGO (the title picture), JPLOGO (the jelly
picture), ENDLOGO (the Future Crew logo; in smooth its two hex nuts are real 3D geometry,
ray-marched at the painting's pose and framing, with the CREW nut's threaded bore and
countersink, the engraved letters and the painting's highlights, seen by a camera that slowly
orbits them, under the picture's fades; classic shows the original picture), CRED (the credits) and ENDSCRL (the end scroller). U2E and U2A share the VISU engine (`effects/visu`), and
ALKU, U2A and PAM share the landscape (`effects/landscape`). U2A, PAM and BEGLOGO follow one another
on block 1's music (MUSIC0), with no gap between them. The original data and music in `assets/` were copied from the
[faithful Rust port](https://github.com/waffleking32/SecondRealityRust), which took them from Future
Crew's public-domain release (`assets/PROVENANCE.md`).

## Building

Rust 1.99 (pinned by `rust-toolchain.toml`).

    cargo build --workspace --release

On Linux, install `pkg-config` and the ALSA headers (`libasound2-dev` on Debian and Ubuntu) and a Vulkan driver
(`mesa-vulkan-drivers`, or your GPU's). Tests need a GPU adapter; CI uses Mesa's software
Vulkan (lavapipe). `SRR_REQUIRE_GPU=1` makes the GPU tests fail instead of skip when there is no
adapter.

## Running

    cargo run --release -p remastered

plays the whole demo, fullscreen, from its first part to its last (16:25), the music as the
original runs it (see Exporting for the order); at the end the menu shows.

- `--windowed`: play in a window instead of borderless fullscreen on the current monitor.
- `--start NAME`: start the demo at this part and play on to the end, the music starting at that
  part's place in its song; choosing a part in the menu does the same. `ddstars` plays the hidden
  part alone. Not with `--part`.
- `--part NAME`: play (or export) this part only, over its own music; its last frame holds at its
  end. The parts, in the demo's order: `alku`, `u2a`, `pam`, `beglogo`, `glenz`, `tunneli`,
  `techno`, `panicend`, `mntscrl`, `lnszoom`, `plzpart`, `minvball`, `rayscrl`, `3dsinfld`,
  `jplogo`, `u2e`, `endlogo`, `cred`, `endscrl`, then `ddstars`, the hidden part, which the demo's
  run leaves out (`alku` to `beglogo` and `u2e` to `endscrl` play to MUSIC0, `glenz` to `jplogo` to
  MUSIC1, `ddstars` to MUSIC0 from order 70).
- `--aspect W:H`: picture shape: `16:9`, `9:16`, `4:3` or any W:H. In fullscreen the picture is the largest W:H rectangle that fits the display, centred, with black bars around it, and every part lays itself out for that shape: `--aspect 9:16` on a landscape monitor is the portrait demo, pixel for pixel, not a squeezed landscape one. Without it the picture fills the display in the display's own shape. With `--windowed` it is the window's shape (`16:9` without it).
- `--style smooth|classic`: smooth (default) or the original look.
- `--dither off|static|temporal`: noise of one display step against banding (default in the window: `temporal` in smooth, `off` in classic). Exports are not dithered unless the option is given; an export's temporal pattern follows the frame number, so the same export gives the same frames on every run.
- `--bit-depth auto|8|10`: the window's bits per channel. `auto` (default) takes a 10-bit surface where there is one, else 8; a surface can be 10-bit on a display that shows 8, so the dither stays one 8-bit step (1/255) unless the display reports 10 bits (Windows only). `10` is for a display you know shows 10 bits: the dither drops to 1/1023, and if bands appear the display is not showing 10 bits. `8` is for a driver that shows 10-bit wrongly. Exported frames are 8-bit (`--pix-fmt yuv420p10le` makes a 10-bit video of them).
- `--no-audio`: play without sound, timed by the system clock.
- ENDSCRL ends the way the demo does: the music fades from tick 22,968 and is audible through tick 23,030 (0.899 s), then is silent from 23,031 to the end at 23,052 (0.300 s). The whole demo, and every run from a chosen part, ends the same way.

Keys:

- ESC while the demo or a part plays: stop and show the menu, with the part that was playing
  selected. ESC in the menu quits, so ESC twice quits from anywhere.
- In the menu (the parts in the demo's order, the hidden part last, sized to show every entry in
  any window shape): Up and Down move, Left and Right move between columns, Enter plays the demo
  from the selected part on through the parts after it (the hidden part plays alone).
- Closing the window quits.

While the demo plays, the next part is prepared in the background, so the picture changes parts
without a pause and the music never stops or restarts inside a song. The player prints a line on
stderr as each part comes on, and one with the frame count and the longest frame at the end.

## Exporting

    remastered --export demo.mp4 --size 3840x2160 --fps 120
    remastered --export demo-portrait.mp4 --size 2160x3840 --fps 120
    remastered --part plzpart --export plz.mp4

For an upload (YouTube shows at most 60 fps), the whole demo in both shapes:

    remastered --export second-reality-16x9.mp4 --size 3840x2160 --fps 60 --codec hevc_nvenc --pix-fmt yuv420p10le --dither static
    remastered --export second-reality-9x16.mp4 --size 2160x3840 --fps 60 --codec hevc_nvenc --pix-fmt yuv420p10le --dither static

Each is 59,129 frames, 16:25.5 (985.483 s), HEVC Main 10 with AAC 320 kb/s stereo, about 1.7 GB
(16:9) and 2.1 GB (9:16), and took about 15 minutes on an RTX 3090 (62-72 frames a second). The
dither and 10 bits are what keep slow gradients such as the grey plasma free of bands after
encoding: undithered they band in any encoder, and an 8-bit encode smooths the dither away again
(`docs/superpowers/specs/2026-11-29-demo-sequence-design.md` §7 has the measurements). Without
NVENC, `--codec libx265` does the same, about four times slower.

Exports run without a window and need `ffmpeg` (and `ffprobe` for the tests) on `PATH`.

Without `--part` an export is the whole demo, 16:25 (69,068 ticks), the parts in the order the
original runs them and the music as it runs it: three songs (MUSIC0 from ALKU to BEGLOGO, MUSIC1
from GLENZ to JPLOGO, MUSIC0 again from U2E to ENDSCRL), each played on without a break while the
parts change at the song positions they start at on their own. Where a part is shorter than the
time to the next one its last frame holds, as in the original; where it is longer it is cut
(`docs/superpowers/specs/2026-11-29-demo-sequence-design.md` has the table).

- `--start NAME`: export the demo from this part to the end, the music starting at that part's
  place in its song (`ddstars` exports the hidden part alone). Not with `--part`.
- `--part NAME`: export this part only, over its own music.

- `--export FILE`: write a video with the music.
- `--frames DIR`: write PNG frames (`000000.png` …) and the music as `audio.wav` into DIR instead
  of a video.
- `--size WxH` (default 3840x2160), `--fps N` (default 120).
- `--codec NAME`: `hevc_nvenc` is chosen when ffmpeg lists it and a one-frame probe opens it,
  else `libx264`. Pass `--codec libx264` if the GPU encoder still fails.
- `--crf N`: constant rate factor (`-cq` for NVENC); default 18.
- `--pix-fmt yuv420p|yuv420p10le`: 8-bit (default) or 10-bit video. 10-bit with `--dither` keeps
  gradients smooth through the encoder.
- `--dither static|temporal`: dither the exported frames (default off); see above.
- `--limit SECONDS`: export only the first seconds.
- `--at TICK`: with `--part`, start at this tick of the part (70.086 a second) instead of its
  start; the music starts there too.

## Notes

- On WSL the window runs through X11 by default. Unset `DISPLAY` to use Wayland. WSLg does not
  throttle vsync, so the frame rate there is not meaningful.
- Pictures: in smooth, the hand-drawn pictures (logos, credits, the troll, the lens face and the
  rotozoomer's picture, the landscape, the scrolling mountains, the PAM frames) are shown as
  their original pixels: crisp blocks whose edges are anti-aliased over one screen pixel, at any
  window size (`crates/srr-picture`, `picture_pixels`). A picture drawn smaller than its pixels
  blends into mip-mapped filtering. `--style classic` is untouched. Replacement art can be
  dropped into `assets/art/` (see its README) and is compiled into the executable; art is drawn
  filtered, not as blocks. Four pictures ship with art (made by `scripts/art/make.sh`):
  MNTSCRL's tree (xBRZ 4x) and sky (its pixels made square, then the learned upscaler
  Real-ESRGAN `realesr-animevideov3` 4x, its flat top restored so it meets the night sky above it
  in portrait without a seam); TECHNO's troll, which
  PANICEND squeezes (lightly de-dithered, then the learned upscaler Real-CUGAN 4x); and the
  LNS&ZOOM face (its pixels made square, then the learned upscaler Real-ESRGAN
  `realesr-animevideov3` 4x), which the lens shows, through the glass ball too, and from which
  the rotozoomer's tile is built, so the tilted floor shows the same face; and the landscape
  band behind ALKU, U2A and PAM (its pixels made square, then Real-ESRGAN `realesrgan-x4plus`
  4x, kept at 2x, its flat sky and horizon glow restored from the original so it meets the
  sky above without a seam), with a second copy in PAM's colours for the landscape behind the
  explosion; the explosion's own frames stay the filtered original frames, and under its dense
  cloud the landscape is the original one, as the frames were drawn on it. Only the upscalers'
  output images ship. Without those files they too are drawn as their pixels. The RAYSCRL sword is always its own sharp pixels. The 21 credit
  pictures ship as 1280x800 stills of the remaster itself, each taken from its part at the
  moment the original picture shows (`cargo run -p cred-stills --release`; they are snapshots,
  to be made again when a part's smooth look changes). `cargo run -p picture-review --release -- DIR`
  dumps each picture into `DIR`: at 1× (`src/`, and `art-src/` for the art recipe), filtered
  (`bicubic/`), as smooth draws it (`sharp/`), and the two side by side (`pairs/`, `crops/`);
  `--mag M` sets the output pixels per source column.

## Licence

MIT; see `LICENSE`.
