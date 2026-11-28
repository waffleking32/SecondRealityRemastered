# Second Reality Remastered: the picture enhancer

> Superseded in part by `docs/superpowers/specs/2026-11-13-sharp-pixels-design.md` §8 (2026-11-13):
> the hybrid algorithm, its tuning and its tests are gone; the crate, the art slot and the
> adoptions stand.

Date: 2026-11-09. Status: approved by the user in brainstorming (algorithm, crate and adoption,
embedded art, testing), awaiting plan. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent, §3 output, §5 testing,
§6 rules). Touches the smooth style only; every classic code path and its byte-identity test
against the port stays as it is.

## 1. Intent

Second Reality's hand-drawn pictures are 256-colour paintings at 320×200 or 320×400. Smooth
today upscales them with a Catmull-Rom filter, which keeps their shading but leaves two things
visible at 4K:

- **soft edges**: lettering (the SECOND REALITY title, the FUTURE CREW cube), outlines (the
  troll, the leaves) and cut-outs (CRED's pictures over black) blur over several output pixels;
- **banding**: a gradient painted with six to eight palette steps becomes terraces, each step a
  flat band with a short ramp to the next.

Measured on the assets (2026-11-09, 2×2 checker coverage): ordered dithering is rare. BEGLOGO
0.9 %, ENDLOGO 1.5 %, troll 3.2 %, LENS face 1.3 %, HOI 1.1 %, PAM frames 1.1 %, nineteen of the
twenty-one CRED pictures under 1 %; only JPLOGO (7.8 %) and CRED picture 1 (10 %) use it
noticeably. De-dithering is therefore a small term inside de-banding, not a feature of its own.

A pixel-art edge upscaler alone (xBRZ, tried at 6× on the troll, the title, the cube, the face
and the forest) makes edges clean but treats every palette step as an edge, turning skin and
shading into contour rings. Catmull-Rom alone keeps shading and blurs edges. The user chose a
**hybrid**: per pixel, a large colour jump is an edge and gets edge-tracing upscaling; a small
jump between neighbouring palette steps is shading and is smoothed across the step before
interpolation.

The enhancer is one shared GPU path, `crates/srr-picture`, that every smooth picture goes
through, and it also removes the six per-effect copies of `catmull_rom` the survey found.
**Replacement art** compiled into the executable takes the place of the enhancer for any picture
where the user prefers a hand-made or offline-upscaled version (§5).

### 1.1 Decisions

- **Hybrid, not uniform.** Edge-tracing only where there is an edge; de-banded Catmull-Rom
  elsewhere; blended by a per-pixel edge measure (§3). Cost if wrong: a threshold that reads
  shading as edges brings the contour rings back on one picture; it is tunable per §3.5.
- **Runtime GPU, not CPU or offline.** It covers MNTSCRL and PAM, whose palettes change every
  tick, and keeps the repo small. Cost if wrong: a slow adapter runs two extra small passes per
  tick on those two parts (§7 measures it).
- **Replacement art is embedded**, `include_bytes!` from `assets/art/`, never read from disk at
  run time. The executable stays self-contained (user decision). Cost if wrong: changing a
  replacement needs a rebuild.
- **Our own WGSL.** The edge rule follows Hyllian's xBR level-2 algorithm (MIT in libretro's
  `slang-shaders`, `edge-smoothing/xbr/shaders/xbr-lv2-standalone.slang`, "Copyright (C)
  2011-2022 Hyllian"), rewritten from the algorithm and credited in the shader header. ScaleFX
  (Sp00kyFox, MIT) was considered and rejected as five passes for a small quality gain. The
  `xbrz-rs` and `xbrz-cli` crates are GPL-3.0 and are not linked; `xbrz-cli` may be used offline
  to produce replacement PNGs (§5.4), which the GPL permits.
- **Classic untouched.** The enhancer is smooth only. Classic keeps its index textures, palettes
  and samplers, and every byte-identity test stays.

## 2. Inputs and output

Input, per picture, is what each effect already owns for classic:

- an **index texture**, `R8Uint` or `Rg8Uint` (red = palette index), a 2D texture or one layer
  of a 2D array;
- the **palette**, 256 entries of 6-bit RGB, possibly different every tick;
- a **mask rule** (§3.4): `None`, `Green` (CRED's `Rg8Uint` g = 1 on artwork), `IndexAtLeast(n)`
  (MNTSCRL's leaves, n = 32), `IndexIsNot(b)` (PAM's background index).

Output is an `Enhanced`: a linear-light `Rgba16Float` 2D texture of `scale`× the picture,
premultiplied, alpha = mask coverage (1 everywhere for `None`), with a full mip chain built by a
2×2 box in linear light (the same construction `lnszoom/textures.rs` and `landscape/canvas.rs`
use today). `scale` is 4 by default; the landscape uses 2 (§4.5). A replacement PNG sets `scale`
from its own size (§5.2).

## 3. The algorithm

Two render passes, then the mip chain. All colour maths is in linear light; the colour
*distance* used for classification is taken in sRGB-encoded space, where the palettes were
authored and where "one palette step" has a roughly constant size.

### 3.1 Distance

For two colours a, b in encoded [0,1]: `d(a,b) = 0.299|Δr| + 0.587|Δg| + 0.114|Δb| + |Δα|`, with
α the mask (0 or 1 at the input). One 6-bit step in one channel is 1/63 ≈ 0.016 encoded; a
typical adjacent shading step in these palettes is 2–4 units in one or two channels, so
d ≈ 0.02–0.06; a real contour (skin against background, letter against face) is d ≥ 0.15.

### 3.2 Pass 1, native resolution: classify and de-band

Writes an `Rgba16Float` texture of the picture's size, `S`, and an `R16Float` texture, `E`.

- **Edge-ness** `E = smoothstep(T_LO, T_HI, max over the 8 neighbours of d(centre, neighbour))`,
  with `T_LO = 0.06`, `T_HI = 0.14` as the starting values (§3.5). Taps clamp to the picture's
  edge, so the border is not an edge by itself.
- **De-banded colour** `S` = bilateral mean over the 5×5 window of linear colours (premultiplied
  by mask), weights `w = exp(−(d/σ_C)²) · g(r)`, where `d` is the distance to the centre pixel,
  `σ_C = 0.05`, and `g` is a spatial Gaussian with σ = 1.4 px. Shading steps (d ≤ 0.05) mix into
  a ramp; contours (d ≥ 0.15) get weight e^−9 and stay put. A 2×2 checker of two close colours
  has both colours within σ_C of each other and averages, which is the de-dithering. Where
  `E ≥ 0.5` (a contour pixel) `S` is still computed; pass 2 decides how much of it shows.

### 3.3 Pass 2, output resolution: upscale and blend

For each output pixel at `scale`×, two candidates:

- **Smooth**: de-ringed Catmull-Rom of `S` at the output pixel's centre (16 taps, result clamped
  per channel to the min/max of the 2×2 nearest taps, ruling SR1's construction).
- **Edge**: the xBR level-2 rule on the **original** palette colours of the 5×5 neighbourhood
  around the source pixel that contains the output pixel. For the output pixel's quadrant
  (which corner of the source pixel it falls in), the rule detects an edge passing through that
  corner by comparing weighted sums of distances along the two diagonals and, if an edge is
  present, chooses the neighbour whose colour to pull in, with the three level-2 slopes (45°,
  ~26.6°, ~63.4°) deciding how far along the edge the fill reaches. Fill colour is the chosen
  neighbour's linear premultiplied colour, blended linearly with the centre colour across the
  slope line so the fill boundary is anti-aliased over one output pixel. Where no edge is found
  the candidate is the centre pixel's own colour.
- **Blend**: `out = mix(smooth, edge, e)`, where `e` is `E` sampled bilinearly at the output
  pixel. Alpha goes through both candidates premultiplied, so a mask boundary with E ≈ 1 gets
  the corner fill and reads as a crisp cut-out.

### 3.4 Masks

The mask enters pass 1 as α ∈ {0,1} from the rule, multiplied into the linear colour. It takes
part in distance (§3.1), so a cut-out edge is an edge even where the colours either side are
similar. The output's α is the premultiplied coverage, and consumers composite with
`dst·(1−α) + rgb` (CRED's slide and iris, MNTSCRL's leaves over its sky) or, for PAM,
`canvas + rgb − α·bg` (§4.7).

### 3.5 Tuning

The constants live in one place, `srr_picture::tuning`. They were chosen by looking at 4K crops
of all nine pictures and are frozen: `T_LO = 0.06`, `T_HI = 0.14`, `σ_C = 0.05`, `σ_S = 1.4`,
`LV2_COEFFICIENT = 2.0`, `N_BAND = 2`, `N_TEXTURE = 3`, `N_RADIUS = 2` (A10). They are not exposed
as options; the per-effect goldens (§7.3) freeze the result.

- `σ_C`, `σ_S` and `T_LO` changes moved the output by less than 0.8/255 mean on the real pictures,
  so the starting values stay.
- De-banding smeared fine textures until it was gated on the 5×5 distinct-colour count (A10):
  two colours are a band and are smoothed, three or more are texture and are kept.
- Stars and stipple become crisp xBR shapes; whether that suits them is left to the user's
  judgement on the Windows build.

### 3.6 Re-running

`Enhancer::run` is cheap (a 320×400 pass and a 1280×1600 pass plus mips) and is called:

- once, at construction, for pictures with a fixed palette (JPLOGO, CRED, LENS face, HOI);
- again whenever the palette changes: BEGLOGO/ENDLOGO's smooth fades (fade the palette as the
  original's DAC does, re-run — exact, replacing the shader's `fade6`), TECHNO's flash offset,
  MNTSCRL's per-tick ramps, PAM's per-tick frame;
- never for a replacement picture (its colours are final; fades on BEGLOGO/ENDLOGO replacement
  art are a multiply in linear light, since there is no palette to fade — ruling PE1 below).

An effect may skip the run when its palette for this tick equals the last one it ran with.

## 4. The crate and its adoption

### 4.1 `crates/srr-picture`

```rust
pub struct Enhancer { /* two pipelines, layouts, a mip pipeline */ }
impl Enhancer {
    pub fn new(gpu: &Gpu) -> Enhancer;
    /// Runs both passes and the mip chain into `out`, which must have been created for this
    /// picture size and scale. `palette` is 6-bit RGB.
    pub fn run(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, input: &Input, palette: &Palette, out: &Enhanced);
}
pub struct Input<'a> { pub index: &'a wgpu::TextureView, pub size: (u32, u32), pub mask: MaskRule, pub cutout: bool }
pub enum MaskRule { None, Green, IndexAtLeast(u8), IndexIsNot(u8) }
pub struct Enhanced { texture, view (all mips), size: (u32, u32), scale: u32, mip_levels: u32 }
impl Enhanced {
    pub fn new(gpu: &Gpu, picture: (u32, u32), scale: u32) -> Enhanced;
    /// A replacement: decodes the PNG (sRGB, 8-bit, RGB or RGBA), checks it is a whole multiple
    /// of `picture` (2..=8), converts to premultiplied linear, builds mips.
    pub fn from_art(gpu: &Gpu, png: &[u8], picture: (u32, u32)) -> anyhow::Result<Enhanced>;
    pub fn view(&self) -> &wgpu::TextureView;
}
pub mod art { pub fn lookup(name: &str) -> Option<&'static [u8]>; pub fn names() -> &'static [&'static str]; }
pub const WGSL: &str; // picture_sample(tex, samp, uv, lod) -> vec4<f32>, de-ringed Catmull-Rom with mip blend; picture_lod(duv_dx, duv_dy, size)
pub mod tuning { pub const T_LO: f32; pub const T_HI: f32; pub const SIGMA_C: f32; pub const SIGMA_S: f32; }
```

`Enhanced` owns no sampler and no bind group layout for sampling; consumers bind its view with
their own sampler (clamp, mirror-repeat, linear-clamp) exactly as they bind their canvases
today. `WGSL` is prepended to a consumer's shader the way `srr_gpu::srgb::with_wgsl` is.

Dependencies: `srr-gpu`, `png` (already pinned at `=0.18.1` in the workspace), `anyhow`,
`bytemuck`/`half` as the workspace already uses. The crate has no CPU picture decoding; effects
keep theirs.

### 4.2 LOGOS (BEGLOGO, ENDLOGO, JPLOGO)

Smooth `picture_mode` and `jelly_sample` sample the `Enhanced` view with `picture_sample`
instead of `filtered()` over the index texture. Outside the picture the shader returns the
background colour as now (BL3), from the palette's background entry. Fades: the effect fades
the palette for the tick and re-runs (§3.6); `fade6` leaves the shader. JPLOGO's strip crop
(columns 70–253, the remapped 0→64 and the border byte) stays an index-space operation for
classic; smooth samples the enhanced full picture at the strip's picture-space coordinates,
with the border drawn by the shader as it is now. The JL-M2 backdrop is unchanged. Names for
art lookup: `beglogo`, `endlogo`, `jplogo` (§5.1; `endlogo` was removed by ruling R7-E1, when
smooth ENDLOGO became the 3D nuts).

### 4.3 CRED

Twenty-one `Enhanced` textures (160×100 at 4× = 640×400 each), one per screen, bound per
screen. Mask rule `Green`. The slide/iris compositing reads α instead of the g channel. The
CR-M1 backdrop is unchanged. Names `cred-00` … `cred-20`.

> Amended in review round 4 (2026-11-20, ruling R4-C1): the 21 `cred-NN` files ship (1280×800
> stills of the remaster, `tools/cred-stills`), the backdrop is built from the art where there is
> some, and only the screen on show and the next are decoded and on the GPU at a time.

### 4.4 TECHNO

The troll, mask `None`, name `troll`. The flash fade adds its 6-bit offset to the palette and
re-runs while the offset is non-zero. The TC4/TC6 margin behaviour (edge replication into the
margins weighted by `u.troll.z`) stays in the shader, now reading the enhanced texture with
clamp sampling.

> Amended in review round 3 (2026-11-19): smooth no longer replicates the painted edge. The
> painting sits on its stage (TECHNO's spec §4.6).

### 4.5 Landscape (ALKU, U2A)

`scale` = 2 for the 640×150 band (1280×300). `canvas.rs` builds the procedural sky and ice at 2×
(1280×1900) leaving the band rows blank; `LandscapeGpu::new` copies the enhanced band into
those rows with `copy_texture_to_texture` (both `Rgba16Float`) before building the canvas's
mips. `landscape_catmull9` becomes a call to `picture_sample`; `landscape_canvas_at` and
`landscape_smooth` keep their mirror-repeat/clamp semantics and the AK-M2 ground perspective.
Mask `None`, name `hoi`. The 2× canvas is composed on the GPU, not by the copy described
above: see A4 (§9).

### 4.6 LNS&ZOOM

Replaces the CPU `picture_linear` and `mip_chain` build with an `Enhanced` of the face (mask
`None`, name `lens`). The painted-bounds clamp (x 47–282, y 6–189) stays in `face()`; `catmull9`
and `filtered` become `picture_sample`. `rotpic` (256×256 built from the picture) is not a
picture asset and stays as it is.

### 4.7 MNTSCRL and PAM

- **MNTSCRL** (see also A2 and A5, §9): the per-frame `fs_picture` and `fs_down` passes are replaced by one enhancer run
  per tick with the tick's palette and mask `IndexAtLeast(32)`; `picture_cr`/`picture_at` become
  `picture_sample` through the existing mirror-repeat sampler, so MS-M3's continuation is
  unchanged. No art slot (per-tick palette).
- **PAM** (superseded by A3, §9; this is the original text): per tick, enhance the current frame (one layer of the 320×200×40 `R8Uint` array,
  mask `IndexIsNot(background)`) into one `Enhanced` and composite over the grade canvas as
  `canvas + rgb − α·lin(bg)`, where `rgb` is premultiplied. Where α is 0 or 1 this equals
  today's delta `lin(PAL[F]) − lin(PAL[bg])`; between, the edge is smooth. The `delta.rs` array
  of 40 precomputed delta textures goes away. No art slot.

### 4.8 Not changed

RAYSCRL's `BKG.CLX` and GLENZ's `FC.UH` are classic-only pictures and are out of scope. Fonts
(`FONA.UH`, the CRED/ENDSCRL glyph strips) stay on `srr-text`.

## 5. Embedded replacement art

**Update (review round 4).** The names also include `hillback-leaves` (320×200, alpha read) and
`hillback-sky` (320×200); `art::has_alpha` names the slots whose alpha is read. Both ship, made by
`scripts/art/make.sh`. Round 4 also had a `sword` slot (400×34) for RAYSCRL; review round 5
(ruling R5-R1) removed it: the sword is always its own sharp pixels.

### 5.1 Convention

`assets/art/<name>.png`, names: `beglogo`, `endlogo`, `jplogo`, `troll`, `lens`, `hoi`,
`cred-00` … `cred-20` (`endlogo` removed by ruling R7-E1; the current list is
`srr_picture::art::NAMES`). A file is the **whole** original picture (JPLOGO: 320×400, not the strip;
HOI: 640×150, the band) at a whole-number multiple from 2 to 8. PNG, 8-bit, RGB or RGBA, treated
as sRGB. Alpha is the mask for `cred-*` and is ignored for the rest (forced to 1).

### 5.2 Loading

`srr-picture`'s `build.rs` lists `assets/art/*.png` and generates the `include_bytes!` table
behind `art::lookup`. `Enhanced::from_art` decodes, checks the multiple and aspect, converts
sRGB → linear, premultiplies by α, uploads as `Rgba16Float`, builds mips. An effect asks
`art::lookup(name)` at construction: `Some` → `from_art`; `None` → `Enhanced::new` + `run`.

### 5.3 Validation

A test in `srr-picture` fails if any file in `assets/art/` has a name outside the list, a size
that is not a 2–8× multiple of its picture's size, or a bit depth other than 8. So a bad
drop-in fails `cargo test`, not the user's screen.

### 5.4 Producing one

`assets/art/README.md` states the convention and gives the offline recipe:
`xbrz-cli -f 6 -o assets/art/troll.png troll-source.png`, where the source is the picture
dumped at 1× (the repo gains no dump tool; the README names `sr_assets::load_any` and the
pictures' paths). The folder starts empty; the first release ships every picture through the
enhancer, and replacements are added only where the user prefers one after looking.

## 6. Rulings

- **PE1**: replacement pictures fade by a linear-light multiply (BEGLOGO/ENDLOGO), since they
  have no palette; the original's DAC fade is not reproduced on them. Cost if wrong: a
  replacement's fade curve differs slightly from the enhanced one's.
- **PE2**: the enhancer's distance is in sRGB-encoded space, the maths in linear light (§3).
  Cost if wrong: thresholds would need retuning.
- **PE3**: MNTSCRL and PAM have no replacement slot. Cost if wrong: a later spec adds a
  palette-modulation path for replacement art.

## 7. Testing

### 7.1 Algorithm (GPU tests in `srr-picture`, skipped without an adapter unless `SRR_REQUIRE_GPU=1`)

Small synthetic pictures through the real passes, each a mutation check on one constant:

- a 6-step horizontal ramp (adjacent steps d ≈ 0.03) at 4×: the output row is monotone and no
  run of equal values is longer than `scale` pixels (de-banding; fails if `σ_C` drops below a
  step);
- a sharp diagonal edge (d ≈ 0.6): the corner fill is present (the output pixel at the stair's
  inner corner takes the neighbour's colour within 10 %) and `E` = 1 along it;
- the same stair with d ≈ 0.03: no corner fill, `E` = 0 (fails if `T_LO` falls below a step);
- a 2×2 checker of two colours with d ≈ 0.03 over a flat field: output within 2 % of the mean;
- a mask edge (`IndexIsNot`): α crosses 0.5 within one output pixel of the ideal line, and the
  colour is premultiplied (rgb ≤ α);
- a picture whose palette is one colour: output equals that colour everywhere, α = 1
  (identity).

### 7.2 Replacement path

- a 2× test PNG (in `tests/`, not `assets/art/`) round-trips: pixel values after sRGB decode
  and premultiplication within 1/1024, mip count `log2(max side) + 1`;
- the §5.3 validation test over `assets/art/` (passes on an empty folder).

### 7.3 Effects

- the smooth goldens of LOGOS, CRED, TECHNO, LNS&ZOOM, ALKU, U2A, MNTSCRL and PAM are re-blessed
  once, after the controller has reviewed 4K crops of each picture and sent the user
  before/after pairs; the re-bless is one commit per effect that names the reason;
- every existing classic byte-identity test passes unchanged; `git diff` on classic-only files
  is empty apart from the shared-function renames;
- the no-bars tests (16:9 and 9:16, both styles) stay and pass.

### 7.4 Performance

A test times `Enhancer::run` for a 320×400 picture at 4× (both passes and mips) with a
`queue.submit` + poll: under 2 ms on the local adapter (Dozen), under 50 ms on lavapipe (CI,
gated by the adapter's name). MNTSCRL and PAM's export fps must not drop by more than 5 %
against the current build (measured once, recorded in the plan's completion report).

### 7.5 Hand check for the user

The Windows build: all nine pictures in smooth at 16:9 and 9:16; MNTSCRL and PAM in motion for
any shimmer from the per-tick reruns; BEGLOGO's and ENDLOGO's fades.

## 8. Out of scope

Pictures classic draws and smooth does not (RAYSCRL `BKG.CLX`, GLENZ `FC.UH`); generative fill
of the 16:9/9:16 margins; AI upscaling (either would arrive as replacement PNGs under §5 if the
user wants them later); a CRT look for classic; output HDR.

## 9. Amendments

Surveying the seven consuming crates (2026-11-09) found facts this spec did not have. These
amendments take precedence over the sections above; every later task follows them.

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
- **A10 — de-banding gated on the distinct-colour count of a (2·N_RADIUS+1)² window.** On the
  real pictures the bilateral mean smears fine low-contrast textures (the ice in HOI and PAM,
  HILLBACK's ground) into a blur, and no σ_C in 0.02–0.05 avoids it: a one-step texture jump and
  a one-step band jump have the same distance. They differ in pattern: a band boundary or a 2×2
  dither checker has at most two distinct palette entries in its neighbourhood, texture has
  several. Pass 1 counts the distinct entries `n` (index, and the mask flag for `Rg8Uint`) among
  the taps of the window (5×5 with the frozen `N_RADIUS = 2`) and outputs
  `S = mix(own colour, bilateral mean, 1 − smoothstep(N_BAND, N_TEXTURE, n))`, with `N_BAND = 2`
  and `N_TEXTURE = 3` in `tuning`. E is unchanged.
