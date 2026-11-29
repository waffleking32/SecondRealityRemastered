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

## LENS (LNS&ZOOM's face): aspect correction, then Real-ESRGAN realesr-animevideov3 4x

The owner wrote "ESRGAN alt: asp > animevideov4 x4". There is no animevideov4: the sheet's cell
was "ESRGAN alt: asp > animevideov3 x4" (`round9/cand/lens/esr-asp-av3x4.png`, the same bytes as
`round10/chosen/lens-trial.png`), so that is what ships.

### The recipe

`assets/art/lens.png`, 1280x800 RGB (4x), made by the optional learned stage of
`scripts/art/make.sh` from picture-review's `src/lens.png` (regenerated at the branch head: the
same bytes as the trial's input, md5 29d42e34...):

1. Aspect correction (a picture pixel is 5:6 on screen, 9 x 10.8 at 4K): ffmpeg 8.0.1
   `scale=iw*5:ih*6:flags=neighbor,format=gbrp,scale=320:240:flags=area+accurate_rnd,format=rgb24`.
2. Real-ESRGAN: realesrgan-ncnn-vulkan 20220424 (Windows, BSD-3-Clause),
   `-n realesr-animevideov3 -s 4` (BSD-3-Clause weights), 1280x960.
3. ffmpeg `format=gbrp,scale=1280:800:flags=lanczos+accurate_rnd:param0=3,format=rgb24`.
4. Everything outside the painted area (picture x 47-282, y 6-189; art x 188-1131, y 24-759)
   black: `crop=944:736:188:24,pad=1280:800:188:24:black`.

Steps 1-3 reproduce the owner's trial file byte for byte (the model's output too: re-runs on the
RTX 3090 write the same bytes). Step 4 is the one deviation. Round 3's border policy is that the
face keeps its black border with black beyond; the model and the lanczos step left a faint rim
around the stones at the painted area's edge, up to 6 art texels (1.5 picture pixels) out and up
to 57/255. 3,431 of the 1,024,000 pixels changed (mean 0.003/255 over the file), all outside the
painted area; nothing of the face changed. The outermost rows and columns were black already, so
the clamping sampler continues black beyond the picture. 575,354 bytes (`-pred mixed`).
The release executable went from 31,191,960 to 32,145,744 bytes (the face, and the two
retaken credit stills below).

### What LNS&ZOOM does with it (`effects/lnszoom`)

- The face (wipe, the face, the ball) was already drawn from `lens` art when present: filtered,
  the ball's tint the original's arithmetic on the art's display value. One fix: through the ball
  the level of detail for art was the view's alone (`picture_pixels_lod` keeps a picture's `lod`
  for art), so where the ball's map minifies (its rim) the art was sampled too fine. Now
  `level_for` (`lnszoom.wgsl`) measures the footprint in the art's own texels, as the index path
  does in its pixels. The rim is smooth at 4K (sheet `wide-1000-rim-1to1.png`).
- The rotozoomer: its tile `rotpic` was built from the original's pixels, so with face art the
  part switched from the upscaled face to the original pixels at the flash. Now
  `textures::rotpic_from_art` builds it from the art at the art's scale (1024x1024 for 4x): tile
  texel (x, y) is art texel (x + 32k, `rotpic_row(y)`), `rotpic_row(y) = y·10/11 − 18k`, the
  art's row 0 outside the face, as `MAIN.C:358-368` builds it from the pixels (at k = 1 it is the
  original's `rotpic`, texel for texel). The row mapping is applied in the art's own rows, so a
  row repeats every eleventh art row (a quarter picture row), not a whole picture row; the
  tile's edges are the art's black border, so it repeats without a seam; its mips are the CPU box
  chain (power-of-two, so they wrap exactly) and the sampler repeats. It is drawn filtered, as art
  is: `lod_rot` (`pass.rs`, flat rotozoomer) includes the art's scale, and the tilted floor's
  level comes from `level_for`.
- `LnszoomPass::with_art` takes the art; `new` passes the bundled file. The flash (1196), the
  phases and the whitening are unchanged: the mean luma of every 120 fps frame from 1185 to 1220
  and from 3160 to 3196 is the before player's within 1 level, the flash at the same frame.

### Shimmer on the tilted floor

120 fps, half a second from tick 2766 (the far zoom-out), 3840x2160 and 2160x3840, before and
after, frame-to-frame change per depth band (`round10/lens/tools/flicker.sh`): the change of
4-row strip means relative to their level, far / middle / near:

| | 16:9 | 9:16 |
|---|---|---|
| before | 5.44 % / 7.20 % / 10.67 % | 6.32 % / 9.15 % / 16.22 % |
| after  | 5.40 % / 7.16 % / 10.63 % | 6.29 % / 9.10 % / 16.16 % |

The higher-resolution tile does not shimmer more (the per-pixel mean change, which includes the
motion, is within 1.3 % too).

### Tests

- `textures::tests`: `rotpic_from_the_picture_is_rotpic` (k = 1 is the original's tile),
  `rotpic_from_art_is_the_arts_crop` (2x and 4x, every texel, the rows stepping 10 in 11).
- `tests/art.rs`: `the_shipped_face_keeps_its_black_border` (every texel outside the painted area
  black, the tile's edges black); `the_art_path_is_the_index_path` (nearest 4x art of the picture
  against the index path: the face at tick 300 within 2 levels in every pixel's middle quarter;
  the ball at 1000 reduced to 1x, 0.96 % of blocks off by more than 3, worst 20; the flat,
  magnified rotozoomer within 2 levels wherever both tiles name the same picture pixel, 60 % of
  the interior pixels); `the_rotozoomer_reads_the_art` (art with its channels turned: the
  rotozoomer and the face show the turned picture); `classic_ignores_the_art` (classic frames
  with and without art byte-identical); `the_bundled_face_keeps_its_black_border` (on screen, 16:9
  and 9:16, wipe, face and ball).
- The index-path checks (`smooth_face_is_the_picture`, `the_rotozoomer_shows_rotpic_pixels`,
  `the_smooth_face_keeps_its_black_border`, `the_tilted_floor_is_the_cpu_reference`) build the
  pass without art; `far_field_flicker` passes the pass's scale.

### Goldens re-blessed (smooth only)

`lnszoom-{20,530,1000,1500,1896,2448,2796,3100}-smooth-{320x180,180x320}` (all 16 smooth
LNS&ZOOM goldens; 6.7 % to 64 % of pixels moved). No classic golden changed.

### The credit stills

`cred-10.png` (lnszoom 597, the ball) and `cred-11.png` (lnszoom 2667, the tilted floor) are
stills of the remaster, so they were taken again with `cred-stills --only 10,11`.

### Left to the owner's eye

- The face in the player at 1:1 (sheets in `~/.cache/srr-scratch/round10/lens/sheets/`): the
  airbrushed skin and soft cracks of the trial cell, now also on the rotozoomer and the floor.
- The ball over the art (`wide-1000-rim-1to1.png`) and the far floor in motion.

## HOI (the landscape band behind ALKU, U2A and PAM): aspect correction, Real-ESRGAN x4plus, kept at 2x

The owner's cell "ESRGAN asp > x4plus > 2x (photo model)" is `round9/cand/hoi/esr-asp-x4plus.png`,
the same bytes as `round10/chosen/hoi-trial.png`. This path had never carried real art (only
test art): it is now checked end to end.

### The recipe

`assets/art/hoi.png`, 1280x300 RGB (2x, the level the canvas reads: `canvas::ART_SCALE`), made by
the optional learned stage of `scripts/art/make.sh` from picture-review's new `art-src/hoi.png`:
the band without its stars, written from `landscape::canvas::build(..).smooth.band()` (the same
bytes as the trial's star-free input, which `round8/tools/destar.py` made by the same rule).

1. Aspect correction (a band texel is 1:2.4 on screen): ffmpeg 8.0.1
   `scale=iw:ih*12:flags=neighbor,format=gbrp,scale=640:360:flags=area+accurate_rnd,format=rgb24`
   (the trial's exact area reduction; `iw*5` in x, as the lens's chain has it, rounds a few
   texels differently by up to 3 levels, so it is left out).
2. Real-ESRGAN: realesrgan-ncnn-vulkan 20220424 (Windows, BSD-3-Clause),
   `-n realesrgan-x4plus -s 4` (BSD-3-Clause weights), 2560x1440.
3. ffmpeg `format=gbrp,scale=1280:300:flags=lanczos+accurate_rnd:param0=3,format=rgb24`.
4. `scripts/art/hoi_sky.py`: the sky restored from the source (below).

Steps 1-3 reproduce the trial file byte for byte (the model's 4x output too: the same bytes as
round 9's `asp-x4plus.png`). The isolated stage of `make.sh` reproduces both shipped files byte
for byte. Sizes: `hoi.png` 175,603 bytes, `hoi-pam.png` 152,339 bytes. The release executable
went from 32,145,744 to 32,761,592 bytes (the two bands and the three retaken credit stills).

### The two defects the judges found, fixed without touching the mountains

- **The sky.** The model lifts the flat sky from (0, 0, 12) to about (0, 3, 17) and shifts the
  horizon glow (its dark end gains green and blue: (0, 0, 16) became 1.3/2.5/20.4 on average). The
  canvas's sky above the band is the palette's (0, 0, 3), 8-bit (0, 0, 12), so the trial file
  would draw a lighter band of sky with a seam along its top edge (plain in a contrast-stretched
  crop). Step 4 treats as sky every band texel with green 0 (the flat sky and the glow, 63,045 of
  96,000 texels) and puts the source back there: each 2x pixel takes the source upscaled by the
  canvas's own filter (de-ringed Catmull-Rom in linear light) with weight
  `clamp((d - 0.5)/2, 0, 1)`, d its distance in 2x pixels to the nearest texel that is not sky. So
  the sky more than 1.25 texels from the mountains is the source's exactly (248,684 pixels), the
  silhouette fades from the model's mountain into the source's sky over two 2x pixels (1,966
  pixels), and the glow is the source's. On screen, a contrast-stretched 1:1 crop of ALKU at 4K
  (`sheets/alku-3000-seam-stretch.png`) shows no line where the band meets the sky.
- **The ridge texels.** `landscape::stars` keeps three star-coloured texels because they touch
  the mountains: (628, 65) is a bright grey point (121, 121, 121) at the top of the right-hand
  mountain's peak, (282, 98) and (376, 93) are dim mauve points (24, 12, 24) on ridges in the
  glow. Today each shows as a soft point of its colour. The model kept the grey one tinted cyan
  (117/131/135 .. 137/146/154) and erased the two mauve ones (to 10, 0, 27 and 2, 3, 22). Step 4
  counts them as sky (star-coloured and touching green 0: exactly these three) and sets each
  one's 2x2 block to its source colour, so each is again a point of its own colour, crisper than
  before (`sheets/u2a-ridge-628.png`).

Against the trial file 250,377 of 384,000 pixels changed (mean 1.66/255 over the file, worst 39
at the glow), all of them on sky texels except the ridge texels' 12 pixels: the mountains, rock
and ice are the trial's, byte for byte.

### PAM: one RGB file cannot serve both landscapes, so a second file, `hoi-pam`

PAM draws HOI's landscape in its hold (U2A's last frame continues into it) and, from the gate,
the landscape in PAM's grade (`pam::grade::grade_panorama`: palette entries 0-52 become
`PAL.PAL[LUT[p]]`). The grade is a function of the palette index. On the 28 colours the band uses
it is also a function of colour, but not a separable or affine one: the glow's colours stay as
they are (24, 0, 32 stays), while the mountains' ramp darkens unevenly (24, 24, 45 becomes
16, 16, 32; 73, 89, 117 becomes 53, 61, 81) and the bright ridge texel (121, 121, 121) becomes
dark (20, 20, 28). The model's output has continuous colours between those 28, so any colour
mapping would be an invented interpolation. Instead `assets/art/hoi-pam.png` is made by the same
recipe from picture-review's `art-src/hoi-pam.png` (the same star-free pixels through the graded
palette), its sky restored the same way with HOI's sky mask (the pixels are the same). The
model draws the same mountains in PAM's colours (`round10/hoi/look/pam-vs-hoi.png`).

- New slot `hoi-pam` (`crates/srr-picture/src/art.rs`: 640x150, 2x/4x/8x, no alpha).
- `LandscapeGpu::with_art` (`effects/landscape/src/gpu.rs`) takes the band's PNG or `None`;
  `new` passes the bundled `hoi`. `PamPass::with_art` (`effects/pam/src/pass.rs`) takes both;
  `new` passes `hoi` for the hold and `pam::pass::GRADE_ART` (`hoi-pam`) for the grade.

### The owner's question about PAM

"PAM explosion: Keep the filter we use today. This filter only applies to the explosion right?
Not the background." Before this round the soft filter (`picture_sample`, de-ringed Catmull-Rom)
was used for the explosion frames and also for the landscape behind them. Now the landscape behind
them is the upscaled art (`pam.wgsl:116`, `landscape_view` over the canvas composed from
`hoi-pam`), and the explosion frames stay filtered as today (`pam.wgsl:95-104`, `pam_delta`:
the frame and the original background page, both through `picture_sample`). Nothing about the
explosion changed.

The explosion is added as its difference from the filtered original background page, weighted
by the frame's mask coverage. Outside the mask that difference is zero whatever the canvas is, so
no ghost of the old landscape and no halo can appear there:
`the_explosion_cancels_outside_its_mask_on_the_art` checks it through every key frame with no
wash in both shapes. The stars under the explosion still pass
`stars_under_the_explosion_stay_sharp_points` with the art.

### Fix round: the art no longer shows through the dense cloud

A reviewer found the background art printed onto the explosion. The shader composed
`lin = base + d` with `base` the art canvas and `d = coverage·(frame − page)`, frame and page both
filtered from the original 1x pictures. Under opaque cloud that is `cloud + (art − filtered
page)`: the art's detail beyond the filtered page came through at full strength, however dense the
cloud. At PAM 300 crisp diagonal rock edges cut through the thick cloud over the right-hand rock
where today's build shows soft cloud (`round10/review-hoi-sky/c/pam300-rock.png`). That broke the
owner's ask that the filter stay on the explosion and the explosion keep today's look.

The fix (`effects/pam/src/pam.wgsl`, `pam_cover` and its use in `pam_smooth`): under the
explosion the landscape is the graded canvas without art, the filtered picture the frames were
drawn on, mixed in by how much the explosion covers it:

- `base += cover · (plain − art)`, both canvases sampled by the same call
  (`landscape_smooth_canvas_of`, `effects/landscape/src/landscape.wgsl`, which now takes the canvas
  texture as an argument; the bound canvas's results are unchanged).
- `cover = mask · smoothstep(0.005, 0.04, m)`. `mask` is the frames' mask coverage, the same as D's
  weight, so `cover` is 0 outside the explosion and there the landscape is exactly the art.
  `m` is the largest channel of the frame's difference from the page in linear light, read at
  frame mip level 2 (about 4x4 frame pixels round) and blended between the two frames as D is.
  It is a local density: dense or strongly coloured cloud takes today's landscape, and where
  the frame is barely different from the page (the thin edge of the cloud) the art shows through.
- PAM uploads the graded landscape a second time without art (`PamPass::plain`) and binds its
  canvas at `@binding(7)`. Without art it binds the grade's own canvas and the sum is unchanged.

The thresholds were chosen in the player: 0.02-0.08 still left faint rock lines in the cloud at
PAM 300, and 0.005-0.04 matches today's cloud there in 16:9 and 9:16. Sheets (before = no art,
round8 head, fix) are in `~/.cache/srr-scratch/round10/fix/sheets/`: `pam300-rock.png`,
`pam300-rock-1to1.png`, `pam300-rock-1to1-b.png`, `pam300-tall-rock-1to1.png`, `pam330-diff.png`
and `pam330-ground-1to1.png`. On the ground outside the cloud the art is unchanged.

Test: `the_dense_cloud_is_todays_frame` (`effects/pam/tests/art.rs`). Through key frames 22-30,
at 640x360 and 360x640, it takes every output pixel whose frame pixel has the mask for 3 pixels
round, where the frame is at least 0.12 from the page on average. Each such pixel must be within
2 levels of the path without art. It failed before the fix (`[64, 74, 111]` against
`[63, 75, 108]` at tick 301) and passes after it.

Re-blessed (smooth only, the explosion's ticks): `pam-{214,262,300,330,352}-smooth-{320x180,180x320}`.
The hold (100, 198), the white (370) and every classic golden are unchanged. `cred-02.png` (pam
324) was taken again with `cred-stills --only 2` (468,338 to 467,520 bytes): the rock pattern in its
cloud is gone (`round10/fix/sheets/cred-02.png`).

### ALKU and U2A in the player

The before and after players were compared on 4K exports, 16:9 and 9:16: ALKU at 2700 (fading in),
2800, 3000, 3500 (text), 4200, 5000 (the pan) and 5540; U2A at 0, 400, 800, 1200 and 1551 (ships);
PAM at 100, 198, 214, 262, 300, 330 and 352. Sheets are in `~/.cache/srr-scratch/round10/hoi/sheets/`.
The fade from black, the text and ships in front, and the stars on top are unchanged. The ground
below the band continues the band's own art rows with no line in 9:16, where most of it shows
(`u2a-tall-ground-*.png`). The hand-overs hold: the mean luma of ALKU 5540 is the same as U2A 0
(28.61 against 28.60), and U2A 1551 matches PAM 100 (28.60). After the change the frames' mean
luma is about one level lower than before (for example 29.80 to 28.60 at the hand-overs): the
model's ice has more contrast and is less bright on average.

### Tests

- `effects/landscape/tests/art.rs`:
  - `the_bundled_band_is_two_times`.
  - `the_art_agrees_with_the_band`: at 2x, boxed to 1x in linear light, a channel is off from
    the star-free band by at most 2.5 levels on average, never by more than 32, and by more than
    16 on at most 0.5 %. Shipped: 1.49, 24.4 and 0.08 %. The trial file is 3.14 on average and
    fails.
  - `the_art_sky_is_the_canvas_sky`: every 2x texel whose sky surrounds it by 2 texels, and the
    first 120 rows, is exactly (0, 0, 12). That is 199,572 pixels.
  - `the_ridge_texels_are_kept`.
  - `the_canvas_reads_the_bundled_art_without_a_seam`: canvas rows 798-801 are within 1/1024 of
    the sky in every column (linear light), and the ground's first row continues the band's last.
  - `without_art_the_band_is_the_picture`.
  - The 1x-canvas checks in `landscape_gpu.rs` (`the_canvas_is_sky_band_and_ground`,
    `the_smooth_landscape_is_the_filtered_canvas`) now build without art, so the index path is
    still tested.
- `effects/pam/tests/art.rs`:
  - `the_graded_band_is_the_grade_at_two_times`: the same bounds against the graded band
    (shipped: 1.11, 17.7, 0.003 %), PAM's sky exact, and the ridge texels in their graded colours.
  - `the_pass_reads_each_band`: the hold reads `hoi` and the grade reads `hoi-pam`, texel for
    texel. Without art both are 640x150.
  - `the_explosion_cancels_outside_its_mask_on_the_art`: 640x360 and 360x640, the band's rows
    away from the stars. Every pixel whose frame pixel and 3 around are the background page is
    within 1/255 of the first key frame's. The test fails the same way, on the stars, without
    art, so stars are excluded rather than allowed for.
- `crates/srr-picture/tests/art.rs`: `the_landscape_bands_have_their_sizes_and_scales`. The
  folder test sorts by name (`hoi` before `hoi-pam`).

### Goldens re-blessed (smooth only)

- `alku-{2730,3550,4600,5200,5420,5551}-smooth-{320x180,180x320}`
- `u2a-{500,1100,1250,1320,1400,1545}-smooth-{320x180,180x320}`
- `pam-{100,214,262,300,330,352}-smooth-{320x180,180x320}`
- `cred-{50,200,330}-smooth-{320x180,180x320}`: CRED shows the stills below; about 3.5 % of
  pixels moved.

No classic golden changed.

### The credit stills

`cred-00.png` (alku 4656), `cred-01.png` (u2a 1330) and `cred-02.png` (pam 324) are stills of the
remaster, so they were taken again with `cred-stills --only 0,1,2`.

### Left to the owner's eye

- The x4plus look over the whole band at 1:1: the striations on the ice and the carved rock.
  The judges called these "fishbone/grass" and "carved", and the owner chose them. See
  `u2a-tall-ground-1to1.png` and `u2a-ridge-628.png`.
- The restored glow, which is the source's stepped bands as today. The model had smoothed it
  but also shifted its colours.
- Through the explosion in PAM: the dense cloud is today's, and the art's mountains show only
  through the cloud's thin edge (fix round, above).

## MNTSCRL sky: aspect correction, then Real-ESRGAN realesr-animevideov3 4x

The owner's cell "ESRGAN BEST" for the sky is `round9/ship/hillback-sky.png` ("asp > animevideov3
x4 > lanczos"), the same bytes as `round10/chosen/hillback-sky-trial.png`. It replaces round 4's
rule-based sky; the leaves (`hillback-leaves.png`, xBRZ 4x) stay as they are.

### The recipe

`assets/art/hillback-sky.png`, 1280x800 RGB (4x), made by the optional learned stage of
`scripts/art/make.sh` from picture-review's `art-src/hillback-sky.png` (the sky layer with the
sky filled in under the leaves, `mntscrl::art::sky`; regenerated at the branch head, the same
bytes as the trial's input):

1. Aspect correction (a picture pixel is 5:6 on screen, 9 x 10.8 at 4K), as for the lens: ffmpeg
   8.0.1 `scale=iw*5:ih*6:flags=neighbor,format=gbrp,scale=320:240:flags=area+accurate_rnd,format=rgb24`
   (the same bytes as the trial's `hillback-sky-asp.png`).
2. Real-ESRGAN: realesrgan-ncnn-vulkan 20220424 (Windows, BSD-3-Clause),
   `-n realesr-animevideov3 -s 4` (BSD-3-Clause weights), 1280x960.
3. ffmpeg `format=gbrp,scale=1280:800:flags=lanczos+accurate_rnd:param0=3,format=rgb24`.
4. `scripts/art/sky_top.py`: the flat night sky at the top restored to palette entry 1 (below).

Steps 1-3 reproduce the trial file byte for byte (the model's 4x output too: the same bytes as
round 9's `asp-av3x4.png`). The isolated sky block of `make.sh` reproduces the shipped file byte
for byte. Size: 969,005 bytes (round 4's file: 748,849).

### The one deviation: the flat top of the sky

The picture's rows 0-9 are a flat sky in palette entry 1, (2, 2, 7) in 6 bits, (8, 8, 28) in 8
bits. In portrait, smooth continues that colour above the picture (review round 4, ruling MS-P1:
`night_sky_at` in `mntscrl.wgsl` blends from the picture's top row into entry 1, then darkens it
upward), so the art's top rows must be entry 1 or the join steps. Round 4's file had them exact.
The model darkens the flat sky to about (8, 8, 26), with a one-level grain (1,000 to 1,270 of
each row's 1,280 pixels off by more than 1).

Step 4 takes the source's texels equal to entry 1 that are 4-connected to row 0 (9,103 texels:
rows 0-9 and the flat sky they run into) and gives each 4x pixel there entry 1, in linear light,
with weight `clamp((d - 1)/4, 0, 1)`, d its distance in 4x pixels to the nearest texel outside
that flat sky. So the flat sky more than 1.25 texels from the first cloud is entry 1 exactly, and
the model's sky fades into it over one texel. Against the trial file 139,566 of 1,024,000 pixels
changed, by at most 5 levels, all on those flat-sky texels: the clouds are the trial's, byte for
byte. The art's rows 0-35 are now (8, 8, 28) in every column.

In the player at 2160x3840, rows 2216-2223 around the frame's top edge (y = 2220) average exactly
(8, 8, 28) over the left 900 columns at ticks 200, 681 and 1881, before and after; a 4x-brightened
crop shows no line (`sheets/port-join-681.png`).

### In the player

The before and after players were compared on 4K exports, 16:9 and 9:16, at ticks 60 (the leaves
alone, before the sky), 150 and 175 (the sky fading in from 137), 200, 681, 1281 and 1881 (the
lettering and the scroll), 2010 and 2040 (the fade-out). Sheets are in
`~/.cache/srr-scratch/round10/sky/sheets/`.

- The fades are unchanged: the frames' mean colour agrees within 1 level at every tick (for
  example 681: 40.7/53.2/69.8 before, 40.7/54.0/69.8 after); tick 60 is identical.
- The clouds keep their shapes. Round 4's stair-steps and the dither's fine checker on the bright
  cloud edges are gone; the sky is a touch softer (`land-letters-681.png`, 1:1).
- The mirrored, blurred extension at the sides in landscape follows the art and is smoother, with
  no new edge at the frame (`land-edge-1881.png`, 1:1).
- The lettering over the sky, and the leaves over both, are unchanged.

### Tests

- `effects/mntscrl/src/art.rs`:
  - New: `the_bundled_sky_top_rows_are_entry_1`: the source's rows 0-9 are entry 1, and the
    shipped file's rows 0-35 are (8, 8, 28) in every column. It fails on the trial file (the model
    alone) and passes on the shipped one.
  - `the_bundled_layers_reduced_to_one_x_are_the_picture`: the sky's mean difference from the
    source over the sky pixels, boxed to 1x, is now 0.0123 of full scale (round 4's file: 0.008;
    the trial file: 0.0131). The learned sky flattens the dither more, as round 4's file added 35 %
    of the dither's detail back. The bound stays at 0.02.
- The existing `smooth_portrait_sky_continues_and_darkens` (the join step at most 1.5 on average,
  4 at the 95th percentile, on the art path and the index path) passes unchanged.
- The size and scale checks (`crates/srr-picture/tests/art.rs`: 320x200, 4x, no alpha) pass
  unchanged.

### Goldens re-blessed (smooth only)

- `mntscrl-{200,681,1281.5,1881,2010}-smooth-{320x180,180x320}`: 1.5 to 10.2 % of pixels moved.
  `mntscrl-12-smooth-*` (before the sky fades in) did not change.
- `cred-3417-smooth-{320x180,180x320}`: CRED shows the retaken `cred-09.png` (below); 1.4 and
  1.6 % of pixels moved.

No classic golden changed.

### The credit still

`cred-09.png` (mntscrl 409, "the tree and the sky") is a still of the remaster, so it was taken
again with `cred-stills --only 9`.

### Left to the owner's eye

- The softer sky at 1:1: the dither's fine texture is gone along with the stair-steps, as on
  the sheet.
- The flat top restored to entry 1 (5 levels at most, invisible at normal brightness).

## The credit stills, refreshed at the round's head

The 21 credit stills are snapshots of the smooth parts, and the troll (TECHNO), the face and
its tilted floor (LNS&ZOOM), the landscape (ALKU, U2A, PAM) and MNTSCRL's sky changed in this
round. Each picture's commit retook its own stills (sections above); at the round's head the
whole tool was run once more (`cargo run -p cred-stills --release -- --out DIR`, Dozen on the
RTX 3090):

- All 21 files came out byte for byte as committed, so no still is retaken here and no CRED
  golden is re-blessed by this step (the stills' own re-blessings are listed per picture above).
- Against `main`, seven stills changed: `cred-00`, `-01`, `-02` (the `hoi` band), `cred-08`
  (the troll), `cred-09` (the sky), `cred-10` and `-11` (the face and its floor). The other 14
  are byte-identical to `main`.
- Every slot keeps its moment: on contact sheets (still against `main`'s, over a backdrop
  colour so the alpha shows) and in the player (CRED at screen N's tick N·363+169, 16:9 and
  9:16, against the build the owner reviewed) each new look makes as good a still as the old.
  PAM's slot 2 keeps the explosion as today's filter draws it; only the landscape behind it is
  new.
- Masks and transparent shares pass unchanged: slot 08 27.2 % (original background 26.9 %),
  slot 10 59.7 % (58.8 %), slot 11 55.2 % (52.0 %); the opaque slots stay at 0 %.
- The 21 stills total 9,205,794 bytes (7,852,161 on `main`). `assets/art` totals 12,602,146
  bytes in git at the round's head (8,900,903 on `main`), and the release `remastered` grew from
  29,397,424 to 33,103,608 bytes against the build the owner reviewed.

### Left to the owner's eye

- Slot 10 at full size: the face's own black outline, sharpened by the model, now reads as a
  thin dark rim on CRED's backdrop where the old still's edge was stair-stepped.
