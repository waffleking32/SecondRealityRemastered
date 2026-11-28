# Rulings made in review round 4 (2026-11-20)

Round 3's larger notes got proposals; the owner approved their recommendations ("go with your
recommendations"). One section per task: what was asked, what was built, deviations from the
proposal, and what is left to the owner's eye. Classic is byte-identical throughout: no classic
shader branch changed and no `*-classic-*` golden was re-blessed. Measurements are on Dozen
(RTX 3090) unless stated; images are `--frames` exports (never dithered).

## Art: upscaled sword (RAYSCRL) and tree and sky (MNTSCRL)

### Asked

Proposal `upscale-lab.md`, items 1, 2 and 4. Owner's decisions: xBRZ 4x for the sword, with
alpha; xBRZ 4x for the MNTSCRL leaves, with the de-dithered pipeline for the sky; the blue fringe
pixels round the leaves may become transparent edge; no troll art, no lens/hoi/PAM art.

### Built

- **R4-A0, the slots.** `crates/srr-picture/src/art.rs`: `sword` (400×34), `hillback-leaves` and
  `hillback-sky` (320×200) join `NAMES`; `has_alpha` names the slots whose alpha is read
  (`cred-*`, `sword`, `hillback-leaves`). `nearest_png` makes test art that is a picture itself.
  `picture.wgsl` gains `picture_art_scale` (texels per source pixel).
- **The 1× sources** are code: `rayscrl::art::sword` (the strip in its palette, alpha = index ≠ 0)
  and `mntscrl::art::{leaves, sky}`. The leaves: every leaf pixel opaque in its colour except the
  975 fringe pixels (`smooth::fringe`), which are transparent. The sky: every sky pixel in its
  colour; under the leaves each channel is filled by `smooth::fill_over_leaves`, the sky-level
  diffusion (`sky_level` is now that function on the index). `picture-review` writes them to
  `art-src/`.
- **The recipe**, `scripts/art/make.sh`, outside the build: xbrz-cli `-f 4` for the sword and the
  leaves; for the sky nlmeans → xBRZ 6x → bilateral → area to 4x, plus 35 % of the dither's detail
  (the lab's "best-detail"). It is under `scripts/`, not `tools/`, because `tools/*` are workspace
  members and must hold a crate. xbrz-cli/xbrz-rs are GPL-3.0-only: only their output ships.
  `assets/art/README.md` states this.
- **R4-A1, RAYSCRL.** `RayscrlPass::new` loads `sword` when bundled (`with_art(None)` keeps the
  decoded strip). `rayscrl.wgsl` `strip_pixels` passes `picture_pixels` the level in the art's own
  texels (`fw × picture_art_scale`), so the art is the filtered picture (de-ringed Catmull-Rom)
  at its true level: smooth when magnified, its own mips when minified. Premultiplied on load
  (xbrz-cli blends colour by alpha, checked on a red disc with black versus green transparent
  texels: identical output), so the cut-out has no rim. The fade, window and strip edges are
  unchanged.

  > Review round 5 (2026-11-26, ruling R5-R1): withdrawn at the owner's note ("We should keep
  > sharp square pixels on this on."). `sword.png`, its slot, `with_art` and the recipe lines are
  > gone; the strip is the round-3 sharp pixels again. R4-A2 (MNTSCRL) stands.
- **R4-A2, MNTSCRL.** `MntscrlPass::new` loads both `hillback-*` files when bundled (one without
  the other panics; `with_art(None)` keeps the decoded path, and the enhancer then never runs with
  art). `mntscrl.wgsl` `art_at`: the leaves layer (premultiplied) over the sky layer, each faded as
  its palette group by `group_fade` with the uniform `fade` = `smooth::group_fade(τ)`: leaves capped
  at τ − 1, the sky at (τ − 137)/2, then both less (τ − 1979). `the_group_fade_is_the_palette`
  checks that this is `smooth::palette` for every index at every 0.75 tick. L is the leaves' alpha;
  b̃, the surface and the lettering are unchanged. The mirrored blurred extension maps its blur
  level into the art's texels (`art_lod`: log2(1 + k(2^blur − 1)), 0 inside the frame). Classic's
  bind group gains the two bindings (holding its own picture, never read).

### Deviations from the proposal

- **Art is filtered, not sharp art texels.** The proposal said "a 4x file is drawn sharp at its own
  resolution". I built that first (`picture_pixels` on the art's own texels) and looked at 4K: the
  sword near the camera is magnified 5 to 10 times per art texel and showed the art's staircase
  on every diagonal. Filtered (Catmull-Rom on the art's texels, at the correct level) gives the
  clean anti-aliased edges asked for. MNTSCRL uses the same.
- **The fade is applied per sample, after filtering**, as the proposal's design says, not per
  texel before it as the palette path does. Mid-fade, a filtered texel near a strong edge is
  capped after mixing, not before. Measured (below) it is within 10/255 at 1x.
- **Fringe and lettering.** With the fringe transparent it is no longer leaf for the lettering, so
  the letters now pass behind the leaf's own (xBRZ) edge where the fringe was. This follows from
  the approved choice.
- `smooth::sky_level` was generalised (`fill_over_leaves`) for the sky's fill; its result is
  unchanged (its tests pass as before).

### Tests and numbers

- `srr-picture/tests/art.rs`: names, sizes, alpha, the three files shipped at 4x, `nearest_png`.
- `the_shipped_sword_reduced_to_one_x_is_the_strip`: 4×4 means vs the strip: coverage off by >
  0.25 on 361 of 13,600 texels (2.65 %; bound 3 %; xBRZ rounds corners and turns the lone sparkle
  texels into diamonds), colour mean error 0.0147, 10 of 3,420 inked texels off by > 0.15.
- `the_bundled_layers_reduced_to_one_x_are_the_picture`: leaves coverage off by > 0.25 on 895 of
  64,000 (1.4 %; bound 3 %), sky mean colour error 0.008 (bound 0.02).
- RAYSCRL `the_art_path_is_the_index_path` (nearest-4x art vs the decoded strip; ticks 20, 1000,
  1500.5, 1900, 2010; 1600×1200, 1280×720, 720×1280): reduced to about one strip texel (blocks of
  a sixtieth of the shorter side) ≤ 0.52 % of blocks off by more than 3/255, worst 14 (bounds 1 %,
  24). Per output pixel up to 5.1 %, worst 139 at the near sword (bound 8 %): the art is filtered
  where the index path is sharp.
- MNTSCRL `the_art_path_is_the_index_path` (nearest-4x layers vs the decoded picture, 1600×1200,
  18 ticks through both fades and the fade-out, reduced to 1x = 5×6 blocks): interior pixels ≤
  0.15 % off by more than 3/255, worst 10 (bounds 0.25 %, 12); this is the fade timing. Edges
  before the lettering worst 10 (bound 16); from τ 136 edges differ where the lettering meets
  the leaves (up to 26 % of edge blocks, worst 230: lilac over a former fringe pixel).
- `leaf_edges_show_only_the_leaf_and_the_visible_sky` runs on both paths. With art its per-texel
  rule does not apply (filtered xBRZ edges show leaf green beyond their 1x texels); instead no
  edge pixel may be bluer than its red and green by more than 8 codes beyond the sky (measured 6).
- Goldens re-blessed, smooth only: `rayscrl-{1000,1500.5,2010}-smooth-{320x180,180x320}` and
  `mntscrl-{12,200,681,1281.5,1881,2010}-smooth-{320x180,180x320}`. `rayscrl-{20,500}-smooth-*`
  did not change (no strip on screen).
- Executable: 20,268,672 → 21,371,648 bytes (+1.10 MB; the PNGs are 59,382 + 291,859 + 748,849
  bytes).

### Left to the owner's eye

Before|after sheets in `~/.cache/srr-scratch/round4/art/` (`ray*`, `mnt*`).

- **Sword**: clearly better at the far end and in the reflection: faceted gems, clean vine
  curls, ribbed grip, no blocks, no rim. Near the camera (magnified 5 to 10 times per art texel)
  it is smooth but soft, a painted rather than pixel look; a 6x file would be sharper there (xBRZ
  stops at 6x). The sparkle dust by the pommel becomes small diamond blobs.
- **MNTSCRL leaves**: crisp lobed silhouettes, the speckle kept, and no blue fringe in the opening
  (τ < 137) or later. The leaf interiors are a little flatter, xBRZ's cartoon look.
- **MNTSCRL sky**: soft clouds instead of dither; some of the dither's texture is kept (35 %).
  Whether the soft sky suits the leaves' crisp edges is taste.
- **Lettering** now shows through the small gaps where the fringe was.
- The fades follow the palette (tested); the fade-out to black matches by eye.

## MNTSCRL at 9:16: the frame on the ground, the night sky above (ruling MS-P1)

### Asked

Round 3's MNTSCRL note ("Kind of odd at 9:16") and its proposal P1 (round 3 ruling, section
"MNTSCRL: Kind of odd at 9:16"), approved: in portrait, the 4:3 frame stands on the bottom of
the screen at full width; above it the night sky goes on (not mirrored), darkening toward the
top; the top-right tree cut by the frame's top edge keeps a short mirror-and-blur fading into the
sky; nothing below the frame; the lettering keeps its fitted surface. Smooth only; landscape and
classic unchanged. P2 (cover) and a 3D rebuild were not wanted.

### Built

- **Position** (`effects/mntscrl/src/pass.rs`): `portrait_anchor(frame)` is a smoothstep of the
  height-to-width ratio, 0 up to 1:1 and 1 from 3:4 on. `view_transform(frame, style)`: classic
  is always `view_transform_centred`; smooth moves the frame down by `a·(eh − 240)/2`, so from
  3:4 on the frame's bottom edge is the screen's. The anchor rides in the uniform `size.z` (0 in
  classic). The surface pass uses the same view, so the lettering moves with the frame.
- **Sky** (`mntscrl.wgsl` `night_sky_at`, `smooth_continued_at`, used only by `fs_composite`):
  above the frame (y < 0) the extension is mixed by a into the night sky: palette entry 1 (the
  flat sky of rows 0–9, which fades with the sky as the palette does, and is the art's top-row
  colour (8, 8, 28) too, so both picture paths match) darkened by
  `1 − 0.6·smoothstep(0, 200, d)`; within 16 units of the edge the mirrored picture, blurred at
  `log2(1 + d/4)` (twice the extension's rate), fades into it with `w = 1 − smoothstep(0, 16, d)`.
  L is the mirror's times w (letters above are over sky), b̃ goes to 1 (entry 1's level). At
  d = 0 it is the picture's top row. With a = 0 the branch is not taken: 1:1, 4:3 and landscape
  run exactly the code they ran before.
- **Tests**: `the_portrait_anchor_ramps_from_square_to_3_4`, `smooth_portrait_stands_on_the_bottom`
  and `the_top_rows_sky_is_entry_1` (pass.rs); the near-end test in `surface.rs` also checks the
  grounded 9:16 and 3:4 views (the band's cut near end stays off screen). GPU, on the art path
  and the index path, at τ 100, 300, 681, 1281.5, 1881, 2010:
  - `smooth_portrait_frame_stands_on_the_bottom`: at 360×640 the bottom 270 rows equal the
    360×270 (4:3) frame: 0.0000 % of pixels off by more than 3/255, worst 1. So the picture's
    bottom row is the screen's, and there is no mirrored copy below.
  - `smooth_portrait_sky_continues_and_darkens`, at 1080×1920 and 1080×1440, columns left of the
    tree (x < 270 units): luminance step across the frame's top edge mean ≤ 1.5 and 95th
    percentile ≤ 4 (8-bit units; measured 0.000 and 0.000 at every tick and both paths); the
    row median luminance never rises going up (measured: no rise; 9.44 at the edge, 3.87 at the
    top once the sky is lit). Without the shader change this test fails (the mirror brings the
    upside-down horizon back up: rises from row 796 on).
- **Goldens re-blessed** (smooth portrait only): `mntscrl-12-smooth-180x320`,
  `mntscrl-200-smooth-180x320`, `mntscrl-681-smooth-180x320`, `mntscrl-1281.5-smooth-180x320`,
  `mntscrl-1881-smooth-180x320`, `mntscrl-2010-smooth-180x320`. Every `*-320x180` and every
  `*-classic-*` golden is byte-identical (bless rewrote nothing else).

### Deviations from the proposal

- **Intermediate shapes.** The proposal spoke of 9:16 only. The layout is whole from **3:4**
  (not 9:16) so that a tablet held upright gets it too; between 1:1 and 3:4 the frame position
  and the sky/mirror blend move together with one smoothstep. I first ramped to 9:16 and looked
  at 2:3: the upside-down mirrored horizon still showed at about a third, and a mirrored forest
  below; with the ramp ending at 3:4 only near-square windows show the mix. 1:1 and 4:3 are
  unchanged from today (anchor 0), as asked: at 1:1 the 40 units above and below keep the
  mirrored extension (and a short mirrored forest below), which has no seam.
- **The tree's blur** runs at `log2(1 + d/4)` instead of the extension's `d/8`, so over the
  16 units the cut leaves go out of focus rather than read as a copy.
- The sky colour is palette entry 1 rather than a sample of the picture's top row: both paths
  draw that colour there (checked: the shipped 4x sky's texel rows 0, 1, 4 and 20, i.e. picture
  rows 0 to 5, are all (8, 8, 28) over x < 275; `the_top_rows_sky_is_entry_1` checks the index
  over rows 0 to 9).

### Left to the owner's eye

Evidence in `~/.cache/srr-scratch/round4/mntscrl-916/`: `opening-t98-before-after.png`,
`scroll-t1282-before-after.png`, `fadeout-t2011-before-after.png` (2160×3840 halved, before =
main as pushed, which also predates the art), `join-t1282-1x1.png` and `join-t98-1x1.png` (1:1 at
the frame's top edge by the tree), `aspects-after-t1261.png` (1:1, 4:5, 3:4, 9:16, τ 1261).

- 58 % of a 9:16 screen is now dark, empty night sky (the known cost of P1).
- The cut tree: over about 140 px at 4K the crisp leaves turn into soft green that fades into the
  sky. Whether that reads as out-of-focus foliage or as a smudge is taste; the constants are
  `TREE_FADE` 16 and `TREE_BLUR` 4 in `mntscrl.wgsl`.
- The lettering stays inside the frame for the whole part (the band arcs below the frame's top),
  so "letters over the sky" hardly occurs at 9:16.
- Between 1:1 and 3:4 the mix is continuous but is neither layout; windows that shape show a
  faint mirrored horizon above.

## The `--experiment` switch, and LNS&ZOOM's tilted floor (`lnszoom-tilt`)

> Review round 5 (2026-11-26, ruling R5-L1): the owner approved the tilted floor; it is now
> smooth LNS&ZOOM's default and the name `lnszoom-tilt` is gone. The switch and `endlogo-3d`
> stay. Its goldens are `lnszoom-{1896,2796}-smooth-*`.
>
> Review round 7 (2026-11-28, ruling R7-E1 in `2026-11-27-review-round6.md`): the owner
> approved `endlogo-3d` too; the nuts are smooth ENDLOGO's default. It was the last experiment,
> so **the switch is retired**: `--experiment`, `srr_core::Experiment`/`Experiments`, the
> registry's `Experiments` parameter, `app::Options::experiments` and `export::Job::experiments`
> are gone. The commands below that pass `--experiment` no longer parse; `--part endlogo` in
> smooth shows the nuts.

### Asked

Proposal `lnszoom.md`, design A: the smooth rotozoomer's plane tilted into a floor with a
horizon and depth fog, flat until k 264 and again from k 1816, the horizon 25–30 % down a 9:16
frame. Owner's decision: a prototype behind a switch, to judge in motion on the Windows build;
the default stays today's flat rotozoomer, every existing golden byte-identical. First a switch
mechanism, once, for this and the next experiment (`endlogo-3d`).

### Built

- **R4-X1, the switch.** `crates/srr-core/src/experiments.rs`: `Experiment` (`lnszoom-tilt`,
  `endlogo-3d`) with `FromStr` (an unknown name lists the known ones) and the Copy bit set
  `Experiments`. The player's `--experiment NAME`, repeatable, in `--help`
  (`bins/remastered/src/cli.rs`); the registry's `make` is now `fn(Style, Experiments)`, so the
  set reaches the effects in the window and from the menu (`app::Options::experiments`), in
  `--export`/`--frames` (`export::Job::experiments`) and in tests. No environment variable, no
  global. Effects ignore names that are not theirs; LNS&ZOOM reads its own in
  `Lnszoom::with_experiments` (`Lnszoom::new` is the default look).
- **R4-L1, the tilt.** `effects/lnszoom/src/tilt.rs`: `tilt_deg(k)` (0 → 50° over k 264–522,
  +8° over k 1040–1299, back to 0 over k 1557–1816, smoothstep each), `horizon_fraction`, `Tilt`
  with `ground` (the CPU reference of the mapping), `light` (fog × horizon coverage) and
  `tilt_uv`. `pass.rs`: `smooth_uniforms_with(.., tilt)`; the uniforms gain `tilt` (tan φ,
  1/cos φ, hinge row, D) and `fog` in the former pad lane. `lnszoom.wgsl` `rotozoom_tilt`, taken
  only while `u.s.tilt.x > 0` (a uniform branch), so the flat frames run today's `rotozoom`
  unchanged.
- **Geometry.** The hinge is the frame's centre row, which keeps today's scale; the floor nears
  below it and recedes above. D puts the horizon at the peak angle 5 % of the frame's height
  from its top in landscape and 4:3, 28 % in 9:16 (smoothstep of height/width over 0.75–1.5;
  1:1 is 11 %). At 50° the horizon is higher (above a landscape frame's top, about 20 % down a
  9:16 one). Depth is clamped at 64× the hinge's, where the fog has made it black, so the
  coordinates stay bounded and nothing is NaN above the horizon.
- **Sampling.** The footprint comes from the hardware derivatives of the unwrapped texel position
  (`picture_footprint`, uniform control flow, before the wrap), and the level from
  `picture_pixels_lod` (the larger axis), as the lens does: sharp pixels on the near floor, the
  mips toward the horizon. A one-output-pixel coverage ramp at the horizon; fog
  `exp(−0.35·max(z − 1, 0))` to black, applied in linear light before the flash and whitening.

### Deviations from the proposal

- A visible `--experiment` option instead of the proposal's `SRR_LNSZOOM_VARIANT` environment
  variable or hidden flag (the owner's instruction). Only the tilt is built; B, C and D are not.
- The proposal's hinge `y_h` and distance `D` were unspecified; they are as above (hinge at the
  centre row, D from the horizon's fraction at 58°).
- **Level of detail:** the larger-axis rule, not the mock's geometric mean. Measured (below)
  the geometric mean flickers a little more (far band 0.90 % against 0.67 % at k 1500) for a
  slightly sharper far field; the fog hides most of that field anyway.
- **No anisotropic sampler.** The far bands measured steadier than today's flat frames
  without it, so it was not needed against shimmer; it would only sharpen the fogged far floor.
- The flicker was measured in-process (`effects/lnszoom/tests/tilt.rs` `far_field_flicker`,
  `#[ignore]`), not from `--frames` exports: an export starts at the part's start, so k 1400–1700
  at 120 fps would mean about 4,000 4K PNGs per run. The test renders through the same pass,
  whose frames equal the export's.
- The cues: the proposal's k 264, 522, 781, 1040, 1299, 1557, 1816 are exact. A test
  (`effects/lnszoom/tests/tilt_cues.rs`) plays MUSIC1 from LNS&ZOOM's start and finds row 0 of
  orders 54–60 first at exactly those ticks (1196 + k).

### Tests and numbers

- `tilt.rs` unit tests: zero outside k 264–1816, 50° and 58° where designed, continuous (no
  step steeper than the smoothstep allows) and eased (zero rate at every boundary), the horizon
  at 5 % / 28 % at 3840×2160, 1600×1200 and 2160×3840, the hinge row unchanged, finite
  everywhere, black above the horizon, the light falling monotonically to it.
- `tests/tilt.rs`: the uniforms are the default's except the tilt lanes, only while tilted;
  off (and on where flat, and in classic) the effect's frames equal the default's byte for byte,
  on and tilted they differ; just inside the span (k 264.05, 1815.95) the tilt path draws the
  flat frame within 3/255 on ≥ 99.9 % of pixels (no pop at the switch); the near floor at k 700
  matches the CPU reference texel for texel (palette colour within 2/255 on every interior
  pixel; 16:9 and 9:16), with the sky above the horizon black; the 9:16 far band is lit but darker
  than the near floor. `bins/remastered`: the CLI parses, repeats and rejects names, `--help`
  lists them, and an LNS&ZOOM `--frames` export with the experiment differs only once tilted.
- Byte-identity, end to end: `--frames` at 1 fps over the whole part, 3840×2160 and 2160×3840,
  from the binary at `main` and from this branch without the experiment: all 46 frames
  identical in both shapes. With it, exactly frames 21–42 (k 276–1748) differ.
- **Far-field flicker** (Dozen, 32 frames at 120 fps per run): the mean frame-to-frame change
  of each 4-row strip's mean value, relative to that mean, per depth band (today's flat frames
  over the same strips in brackets):

  | | z < 1 | 1–2 | 2–4 | ≥ 4 |
  |---|---|---|---|---|
  | 16:9 k 1500 (58°) | 7.79 % (6.16) | 5.05 % (5.96) | 2.81 % (5.91) | 0.67 % (5.67) |
  | 16:9 k 1607 (52°) | 7.23 % (6.20) | 5.19 % (6.02) | 2.92 % (5.87) | 1.46 % (5.99) |
  | 9:16 k 1500 (58°) | 11.47 % (7.46) | 5.14 % (6.60) | 2.55 % (6.47) | 0.57 % (6.56) |
  | 9:16 k 1607 (52°) | 10.24 % (7.30) | 5.69 % (6.91) | 3.23 % (6.72) | 1.53 % (6.62) |
  | 9:16 k 1700 (24°) | 9.58 % (8.02) | 9.42 % (9.16) | 11.72 % (9.89) | – |

  The far bands are steadier than today's flat wallpaper; the near band changes more because it
  is magnified (fewer, larger tiles a strip). At k 1700 the 9:16 2–4 band is about as busy as
  today's. The fog barely changes the relative numbers (0.2: 0.54 % / 0.90 %, 0.6: 0.91 % /
  2.62 % in the ≥ 4 band at 16:9 k 1500 / 1607), so 0.35 is a choice of look: z = 4 is at 35 %
  light, z = 8 at 9 %.
- New goldens: `lnszoom-tilt-{1896,2796}-smooth-{320x180,180x320}`. No existing golden changed.
- Gate: `cargo test --workspace` 1,037 passed, 0 failed, 9 ignored on Dozen and on lavapipe
  (`SRR_REQUIRE_GPU=1`); clippy clean in debug and release. No assets added.

### Left to the owner's eye

Evidence in `~/.cache/srr-scratch/round4/lnszoom-tilt/`: `sheet-16x9-today-vs-tilt.png` (six
moments, k 276–1748), `sheet-9x16-today-vs-tilt.png` (four, k 556–1537),
`crop-16x9-k1257-horizon-1to1.png`, `crop-16x9-k1537-horizon-1to1.png`,
`crop-9x16-k1537-horizon-1to1.png`, `sheet-4x3-1x1-tilt.png`; whole-part 1 fps frames in
`before169/`, `tilt169/`, `before916/`, `tilt916/`. To see it in motion:
`remastered --part lnszoom --experiment lnszoom-tilt` (window or menu), or `--frames`.

- Whether it should become the default (then four smooth goldens change: ticks 1500 and 2448
  in both shapes; 3100 stays).
- The angles (50°/58°) and the timing; the 9:16 top quarter or more is black sky at the peak.
- The far floor goes soft and dark toward the horizon (larger-axis level, fog 0.35) rather than
  crisp and busy; the anisotropic sampler is the alternative.
- The near floor in 9:16 is magnified up to about 3× (z 0.31 at the bottom), so the stones there
  show big sharp blocks.

## ENDLOGO as real 3D geometry (`endlogo-3d`, ruling R4-E1), first milestone

> Review round 7 (2026-11-28, ruling R7-E1): approved; the nuts are smooth ENDLOGO's default and
> the `--experiment` switch is retired (see the note under "The `--experiment` switch" above).
> `Logo::endlogo_with` is gone: `Logo::endlogo(Style::Smooth)` draws the nuts.

### Asked

Owner: "Can we recreate this as real 3d geometry? And model the missing threads in the nuts?"
Proposal `round3/proposals/endlogo-3d.md`, option 1 (a ray-marched distance-field scene, static
camera at the fitted pose, a slow key-light sweep), approved as a first milestone to judge,
behind `--experiment endlogo-3d`, smooth only: the two nuts at the painting's framing (pose
validated against the picture's mask, IoU ≥ 0.95), the CREW bore threaded with a countersink,
the letters engraved, materials and two lights after the painting, soft shadow and occlusion,
anti-aliased edges, a ±15° light sweep, the picture's fades, 16:9 and 9:16 by today's rule,
under 8 ms a frame at 4K; experiment off: bit-identical.

### Built

- **Switch.** `Logo::endlogo_with(style, experiments)` (`effects/logos/src/effect.rs`) reads
  `Experiment::Endlogo3d`; only smooth turns it on. The registry's ENDLOGO entry passes the
  set; `--help`, README and `experiments.rs` describe it. Off, the effect runs exactly the code
  it ran before (tested byte for byte against `Logo::endlogo`, smooth and classic, and classic
  with the switch on).
- **Scene (`nuts.rs`).** The fit's constants (`fit2_8_0.0005.txt`) as Rust constants; `Pose`
  with the fit's `R = Rz(ρ)·Rx(τ)·B·Rz(ψ)`; the convex silhouette by projected outline hull.
  - Silhouette IoU against the painting's non-black pixels: **0.980** (CPU, test ≥ 0.95) and
    **0.979** as rendered by the shader at 640×480 (Dozen; lavapipe 0.979), test ≥ 0.95.
  - Thread: 60° internal, pitch 0.12, root 0.58, depth 0.065 (ISO 5/8 H), root and crest
    flats, a 45° countersink from the fitted rim 0.598. Both nuts have it (FUTURE's is seen
    only from below, in the gap).
  - Letters: hand-authored outlines from rectangles, convex polygons and ring sectors (C R E W
    F U T), a geometric sans, cap height 0.47, stroke 0.2 cap, engraved 0.035; each centred
    where the painting's letter is, measured by unprojecting the picture through the fit.
- **Shader (`nuts.wgsl`, `nuts_pass.rs`).** Three passes. Once per output size (and in
  `prepare`, so not on the first frame): the geometry buffer (centre ray: normal, occlusion,
  nut, material, depth) and a compute edge pass that stores four rotated-grid samples for each
  pixel whose 3×3 neighbourhood shows a silhouette, material, depth or normal step. Every
  frame: shading, the key light's soft shadow, edge pixels averaged over five samples.
  - Materials: blue-grey satin body (albedo 0.55/0.58/0.64, Blinn 36), the thread polished
    (mostly a studio reflection, so the bore reads bright as painted and the flanks band),
    letter floors and walls dark chrome reflecting a dim blue environment with noise veins and
    a sharp mint highlight.
  - Lights: key `(0.9, 0.18, 0.4)` at the sweep's centre, swept −15° → +15° about the vertical
    over the hold (ticks 175–542, eased; at rest before and after); blue fill from the upper
    left; blue ambient; occlusion.
  - Fades: the shaded display value through `fade::art_fade`, as the picture (white at tick 20
    and black at 607, tested).
- **Performance** (ignored test `nuts_3d.rs::frame_time_at_4k`, RTX 3090 through Dozen,
  release): 3840×2160 mean 6.21 ms (median 5.70, min 5.09, max 10.95); 2160×3840 mean 3.83 ms;
  the per-size geometry and edge passes 67 ms and 56 ms once. Before the cached edge pass the
  same frame took 24.8 ms (edge rays re-marched every frame).
- **Goldens**: new `endlogo-3d-{96,300,576}-smooth-{320x180,180x320}`; no existing golden
  changed.
- Gate: `cargo test --workspace` 1,051 passed, 0 failed, 10 ignored on Dozen and on lavapipe
  (`SRR_REQUIRE_GPU=1`); clippy clean in debug and release. No assets added; the player is
  21,456,800 bytes (21,371,648 after the art task; the shader and the three tasks' code since).

### Deviations from the proposal

- **The nuts touch.** The fit leaves the FUTURE nut 0.26 apothems behind the CREW nut
  (`the_nuts_touch` measures it), so nothing rests on anything and no contact shadow could
  form. Scaling the FUTURE nut about the camera by 0.8935 keeps its projection exactly
  (tested) and sets it on the CREW nut's far rim, 0.0014 inside. So the nuts are not
  identical any more (FUTURE is 10.7 % smaller); the picture cannot tell.
- **No distance-texture bake for the letters.** Two letters a face are at most ten convex
  pieces, evaluated directly, and only near a lettered face; a bake was not needed for speed.
- **Letter likeness test is a placement check** (C R 0.70, E W 0.50, F U 0.50, T U 0.64,
  R E 0.49, all 0.56; bounds 0.45 per face, 0.5 overall) instead of the proposal's 0.85: the
  colour classifier of the painting's letters misses much of the brightly streaked fill on the
  lit faces, and the outlines are deliberately clean rather than the painted strokes.
- **Antialiasing** is the cached edge supersampling above (5 samples on 1.4 % of the 4K
  pixels), not 4 samples where depth or normals change per frame: re-marching those rays each
  frame cost 18 ms.
- **The bore's shadow is analytic.** The marched soft shadow banded in fans on the concave
  bore wall and the thread's flanks at 4K. Points in the bore take the light through the bore
  (`bore_light`: the narrowest margin to the root cylinder and countersink at 16 fixed
  fractions of the way out), smooth in the point; other occluders are ignored there. The
  marched shadow elsewhere runs through the scene with a plain bore.
- **Key light from the right, low,** not "upper left and front": the face brightness order the
  painting shows (E W and R E brightest, then T U; C R, the CREW top and F U dark blue) needs
  it. Measured on 320×400 regions at tick 358 (painting → ours, body pixels): E W
  (129,134,142) → (114,119,129); C R (19,49,72) → (37,53,77); T U (63,85,105) → (83,93,108);
  F U (23,53,76) → (25,47,74); R E (98,112,126) → (108,114,124); bore (109,118,129) →
  (83,101,125); letters (40–54, 42–58, 59–74) → (37–58, 43–64, 56–77).

### Left to the owner's eye

Evidence in `~/.cache/srr-scratch/round4/endlogo-3d/ev/`: `sheet_169.png` and `sheet_916.png`
(painting | smooth today | endlogo-3d, tick 350), the 4K stills `still_{169,916}_{before,after}
_tick350.png`, 1:1 4K crops `crop_bore_1to1.png` (and `bore_before_after.png`),
`crop_letters_1to1.png`, `crop_contact_1to1.png`, the light sweep `sweep_strip_full.png` and
`sweep_strip_crop.png` (ticks 175, 263, 350, 456, 543), and `aspects_43_11.png`. To see it:
`remastered --part endlogo --experiment endlogo-3d` (window or menu), or `--frames`.

- **How close it is.** The framing, silhouettes and face brightness order are the painting's;
  the look is a clean CG render, not the painting: flatter satin, letters that are crisp
  geometric outlines rather than the painted, slightly irregular ones, and dark chrome with
  thin noise veins where the painting has rich marbled reflections with bright mint streaks.
  The CREW top face is lighter than painted at its left, and the E W face a little darker.
- **The threads** read as two or three crests in the visible part of the bore; FUTURE's thread
  shows only from below, through the gap.
- **The sweep** brightens C R at its start (light more frontal) and darkens it toward the end;
  whether ±15° is too much or too little.
- **Next milestone** would need: letter fidelity (trace the painting's glyph shapes and stroke
  contrast, or pick a typeface the owner likes), the marbled chrome (an environment or a baked
  texture with the painting's streaks), light tuning against the painting per face (an offline
  fit of the two lights' directions and colours), and decisions 1–4 of the proposal (camera
  drift, 9:16 framing, FUTURE's bore).

## The credit pictures as stills of the remaster (`cred-stills`, ruling R4-C1)

### Asked

"Images used here should be hi-res images pulled from the remastered version." Proposal
`round3/proposals/cred.md`, recommendation 1 with the owner's decisions: an offline tool, k = 8
(1280×800 a picture), the closest real remaster moment for the edited originals (00, 01, 10),
the full 4:3 frame for 12 and 18, picture 06 as smooth draws it, 17 opaque with its stage, 20
the recursive picture of the remaster's own credits screen; the default smooth look, rendered
after the round's earlier tasks; the backdrop built from the art; only the current and next
screen's picture decoded; `--at` for exports.

### Built

- **`--at TICK`** for `--frames` and `--export` (`bins/remastered/src/export.rs`
  `tick_seconds`, `frame_seconds`; `cli.rs`): frame i shows tick + i·70.086/fps, the music is
  that stretch of the part's (`srr_music::render_wav_from`). `tick / TICK_HZ` lands one ulp
  below the tick for 2,328 of the ticks 0–59,999 (43 the first), which classic would floor to
  the tick before, so `tick_seconds` steps up to the first `f64` whose `whole_tick` is the tick.
  Without `--at` every frame time is `i/fps` exactly, as before.
- **`tools/cred-stills`** (`src/table.rs` the 21 slots as data, `src/lib.rs` the image work,
  `src/main.rs` the run; `assets/art/README.md` has the table and the recipe). Each slot's part
  is made through the player's registry in smooth with no experiment, rendered 4:3 at 2560×1920
  (4 samples, as the player), read back as linear floats (`read_f16`), clamped as the tonemap
  does, reduced by area in linear light to 1280×800 (2:1 across, 2.4:1 down: the picture's rows
  are 1.2 units, so the 4:3 frame fills the 4:3 slot and circles stay round), masked, and
  written as 8-bit PNG: RGB when opaque, else RGBA with straight alpha (the art slot
  premultiplies on load; the task's "premultiplied" is what the slot holds after loading).
  The masks: *Opaque*; *EdgeBlack* (near-black ≤ 6/255 4-connected to the frame's edge cut,
  computed at 2560×1920 so the reduction gives about one soft pixel of edge; the transparent
  share must be within 12 points of the original picture's edge-connected black); *Rect*
  (area coverage of a rectangle in frame units); *Glow* (new, see deviations). The whole run
  takes about 15 s on Dozen.
- **The 21 files** `assets/art/cred-00.png` … `cred-20.png`, 7,362,405 bytes. A second run
  wrote byte-identical files on Dozen. Another adapter rounds floats in its own way (the
  effects' shaders, the MSAA resolve), so its run may differ by a step in some pixels; that is
  why the files are committed rather than made at build time.
- **CRED** (`effects/credscrl/src/pass.rs`): `CredPass` no longer decodes all 21 pictures.
  Smooth makes a screen resident on its first draw and keeps only it and the next. A thread
  prepares the next (`validate_art`, the CPU mips as `Rgba16Float` bytes,
  `ArtImage::levels`, and the backdrop) during the current screen, and the pass uploads it
  (`Enhanced::from_levels`) on the first frame after it is ready. A seek loads on the spot.
  `Cred::prepare` loads screen 0 in smooth, so the part's first frame does not. Classic binds a
  1×1 stand-in picture and never decodes or reads art. `CredPass::with_art` and
  `Cred::with_art` take the screens' art (tests, and the tool's slot 20).
- **The backdrop from the art** (`backdrop::build_from_art`): the art boxed down to 160×100 in
  linear light, its alpha the artwork's weight, through the same weighted blur and gain.
- **Tests:** `export.rs` (the tick round trip for 40,000 ticks, frame times, an `--at` export
  against direct renders and the plain export's audio, the past-the-end refusal), `cli.rs`,
  `srr-music` `render_wav_from_is_the_whole_songs_stretch`; `credscrl`
  `art_of_the_picture_builds_its_backdrop`, `smooth_keeps_two_screens_resident` (and the GPU
  bytes at k = 8), `classic_never_reads_art` (junk bytes as art: classic byte-identical on all
  21 screens, nothing loaded), `lazy_loading_is_deterministic` (a sequence across screen changes
  equals a fresh pass per frame), `smooth_draws_the_art` (block means of the drawn picture equal
  the art's within 3/255 on screens 0, 9 and 15), the sharp-pixel test now on the index path;
  `cred-stills` unit tests for the reduction, the masks and the PNG, and
  `every_slot_has_a_file_of_the_right_size` (1280×800, alpha present exactly when the mask is
  not opaque).
- **Goldens re-blessed (smooth only):** `cred-{50,200,330,3417}-smooth-{320x180,180x320}.png`.
  No classic golden moved.

### Numbers

- **Executable** (`target/release/remastered`): 21,456,800 bytes at the start of this task,
  28,917,912 after (+7,461,112; the PNGs are 7,362,405). Main as pushed was 20,268,672.
- **GPU memory:** a k = 8 picture with its 11 mips is 10,922,544 bytes. CRED now holds at most
  two, 21.8 MB, where decoding all 21 eagerly would hold 229.4 MB.
- **Screen changes** (`measure_screen_change`, ignored test, release, 3840×2160 at 120 fps,
  ticks 150–800, Dozen): median frame 0.48 ms; the frames at the screen changes (363, 726)
  0.35–0.44 ms; the two frames that upload a prefetched picture 3.8 and 4.1 ms (the upload is
  4.5 ms at most, once a screen, mid-screen, within the 8.3 ms frame); the first frame 9 ms
  (the coverage target's first creation, as before). `prepare` 217 ms, with screen 0's decode;
  without the preload the first frame took 83 ms.
- **Gate** at the final commit: `cargo test --workspace` 1,068 passed, 0 failed, 11 ignored,
  0 warnings on Dozen and the same on lavapipe (`SRR_REQUIRE_GPU=1`); clippy clean in debug and
  release. No tolerance was loosened.
- **Transparent shares** (still / original): 04 66/62 %, 05 66/68, 08 27/27 (rectangle),
  10 60/59, 11 58/52, 13 43/42, 14 48/46, 16 20/46 (glow), 19 57/56, 20 42/86 (glow).
  (Review fix below: slot 16 is now *Sky*, 47/46.)

### Deviations from the proposal

- **Ticks.** 01 is tick 1330, not 1327: at 1327 the big ship is cut by the top edge; at 1330
  all three ships are in frame, closest to the staged original. 14 is 1487, not 1527: the
  original shows the ball ring out on the floor, which 1527 no longer has (classic at 1525 has
  not either; frames 1480–1490 do).
- **Slot 05 (TUNNELI):** a plain EdgeBlack cut 97 % (the 1280-pixel dots no longer touch, so
  the fill runs between them all; the 160×100 original's dots closed the tunnel). A hard
  morphological closing gave blocky shapes, so EdgeBlack takes a *soft closing*: where the
  blurred share of artwork (σ ≈ 16 render pixels) is from 0.02 to 0.045 the black eases to
  opaque. Dense dots keep their black, sparse ones keep only a faint shadow; 66 % transparent.
- **Slot 16 (3DSINFLD):** smooth's sky is a dim gradient, not black, so EdgeBlack cut only
  11 %. Opaque failed the no-bars rule (CR-M1: 6.7 % dark rows at 9:16), so it takes a new mask,
  *Glow*: alpha eases with the brightest channel from 2/255 to 24/255, with rows from unit 95
  down kept opaque (the dark far ridge). The sky fades into CRED's backdrop. *Superseded by
  the review fix below:* the sky's bright band at the horizon stayed opaque and showed the
  slot's straight sides; slot 16 now takes the *Sky* mask.
- **Slot 20 (recursive):** opaque failed the no-bars rule too (3 % dark columns at 16:9: the
  render's margins are near-black), and EdgeBlack cut a jagged contour through the backdrop's
  glow, so it is *Glow* without a floor. Its share settles over passes (8, 37, 41, 41.8, 42.0,
  42.0 %), so 6 passes, not 2–3. It is the only slot exempt from the share check: its
  composition is the remaster's screen, not the original's.
- **Before/after GPU memory:** before this task no cred art existed, so CRED held 21 small
  decoded 160×100 pictures; the 229 MB is what bundling k = 8 art without lazy loading would
  have cost.
- The proposal's "+6 MB" is 7.4 MB: the cut-outs are RGBA and slot 05's soft dots compress worse.

### Left to the owner's eye

Contact sheets (original | new on grey, 6 slots each) under
`/home/ew/.cache/srr-scratch/round4/cred-stills/sheet-final-{0,1,2,3}.png`; 1:1 crops before |
after at 3840×2160 and 2160×3840 `crop-{01,09,15}-{3840x2160,2160x3840}.png`; the four shapes
of screens 9, 15 and 20 `full-shapes.png`.

- Slot 05's soft dot shadows, and the tunnel's centre now showing CRED's backdrop.
- Slot 19: smooth's ENDLOGO framing cuts "FU" at the top a little more than the original.
- Slot 15: the comet is still pixelated in smooth's RAYSCRL, so it is in the still too.
- Slot 20's look: the remaster's own screen, the nested copies fading into the backdrop.
- Slots 06, 12 and 18 as decided (06 without the aliasing pattern; 12 and 18 unletterboxed).

## Review fixes: endlogo-3d's letters, and CRED slot 16's sky

### Asked

The review of branch `round4` reported two findings. (1) With `--experiment endlogo-3d`, every
letter made of more than one piece showed seams: a dark groove across each stem of the U where
it met the bowl, and walls inside the W where its strokes join. The same crops also showed
thin dotted bright lines along the letters' walls. (2) CRED slot 16 (3DSINFLD) kept the lower
sky opaque. The slot's straight sides showed as a box on the backdrop: a 1-pixel step from
(3,4,12) to (8,12,40) at x 1199/1200, at 3840×2160, tick 6008.

### Built

- **Letters (`effects/logos/src/nuts.rs`).** `glyph` is now `outline` plus `bridges`.
  - Bridges are convex pieces inside the outline that straddle each joint:
    - U: the bowl's band within each stem, reaching 0.12 cap up into the stem.
    - R: the bowl's band from 0.12 cap inside each bar; the leg's strip, from below its top
      up to the hole.
    - W: the quad below each notch where the outer and inner strokes cross; the quad above
      where the two inner strokes cross.
  - The cause was the union's bound `min(dᵢ)`:
    - where two pieces only touch, it was 0 all along the joint, so the floor's fillet cut a
      groove there;
    - where two strokes cross at a sharp notch, it was far below the depth along each stroke's
      edge inside the other, which made false occluders for the soft shadow (the W's "walls").
  - The outlines do not change (`the_bridges_keep_the_outlines`).
- **The dotted lines (`nuts.wgsl`).** The cause was not the cached edge samples, as the review
  guessed.
  - The chrome's streak veins alias where one pixel's sample spans much of a wall seen edge on,
    or a fillet whose normal turns within the pixel.
  - Shown by ablation, sparks at 1920×1080: 109 with everything on; 24 with the streaks off;
    88 with the highlights off; 102 with the shadow off.
  - The edge pass was not the cause either: with it off, the dots remained.
  - The fix: `chrome_env` fades the streaks to their measured mean (0.095) as the lookup's
    movement across a pixel nears a vein's width (0.047 noise units). That movement is the
    footprint, the side of a square of the pixel's area on the surface, plus 2.6 × the
    normals' spread.
  - The highlights also take Toksvig's exponent from the spread of the pixel's normal and its
    four neighbours' (energy kept).
- **Slot 16 (`tools/cred-stills`).** A new mask, *Sky*, replaces *Glow* with its floor.
  - Each row's sky colour is followed down from the top row.
  - Down each column, alpha is a smoothstep, from 3/255 to 24/255, of the summed channel
    difference from that row's sky, and it never falls going down.
  - The sky's share is subtracted from the colour of edge pixels.
  - *Glow* loses its unused floor. `assets/art/cred-16.png` was regenerated
    (`cred-stills --only 16`).

### Deviations from the review's suggestions

- **Bridges instead of extending the stems' half-planes or a smooth union.**
  - Extending a rectangle into the bowl changes the outline by a sliver: the band curves away
    from it.
  - A smooth union rounds every inner corner and fills the W's notches.
  - Bridges change no outline and also fix the W, which the review's two suggestions did not.
- **The U test** checks the floor across both of the U's joints, flat to within 6·10⁻⁶
  apothems (a thousandth of the fillet). A further test (`the_letters_distance_is_tight_inside`)
  bounds every letter: wherever the depth exceeds two fillets, the bound must be at least half
  the depth.
  - Before the bridges: R 0.01, U 0.01, W 0.24.
  - Now: R 0.54, U 0.79, W 0.73. The other letters were already 0.61 to 1.02.
- **Slot 16 is not keyed on a flood from the top.** The first version flooded from the top over
  sky-coloured pixels. It leaked through a sky-coloured streak inside the dark crest and left a
  translucent line in the artwork. The column rule (`the_sky_leaks_into_no_artwork`) cannot
  leak.

### Numbers

- **Lone sparks** (luma more than 12/255 above all eight neighbours, tick 350):
  - before: 402 at 1920×1080;
  - after: 27 at 1920×1080 and 23 at 1080×1920 (test bound 60).
  - The few left are at sharp tips, such as the W's notches.
- **Slot 16:**
  - The still is 46.6 % transparent; the original picture's background is 46.4 % (it was
    20.2 %).
  - On CRED at tick 6008, the step across the slot's sides in the sky is now 0 (it was up to
    29):
    - 3840×2160: x 1200 and x 2640;
    - 2160×3840: x 405 and x 1755.
  - Below the ridge, the field still meets the slot's sides opaque, as on main.
  - `cred-16.png` is 144,170 bytes (was 145,439).
- **Goldens:**
  - Re-blessed `endlogo-3d-{96,300,576}-smooth-{320x180,180x320}` (the experiment only).
  - No CRED golden shows screen 16, so none moved.
  - No classic golden changed.

- **Gate** at the final code (1a03105): `cargo test --workspace` 1,076 passed, 0 failed, 11
  ignored, 0 warnings on Dozen and the same on lavapipe (`SRR_REQUIRE_GPU=1`); clippy clean in
  debug and release. No tolerance was loosened.

### Left to the owner's eye

Evidence is in `~/.cache/srr-scratch/round4/fix/`:

- `e350-{U,R,W}-1to1.png` and `e350-wall-4x.png`: before | after, at 3840×2160, tick 350;
- `e350-916-band.png`: 9:16;
- `cred16-169-before-after.png` and `cred16-916-before-after.png`: CRED tick 6008;
- `cred16-still-on-magenta.png` and `cred16-crest-4x.png`: the still's cut.

Things to judge:

- The letters' walls now read as an even dark chrome. Their veins are averaged where they
  would alias, so a wall seen edge on shows fewer streaks than the floors do.
- A single bright pixel can remain at the tip of a W notch.
- **Slot 16.** CRED's backdrop is now built from the field alone. Because the sky no longer
  weighs it down, it is brighter and bluer around the slot (about (7,14,35)). At 9:16 the
  backdrop's vertical extension shows soft vertical streaks above the slot. This is the
  composition main's index path had. Whether that backdrop suits the slot is for the owner to
  judge.
