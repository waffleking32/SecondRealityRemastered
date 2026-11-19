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
