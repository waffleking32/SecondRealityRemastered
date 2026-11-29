# Rulings of the learned-art round (2026-11-28)

The owner chose, by eye, from comparison sheets of two learned upscalers (Real-CUGAN and
Real-ESRGAN; trial notes in `~/.cache/srr-scratch/round8/NOTES.md` and `round9/NOTES.md`):

> "Nice! Here's what I like.
> TROLL: LIGHT DE-DITHER > CUGAN se 4x no-den
> LENS: ESRGAN alt: asp > animevideov4 x4
> HOI: ESRGAN asp > x4plus > 2x (photo model)
> MNTSCRL sky: ESRGAN BEST
> PAM explosion: Keep the filter we use today. This filter only applies to the explosion right? Not the background."

One section per picture. Classic is byte-identical throughout (classic never reads art; no
`*-classic-*` golden changed). Measurements are on Dozen (RTX 3090) unless stated; frames are
`--frames` exports (never dithered). "Before" is the build the owner reviewed
(`~/.cache/srr-scratch/round10/bin/remastered`). Only the upscalers' output images ship; none of
their code or weights is in the repository (`assets/art/README.md`).

## TROLL (TECHNO, PANICEND): light de-dither, then Real-CUGAN se 4x, no denoise

### The recipe

`assets/art/troll.png`, 1280x1600 RGB (4x), made by the optional learned stage of
`scripts/art/make.sh` from picture-review's `src/troll.png` (unchanged since the trial: same
bytes):

1. Each row's black border (columns 0-43 and 277-319) takes the row's edge texel (column 44 or
   276): the smooth style's own picture, `techno::troll::painted_indices`.
2. ffmpeg 8.0.1 `format=gbrp,nlmeans=s=2:p=3:r=7,format=rgb24` at 1x (the trial's "light
   de-dither").
3. Real-CUGAN: realcugan-ncnn-vulkan 20220728 (Windows, MIT), `-s 4 -n -1 -m models-se` (MIT
   weights). No aspect correction, as chosen.
4. The result's border columns (0-175 and 1108-1279) take each row's edge texel again (columns 176
   and 1107).

Steps 2 and 3 alone, on the source with its black border, reproduce the owner's trial file
(`round10/chosen/troll-trial.png`) byte for byte. Steps 1 and 4 are the one deviation, at the
painting's edge:

- The model saw the black border as part of the picture. In the trial file the painting's first
  art column (176) is about 33 % darker than the source's column 44 (mean RGB 49/55/87 against
  74/84/127), the model bleeds into the border (column 175: 3/5/21), and the last columns before
  the right edge are brightened (1105: 100/106/154 against the source's 90/94/132). Drawn on the
  stage this is a dark seam: in TECHNO at rest the two output pixels inside the painting's left
  edge averaged 76.4 luma with the trial file against 85.1 for the pixel picture.
- With the border filled first, the edge columns match the source (column 176: 74/85/127) and the
  seam is gone (85.4 against 85.1 on the left, 95.9 against 95.6 on the right; 9:16 the same).
- The rest of the painting is the owner's look: away from the edges (art columns 240-1043) the
  file differs from the trial by 0.77/255 on average, 0.075 % of pixels by more than 8, worst 22.
  (The `se` models' squeeze-excitation layers pool over the whole picture, so the border's
  change reaches every pixel a little.) Over all painted columns: mean 1.0, 1.05 % by more than 8,
  the larger differences being the repaired edge columns.

Size: 1,213,675 bytes (PNG, `-pred mixed`). The release executable went from 29,397,424 to
31,191,960 bytes (the troll, and `cred-08.png` below).

### TECHNO: the flash is the palette's, exactly

`techno.wgsl` (`troll_smooth`) added the flash's 6-bit offset to art in linear light, an
approximation. Now it is the palette's form on the art's own display value:
`decode6(min(63·encode(own) + fade, 63))`. Tests (`effects/techno/tests/techno_golden.rs`), with
art that is the troll itself (4x, nearest; `techno::troll::painted_rgba`) in a 2400x2400 frame
where the art is magnified (a column 10 pixels, a row 6):

- `the_art_takes_the_palettes_fade_exactly`: at fades 0, 1.5, 9, 24, 37.5 and 45, every pixel in
  the middle quarter of a painted pixel is the palette's colour plus the fade within one 8-bit
  level, as the index path's is. The old linear form fails it.
- `the_art_path_is_the_index_path`: reduced to 1x (a block a picture pixel), art and index paths
  agree: at most 3 % of blocks off by more than 3, none by more than 20, and no fade adds more
  than half a point to the unfaded share (measured 2.6 %, worst 18, at every fade: the art is
  filtered and the index path sharp; the fade adds nothing).
- `the_bundled_troll_sits_on_its_stage`: with the shipped file, at rest in 16:9 and 9:16, the
  stage beside the painting is the index path's within one level, and the edge's luma is within
  4 of the pixel picture's (the trial file fails it by 8.6).
- `art_never_runs_the_enhancer`. The index-path tests now build the pass without art
  (`TechnoPass::with_art(.., None)`), so they still test that path.

`TechnoPass::with_art` (`effects/techno/src/pass.rs`) takes the art; `new` passes the bundled
file. Seen in the player (4K 16:9 and 9:16): the slide-in, the ripple and every flash frame, and
the hold; the flash's whiteness matches the pixel picture's frame for frame.

### PANICEND: the squeeze is the art's

The squeeze's box filter read prefix sums of the original pixels, so with art the band turned
back into the original's pixels as the box filter took over (its weight reaches 1 at a squeeze of
4), and the fade toward white was a linear-light mix. Now (`effects/panicend`):

- `sums::ArtSums`: with art, the prefix sums are of the art's own texels (932x1601 for 4x, each
  texel's 6-bit display value), and the glow's colour is the art's mean.
- `panicend.wgsl`: the sums carry their texels per picture pixel (`mean.w`); `box_column`,
  `prefix` and the band's least row height (one sums row) follow it; art columns are filtered as
  the art is (de-ringed Catmull-Rom while an art column is at least an output pixel, handing over
  to an area box of the art columns under the pixel as they are minified; `art_columns`). The
  index path is unchanged (one texel a pixel).
- The fade on art is the palette's, `(f·63 + v·(64 − f))/64` on the art's display value.

Tests (`effects/panicend/tests/panicend_golden.rs`):

- `the_art_path_is_the_index_path`: nearest art against the decoded picture at t 0, 0.5, 1, 1.5,
  2, 3, 4, 8, 12, 20 and 30, reduced to 10x6 blocks: at most 3 % off by more than 3, none by more
  than 24 (measured 2.6 %, worst 18 at rest; worst 21 at 1; from 3 on worst 4 or less).
- `the_squeeze_reads_the_art_not_the_pixels`: art that is a different picture (the troll with its
  channels turned) squeezes as that picture, within 3 levels on 99 % of the band's blocks; with
  the original's sums 99.96 % of them were off, worst 77.
- `the_art_takes_the_palettes_fade_exactly` (t 0 and 0.5), `art_never_runs_the_enhancer`,
  `the_seam_holds_with_and_without_art` (TECHNO's last frame is PANICEND's first, index path and
  nearest art), and the existing `smooth_starts_where_techno_ends` with the shipped file.
- `sums::tests::the_arts_sums_are_the_pictures_for_the_picture_itself`.

Seen in the player (4K, both shapes): t 0 is TECHNO's last frame, the flash at 1, the squeeze at
2.3 (box filter fully in) shows the art's smooth chest and thighs, not the pixels, and the fade
to white and the line follow.

### Goldens re-blessed (smooth only, the troll's new look)

`techno-3505-smooth-{320x180,180x320}`, `panicend-{1.5,4,30}-smooth-{320x180,180x320}`. No
classic golden changed, and no other part's.

### The credit still

`cred-08.png` (CRED's slot 8, TECHNO at tick 3748, the troll painting) is a still of the
remaster, so it was taken again with `cred-stills --only 8` (215,470 to 792,121 bytes: the
smooth art compresses less than blocks). The CRED goldens stay within tolerance.

### Left to the owner's eye

- The look itself, at 1:1 in the player (sheets in `~/.cache/srr-scratch/round10/troll/sheets/`):
  the face, chest pattern and emblem as the trial sheet showed them, with the 5:3 stretch of the
  un-corrected recipe.
- The painting's edges, now clean on the stage (`techno-hold-edge-1to1.png`).
