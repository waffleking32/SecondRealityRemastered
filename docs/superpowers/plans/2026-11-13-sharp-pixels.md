# Sharp Pixels Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the smooth style every hand-drawn picture (BEGLOGO, ENDLOGO, JPLOGO, the troll in
TECHNO and PANICEND, the 21 CRED screens, the LENS face, the rotozoomer's `rotpic`, HILLBACK, the
landscape canvas of ALKU/U2A/PAM, the PAM frames) shows its original pixels as crisp blocks whose
edges ramp over one screen pixel at any window size, handing over continuously to today's
mip-mapped filtered sampling when minified. xBR, de-banding and their tuning are deleted. Classic
is untouched. The art slot keeps working and stays empty.

**Architecture:** `srr-picture`'s WGSL gains `picture_pixels` (one bilinear tap at a shifted level-0
position, mixed into `picture_sample` over `lod` 0..1) with `picture_edge`, `picture_footprint_of`
and `picture_footprint`. The enhancer shrinks to "decode the palette at the picture's own size,
build the mips". Each consumer makes its `Enhanced` at scale 1 and calls `picture_pixels` with the
picture's size and a per-axis footprint: analytic where its map is affine, hardware derivatives of
the continuous position where it is curved (the lens, the jelly). A texture larger than its picture
is replacement art and stays filtered; no flag is plumbed. The landscape canvas becomes 1×
(640 × 950; 2× only with `hoi` art).

**Revised after review (2026-11-13):** spec §11 lists what changed and why. In this plan: TECHNO
and PANICEND are one code commit and one goldens commit; the ground's footprint includes its
shear; the lens and the jelly raise their level where their map minifies (`picture_pixels_lod`);
the jelly's sub-samples take a quarter of the footprint; several tests are corrected or added.

**Tech Stack:** unchanged (Rust, edition 2024, wgpu 30.0.1, naga WGSL). No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-13-sharp-pixels-design.md`. Read it with this plan: §2 is
the sampler's maths and the footprint rules, §3 the enhancer after the change, §4 each effect, §6
the tests, §7 the golden policy. Section numbers below are that spec's.

## Rules for every task

- Branch `sharp-pixels`. Never push, merge or tag. No git worktrees. One build at a time.
- Gate before each code commit: `cargo fmt`; `cargo test --workspace` (0 failures, 0 warnings);
  `cargo clippy --workspace --all-targets -- -D warnings`, and again with `--release`.
- GPU tests skip with `skipped: no adapter` unless `SRR_REQUIRE_GPU=1`; locally they run on Dozen.
- Tests first: write the task's new tests, run them, see them fail for the stated reason, then
  write the code.
- **Classic must stay byte-identical.** No classic shader branch, classic texture or
  `*-classic-*` golden changes. After any bless run `git status --porcelain tests/golden`; a
  classic file in that list means classic was touched: stop and fix, do not commit it.
- **Golden policy (§7).** An adopting effect's smooth goldens are re-blessed once, in a commit of
  their own. The order for each effect is: write the code; look at one magnified frame of the
  effect (the crate's `dump_4k` test where there is one, else a 1500×1125 render written from a
  scratch test) and check it is crisp blocks, not blur and not garbage; bless
  (`SRR_BLESS=1 cargo test -p <crate>`); `git status --porcelain tests/golden`; run the whole gate
  with the blessed goldens in the tree; then make two commits back to back, the code first
  (without `tests/golden`), the goldens second. The goldens commit's message lists every file
  that changed and says which of the effect's smooth goldens did not. The workspace is green
  after each such pair, and so at the end of every task. Two groups cannot be green one effect
  at a time and are each **one** code commit and **one** goldens commit: TECHNO with PANICEND
  (PANICEND's `smooth_starts_where_techno_ends` renders both passes and compares them), and the
  landscape parts with PAM (one canvas). Inside a group, run only the group's crates' tests
  until both halves are written; the workspace gate runs once, on the whole group.
- Commit messages end with:

      Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>
      Claude-Session: https://claude.ai/code/session_015XMfwA3GnCpjTTBnuWNyhd

  **Open question for the user, not settled here:** `CLAUDE.md` still says
  `Co-Authored-By: Claude Opus 5.5`, while the twelve most recent commits name the model that
  wrote them (Fable 5.1, then 5.2). This plan follows those commits. `CLAUDE.md` is the user's
  instruction and formally wins: the user either updates that line or asks for its trailer
  (spec §11). Implementers do not edit `CLAUDE.md`, and the final report repeats the question.

- Where this plan's expected value disagrees with what the code provably does, fix the test, say
  so in the commit message, and add a line to the rulings file in Task 4.

### The interior rule (used by every effect's new test)

For a view whose footprint is `(fx, fy)` source pixels per output pixel, an output pixel whose
source position is `(sx, sy)` is **interior** when `fract(sx)` lies in
`[fx/2 + 0.02, 1 − fx/2 − 0.02]` and `fract(sy)` likewise in y. Its footprint lies inside one
source pixel, so smooth must show exactly that pixel's palette colour. A test computes `(sx, sy)`
in `f64` from the effect's public transform (the same arithmetic as the shader), and for every
interior pixel of the picture's area asserts the expected colour within 2/255 per channel. It also
asserts that at least 10 % of the area's pixels were interior, so the test cannot pass by checking
nothing. The size is 1500×1125 for parts fitted to 4:3 (4.6875 px a unit: not an integer) and
1280×720 for the landscape parts, unless a step says otherwise. Each of these tests fails before
its effect adopts the sampler (the enhancer's output is not the original pixels) and passes after.
The expected colour comes from the CPU where the test can reach it (the picture's index through
the palette the smooth frame is drawn with, through the file's `byte` helper); classic's frame at
the same tick and size is a stand-in only where classic provably shows the same palette then.

### Why the order is T1 → T4 as asked, with one addition to T1

Adopting the sampler on the 4× enhancer output would sharpen xBR's picture, not the original
pixels, and every golden would move twice. So Task 1 also teaches `Enhancer::run` to decode when
the `Enhanced` was made at scale 1 (nothing uses that yet, like the sampler). Tasks 2 and 3 switch
each effect from "scale 4 + `picture_sample`" to "scale 1 + `picture_pixels`" in one commit each
(one commit for TECHNO with PANICEND, and one for the landscape with PAM).
Task 4 deletes the then-unused xBR path and the `scale` argument. Every task ends green and each
effect's goldens move once.

---

## Task 1: the sampler and the scale-1 decode in `srr-picture` (nothing uses them yet)

**Files:**
- Modify: `crates/srr-picture/src/picture.wgsl` (append §2.2's constants and five functions; fix
  the header comment)
- Modify: `crates/srr-picture/src/lib.rs` (the `WGSL` doc comment names the new functions)
- Modify: `crates/srr-picture/src/enhance.wgsl` (add `fs_decode`)
- Modify: `crates/srr-picture/src/enhancer.rs` (a `decode` pipeline; `run` decodes at scale 1)
- Modify: `crates/srr-picture/src/enhanced.rs` (`Enhanced::new` makes no scratch at scale 1)
- Modify: `crates/srr-picture/tests/common/mod.rs` (helpers below) and
  `crates/srr-picture/tests/enhanced.rs` (its PNG helpers move to `common`)
- Create: `crates/srr-picture/tests/decode.rs`
- Create: `crates/srr-picture/tests/pixels.rs`

### Part A: the decode

- [ ] **Step 1: tests first, `tests/decode.rs`.** Add to `tests/common/mod.rs`
  `pub fn decode(gpu, w, h, indices, green: Option<&[u8]>, palette, mask, cutout) -> (Enhanced, Vec<[f32; 4]>)`:
  upload as `enhance` does, `Enhanced::new(gpu, (w, h), 1)`, `Enhancer::new(gpu).run(..)`, submit,
  return the `Enhanced` and level 0 read with `read_f16`. Tests (all `TOL = 1/1024`,
  `lin(v6) = srgb::decode(v6 / 63)`):
  - `a_picture_decodes_to_its_palette`: a 16×8 picture holding a 6-step ramp, a 2×2 checker of two
    near greys (6-bit 20 and 22), a diagonal stair of two far greys (5 and 60) and single dots;
    palette `grey_palette`. Every level-0 texel is `[lin(g), lin(g), lin(g), 1]` of its own index.
    (Under the xBR path at scale 1 the checker is averaged and the stair filled: this test fails
    before Step 2.)
  - `the_masks_cut_or_cover`: for `Green` (with a green plane), `IndexAtLeast(2)`, `IndexIsNot(1)`:
    with `cutout: false` rgb is the colour everywhere and α the mask; with `cutout: true` rgb is
    colour × mask and α the mask. `None`: α 1.
  - `a_fractional_palette_decodes`: `Palette::from_6bit_f32` entries 0.5 and 11.5.
  - `a_scale_one_enhanced_has_no_scratch`: `Enhanced::new(gpu, (320, 400), 1)`: `size() == (320,
    400)`, `scale() == 1`, `mip_levels() == 9`, `lod_bias() == 0.0`, `edge_texture().is_none()`.
  - `the_decode_builds_the_cpu_mips`: a 5×3 picture: every level equals
    `mips::mip_chain(level 0, 5, 3)`.
- [ ] **Step 2: run them.** `cargo test -p srr-picture --test decode`. Expected:
  `a_picture_decodes_to_its_palette` fails (at least the stair's corner texels are filled) and
  `a_scale_one_enhanced_has_no_scratch` fails on the scratch.
- [ ] **Step 3: implement.**
  - `enhance.wgsl`, after `linear_at`:

    ```wgsl
    // Scale 1 (sharp-pixels spec §3.1): the picture as it is. Each texel is its palette colour in
    // linear light (times the mask when cutting out); alpha is the mask.
    @fragment
    fn fs_decode(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
        return linear_at(vec2<i32>(f.xy));
    }
    ```
  - `enhancer.rs`: a field `decode: wgpu::RenderPipeline` built like `classify` with layout
    `layout_1`, entry `fs_decode`, one `Rgba16Float` target. In `run`, after the params and palette
    writes and the `g0` bind group, and before the scratch is looked up:

    ```rust
    if out.scale() == 1 {
        full_screen(enc, "srr-picture decode", &[out.level_view(0)], &self.decode, &[&g0]);
        self.mips(enc, out);
        return;
    }
    ```
    (move the `scratch` `expect` and the `g1` group below it). If wgpu rejects pipeline constants
    the entry point does not use, give this pipeline no constants.
  - `enhanced.rs`: `Enhanced::new` calls `Enhanced::build(gpu, picture, scale, scale > 1)`; its doc
    says scale 1 is the decoded picture with no scratch.
- [ ] **Step 4: run** `cargo test -p srr-picture`. All of `decode.rs` passes; `enhancer.rs`'s
  `mips_fold_the_odd_edge_like_the_cpu_chain` (which runs at scale 1) still passes.

### Part B: the sampler

- [ ] **Step 5: tests first, `tests/pixels.rs`.** A probe pipeline as `tests/enhanced.rs`'s, but
  rendering into a `Target` and read back with `read_f16(&gpu, &target.texture, 0)` (float, no
  tonemap). Its shader is `srgb::with_wgsl(&srr_picture::with_wgsl(PROBE))`:

  ```wgsl
  struct P {
      // The source position of output pixel centre p, in pixels: st = a.xy * p.x + a.zw * p.y + b.xy.
      a: vec4<f32>,
      // xy: the offset; z: lod; w: the mode.
      b: vec4<f32>,
      // xy: the picture size given to picture_pixels.
      size: vec4<f32>,
  };
  @group(0) @binding(0) var<uniform> u: P;
  @group(0) @binding(1) var tex: texture_2d<f32>;
  @group(0) @binding(2) var samp: sampler;

  @fragment
  fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
      let st = u.a.xy * p.x + u.a.zw * p.y + u.b.xy;
      let hardware = picture_footprint(st);                 // uniform control flow
      let analytic = picture_footprint_of(u.a.xy, u.a.zw);
      let uv = st / u.size.xy;
      switch (i32(u.b.w)) {
          case 1: { return picture_pixels(tex, samp, uv, hardware, u.b.z, u.size.xy); }
          case 2: { return picture_sample(tex, samp, uv, u.b.z); }
          case 3: { return textureSampleLevel(tex, samp, uv, 0.0); }
          case 4: { return vec4<f32>(hardware, analytic); }
          case 5: { return vec4<f32>(picture_pixels_lod(tex, analytic, u.b.z, u.size.xy)); }
          default: { return picture_pixels(tex, samp, uv, analytic, u.b.z, u.size.xy); }
      }
  }
  ```

  The helper takes the `Enhanced`, the target size, `a`, `b`, `size` and an `AddressMode` (the
  sampler is linear/linear/linear-mip). Pictures come from `common::decode` (grey palettes), so
  expected values are `lin(grey)`. `C` below is the contrast `|lin(A) − lin(B)|`. Tests (§6.1):
  1. `integer_magnification_is_exact_blocks`: an 8×4 checker of greys 10 and 50; `m` = 4 (target
     32×16) and `m` = 3 (24×12); `a = (1/m, 0, 0, 1/m)`, `b.xy = 0`, lod 0. Every output pixel
     equals source pixel `(x/m, y/m)` within 1/1024. At `m` = 3 only, 1/3 is not exact in `f32`:
     a footprint's low edge can come out a rounding error under a pixel boundary, `a` is then
     0.9999998, and an adapter that truncates its 8-bit bilinear weight is off by `C/256` (about
     0.002, over 1/1024). See Step 8 for what to do then.
  2. `an_edge_ramps_over_one_pixel`: an 8×4 picture, columns 0–3 grey 10, columns 4–7 grey 50.
     `a = (1/5.4, 0, 0, 1)`, target 43×4. Pixel `j`'s expected value is
     `mix(A, B, clamp((j + 1)/5.4 − 4, 0, 1/5.4) · 5.4)`; assert within `C/128`, and at most one
     pixel a row differs from both A and B by more than `C/128`. Repeat transposed (a 4×8 picture,
     rows 0–3 / 4–7, `a = (1, 0, 0, 1/5.4)`), and once with `a = (1/9, 0, 0, 1/5.4)` on an 8×8
     picture split in a quadrant pattern (both ramps at once; the corner pixel is the bilinear
     product of the two coverages).
  3. `a_sub_pixel_shift_moves_the_edge_continuously`: test 2's first case with
     `b.x = −k/(8 · 5.4)`, `k` = 0..=8 (the picture moves right by `k/8` of an output pixel).
     Every pixel equals the shifted coverage formula within `C/128`; the row's sum changes by
     equal steps (each within `C/64` of `C/8`).
  4. `a_star_keeps_its_light`: an 8×8 picture, one pixel grey 60 on grey 0 at (3, 4).
     Magnifications `(mx, my)` = (1, 1), (1.5, 1.5), (5.4, 9); target `ceil(8·mx) × ceil(8·my)`;
     shifts of 0, 3/8 and 5/8 of an output pixel in x and in y (nine combinations). The image's
     red sum is `mx · my · lin(60)` within 1 %.
  5. `magnification_one_is_bilinear`: `a = (1, 0, 0, 1)`, `b.xy = (0.3, 0.7)`, lod 0: mode 0 equals
     mode 3 within 1/1024 on the checker.
  6. `minified_is_the_filtered_path`: `a = (2.5, 0, 0, 2.5)` on a 32×32 patterned picture: for lod
     1.0, 1.7 and 3.0 mode 0 equals mode 2 within 1e-6; for lod 0.5, mode 0 equals
     `0.5 · (mode 0 at lod 0) + 0.5 · (mode 2 at lod 0.5)` within 1/1024; for lod −3, mode 0 equals
     mode 0 at lod 0 exactly.
  7. `a_rotated_block_keeps_its_colour`: the 8×8 checker of single pixels, rotation 30°, 6×:
     `a = (cos, sin, −sin, cos)/6`, `b` so the picture's centre is the target's (target 64×64).
     In `f64`, for each output pixel compute `st` and `d` = the smaller of the distances from
     `st.x` and `st.y` to their nearest integers, in output pixels (`d · 6`); where `d · 6 > 1.0`
     and `st` is inside the picture the pixel is its block's colour within `C/128`. Mode 4: the
     hardware footprint equals the analytic `(1/6, 1/6)` within 1 % at every pixel.
  8. `the_wrap_is_an_edge_like_any_other`: an 8×2 picture, column 0 grey 10, column 7 grey 50,
     the rest grey 30; `Repeat` sampler; `a = (1/5.4, 0, 0, 1)`, `b.x = 6` so the row runs from
     source 6 to past 10. Expected: test 2's coverage formula over the periodic picture. Modes 0
     and 1 both match it within `C/128` (mode 1 takes derivatives of the *unwrapped* position,
     §2.4 rule 3). With `ClampToEdge` every pixel past source 8 is grey 50.
  9. `a_cut_out_edge_is_premultiplied`: an 8×2 picture decoded with `MaskRule::Green`,
     `cutout: true`, columns 0–3 artwork grey 40, columns 4–7 cut out; test 2's geometry. The
     mixed pixel is `(c · lin(40), c)` for its coverage `c` (α within 1/128, rgb within `lin(40)/128`).
  10. `art_stays_filtered`: `Enhanced::from_art` of an 8×4 PNG for a 4×2 picture (move
      `tests/enhanced.rs`'s `encode_png`/`checker_png` into `common`), `size = (4, 2)`,
      `a = (1/6, 0, 0, 1/6)`: mode 0 equals mode 2 within 1e-6 at lod 0 and 1.5.
  11. `a_zero_footprint_is_the_pixel_under_it`: `a = 0`, `b.xy = (2.5, 1.5)`: every output pixel
      is source pixel (2, 1), finite.
  12. `the_probe_is_pure`: two renders of test 7 are identical values.
  13. `the_curved_map_level_follows_the_footprint`: mode 5 on the checker, lod `u.b.z` = 0.3:
      `a = (0.5, 0, 0, 0.25)` gives 0.3; `a = 0` gives 0.3 (finite); `a = (3, 0, 0, 1)` gives
      `log2(3)`; `a = (1, 0, 0, 6)` gives `log2(6)`, all within 1e-5. On test 10's art texture
      with `size = (4, 2)`, `a = (3, 0, 0, 3)` gives 0.3: art keeps the view's level.
- [ ] **Step 6: run** `cargo test -p srr-picture --test pixels`: fails to build the shader
  (`picture_pixels` is not defined).
- [ ] **Step 7: implement.** Append §2.2's WGSL to `picture.wgsl`, exactly as the spec gives it
  (`PICTURE_HANDOVER`, `PICTURE_MIN_FOOTPRINT`, `picture_edge`, `picture_footprint_of`,
  `picture_footprint`, `picture_pixels`, `picture_pixels_lod`). Update the file's header comment and `lib.rs`'s `WGSL`
  doc to name them.
- [ ] **Step 8: run** `cargo test -p srr-picture`; then on lavapipe:
  `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json SRR_REQUIRE_GPU=1 cargo test -p srr-picture`.
  If a `C/128` bound fails on one adapter by a hair, report the measured error before widening
  it; do not widen past `C/64`. If test 1 fails at `m` = 3 on an adapter, and only there, by no
  more than `C/256`, that adapter truncates its bilinear weight: report the measured error and
  the adapter, and allow `C/256` for `m` = 3 only (`m` = 4 stays at 1/1024). Record either
  widening for the rulings file (Task 4).
- [ ] **Step 9: gate, commit.**
  `srr-picture: picture_pixels, the sharp-pixel sampler; a scale-1 Enhanced is the decoded picture`

**Acceptance:**
- `tests/pixels.rs` (13 tests) and `tests/decode.rs` (5 tests) pass on Dozen and lavapipe.
- No file outside `crates/srr-picture` changed; no golden changed; workspace gate green.
- `picture_sample`, `picture_lod` and every scale-4 enhancer test are untouched and pass.

---

## Task 2: LOGOS, TECHNO, PANICEND and CRED adopt it

Each effect: its interior test first, then scale 1 and the shader, then the effect's whole test
suite, then the look, the bless, the gate and the two commits. Do the four in this order.
**TECHNO and PANICEND are one unit**, like the landscape and PAM in Task 3:
`effects/panicend/tests/panicend_golden.rs:222` (`smooth_starts_where_techno_ends`) renders
`TechnoPass` and `PanicendPass` at 320×180 and 180×320 and allows 0.5 % of pixels to differ by
more than 3/255. With TECHNO on the 1× pixels and PANICEND still on mips of the 4× de-banded
troll that share is very likely exceeded, so the workspace cannot be gated between the two.
Write both, test both, bless both, gate once, then one code commit and one goldens commit.

In `pass.rs` of LOGOS, TECHNO and PANICEND, where `lod` is computed from `view.y / 0.6` alone,
add a comment: rows are the denser axis of a 320×400 picture under the isotropic fit (0.6 units a
row against 1 a column), so this is the hand-over's "denser axis" (spec §2.3, §4) without a `max`.

**Files:**
- Modify: `effects/logos/src/logos.wgsl`, `effects/logos/src/pass.rs`,
  `effects/logos/tests/logos_golden.rs`
- Modify: `effects/techno/src/techno.wgsl`, `effects/techno/src/pass.rs`,
  `effects/techno/tests/techno_golden.rs`
- Modify: `effects/panicend/src/panicend.wgsl`, `effects/panicend/src/pass.rs`,
  `effects/panicend/tests/panicend_golden.rs`
- Modify: `effects/credscrl/src/credscrl.wgsl`, `effects/credscrl/src/pass.rs`,
  `effects/credscrl/tests/credscrl_golden.rs`
- Modify (bless commits only): `tests/golden/{beglogo,endlogo,jplogo,techno,panicend,cred}-*-smooth-*.png`

### LOGOS (§4.1, §4.2)

- [ ] **Step 1: tests first** in `logos_golden.rs`:
  - `smooth_pixels_are_the_picture`: BEGLOGO and ENDLOGO at tick 300 (both Held then:
    `fade::smooth_c` gives `Kind::Held`; assert it), 1500×1125: smooth under the interior rule
    against the picture's own palette colour (Held is the plain palette), with
    `(sx, sy) = ((p.x + ½)·k[0] + k[2], ((p.y + ½)·k[1] + k[3]) / 0.6)` from `pass::transform`,
    `(fx, fy) = (k[0], k[1]/0.6)`, over pixels whose source position is inside the 320×400
    picture.
  - `the_jelly_shows_the_strip_pixels`: JPLOGO smooth at tick 300, 1500×1125. Recompute
    `jelly_coord` (§4.2) in `f64` from the timeline's smooth jelly state and `pass::transform`
    (expose what `uniforms` computes through a `#[doc(hidden)] pub` helper if the test cannot reach
    it). A pixel is interior when the strip position of each of the four rotated-grid samples
    (`p + (−0.125, −0.375)`, `(0.375, −0.125)`, `(0.125, 0.375)`, `(−0.375, 0.125)`) is in the same
    strip pixel, each at least `0.6 · f` from its edges, `f` the pixel's footprint by central
    difference of `jelly_coord`, and the column is below 184. Expected: the strip palette's colour
    of `whole` picture pixel `(70 + col, row)`, within 2/255; at least 10 % of the silhouette is
    interior.
- [ ] **Step 2: run**; both fail (enhanced, bicubic).
- [ ] **Step 3: implement.**
  - `pass.rs`: `const SCALE: u32 = 1;` (doc: the picture is decoded at its own size; art brings
    its own scale). Nothing else: `Look.scale` already comes from `self.picture.scale()`.
  - `logos.wgsl` `picture_mode`:

    ```wgsl
    let fw = vec2<f32>(u.view.x, u.view.y / ROW_UNITS);
    let c = picture_pixels(picture_tex, picture_sampler, s / PICTURE_SIZE, fw, u.fade.w, PICTURE_SIZE).rgb;
    ```
  - `logos.wgsl` jelly: add `jelly_coord` (§4.2, with its two floors `max(a + 1.0, 1e-3)` and
    `max(u.jelly.y - u.jelly.x, 1e-3)`: it is now evaluated on every fragment, rows outside
    `y1..y2` included, and its derivative must stay finite); `jelly_sample(p, fw, lod)` takes
    `col` and `v` from it (its row, silhouette and border tests unchanged) and samples
    `picture_pixels(picture_tex, picture_sampler, vec2(STRIP_LEFT + max(col, 0.5 * min(fw.x,
    1.0)), v) / PICTURE_SIZE, fw, lod, PICTURE_SIZE)` (the `max` keeps the sharp box off
    whole-picture column 69, left of the strip). `jelly_smooth` starts, before its loop (uniform
    control flow: `fs` reaches `jelly_smooth` through conditions on uniforms only), with

    ```wgsl
    let f = picture_footprint(jelly_coord(p));
    let fw = 0.25 * f;
    let lod = picture_pixels_lod(picture_tex, f, u.fade.w, PICTURE_SIZE);
    ```

    and passes `fw` and `lod` to the four calls. The quarter is ruling SP8 (the rotated grid's
    offsets are 0.25 apart on each axis); `lod` rises where a squashed jelly minifies the strip
    (SP13). `backdrop` is unchanged.
- [ ] **Step 4: run** `cargo test -p logos`. The two new tests pass; goldens may fail (expected,
  blessed below); everything else must pass, including
  `smooth_reruns_the_enhancer_only_when_the_fade_changes`, `the_backdrop_is_continuous_in_time`,
  `outside_the_picture_is_its_background` and every classic test.
- [ ] **Step 5: look.** `SRR_LOGOS_4K_DIR=<scratch> cargo test -p logos --release --test logos_golden -- --ignored dump_4k`;
  open one frame of each part: blocks 9 px wide by 5.4 px tall with clean edges. On JPLOGO
  look at the strip's column edges where the jelly is widest and narrowest: an even one-pixel
  ramp. If a slanted column edge shows steps, change the jelly's `0.25` to `0.5`, look again,
  keep the better one and record which in the commit message and for the rulings file (SP8's
  tie-break). The test's `0.6 · f` margin holds for both.
- [ ] **Step 6: bless** `SRR_BLESS=1 cargo test -p logos`; `git status --porcelain tests/golden`
  shows no classic file.
- [ ] **Step 7: gate, then two commits:** `logos: the pictures and the jelly are sharp pixels`
  (code and tests), `logos: re-bless smooth goldens for sharp pixels` (the goldens, with the
  list). "Bless, gate, commit, commit the goldens" below means these two steps.

### TECHNO (§4.3)

- [ ] **Step 8: test first** in `techno_golden.rs`, `the_smooth_troll_is_its_pixels`: tick 3600
  (at rest), 1500×1125, smooth under the interior rule against the picture's palette colour (the
  `colour` closure of `the_troll_extends_its_edges_at_rest`), with the file's `texel` arithmetic
  (`troll_transform`), `(fx, fy) = (k[0], k[1]/0.6)`, restricted to source columns 45..=275 and
  rows 0..=399 (outside them TC6 extends the painted columns on purpose).
- [ ] **Step 9: implement.** `pass.rs`: `SCALE` 4 → 1; the uniform unit test's expected lod
  follows. `techno.wgsl` `troll`:

  ```wgsl
  let fw = vec2<f32>(u.troll_view.x, u.troll_view.y / 0.6);
  var own = picture_pixels(troll_tex, troll_sampler, t / size, fw, lod, size).rgb;
  ...
      own = mix(own, picture_pixels(troll_tex, troll_sampler, e / size, fw, lod, size).rgb, u.troll.z);
  ```
- [ ] **Step 10: run** `cargo test -p techno`; `the_troll_extends_its_edges_at_rest`,
  `the_flash_reruns_the_enhancer_only_while_it_changes` and the classic tests pass unchanged
  (TECHNO's smooth goldens may fail: blessed in Step 13). **Do not run the workspace gate, bless
  or commit yet:** PANICEND's hand-off test compares against this pass and fails until PANICEND
  has switched too. Go straight on to Step 11.

### PANICEND (§4.4)

- [ ] **Step 11: tests first** in `panicend_golden.rs`:
  - extend `smooth_starts_where_techno_ends` to run at 1500×1125 as well as its present size;
  - `the_squeezed_band_keeps_its_columns`: smooth at 1500×1125 at a time where the box mix `m`
    is 1 and the band is still at least three output pixels tall (search `t` from 2.0 to 13.0 in
    steps of 0.5 for `timeline::mix(band_half(t, r), r) == 1.0` and assert one is found), on the
    band's centre row: for every pair of horizontally adjacent output pixels
    that are both interior in x (the interior rule on the column axis alone, `fx = k[0]`) and in
    the same source column between 45 and 275, the two pixels are equal within 1/255. (Catmull-Rom
    columns vary inside a column; sharp ones do not.) At least 40 % of the row's pixels take part.
- [ ] **Step 12: implement.** `pass.rs`: `SCALE` 4 → 1; the test at line ~549 expects
  `(1.0 * u[VIEW][1] / 0.6).log2()`, **still unclamped** (`base_lod`, `pass.rs:122`–`:128`, has
  no `.max(0.0)` and must not get one: a negative base is what keeps the troll sharp until the
  squeeze really minifies its rows, spec §4.4); its comment "0 at 16:9 here" becomes the 1×
  value. `panicend.wgsl`:
  - `bicubic(s, lod)` → `troll_at(s: vec2<f32>, fw: vec2<f32>, lod: f32)`, sampling
    `picture_pixels(troll_tex, troll_sampler, e, fw, lod, vec2<f32>(320.0, 400.0))`; the art fade
    below it unchanged. In `band`: `cr = troll_at(vec2<f32>(r.x, s), vec2<f32>(dx, dy * scale), lod);`
  - `boxed(x, a, b)` gains the sharp columns:

    ```wgsl
    // Columns: sharp while a column is at least an output pixel wide (and the troll is not
    // replacement art); today's four Catmull-Rom columns when columns are minified.
    fn boxed(x: f32, a: f32, b: f32, dx: f32) -> vec3<f32> {
        let k = max(clamp(log2(dx), 0.0, 1.0), u.phase.w);
        var c = vec3<f32>(0.0);
        if (k < 1.0) {
            let e = picture_edge(x, dx);
            c = mix(box_column(i32(e.x), a, b), box_column(i32(e.x) + 1, a, b), e.y);
        }
        if (k > 0.0) {
            ...today's body, into `soft`...
            c = mix(c, soft, k);
        }
        return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    ```
    The comment on `catmull_rom` loses "the un-squeezed picture goes through `picture_sample`".
    `boxed`'s row floor (`half_rows ≥ 0.5` in `band`) is left as it is (spec §4.4, §11).
- [ ] **Step 13: run** `cargo test -p techno -p panicend`: everything but the two parts' smooth
  goldens passes, `smooth_starts_where_techno_ends` at both of its sizes and at 1500×1125
  included. Look at a 1500×1125 frame of each (TECHNO at tick 3600; PANICEND at `t` = 0 and at
  the `t` Step 11's test found). Bless both (`SRR_BLESS=1 cargo test -p techno -p panicend`),
  `git status --porcelain tests/golden` shows no classic file, gate once, then two commits:
  `techno, panicend: the troll and the squeezed band are sharp pixels` (code and tests of both
  crates) and `techno, panicend: re-bless smooth goldens for sharp pixels` (the list, per part).

### CRED (§4.5)

- [ ] **Step 14: test first** in `credscrl_golden.rs`, `the_smooth_picture_is_its_pixels`: a hold
  tick of screen 5 (`5 * cred::SCREEN_TICKS + 200`), 1500×1125, smooth against classic under the
  interior rule with `cred_transform`'s view (`sx = u − left`, `sy = v / 1.2`,
  `(fx, fy) = (k, k/1.2)`), over source pixels that are artwork (the picture's mask flag) and
  whose four neighbours are artwork too (so the backdrop does not show through an edge).
- [ ] **Step 15: implement.** `pass.rs` `enhance_pictures`: `Enhanced::new(gpu, size, 1)`; doc
  comments say "decoded" not "4×". `credscrl.wgsl`: `picture_filtered` → `picture_at`:

  ```wgsl
  // The picture at pixel position s (premultiplied linear rgba, α 1 on artwork): its own pixels,
  // sharp, at the level of detail in `u.glyph.z` (replacement art: filtered).
  fn picture_at(s: vec2<f32>) -> vec4<f32> {
      let size = vec2<f32>(f32(PICTURE_W), f32(PICTURE_H));
      let fw = vec2<f32>(u.view.x, u.view.y / ROW_UNITS);
      return picture_pixels(picture_tex, picture_sampler, s / size, fw, u.glyph.z, size);
  }
  ```
- [ ] **Step 16: run** `cargo test -p credscrl`; `smooth_cred_has_no_bars`, `portrait_recomposes`,
  `every_screen_has_its_own_enhanced_picture` and the classic tests pass. Look at
  `SRR_CREDSCRL_4K_DIR=<scratch> … dump_4k`. Bless, gate, commit
  `credscrl: CRED's pictures are sharp pixels`, commit the goldens.

**Acceptance:**
- The five new tests and the extended hand-off test pass; every pre-existing test of the four
  crates passes without a loosened tolerance.
- `git diff main --stat -- tests/golden` lists only `*-smooth-*` files of beglogo, endlogo,
  jplogo, techno, panicend and cred.
- Workspace gate green after each pair of commits (LOGOS; TECHNO with PANICEND; CRED); each
  goldens commit lists its files.

---

## Task 3: LNS&ZOOM (face and rotpic), MNTSCRL, the landscape (ALKU, U2A) and PAM adopt it

**Files:**
- Modify: `effects/lnszoom/src/lnszoom.wgsl`, `effects/lnszoom/src/pass.rs`,
  `effects/lnszoom/tests/lnszoom_golden.rs`
- Modify: `effects/mntscrl/src/mntscrl.wgsl`, `effects/mntscrl/src/pass.rs`,
  `effects/mntscrl/tests/mntscrl_golden.rs`
- Modify: `effects/landscape/src/{canvas.wgsl,landscape.wgsl,canvas.rs,gpu.rs,lib.rs}`,
  `effects/landscape/tests/landscape_gpu.rs`
- Modify: `effects/alku/src/pass.rs` (one unit test's expected lod), `effects/u2a/src/pass.rs` and
  `effects/u2a/src/u2a.wgsl` (comments only)
- Modify: `effects/pam/src/pam.wgsl`, `effects/pam/src/pass.rs`, `effects/pam/tests/gpu.rs`
- Modify (bless commits only): `tests/golden/{lnszoom,mntscrl,alku,u2a,pam}-*-smooth-*.png`

### LNS&ZOOM (§4.6, §4.7)

- [ ] **Step 1: tests first** in `lnszoom_golden.rs`:
  - tighten `smooth_face_is_the_picture`: at 1600×1200, tick 300 (the face, no ball), smooth
    against classic under the interior rule (`sx = ux`, `sy = uy / 1.2`, `(fx, fy) = (upp,
    upp/1.2)` from `view_transform`) over the painted bounds x 48..=281, y 7..=188, within 2/255;
    the old single-pixel 12/255 check and its "de-banding step" comment go.
  - `the_rotozoomer_shows_rotpic_pixels`: pick a smooth tick in the rotozoom whose
    `smooth_uniforms(..).lod_rot == 0.0` at 1600×1200 (search ticks 1196..3195 in the test and
    assert one exists), with `flash == 0` and `whiten == 0`. In `f64`, per output pixel, compute
    `(uu, vv)` by the shader's formula from `smooth_params`; the footprint is §4.7's; a pixel is
    interior by the rule on both texture axes. Expected: `data().palette[rotpic[(vv mod 256) * 256
    + (uu mod 256)]]` decoded, within 2/255; at least 10 % interior.
- [ ] **Step 2: implement.**
  - `pass.rs`: `FACE_SCALE` 4 → 1; the unit test expects `(240.0f32 / 180.0).log2()`.
  - `lnszoom.wgsl`: `face(q, fw, lod)` with `picture_pixels(picture, picture_sampler, c / size,
    fw, lod, size)`, `size = vec2(320.0, 200.0)`; its `mask <= 0` early return and its clamp
    stay (`picture_pixels` takes no derivatives). Split `lens` as §4.6: `lens_at(r)` holds
    today's `rc`, `dir`, `dd`, `h`, `entry`, `n`, `inside`, `exit`, `leave`, `hit` and returns a
    struct with the face position `(at.x, at.y / ROW)` plus `rc`, `h` and `n` (the tint, glint
    and Fresnel terms need them). **`lens_at` has no early return and no `if` on anything that
    varies by fragment** (`rc = min(rho, RADIUS - 1e-3)` already makes it continuous outside the
    ball). `lens` calls it first, for every fragment, then
    `let fw_through = picture_footprint(through.q);` (the face-space value) and
    `let lod_through = picture_pixels_lod(picture, fw_through, u.s.b.w, vec2<f32>(320.0, 200.0));`,
    and only then today's `if (cover <= 0.0)` early return (`lnszoom.wgsl:113`, which now sits
    above the optics and must move below these lines) and the other `cover` branches, with
    `face(direct, fw_direct, u.s.b.w)` and `face(through.q, fw_through, lod_through)`,
    `fw_direct = vec2(u.misc.z, u.misc.z / ROW)`. No `picture_footprint` call may sit inside an
    `if` on `cover`.
  - `rotozoom`: §4.7's five lines; `wrapped / 256.0` stays the position.
- [ ] **Step 3: run** `cargo test -p lnszoom`; `smooth_extends_the_painted_edge_in_9_16`,
  `smooth_frames_are_pure_around_a_classic_draw`, `black_and_white_frames` and
  `classic_at_4_3_is_the_ports_frame` pass. Render tick 530 (the lens over the face) at 1600×1200
  from a scratch test and look at it: crisp magnified blocks inside the ball, no seam ring where
  the footprint changes, no NaN speckle at the rim, and the rim's compressed band soft (mips),
  not a crawl of unfiltered texels; render tick 531 too and compare the rim. Bless, gate, commit
  `lnszoom: the face and the rotozoomer's picture are sharp pixels`, commit the goldens.

### MNTSCRL (§4.8)

- [ ] **Step 4: test first** in `mntscrl_golden.rs`, `the_smooth_picture_is_its_pixels`: tick 12
  (before the lettering), 1500×1125: inside the 4:3 frame, every interior pixel
  (`sx = r.x`, `sy = r.y / 1.2`, footprint `(view.x, view.y/1.2)`) is the tick's smooth palette
  colour of HILLBACK's index there (`smooth::palette(data, 12.0)`, decoded), within 2/255. The
  test also asserts what its expected value rests on: the lettering is off
  (`!timeline.at(12.0, Style::Smooth).text_on`, i.e. `misc.z == 0`, τ < 136), and every tested
  pixel's reference position `r = p · k.xy + k.zw` (`view_transform`) lies inside the 4:3 frame
  `[0, 320] × [0, 240]`, so the extension's distance `d` is 0 and its blur and darkening cannot
  enter (at 1500×1125 that is every pixel: assert `k.zw == (0, 0)`).
- [ ] **Step 5: implement.** `pass.rs`: `Enhanced::new(gpu, pic, 1)`; docs. `mntscrl.wgsl`,
  smooth's branch of `picture_at`, §4.8's four lines; the comment above it drops "the enhancer's
  4× texture, whose level `lod + 2`…" and says the picture and the sky level are sharp pixels,
  with the view's own level. Classic's branch is not touched.
- [ ] **Step 6: run** `cargo test -p mntscrl` (the `runs()` test and every classic test pass).
  Look at a 1500×1125 smooth frame at tick 1281.5: crisp leaves and sky bands, letters shaded in
  the sky's blocks, the mirrored extension blurring away from the frame. Bless, gate, commit
  `mntscrl: HILLBACK and its sky level are sharp pixels; a view level of detail`, commit the
  goldens.

### The landscape (§4.9)

- [ ] **Step 7: tests first.**
  - `landscape/src/canvas.rs`: `ground_source_row_at(g, 1) == ground_source_row(g)` for g in
    0..400; `ground_source_row_at(g2, 2)` is 299 at 0, 244 at 55 and 56, 299 at 111 and 112 (the
    present 2× function's values); `ground_source_row_at(2k, 2) / 2 == ground_source_row(k)`.
  - `landscape/src/lib.rs`: `the_canvas_lod_counts_units_per_pixel`: `canvas_lod` at 3840×2160 is
    `(1.0f32 / 12.0).log2()`, at 640×360 −1, at 320×180 0, at 80×45 2; a mirrored view the same.
    `lod_for`'s assertions stay.
  - `landscape/tests/landscape_gpu.rs`:
    - `the_canvas_is_sky_band_and_ground` for the 1× canvas: 640 × 950, 10 levels; texel (50, 5)
      is star cell (50, 5); band texel (320, 500) is the palette colour of panorama pixel
      (320, 100) within 1/1024 and equals `band_texture()` (640 × 150) there; ground row 0
      (canvas row 550) is row 549 at `gains[0]`, which is 1 (`fs_canvas` multiplies ground row 0
      by it; `canvas.rs`'s `the_ground_gains_start_at_one` pins it), so rows 549 and 550 are
      equal: assert that too.
    - `the_art_canvas_is_two_times_and_filtered`: make a 1280×300 PNG in the test (the panorama
      decoded to 8-bit and doubled, with every second texel darkened so 2× detail exists), load it
      with `Enhanced::from_art(.., (640, 150), false)`, build `LandscapeGpu::with_band`. The
      canvas is 1280 × 1900 with 11 levels; the three texel checks of the present test hold at
      their present 2× coordinates; and a probe of `landscape_smooth(X, Y, lod, centre)` equals a
      probe of `picture_sample(landscape_canvas, landscape_canvas_sampler, uv, max(lod + 1, 0))`
      at the same band and sky positions for `lod` −2, 0 and 1.3, within 1/255.
    - `the_smooth_landscape_is_the_panorama_pixels`: a full-screen probe 1280×720 with
      `X = 300 + p.x / 4`, `Y = p.y / 4.8` (band rows 0 to 150), `lod = −2`: interior pixels
      (footprint `(¼, ¼/1.2)`) are the panorama's palette colour, within 2/255. A second probe
      with `Y = −150 + p.y / 4.8` (the sky): interior pixels are the colour of star cell
      `(⌊X⌋, ⌊Y⌋ + 400)` of `canvas::build`'s `sky`.
    - `the_ground_runs_on_from_the_band`, at `lod = −2` (4 output pixels a column), three parts:
      1. *No line.* For 64 positions `X` within 30 columns of `centre`, the probe at
         `Y = 150 − 0.01` and at `Y = 150 + 0.01` differ by at most 3/255. (Not `Y = 150.1` and
         not all columns: there `rho` is 0.9983 and a column 300 from the centre has already
         moved half a column, and off the centre column the ground's footprint is wider than
         the band's, spec §4.9, so edge pixels legitimately differ.)
      2. *Deep ground is the filtered picture alone.* At `Y = 150 + 300` the probe equals,
         within 1/255, `picture_sample(landscape_canvas, landscape_canvas_sampler, ·, l)` at the
         ground position and level the probe recomputes from `LANDSCAPE_GROUND_DEPTH` and
         `LANDSCAPE_GROUND_BLUR` (`rho`, `g`, `xs`, `l` as `landscape_smooth`'s).
      3. *The sheared footprint.* One probe row of 256 consecutive output pixels at
         `Y = 151.52` (`s = 1.52`: `g` = 1.50, the middle of a canvas row; `rho` = 0.975; the
         hand-over weight `l` = 0.036), `X = centre + 118 + p.x / 4`, so `X − centre` runs
         through 150. In `f64`, per pixel, recompute `xs`, the canvas row `⌊550 + g⌋` and
         `fwg.x = ¼ · rho · √(1 + shear²)` (about 0.55 column there: 2.3 output pixels of this
         row, where `fw.x · rho` would be 1). Expected texel colours are read back from the
         canvas's level 0 (`read_f16`), gains included. Then:
         - a pixel whose `fract(xs)` lies in `[fwg.x/2 + 0.02, 1 − fwg.x/2 − 0.02]` is
           interior and is its canvas texel's colour within 3/255 plus 0.05 of the largest
           difference to that texel's eight neighbours (the hand-over's share);
         - for a column edge of that row whose two texels `A`, `B` differ by `C` ≥ 16/255 in
           some channel (search the row; assert one exists), every output pixel within two
           pixels of the edge equals `mix(A, B, a)` within `C/16`, `a` the coverage of §2.1
           with `w = fwg.x`; and at least two consecutive pixels have `a` between 0.05 and
           0.95 and differ from both `A` and `B` by more than `C/32`: the edge is mixed over
           more than one pixel of the row, not hard. (With `fw * rho` at most one pixel is
           mixed and the coverage formula is missed by far more than `C/16`: this part fails
           before the shear is in.)
    - `the_stars_do_not_shimmer_under_a_pan` (the no-shimmer claim on the real path, spec §6.3):
      a probe with a pan uniform `o`, 256×64 output pixels, `lod = −2`, `X = X0 + o + p.x / 4`,
      `Y = Y0 + p.y / 4.8` in the sky. From `canvas::build`'s `sky`, the test picks `(X0, Y0)`
      so that the window holds at least three stars and its outermost two cells on every side
      are background (assert both). Render at `o = k/32` columns for `k` = 0..=8 (⅛ output pixel
      a step, one pixel in all), read as float (`read_f16`). The image's sum is constant within
      1 % over the nine frames, and between consecutive frames no pixel changes by more than
      `C/8 + C/64`, `C` the brightest star's contrast against the background.
    - `the_smooth_canvas_mirrors_past_the_ends` stays as it is (its `lod` 0 and 2.3 are now 1×
      levels).
  - `alku/src/pass.rs` line ~822: `land.misc == [320.0, 400.0, 0.0, 0.0]` (a unit a pixel is
    level 0 of the 1× canvas).
- [ ] **Step 8: implement** §4.9:
  - `canvas.rs`: `SCALE` → `ART_SCALE` (doc: the canvas's scale when the band is replacement art;
    1 otherwise); `ground_source_row_2x` → `ground_source_row_at(g, scale)`; the module doc says
    the canvas is 1× (640 × 950) unless the band is art.
  - `canvas.wgsl`: scale-generic as §4.9 (`let s = i32(textureDimensions(canvas_band, 0).x) /
    CANVAS_WIDTH;`, constants in 1× rows: 400, 150, 122; `landscape_ground_row(g, s)`). Header
    comment rewritten.
  - `gpu.rs`: `new` = the art lookup (`from_art`) or `Enhanced::new(gpu, (pw, ph), 1)` + `run`,
    then `with_band(gpu, panorama, canvas, band)` (`#[doc(hidden)] pub`). `with_band` keeps the
    `allowed_scales` assert for a band whose `scale()` is not 1, picks the band level to read
    (level 0 of a scale-1 band; else the level that is `ART_SCALE ×` the panorama, as today),
    takes `s` = that level's width / 640 (1 or 2), makes
    `Enhanced::target(gpu, (s·640, s·950))`, composes and builds the mips. The decode's `run` and
    the compose stay in one submitted encoder. Doc comments: "the 2× canvas" → "the canvas".
  - `lib.rs`: `canvas_lod(xform, width) = (2.0 / (xform[0].abs() * width.max(1) as f32)).log2()`
    with the new doc (1× levels, not clamped; `landscape_smooth` adds the canvas's own bias and
    clamps). The crate doc drops "enhancer at 2×".
  - `landscape.wgsl`: `landscape_canvas_bias`, `landscape_canvas_at(pos, fw, lod)` and
    `landscape_smooth` as §4.9; comments updated (the canvas is 1×; `lod` is `canvas_lod`'s).
    The ground does **not** pass `fw * rho`: its columns fan out from `centre`
    (`∂xs/∂Y = −(X − centre)·rho²/60`, 2.67 columns a band row at 160 columns from the centre),
    so its footprint is

    ```wgsl
    let shear = (X - centre) * rho / (1.2 * LANDSCAPE_GROUND_DEPTH);
    let fwg = vec2<f32>(fw.x * rho * length(vec2<f32>(1.0, shear)), fw.y * rho);
    c = landscape_canvas_at(vec2<f32>(xs, edge + g + LANDSCAPE_EXTEND), fwg, l);
    ```

    with a comment saying why (ruling SP14). `l` is unchanged and does not take the footprint
    in. `landscape_view` is unchanged.
  - `u2a/src/pass.rs`, `u2a.wgsl`, `alku/src/pass.rs`: comments that say "2× canvas" follow.
- [ ] **Step 9: run** `cargo test -p landscape -p alku -p u2a`. ALKU's and U2A's classic tests
  and the U2A port oracle pass unchanged; their smooth goldens fail until blessed. Render ALKU
  smooth at 1280×720 at ticks 3550.0 and 3550.5 (mid-pan) from a scratch test: stars are crisp
  4 × 4.8 px blocks, shifted by a fraction of a pixel between the two with soft leading and
  trailing edges, no star vanishing. Render one 1200×900 frame too (4:3 shows the ground) and
  look at the ground's first rows near the left and right edges: fanned column edges with an even
  ramp, no stair-steps, and no line where the band ends. **Do not bless or commit yet:** PAM draws the same canvas,
  so its goldens have moved too. The landscape and PAM are one code commit and one goldens
  commit, made after Step 12, so PAM's goldens move once.

### PAM (§4.10)

- [ ] **Step 10: test first** in `pam/tests/gpu.rs`, `smooth_at_a_whole_frame_is_the_frames_pixels`:
  as `smooth_at_a_whole_frame_is_the_frame` (t = 261, frame rows 26..=173) but at 1280×720 and
  under the interior rule (`sx = u`, `sy = 25 + v/1.2`, footprint `(¼, ¼/1.2)`) instead of the
  uniform-3×3 rule, within 2/255. The existing test stays.
- [ ] **Step 11: implement.** `pass.rs`: `ENHANCE_SCALE` 4 → 1 (`lod_for(xform, size.0, 1)`);
  docs. `pam.wgsl`: `pam_delta(slot, p, fw)` with `picture_pixels(.., landscape_linear_clamp, uv,
  fw, u.lod, vec2<f32>(f32(PAM_WIDTH), f32(PAM_HEIGHT)))` for the slot and the background;
  `pam_smooth` computes `px` and `fw` and divides by each layer's scale as §4.10. In this same
  commit, fix the comments that go stale now and not in Task 4: `U.lod`'s in `pam.wgsl` ("ruling
  A8: in the 4× pictures' levels" becomes the pictures' own levels), `pam_delta`'s doc ("enhanced
  frame", "through `picture_sample`"), and `pass.rs`'s docs on `lod` and `ENHANCE_SCALE` (the
  constant itself stays until Task 4).
- [ ] **Step 12: run** `cargo test -p pam`; `the_hold_is_u2as_last_frame`,
  `smooth_is_continuous_and_classic_steps`, `rendering_is_a_pure_function_of_time`,
  `slots_follow_the_frames` and `smooth_portrait_has_sky_not_bars` pass. **Look before
  blessing:** render smooth at 3840×2160 at a time midway between two key frames while the cloud
  is large (both layers' `scales` away from 1; print them), and at the next key frame. Inside
  the cloud, look for a grid ghost: slivers along the background's block edges, or two pixel
  grids at different scales cross-fading (spec §4.10; the old faint ghost is
  `docs/superpowers/rulings/2026-11-02-pam.md`'s "Minor"). If it shows, make `pam_delta` sample
  `s` and `b` with `picture_sample` in proportion as its layer's scale differs from 1 (a weight
  continuous in the scale, 0 at scale 1, so key frames stay the frames' pixels and
  `smooth_at_a_whole_frame_is_the_frames_pixels` still holds), look again, and record it for
  the rulings file; if it does not show, record that it was looked for. Either way note the
  mask edge's squared ramp (`s.a * (s.rgb - b.rgb)`) for the user's hand check. Bless
  (`SRR_BLESS=1 cargo test -p alku -p u2a -p pam`), check no classic file changed, gate, then two
  commits: `landscape, pam: a 1× canvas and frames of sharp pixels; the ground hands over to its
  blur` (code and tests of landscape, alku, u2a, pam), and `alku, u2a, pam: re-bless smooth
  goldens for sharp pixels` (the list, per part).

**Acceptance:**
- The new tests of the five crates pass; pre-existing tests pass without loosened tolerances
  (`smooth_face_is_the_picture` is tighter).
- The art canvas test holds the 2× path to its present behaviour.
- `git diff main --stat -- tests/golden` lists only `*-smooth-*` files.
- No caller of `Enhanced::new` passes a scale other than 1 any more
  (`grep -rn "Enhanced::new" effects tools` shows only `, 1)` or constants equal to 1, apart from
  `tools/picture-review`, which Task 4 changes).
- Workspace gate green after each pair of commits (LNS&ZOOM; MNTSCRL; landscape with PAM).

---

## Task 4: shrink the enhancer, delete the dead code, the tool, the notes

**Files:**
- Delete: `crates/srr-picture/src/enhance.wgsl`; Create: `crates/srr-picture/src/decode.wgsl`
- Modify: `crates/srr-picture/src/{lib.rs,enhanced.rs,enhancer.rs,art.rs}` (art.rs: doc only)
- Modify: `crates/srr-picture/tests/{enhancer.rs,enhanced.rs,decode.rs,common/mod.rs}`
- Modify: the eight consumers' `Enhanced::new` call sites and their `SCALE` constants:
  `effects/{logos,techno,panicend,credscrl,lnszoom,mntscrl,landscape,pam}/src/…`
- Modify: `tools/picture-review/src/{main.rs,sources.rs,image.rs}`
- Modify: `README.md` (the "Pictures" note), `assets/art/README.md` (one sentence)
- Modify: `docs/superpowers/specs/2026-11-09-picture-enhancer-design.md` and
  `docs/superpowers/rulings/2026-11-09-picture-enhancer.md` (a banner line each)
- Create: `docs/superpowers/rulings/2026-11-13-sharp-pixels.md`

- [ ] **Step 1: tests first.** In `crates/srr-picture/tests`:
  - change every `Enhanced::new(gpu, size, n)` to `Enhanced::new(gpu, size)` and `common::decode`
    likewise; this will not compile until Step 2, which is the failing state.
  - `tests/enhancer.rs`: delete `a_sharp_edge_is_an_edge`, `one_palette_step_is_not_an_edge`,
    `with_tuning_changes_the_edge_threshold`, `a_checker_of_near_colours_averages`,
    `a_contour_is_not_smeared`, `the_mask_takes_part_in_the_distance`,
    `a_ramp_is_monotone_with_no_flat_runs`, `a_sharp_stair_becomes_a_straight_edge`,
    `a_soft_stair_is_left_to_the_smooth_path`, `a_near_checker_flattens`,
    `a_mask_edge_is_crisp_and_premultiplied`, `a_one_texel_picture_scales_to_a_block`,
    `a_band_step_is_still_smoothed`, `texture_is_kept`, `three_colours_mix_half`,
    `a_wider_window_sees_more_colours` and their helpers (`halves`, `stair`, `texture_pattern`,
    `row`, `fractions`, `transition_width`, `crossing`). Move the survivors into `tests/decode.rs`,
    on the decode: `a_one_colour_picture_keeps_its_colour` (was "…has no edges and…", without the
    `E` assertions), `mips_box_down_to_one_texel`, `mips_fold_the_odd_edge_like_the_cpu_chain`,
    `the_green_mask_follows_the_flag` and `index_at_least_masks_the_high_indices` (α and rgb only;
    fold into Task 1's `the_masks_cut_or_cover` if they add nothing), `one_colour_is_the_identity`,
    `two_runs_in_one_encoder_keep_their_palettes`, `a_run_fits_the_budget` (same limits; its
    comment now says one decode and eight mips for 320×400). Delete `tests/enhancer.rs`.
  - `tests/common/mod.rs`: drop `Run.e`, `Run.s`, `enhance`, `enhance_tuned`; keep `decode`,
    `upload`, `grey6`, `grey_palette` and the PNG helpers.
  - `tests/enhanced.rs`: `new_has_the_scale_size_and_a_full_chain` becomes
    `new_is_the_pictures_size_with_a_full_chain` (320×400, scale 1, 9 levels, `lod_bias` 0);
    `target_has_no_scratch` becomes `target_is_a_plain_canvas` (no scratch assertions). The
    `from_art` and `picture_sample` tests are unchanged.
- [ ] **Step 2: shrink the crate** (§3.2, §3.3).
  - `decode.wgsl`: from `enhance.wgsl` keep `Params` (without `scale`; keep the std140 size by
    leaving the lane as padding, or shrink the buffer and the Rust write together), `p`, `pal`,
    `index_tex`, `down_src`, `vs_full`, `clamp_tap`, `index_at`, `mask_at`, a `linear_at` that
    reads the palette directly, `fs_decode`, `taps`, `fs_down`. No overrides, no group 1, no
    licence header (nothing of xBR is left). The header comment says what the file is.
  - `enhancer.rs`: fields `device`, `decode`, `down`, `group0`, `down_layout`; `new` only;
    `run` = write params and palette, bind, one pass, `mips`. `with_tuning`, the constants, the
    sampler, `group1`, `classify`, `upscale` go.
  - `enhanced.rs`: delete `Scratch`, `SCRATCH_USAGE`, the `scratch` field, `edge_texture`,
    `deband_texture`; `new(gpu, picture)` builds at scale 1; `build(gpu, picture, scale)`.
    Type and module docs say what an `Enhanced` now is (the picture in linear light at its own
    size with its mips, or replacement art at a multiple) and that the name is historical.
  - `lib.rs`: delete `tuning` and `Tuning`; the crate doc describes the decode, the art slot, the
    mips and the two samplers.
- [ ] **Step 3: the consumers.** Drop the scale argument and the now-meaningless constants:
  `logos` (`SCALE`), `techno` (`SCALE`), `panicend` (`SCALE`; its uniform tests pass `1`),
  `credscrl`, `lnszoom` (`FACE_SCALE`; `smooth_uniforms`' `face_scale` parameter stays, fed by
  `self.face.scale()`, tests pass `1`), `mntscrl`, `landscape`, `pam` (`ENHANCE_SCALE`). Every
  `lod` keeps using the texture's `scale()` so art still works. Stale words in comments
  ("enhanced 4×", "the enhancer's output") become "decoded" / "the picture's pixels".
- [ ] **Step 4: `tools/picture-review`** (§4.12).
  - `sources.rs`: `Source` gains `aspect: f32` (0.6 for the 320×400 pictures, 1.2 for the rest).
  - `main.rs`: remove `--tuning`, `Tuning`, the `edge` dump and `SCALE`; add `--mag M` (f32,
    default 9.0, at least 1). Per source: `src/` as now; `bicubic/` = the CPU Catmull-Rom resized
    to the output size (`image::catmull_rom` generalised from an integer scale to an output size,
    or kept at the integer `ceil(M)` and labelled so); `sharp/` = a render pass over the decoded
    `Enhanced` with a shader that is `srr_picture::with_wgsl` plus a fragment calling
    `picture_pixels(tex, samp, p.xy / target, vec2(1/M, 1/(M·aspect)), 0.0, size)`, into a
    `Target` of `round(w·M) × round(h·M·aspect)`, read back and written as PNG; `pairs/` and
    `crops/` put the two side by side (crop rectangles are now in output pixels; update `CROPS`
    proportionally or drop the built-in list and keep `--crop`). The usage string and the file's
    doc comment follow.
  - Run it once: `cargo run -p picture-review --release -- <scratch>`; open `sharp/beglogo.png`
    and `sharp/cred-01.png`.
- [ ] **Step 5: the notes.**
  - `README.md` "Pictures": in smooth, the hand-drawn pictures are shown as their original
    pixels, crisp blocks with edges anti-aliased over one screen pixel at any window size
    (`crates/srr-picture`, `picture_pixels`), blending into mip-mapped filtering when a picture is
    drawn smaller than its pixels; `--style classic` is untouched; the art folder sentence stays,
    saying art is drawn filtered; the `picture-review` line says what it now dumps.
  - `assets/art/README.md`: "falls back to the enhancer working on the original" → "is drawn
    from its original pixels".
  - A banner under the title of the 2026-11-09 spec and of its rulings file: "Superseded in part
    by `docs/superpowers/specs/2026-11-13-sharp-pixels-design.md` §8 (2026-11-13): the hybrid
    algorithm, its tuning and its tests are gone; the crate, the art slot and the adoptions
    stand."
  - `docs/superpowers/rulings/2026-11-13-sharp-pixels.md`, in the house format
    (`- Ruling: … — cost if wrong: …`): SP1–SP15 from the spec's §9 (SP12 in full: the hand-over
    is scalar on the denser axis, so the 320×400 pictures' columns soften with their rows in
    windows about 200 to 400 px tall; intended, not a bug); the review notes of spec §11 in
    brief; the open question on the commit trailer (`CLAUDE.md` says Opus 5.5, the commits say
    Fable 5.2: the user's to settle); the supersession list of §8;
    "Rulings made during execution" (every place a test's expected value or a step was changed,
    which of the landscape/PAM commit orders was used, any tolerance that had to move and by how
    much); the goldens re-blessed, by effect, with the files that did not change; the lavapipe
    result of Step 6; "Looks left to the user's judgement" (the hand check of §6.5 with its
    list: the jelly's quarter footprint, the lens's rim, PANICEND below 4K and its row floor,
    PAM's ghost and squared mask ramp, the scalar hand-over, the ground's fanned columns);
    "Not leftovers": the words xBR and Hyllian remain on purpose in the 2026-11-09 spec, plan
    and rulings under `docs/` (history, under their banners) and `xbrz-cli` in
    `assets/art/README.md`'s offline recipe (the art slot is unchanged); Step 7's grep covers
    neither.
- [ ] **Step 6: the whole gate, then lavapipe.** `cargo fmt`; `cargo test --workspace`; clippy
  debug and release; then
  `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json SRR_REQUIRE_GPU=1 cargo test --workspace`.
  Every golden must hold on lavapipe within 0.5 %. One that does not is reported with its share
  and adapter, not re-blessed there; if it is LNS&ZOOM's lens or JPLOGO's jelly, replace that
  effect's `picture_footprint` call by a finite difference of the same map in the shader
  (`lens_at(r + vec2(p, 0)) − lens_at(r)` and its y twin; `jelly_coord(p + vec2(1, 0)) −
  jelly_coord(p)` and its y twin) and re-bless that effect once more, recording it as a ruling
  (spec SP4's stated fallback).
- [ ] **Step 7: check the deletions.**
  `grep -rn -i "xbr\|hyllian" crates effects tools bins README.md` and
  `grep -rn "deband\|edge_texture\|with_tuning\|Tuning\b\|tuning::\|T_LO\|fs_classify\|fs_upscale" crates effects tools bins`
  return nothing. Two places are outside the grep on purpose and are named as such in the
  rulings file (Step 5, "Not leftovers"): `docs/`, where the 2026-11-09 spec, plan and rulings
  keep describing xBR under their banners, and `assets/art/README.md`, which keeps naming
  `xbrz-cli` in its offline recipe (the art slot is unchanged).
  `git diff main --stat -- tests/golden` lists no classic file.
- [ ] **Step 8: commit**, two commits:
  `srr-picture: the enhancer is a palette decode and mips; xBR, de-banding and tuning removed`
  (the crate, its tests, the consumers' call sites and `picture-review`, which must change with
  the API to keep the workspace building), then
  `sharp pixels: README, art README, rulings, supersession banners`.

**Acceptance:**
- `srr-picture`'s public API is §3.2's, exactly; `enhance.wgsl` and the MIT notice are gone.
- `cargo test --workspace` 0 failures 0 warnings on Dozen and with `SRR_REQUIRE_GPU=1` on
  lavapipe; clippy `-D warnings` debug and release; rustfmt-clean.
- No golden changed in this task (the decode at scale 1 is what Tasks 2 and 3 already drew
  through), unless Step 6's fallback was needed and recorded.
- `picture-review` builds and writes `src/`, `bicubic/`, `sharp/`, `pairs/`.
- The rulings file exists and lists every re-blessed golden, the looks left to the user and the
  open trailer question; nothing was pushed, merged or tagged; `CLAUDE.md` is unchanged.
