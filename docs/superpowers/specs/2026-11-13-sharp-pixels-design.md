# Second Reality Remastered: sharp pixels ("C+")

Date: 2026-11-13. Status: look decided by the reviewer (2026-11-13), design by the designer, revised
after review (§11), built 2026-11-13. Supersedes the algorithm of the picture enhancer of
2026-11-09 (§8 says what it was and what of it stands). Touches the
smooth style only; every classic code path, its byte-identity tests and its goldens stay as they
are.

## 1. Intent

The reviewer looked at the picture enhancer (xBR edges plus de-banded Catmull-Rom) and chose the look
called C+ instead:

- the smooth style shows the **original pixels** of every hand-drawn picture as crisp blocks: no
  bicubic, no xBR, no de-banding. "Pixelation isn't a bad thing here and fits the original style";
- a block's edges are anti-aliased over about **one screen pixel**, at any window size and any
  non-integer magnification, so nothing shimmers when a picture scrolls, zooms, rotates or bends;
- when a picture is **minified**, the picture hands over continuously to the mip-mapped filtered
  sampling that exists today (`picture_sample`);
- the rotozoomer's picture in LNS&ZOOM (`rotpic`) gets the same sharp pixels;
- offline replacement art is **dropped for now**: `assets/art/` stays empty, the art slot keeps
  working exactly as it does, and it is not extended. Art, if ever present, keeps the filtered
  `picture_sample`. *(Superseded: art ships again, 27 files, drawn filtered as said here: §2.6,
  `assets/art/README.md`.)*

### 1.1 Decisions

- **One sampler, `picture_pixels`, in `srr-picture`'s WGSL.** It is the box average, over one
  output pixel's footprint, of the nearest-neighbour picture, done with one bilinear tap (§2). Cost
  if wrong: one function changes.
- **The footprint is an argument.** Per axis, in source pixels per output pixel. Callers whose map
  from screen to picture is affine pass it analytically (exact, and the same on every GPU, as
  ruling AK-S1 prefers); callers whose map is curved (the lens, the jelly) take the hardware
  derivatives of the continuous source position, in uniform control flow (§2.4), and raise their
  level of detail where the map itself minifies (`picture_pixels_lod`). Cost if wrong: a ramp a
  little wider or narrower than one pixel on one effect.
- **The pictures are stored at scale 1.** The enhancer shrinks to "decode the palette, build the
  mips" (§3). Cost if wrong: none for the look; the xBR code is in git history.
- **What is art is decided by the texture's size.** A texture whose level 0 is the picture's own
  size holds the original pixels and is drawn sharp; a larger one can only be replacement art and
  is drawn filtered, as today (§2.6). No flag is plumbed. Cost if wrong: a future 1× art file would
  be drawn sharp, which is what pixel art at 1× wants.
- **Classic untouched.** No classic shader path, texture or golden changes.

## 2. The sampler

All of this is appended to `crates/srr-picture/src/picture.wgsl` (`srr_picture::WGSL`). The existing
`picture_catmull_rom`, `picture_catmull9`, `picture_sample` and `picture_lod` stay as they are:
`picture_sample` is "the filtered picture" below.

### 2.1 The rule

Take the picture as a nearest-neighbour image: source pixel `i` covers `[i, i + 1)` on each axis and
is one flat colour. An output pixel covers a small box of it. On one axis, at source position `x`
(in pixels) with a footprint of `w` source pixels (`w ≤ 1`: magnified), the box is
`[x − w/2, x + w/2]`. It touches at most two source pixels: `i = floor(x − w/2)` and `i + 1`. The
share of the box that lies in `i + 1` is

    a = clamp((x − w/2 − i − (1 − w)) / w, 0, 1)

and the output is `mix(P[i], P[i + 1], a)`: the exact box filter, so the exact coverage, in linear
light (the textures are linear `Rgba16Float`). Both axes at once is the product, which is what one
bilinear tap at the level-0 position `(i + 0.5 + a)` per axis returns. So the whole sharp sample is
**one `textureSampleLevel` at level 0**, at a shifted position, and the sampler's own addressing
(clamp, mirror-repeat, repeat) keeps working.

### 2.2 WGSL

```wgsl
// The level of detail at which the hand-over from the pixels to the filtered picture is complete.
const PICTURE_HANDOVER: f32 = 1.0;
// The least footprint the edge ramp divides by.
const PICTURE_MIN_FOOTPRINT: f32 = 1.0 / 1024.0;

// One axis of the sharp rule. `x` is a source position in pixels (pixel i spans [i, i + 1)), `fw`
// the output pixel's footprint on that axis in source pixels. The output pixel covers
// [x - w/2, x + w/2], w = clamp(fw, MIN, 1). Returns (i, a): the pixel holding the footprint's low
// edge, and the share of the footprint in pixel i + 1.
fn picture_edge(x: f32, fw: f32) -> vec2<f32> {
    let w = clamp(fw, PICTURE_MIN_FOOTPRINT, 1.0);
    let lo = x - 0.5 * w;
    let i = floor(lo);
    return vec2<f32>(i, clamp((lo - i - (1.0 - w)) / w, 0.0, 1.0));
}

// An output pixel's footprint in source pixels, per texture axis, from the two screen derivatives
// of the source position: each axis's gradient length, so an edge's ramp is one output pixel wide
// measured across the edge at any rotation.
fn picture_footprint_of(dst_dx: vec2<f32>, dst_dy: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(
        length(vec2<f32>(dst_dx.x, dst_dy.x)),
        length(vec2<f32>(dst_dx.y, dst_dy.y)),
    );
}

// The same from the hardware derivatives of the source position `st` (pixels). Call it in uniform
// control flow, on a position that is continuous across the screen: before any wrap, clamp or
// branch (spec §2.4).
fn picture_footprint(st: vec2<f32>) -> vec2<f32> {
    return picture_footprint_of(dpdxFine(st), dpdyFine(st));
}

// The picture as sharp pixels. `uv` is normalised; `size` is the source picture's size in pixels;
// `fw` is the output pixel's footprint in source pixels per axis; `lod` is the level of detail in
// this texture's levels, as picture_sample's. A texture of the picture's own size holds the
// original pixels: each is a crisp block whose edges ramp over one output pixel, handing over to
// picture_sample as lod goes from 0 to PICTURE_HANDOVER. A larger texture is replacement art and
// is picture_sample alone. Addressing is the sampler's, which must be linear.
fn picture_pixels(
    t: texture_2d<f32>,
    s: sampler,
    uv: vec2<f32>,
    fw: vec2<f32>,
    lod: f32,
    size: vec2<f32>,
) -> vec4<f32> {
    if (any(vec2<f32>(textureDimensions(t, 0)) != size)) {
        return picture_sample(t, s, uv, lod);
    }
    let k = clamp(lod / PICTURE_HANDOVER, 0.0, 1.0);
    var c = vec4<f32>(0.0);
    if (k < 1.0) {
        let st = uv * size;
        let ex = picture_edge(st.x, fw.x);
        let ey = picture_edge(st.y, fw.y);
        c = textureSampleLevel(t, s, (vec2<f32>(ex.x + ex.y, ey.x + ey.y) + 0.5) / size, 0.0);
    }
    if (k > 0.0) {
        c = mix(c, picture_sample(t, s, uv, lod), k);
    }
    return c;
}

// The level of detail to give picture_pixels where the footprint varies across the screen (a
// curved map: the lens, the jelly). `lod` is the view's, as picture_pixels'; `fw` is the whole
// output pixel's footprint in source pixels. Where the map itself minifies (fw > 1) the level
// rises to the footprint's own, so those pixels hand over to the mips; where it magnifies the log
// is negative and `lod` stands. Replacement art (a texture larger than `size`) keeps `lod`: its
// levels are not the picture's, and its behaviour does not change.
fn picture_pixels_lod(t: texture_2d<f32>, fw: vec2<f32>, lod: f32, size: vec2<f32>) -> f32 {
    if (any(vec2<f32>(textureDimensions(t, 0)) != size)) {
        return lod;
    }
    return max(lod, log2(max(max(fw.x, fw.y), PICTURE_MIN_FOOTPRINT)));
}
```

### 2.3 Behaviour

- **Integer magnification, aligned.** At `m`× with output pixel centres at `(j + ½)/m`, a
  footprint's edge lands on a pixel boundary at worst, where `a` is 0 or 1 to within float
  rounding: every output pixel is one source pixel's colour. Exact blocks.
- **Fractional magnification** (5.4 px a row at 4K): across any edge at most one output pixel per
  axis is mixed, and its value is its true coverage. Blocks alternate 5 and 6 pixels with the odd
  pixel shared in proportion; total brightness is conserved.
- **Motion.** `a` is linear in `x`, so an edge moves continuously with a sub-pixel scroll, and the
  integral of a one-pixel star along a row is constant whatever its phase. No shimmer. (The GPU's
  bilinear weights have 8 fractional bits on some adapters; the ramp then has 256 steps.)
- **Magnification 1.** `w = 1` gives `a = fract(x − ½)` and the tap is at `x` itself: plain
  bilinear at level 0. The rule never sharpens below one source pixel per output pixel.
- **Minified** (`fw > 1` on an axis). `w` is clamped to 1, so that axis is bilinear; the hand-over
  takes it from there.
- **The hand-over.** `lod` is the level of detail the consumer already computes: `log2` of this
  texture's texels per output pixel on the denser axis. `lod ≤ 0`: all pixels. `lod ≥ 1` (two source
  pixels per output pixel): `picture_sample(t, s, uv, lod)` alone, bit for bit the filtered path
  (de-ringed Catmull-Rom, two mips). Between, a linear mix in linear light. Continuous in the
  window size and, for the parts whose `lod` moves in time (PANICEND's squeeze, the rotozoomer's
  zoom, MNTSCRL's and the landscape ground's blur), in time.
- **The hand-over is one scalar, the denser axis's** (ruling SP12). For the 320×400 pictures rows
  are 1.67 times denser than columns, so in windows roughly 200 to 400 pixels tall the columns
  soften toward Catmull-Rom with the rows although the columns are still magnified up to 1.67
  times. That is continuous and intended, not a bug: a per-axis hand-over would need a per-axis
  filtered path.
- **A footprint that varies across the screen** (the lens, the jelly): the view's `lod` is one
  number, so where the curved map itself minifies (the lens's rim, a squashed jelly) `w` would
  clamp to 1 and the result would be unfiltered bilinear at level 0, crawling beside crisp blocks.
  Those two callers pass `picture_pixels_lod(t, fw, lod, size)` as the level, MNTSCRL's pattern of
  §4.8: unchanged where magnified, handing over to the mips where the map minifies, and the plain
  `lod` for replacement art.
- **Rotation and shear.** The footprint of each texture axis is the length of that axis's screen
  gradient (`picture_footprint_of`), so a rotated block's edge ramps over one output pixel measured
  across the edge. `|d/dx| + |d/dy|` (`fwidth`) would make a 45° ramp √2 wide.
- **Which level the sharp path reads.** Level 0, always, of a texture at the picture's own size.
  The mip chain below it is used only by `picture_sample` in the hand-over and beyond.

### 2.4 Footprints, and where derivatives break

`dpdx` and `dpdy` are finite differences between neighbouring fragments. They are wrong across
anything that is not continuous, and undefined where neighbouring fragments took different
branches (naga does not check derivative uniformity in fragment shaders, so nothing would warn).
The rules:

1. **An affine map passes its footprint analytically.** If the source position is
   `st = M·p + c` for the frame, the footprint is known from the uniforms: for an axis-aligned view
   it is `(units per pixel in x, rows per pixel in y)`; for a rotation it is
   `picture_footprint_of` of the two columns of `M`. It is exact, identical on Dozen and lavapipe,
   and free of every hazard below. This covers LOGOS' pictures, TECHNO, PANICEND, CRED, the face
   outside the lens, the rotozoomer, MNTSCRL, the landscape's sky and band, and PAM.
2. **A curved map uses `picture_footprint(st)`**, with `st` computed for every fragment before any
   branch that depends on the fragment, and from the *continuous* position: before the wrap
   (`fract`, `floor`), before a clamp to painted bounds, and for the map itself even where the
   fragment will not use it (the lens map is evaluated outside the ball too, where it is clamped
   to the rim and still continuous). This is MNTSCRL's existing pattern for its letters ("computed
   everywhere, so its derivative is in uniform control flow"). It covers the lens and the jelly.
3. **Wrapping is the sampler's.** `picture_pixels` does its own `floor` on whatever position it is
   given, and the tap at `i + 0.5 + a` is resolved by the sampler's address mode. With `Repeat` the
   edge between the last and the first column is an edge like any other; with `MirrorRepeat` the
   mirrored pixel has the same colour, so there is no edge; with `ClampToEdge` the border pixel
   extends. The rotozoomer keeps wrapping its position by hand (`t − 256·floor(t/256)`) only to
   keep the numbers small; since its footprint is analytic (rule 1), the jump in the wrapped
   position touches nothing. A consumer that wanted derivatives of a wrapped position would take
   them of the unwrapped one (rule 2).
4. **A clamped position keeps the unclamped footprint.** Where a consumer clamps the position to
   a pixel centre (TECHNO's and PANICEND's painted columns 44.5 and 276.5, the face's painted
   bounds), the tap sits on a pixel centre on that axis, where `a = 0` for every `w ≤ 1`: the
   pixel's own colour, whatever footprint is passed.
5. **A footprint of zero** is clamped to `PICTURE_MIN_FOOTPRINT`, so the ramp never divides by 0.

### 2.5 Alpha and cut-outs

The sharp tap interpolates the texture's stored channels, the same as `picture_sample` does. CRED's
pictures are premultiplied cut-outs (`MaskRule::Green`, `cutout: true`): rgb is colour × mask and α
the mask, so a mixed edge pixel is `(coverage × colour, coverage)` and CRED's
`lin = c.rgb·cov + lin·(1 − c.a·cov)` composites it correctly over the backdrop with no halo.
MNTSCRL's leaves and PAM's frames are coverage textures (`cutout: false`): colour and α are
interpolated separately, as today, and their composites (§8: cut-out or coverage, PAM's
composite) are unchanged.

### 2.6 Replacement art

`picture_pixels` returns `picture_sample` when the texture is not the picture's size. An
`Enhanced::from_art` texture is 2 to 8 times the picture (validated), so art is filtered exactly
as it is today, with the `lod` its consumer already computes from `Enhanced::scale()`. Nothing
else about the art slot changes (§5).

**Update (2026-11-20).** The slot is no longer empty: MNTSCRL's `hillback-leaves` and
`hillback-sky` ship (MNTSCRL spec §4.6; every shipped file and its recipe is in
`assets/art/README.md`). A `sword` file for RAYSCRL shipped from 2026-11-20 to 2026-11-26 and was
removed at the reviewer's request for sharp square pixels, so RAYSCRL's strip is sharp pixels
again (RAYSCRL spec §4.7). Their
consumers pass `picture_pixels` the level in the art's own texels (the footprint times
`picture_art_scale`), so art is filtered at its true level rather than at level 0.

**Update (2026-12-02).** BEGLOGO's title and JPLOGO's painting ship as learned art too
(`beglogo.png`, `jplogo.png`; LOGOS ruling LG-A1), so §4.1's BEGLOGO and §4.2's jelly draw the
art filtered and are sharp pixels only without it. The jelly raises its art level with its own
minification and keeps art samples off column 69 (LOGOS spec §4.2). The pictures still drawn as
sharp pixels in the shipped look are ENDLOGO's in classic only (its smooth is the nuts),
RAYSCRL's sword, CRED's index pictures where a still has no art, and PANICEND's and TECHNO's
troll without its art; see `assets/art/README.md` for what ships.

## 3. `Enhanced` and `Enhancer`

The enhancer stops enhancing. What is left is what C+ needs: the palette-decoded picture at its
own size in linear light, with its mip chain, re-run whenever a palette changes.

### 3.1 What a run is

One render pass into level 0, then the existing mip passes:

    out(x, y) = (srgb_decode(palette[index(x, y)].rgb / 63) · (cutout ? mask : 1), mask)

`mask` is 1 or 0 from the `MaskRule` (`None`: 1). Then levels 1.. by the existing 2×2 box
(`fs_down`, folding an odd edge in, equal to `mips::mip_chain`). For a 320×400 picture that is
1 + 8 small passes (a 320×400 decode, eight mips) instead of 2 + 10 with a 1280×1600 target, so
the per-tick re-runs (BEGLOGO's and
ENDLOGO's fades, TECHNO's flash, PANICEND's fade, MNTSCRL every tick, PAM every 4 ticks) get
cheaper.

### 3.2 The API after the change

```rust
pub struct Enhancer { /* the decode pipeline, the mip pipeline, their layouts */ }
impl Enhancer {
    pub fn new(gpu: &Gpu) -> Enhancer;
    /// Decodes `input` through `palette` into `out`'s level 0 (linear light; times the mask when
    /// `input.cutout`; alpha the mask), then `mips`. `out` must be `Enhanced::new` of `input.size`.
    pub fn run(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, input: &Input, palette: &Palette, out: &Enhanced);
    pub fn mips(&self, enc: &mut wgpu::CommandEncoder, out: &Enhanced);
}
pub struct Input<'a> { pub index: &'a wgpu::TextureView, pub size: (u32, u32), pub mask: MaskRule, pub cutout: bool }
pub enum MaskRule { None, Green, IndexAtLeast(u8), IndexIsNot(u8) }
impl Enhanced {
    pub fn new(gpu: &Gpu, picture: (u32, u32)) -> Enhanced;   // was (gpu, picture, scale): scale is 1
    pub fn target(gpu: &Gpu, size: (u32, u32)) -> Enhanced;   // unchanged
    pub fn from_art(gpu: &Gpu, png: &[u8], picture: (u32, u32), alpha: bool) -> anyhow::Result<Enhanced>; // unchanged
    pub fn view(&self) -> &wgpu::TextureView;
    pub fn level_view(&self, level: u32) -> &wgpu::TextureView;
    pub fn texture(&self) -> &wgpu::Texture;
    pub fn picture(&self) -> (u32, u32);
    pub fn size(&self) -> (u32, u32);
    pub fn scale(&self) -> u32;        // 1, or the art's multiple
    pub fn mip_levels(&self) -> u32;
    pub fn lod_bias(&self) -> f32;     // log2(scale)
}
pub use palette::Palette;              // unchanged
pub mod art; pub mod mips;             // unchanged
pub fn validate_art(..); pub struct ArtImage; // unchanged
pub const WGSL: &str;                  // picture_sample, picture_lod, and §2.2's five functions
pub fn with_wgsl(shader: &str) -> String;
```

The type names stay (`Enhancer`, `Enhanced`), although they now only decode: renaming them would
touch nine crates for no behaviour (ruling SP9).

### 3.3 What is deleted

- `enhance.wgsl`'s `fs_classify`, `fs_upscale`, `smooth_at`, `catmull_rom`, the xBR functions
  (`eq`, `neq`, `differ`, `Hood`, `hood_at`, `corner_cut`, `xbr_corner`, `xbr_edge`), `dist`,
  `encoded_at`'s use for distance, the eight `override` constants, group 1 (`s_tex`, `e_tex`,
  `lin_clamp`) and the Hyllian MIT notice (nothing of xBR remains). The file becomes
  `decode.wgsl`: `vs_full`, the index and mask helpers, `fs_decode`, `taps`, `fs_down`.
- `srr_picture::tuning`, `Tuning`, `Enhancer::with_tuning`.
- `Enhanced`'s scratch (`Scratch`, `S`, `E`), `edge_texture`, `deband_texture`, and the `scale`
  argument of `Enhanced::new`.
- In `tests/enhancer.rs`, every test of `E`, `S`, de-banding, the xBR fill and tuning; the tests of masks, mips, palettes, purity of two runs and the run budget
  stay, on the decode.
- `tools/picture-review`'s `--tuning` and its `edge` dump (§4.12).

### 3.4 The order the change is made in

The sampler lands first and nothing uses it. In the same first step `Enhancer::run` learns to
decode when the `Enhanced` was made at scale 1, beside the still-living xBR path for scale 4. Each
effect then switches, in one commit, from "scale 4 + `picture_sample`" to "scale 1 +
`picture_pixels`", so every step ends green and each effect's goldens move once. When all have
switched, the xBR path has no caller and is deleted, and `Enhanced::new` loses its `scale`.

## 4. Per-effect changes

Everywhere: the effect's `Enhanced` is made at scale 1; its `lod` stays what it computes today
(`log2(scale() × source pixels per output pixel)`, at least 0; with scale 1 that is the source
level of detail); the shader calls `picture_pixels` with the picture's size and a footprint. The
art branch in each effect's Rust (`art::lookup` → `from_art`, the art fades) is untouched.

LOGOS, TECHNO and PANICEND compute that `lod` from the row axis alone (`view.y / 0.6`; logos
`pass.rs:136`, techno `:132`, panicend `:126`). Rows are the denser axis of a 320×400 picture
under an isotropic fit (0.6 units a row against 1 a column), so this *is* §2.3's denser axis, by
the fit and not by a `max`. The Rust stays as it is and each of the three gets a comment saying so
(CRED, whose rows are the sparser axis, already takes the `max`, `pass.rs:946`).

| consumer | texture | size | footprint | sampler |
|---|---|---|---|---|
| LOGOS picture (BEGLOGO, ENDLOGO) | whole picture | 320×400 | analytic `(view.x, view.y/0.6)` | clamp |
| LOGOS jelly (JPLOGO) | whole picture | 320×400 | derivatives of the jelly map, a quarter per sub-sample | clamp |
| TECHNO troll | troll | 320×400 | analytic `(troll_view.x, troll_view.y/0.6)` | clamp |
| PANICEND troll | troll | 320×400 | analytic `(view.x, view.y/0.6 · squeeze)` | clamp |
| CRED | 21 screens, premultiplied | 160×100 | analytic `(view.x, view.y/1.2)` | clamp |
| LNS&ZOOM face | face | 320×200 | analytic outside the ball, derivatives through it | clamp |
| LNS&ZOOM rotpic | `rotpic` | 256×256 | analytic from `(XA, YA)` | repeat |
| MNTSCRL | HILLBACK (B, L) and the sky level b̃ | 320×200 | analytic `(view.x, view.y/1.2)` | mirror |
| landscape (ALKU, U2A, PAM's hold and base) | canvas | 640×950 | from the view's `lod` (isotropic) | mirror u, clamp v |
| PAM frames | two slots and the background | 320×200 | analytic, over each layer's scale | clamp |

### 4.1 LOGOS: BEGLOGO, ENDLOGO (`logos.wgsl:105`)

`picture_mode`: `picture_pixels(picture_tex, picture_sampler, s / PICTURE_SIZE, fw, u.fade.w,
PICTURE_SIZE)` with `fw = vec2(u.view.x, u.view.y / ROW_UNITS)`. Outside the picture the background
colour as now (BL3). The art fade (`u.size.zw`) is unchanged. `pass.rs`: `SCALE` 4 → 1.

### 4.2 LOGOS: JPLOGO's jelly (`logos.wgsl:176`)

The strip position becomes a function defined for every fragment:

```wgsl
// The strip position (column, row) the jelly shows at output position p. Defined for every p; the
// caller tests the silhouette.
fn jelly_coord(p: vec2<f32>) -> vec2<f32> {
    let r = units(p);
    let v = (r.y / ROW_UNITS - u.jelly.x) * 400.0 / max(u.jelly.y - u.jelly.x, 1e-3);
    let a = jelly_width(v);
    return vec2<f32>((r.x - CENTRE_X) * STRIP_BYTES / max(a + 1.0, 1e-3) + 0.5 * STRIP_BYTES, v);
}
```

(the same `col` and `v` `jelly_sample` computes today wherever it draws: inside the silhouette
`y2 > y1` and `a + 1 > 0`, far above the two floors. The floors only keep the value, and so its
derivative, finite on the rows outside `y1..y2` and in an extreme squash, now that it is evaluated
for every fragment.) `jelly_smooth` starts, before its loop, with

```wgsl
let f = picture_footprint(jelly_coord(p));                              // the whole pixel's
let fw = 0.25 * f;                                                      // one sub-sample's
let lod = picture_pixels_lod(picture_tex, f, u.fade.w, PICTURE_SIZE);   // §2.3
```

and passes `fw` and `lod` to its four `jelly_sample(p + rgss[i], fw, lod)` calls, which sample with
`picture_pixels`.

**The quarter (ruling SP8).** The four rotated-grid offsets project onto each axis at −0.375,
−0.125, 0.125 and 0.375 of a pixel: evenly, 0.25 apart. Sub-boxes a quarter of the pixel's
footprint wide therefore tile the pixel exactly on an axis-aligned edge, and the strip's edges are
near axis-aligned (rows are horizontal, columns bend only with the jelly's width): the four
together are the one-pixel box, a ramp of 1.0 pixel. Half the footprint would give a 1.25-pixel
trapezoid and the whole footprint about 1.6. The tie-break is the 4K look:
if a strongly slanted column edge shows steps at 0.25, 0.5 is the fallback, recorded as a ruling.

**The strip's left edge.** A sharp box at `col < fw.x / 2` would reach whole-picture column 69,
left of the strip, through the clamp sampler's neighbour (as the Catmull-Rom taps do today). The
sample position is clamped to `max(col, 0.5 * min(fw.x, 1.0))` (the footprint stays unclamped, §2.4
rule 4), so the first strip column is its own colour up to the silhouette, whose edge the rotated
grid anti-aliases as now. The silhouette, the border column and the JL-M2 backdrop are unchanged.

### 4.3 TECHNO (`techno.wgsl:295`, `:298`)

Both samples (the picture, and TC6's clamped column) become `picture_pixels(troll_tex,
troll_sampler, · / size, fw, lod, size)` with `fw = vec2(u.troll_view.x, u.troll_view.y / 0.6)`. The
clamped sample sits on a pixel centre in x (§2.4 rule 4). The art flash branch (`u.misc.w`) is
unchanged. `pass.rs`: `SCALE` 4 → 1.

> Amended 2026-11-19, at the reviewer's note "Leave the black border on the image": TC6's clamped column is gone. Smooth draws the painting
> whole, its edge by `picture_cover`, on its stage (TECHNO's spec §4.6); PANICEND's band squeezes
> that frame (its spec §4.3).

### 4.4 PANICEND (`panicend.wgsl:101`, and `boxed`)

- `bicubic(s, lod)` becomes `troll_at(s, fw, lod)` and samples with `picture_pixels`; in `band`,
  `fw = vec2(dx, dy * scale)` (`scale = R/H ≥ 1`, the squeeze's source rows per row) and `lod` as
  now: `max(u.phase.z + log2(max(scale, 1)), 0)`, where the base level `u.phase.z` is **unclamped**
  in `pass.rs` (`:122`–`:128`) and must stay so. At scale 1 the base is `log2` of the rows per
  output pixel, negative when magnified (`log2(1/5.4)` at 4K), so the troll stays sharp until the
  squeeze really minifies its rows (`R/H > 5.4` at 4K), not from `R/H = 1`. The box mix `m`
  reaches 1 at `R/H = 4`, so at 4K the troll never enters the hand-over before `boxed` has taken
  over, and its columns agree with `boxed`'s sharp columns right through the cross-fade. In a
  smaller window the hand-over does start during the squeeze (at 1080p `lod` is about 0.57 at
  `R/H = 4`, with columns still 4.5 pixels wide): there the Catmull-Rom share briefly softens
  columns that `boxed` then draws sharp again. It is transient and partly masked by the `m` mix;
  it is listed for the reviewer's hand check (§6.5), and the fix if it shows is to floor `troll_at`'s
  level by the column axis, or to mix by `log2(dx)` as `boxed` does.
- `boxed` (the box-averaged band the squeeze mixes into from `R/H > 2`) interpolates its columns
  with Catmull-Rom today. At 4K a column is 9 pixels wide, so the band would turn from crisp
  columns to bicubic ones as it collapses. Its columns get the same rule on the one axis:
  `let e = picture_edge(x, dx); sharp = mix(box_column(i32(e.x), a, b), box_column(i32(e.x) + 1, a,
  b), e.y)`, mixed with today's four-column Catmull-Rom by `k = max(clamp(log2(dx), 0, 1),
  u.phase.w)`: sharp while a column is at least a pixel wide, today's result when columns are
  minified, and today's result always with replacement art (ruling SP7). Rows stay the exact box
  average, with today's floor of one source row (`half_rows ≥ 0.5`). While rows are still
  magnified (at 4K, `R/H < 5.4`) the `m` mix therefore fades crisp rows into a one-source-row box,
  a ramp of up to 2.7 pixels, for a couple of ticks. That is left as it is (§11); lowering the
  floor to `0.5 * dy * scale` when the troll is not art is the fix if the hand check wants one.
- The hand-off test (`smooth_starts_where_techno_ends`, `panicend_golden.rs:222`) must keep
  passing: both parts sample the same texture with the same footprint and `lod`. It renders
  `TechnoPass` and `PanicendPass` side by side, so it only holds when both have switched: with
  TECHNO on the 1× pixels and PANICEND still on mips of the 4× xBR and de-banded troll, band edges
  sit about half a palette step apart. TECHNO and PANICEND therefore switch in one code commit and
  one goldens commit.
- `pass.rs`: `SCALE` 4 → 1.

### 4.5 CRED (`credscrl.wgsl:183`)

`picture_filtered(s)` becomes `picture_at(s)`: `picture_pixels(picture_tex, picture_sampler, s /
size, vec2(u.view.x, u.view.y / ROW_UNITS), u.glyph.z, size)`, `size = (160, 100)`. Premultiplied
(§2.5); the slide's analytic rectangle coverage, the backdrop and the caption are unchanged.
`pass.rs`: `Enhanced::new(gpu, size, 4)` → scale 1.

### 4.6 LNS&ZOOM: the face (`lnszoom.wgsl:102`)

`face(q, fw, lod)` samples with `picture_pixels(picture, picture_sampler, c / size, fw, lod, size)`,
`size = (320, 200)`. The clamp to the painted bounds stays (§2.4 rule 4), and so does the early
return where the wipe's `mask <= 0`: `picture_pixels` takes no derivatives itself.

> Amended 2026-11-19, at the reviewer's note "Leave the black border on the image": the clamp to the painted bounds is gone. Smooth shows
> the picture whole, with its black border (LNS&ZOOM's spec §4.7).

`lens(r)` is restructured so the refracted position exists for every fragment:

```wgsl
// The face position seen through the ball at reference position r. Outside the ball the rim's
// (the position is clamped to it), so it is continuous across the screen.
fn lens_at(r: vec2<f32>) -> vec2<f32>   // today's rc, dir, entry, refract, exit, hit: returns (at.x, at.y / ROW)

fn lens(r: vec2<f32>) -> vec3<f32> {
    let direct = vec2<f32>(r.x, r.y / ROW);
    let fw_direct = vec2<f32>(u.misc.z, u.misc.z / ROW);
    let through = lens_at(r);
    let fw_through = picture_footprint(through);   // before the cover branches
    let lod_through = picture_pixels_lod(picture, fw_through, u.s.b.w, vec2<f32>(320.0, 200.0));
    ...                                            // as today, with face(direct, fw_direct, u.s.b.w)
                                                   // and face(through, fw_through, lod_through)
}
```

`lens_at` has **no early return and no branch on the fragment**: today's `if (cover <= 0.0)
{ return face(..); }` moves below the two lines above, and `picture_footprint` is taken of the
face-space value `(at.x, at.y / ROW)`. `rc = min(rho, RADIUS - 1e-3)` is what makes the map
continuous outside the ball (the rim's value, constant along a ray), so the derivative is defined
everywhere. The tint, glint and Fresnel terms keep using the same intermediate values (`lens_at`
may return them in a struct).

Near the rim the map compresses without bound. The footprint passes 1 there and
`picture_pixels_lod` raises the level with it, so the rim hands over to the mips instead of being
unfiltered bilinear at level 0 that crawls as the ball moves; the magnified middle of the ball is
unchanged (the log is negative). `pass.rs`: `FACE_SCALE` 4 → 1.

### 4.7 LNS&ZOOM: rotpic (`lnszoom.wgsl:154`)

`rotpic` is already a 1× `Rgba16Float` texture with CPU mips (`upload_mips(rotpic_linear())`); it
never went through the enhancer and has no art slot. Only the shader changes:

```wgsl
let p = u.misc.z;                        // units an output pixel
let q = ASPECT / ROW;                    // the row step over the column step
let fw = (p / 2048.0) * vec2<f32>(length(vec2<f32>(k.w, k.z * q)), length(vec2<f32>(k.z, k.w * q)));
let size = vec2<f32>(256.0);
let c = encode6(picture_pixels(rotpic, rotpic_sampler, wrapped / 256.0, fw, u.s.c.z, size).rgb);
```

That is `picture_footprint_of` of the affine map's two columns: per output pixel in x the source
position moves `(p/2)·(k.w, −k.z)/1024`, in y `(p/(2·ROW))·ASPECT·(k.z, k.w)/1024`. The sampler is
`Repeat`, so the wrap is an ordinary edge (§2.4 rule 3). `lod_rot` is unchanged (it ignores `q`,
about 0.9993, which is harmless): zoomed in, crisp rotated blocks; zoomed out past two source
pixels a pixel, today's filtered tiling.

### 4.8 MNTSCRL (`mntscrl.wgsl:277`)

Smooth's branch of `picture_at(pos, lod)`:

```wgsl
let fw = vec2<f32>(u.view.x, u.view.y / ROW);
let l = max(lod, log2(max(fw.x, fw.y)));
out.bl = picture_pixels(picture, mirror, pos / PIC, fw, l, PIC);
out.sky = picture_pixels(sky_tex, mirror, pos / PIC, fw, l, PIC).r;
```

Three changes in one:

- **The level fix.** `lod + 2.0` (level 2 of the 4× enhancer output) becomes the level in the
  1× texture's own chain; `pass.rs` makes the `Enhanced` at scale 1.
- **The view's own level.** MNTSCRL never had one: `lod` is only the extension's blur
  (`log2(1 + d/8)`, 0 inside the frame), so a window narrower than the picture sampled level 0
  unfiltered. `l` adds `log2` of the footprint, so MNTSCRL too hands over to the mip-mapped
  picture when minified (ruling SP6).
- **The sky level is sharp too.** Letters are coloured `ramp(b̃ + f̃)`, the original's
  `index + f`. `b̃` is the pixel's own index on sky pixels, so sampling it with the same rule makes
  a letter's shading follow the same pixel blocks as the sky behind it.

Inside the frame the picture is crisp; outside, the mirrored extension (MS-M3) hands over to the
blur within the first 8 reference units. Classic's branch (`picture_cr`, `sky_cr`, its own chain)
is untouched, as are the letters.

### 4.9 The landscape canvas (ALKU, U2A, PAM)

> **Reversed for the landscape (2026-11-19; the reviewer's note of 2026-11-18, "Landscape
> background is too blocky.").** The canvas is no longer drawn as sharp pixels:
> `landscape_canvas_at(pos, lod)` is `picture_sample` (de-ringed Catmull-Rom with mips) at every
> magnification, for the 1× canvas and the 2× art canvas alike, and the ground keeps its level and
> blur floor (`LANDSCAPE_GROUND_BLUR`) but loses its footprint, which only the sharp rule used
> (SP14 is void). PAM's delta samples its background page the same way (`picture_sample`), so
> `base − b` inside the mask stays a smooth difference. Its frames are filtered too (§4.10's note). The canvas stays 1×:
> a 2× canvas of the same pixels would filter to the same picture. The text below is the design as
> it was built; read `picture_pixels` there as `picture_sample` and ignore `fw`/`fwg`. The
> reason: a band texel is 12 × 14.4 px at 4K, and the band's sharp blocks read as a mosaic where
> the filtered band reads as the painted landscape.

**The canvas becomes 1×**: 640 × 950, sky rows from the star indices one to one, the band the
palette-decoded panorama, the ground rows the band's rows mirrored (`canvas::ground_source_row`) at
the per-row gains. It is composed on the GPU by the same one pass as today (§8) and
`Enhancer::mips` builds its chain. Every texel of it is an original (or star-field, or gained
ground) pixel, so the canvas goes through `picture_pixels` with `size = (640, 950)` like any other
picture. A 2× canvas of doubled pixels with a sampler that reads level 1 was the alternative; it
needs a level argument on the shared sampler, four times the memory and a ground whose blur floor
counts the wrong levels, for no gain.

**With `hoi` replacement art the canvas stays 2×** (1280 × 1900), composed from the art's 2× level
exactly as today, and is filtered: `picture_pixels` sees a texture that is not 640 × 950. The
compose shader and the Rust side take the scale from the band they are given (1 or 2).

- `canvas.wgsl`: `let s = i32(textureDimensions(canvas_band, 0).x) / 640;` then sky cell
  `(x / s, y / s)`, sky rows `400·s`, band rows `150·s`, the ground's source row mirrored between
  `150·s − 1` and `122·s`, gain `canvas_gains[g / s]`. At `s = 2` this is today's shader.
- `canvas.rs`: `SCALE` becomes `ART_SCALE` (2: the canvas's scale when the band is art);
  `ground_source_row_2x(g2)` becomes `ground_source_row_at(g, scale)`, equal to
  `ground_source_row` at 1 and to today's function at 2.
- `gpu.rs`: the band is `from_art` (then read at the level that is 2× the panorama, as today) or
  `Enhanced::new` at scale 1 + `run` (read at level 0); the canvas is `Enhanced::target` of
  `s × (640, 950)`. `LandscapeGpu::new` splits into the art lookup and
  `LandscapeGpu::with_band(gpu, panorama, canvas, band)` (`#[doc(hidden)] pub`), so a test can
  build the 2× canvas from a synthetic 2× band and hold the art path to its present behaviour.
- `landscape::canvas_lod(xform, width)` becomes `log2(units per output pixel)`, **in 1× levels and
  not clamped** (negative when magnified). The three callers (ALKU, U2A, PAM) are unchanged; their
  shaders keep passing it to `landscape_view`. `lod_for` is unchanged.
- `landscape.wgsl`:

```wgsl
// log2 of the canvas's scale over the panorama's 640 columns: 0 (the original pixels) or 1
// (replacement art, 2×).
fn landscape_canvas_bias() -> f32 {
    return log2(f32(textureDimensions(landscape_canvas, 0).x) / f32(LANDSCAPE_WIDTH));
}

// The canvas at canvas position `pos` (1× pixels) for a footprint `fw` (1× pixels) at `lod` (the
// canvas's own levels).
fn landscape_canvas_at(pos: vec2<f32>, fw: vec2<f32>, lod: f32) -> vec3<f32> {
    let size = vec2<f32>(f32(LANDSCAPE_WIDTH), LANDSCAPE_CANVAS_ROWS);
    return picture_pixels(landscape_canvas, landscape_canvas_sampler, pos / size, fw, lod, size).rgb;
}

fn landscape_smooth(X: f32, Y: f32, lod: f32, centre: f32) -> vec3<f32> {
    let px = exp2(lod);                          // 1× columns per output pixel (the view is isotropic)
    let fw = vec2<f32>(px, px / 1.2);            // a row is 1.2 units
    let own = max(lod + landscape_canvas_bias(), 0.0);
    ...
    if (Y <= edge) {
        c = landscape_canvas_at(vec2<f32>(X, Y + LANDSCAPE_EXTEND), fw, own);
    } else {
        ...                                      // s, rho, g, xs, magnified as today
        let l = max(own - magnified, LANDSCAPE_GROUND_BLUR * magnified);
        // The ground's own footprint: xs moves with Y too (the columns fan out from `centre`).
        let shear = (X - centre) * rho / (1.2 * LANDSCAPE_GROUND_DEPTH);
        let fwg = vec2<f32>(fw.x * rho * length(vec2<f32>(1.0, shear)), fw.y * rho);
        c = landscape_canvas_at(vec2<f32>(xs, edge + g + LANDSCAPE_EXTEND), fwg, l);
    }
```

  `lod` (the argument) is now `canvas_lod`'s: 1× levels, unclamped. The footprint comes from it
  because the landscape's view is isotropic by construction (`fit_inside`), so `exp2(lod)` *is* the
  units per output pixel; that keeps `landscape_view`'s signature and its three callers as they
  are. With art `own` is today's `canvas_lod` exactly and everything is filtered as today.
- **The sky, the stars and the band are sharp pixels.** A star is one canvas pixel, 12 × 14.4
  output pixels at 4K; under ALKU's sub-pixel pan its edges move continuously and its integral is
  constant (§2.3).
- **The ground stays filtered, with its blur floor (ruling AK-M2).** It goes through the same call
  with its own level `l`, so the hand-over does the joining: at the band's edge `rho = 1`,
  `l = own`, and the ground is exactly the band's continuation (AK-M2: "the band runs on into the
  ground with no line"); `l` then rises with `LANDSCAPE_GROUND_BLUR · magnified` and from `l = 1`
  (at 4K, 60 rows below the edge) the ground is `picture_sample` alone, as now. Calling
  `picture_sample` directly for the ground would put a line across the screen at the band's edge
  where crisp blocks turn into bicubic ones. The floor counts the canvas's own levels: 1× levels on
  the 1× canvas (the original AK-M2 tuning), 2× levels with art (today's).
- **The ground's footprint includes its shear**, which is not small. `xs = centre + (X − centre)·rho`
  with `rho = 1/(1 + s/60)`, so `∂xs/∂Y = −(X − centre)·rho²/60`: at the top of the ground, 160
  columns from the centre (the edge of a 4:3 view; a 16:9 view reaches 213), a column moves 2.67
  columns per band row. Per output pixel (`px` units across, `px/1.2` band rows down) the x
  gradient is `px·rho·(1, −(X − centre)·rho/72)`, whose length is `fw.x·rho·√(1 + shear²)`: about
  2.4 times `fw.x·rho` there. `fw·rho` alone would give those fanned-out column edges a ramp of
  about 0.4 pixel exactly where the ground is still mostly sharp (`l < 1`: the first 60 rows at
  4K, on screen in any window taller than 16:9), and they would stair-step and crawl under ALKU's
  pan. `fwg` is the exact analytic footprint (§2.3 "Rotation and shear": gradient length). Its y
  component is already right: `g` depends on `Y` only and `dg/ds = rho`. At `s = 0`, `X = centre`
  it is `fw`. Off the centre column the footprint steps at the band's edge because the column
  edges themselves kink there (vertical in the band, fanned in the ground): the sample position
  and the level are continuous across the edge, so interiors join with no line, and each side's
  ramp is one pixel across its own edge. Where the sheared footprint passes one column (far from
  the centre in windows under about a pixel per column) that axis is bilinear under the level
  `l`; the footprint is deliberately not folded into `l`, which would put a step in the level
  along the band's edge.
- PAM's and U2A's use of the canvas needs no change beyond the above.

### 4.10 PAM frames (`pam.wgsl:90`–`:94`)

> **Reversed for PAM (2026-11-19; the reviewer's note of 2026-11-19, "Explosion effect is very
> pixelated.").** `pam_delta(slot, p)` samples its slot and the background page with
> `picture_sample(·, landscape_linear_clamp, uv, u.lod)` at every tick, key frames and in-betweens
> alike; the footprint `fw` is gone. There is no block grid, so the grid ghost below is void, and
> no pulse. The text below is the design as it was built for sharp pixels.

`pam_delta(slot, p, fw)` samples its slot and the background with `picture_pixels(·,
landscape_linear_clamp, uv, fw, u.lod, size)`, `size = (320, 200)`. In `pam_smooth`:

```wgsl
let px = 2.0 / (abs(u.xform.x) * u.misc.x);     // units an output pixel
let fw = vec2<f32>(px, px / 1.2);
... pam_delta(u.slots.x, PAM_CENTRE + (p - PAM_CENTRE) / u.scales.xy, fw / u.scales.xy)
... pam_delta(u.slots.y, PAM_CENTRE + (p - PAM_CENTRE) / u.scales.zw, fw / u.scales.zw)
```

A layer scaled up by `s` has `1/s` of the footprint. The composite
`base + Σ w_j · s_j.a · (s_j.rgb − b.rgb)` (§8) is unchanged; frame and background are
sampled at the same position with the same footprint, so the difference is exactly zero wherever
the frame is the background. `pass.rs`: `ENHANCE_SCALE` 4 → 1 (the two slots and the background);
a slot's re-run every 4 ticks is now a 320×200 decode. The `U.lod` comment in `pam.wgsl` ("in the
4× pictures' levels") and `pam_delta`'s doc comment change with the code, in the same commit.

Two looks change character and are judged on a 4K frame before the goldens are blessed, then by
the reviewer (§6.5):

- **The ghost.** `docs/superpowers/rulings/2026-11-02-pam.md` records a faint landscape ghost
  inside the cloud on in-betweens. The result is `base(p) + s.a·(s(p′) − b(p′))`, the base on the
  unwarped grid and `b` on the warped one (`scales` ≠ 1 between key frames). With sharp blocks
  `base(p) − b(p′)` is no longer a small smooth difference: it is full-contrast slivers along
  every background block edge inside the mask, and two pixel grids at different scales
  cross-fading. If that grid ghost shows midway between two key frames, the least invasive fix is
  to sample the delta's `s` and `b` filtered (`picture_sample`) while a layer's scale differs from
  1, with a weight continuous in the scale so nothing steps at a key frame, recorded as a ruling.
- **The mask edge.** `s.a·(s.rgb − b.rgb)` multiplies two values that both ramp across a mask
  edge, so the edge's ramp is squared (it was before too, under a wider filter). Left as it is.

### 4.11 Not changed

Classic, in every effect. Fonts and glyph passes. The JL-M2 and CR-M1 backdrops (blurred on
purpose). PANICEND's box average in y. MNTSCRL's letters and surface pass. RAYSCRL's and GLENZ's
classic-only pictures. (RAYSCRL's strip, the sword, adopted `picture_pixels` later, on 2026-11-19: RAYSCRL spec
§4.7.)

### 4.12 `tools/picture-review`

It stays a workspace member and keeps its two uses: the 1× dumps (`src/`, which
`assets/art/README.md`'s recipe names) and a look at the result without running the demo. It
writes, per picture: `src/` (1×), `bicubic/` (the CPU Catmull-Rom, today's `before`) and `sharp/`
(the picture through the real `picture_pixels` in a small render pass), `pairs/` and `crops/` of
the two side by side. `--mag M` (default 9, fractional allowed) is output pixels per source
column; a source's rows are `M × aspect` tall, `aspect` 0.6 for the 320×400 pictures and 1.2 for
the rest, so the default is the 4K 16:9 geometry of the logos. `--tuning` and `edge/` go.

## 5. The art slot

Unchanged in behaviour and not extended:

- `assets/art/` stays empty (superseded: it holds the shipped art, §2.6); `build.rs`, `art::lookup`, `art::names`, `art::expected_size`,
  `art::allowed_scales`, `validate_art`, `Enhanced::from_art` and the folder test are untouched.
- An effect with art present makes the same texture it makes today, computes the same `lod` from
  its `scale()`, applies the same art fade or flash, and `picture_pixels` returns `picture_sample`
  for it (§2.6). `hoi` art makes the same 2× canvas (§4.9).
- MNTSCRL and PAM still have no slot: their palettes change every tick, and the enhancer's design
  gave them none. (MNTSCRL has had one since 2026-11-20, §2.6; PAM's landscape draws the `hoi`
  files since 2026-11-28, `assets/art/README.md`.)
- `assets/art/README.md` changes one sentence: without a file a picture is "drawn from its original
  pixels" rather than "through the enhancer".

## 6. Testing

### 6.1 The sampler (`crates/srr-picture/tests/pixels.rs`, GPU, skipped without an adapter unless `SRR_REQUIRE_GPU=1`)

A probe pipeline as `tests/enhanced.rs`'s, rendering into an `Rgba16Float` target read back with
`read_f16`, over small synthetic textures uploaded with their CPU mip chain. Tolerances are 1/128
of the contrast where a bilinear weight is involved (8-bit weights), 1/1024 otherwise.

- **Integer magnification is exact blocks.** An 8×4 checker of two colours at 4× and at 3× (target
  32×16 and 24×12, `uv = p / target`, `fw = 1/m`): every output pixel equals its source pixel. (At
  3×, 1/3 is not exact in `f32`: a footprint's edge can land a rounding error short of a pixel
  boundary, `a` is then 0.9999998, and an adapter that truncates its 8-bit bilinear weight is off
  by 1/256 of the contrast. That bound is allowed at 3× only, with the measured error reported.)
- **The ramp is one pixel.** A vertical two-colour edge at 5.4× and at 9× by 5.4×: in every output
  row at most one pixel is neither colour, and its value is its analytic coverage. The same for a
  horizontal edge.
- **A sub-pixel shift moves the edge continuously.** The same edge shifted by 0, ⅛, … ⅞ output
  pixels: the mixed pixel's value changes by equal steps, monotonically, and the row's sum changes
  linearly.
- **A star keeps its light.** One bright pixel on black at 1×, 1.5× and 5.4×, shifted in eighths of
  an output pixel in x and in y: the image's sum is `m_x · m_y ·` the star within 1 %, at every
  shift.
- **Magnification 1 is bilinear.** `fw = 1`, `lod = 0`: equals `textureSampleLevel(t, s, uv, 0)` at
  positions off the pixel centres.
- **Minified is the filtered path.** For `lod` 1, 1.7 and 3: `picture_pixels` equals
  `picture_sample` exactly (same code); for `lod` 0.5 it equals the half mix of the `lod` 0 result
  and `picture_sample(…, 0.5)`.
- **Rotation.** A checker under a 30° rotation at 6×, footprint from `picture_footprint_of` of the
  map: every output pixel farther than one pixel from a block edge is its block's colour; and
  `picture_footprint` (hardware derivatives of the same position) equals the analytic footprint
  within 1 %.
- **Wrap.** With a `Repeat` sampler, a row sampled from −2 to +2 source pixels across the texture's
  end shows the edge between the last and the first column with the same one-pixel ramp as an
  interior edge, with the analytic footprint and with `picture_footprint` of the unwrapped position.
  With `ClampToEdge`, positions past the end are the border pixel.
- **Cut-outs.** A premultiplied two-pixel texture (opaque colour beside transparent): the mixed
  pixel is `(coverage · colour, coverage)`.
- **Art stays filtered.** A 2× `from_art` texture sampled with `size` = the picture: equals
  `picture_sample` at `lod` 0 and 1.5.
- **A zero footprint** samples the pixel under the position without NaN.
- **The curved-map level.** `picture_pixels_lod` returns `lod` for a footprint of at most 1 and
  for a zero footprint, `log2` of the larger axis when that is more, and `lod` whatever the
  footprint for a texture larger than `size` (art).
- **Purity.** Two renders of the same probe are byte-identical.

### 6.2 The decode (`crates/srr-picture/tests/decode.rs`)

- a patterned picture (ramp, checker, stair, single dots) decodes to its palette colours texel for
  texel within 1/1024: nothing is smoothed and nothing is filled;
- each `MaskRule` with `cutout` true and false: rgb and α as §3.1;
- a fractional (f32) palette; two runs in one encoder keep their palettes; the mips equal the CPU
  chain, odd sizes included; the run budget (the existing gate, now far inside it).

### 6.3 Each effect

**The interior rule.** For a view with footprint `(fx, fy)`, an output pixel at source position
`(sx, sy)` is *interior* when `fract(sx)` lies in `[fx/2 + 0.02, 1 − fx/2 − 0.02]` and `fract(sy)`
likewise: its footprint lies inside one source pixel, so smooth must show that pixel's own colour.
Each adopting effect gets one test at a magnified size (1280×960 or 1600×1200, so pixels are not
square and not integer where the picture's are not) asserting, for every interior output pixel of
the picture's area, the palette colour of the source pixel within 2/255, and that at least 10 % of
the area was interior. The expected colour is the CPU's (the picture's index through the palette
the smooth frame is drawn with); classic's frame stands in only where classic provably shows the
same palette at that tick. The test is written first and fails on the enhancer's output. The
interior tests are in each effect's golden test file.

**Motion, on the real path.** The sampler's motion tests (§6.1) are synthetic. One landscape probe
pins the no-shimmer claim for the stars through `landscape_smooth` itself: a patch of the star
field at `lod = −2`, panned in eight steps of ⅛ output pixel; the image's sum stays constant within
1 % and no pixel changes by more than ⅛ of the contrast (plus tolerance) in a step.

**The ground.** Besides the join at the band's edge (compared where the two footprints agree:
near the centre column) and the deep ground being the filtered picture alone, one probe row just
below the edge, far from the centre column, asserts the sheared footprint of §4.9: interior
pixels are their block's colour and a column edge is mixed over more than one pixel of the row,
not hard.

*(2026-11-19: the landscape is filtered and its stars are procedural points. The
star probe now pans one of those points by ⅛ px steps at 1:1 and at 4K and holds its light within
1 %; the sheared-footprint row is removed with the footprint.)*

Every existing test of each effect keeps passing; where one encodes the enhancer (LNS&ZOOM's
"12/255: one de-banding step") it is tightened, not loosened. The no-bars tests, the purity tests,
PANICEND's hand-off from TECHNO and PAM's hold against U2A stay.

### 6.4 Classic

Every classic byte-identity test passes unchanged, and no `*-classic-*` golden changes by a byte.

### 6.5 Checks by eye

The Windows build, smooth, at 4K and at an odd window size: all nine pictures; ALKU's pan (stars)
and MNTSCRL's scroll in motion; the rotozoomer zooming through the hand-over; PANICEND's squeeze;
the lens crossing the face.

Looks left to the reviewer's judgement (the rulings file lists them under that heading):

- JPLOGO's jelly edges at the quarter footprint (SP8; 0.5 is the fallback).
- The lens's rim and a squashed jelly handing over to the mips (SP13).
- PANICEND below 4K: columns soften briefly during the squeeze before `boxed` sharpens them
  again (§4.4); and at 4K the rows fade through a one-source-row box for a couple of ticks.
- PAM in-betweens: the grid ghost inside the cloud, and the squared ramp on the mask's edge
  (§4.10).
- The 320×400 pictures in windows 200 to 400 pixels tall: columns soften with the rows (SP12).
- The ground's first rows off the centre column: fanned column edges, one pixel across (§4.9).

## 7. Golden policy

- `*-classic-*` goldens must not change. After every bless, `git status --porcelain tests/golden`
  lists no classic file; if it does, stop: classic has been touched.
- Smooth goldens are 320×180 and 180×320, so they show the minified or near-1× side of the rule:
  LOGOS, TECHNO and PANICEND are fully in the filtered path there (`lod` ≥ 1) and should move
  little; CRED, LNS&ZOOM and MNTSCRL are in the hand-over (`lod` ≈ 0.4); the landscape and PAM are
  at 1× (`lod` 0) and move most.
- Each adopting effect's smooth goldens are re-blessed **once, deliberately, in their own commit**
  right after the effect's code commit (`SRR_BLESS=1` on that effect's golden test only), after
  the implementer has looked at a magnified frame of the effect. Two groups share a test or a
  texture and move as one code commit and one goldens commit each: TECHNO with PANICEND (the
  hand-off test renders both), and the landscape parts with PAM (one canvas). The commit message lists every
  file whose bytes changed (from `git status`), and says which did not.
- The sizes that show the look (4K) are covered by the interior tests (§6.3), not by goldens.
- Blessing is done on the local adapter (Dozen); the final step runs the workspace on lavapipe,
  where every golden must hold within the usual 0.5 %. A golden that does not is reported with its
  share, not re-blessed on lavapipe. The two effects that use hardware derivatives (the lens, the
  jelly) are the ones to watch.

## 8. Superseded

The picture enhancer (designed and built 2026-11-09; its documents are no longer kept) put every
smooth picture through a hybrid on the GPU: per pixel, a large colour jump was an edge and was
upscaled by an xBR level-2 rule (rewritten from Hyllian's algorithm), a small jump between
neighbouring palette steps was shading and was de-banded (a bilateral filter gated on the count of
distinct colours in a 5×5 window) before a Catmull-Rom upscale, the two blended by a per-pixel edge
measure, at 4× the picture's size. The reviewer chose sharp pixels instead (§1). Gone with it: the
edge measure, both passes, the de-banding, the xBR fill, its tuning constants
(`srr_picture::tuning`, `Enhancer::with_tuning`) and their tests; `Enhanced`'s scratch textures
and the `scale` argument of `new` (§3).

What stands of its design, and is relied on here and in the code:

- **One shared GPU path, smooth only.** `crates/srr-picture` decodes an index picture through a
  palette on the GPU into a linear-light `Rgba16Float` texture with a full mip chain, and runs
  again whenever the palette changes (MNTSCRL and PAM change theirs every tick). Classic keeps its
  own index textures, palettes and samplers.
- **Fractional palettes.** `Palette` is 256 × `[f32; 4]` in 6-bit units, so MNTSCRL's smooth palette
  with fractional entries fits; `[[u8; 3]; 256]` palettes convert losslessly.
- **Cut-out or coverage** (`Input::cutout`). `true` (CRED) premultiplies the colour by the mask;
  `false` (MNTSCRL's leaves, PAM's frames) keeps the colour everywhere and uses α as coverage,
  because MNTSCRL draws sky colour under the letters and uses α only to hide them, so
  premultiplying would blacken the sky.
- **PAM's composite.** PAM blends two frames a tick (k and k + 1, each scaled about the centre)
  over its background page B as `base + Σ w_j · s_j.a · (s_j.rgb − b.rgb)`.
- **The landscape canvas** is composed on the GPU in one pass; `canvas.rs` keeps the star hash,
  the histogram, `ground_source_row` and the gains.
- **MNTSCRL's classic** keeps its own shader functions; only smooth's picture binding is the
  decoded texture. **JPLOGO** decodes the whole 320×400 picture; the shader maps strip column
  `c < 184` to picture x `70 + c` and draws the strip's border itself.
- **Levels of detail** are counted in the texture's own levels,
  `log2(scale × source texels per output pixel)`, floored at 0.
- **Replacement art** is embedded at build time (`build.rs`, `include_bytes!` from
  `assets/art/`), never read from disk at run time, so the executable stays self-contained; a file
  is the whole picture at a whole multiple, validated by `cargo test -p srr-picture`
  (`assets/art/README.md`). Art has no palette, so it fades as `mix(k, sample, t)` on the
  sample's display (sRGB-encoded) value, decoded after (`logos::fade::art_fade`): white k = 1, t = 0; fading in k = 1, t = c/128; held t = 1;
  fading out k = 0, t = c/64; black k = 0, t = 0. That is exact for the DAC fade of any colour.
- `tools/picture-review` stays, repurposed (§4.12).

Per-effect rulings that stand and are relied on here: SR1 (the de-ringed Catmull-Rom, now the
filtered path only), AK-M2 (ground), AK-S1 (prefer analytic to `fwidth`), MS-M3, JL5, JL-M2, CR-M1,
TC4, TC6, BL3, LZ8, LZ9.

## 9. Rulings

- **SP1**: a sharp pixel is the box average of the nearest-neighbour picture over one output
  pixel, per axis, in linear light, as one bilinear tap. Cost if wrong: one function.
- **SP2**: the hand-over to the filtered picture is linear over `lod` 0 to 1. Cost if wrong: a
  constant (`PICTURE_HANDOVER`).
- **SP3**: a texture larger than its picture is replacement art and is filtered; the size is the
  switch. Cost if wrong: a flag has to be plumbed through six uniform blocks.
- **SP4**: footprints are analytic where the map is affine, `dpdxFine`/`dpdyFine` of the continuous
  position in uniform control flow where it is curved (lens, jelly). Cost if wrong: a golden of
  those two differs between adapters by more than the tolerance; the fix is a finite difference in
  the shader.
- **SP5**: the landscape canvas is 1× (2× only with `hoi` art), `canvas_lod` is in 1× levels and
  unclamped, and the ground goes through the same sampler with its own level and its own
  footprint (SP14) so its blur floor joins the band without a line. Cost if wrong: the ground's first 60 rows are crisper than a
  strictly filtered ground would be.
- **SP6**: MNTSCRL samples its sky level with the same rule, and gains a view level of detail.
  Cost if wrong: letters shaded in blocks where a smooth ramp was liked better.
- **SP7**: PANICEND's box-averaged band has sharp columns while a column is at least a pixel wide.
  Cost if wrong: one `mix` weight.
- **SP8**: the jelly's four sub-samples each take a quarter of the pixel's footprint: the rotated
  grid's offsets are 0.25 apart on each axis, so quarter boxes tile the pixel on the strip's
  near-axis-aligned edges (a 1.0-pixel ramp). The 4K look is the tie-break; 0.5 (a 1.25-pixel
  trapezoid) is the fallback. Cost if wrong: one constant.
- **SP9**: `Enhancer` and `Enhanced` keep their names. Cost if wrong: a rename later.
- **SP10**: goldens are re-blessed once per effect (TECHNO with PANICEND, the landscape parts with
  PAM: SP15), in their own commits, listed by file; classic goldens never.
- **SP11**: `picture-review` is kept and shows the real sampler. Cost if wrong: a tool nobody runs.
- **SP12**: the hand-over is one scalar, the level of detail of the denser axis. The 320×400
  pictures' columns therefore soften with their rows in windows about 200 to 400 pixels tall
  while still magnified up to 1.67 times. Continuous and intended. Cost if wrong: a per-axis
  filtered path.
- **SP13**: where the footprint varies across the screen (the lens, the jelly) the level given to
  `picture_pixels` is `picture_pixels_lod`: the view's, raised to the footprint's own where the
  map minifies; replacement art keeps the view's. Cost if wrong: a rim a little softer than
  bilinear.
- **SP14**: the ground's footprint is the exact one, shear included
  (`fw.x·rho·√(1 + shear²)`), and is not folded into the ground's level. Cost if wrong: one line.
- **SP15**: TECHNO and PANICEND switch together (one code commit, one goldens commit), as the
  landscape and PAM do: their hand-off test compares the two passes.

## 10. Out of scope

Replacement art (dropped for now; the slot stays; superseded: art ships, §2.6). Any change to classic. Sharp pixels for things
that are not hand-drawn pictures (the plasma, glyphs, vector parts). A per-effect option to choose
between filtered and sharp. Integer-only scaling or letterboxing to integer multiples. HDR.

## 11. Review notes

Review of 2026-11-13 (two blocking points, twenty of advice). Each was checked against the code
before it was taken; what was changed, changed in part or declined is recorded here with the
reason.

### Blocking

- **The ground's footprint ignored its shear: accepted.** Checked against
  `effects/landscape/src/landscape.wgsl` (`xs = centre + (X − centre)·rho`, `rho = 1/(1 + s/60)`,
  `landscape_view` passing `centre = 160 + o`): the x gradient per output pixel is
  `px·rho·(1, −(X − centre)·rho/72)`, 2.4 times `px·rho` at 160 columns from the centre. §4.9 now
  passes `fwg`; the sentence "ignores the ground's small shear" is gone; a ground probe is added
  (§6.3). One refinement of the review's wording: `fwg` reduces to `fw` at the
  band's edge only on the centre column. Off it the footprint steps there, which is right (the
  column edges kink at the edge), so the join test compares near the centre column only.
- **TECHNO then PANICEND could not each end green: accepted.**
  `effects/panicend/tests/panicend_golden.rs:222` renders `TechnoPass` and `PanicendPass` and
  allows 0.5 % of pixels to differ by more than 3/255; between the two switches one draws the 1×
  pixels and the other mips of the 4× de-banded troll. Not run (no cargo in this revision), but
  the mechanism is concrete, and joining the two costs nothing. They are one code commit and one
  goldens commit (§4.4, §7, SP15).

### Advice taken

- **PANICEND's base level is unclamped** (`pass.rs:122`–`:128`): §4.4's "lod rises through 0..1"
  was wrong and is corrected: it stays unclamped. `timeline::mix` reaches 1 at
  `R/H = 4`, checked.
- **Lens and jelly hand-over level: taken, with one change.** The review's inline
  `max(lod, log2(max(fw.x, fw.y)))` would also raise the level of replacement art, whose `lod` is
  in the art's own levels, and so change the art slot's behaviour at the rim, which the reviewer's
  decision forbids. The floor is therefore the helper `picture_pixels_lod` (§2.2), which leaves a
  texture larger than its picture alone. The jelly gives it the whole pixel's footprint, not the
  sub-sample's (SP13).
- **Jelly sub-sample factor 0.25 instead of 0.5**: the offsets in `logos.wgsl:220`–`:225` project
  to ±0.125 and ±0.375 on both axes, checked. SP8 is revised; 0.5 stays as the fallback on the 4K
  look.
- **`jelly_coord` finite everywhere, and the strip's left edge**: `max(a + 1.0, 1e-3)` and, for
  the same reason, `max(y2 − y1, 1e-3)`; the sample position is clamped to half a footprint from
  the strip's left edge so column 69 is never read (§4.2).
- **`lens_at` without an early return**, the footprint of the face-space value: §4.6 says so
  explicitly. Today's `lens` does return early on `cover <= 0` (`lnszoom.wgsl:113`), so
  this needed saying.
- **PAM's ghost and the squared mask ramp**: §4.10, a look step before the bless, the fallback and
  the stale comments in the same commit as the code.
- **The scalar hand-over** is ruling SP12. **LOGOS, TECHNO and PANICEND take `lod` from the row
  axis**: a comment in each, not a `max` (§4): the `max` would change no value.
- **Tests**: the landscape motion probe (§6.3); the join test at `Y = 150 ± 0.01` near the centre
  column (at `Y = 150.1` `rho` is 0.9983 and a column 300 from the centre has moved half a
  column, checked); MNTSCRL's interior test asserts the lettering is off and the frame has
  `d = 0`; the 3× sampler test's `C/256` allowance (§6.1).
- **`gains[0]` is 1**: already pinned by `canvas.rs`'s `the_ground_gains_start_at_one`
  (`:219`); the canvas test relies on it and says so.
- **The two grep exceptions** (`docs/` and `assets/art/README.md`'s `xbrz-cli`) go into the
  rulings file (`rulings/2026-11-13-sharp-pixels.md`).

### Advice noted, nothing changed

- The sampler's maths, the rotozoomer's footprint (`lod_rot` ignoring `q` is noted in §4.7) and
  the eleven code facts the review re-verified.
- **PANICEND's `half_rows ≥ 0.5` floor: declined for now.** The review itself calls the effect
  invisible; changing the box changes the frames the squeeze tests pin, for a couple of ticks of
  a 2.7-pixel ramp. It is described in §4.4 with its one-line fix and listed for the hand check.
- **PANICEND below 4K** (columns softening before `boxed` sharpens them): no code change;
  described in §4.4 with its fix and listed for the hand check.

