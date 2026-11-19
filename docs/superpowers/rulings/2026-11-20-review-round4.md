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
