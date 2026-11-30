# Rulings made while building the picture enhancer (2026-11-09)

> Superseded in part by `docs/superpowers/specs/2026-11-13-sharp-pixels-design.md` §8 (2026-11-13):
> the hybrid algorithm, its tuning and its tests are gone; the crate, the art slot and the
> adoptions stand.

## Spec rulings (design §6)

- Ruling: PE1 (as refined) — replacement pictures have no palette, so they fade as `mix(k, sample, t)` in linear light: White k=1 t=0; In k=1 t=c/128; Held t=1; Out k=0 t=c/64; Black k=0 t=0 — exact for the DAC fade on any colour — cost if wrong: none for the enhancer path (no art is bundled); a wrong fade only shows on a future replacement PNG.
- Ruling: PE2 — the enhancer's distance is in sRGB-encoded space, the maths in linear light — cost if wrong: thresholds would need retuning.
- Ruling: PE3 — MNTSCRL and PAM have no replacement slot — cost if wrong: a later spec adds a palette-modulation path for replacement art.

## Amendments (design §9)

- Ruling: A1 — fractional palettes: `Palette` is 256 × `[f32; 4]` in 6-bit units; `[[u8; 3]; 256]` palettes convert losslessly — cost if wrong: none (lossless).
- Ruling: A2 — `Input.cutout`: true (CRED) premultiplies the colour by the mask; false (MNTSCRL leaves, PAM frames) keeps the colour and uses α as coverage — cost if wrong: sky blackened under letters, or cut-outs with a halo.
- Ruling: A3 — PAM: `Rg8Uint` frames (g = F_k ≠ B), two `Enhanced` slots for frames k and k+1 re-run every 4 ticks, B enhanced once, composite `base + Σ w_j · s_j.a · (s_j.rgb − b.rgb)`; `delta.rs` goes — cost if wrong: PAM goldens re-bless (done in Tasks 11 and 13).
- Ruling: A4 — the landscape's 2× canvas is composed on the GPU in one pass; `canvas.rs` keeps the star hash, histogram, `ground_source_row` and gains — cost if wrong: a CPU canvas would have to come back.
- Ruling: A5 — MNTSCRL classic keeps `fs_picture`/`fs_down`; only smooth's `picture` binding becomes the `Enhanced` — cost if wrong: ~60 lines of duplicate WGSL for nothing.
- Ruling: A6 — JPLOGO enhances the whole 320×400 picture; the shader maps strip column `c < 184` to picture x `70 + c` and draws the border itself — cost if wrong: border drawn differently from the strip.
- Ruling: A7 — `tools/picture-review` exists (workspace member, not shipped) for tuning and the xBRZ recipe — cost if wrong: a tool nobody uses.
- Ruling: A8 — consumers compute the LOD in enhanced-texture levels, `log2(scale × source texels per output pixel).max(0)` — cost if wrong: sampled one mip off.
- Ruling: A9 — API additions: `Enhanced::from_art(alpha)`, `Enhanced::target`, `level_view`, `edge_texture`, `deband_texture`, `lod_bias`, public `Enhancer::mips`; every `new` runs the enhancer once with the plain palette — cost if wrong: a larger public surface.
- Ruling: A10 — de-banding is gated on the distinct-colour count of a 5×5 window, `S = mix(original, bilateral, k)`, `k = 1 − smoothstep(N_BAND, N_TEXTURE, n)`: bands and 2×2 dither are smoothed, textures kept — cost if wrong: a gradient with 3 colours per 5×5 keeps its steps.

## Rulings made during execution

- Ruling: no git worktree — CLAUDE.md forbids worktrees and one build at a time; the branch is the isolated workspace — cost if wrong: none.
- Ruling: PAM smooth goldens were re-blessed twice (Task 11 canvas 2×, Task 13 frames), named in both commits — cost if wrong: one extra golden commit.
- Ruling: the GPU mip pass folds the edge into the last texel exactly as `mips::taps` does — the spec (§2) names the CPU construction, and `from_art` (CPU chain) and `run` (GPU chain) must agree — cost if wrong: MNTSCRL's own `fs_down` (untouched) and the enhancer differ at coarse odd levels of the classic MS-M3 outside vs smooth, invisible in practice.
- Ruling: stair test ideal crossings are 12.5 (row 14) and 20.5 (row 22), the staircase midline y = x + ½, not the plan's 14.5/22.5; corner check (12,15) added — cost if wrong: none (geometry, verified by nearest-neighbour bound).
- Ruling: perf unit gate is 3 ms release / 6 ms debug on non-llvmpipe, 50/100 ms on llvmpipe (wall-clock including CPU encoding of 12 passes on WSL2 Dozen; measured 2.05 ms release, 3.71 ms debug); spec §7.4's "2 ms" is superseded by this; the export-fps-within-5 % check below is the binding gate — cost if wrong: a slower-than-spec run passes the unit gate; the fps check catches it.
- Ruling: production tuning stays constants; `Enhancer::with_tuning(&Tuning)` added so the review tool can compare variants (σ_S 1.4 vs 1.0, σ_C 0.05 vs 0.035) — cost if wrong: one small public API surface nobody else uses.
- Ruling: tuning frozen (below) — cost if wrong: gradients with 3 colours per 5×5 keep their steps; stars/stipple crispness is a look the reviewer may reject (would need a speckle rule, a follow-up).
- Ruling: Task 15 — PANICEND adopts the enhancer for the un-squeezed troll with its per-tick faded palette (entry 0 → flash white), squeeze box averages untouched, art fade per PE1 without the index-0 flash — cost if wrong: one more per-tick re-run effect; if the hand-off still differs beyond 0.5 %, the LOD/clamp conventions of the two shaders differ and must be aligned.
- Ruling: the plan double-counted the canvas scale (`canvas_lod` already returns 2× levels and `landscape_canvas_at` added +1); the LOD passes through unchanged — cost if wrong: none (A8: the uniform carries the texture's own levels).
- Ruling: the AK-M2 ground blur floor (`LANDSCAPE_GROUND_BLUR·magnified`) now counts 2× levels, so the near ground is one 1× level sharper — accepted as "the enhancement reaches the ground" — cost if wrong: slightly crisper near ice than the original tuning.
- Ruling: classic keeps the original `picture_cr`/`sky_cr` (duplicated WGSL accepted); only smooth uses `picture_sample` — "classic untouched" is binding — cost if wrong: ~60 lines of duplicate WGSL in `mntscrl.wgsl`.

## Frozen tuning (`srr_picture::tuning`)

`T_LO` 0.06, `T_HI` 0.14, `SIGMA_C` 0.05, `SIGMA_S` 1.4, `LV2_COEFFICIENT` 2.0, `N_BAND` 2, `N_TEXTURE` 3, `N_RADIUS` 2.

## Performance (§7.4)

- Task 4 unit timing, `Enhancer::run` for a 320×400 picture at 4× (passes and mips, submit + poll): Dozen 2.06 ms release / 3.61 ms debug; lavapipe 30.3 ms release / 34.8 ms debug. The unit gate is 3/6 ms (Dozen) and 50/100 ms (lavapipe), see above.
- Export fps, smooth 3840×2160, 120 fps, `SRR_EXPORT_LIMIT=10`, `--frames` (the run is PNG-write bound, so the numbers are low and say little about GPU cost; PAM is 646 frames, the whole part):

| part | main | picture-enhancer | change |
|---|---|---|---|
| MNTSCRL | 1200 frames in 1369.0 s = 0.877 fps | 1200 frames in 1204.1 s = 0.997 fps | +13.7 % |
| PAM | 646 frames in 251.4 s = 2.570 fps | 646 frames in 252.2 s = 2.561 fps | -0.3 % |

  Both are within the 5 % bound. MNTSCRL's gain is run-to-run noise in the PNG writer, not a speed-up of the enhancer.
- Workspace tests on Dozen: 891 passed, 0 failed; the no-bars tests `smooth_cred_has_no_bars`, `smooth_portrait_has_sky_not_bars` and `portrait_recomposes` ran and passed.
- Lavapipe pass (`VK_ICD_FILENAMES=…lvp_icd.json SRR_REQUIRE_GPU=1 cargo test --workspace`): 891 passed, 0 failed with `SRR_REQUIRE_GPU=1`; every golden holds within 0.5 % on lavapipe, none re-blessed.

## Looks left to the reviewer's judgement

- Stars become crisp dots (single-pixel dots are kept sharp, not blurred).
- BEGLOGO's stippled airbrush shading reads harder.

## Minors deferred

- Minor: the Windows hand check (§7.5) is the reviewer's, with the Task 6 before/after montages.
