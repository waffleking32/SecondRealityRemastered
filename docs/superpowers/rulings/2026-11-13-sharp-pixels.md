# Rulings made while building sharp pixels (2026-11-13)

The user's decision: in the smooth style the hand-drawn pictures are shown as their original
pixels, crisp blocks whose edges are anti-aliased over about one screen pixel at any window size,
handing over to the mip-mapped filtered sampling when minified. No bicubic, no xBR. Replacement
art is dropped for now; its slot stays and behaves as before. Spec:
`docs/superpowers/specs/2026-11-13-sharp-pixels-design.md`; plan:
`docs/superpowers/plans/2026-11-13-sharp-pixels.md`.

## Spec rulings (design §9)

- Ruling: SP1 — a sharp pixel is the box average of the nearest-neighbour picture over one output pixel, per axis, in linear light, as one bilinear tap — cost if wrong: one function.
- Ruling: SP2 — the hand-over to the filtered picture is linear over `lod` 0 to 1 — cost if wrong: a constant (`PICTURE_HANDOVER`).
- Ruling: SP3 — a texture larger than its picture is replacement art and is filtered; the size is the switch — cost if wrong: a flag has to be plumbed through six uniform blocks.
- Ruling: SP4 — footprints are analytic where the map is affine, `dpdxFine`/`dpdyFine` of the continuous position in uniform control flow where it is curved (lens, jelly) — cost if wrong: a golden of those two differs between adapters by more than the tolerance; the fix is a finite difference in the shader. (Not needed: see "Lavapipe" below.)
- Ruling: SP5 — the landscape canvas is 1× (2× only with `hoi` art), `canvas_lod` is in 1× levels and unclamped, and the ground goes through the same sampler with its own level and its own footprint (SP14), so its blur floor joins the band without a line — cost if wrong: the ground's first 60 rows are crisper than a strictly filtered ground would be. *(2026-11-19: the user reversed the sharp landscape on 2026-11-18; the canvas stays 1× but is drawn filtered, `picture_sample`, at every magnification: rulings/2026-11-19-review-round3.md.)*
- Ruling: SP6 — MNTSCRL samples its sky level with the same rule, and gains a view level of detail — cost if wrong: letters shaded in blocks where a smooth ramp was liked better.
- Ruling: SP7 — PANICEND's box-averaged band has sharp columns while a column is at least a pixel wide — cost if wrong: one `mix` weight.
- Ruling: SP8 — the jelly's four sub-samples each take a quarter of the pixel's footprint: the rotated grid's offsets are 0.25 apart on each axis, so quarter boxes tile the pixel on the strip's near-axis-aligned edges (a 1.0-pixel ramp). The 4K look was the tie-break and 0.25 stayed; 0.5 (a 1.25-pixel trapezoid) is the fallback — cost if wrong: one constant.
- Ruling: SP9 — `Enhancer` and `Enhanced` keep their names, although they now only decode — cost if wrong: a rename later, across nine crates.
- Ruling: SP10 — goldens are re-blessed once per effect (TECHNO with PANICEND, the landscape parts with PAM: SP15), in their own commits, listed by file; classic goldens never — cost if wrong: none.
- Ruling: SP11 — `picture-review` is kept and shows the real sampler — cost if wrong: a tool nobody runs.
- Ruling: SP12 — the hand-over is one scalar, the level of detail of the denser axis. The 320×400 pictures' rows are the denser axis (0.6 units a row against 1 a column), so their columns soften together with their rows in windows about 200 to 400 pixels tall, while the columns are still magnified up to 1.67 times. This is continuous and intended, not a bug — cost if wrong: a per-axis filtered path.
- Ruling: SP13 — where the footprint varies across the screen (the lens, the jelly) the level given to `picture_pixels` is `picture_pixels_lod`: the view's, raised to the footprint's own where the map minifies; replacement art keeps the view's — cost if wrong: a rim a little softer than bilinear.
- Ruling: SP14 — the ground's footprint is the exact one, shear included (`fw.x·rho·√(1 + shear²)`), and is not folded into the ground's level — cost if wrong: one line. *(2026-11-19: void; the filtered ground has no footprint, only its level and blur floor.)*
- Ruling: SP15 — TECHNO and PANICEND switch together (one code commit, one goldens commit), as the landscape and PAM do: their hand-off test compares the two passes — cost if wrong: none.

## Review notes (design §11), in brief

- The ground's footprint ignored its shear: accepted (SP14, a ground probe test).
- TECHNO then PANICEND could not each end green: accepted (SP15).
- PANICEND's base level is unclamped; the lens and the jelly raise their level through `picture_pixels_lod`, which leaves replacement art alone (SP13); the jelly's sub-sample factor is 0.25 (SP8); `jelly_coord` and `lens_at` are evaluated for every fragment, with no early return, so the hardware derivatives are defined.
- Declined for now: PANICEND's `half_rows ≥ 0.5` floor and its columns below 4K. Both are described in the spec's §4.4 with their one-line fixes and are on the hand-check list below.

## Open question for the user

- The commit trailer. `CLAUDE.md` says `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. The commits of this branch, like the twelve before them, name the model that wrote them (`Claude Fable 5.2`) and carry a `Claude-Session` line, because a trailer naming another model would be untrue. `CLAUDE.md` is the user's instruction and formally wins: the user either updates that line or asks for its trailer on these commits. `CLAUDE.md` was not edited.

## Superseded (design §8)

In `docs/superpowers/specs/2026-11-09-picture-enhancer-design.md` (under its banner):

- §1's hybrid and §1.1's "Hybrid, not uniform" and "Our own WGSL" (xBR): superseded. "Runtime GPU", "Replacement art is embedded" and "Classic untouched" stand.
- §2: the output is the picture at scale 1 (`scale` only describes art).
- §3.1–§3.5 (distance, both passes, masks in the distance, tuning): superseded. §3.4's composites and §3.6 (re-running) stand.
- §4.1's API: amended by the sharp-pixels spec §3.2. §4.2–§4.7: `picture_sample` reads `picture_pixels`, and §4.5's `scale` = 2 reads 1.
- §5 (art): stands whole.
- §7.1 (the algorithm's tests): superseded. §7.3's re-bless rule: superseded by the sharp-pixels spec §7.
- §9 A10 (de-banding gate): superseded. A4: stands, the canvas is 1× (2× only for art). A7: the tool is repurposed. A9: `edge_texture`, `deband_texture` and `new`'s `scale` are gone. A1, A2, A3, A5, A6, A8 stand.

In `docs/superpowers/rulings/2026-11-09-picture-enhancer.md` (under its banner):

- PE2 (distance space): superseded, there is no distance. PE1, PE3 stand.
- "stair test ideal crossings", "production tuning stays constants; `Enhancer::with_tuning`", "tuning frozen" and the "Frozen tuning" section: superseded (deleted code).
- "the AK-M2 ground blur floor now counts 2× levels": superseded for the 1× canvas, which counts 1× levels again; it still describes the art canvas.
- "the plan double-counted the canvas scale": moot, `canvas_lod` is now in 1× levels.
- "Looks left to the user's judgement" (crisp stars, harder stipple): closed; they are the original pixels.
- The performance table stands as history; a run is now one decode and the mips.

Per-effect rulings that stand and are relied on: SR1 (the de-ringed Catmull-Rom, now the filtered path only), AK-M2 (ground), AK-S1 (prefer analytic to `fwidth`), MS-M3, JL5, JL-M2, CR-M1, TC4, TC6, BL3, LZ8, LZ9.

## Rulings made during execution

Task 1 (the sampler, the scale-1 decode):

- Ruling: the expected values of the edge, shift, wrap and cut-out tests are the box average of the nearest-neighbour picture computed on the CPU (the rule itself); the plan's closed form is asserted as well on the vertical edge — cost if wrong: none.
- Ruling: `picture_pixels_lod` is compared within 1/1024 relative, not the plan's 1e-5: the probe's target is a half float — cost if wrong: none.
- Ruling: no tolerance was widened. Integer magnification stays within 1/1024 at 3× on both adapters, so the plan's C/256 allowance for 3× is not used.

Task 2 (LOGOS, TECHNO, PANICEND, CRED):

- Ruling: the jelly test reaches the smooth state through `Timeline::at`, `transform` and `entry_scale`; no hidden helper was added to `pass.rs` — cost if wrong: none.
- Ruling: CRED's interior test takes its expected colour from the CPU (the screen's palette entry index + 16), not from classic's frame, as the spec prefers where the test can reach it. It covers screen 5 only, which is sparse artwork — cost if wrong: another screen's fault goes unseen by this test; the goldens cover four screens.
- Ruling: PANICEND's uniform test expects the 1× base level, `log2(240/180/0.6)` at 320×180 and a negative one at 4K (the base level is unclamped) — cost if wrong: none.
- Ruling: the look checks of Tasks 2 to 4 were made on 3840×2160 exports of the release binary, not on the plan's 1500×1125 or 1280×720 scratch renders — cost if wrong: none (4K is the size the look is for).

Task 3 (LNS&ZOOM, MNTSCRL, the landscape, PAM):

- Ruling: the LENS face test compares smooth against the CPU palette colour (tick 300 is the plain palette, asserted) and checks classic against it too, instead of smooth against classic — cost if wrong: none.
- Ruling: the rotozoomer test picks the widest view with at least three output pixels a texel and requires at least 16 palette indices in view. The plan's "any tick with `lod_rot == 0`" could land on a flat, hugely magnified view where the old bicubic path passed too — cost if wrong: none.
- Ruling: MNTSCRL's interior test runs at tick 130 as well as tick 12: at 12 no palette entry is above 11/63; at 130 the leaves are at full contrast and the lettering is still off (asserted at both) — cost if wrong: none.
- Ruling: the ground test's third part searches ground rows 0 to 5 and the centre column for the strongest column edge (24/255 at column 308, canvas row 550). The plan's row 551 has no edge of 16/255, the ice is dark there. The 16/255, C/16 and C/32 bounds are the plan's; replacing the sheared footprint by `fw·rho` makes the test fail — cost if wrong: none.
- Ruling: `the_stars_do_not_shimmer_under_a_pan` passes on the old filtered path too (a continuous filter does not shimmer either). It pins a property; it was not a fail-first test — cost if wrong: none.
- Ruling: the landscape and PAM are one code commit (`01c816e`) and one goldens commit (`50df054`), in that order: the canvas, its shader, the three parts over it and PAM's frames together (SP15's second group) — cost if wrong: none.
- Ruling: `landscape` gained `png` as a dev-dependency (the art-canvas test encodes a PNG); `Cargo.lock` gained that one edge. No new workspace dependency — cost if wrong: none.
- Ruling: `u2a` needed no change — cost if wrong: none.
- Ruling: PAM's grid ghost (plan Task 3 Step 12) shows, and the plan's remedy was built, looked at and not kept. On a 4K in-between (layer scales about 1.04 and 0.96) stars of the base stand inside the cloud as crisp squares with a coloured square where the warped frame hid them, and the two frames' pixel grids overlap. The remedy (`picture_sample` for a layer whose scale is not 1, weighted by `|scale − 1| / 0.02`) turns the cloud bicubic on every in-between and crisp only at key frames, and the star squares stay, because they come from `base(p) − b(p′)` and not from the filter. That is the look the user turned down plus a pulse. The frames stay sharp at every scale — cost if wrong: the user prefers the soft in-betweens; the remedy is about ten lines of `pam.wgsl`. **Superseded (review round 3, 2026-11-19; the user's note "Explosion effect is very pixelated."):** the frames are now filtered (`picture_sample`) at every tick, key frames and in-betweens alike, so there is neither a block grid nor a pulse; the grid ghost is gone with the blocks (`docs/superpowers/rulings/2026-11-19-review-round3.md`, PAM).

Task 4 (the shrink):

- Ruling: `Params` lost its `scale` lane; the uniform buffer stays 32 bytes and the Rust write packs `size, mask_kind, mask_arg, cutout` — cost if wrong: none.
- Ruling: `Enhancer::run` asserts `out.size() == input.size` (was `out.picture()`): the texture itself must be the picture's size, so replacement art cannot be decoded into — cost if wrong: none; no caller did.
- Ruling: of the old `tests/enhancer.rs`, `mips_fold_the_odd_edge_like_the_cpu_chain` is Task 1's `the_decode_builds_the_cpu_mips` (the same 5×3 picture against `mip_chain`), `the_green_mask_follows_the_flag` and `index_at_least_masks_the_high_indices` are inside `the_masks_cut_or_cover` (every rule, cut-out on and off, rgb and α), and `one_colour_is_the_identity` is the same assertion as `a_one_colour_picture_keeps_its_colour` once both are on the decode. Those four were folded, as the plan allows for the masks, rather than kept as duplicates. `a_one_colour_picture_keeps_its_colour` checks every mip level; `mips_box_down_to_one_texel` (8×8, four levels), `two_runs_in_one_encoder_keep_their_palettes` and `a_run_fits_the_budget` (same limits; one decode and eight mips) moved to `tests/decode.rs`. `a_scale_one_enhanced_has_no_scratch` became `tests/enhanced.rs`'s `new_is_the_pictures_size_with_a_full_chain` — cost if wrong: none; `srr-picture` has 45 tests.
- Ruling: the consumers' identifiers and words that name the type (`enhancer: Enhancer`, "the enhancer runs once") stay, following SP9. What changed is what was untrue: the `SCALE`, `FACE_SCALE` and `ENHANCE_SCALE` constants are gone, pass labels read "… decode", `enhance_face`, `enhance_pictures` and MNTSCRL's `enhance` are `decode_…`, and comments about de-banding or an enhanced picture were reworded — cost if wrong: a later rename with SP9's.
- Ruling: `picture-review` writes `src/`, `bicubic/`, `sharp/`, `pairs/` and `crops/`. `image::catmull_rom` takes an output size (no pre-filter; it is for enlarging). The sharp pass's footprint is `picture size / target size` per axis, which is `(1/M, 1/(M·aspect))` up to the rounding of the target to whole pixels. The built-in crops are kept, in source pixels, and scaled to the output; `--crop` rectangles are in output pixels. An output side above 8192 is refused with a message — cost if wrong: none.
- Ruling: no golden changed in Task 4: the scale-1 decode is the code Tasks 2 and 3 already drew through.

No tolerance was loosened in any task.

## Goldens re-blessed

All are `tests/golden/<name>-smooth-{320x180,180x320}.png`, the intended look change, blessed on Dozen. 93 files in all; `git diff main --name-only -- tests/golden` lists no `*-classic-*` file.

- LOGOS (20 files, `5b426e3`): `beglogo-100`, `beglogo-171`, `endlogo-96`, `endlogo-300`, `endlogo-576`, `jplogo-40`, `jplogo-100`, `jplogo-235`, `jplogo-300`, `jplogo-635`. Unchanged: `beglogo-20` (all white).
- TECHNO and PANICEND (8 files, `607bbcc`): `techno-3505`, `panicend-1.5`, `panicend-4`, `panicend-30`. Unchanged: `techno-100`, `-1000`, `-1248`, `-1320.5`, `-1480`, `-2750`, `-3370` (no troll on screen), `panicend-61` (the dot).
- CRED (8 files, `b6f47f5`): `cred-50`, `cred-200`, `cred-330`, `cred-3417`: every CRED smooth golden. Unchanged: every `endscrl-*` (no picture).
- LNS&ZOOM (9 files, `cd5d122`): `lnszoom-20`, `-530`, `-1000`, `-1500` in both shapes, and `lnszoom-2448-smooth-320x180`. Unchanged: `lnszoom-2448-smooth-180x320` and `lnszoom-3100` (the rotozoomer is past the hand-over there: the filtered path, bit for bit).
- MNTSCRL (12 files, `9df9123`): `mntscrl-12`, `-200`, `-681`, `-1281.5`, `-1881`, `-2010`: every MNTSCRL smooth golden.
- ALKU (12 files, `50df054`): `alku-2730`, `-3550`, `-4600`, `-5200`, `-5420`, `-5551`. Unchanged: `alku-1296`, `alku-2296` (no landscape on screen).
- U2A (12 files, `50df054`): `u2a-500`, `-1100`, `-1250`, `-1320`, `-1400`, `-1545`: every U2A smooth golden.
- PAM (12 files, `50df054`): `pam-100`, `-214`, `-262`, `-300`, `-330`, `-352`. Unchanged: `pam-198` (the flash), `pam-370` (the white).
- Every other effect's goldens (3DSINFLD, CUBE, DDSTARS, ENDSCRL, GLENZ, MINVBALL, PLASMA, RAYSCRL, TUNNELI, U2E): unchanged.

## Lavapipe

`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json SRR_REQUIRE_GPU=1 cargo test --workspace --no-fail-fast` at the end of Task 4: 95 suites, 925 passed, 1 failed, 8 ignored, 0 warnings.

- Every golden holds on lavapipe within 0.5 %, the lens's (`lnszoom-530`, `lnszoom-1000`) and the jelly's (`jplogo-*`) among them; none was re-blessed there. SP4's finite-difference fallback was not needed.
- The one failure is not this branch's: `srr-gpu`'s `the_mean_of_a_dithered_flat_field_is_its_true_value` (`crates/srr-gpu/tests/headless.rs`, the tonemap dither into `Rgba8UnormSrgb`: mean 60.44 for 60.30, limit 0.1). The branch does not touch `crates/srr-gpu`. `main` fixed the test after this branch left it (`1efb7df`, "an sRGB destination is held to half a step"); the branch was not rebased or merged, so it shows here until it meets `main`.
- Without `--no-fail-fast` the run stops at that test binary and reports only the 47 suites before it (601 passed).
- On Dozen (the local adapter) the same tree: 95 suites, 926 passed, 0 failed, 8 ignored, 0 warnings.

## Looks left to the user's judgement

The hand check of the spec's §6.5: the Windows build, smooth, at 4K and at an odd window size; all nine pictures; ALKU's pan (stars) and MNTSCRL's scroll in motion; the rotozoomer zooming through the hand-over; PANICEND's squeeze; the lens crossing the face. Everything was judged from stills and tests; nothing was judged in motion.

- JPLOGO's jelly edges at the quarter footprint (SP8; 0.5 is the fallback).
- The lens's rim and a squashed jelly handing over to the mips (SP13).
- PANICEND below 4K: columns soften briefly during the squeeze before `boxed` sharpens them again; and at 4K the rows fade through a one-source-row box for a couple of ticks.
- PAM in-betweens: the grid ghost inside the cloud (above), and the squared ramp on the mask's edge (`s.a · (s.rgb − b.rgb)`). (The grid ghost is void since review round 3: the frames are filtered.)
- The scalar hand-over: the 320×400 pictures in windows 200 to 400 pixels tall, where columns soften with the rows (SP12).
- The ground's first rows off the centre column: fanned column edges one pixel across, and the kink from vertical to fanned columns at the band's edge.
- MNTSCRL's letters shaded in the sky's blocks (SP6), and MNTSCRL at small windows, which now has a view level of detail.

## Not leftovers

The words xBR and Hyllian remain on purpose in two places, and the deletion check does not cover them:

- `docs/`: the 2026-11-09 spec, plan and rulings keep describing the hybrid enhancer, as history, under their banners; the sharp-pixels spec and plan and this file name what was removed.
- `assets/art/README.md`: its offline recipe keeps naming `xbrz-cli`. The art slot is unchanged, and the recipe is how a replacement picture would be made.

`grep -rn -i "xbr\|hyllian" crates effects tools bins README.md` returns nothing. `grep -rn "deband\|edge_texture\|with_tuning\|Tuning\b\|tuning::\|T_LO\|fs_classify\|fs_upscale" crates effects tools bins` returns two lines, both `PAINT_LO` in `effects/lnszoom/src/lnszoom.wgsl` (the painted area's low corner, which the pattern `T_LO` happens to match); nothing of the tuning is left.
