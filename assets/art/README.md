# Replacement art

PNGs in this folder replace the original pictures in the smooth style's picture effects. They
are embedded into `srr-picture` at build time (`build.rs`); without a file a picture is drawn
from its original pixels. Classic never reads them.

## What ships

Twenty-nine files. The reviewer chose every recipe by eye: the xBRZ leaves on 2026-11-20, and on
2026-11-28, from comparison sheets of two learned upscalers (Real-CUGAN and Real-ESRGAN), the
troll ("light de-dither > CUGAN se 4x no-den"), the lens face and MNTSCRL's sky (aspect
correction, then Real-ESRGAN `realesr-animevideov3` 4x) and the landscape band (aspect
correction, Real-ESRGAN `realesrgan-x4plus`, kept at 2x); PAM's explosion keeps its filter, as
asked. On 2026-12-02, from sheets of six looks, the owner chose look D, the lens face's recipe,
for BEGLOGO's title and JPLOGO's painting ("Let's use D for these two images."; LOGOS ruling
LG-A1). Where a shipped file differs from the chosen trial file, "Making the shipped files" below
says where and why. Eight are made by `scripts/art/make.sh`:

| file                  | size        | what                                                       |
|-----------------------|-------------|------------------------------------------------------------|
| `hillback-leaves.png` | 1280x800 RGBA | MNTSCRL's leaves (alpha = leaf, the blue fringe clear), xBRZ 4x |
| `hillback-sky.png`    | 1280x800 RGB  | MNTSCRL's sky, filled under the leaves: pixels made square, then Real-ESRGAN `realesr-animevideov3` 4x, flat top restored (learned upscaler) |
| `troll.png`           | 1280x1600 RGB | TECHNO's and PANICEND's troll: light de-dither, then Real-CUGAN 4x (learned upscaler) |
| `lens.png`            | 1280x800 RGB  | LNS&ZOOM's face: pixels made square, then Real-ESRGAN `realesr-animevideov3` 4x (learned upscaler) |
| `beglogo.png`         | 1280x1600 RGB | BEGLOGO's title (and GLENZ's held title): pixels made square, then Real-ESRGAN `realesr-animevideov3` 4x, flat white restored (learned upscaler) |
| `jplogo.png`          | 1280x1600 RGB | JPLOGO's painting: the painting alone, pixels made square, Real-ESRGAN `realesr-animevideov3` 4x, set into the source's own frame lines and black sides (learned upscaler) |
| `hoi.png`             | 1280x300 RGB  | the landscape band (ALKU, U2A, PAM's hold), without its stars: rows stretched, Real-ESRGAN `realesrgan-x4plus` 4x, lanczos to 2x, sky restored (learned upscaler) |
| `hoi-pam.png`         | 1280x300 RGB  | the same band in PAM's grade, the same recipe: PAM's landscape from the gate |

BEGLOGO draws `beglogo.png` through its fades: the fade from white and GLENZ's grey wipe go on
the art's display value as the palette fades an entry (`logos::fade::art_fade`), and the white
beyond the picture in a wide or tall frame is entry 1, pure white, which the art's flat white
meets exactly. JPLOGO's jelly reads only the strip, picture columns 70-253 (the frame lines and
the painting); its samples stay off column 69 and its level of detail rises where the jelly is
squashed; the blurred backdrop is still built from the strip's own pixels (a 2/255 difference in
mean at most, under a 0.2 gain).

RAYSCRL has no slot: its sword is drawn as its own sharp pixels (RAYSCRL spec §4.7). An xBRZ
`sword` file shipped from 2026-11-20 and was removed on 2026-11-26, when the reviewer asked for
the sword's sharp square pixels back. ENDLOGO has none either (LOGOS spec §4.4.1):
since 2026-11-28 smooth ENDLOGO draws its two nuts as geometry, and classic never reads art.

The two `hillback-*` files go together (one without the other is refused). MNTSCRL fades each
layer in the shader as the palette fades its group, so the art needs no palette.

TECHNO draws `troll.png` and its flash, and PANICEND squeezes it: the flash and PANICEND's fade
toward white go on the art's own 6-bit display value exactly as the palette puts them on an
entry's, and PANICEND's squeeze sums the art's own texels, so the troll is the same picture from
TECHNO's slide-in to PANICEND's line. Its columns left of 176 and right of 1107 (the picture's
black border, x 4) are never shown: they hold each row's edge texel, as the smooth pixel picture's
border does, so the filter reads the painting alone at its edge.

LNS&ZOOM draws `lens.png` as the face in the wipe and under and through the glass ball (the
ball's tint is the original's arithmetic on the art's display value), and builds the
rotozoomer's 256x256 tile from it at the art's scale (1024x1024 for 4x;
`lnszoom::textures::rotpic_from_art`): the original's crop (picture columns 32-287) and row
mapping (`y·10/11 − 18`, in the art's own rows), so the rotozoomer and its tilted floor show the
same face. Everything outside the painted area (picture x 47-282, y 6-189, x 4) is pure black, as
the picture's border is, so the face keeps its black border with black beyond, and the tile's
edges are black and it repeats without a seam.

`hoi.png` is the landscape band ALKU, U2A and PAM's hold draw (`landscape::LandscapeGpu`): the
canvas reads it at its 2x level (`canvas::ART_SCALE`), so it is shipped at 2x, 1280x300. It is the band without its stars: the smooth
style draws them itself (`landscape::stars`). Its flat sky is exactly the canvas's sky colour,
(0, 0, 12), so the band meets the star-field sky above it without a seam, and its horizon glow
is the model's smooth gradient in the original's colours (row by row); three star-coloured texels on the ridges that are not stars ((282, 98),
(376, 93), (628, 65) in the 640x150 band) keep their colours. The ground below the band
continues the band's own last rows (art rows 299 down to 244, mirrored). PAM re-grades the
landscape by palette index from its gate (`pam::grade`), which no colour mapping of an RGB file
can do exactly, so `hoi-pam.png` is the same band made by the same recipe from the graded
picture (`pam::pass::GRADE_ART`); the two go together. PAM's explosion frames are not art: they
stay the filtered original frames, added as their difference from the filtered original
background page, which cancels outside the explosion. Under the explosion's cloud the landscape
is the filtered picture without art, mixed in by the cloud's local density, so the art does not
show through dense cloud (`pam.wgsl` `pam_cover`).

The other 21, `cred-00.png` ... `cred-20.png` (1280x800, 8x), are the credit pictures as stills
of the remaster itself, made by `tools/cred-stills` (see "The credit stills" below).

For a comparison, `SRR_ART=off` in the environment hides every file from the player
(`srr_picture::art::ART_SWITCH`): smooth then draws each picture as it does without art (sharp
pixels, or the filtered original where the part filters it). The wiki's `art=off` stills use it.

## Convention

A file is the whole picture, named `<name>.png`, at a whole multiple k (2 to 8) of the picture
size below. 8-bit RGB or RGBA, sRGB. Alpha is read for `cred-*` and `hillback-leaves`
(straight alpha; it is premultiplied on load); elsewhere it is ignored.

| name                      | picture size | allowed k            | alpha read |
|---------------------------|--------------|----------------------|------------|
| beglogo, jplogo           | 320x400      | 2 to 8               | no         |
| troll                     | 320x400      | 2 to 8               | no         |
| lens                      | 320x200      | 2 to 8               | no         |
| hoi, hoi-pam              | 640x150      | 2, 4 or 8 only       | no         |
| hillback-leaves           | 320x200      | 2 to 8               | yes        |
| hillback-sky              | 320x200      | 2 to 8               | no         |
| cred-00 ... cred-20       | 160x100      | 2 to 8               | yes        |

hoi, hoi-pam: 2, 4 or 8x only (the canvas reads the band's 2x mip level). Smooth draws the band's stars
itself, at the positions found in `HOI.U` (`landscape::stars`), so a `hoi` must be painted without
its stars (sky where they were), or they show twice. The folder must hold only
`README.md` and lowercase `<name>.png` files; anything else fails `cargo test -p srr-picture`.

## Making the shipped files

Neither stage is needed to build or test: the files are committed. The xBRZ stage runs anywhere
with xbrz-cli, ffmpeg and GNU coreutils. The learned stage runs the Windows builds of
realcugan-ncnn-vulkan 20220728 and realesrgan-ncnn-vulkan 20220424 from WSL.

`XBRZ=/path/to/xbrz-cli scripts/art/make.sh [REVIEW_DIR]` regenerates `hillback-leaves.png`;
with `SRR_UPSCALERS=/path/to/upscalers` set it also regenerates `troll.png` (step 4),
`lens.png` (step 5), `hoi.png` and `hoi-pam.png` (step 6), `hillback-sky.png` (step 3),
`beglogo.png` (step 7) and `jplogo.png` (step 8):

1. `cargo run -p picture-review --release -- DIR` writes the 1x sources to `DIR/art-src/`
   (`hillback-leaves.png`, `hillback-sky.png`, the code is `mntscrl::art`; `hoi.png` and
   `hoi-pam.png`, the landscape band without its stars in HOI's colours and in PAM's grade, 640x150,
   from `landscape::canvas` and `pam::grade`). The script runs it into a temporary folder unless given `REVIEW_DIR`.
2. `hillback-leaves`: `xbrz-cli -f 4`. It keeps the alpha channel and blends colour
   weighted by alpha, so the cut-out's edge has no dark or bright rim.
3. `hillback-sky` (the learned stage, see step 4 for how it runs; also python3, standard library
   only). The source is `DIR/art-src/hillback-sky.png` (320x200).
   1. Aspect correction (a picture pixel is 5:6 on screen, 9 x 10.8 at 4K): ffmpeg
      `scale=iw*5:ih*6:flags=neighbor,format=gbrp,scale=320:240:flags=area+accurate_rnd,format=rgb24`.
   2. Real-ESRGAN `realesrgan-ncnn-vulkan.exe -n realesr-animevideov3 -s 4` (1280x960).
   3. ffmpeg `format=gbrp,scale=1280:800:flags=lanczos+accurate_rnd:param0=3,format=rgb24`.
   4. `scripts/art/sky_top.py`: the flat night sky at the top restored to palette entry 1,
      (8, 8, 28). The flat sky is the source's texels equal to entry 1 that are 4-connected to
      row 0 (9,103 texels: rows 0-9 and the flat sky below them). Each 4x pixel there takes entry
      1 in linear light with weight `clamp((d - 1)/4, 0, 1)`, d its distance in 4x pixels to the
      nearest texel outside the flat sky; the clouds are the model's.
   Steps 1-3 are the recipe chosen by eye from a comparison of upscalers; step 4 is the only
   change after it: the model darkened the flat sky to about (8, 8, 26) with a 1-level grain, and in
   portrait the smooth style continues entry 1 above the picture (ruling MS-P1), so the join
   would step. 139,566 of 1,024,000 pixels changed, by at most 5 levels, all on flat-sky texels
   (the weight ramps up over their first texel); the clouds are the model's, byte for byte.

The shipped files were made with ffmpeg 8.0.1 and xbrz-cli 0.3.0; another ffmpeg may round a
filter differently.

4. `troll` (an optional stage: it needs Windows programs, so it runs only when
   `SRR_UPSCALERS` names their folder, and otherwise leaves the committed `troll.png` alone).
   The source is `DIR/src/troll.png` (320x400, the picture with its black border).
   1. Each row's border, columns 0-43 and 277-319, takes the row's edge texel (column 44 or
      276): the smooth style's own picture (`techno::troll::painted_indices`). With the black
      border the model darkens the painting's edge columns (a dark seam on the stage) and
      brightens a halo inside the right edge.
   2. Light de-dither: ffmpeg `format=gbrp,nlmeans=s=2:p=3:r=7,format=rgb24` at 1x.
   3. Real-CUGAN `realcugan-ncnn-vulkan.exe -s 4 -n -1 -m models-se` (4x, no denoise; no aspect
      correction), straight to 1280x1600.
   4. The border columns of the result (0-175, 1108-1279) take each row's edge texel again
      (columns 176 and 1107), so nothing of the model's output there is read.
   The model's output was the same bytes on every run (RTX 3090). Steps 2-3 are the recipe chosen
   by eye from a comparison of upscalers; with steps 1 and 4 the painting away from its edges
   differs from that recipe's output by 0.8/255 on average (the `se`
   models' squeeze-excitation layers see the whole picture), 0.08 % of pixels by more than 8.
5. `lens` (the same optional stage). The source is `DIR/src/lens.png` (320x200, the whole
   picture with its black border).
   1. Aspect correction (a picture pixel is 5:6 on screen): ffmpeg
      `scale=iw*5:ih*6:flags=neighbor,format=gbrp,scale=320:240:flags=area+accurate_rnd,format=rgb24`
      (nearest neighbour to 1600x1200, then an area reduction to square pixels, 320x240).
   2. Real-ESRGAN `realesrgan-ncnn-vulkan.exe -n realesr-animevideov3 -s 4` (1280x960).
   3. ffmpeg `format=gbrp,scale=1280:800:flags=lanczos+accurate_rnd:param0=3,format=rgb24`
      (lanczos3 back to the picture's shape at 4x).
   4. Everything outside the painted area (picture x 47-282, y 6-189; art x 188-1131,
      y 24-759) is set to black: ffmpeg `crop=944:736:188:24,pad=1280:800:188:24:black`.
   Steps 1-3 are the recipe chosen by eye from a comparison of upscalers (the model's output was
   the same bytes on every run, RTX 3090); step 4 is the only change after it: the model and the lanczos step left a faint
   rim of up to 6 art texels (1.5 picture pixels) around the stones at the painted area's edge,
   up to 57/255; 3,431 of the 1,024,000 pixels changed, all outside the painted area.
6. `hoi` and `hoi-pam` (the same optional stage; also python3, standard library only). The
   sources are `DIR/art-src/hoi.png` and `DIR/art-src/hoi-pam.png` (640x150, the band without its
   stars).
   1. Rows stretched 2.4 times (on screen a band texel is 1 x 1.2 units, 12 x 14.4 px at 4K):
      ffmpeg `scale=iw:ih*12:flags=neighbor,format=gbrp,scale=640:360:flags=area+accurate_rnd,format=rgb24`
      (nearest neighbour to 640x1800, then an area reduction to 640x360).
   2. Real-ESRGAN `realesrgan-ncnn-vulkan.exe -n realesrgan-x4plus -s 4` (2560x1440).
   3. ffmpeg `format=gbrp,scale=1280:300:flags=lanczos+accurate_rnd:param0=3,format=rgb24`
      (lanczos3 to the 2x level the canvas reads).
   4. `scripts/art/hoi_sky.py`: the sky put right. The sky texels are the band's texels with
      green 0 (the flat sky and the horizon glow) and the star-coloured texels touching them (the
      three ridge texels); the glow texels are the sky texels bluer than the flat sky. The flat
      sky takes the source (upscaled by the canvas's own filter, a de-ringed Catmull-Rom in
      linear light) with weight `clamp((d - 0.5)/2, 0, 1)`, d its distance in 2x pixels to the
      nearest texel that is not sky, so it is the source's exactly more than 1.25 texels from the
      mountains. The glow keeps the model's smooth shape with a gain per 2x row and channel (in
      linear light, smoothed over 5 rows) that makes the row's mean the filtered source's, and it
      fades into the flat sky over four 2x pixels (`clamp((e - 0.5)/4, 0, 1)`, e the distance to
      the nearest glow texel). The mountains are the model's; the ridge texels' and one black sky
      point's 2x2 blocks are their source colour. The mask is HOI's band for both files
      (ruling `docs/superpowers/rulings/2026-11-29-hoi-glow.md`).
   Steps 1-3 are the recipe chosen by eye from a comparison of upscalers; step 4 is the only
   change after it: the model lifted the flat sky from (0, 0, 12) to about (0, 3, 17), a seam under the
   canvas's sky, lifted the glow's colours by up to 5 levels, and erased or tinted the ridge
   texels. All changed pixels are sky pixels but for the ridge texels' 12; the mountains are the
   model's, byte for byte.
7. `beglogo` (the same optional stage; also python3, standard library only). The source is
   `DIR/src/beglogo.png` (320x400; on screen a picture pixel is 1 wide by 0.6 tall).
   1. Aspect correction, so the model sees square pixels: ffmpeg
      `scale=iw*5:ih*3:flags=neighbor,format=gbrp,scale=533:400:flags=area+accurate_rnd,format=rgb24`
      (nearest neighbour to 1600x1200, then an area reduction to 533x400).
   2. Real-ESRGAN `realesrgan-ncnn-vulkan.exe -n realesr-animevideov3 -s 4` (2132x1600): the
      look chosen, D.
   3. ffmpeg `format=gbrp,scale=1280:1600:flags=lanczos+accurate_rnd:param0=3,format=rgb24`
      (lanczos3 back to the picture's shape at 4x, as the lens step).
   4. `scripts/art/flat_white.py`: the flat white restored. The background is palette entry 1,
      pure white; about 47 % of the texels have an all-white 3x3 neighbourhood (46.8 % away from
      the picture's edge), and the model left 8.0 % of that area at 248-254 in a channel. Smooth continues the white to the frame's
      edges and GLENZ holds the picture ten seconds, so the join and a faint mottle would show.
      The rule is `sky_top.py`'s: every source texel equal to (255, 255, 255) is flat white; each
      4x pixel there takes white in linear light with weight `clamp((d - 1)/4, 0, 1)`, d its
      distance in 4x pixels to the nearest texel that is not white, so the white is exact more
      than 1.25 texels from any other colour and the painting is the model's.
   Steps 1-3 are the recipe chosen by eye; step 4 is the only change after it: 148,873 of
   2,048,000 pixels changed (72,606 white texels), by at most 9 levels, all on white texels. The
   shipped file's steps 1-3 are the trial file the owner judged
   (`round13/cand/beglogo/asp-av3x4.png`), byte for byte.
8. `jplogo` (the same optional stage). The source is `DIR/src/jplogo.png` (320x400): the painting
   is columns 72-252, columns 70, 71 and 253, 254 are white frame lines, the rest black, with a
   small mark at columns 256, 257 (rows 0-26). The part shows the strip, columns 70-253 and a
   white border (`logos::picture::jplogo_strip`).
   1. The painting alone with 8 columns of its edge texels repeated on each side (197x400), so the
      model sees no hard black or white border (as the troll's step 1).
   2. Aspect correction as the title's: nearest neighbour to 985x1200, area to 328x400.
   3. Real-ESRGAN `realesrgan-ncnn-vulkan.exe -n realesr-animevideov3 -s 4` (1312x1600).
   4. ffmpeg lanczos3 to 788x1600 (the padded painting at 4x), and its inner 724 columns
      (32-755, the painting) set at art columns 288-1011 over a nearest-neighbour 4x enlargement
      of the source (`hstack` of three crops, no conversion), so the frame lines, the black sides
      and the mark are the source's own texels exactly and nothing the strip reads outside the
      painting is the model's.
   Steps 1-4 up to the placing are the trial file the owner judged
   (`round13/cand/jplogo/asp-av3x4.png`, 788x1600), byte for byte; the placing is the only step
   after it. Every texel outside columns 288-1011 equals the source's (a test checks it).

**Licence.** xbrz-cli (crates.io `xbrz-cli` 0.3.0) and the xbrz-rs library it uses are
GPL-3.0-only. They are only run, offline,
as a tool; only the images they write are shipped, as data. No xBRZ code is linked into or copied
into this program, and none may be.

The shipped `beglogo.png` and `jplogo.png` were made from the trial outputs of steps 1-3 (1-4
up to the placing, for the jelly) that the owner judged on 2026-12-02, with the step after them
(the flat white; the placing) run by the script's own commands. The script's steps before the
model were run too and give the sizes above (533x400, 328x400); its model and lanczos steps for
these two were not re-run when they shipped.

**Learned upscalers.** `troll.png` was made with Real-CUGAN: realcugan-ncnn-vulkan release
20220728 (Windows build, by nihui; MIT licence; https://github.com/nihui/realcugan-ncnn-vulkan/releases,
`realcugan-ncnn-vulkan-20220728-windows.zip`) with its bundled `models-se` weights (Real-CUGAN,
by bilibili; MIT licence), run on an RTX 3090. `lens.png` was made with Real-ESRGAN:
realesrgan-ncnn-vulkan release 20220424 (Windows build, by xinntao and nihui;
https://github.com/xinntao/Real-ESRGAN/releases, `realesrgan-ncnn-vulkan-20220424-windows.zip`;
the package ships no licence file, so its licence is the Real-ESRGAN repository's BSD-3-Clause) with its bundled `realesr-animevideov3` weights (Real-ESRGAN, by xinntao; BSD-3-Clause
licence), on the same card, and so were `beglogo.png` and `jplogo.png`; `hoi.png` and `hoi-pam.png` with the same program and its bundled
`realesrgan-x4plus` weights (BSD-3-Clause), and `hillback-sky.png` with its `realesr-animevideov3`
weights again. Like xBRZ, the programs are only run, offline, as tools, and only the
images they write ship, as data: none of their code or weights is in this repository or the
executable.

## The credit stills

`cargo run -p cred-stills --release` writes all 21 `cred-NN.png` here in about 15 s
(`--only 4,5` for some, `--out DIR` elsewhere, `--frames DIR` to also keep each full render).
For each slot in `tools/cred-stills/src/table.rs` it renders the slot's part at its tick in the
default smooth look, 4:3 at 2560x1920, clamps it to the display range,
reduces it by area in linear light to 1280x800 (a picture row is 1.2 units, so the 4:3 frame's
2560x1920 maps onto 1280x800 and circles stay round on screen), applies the slot's mask, and
writes the PNG: RGB when opaque, else RGBA with straight alpha (premultiplied on load).

| slot | part | tick | mask | notes |
|---|---|---|---|---|
| 00 | alku | 4656 | opaque | Code/Psi/Trug/Wildfire; the original's text was edited; the learned `hoi` band (2026-11-28) |
| 01 | u2a | 1330 | opaque | the original is staged; the closest pose, three ships in frame; the learned `hoi` band |
| 02 | pam | 324 | opaque | the explosion (today's filter) over the learned `hoi-pam` landscape |
| 03 | beglogo | 161 | opaque | the learned `beglogo` title (2026-12-02) |
| 04 | glenz | 1541 | edge black | |
| 05 | tunneli | 745 | edge black, soft closing 16 px | the black between dense dots kept |
| 06 | techno | 647 | opaque | smooth's circles, without the original's aliasing |
| 07 | techno | 1506 | opaque | |
| 08 | techno | 3748 | rectangle x 44-277 of 320 | the troll painting without its stage; the learned `troll` (2026-11-28) |
| 09 | mntscrl | 409 | opaque | the learned `hillback-sky` (2026-11-28) behind the leaves |
| 10 | lnszoom | 597 | edge black | no pentagram (edited into the original); the learned `lens` face (2026-11-28) |
| 11 | lnszoom | 2667 | edge black | the tilted floor (LNS&ZOOM spec §4.5): faces upright in rows to the horizon, tiled from the learned `lens` |
| 12 | plzpart | 719 | opaque | the full 4:3 frame (the original is letterboxed) |
| 13 | plzpart | 3084 | edge black | |
| 14 | minvball | 1487 | edge black | the ring out on the floor |
| 15 | rayscrl | 1020 | opaque | the sword as sharp pixels (RAYSCRL spec §4.7) |
| 16 | 3dsinfld | 549 | sky | the night sky cut out down to the ridge; CRED's backdrop behind it |
| 17 | jplogo | 262 | opaque | the jelly with its stage; the learned `jplogo` painting (2026-12-02) |
| 18 | u2e | 1138 | opaque | the full 4:3 frame (the original is letterboxed) |
| 19 | endlogo | 358 | edge black | smooth's 3D nuts (LOGOS spec §4.4.1) at the painting's pose, in the hold |
| 20 | cred | 7429 (screen 20, tau 169) | glow | CRED's own screen, rendered 6 times, each showing the last |

Masks: *edge black* makes the near-black (every channel at most 6/255) connected to the frame's
edge transparent, the edge soft over about a pixel, and checks that the transparent share is
within 12 points of the original picture's background share; *soft closing* also keeps black
where artwork is dense around it; *rectangle* keeps a rectangle; *glow* fades the alpha with
brightness (2/255 to 24/255) so a dim, not black, surround blends into CRED's backdrop; *sky*
cuts out a sky over a landscape: each row's sky colour is followed down from the top row, and
down each column alpha eases from 0 to 1 as a pixel's colour leaves its row's sky (summed
channel difference 3/255 to 24/255) and never falls again, so the whole sky goes, its bright
band at the horizon too, the sky's share is taken out of the edge pixels' colour, and nothing
below the ridge is cut.

Last taken on 2026-12-02, for `cred-03` and `cred-17` (the new BEGLOGO and JPLOGO art); a full
re-run then wrote the other 19 byte for byte as committed. No CRED golden shows those two screens,
so none was re-blessed.

**These are snapshots.** When a part's smooth look changes, run the tool again, look at the
pictures, re-bless the CRED smooth goldens (`SRR_BLESS=1 cargo test -p credscrl`) and commit the
files. On one adapter a re-run writes the same bytes; another adapter may round a value
differently here and there, so the files are committed rather than made at build time.

## Making another

1. Get the 1x picture: `cargo run -p picture-review --release -- DIR` writes
   `DIR/src/<name>.png` for every picture.
2. Upscale it, for example 4x with xBRZ (use `-f 4` for hoi; 6x is not allowed there):
   `xbrz-cli -f 4 -o assets/art/<name>.png DIR/src/<name>.png`
3. `cargo test -p srr-picture` validates the folder (known name, lowercase `.png`, 8-bit RGB or
   RGBA, allowed whole multiple), then rebuild to embed the files.
