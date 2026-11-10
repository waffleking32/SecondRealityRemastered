# Picture Enhancer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every smooth-style picture (BEGLOGO, ENDLOGO, JPLOGO, the troll, the LENS face, HOI, the
21 CRED screens, HILLBACK, the PAM frames) goes through one shared GPU enhancer that traces real
edges and de-bands shading, or through a replacement PNG compiled into the executable; classic is
untouched.

**Architecture:** A new crate `crates/srr-picture` owns the algorithm: `Enhancer` (two render
passes plus a mip pass, in `enhance.wgsl`) turns an index texture, a palette and a mask rule into
an `Enhanced` (`Rgba16Float`, `scale`× the picture, full mip chain). Consumers sample it with
`picture_sample` from `picture.wgsl`, prepended to their shaders. `art::lookup` serves PNGs
embedded by `build.rs` from `assets/art/`. Seven effect crates swap their index-texture sampling
for the `Enhanced` in smooth only, and the six copies of `catmull_rom` go. `srr-gpu` gains the
f16 helpers and a float readback used by every GPU test here. A dev tool `tools/picture-review`
dumps before/after 4× pictures for the one tuning pass.

**Tech Stack:** unchanged (Rust 1.99, edition 2024, wgpu 30.0.1, png 0.18.1, bytemuck, anyhow).
No new dependencies.

**Spec:** `docs/superpowers/specs/2026-11-09-picture-enhancer-design.md`. Read it with this plan;
§3 holds the algorithm, §4 the API and each effect's adoption, §5 the art convention, §7 the
tests. The xBR level-2 reference (MIT, Hyllian) is at
`/home/ew/.cache/srr-scratch/lic/xbr-lv2-standalone.slang` (fetched 2026-11-09 from libretro's
`slang-shaders`, `edge-smoothing/xbr/shaders/xbr-lv2-standalone.slang`).

**Spec amendments.** Surveying the seven crates (2026-11-09) found facts the spec did not have.
Task 1 writes these into the spec as §9 "Amendments" (A1–A9); every later task follows them.

- **A1 — fractional palettes.** MNTSCRL's smooth palette is 6-bit *f32* with fractional entries
  (`smooth::palette` gives 0.5, 11.5). The enhancer's palette type is `Palette`, 256 × `[f32; 4]`
  in 6-bit units; `[[u8; 3]; 256]` palettes convert losslessly.
- **A2 — cut-out or coverage.** `Input` gets `cutout: bool`. `true` (CRED): the colour is
  premultiplied by the mask, as the spec says. `false` (MNTSCRL leaves, PAM frames): the colour
  is kept everywhere and α is a coverage channel; MNTSCRL's composite draws sky colour under the
  letters and uses α only to hide them, so premultiplying would blacken the sky. The mask takes
  part in the distance either way.
- **A3 — PAM.** Its palette is static and smooth blends *two* frames per tick (k and k+1, each
  scaled about the centre, `warp::SCALES`); its background B is a per-pixel page
  (`grade::background`), not an index. So: frames upload as `Rg8Uint` with g = (F_k ≠ B), rule
  `Green`, `cutout: false`; two `Enhanced` slots hold frames k and k+1 and re-run only when a
  slot's frame changes (every 4 ticks); B is enhanced once with `MaskRule::None`; the composite
  is `base + Σ_j w_j · s_j.a · (s_j.rgb − b.rgb)` with `s_j`, `b` sampled at layer j's scale.
  Where α is 0 or 1 this is today's delta. PE3 stands; `delta.rs` goes.
- **A4 — landscape canvas on the GPU.** The 2× canvas (1280×1900) is composed by one pass: sky
  rows from the 1× star indices (each 2×2), the enhanced band, and ground rows mirrored from the
  enhanced band at the 1× per-row gains; the enhancer's mip pass builds its chain. `canvas.rs`
  keeps the star hash, the histogram, `ground_source_row` and the gains on the CPU.
- **A5 — MNTSCRL classic keeps `fs_picture`/`fs_down`.** Classic's outside (ruling MS-M3) reads
  that chain, so it stays; only the smooth composite's `picture` binding becomes the `Enhanced`.
- **A6 — JPLOGO.** The enhanced texture is the whole 320×400 picture under the strip's palette
  (`picture::jplogo()`, new); the shader maps strip column `c < 184` to picture x `70 + c` and
  draws the border (`c ≥ 184`) itself, from a uniform colour. Classic keeps the 185-wide strip.
- **A7 — a review tool exists.** `tools/picture-review` (a workspace member, not shipped) writes
  the nine pictures before/after at 4× and their 1× sources, for the §3.5 tuning pass and the
  §5.4 xBRZ recipe. §5.4's "the repo gains no dump tool" is replaced by a pointer to it.
- **A8 — LOD.** Consumers compute the LOD in enhanced-texture levels: `log2(scale × source texels
  per output pixel).max(0)`. The spec's `picture_lod(duv_dx, duv_dy, size)` is kept for shaders
  that have derivatives; the seven adoptions all compute it on the CPU as they do today.
- **A9 — API additions.** `Enhanced::from_art` takes `alpha: bool` (true only for `cred-*`);
  `Enhanced::target` makes a canvas the consumer composes itself (the landscape); `level_view`,
  `edge_texture`, `deband_texture` and `lod_bias` exist for consumers, tests and the review tool;
  `Enhancer::mips` is public. Every `new` that can run the enhancer runs it once at
  construction with the plain palette, so a consumer never samples an empty texture.

## Global Constraints

- **Repo:** `/home/ew/workplace/reality/SecondRealityRemastered`, work on branch
  `picture-enhancer` (off `main`; `menu-fit` is a separate unmerged branch). Push, merge and tag
  only with the user's explicit go-ahead.
- **Versions:** pin every direct dependency with `=x.y.z` in `[workspace.dependencies]`; commit
  `Cargo.lock`. This plan adds no new dependency.
- **Never spin-wait.** Block on vsync, channels, condvars or `device.poll(Wait)`.
- **Building:** one build at a time (`target/` is shared). No git worktrees.
- **Gate before each code commit:** `cargo test --workspace` (0 failures, 0 warnings);
  `cargo clippy --workspace --all-targets -- -D warnings`, and again with `--release`;
  `cargo fmt`.
- **Commit trailer:** the session's attribution lines, currently
  `Co-Authored-By: Claude Fable 5.1 <noreply@anthropic.com>` and
  `Claude-Session: https://claude.ai/code/session_015XMfwA3GnCpjTTBnuWNyhd` (CLAUDE.md still
  names Opus 5.5; tell the user rather than edit it).
- **GPU tests:** `srr_gpu::require_adapter()`; with none, print `skipped: no adapter` and return
  unless `SRR_REQUIRE_GPU=1`. Locally Mesa Dozen on the RTX 3090; CI lavapipe 26.2.6.
- **Goldens:** PNGs under `tests/golden/`; `SRR_BLESS=1` rewrites; pass when ≤ 0.5 % of pixels
  differ by more than 3/255. Smooth goldens of the eight affected effects are re-blessed once,
  one commit per effect, **after Task 6's tuning pass**; classic goldens never change.
- **Classic byte-identity tests** (listed per task) pass unchanged. `git diff` on classic-only
  code is empty apart from shared-function renames.
- **Scratch:** big dumps go to `/home/ew/.cache/srr-scratch/picture-enhancer/`, never `/tmp`.
- **Licences:** our WGSL credits Hyllian's xBR-lv2 (MIT) in `enhance.wgsl`'s header; nothing from
  `xbrz-rs`/`xbrz-cli` (GPL-3) is linked or copied.

## Review Focus

1. **A 1×N or N×1 picture, and a 1-pixel picture.** The 5×5 bilateral window and the 5×5 xBR
   neighbourhood clamp every tap to the picture; a 1×1 input at 4× must give a 4×4 block of its
   colour, not a crash in the mip loop (one level). Task 4: `a_one_texel_picture_scales_to_a_block`.
2. **Palette entries at 63 and 0 after a fade or flash.** TECHNO adds up to 45 to 6-bit values,
   LOGOS fades scale them; the `Palette` must clamp to [0, 63] before the sRGB decode, or
   `decode6` overshoots. Task 2: `a_palette_clamps_to_six_bits`.
3. **A replacement PNG with alpha for a `None` picture, and a 16-bit or palettised PNG.** §5.1
   says alpha is forced to 1 except for `cred-*`, and §5.3 says a wrong bit depth fails
   `cargo test`, not the screen. Task 5: `a_non_cred_pngs_alpha_is_ignored`,
   `a_sixteen_bit_png_is_rejected`.
4. **Two enhancer runs in one submit.** PAM may run both slots in one encoder; a shared uniform
   would make the second run clobber the first. Each `Enhanced` owns its params and palette
   buffers. Task 4: `two_runs_in_one_encoder_keep_their_palettes`.
5. **Re-running on an unchanged palette.** LOGOS, TECHNO, MNTSCRL and PAM skip the run when the
   tick's palette or frame equals the last run's; a stale skip after a *style* change (classic
   draw rewrote a shared buffer) would show the wrong picture. The per-effect `render` purity
   tests (`rendering_is_a_pure_function_of_time`) cover smooth; Tasks 7, 9, 12, 13 each add a
   smooth-after-classic draw to that test.

---

## File structure

| Path | Responsibility |
|---|---|
| `crates/srr-gpu/src/f16.rs` (new) | `f32_to_f16`, `f16_to_f32` (moved from `srr-text`) |
| `crates/srr-gpu/src/readback.rs` | `read_f16`: a 16-bit-float texture level back as `f32` |
| `crates/srr-text/src/lib.rs` | re-exports the f16 pair from `srr-gpu` |
| `crates/srr-picture/Cargo.toml`, `build.rs` | the crate; `build.rs` embeds `assets/art/*.png` |
| `crates/srr-picture/src/lib.rs` | public surface, `WGSL`, `with_wgsl`, `tuning` |
| `crates/srr-picture/src/palette.rs` | `Palette` |
| `crates/srr-picture/src/enhanced.rs` | `MaskRule`, `Input`, `Enhanced` (incl. `from_art`) |
| `crates/srr-picture/src/mips.rs` | CPU `mip_chain` (moved from `lnszoom`) |
| `crates/srr-picture/src/enhancer.rs` | `Enhancer`: pipelines, `run`, `mips` |
| `crates/srr-picture/src/enhance.wgsl` | `vs_full`, `fs_classify`, `fs_upscale`, `fs_down` |
| `crates/srr-picture/src/picture.wgsl` | `picture_sample`, `picture_lod` (prepended to consumers) |
| `crates/srr-picture/src/art.rs` | `lookup`, `names`, the generated table |
| `crates/srr-picture/tests/{palette,enhanced,enhancer,art}.rs` | §7.1, §7.2, §7.4 |
| `crates/srr-picture/tests/data/check-2x.png` | the §7.2 round-trip picture |
| `assets/art/README.md` | the §5 convention and recipe |
| `tools/picture-review/` | the A7 dump tool |
| `effects/{logos,credscrl,techno,lnszoom,landscape,mntscrl,pam}` | adoption (Tasks 7–13) |

---

### Task 1: `srr-gpu` f16 helpers and float readback; spec amendments

**Files:**
- Create: `crates/srr-gpu/src/f16.rs`
- Modify: `crates/srr-gpu/src/lib.rs`, `crates/srr-gpu/src/readback.rs`,
  `crates/srr-text/src/lib.rs:411-460`, `crates/srr-text/Cargo.toml`
- Modify: `docs/superpowers/specs/2026-11-09-picture-enhancer-design.md` (append §9)
- Test: `crates/srr-gpu/tests/headless.rs`

**Interfaces:**
- Produces: `srr_gpu::f16::{f32_to_f16(f32) -> u16, f16_to_f32(u16) -> f32}`;
  `srr_gpu::read_f16(gpu: &Gpu, texture: &wgpu::Texture, mip: u32) -> (u32, u32, Vec<f32>)`
  (level width, height, then `channels × w × h` values, row-major, channels from the format:
  `R16Float` 1, `Rg16Float` 2, `Rgba16Float` 4; the texture needs `COPY_SRC`).

- [ ] **Step 1: Move the f16 pair.** Cut `f32_to_f16` and `f16_to_f32` with their unit tests from
  `crates/srr-text/src/lib.rs` into `crates/srr-gpu/src/f16.rs` (`pub mod f16;` in `lib.rs`).
  In `srr-text` add `srr-gpu.workspace = true` and `pub use srr_gpu::f16::{f16_to_f32, f32_to_f16};`
  so `effects/alku/src/pass.rs:500` and `effects/landscape/src/gpu.rs:113` compile unchanged.

- [ ] **Step 2: Write the failing readback test** in `crates/srr-gpu/tests/headless.rs`:

```rust
#[test]
fn read_f16_returns_a_levels_values() {
    let Some(gpu) = require_adapter() else { return };
    // An Rgba16Float 5×3 texture with 2 mips, level 0 written with f32_to_f16 of (x, y, 0.25, 1).
    // read_f16(level 0) == (5, 3, the 60 values within 1/1024); read_f16(level 1).0 == (2, 1).
    // An R16Float 3×1 texture: 3 values back, 1 channel.
}
```

- [ ] **Step 3: Run it to see it fail** — `cargo test -p srr-gpu --test headless read_f16` fails
  with "cannot find function `read_f16`".

- [ ] **Step 4: Implement `read_f16`** in `readback.rs`: copy the level into a `MAP_READ` buffer
  with rows padded to `COPY_BYTES_PER_ROW_ALIGNMENT`, `map_async` + `device.poll(Wait)` as
  `Readback::next_ready` does (`readback.rs:169`), strip the padding, convert with `f16_to_f32`.
  Export from `lib.rs`.

- [ ] **Step 5: Run the test to see it pass**, then `cargo test --workspace` (the srr-text
  re-export keeps every caller green).

- [ ] **Step 6: Append §9 "Amendments" to the spec**: A1–A9 verbatim from this plan's header,
  each with one line on why. Change §4.1's `palette: &[[u8; 3]; 256]` to `palette: &Palette`
  and add `cutout` to `Input`; change §4.7 and §4.5 to point at A3 and A4.

- [ ] **Step 7: Gate and commit**: `srr-gpu: f16 helpers and read_f16; spec amendments A1–A9`.

---

### Task 2: `srr-picture` — `Palette`, `MaskRule`, `Input`, `Enhanced`, CPU mips, `picture.wgsl`

**Files:**
- Create: `crates/srr-picture/Cargo.toml` (deps `anyhow`, `bytemuck`, `png`, `srr-gpu`, `wgpu`,
  all `.workspace = true`; dev-dep none yet), `src/lib.rs`, `src/palette.rs`, `src/enhanced.rs`,
  `src/mips.rs`, `src/picture.wgsl`
- Modify: `Cargo.toml` (`srr-picture = { path = "crates/srr-picture" }`)
- Test: `crates/srr-picture/tests/palette.rs`, `tests/enhanced.rs`

**Interfaces (produces):**

```rust
pub struct Palette(pub [[f32; 4]; 256]);          // 6-bit units 0..=63, w = 0
impl Palette {
    pub fn from_6bit(p: &[[u8; 3]; 256]) -> Palette;
    pub fn from_6bit_f32(p: &[[f32; 3]; 256]) -> Palette;   // clamps each to 0..=63
    pub fn from_entries(p: &[[u8; 3]]) -> Palette;          // ≤ 256 entries, rest black
    pub fn shifted(&self, offset: u8) -> Palette;            // out[i] = self[(i + offset) & 255] (CRED's +16)
}
pub enum MaskRule { None, Green, IndexAtLeast(u8), IndexIsNot(u8) }
pub struct Input<'a> { pub index: &'a wgpu::TextureView, pub size: (u32, u32), pub mask: MaskRule, pub cutout: bool }
pub struct Enhanced { /* texture, view, level views, picture, scale, mip_levels, scratch: Option<Scratch>, params, palette buffers */ }
impl Enhanced {
    pub fn new(gpu: &Gpu, picture: (u32, u32), scale: u32) -> Enhanced;     // allocates scratch S (Rgba16Float) and E (R16Float) at picture size
    pub fn target(gpu: &Gpu, size: (u32, u32)) -> Enhanced;                 // scale 1, no scratch: a canvas the consumer composes, mips by Enhancer::mips
    pub fn from_art(gpu: &Gpu, png: &[u8], picture: (u32, u32), alpha: bool) -> anyhow::Result<Enhanced>;
    pub fn view(&self) -> &wgpu::TextureView;            // all mips
    pub fn level_view(&self, level: u32) -> &wgpu::TextureView;
    pub fn texture(&self) -> &wgpu::Texture;
    pub fn picture(&self) -> (u32, u32);  pub fn size(&self) -> (u32, u32);  pub fn scale(&self) -> u32;
    pub fn mip_levels(&self) -> u32;      pub fn lod_bias(&self) -> f32;    // log2(scale)
    pub fn edge_texture(&self) -> Option<&wgpu::Texture>;    // E, for tests and the review tool
    pub fn deband_texture(&self) -> Option<&wgpu::Texture>;  // S
}
pub mod mips { pub fn mip_chain(rgba: &[[f32; 4]], w: u32, h: u32) -> Vec<Vec<[f32; 4]>>; pub fn level_count(w: u32, h: u32) -> u32; }
pub const WGSL: &str;                              // picture.wgsl
pub fn with_wgsl(shader: &str) -> String;          // WGSL + "\n" + shader
pub mod tuning { pub const T_LO: f32 = 0.06; pub const T_HI: f32 = 0.14; pub const SIGMA_C: f32 = 0.05; pub const SIGMA_S: f32 = 1.4; pub const LV2_COEFFICIENT: f32 = 2.0; }
```

`picture.wgsl`:
```wgsl
// The picture at normalised uv, mip `lod` (in this texture's levels): de-ringed Catmull-Rom as
// nine bilinear taps per level (the construction of landscape_catmull9), the two nearest levels
// blended; addressing is the sampler's (clamp, mirror or repeat).
fn picture_sample(t: texture_2d<f32>, s: sampler, uv: vec2<f32>, lod: f32) -> vec4<f32>
// log2 of the larger texel footprint of the two derivatives of uv × size, at least 0.
fn picture_lod(duv_dx: vec2<f32>, duv_dy: vec2<f32>, size: vec2<f32>) -> f32
```

The texture: `Rgba16Float`, `D2`, `mip_level_count = mips::level_count(size)`, usage
`RENDER_ATTACHMENT | TEXTURE_BINDING | COPY_DST | COPY_SRC`. `from_art`: decode with `png`
(`Transformations::EXPAND | ALPHA`), reject bit depth ≠ 8, reject a size that is not `k ×
picture` for one `k` in 2..=8 (both axes the same k), sRGB-decode with `srr_gpu::srgb::decode`,
α forced to 1 unless `alpha`, premultiply, `mip_chain`, upload every level as f16 (`f32_to_f16`).
`mips::mip_chain` is `effects/lnszoom/src/textures.rs:50-93` moved verbatim (with `taps`) and
its test; lnszoom switches to it in Task 10.

- [ ] **Step 1: Failing tests, `tests/palette.rs`:**

```rust
#[test] fn from_6bit_keeps_values() { /* Palette::from_6bit of [[i as u8 & 63; 3]; 256]: .0[i] == [v, v, v, 0.0] */ }
#[test] fn a_palette_clamps_to_six_bits() { /* from_6bit_f32 with 70.0 and −3.0 → 63.0 and 0.0; 11.5 stays 11.5 */ }
#[test] fn from_entries_pads_with_black() { /* 64 entries: .0[63] set, .0[64..] == [0,0,0,0] */ }
#[test] fn shifted_wraps() { /* shifted(16): out[0] == in[16], out[250] == in[10] */ }
#[test] fn the_mip_chain_boxes_down_to_one_texel() { /* 640×950 → 10 levels; level_count(1280,1900) == 11; level_count(1,1) == 1 */ }
```

- [ ] **Step 2: Failing GPU tests, `tests/enhanced.rs`:**

```rust
#[test] fn new_has_the_scale_size_and_a_full_chain() { /* Enhanced::new(gpu,(320,400),4): size (1280,1600), mip_levels 11, lod_bias 2.0, edge_texture Some */ }
#[test] fn target_has_no_scratch() { /* Enhanced::target(gpu,(1280,1900)): scale 1, mip_levels 11, edge_texture None */ }
#[test] fn picture_sample_at_texel_centres_is_the_texel() {
    // from_art of a 4×2 PNG at 2× (an 8×4 PNG encoded in the test with `png`, colours 0,85,170,255),
    // a probe pipeline built with srr_picture::with_wgsl + srr_gpu::srgb::with_wgsl, clamp sampler:
    // sampling uv = (x+0.5)/8,(y+0.5)/4 at lod 0 gives srgb::decode(v/255) within 1/512;
    // at lod 1 the 2×2 means; at uv (−0.3, 0.5) with a clamp sampler the edge texel.
}
```

- [ ] **Step 3: Run both files** — fail to compile (no crate).

- [ ] **Step 4: Implement** `palette.rs`, `enhanced.rs` (without `from_art`'s PNG checks beyond
  depth and size — the `alpha` rule included), `mips.rs`, `picture.wgsl`, `lib.rs`. Probe
  pipeline pattern for the test: `effects/landscape/tests/landscape_gpu.rs:84` builds a
  full-screen probe shader; copy that shape, with `srr_gpu::render_to_rgba` reading back.

- [ ] **Step 5: Run the tests to see them pass.** Gate. Commit:
  `srr-picture: Palette, Enhanced, CPU mips and picture_sample`.

---

### Task 3: `Enhancer` pass 1 (classify, de-band) and the mip pass

**Files:**
- Create: `crates/srr-picture/src/enhancer.rs`, `src/enhance.wgsl`
- Modify: `src/lib.rs` (export), `src/enhanced.rs` (the per-`Enhanced` `params` and `palette`
  uniform buffers, written by `run`)
- Test: `crates/srr-picture/tests/enhancer.rs` (+ `tests/common/mod.rs`)

**Interfaces:**
- Consumes: Task 2's types.
- Produces:

```rust
pub struct Enhancer { /* classify, upscale, down pipelines; layouts: group 0 (params, palette, index), group 1 (S, E, linear-clamp sampler), down (src level) */ }
impl Enhancer {
    pub fn new(gpu: &Gpu) -> Enhancer;
    /// Pass 1 into out's scratch, pass 2 into out's level 0, then `mips`. `out` must come from
    /// `Enhanced::new` with `input.size` as its picture. Writes out's params and palette buffers
    /// with `queue.write_buffer`, so one `run` per `Enhanced` per submit.
    pub fn run(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, input: &Input, palette: &Palette, out: &Enhanced);
    /// Levels 1.. of `out` from level 0 by a 2×2 box (odd sizes fold the edge in, as mips::mip_chain).
    pub fn mips(&self, enc: &mut wgpu::CommandEncoder, out: &Enhanced);
}
```

`enhance.wgsl` (pipeline-overridable constants `T_LO`, `T_HI`, `SIGMA_C`, `SIGMA_S`,
`LV2_COEFFICIENT` set from `tuning` through `PipelineCompilationOptions::constants`; the header
credits "edge rule after Hyllian's xBR-lv2, MIT, Copyright (C) 2011-2022 Hyllian"):

```wgsl
struct Params { size: vec2<u32>, scale: u32, mask_kind: u32, mask_arg: u32, cutout: u32, _pad: vec2<u32> }
@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<uniform> pal: array<vec4<f32>, 256>;   // 6-bit units
@group(0) @binding(2) var index_tex: texture_2d<u32>;
@group(1) @binding(0) var s_tex: texture_2d<f32>;                 // S (pass 2 only)
@group(1) @binding(1) var e_tex: texture_2d<f32>;                 // E
@group(1) @binding(2) var lin_clamp: sampler;
fn mask_at(t: vec2<i32>) -> f32            // taps clamp to the picture; rule by p.mask_kind (0 None, 1 Green: texel.g != 0, 2 IndexAtLeast, 3 IndexIsNot)
fn encoded_at(t: vec2<i32>) -> vec4<f32>   // (pal[index].rgb / 63, mask), encoded space
fn linear_at(t: vec2<i32>) -> vec4<f32>    // (srgb_decode(rgb) × (cutout ? mask : 1), mask)
fn dist(a: vec4<f32>, b: vec4<f32>) -> f32 // 0.299|Δr| + 0.587|Δg| + 0.114|Δb| + |Δα|
@fragment fn fs_classify(@builtin(position) f: vec4<f32>) -> Out { S at @location(0), E at @location(1) }   // §3.2
@fragment fn fs_down(...)                  // as effects/mntscrl/src/mntscrl.wgsl:134-146
```

Pass 1 writes S and E as two colour attachments of one render pass over a full-screen triangle
(`vs_full` as every effect has it). The module is built from
`srr_gpu::srgb::with_wgsl(include_str!("enhance.wgsl"))` (it needs `srgb_decode`). Bind groups are created per `run` (three plus one per mip
level); the sampler lives on the `Enhancer`.

- [ ] **Step 1: Test support, `tests/common/mod.rs`:**

```rust
pub struct Run { pub out: Vec<[f32; 4]>, pub size: (u32, u32), pub e: Vec<f32>, pub s: Vec<[f32; 4]> }
/// Uploads `indices` (w×h, R8Uint or Rg8Uint when `green` is Some(w×h flags)), runs the enhancer at `scale`, reads back level 0, E and S.
pub fn enhance(gpu: &Gpu, w: u32, h: u32, indices: &[u8], green: Option<&[u8]>, palette: &Palette, mask: MaskRule, cutout: bool, scale: u32) -> Run;
pub fn grey6(v: f32) -> [f32; 3];  // (v, v, v)
```

- [ ] **Step 2: Failing pass-1 tests, `tests/enhancer.rs`** (each reads `Run::e` / `Run::s`;
  distances in encoded units, one 6-bit step = 1/63):

```rust
#[test] fn a_one_colour_picture_has_no_edges_and_keeps_its_colour() { /* 8×8 all index 3, pal[3] = grey 40: e all 0, s all srgb::decode(40/63) ± 1/1024, α 1 */ }
#[test] fn a_sharp_edge_is_an_edge() { /* left half grey 10, right grey 50 (d ≈ 0.63): e == 1 on the two columns either side of the boundary, 0 two columns away */ }
#[test] fn one_palette_step_is_not_an_edge() { /* grey 30 | grey 32 (d ≈ 0.03): e == 0 everywhere */ }
#[test] fn a_checker_of_near_colours_averages() { /* 2×2 checker of grey 30/32 over 8×8: s within 2 % of the mean of the two linear values on interior texels */ }
#[test] fn a_contour_is_not_smeared() { /* grey 10 | grey 50: s on each side within 1/1024 of its own colour one texel from the boundary */ }
#[test] fn the_mask_takes_part_in_the_distance() { /* uniform grey 30, IndexIsNot(7) with the right half index 7 (same colour via pal[7] = pal[3]): e == 1 at the boundary, cutout false keeps rgb everywhere, cutout true zeroes rgb where α 0 */ }
```

- [ ] **Step 3: Run them** — fail: no `Enhancer`.

- [ ] **Step 4: Implement `Enhancer::new`, pass 1, `mips`, and a `run` whose pass 2 is a
  placeholder** that copies `S` to level 0 by nearest (so `mips` can be exercised); Task 4
  replaces it. Rounding: `E` is `R16Float`; S premultiplied iff `cutout`.

- [ ] **Step 5: Run the tests to see them pass**; also `mips`: add
  `#[test] fn mips_box_down_to_one_texel()` (an 8×8 at 4× → 32×32, 6 levels, level 5 is the
  mean of level 0 within 1/256 via `read_f16`). Gate. Commit:
  `srr-picture: Enhancer pass 1 (classify, de-band) and the mip pass`.

---

### Task 4: `Enhancer` pass 2 (xBR edge, Catmull-Rom smooth, blend) and the performance gate

**Files:**
- Modify: `crates/srr-picture/src/enhance.wgsl` (`fs_upscale`), `src/enhancer.rs`
- Test: `crates/srr-picture/tests/enhancer.rs`

**Interfaces:** unchanged from Task 3; `run` is now complete.

`fs_upscale`, per output pixel `o` (level 0 of `out`): source texel `c = o / scale`, quadrant
`q = fract((o + 0.5) / scale) − 0.5` (sign of x and y picks the corner).
- **smooth**: de-ringed 16-tap Catmull-Rom of `s_tex` (`textureLoad`, taps clamped) at
  `(o + 0.5) / scale`, clamped per channel to the min/max of the 2×2 nearest taps
  (`effects/logos/src/logos.wgsl:129-151`'s construction, on vec4).
- **edge**: the xBR-lv2 rule on `linear_at` of the 5×5 around `c`, mirrored so the quadrant is
  the reference's bottom-right: transcribe `xbr-lv2-standalone.slang:124-302` for one quadrant
  (weighted distances `wd1`, `wd2`; `edr`; `edr_l`/`edr_u` with `lv2_cf = LV2_COEFFICIENT`; the
  three lines `Ao/Bo/Co`, `Ax/Bx/Cx`, `Ay/By/Cy` evaluated at `fp = (q + 0.5)`; nearer-colour
  pick `px`; the fill mixed by the line coverage so the boundary is anti-aliased over one output
  pixel), with `dist` from Task 3 in place of the reference's YUV distance and `XBR_EQ_THRESHOLD`
  replaced by `T_LO`. No edge → `linear_at(c)`.
- **out** = `mix(smooth, edge, textureSampleLevel(e_tex, lin_clamp, (c + 0.5 + q) / size, 0))`.

- [ ] **Step 1: Failing tests (§7.1), appended to `tests/enhancer.rs`**, all at scale 4 unless said:

```rust
#[test] fn a_ramp_is_monotone_with_no_flat_runs() { /* 12×4, columns 0-1 grey 20, 2-3 grey 22, … 10-11 grey 30 (6 steps, d ≈ 0.03): in output row 8, values are non-decreasing and no run of equal values (±1/2048) is longer than 4 */ }
#[test] fn a_sharp_stair_becomes_a_straight_edge() { /* 8×8, index 1 (grey 10) where y > x else index 2 (grey 50): e == 1 on the diagonal; in output row 14 (source row 3), the 10 %→90 % transition between the two linear values spans ≤ 2 output pixels and its midpoint is within 1 output pixel of x = 14.5 (the line y = x); the same in output row 22 */ }
#[test] fn a_soft_stair_is_left_to_the_smooth_path() { /* same stair with grey 30 / grey 32: e == 0 everywhere and the transition in output row 14 spans ≥ 3 output pixels (the de-banded ramp, not a fill) */ }
#[test] fn a_near_checker_flattens() { /* 2×2 checker grey 30/32 over 8×8: every interior output pixel within 2 % of the mean */ }
#[test] fn a_mask_edge_is_crisp_and_premultiplied() { /* IndexIsNot(7), right half index 7, cutout true: along output row 16, α crosses 0.5 between x = 15 and x = 17 (one output pixel of the line at 16); every output pixel has rgb ≤ α + 1/1024 */ }
#[test] fn one_colour_is_the_identity() { /* 8×8 index 3 grey 40, mask None: every output pixel == (decode(40/63), …, 1) within 1/1024 */ }
#[test] fn a_one_texel_picture_scales_to_a_block() { /* 1×1 grey 40: out is 4×4 of that colour, mip_levels 3 */ }
#[test] fn two_runs_in_one_encoder_keep_their_palettes() { /* two Enhanced from one 4×4 all-index-0 picture, one encoder: run A with pal[0] = grey 10, run B with grey 50, submit once; A reads back grey 10, B grey 50 */ }
#[test] fn a_run_fits_the_budget() {
    // 320×400 random indices, 256 random palette, scale 4: warm up once, then best of 5 timings of
    // encoder → run → submit → device.poll(Wait). Limit 2 ms, or 50 ms when adapter_info.name
    // contains "llvmpipe"; print the time. Skip unless an adapter.
}
```

- [ ] **Step 2: Run** — the stair, ramp, mask and perf tests fail (placeholder pass 2).

- [ ] **Step 3: Implement `fs_upscale`** as above; wire pass 2 to level 0 of `out` with group 1
  bound to `out`'s scratch.

- [ ] **Step 4: Run all of `tests/enhancer.rs`**, then on lavapipe too
  (`VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo test -p srr-picture`) for the
  50 ms gate. Gate. Commit: `srr-picture: pass 2, the xBR-lv2 edge rule and the blend`.

---

### Task 5: embedded art — `build.rs`, `art::lookup`, validation, README

**Files:**
- Create: `crates/srr-picture/build.rs`, `src/art.rs`, `assets/art/README.md`,
  `crates/srr-picture/tests/data/check-2x.png` (an 8×4 RGBA PNG made by the test file's helper
  once and committed), `crates/srr-picture/tests/art.rs`
- Modify: `src/lib.rs` (`pub mod art;`), `src/enhanced.rs` (`from_art` rejections)

**Interfaces (produces):**
```rust
pub mod art {
    pub const NAMES: [&str; 27];                       // beglogo, endlogo, jplogo, troll, lens, hoi, cred-00 … cred-20
    pub fn lookup(name: &str) -> Option<&'static [u8]>;
    pub fn names() -> &'static [&'static str];        // names present in assets/art/
    pub fn expected_size(name: &str) -> Option<(u32, u32)>;   // the picture: 320×400 logos/troll, 320×200 lens, 640×150 hoi, 160×100 cred-*
}
```

`build.rs`: `cargo:rerun-if-changed=../../assets/art`; lists `*.png` there (sorted), writes
`$OUT_DIR/art_table.rs` with `pub static TABLE: &[(&str, &[u8])] = &[("troll", include_bytes!("<abs path>")), …];`
(absolute paths from `CARGO_MANIFEST_DIR`). `art.rs` `include!`s it.

- [ ] **Step 1: Failing tests, `tests/art.rs`:**

```rust
#[test] fn the_folder_is_valid() { /* for each file in ../../assets/art: stem ∈ NAMES; decode header: bit depth 8, size == k × expected_size for one k in 2..=8; passes on an empty folder */ }
#[test] fn lookup_matches_the_folder() { /* names() == sorted stems of the folder's PNGs; lookup of a missing name is None */ }
#[test] fn a_two_x_png_round_trips() { /* GPU: from_art(check-2x.png, (4,2), alpha true): level 0 == decode(v/255) × α within 1/1024 for every texel, mip_levels == 4 (8×4 → 4×2 → 2×1 → 1×1) */ }
#[test] fn a_non_cred_pngs_alpha_is_ignored() { /* from_art(check-2x.png, (4,2), alpha false): α == 1 everywhere, rgb un-premultiplied */ }
#[test] fn a_sixteen_bit_png_is_rejected() { /* a 16-bit 8×4 PNG encoded in the test: from_art Err mentions "8-bit" */ }
#[test] fn a_wrong_multiple_is_rejected() { /* 8×4 PNG for picture (3,2): Err mentions "multiple" */ }
```

- [ ] **Step 2: Run** — fail (no `art`, no rejections).
- [ ] **Step 3: Implement** `build.rs`, `art.rs`, the two `from_art` checks, and write
  `assets/art/README.md`: the §5.1 convention table (name, picture size), "a file is the whole
  picture", 2–8× whole multiples, 8-bit RGB/RGBA sRGB, alpha only for `cred-*`, the recipe
  `cargo run -p picture-review --release -- DIR` (Task 6) to get `DIR/src/<name>.png` at 1×, then
  `xbrz-cli -f 6 -o assets/art/<name>.png DIR/src/<name>.png` (GPL tool, output only), and that
  `cargo test -p srr-picture` validates the folder.
- [ ] **Step 4: Run the tests to see them pass.** Gate (the empty folder with only README.md must
  build). Commit: `srr-picture: embedded replacement art, folder validation, README`.

---

### Task 6: `tools/picture-review` and the tuning pass

**Files:**
- Create: `tools/picture-review/Cargo.toml` (deps `anyhow`, `png`, `srr-gpu`, `srr-picture`,
  `wgpu`, `logos`, `techno`, `lnszoom`, `landscape`, `credscrl`, `mntscrl`, `pam`, `sr-assets`),
  `tools/picture-review/src/main.rs`
- Modify: `Cargo.toml` members (`"tools/*"`), `crates/srr-picture/src/lib.rs` (`tuning` values
  if the pass changes them), spec §3.5 (the chosen values)

**Interfaces:**
- Consumes: the effects' public decoders — `logos::picture::{beglogo, endlogo, jplogo}` (A6's
  `jplogo()` is added here: `picture.rs`, the whole 320×400 picture with `jplogo_strip()`'s
  palette, background 0), `techno::troll::decode`, `lnszoom::data::data()` (`picture`,
  `palette`; margins replicated to the painted bounds as `textures::picture_linear` does, in
  index space), `landscape::Panorama::decode`, `credscrl::cred::Credits::new` (each `Screen`'s
  `picture`, `palette.shifted(16)`, mask `Green` from `backdrop::background`), `mntscrl::data`
  (`bg`, `pal`), `pam::anim::drawn` frame 20 with `pam::anim::palette`.
- Produces: `cargo run -p picture-review --release -- OUT_DIR` writes, for each picture `name`:
  `OUT_DIR/src/<name>.png` (1×, RGB), `OUT_DIR/before/<name>.png` (CPU de-ringed Catmull-Rom 4×
  of the palette colours in linear light, encoded), `OUT_DIR/after/<name>.png` (the enhancer's
  level 0 tonemapped), `OUT_DIR/edge/<name>.png` (E as grey). Names: the 27 of `art::NAMES`
  plus `hillback` and `pam-20`.

- [ ] **Step 1: Write the tool** (no tests beyond `cargo clippy`; it is a dev tool). Its exit
  code is non-zero without an adapter.
- [ ] **Step 2: Run it** to `/home/ew/.cache/srr-scratch/picture-enhancer/review-1/`. Make
  1:1 crops (600×600) of: BEGLOGO's lettering and a shaded area, the troll's face, the LENS face's
  cheek, HOI's trees, CRED-01 (the dithered one), the cube (JPLOGO), HILLBACK's leaves, PAM-20.
  Controller reviews before/after pairs for: contour rings on shading (T_LO too low), blurred
  lettering (T_HI too high), surviving terraces (SIGMA_C too small), smeared contours (SIGMA_C
  too large), checker residue.
- [ ] **Step 3: Send the user the pairs** (SendUserFile, one montage per picture, before left,
  after right) with the chosen constants; proceed on the controller's judgment (the user is on
  the Windows build later, §7.5). Any change to `tuning` re-runs Task 4's tests.
- [ ] **Step 4: Freeze** the constants: write the final values into spec §3.5 and commit
  `picture-review tool; tuning pass: T_LO=…, T_HI=…, SIGMA_C=…, SIGMA_S=…` (values in the
  message). From here on the goldens may be re-blessed.

---

## Adoption tasks

Each adoption task has the same shape: add `srr-picture.workspace = true`; build the `Enhanced`
(`art::lookup(name)` → `from_art`, else `Enhanced::new` + `run`) in the pass's `new`; bind it
(a new float-filterable texture binding and a sampler) next to the classic bindings, which stay;
in WGSL prepend `srr_picture::with_wgsl` inside `srgb::with_wgsl`, replace the smooth sampling
function with `picture_sample` and delete the local `catmull_rom`/`filtered`; compute the LOD on
the CPU (A8) into a free uniform slot; keep the classic entry points and bindings byte for byte;
re-run on palette change where there is one; re-bless the smooth goldens in a commit of their
own; keep the classic goldens and identity tests. A pass that runs the enhancer in `draw` runs
it in the same encoder before its own render pass.

Construction has no encoder: `new` creates one (`"<effect> enhance"`), runs, and submits it.

### Task 7: LOGOS (BEGLOGO, ENDLOGO, JPLOGO)

**Files:**
- Modify: `effects/logos/Cargo.toml`, `src/picture.rs` (`jplogo()` from Task 6),
  `src/fade.rs` (`smooth_palette`), `src/pass.rs:156-467`, `src/logos.wgsl`,
  `tests/logos_golden.rs`, `tests/effect.rs`
- Goldens: `beglogo-{20,100,171}`, `jplogo-{40,100,235,300,635}`, `endlogo-{96,300,576}`,
  `-smooth-{320x180,180x320}` (22 files)

**Interfaces:**
- Consumes: `Palette::from_6bit_f32`, `Enhancer`, `Enhanced::{new, from_art, view, lod_bias}`,
  `picture_sample`, `fade::apply(kind, c, v)` (make it `pub`, drop `#[cfg(test)]`).
- Produces: `fade::smooth_palette(part: Part, pic: &Picture, f: FadeC) -> [[f32; 3]; 256]`
  (`apply` on every entry, `f64 → f32`); `LogoPass` fields `enhancer: Enhancer`,
  `picture: Enhanced`, `index_view: wgpu::TextureView`, `last_fade: Option<(u32, f32)>`,
  `is_art: bool`.

Decisions:
- Smooth picture for BEGLOGO/ENDLOGO: the 320×400 picture, mask `None`, `cutout` irrelevant
  (`false`), name `beglogo`/`endlogo`. JPLOGO: `picture::jplogo()` (A6), name `jplogo`. The
  classic strip texture (185×400) and `pal` storage stay for classic.
- Bindings 6 (`picture_tex: texture_2d<f32>`) and 7 (`picture_sampler`, linear clamp, mip
  linear) added to the layout at `pass.rs:285-324`.
- Fade: in `draw`, smooth and not `is_art`: `key = (fade_code(kind), c as f32)`; if
  `key != last_fade` → `enhancer.run(.., &Palette::from_6bit_f32(&smooth_palette(..)), &picture)`,
  `last_fade = Some(key)`. `is_art`: fade is a multiply in the shader (ruling PE1): `u.fade.y`
  carries `apply(kind, c, 63) / 63` → the shader multiplies the sampled linear colour by
  `srgb_decode(that)`. The `fade6` function and the `colour()` fade leave the shader; classic's
  `colour(index)` = `srgb_decode(vec3(pal[index].rgb) / 63)` (classic's fade is already in the
  DAC it writes, so this is byte-identical).
- `u.fade` becomes `[bg_r, bg_g, bg_b, lod]`: the faded background colour in linear light
  (BL3's outside), and `lod = (4 × u.view.y / ROW_UNITS).log2().max(0)` (picture rows per pixel
  × scale). The art multiply factor goes in a free component of `u.size` (check `uniforms()`;
  if none is free, a slot `ART = 6`).
- `picture_mode` smooth: `s` in picture texels; outside `[0,320)×[0,400)` → `u.fade.rgb`; inside
  → `picture_sample(picture_tex, picture_sampler, s / vec2(320, 400), u.fade.w).rgb`.
- `jelly_sample` smooth: `col` in 0..185; `col >= 184` → the border colour, a new uniform slot
  `BORDER = 5` (`Uniforms` becomes `[[f32; 4]; 6]`, WGSL `U` gains `border: vec4<f32>`): the
  linear colour of palette entry `STRIP_BORDER` (65); else `picture_sample(.., vec2(70 + col, v) / vec2(320, 400), lod)`.
  `strip_index`/`tap`/`filtered`/`catmull_rom` deleted (classic's `zoom_byte` keeps
  `strip_index`).

- [ ] **Step 1: Failing tests.** In `tests/logos_golden.rs` add:

```rust
#[test] fn smooth_reruns_the_enhancer_only_when_the_fade_changes() { /* LogoPass::new runs once (Held). BEGLOGO smooth draws at t = 300, 300 (Held → no run), then 100 (In, c = 58 → run): pass.runs() == 2 */ }
#[test] fn the_smooth_fade_is_the_classic_dac_on_whole_ticks() { /* fade::smooth_palette(Beg, pic, smooth_c(Beg, 100.0)) rounds to fade::classic(Beg, pic, 100) entrywise within 0.5 */ }
```
  In `tests/effect.rs::rendering_is_a_pure_function_of_time` add a classic draw between two
  smooth draws of the same tick (Review Focus 5).
  `outside_the_picture_is_its_background` and `whites_and_blacks` stay as they are and must
  still pass.

- [ ] **Step 2: Run** — fail (no `runs()`, no `smooth_palette`).
- [ ] **Step 3: Implement** per the decisions. Delete `fade6`.
- [ ] **Step 4: Run `cargo test -p logos`**: the smooth goldens fail by design; everything else
  passes (classic: `classic_cells_are_the_cpu_model`, `*-classic-*`, `fade.rs` and `jelly.rs`
  hashes). `golden::check` writes each failing frame to `std::env::temp_dir()` as
  `srr-<name>.actual.png`; copy the 22 to `/home/ew/.cache/srr-scratch/picture-enhancer/logos/`
  and look at BEGLOGO-171 and JPLOGO-235 at 320×180 for the outside colour and the border.
- [ ] **Step 5: Gate and commit the code**: `logos: smooth pictures through srr-picture`.
- [ ] **Step 6: Re-bless** `SRR_BLESS=1 cargo test -p logos --test logos_golden
  logos_frames_match_their_goldens`, confirm `cargo test -p logos` is green, commit the 22 PNGs:
  `logos: re-bless smooth goldens for the picture enhancer`.

### Task 8: CRED

**Files:**
- Modify: `effects/credscrl/Cargo.toml`, `src/pass.rs:295-361, 639-770, 799-845`,
  `src/credscrl.wgsl:61-71, 148-223, 225-278`, `tests/credscrl_golden.rs`, `tests/effect.rs`
- Goldens: `cred-{50,200,330,3417}-smooth-{320x180,180x320}` (8 files)

**Interfaces:**
- Consumes: `Palette::from_6bit(..).shifted(16)`, `MaskRule::Green`, `cutout: true`, the
  pictures array (`array_texture`, `pass.rs:237`) — change it to return `(wgpu::Texture,
  wgpu::TextureView)` so per-layer views can be made:
  `texture.create_view(&TextureViewDescriptor { dimension: Some(D2), base_array_layer: s, array_layer_count: Some(1), .. })`.
- Produces: `CredPass { core, ranges, gains, pictures: Vec<Enhanced>, screen_binds: Vec<wgpu::BindGroup> }`.

Decisions:
- 21 `Enhanced` (160×100 at 4×), run once each in `CredPass::new` (one encoder), names
  `cred-00..20` with `from_art(.., alpha: true)`.
- Group 0 gains binding 9 (`picture_tex: texture_2d<f32>`) and 10 (`picture_sampler`, linear
  clamp). `Core::new` takes the 21 views and builds `composite_binds: Vec<BindGroup>` (one per
  screen, everything else shared); `Core::draw` binds `composite_binds[screen]` (ENDSCRL's
  `Core` has one picture: pass a one-element vec; its binding gets a 1×1 stand-in as LOGOS does
  for the backdrop).
- `picture_filtered(s, screen)` → `picture_sample(picture_tex, picture_sampler, s / vec2(160, 100), u.glyph.z)`;
  `picture_tap`/`catmull_rom` deleted; `cred_smooth`'s compositing line is unchanged
  (`lin = c.rgb * cov + lin * (1 − c.a * cov)`). `u.glyph.z = (4 × max(view.x, view.y / 1.2)).log2().max(0)`.
- Classic (`cred_classic`, `pictures`, `palettes`, `palette6`) untouched.

- [ ] **Step 1: Failing test.** `tests/credscrl_golden.rs`:
```rust
#[test] fn every_screen_has_its_own_enhanced_picture() { /* CredPass::new(..).picture_count() == 21; rendering screen 5 and screen 6 at the same dx gives different frames (differing_pixels > 1 %) */ }
```
  Purity test in `tests/effect.rs` gains the classic-between-smooth draw.
- [ ] **Step 2: Run** — fails to compile.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: `cargo test -p credscrl`**: only the 8 smooth cred goldens fail; `endscrl-*`,
  `classic_cells_are_the_cpu_frame`, `smooth_cred_has_no_bars`, `portrait_recomposes`,
  `the_black_ticks_are_black` pass.
- [ ] **Step 5: Gate, commit** `credscrl: CRED pictures through srr-picture`.
- [ ] **Step 6: Re-bless** the 8, commit `credscrl: re-bless CRED smooth goldens for the picture enhancer`.

### Task 9: TECHNO (the troll)

**Files:**
- Modify: `effects/techno/Cargo.toml`, `src/pass.rs:155-315`, `src/techno.wgsl:263-315`,
  `tests/techno_golden.rs:197-…`, `tests/effect.rs`
- Goldens: `techno-3505-smooth-{320x180,180x320}` (2 files)

**Interfaces:**
- Consumes: `troll::fade(ticks, style) -> f64` (the flash offset, `Scene::Troll.fade`),
  `Palette::from_6bit_f32`.
- Produces: `TechnoPass { pipeline, bind_group, params, enhancer, troll: Enhanced, troll_index: TextureView, palette: [[u8; 3]; 256], last_flash: Option<f32>, is_art: bool }`,
  `pub fn runs(&self) -> u32`.

Decisions:
- Mask `None`, `cutout: false`, name `troll`, scale 4. Bindings 4 (`troll_tex`) and 5
  (`troll_sampler`, linear clamp) added at `pass.rs:197-224`.
- Flash: smooth and not art: `key = fade as f32`; `key != last_flash` → run with
  `from_6bit_f32(palette.map(|c| c.map(|v| (f32::from(v) + key).min(63.0))))`. Art: the flash
  is an additive 6-bit offset with no palette; apply PE1's spirit as a linear-light *add* of
  `srgb_decode(key / 63)` in the shader (`u.troll.y` stays what it is; the shader applies it only
  when `u.misc.w` says art).
- `troll(p, false)`: `t` in picture texels; `own = picture_sample(troll_tex, troll_sampler, t / vec2(320, 400), u.troll.w).rgb`;
  TC6: `if u.troll.z > 0 && (t.x < 44.5 || t.x > 276.5)` →
  `mix(own, picture_sample(.., vec2(clamp(t.x, 44.5, 276.5), t.y) / size, lod).rgb, u.troll.z)`.
  `catmull_rom` deleted; `troll_texel`/`troll_colour` stay for classic.
  `u.troll.w = (4 × u.troll_view.y / 0.6).log2().max(0)`.

- [ ] **Step 1: Tests.** Rewrite the smooth half of `the_troll_extends_its_edges_at_rest`
  (`techno_golden.rs:197`): at t 3600 smooth 1600×1200, a margin pixel (column 20 of the troll)
  equals the pixel at the troll's column 44 in the same row within ±1/255, and the 276 side
  likewise; the "texel centres equal the palette" clause is dropped (de-banding changes shading
  by design — say so in the test's doc comment). Keep the t 3497 "margins exactly black" and
  t 3480 clauses. Add
  `#[test] fn the_flash_reruns_the_enhancer_only_while_it_changes()`: `new` runs once (offset
  0); smooth draws at 3000 and 3000 (offset 0 → no run), 3500 (39 → run), 3500.5 (37.5 → run),
  3600 (0 ≠ 37.5 → run): `runs() == 4`. Purity test gains the classic draw.
- [ ] **Step 2: Run** — fail. **Step 3: Implement.** **Step 4:** `cargo test -p techno`: only
  `techno-3505-smooth-*` fail; `classic_troll_is_its_palette`, `classic_rings_are_the_cpu_model`,
  `classic_9_16_troll_has_no_black_side_columns`, classic goldens pass.
- [ ] **Step 5: Gate, commit** `techno: the troll through srr-picture`. **Step 6: Re-bless** the
  2, commit `techno: re-bless the troll smooth goldens for the picture enhancer`.

### Task 10: LNS&ZOOM (the face; `rotpic` moves to the shared mips)

**Files:**
- Modify: `effects/lnszoom/Cargo.toml`, `src/textures.rs` (delete `picture_linear`, `mip_chain`,
  `taps`, `f16_bits`, `half_bytes`; keep `PAINTED_*`, `ROT_SIDE`, `rotpic_linear`, add
  `face_indices() -> Vec<u8>`), `src/pass.rs:19, 89-118, 156-241, 291-337, 467-500`,
  `src/lnszoom.wgsl:29-35, 94-130, 148-155, 206`, `tests/lnszoom_golden.rs:126-170`
- Goldens: `lnszoom-{20,530,1000,1500,2448,3100}-smooth-{320x180,180x320}` (12 files)

**Interfaces:**
- Consumes: `srr_picture::mips::mip_chain`, `srr_gpu::f16::f32_to_f16`, `Palette::from_6bit(&data().palette)`.
- Produces: `textures::face_indices() -> Vec<u8>` — 320×200 indices, each `picture[clamp(y)·W + clamp(x)]`
  to `PAINTED_X`/`PAINTED_Y` (the index-space twin of today's `picture_linear`);
  `LnszoomPass.face: Enhanced` replacing `picture: TextureView`.

Decisions:
- Name `lens`, mask `None`, scale 4, built once in `new`. `rotpic` stays a 256×256
  `Rgba16Float` with CPU mips via `mips::mip_chain` + `f32_to_f16` (`upload_mips`).
- Binding 3 becomes the `Enhanced` view (same slot, same type: float filterable), so the
  layout is unchanged; `picture_sampler` stays clamp.
- `filtered(picture, picture_sampler, c, lod)` in `face` →
  `picture_sample(picture, picture_sampler, c / vec2(320, 200), u.s.b.w).rgb`; the rotozoom's
  `filtered(rotpic, rotpic_sampler, wrapped, u.s.c.z)` → `picture_sample(rotpic, rotpic_sampler, wrapped / 256, u.s.c.z).rgb`;
  `catmull9`/`filtered`/`catmull_rom` deleted. `smooth_uniforms`:
  `lod_picture = (4.0 * upp).log2().max(0.0)`; `lod_rot` unchanged.
- `the_smooth_uniforms_follow_the_timeline` (`pass.rs:544`): `lod_picture` at 320×180 becomes
  `log2(4 × 240/180)`; at 1600×1200, `log2(4 × 0.2) < 0 → 0`.

- [ ] **Step 1: Tests.** `textures.rs` unit test `the_face_indices_extend_the_painted_edge`
  (index at (0, 100) == index at (47, 100); at (319, 5) == at (282, 6)). In
  `tests/lnszoom_golden.rs`, `smooth_face_is_the_picture` (`:126`): keep the pixel and widen the
  tolerance from 6 to 12/255 with a comment (one de-banding step); if the measured difference is
  above 12, stop and report the value instead of widening further. `smooth_extends_the_painted_edge_in_9_16` unchanged.
- [ ] **Step 2: Run** — fail. **Step 3: Implement.** **Step 4:** `cargo test -p lnszoom`: only
  the 12 smooth goldens fail; `classic_at_4_3_is_the_ports_frame`, `black_and_white_frames`,
  `grid_builds` pass.
- [ ] **Step 5: Gate, commit** `lnszoom: the face through srr-picture; rotpic on the shared mips`.
  **Step 6: Re-bless** the 12, commit `lnszoom: re-bless smooth goldens for the picture enhancer`.

### Task 11: the landscape (ALKU, U2A) — the 2× canvas on the GPU

**Files:**
- Modify: `effects/landscape/Cargo.toml`, `src/canvas.rs`, `src/gpu.rs`, `src/landscape.wgsl`,
  `src/lib.rs:53-57`, `tests/landscape_gpu.rs`; `effects/alku/src/lib.rs:53-54`,
  `effects/u2a/src/pass.rs:89-91` only if `Canvas`'s construction signature changes (it does
  not: `canvas::build(&panorama) -> Canvas` stays).
- Goldens: `alku-*-smooth-*` (16), `u2a-*-smooth-*` (12), `u2a-1320-smooth-*` (effect test, shared names)

**Interfaces:**
- Produces:
```rust
pub struct Canvas { pub sky: Vec<u8> /* 640×400 star indices, row-major */, pub gains: Vec<[f32; 3]> /* 400 ground rows (1×), gains[0] == [1,1,1] */ }
pub fn canvas::build(p: &Panorama) -> Canvas;
pub fn canvas::ground_source_row(g: usize) -> usize;        // unchanged, 1× rows
pub const canvas::SCALE: u32 = 2;  pub const canvas::HEIGHT: usize = 950 /* 1× */;
pub fn lod_for(xform: [f32; 4], width: u32, scale: u32) -> f32;   // (scale × units_per_px).log2().max(0)
pub fn canvas_lod(xform, width) -> f32 = lod_for(xform, width, canvas::SCALE)
pub struct LandscapeGpu { layout, bind_group, canvas_sampler, linear_clamp, band: Enhanced, canvas: Enhanced, enhancer: Enhancer }
```
  WGSL (`landscape.wgsl`): binding 2 is the 2× canvas; `landscape_canvas_at(pos, lod)` →
  `picture_sample(landscape_canvas, landscape_canvas_sampler, pos / vec2(640, 950), lod + 1.0).rgb`;
  `landscape_catmull9` deleted; `landscape_catmull_rom` **stays until Task 13** (PAM's
  `pam_delta` still calls it, and `pam.wgsl` is concatenated after `landscape::WGSL`).
  A new entry point `fs_canvas` in a second small module `canvas.wgsl` (prepended with
  `srr_picture::with_wgsl`), group 0: sky indices `texture_2d<u32>`, palette (the existing 64-entry
  uniform), band `texture_2d<f32>` (level 0 by `textureLoad`), gains `array<vec4<f32>, 400>`:
  rows `y < 800` → `srgb_decode(pal[sky[x/2, y/2]] / 63)`; `800 ≤ y < 1100` → band texel `(x, y−800)`;
  else `g2 = y − 1100`, row `landscape_ground_row_2x(g2)` mirroring between 299 and 244 as
  `ground_source_row` does between 149 and 122, colour × `gains[g2 / 2]`.

Decisions:
- `LandscapeGpu::new(gpu, panorama, canvas)`: index texture + palette uniform (unchanged, classic);
  `band = art::lookup("hoi")` → `from_art(.., (640,150), false)` else `Enhanced::new(gpu, (640,150), 2)` + run (mask `None`);
  sky texture `R8Uint` 640×400 from `canvas.sky`; gains uniform; `canvas = Enhanced::target(gpu, (1280, 1900))`;
  one encoder: run, `fs_canvas` into `canvas.level_view(0)`, `enhancer.mips(&canvas)`, submit.
- `canvas.rs` keeps `sky_histogram`, `lowbias32`, `sky_index`, `ground_source_row`,
  `linear_palette`; `row_levels` becomes `ground_gains(p) -> Vec<[f32; 3]>`; `mip_chain`/`taps`
  deleted; `the_mips_box_down_to_one_texel` deleted (Task 2 owns the chain).
- ALKU/U2A: no code change beyond recompiling; their `canvas_lod` call now returns the 2× LOD.

- [ ] **Step 1: Tests.** `canvas.rs`: `the_ground_gains_start_at_one` (gains[0] == 1 ± 1e-6,
  gains.len() == 400), keep `the_star_counts_are_the_pictures`. `tests/landscape_gpu.rs`: add
  `the_canvas_is_sky_band_and_ground` — `read_f16(canvas.texture(), 0)`: texel (100, 10) equals
  `decode(pal[sky[50, 5]])`; texel (640, 1000) equals the band's `read_f16` texel (640, 200);
  texel (640, 1100) equals texel (640, 1099) × gains[0] (the seam continues); mip count 11.
  Keep `the_smooth_canvas_mirrors_past_the_ends` (it must still pass).
- [ ] **Step 2: Run** — fail. **Step 3: Implement.** **Step 4:** `cargo test -p landscape -p alku -p u2a -p pam`:
  the alku, u2a **and pam** smooth goldens fail (PAM's base is the canvas, now 2×); PAM's are
  therefore re-blessed here too, and again in Task 13 for its frames — the one exception to
  "once", named in both commit messages. Classic: `classic_at_breaks_ties_upward`, `the_classic_index_is_the_panorama`,
  ALKU `classic_is_the_reference_on_the_original_grid`, `classic_ends_on_u2as_page`, U2A classic goldens pass.
- [ ] **Step 5: Gate, commit** `landscape: HOI through srr-picture; the 2× canvas composed on the GPU`.
  **Step 6: Re-bless** alku, u2a and pam smooth goldens (three commits, one per effect).

### Task 12: MNTSCRL

**Files:**
- Modify: `effects/mntscrl/Cargo.toml`, `src/pass.rs:216-236, 384-400, 619-632, 744-782`,
  `src/mntscrl.wgsl:212-274` (smooth path only), `tests/mntscrl_golden.rs`, `tests/effect.rs`
- Goldens: `mntscrl-{12,200,681,1281.5,1881,2010}-smooth-{320x180,180x320}` (12 files)

**Interfaces:**
- Consumes: `MntscrlState.palette: [[f32; 3]; 256]` (6-bit f32) → `Palette::from_6bit_f32`;
  `data.bg` index texture view (keep it as a field now: `index_view`).
- Produces: `MntscrlPass { …, enhancer, enhanced: Enhanced, index_view, last_palette: Option<[[f32; 3]; 256]>, runs: u32 }`, `pub fn runs(&self) -> u32`.

Decisions (A2, A5):
- Smooth: `IndexAtLeast(32)`, `cutout: false`, scale 4, no art slot. In `draw`'s Smooth branch,
  before `record_smooth_inputs`: `if last_palette != Some(state.palette)` → run, store.
- `composite_layout`'s binding 0 (`picture`) is bound to `enhanced.view()` in `ensure_target`
  (`pass.rs:619-632`); the `fs_picture`/`fs_down` chain and `picture_view` stay for
  `classic_bind` (MS-M3). The `record_picture` call in `record_smooth_inputs` (`pass.rs:704`)
  is removed (it fed only the composite; `sky_tex` is a static in group 0); classic's `draw`
  still calls `record_picture`.
- `picture_cr(pos, level)` + the level blend in `picture_at` →
  `picture_sample(picture, mirror, pos / PIC, lod + 2.0)` for `bl`, and `sky` =
  `picture_sample(sky_tex, mirror, pos / PIC, lod).r` (`sky_tex` is a 1× `texture_2d<f32>` with
  mips); `catmull_rom`/`axis`/`picture_cr`/`sky_cr` deleted.
- `the_mip_chains_reach_one_texel` (`pass.rs` unit test) stays (classic chain).

- [ ] **Step 1: Tests.** `tests/mntscrl_golden.rs`: `the_enhancer_reruns_only_on_palette_change`
  — draws at smooth ticks 300, 400 (both inside the constant ramp 263–1979 → equal palettes) then
  100 → `runs() == 2`. Purity test gains the classic draw.
- [ ] **Step 2–4:** fail, implement, `cargo test -p mntscrl`: only the 12 smooth goldens fail;
  `classic_cells_equal_the_cpu`, classic goldens, `the_surface_pass_matches_the_lists`,
  `the_nearer_surface_wins`, `black_frames` pass.
- [ ] **Step 5: Gate, commit** `mntscrl: HILLBACK through srr-picture (smooth only)`.
  **Step 6: Re-bless** the 12, commit.

### Task 13: PAM

**Files:**
- Modify: `effects/pam/Cargo.toml`, `src/pass.rs:102-365`, `src/pam.wgsl:24-30, 80-137`,
  `src/effect.rs:32-54` (`&mut` pass), `src/lib.rs` (drop `pub mod delta`), `tests/gpu.rs`;
  `effects/landscape/src/landscape.wgsl:57-66` (delete `landscape_catmull_rom`, now unused)
- Delete: `effects/pam/src/delta.rs` (its tests `B + D_k = F_k` move to a CPU check of the mask:
  `mask_k[i] == (F_k[i] != B[i])`)
- Goldens: `pam-{100,198,214,262,300,330,352,370}-smooth-{320x180,180x320}` (16 files)

**Interfaces:**
- Consumes: `anim::drawn()`, `anim::palette()`, `grade::background()`, `warp::SCALES`,
  `Params::at(t, style, xform, size) -> (Params, u8)` (`state.z`/`state.w` are the two layers,
  `weights.x` = α), `landscape::lod_for(xform, width, 4)`.
- Produces: `PamPass { classic, smooth, params, copy, bind, hoi, grade, enhancer, frames_index: wgpu::Texture /* Rg8Uint 320×200×40 */, background: Enhanced, slots: [Slot; 2] }`,
  `struct Slot { enhanced: Enhanced, frame: Option<usize> }`, `pub fn draw(&mut self, …)`,
  `pub fn runs(&self) -> u32`.
  WGSL group 0 gains: 4 `pam_slot0: texture_2d<f32>`, 5 `pam_slot1`, 6 `pam_bg: texture_2d<f32>`
  (sampled through `landscape_linear_clamp`). A new uniform field `slots: vec4<i32>` says
  which slot holds `state.z` (x) and `state.w` (y); `u.lod` is a new `f32` field in `U`.

Decisions (A3):
- "pam frames" becomes `Rg8Uint` with `g = u8::from(F_k[i] != B[i])`; classic's
  `textureLoad(pam_frames, …).r` is unchanged. Per-layer `D2` views feed `Input`.
- `background = Enhanced::new(gpu, (320,200), 4)` run once with `MaskRule::None` on a 320×200
  `R8Uint` of `grade::background()`. Slots: `Enhanced::new(gpu, (320,200), 4)` ×2, rule `Green`,
  `cutout: false`. In `draw` (smooth, `state.x != 0`): `want = [z, w]`; for each wanted frame
  not held by a slot, run it into the slot that does not hold the other wanted frame.
- `pam_delta(layer, p)` → `fn pam_delta(slot: i32, p: vec2<f32>) -> vec3<f32>`:
  `let uv = p / vec2(320, 200); let s = picture_sample(slot_tex(slot), landscape_linear_clamp, uv, u.lod); let b = picture_sample(pam_bg, …); return s.a * (s.rgb − b.rgb);`
  (`slot_tex` is a `select`/`if` on the slot index since WGSL has no texture arrays here);
  `pam_smooth`'s two-layer blend and the wash are unchanged.
- `u.lod = lod_for(xform, w, 4)`.

- [ ] **Step 1: Tests.** `tests/gpu.rs`: `slots_follow_the_frames` — through `PamPass`
  directly: `new` gives `runs() == 1` (the background); draw smooth t 262 (frames 15 and 16,
  `FIRST_DRAW` 200 + `STEP` 4 × k) → `runs() == 3`; draw 263 → still 3; draw 266 (16 and 17,
  one new frame) → 4. The `delta.rs` test `B + D_k = F_k` becomes `frame_masks_are_the_difference_from_the_background`
  (`g == 1` exactly where `F_k[i] != B[i]`, and frame 0's mask has exactly the 20 spark pixels); `smooth_at_a_whole_frame_is_the_frame` (`:125`): keep the 2/255
  tolerance on uniform 3×3 cells but lower the required count from 20k to the observed value if
  it stays ≥ 10k, with the number in the commit; below 10k stop and report. Purity test gains
  the classic draw.
- [ ] **Step 2–4:** fail, implement, `cargo test -p pam -p landscape -p alku -p u2a` (the
  `landscape_catmull_rom` deletion): only the 16 PAM smooth goldens fail;
  `classic_cells_equal_the_reference`, `the_whites_are_flat`, `the_hold_is_u2as_last_frame`,
  `smooth_portrait_has_sky_not_bars`, `held_frames_have_no_uniform_band` pass.
- [ ] **Step 5: Gate, commit** `pam: frames through srr-picture; delta textures removed`.
  **Step 6: Re-bless** the 16, commit.

### Task 15: PANICEND (TECHNO's hand-off frame)

Added during execution: PANICEND draws TECHNO's troll with its own copy of the Catmull-Rom
(`panicend.wgsl` `bicubic`, `texel`, `catmull_rom`) and its own per-tick fade (`faded`), and
`smooth_starts_where_techno_ends` requires its first smooth frame to equal TECHNO's last. With the
troll enhanced in Task 9 that test fails, so PANICEND adopts the enhancer for the un-squeezed
picture; the squeeze's box averages (`boxed`, the `sums` prefix table) stay as they are.

**Files:**
- Modify: `effects/panicend/Cargo.toml`, `src/pass.rs` (`PanicendPass::new`, `uniforms`, `draw`),
  `src/panicend.wgsl` (`bicubic`, `texel`, `catmull_rom`, `faded`'s smooth use), `tests/panicend_golden.rs`
- Goldens: `panicend-{1.5,4,30,61}-smooth-{320x180,180x320}` (8 files; 61 is the dot and may not change)

**Interfaces:**
- Consumes: `techno::troll::Picture`, `timeline::fade(t) -> f64` (0–60), `timeline::flash(t) -> f64` (w),
  the crate API; TECHNO's smooth troll at rest (Task 9): `picture_sample` at `x` clamped to `[44.5, 276.5]`.
- Produces: `PanicendPass { …, enhancer, troll: Enhanced, troll_index: TextureView, palette: [[u8;3];256], last_key: Option<(f32, f32)>, runs: u32, is_art: bool }`, `pub fn runs(&self) -> u32`;
  `pass::faded_palette(palette: &[[u8;3];256], f: f32, w: f32) -> [[f32;3];256]` — entry 0 → `[w·63; 3]`, others `(f·63 + v·(64 − f))/64` (the CPU twin of the shader's `faded`).

Decisions:
- Mask `None`, `cutout: false`, scale 4, name `troll` (shared with TECHNO: the same `assets/art/troll.png` serves both). Construction run with `faded_palette(pal, 0, 0)`; `last_key = Some((0.0, 0.0))`, `runs() == 1`.
- In `draw`, smooth only: `key = (fade(t) as f32, flash(t) as f32)`; `key != last_key` → run with `Palette::from_6bit_f32(&faded_palette(..))` into the draw's encoder before the render pass. Art: no re-run; the shader applies PE1's affine fade `mix(vec3(k), sample, t)` with k = 1 (white), t = (64 − f)/64, and ignores the index-0 flash substitution (no index to key it on) — documented in the shader.
- Bindings 6 `troll_tex: texture_2d<f32>` (Float filterable) and 7 `troll_sampler` (linear clamp, mip linear).
- WGSL: `bicubic(s)` → `picture_sample(troll_tex, troll_sampler, vec2(clamp(s.x, 44.5, 276.5), s.y) / vec2(320.0, 400.0), lod).rgb` with `lod = max(u.phase.z + log2(max(rr / h, 1.0)), 0.0)` where `u.phase.z = (4 · view.y / ROW_UNITS).log2()` (unclamped base, computed in `uniforms`; the squeeze factor `rr/h` is already in `band`); delete `texel`, `catmull_rom`'s use in `bicubic` (keep `catmull_rom` only if `boxed` still needs it — it does; keep it with a comment), and `faded`'s use in the smooth path (classic keeps `dac`).
- The hand-off: TECHNO at 3967 (rest 1, flash 0) and PANICEND at 0 (f 0, w 0, m 0, scale 1) sample the same `Enhanced` the same way, so `smooth_starts_where_techno_ends` passes unchanged.

- [ ] **Step 1: Tests.** `pass.rs` unit test `faded_palette_is_the_shaders_faded` (entry 0 → w·63; entry v at f = 0 → v; at f = 64 → 63). `tests/panicend_golden.rs`: `the_fade_reruns_the_enhancer_once_per_change` — smooth draws at t 0, 0 (no run), 10, 10.5 (two runs), 61 (dot phase; f and w still define the key — assert whatever the key does, deterministically) → counts asserted after each draw; a pass-level purity test with a classic draw between two smooth draws. `smooth_starts_where_techno_ends` unchanged and passing.
- [ ] **Step 2–4:** fail, implement, `cargo test -p panicend -p techno`: only the panicend smooth goldens fail; `classic_cells_are_the_replays_colours`, `classic_9_16_*`, `black_at_tick_60`, `classic_flash_is_white_outside_the_band`, classic goldens pass.
- [ ] **Step 5: Gate, commit** `panicend: the troll through srr-picture (TECHNO hand-off)`. **Step 6: Re-bless** the changed smooth goldens, commit.

---

### Task 14: closing — README, rulings, performance, no-bars, CI

**Files:**
- Modify: `README.md` (a "Pictures" paragraph under Notes: the enhancer, `--style classic`
  untouched, `assets/art/` replacements and the review tool), `docs/superpowers/rulings/2026-11-09-picture-enhancer.md`
  (new: PE1–PE3 and A1–A9 as rulings with their costs; the tuning values; the measured
  performance), memory file `second-reality-remastered-project.md` (status line).

- [ ] **Step 1: Performance (§7.4).** Build `main`'s player first: `git switch main`,
  `cargo build --release -p remastered`, copy `target/release/remastered` to
  `/home/ew/.cache/srr-scratch/picture-enhancer/main-bin/`, `git switch picture-enhancer`, build
  again (no worktrees; one build at a time). With each binary export MNTSCRL and PAM smooth at
  3840×2160, 120 fps, `SRR_EXPORT_LIMIT=10`, `--frames` into the scratch dir, and record the
  frames per second each reports. The branch must be within 5 % of `main`; record both numbers
  in the rulings file.
- [ ] **Step 2: No bars.** `cargo test --workspace` and grep the test names for the no-bars tests
  (`*no_bars*`, `*has_sky_not_bars*`, `portrait_recomposes`) to confirm they ran and passed.
- [ ] **Step 3: Lavapipe pass.** `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json SRR_REQUIRE_GPU=1 cargo test --workspace`
  — the re-blessed goldens must hold on lavapipe within 0.5 % (CI's adapter); any that do not are
  reported with their share, not re-blessed on lavapipe.
- [ ] **Step 4: Docs and gate.** README, rulings, memory. Gate. Commit
  `picture enhancer: README, rulings, performance record`.
- [ ] **Step 5: Hand-off.** Report to the user: the branch is ready for the Windows hand check
  (§7.5), with the before/after montages from Task 6 and the performance numbers; wait for the
  go-ahead before merging to `main` or pushing.
