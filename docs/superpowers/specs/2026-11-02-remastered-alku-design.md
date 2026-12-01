# Second Reality Remastered: ALKU

Date: 2026-11-02. Status: implemented. Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface as amended, §3 time, music and output, §5 testing, §6 rules). Nothing here
changes the foundation. Outside the new effect, this adds `srr_music::ALKU_START` and two new
shared crates: `effects/landscape`, which U2A also uses (§4.9), and `crates/srr-text`, the
glyph distance-field builder, which CRED and ENDSCRL also use (§4.7.1).

## 1. Intent

ALKU ("Alkutekstit I", by Wildfire) opens the demo. The screen is black for 16 s while the music
starts. Three title cards fade in and out on black: *A Future Crew Production*, *First Presented at
Assembly 93*, and *in* over the Dolby Surround logo. Then a night landscape fades up: a starry sky
over blue rock. It pans slowly left, one pixel every nine ticks, while four batches of credits fade
in and out over it. The text is translucent at its edges and fixed on the screen. The part ends on
the right half of the landscape, which U2A keeps on screen.

The binding decisions of the foundation apply unchanged:

- 4K, ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz enhanced);
- the look chosen per effect with `--style smooth|classic`, with creative liberties allowed;
- the effect a pure function of time.

### Choices made for this effect (stated, not asked; §6 lists them as rulings to confirm)

- **The run being remastered is block 1's ALKU.** In the port, `--part alku` and `--block 1` are
  the same run. This was re-measured on 2026-11-02: the per-tick positions of boots 404–5955 are
  identical, and so are 11 sampled frames, including the hand-over to U2A at 5956. The music
  starts as block 1 starts it: MUSIC0 from order 0, four polls before ALKU's first frame
  (ruling AK1).
- **The whole visible picture is a closed form of t.** A Python model built only from the
  timeline in §3, the picture, the font and the palette formulas in §4 reproduces the port's
  frames:
  - every one of 34 sampled frames is equal over all 128,000 pixels;
  - 3,558 sampled pixels, including every text pixel, are equal on every frame from boot 404 to
    5952.

  The original's machinery is not modelled: the start-address pan, the XOR delta lists, the
  palette aliasing and the copper fades. Only the picture it produces is.
- **The landscape is artwork: `HOI.U`'s 640 × 150 painted band, used as a texture.** It sits in a
  new crate, `effects/landscape`, shared with U2A. U2A's `U2ABG.UH` is exactly this panorama's
  columns 320–639 (§4.2), and ALKU's last frame is exactly U2A's first, so both parts sample one
  panorama and one smooth canvas. The hand-over is then seamless in every shape and style
  (ruling AK2).
- **The text is the original font's.** Classic draws the original's 4-level glyph pixels.
  Smooth draws the same glyphs as crisp anti-aliased shapes at any resolution. Each shape is a
  signed distance field built from the original bitmap (ruling AK6), by the shared
  `crates/srr-text` (§4.7.1).
- **Classic keeps the original's steps; smooth is continuous.** Classic has the 9-tick pan steps,
  the 6-bit 8.8 fades and the card's one-frame flash. Smooth pans continuously, fades
  continuously and drops the flash (rulings AK4, AK5).

### Success criteria

1. `remastered --part alku` plays ALKU with its music, live, at any refresh rate, landscape or
   portrait. `--style classic` and `--style smooth` both work.
2. `--part alku --export out.mp4 --size 3840x2160 --fps 120` writes the whole part
   deterministically, and so does `--size 2160x3840`. The part is 5,552 ticks (79.22 s).
3. Every event in §3 lands on its tick: the cards, the picture's fade and pan, the four batches'
   fades and the end at pan 320.
4. The CPU reference reproduces the port's frames exactly: equal RGB SHA-256 at the 19 ticks of
   §5. The GPU classic frame on the original's 320 × 400 grid equals that reference within 1/255.
5. At t ≥ 5549, ALKU's frame equals U2A's hold frame, in both styles and all shapes. That holds
   once U2A samples `effects/landscape` (§4.9).
6. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here.

- `SecondRealityRust/bins/secondreality/src/parts/alku.rs`:
  - `Strip` (the font scan, the release's 29 converted rows, `FONT_ORDER`, `BLANK_WIDTH` 16);
  - `prt`/`prtc` (the cards: OR, 29 rows);
  - `text_into_tbuf` (the batches: overwrite);
  - `build_ramps`/`take_palette` (`palette2`, `fade2`, the three fade tables), `dofade_step`;
  - `CopperState::slot0` (the 8.8 add);
  - `CARDS`, `draw_batch`, `SHIPPED_PALETTE_ENTRIES`.
- `SecondRealityRust/wiki/ALKU.md`, and `docs/fidelity/alku.md` (§7 the assets and D24, §12 the
  release's build and the closing routine).
- The original source: `upstream/SecondReality/ALKU/MAIN.C`, `ASMYT.ASM`, `COPPER.ASM`.
- The assets, in the port's `assets/ALKU/`:

| file | bytes | SHA-256 | use |
|---|---|---|---|
| `HOI.U` | 128,784 | `eb4e2c96f5f437c0e39cb581f8e464abae0bdc9761e977cdb142fd78ca65064b` | the 640 × 200 picture (Origin `FC FC`, `sr_assets::load_any`) |
| `FONA.UH` | 45,784 | `b17f1487c885ce0f9254a9b7f98316d17c27448d7348b734bf3539bbcbbb0522` | the 1500 × 30 font strip |

## 3. Timeline

Ticks are counted from the part's start: **t = boot − 404**. Every row was **measured from the
port** on 2026-11-02 with:

```
secondreality --part alku --headless --no-audio --dump-dir … --dump-frames 404,…,5960 --positions …
```

All 5,557 frames were dumped. The rows were read from the `.idx`/`.rgb` changes, from the pan
recovered by matching rows against `HOI.U`, from per-entry palette traces and from the model of §1.

| t | boot | event | how it is known |
|---|---|---|---|
| 0–1134 | 404–1538 | black | measured: `.rgb` all zero |
| 1135 | 1539 | **card 1** gate (first tick of 2:1): the text is drawn | measured: `.idx` change |
| 1136–1199 | 1540–1603 | card 1 fade-in, step a = t − 1136 (0–63); first light at 1138 (a = 2) | measured + model |
| 1200–1499 | 1604–1903 | card 1 held at a = 63 | measured |
| 1500 | 1904 | fade-out step 0: the cards' **one-frame flash** to the full `fade2` (max 255 against 251 in the hold) | measured |
| 1500–1561 | 1904–1965 | card 1 fade-out, step a = t − 1500 (0–61) | measured + model |
| 1562 | 1966 | black, the text cleared | measured |
| 1696 | 2100 | **card 2** gate (first tick of 3:1); the same pattern from G = 1696: first light 1699, full 1760, flash 2061, black 2123 | measured |
| 2124 | 2528 | **card 3** drawn on the tick after card 2 ends (its code arrived at 3:49, t = 2116); first light 2127, full 2188, flash 2489, black 2551 | measured |
| 2551–2671 | 2955–3075 | black | measured |
| 2668 | 3072 | the picture's gate (first tick of 4:48) | measured: CSV |
| 2669 | 3073 | **P = 2669**: the picture's fade, step k = t − P (0–128); first light at 2672 (k = 3); full at 2797 | measured + model |
| 2678–5549 | 3082–5953 | **the pan**, o = ⌊(t − P)/9⌋ (1–320), a whole pixel every 9 ticks; 0 before 2678 | measured: o found uniquely in every frame |
| 3236, 3794, 4352, 4910 | | batches 0–3 written to video memory, invisible (the palette alias) | measured: `.idx` |
| **S_in = 3398, 3956, 4514, 5072** | 3802, 4360, 4918, 5476 | batch n's text fade-in, step j = t − S_in (0–64), at pans 81, 143, 205, 267 | measured + model |
| **S_out = S_in + 279** = 3677, 4235, 4793, 5351 | 4081, 4639, 5197, 5755 | batch n's fade-out, step j = 64 − (t − S_out); invisible from S_out + 64 | measured + model |
| 5549 | 5953 | o = 320, the pan's last step; no text | measured |
| 5550–5551 | 5954–5955 | the closing routine's 320 × 200 pages: the same image (`.rgb` `0a68ffb9…`, the even lines of 5953) | measured |
| 5552 | 5956 | U2A starts on that image | measured: block-1 manifest |

The effect's duration is **5,552 ticks** (79.22 s). After t = 5549 the frame holds.

- **Batches.** 0 is *Graphics / Marvel / Pixel*, 1 *Music / Purple Motion / Skaven*, 2 *Code /
  Psi / Trug / Wildfire*, and 3 *Additional Design / Abyss / Gore*. The fifth (empty) batch shows
  nothing. Each visible text mask is constant over the batch's whole visible span: the text is
  fixed on screen while the landscape pans.
- **The card pattern** for gate G: black at G; fade-in step a = t − (G + 1) from G + 1 over
  [G + 1, G + 64], hold to
  G + 364, fade-out step a = t − (G + 365) over [G + 365, G + 426], black from G + 427.
- **Not modelled: the snap frame's last line.** At boot 5953, line 399 shows 224 non-black
  pixels: 222 of (0, 0, 12), one (121, 121, 121) and one (255, 255, 255). They are the closing
  routine's compaction writing into the displayed page. The remaster shows black there
  (ruling AK7).

### 3.1 Music Start

- `ALKU_START = Start { song: "MUSIC0", order: 0, skip: 4, pre_roll: 0, tick_offset: <found> }`.
- Block 1 starts MUSIC0 at order 0. Its first poll falls on boot 400
  (`BLOCK_ONE_MUSIC_START_FRAME`), and ALKU's first frame is boot 404 (the manifest's
  `start_frame` 404). The four polls before it are skipped, so the remaster's audio at t is the
  original's audio at boot 404 + t.
- `tick_offset` is found the PLZPART way, with `skip` fixed at 4: search 0..=20 for the value
  under which every anchor holds. Expect 1 (U2A's form). If nothing fits, report rather than move
  `skip`.
- **Continuity with U2A.** U2A's draft `skip` 5556 is exactly 4 + 5,552, ALKU's skip plus its
  duration. U2A's music is ALKU's music continued.

| effect tick | published (order, row) |
|---|---|
| 0 | (0, 0) |
| 13 | (0, 0) |
| 14 | (0, 1) — first |
| 1134 | (2, 0) |
| 1135 | (2, 1) — first (card 1) |
| 1695 | (3, 0) |
| 1696 | (3, 1) — first (card 2) |
| 2115 | (3, 48) |
| 2116 | (3, 49) — first |
| 2667 | (4, 47) |
| 2668 | (4, 48) — first (the picture's gate) |
| 3227 | (5, 47) |
| 3228 | (5, 48) — first |
| 4909 | (8, 47) |
| 4910 | (8, 48) — first (batch 3 written) |
| 5548 | (9, 56) |
| 5549 | (9, 57) — first (the last pan step) |
| 5551 | (9, 57) |

The cues are fixed ticks (ruling R1). ALKU reads no `musplus`.

## 4. ALKU remastered

### 4.1 Coordinates and recomposition

- **The original screen** is 320 × 400: pixel x is 1 unit wide and line l is 0.6 units tall, so
  the screen is 4:3. The reference units are **u = x** and **v = 0.6·(l − 50)**. The painted band,
  lines 50–349, is u ∈ [0, 320), v ∈ [0, 180): exactly 16:9, and exactly U2A's band
  (v = 1.2·(row − 25) in 200-row terms).
- **Every shape uses `Framing::fit_inside(320.0, 180.0)`, centred on (160, 90)**, U2A's
  transform:
  - 16:9 shows exactly the band;
  - 4:3 shows the original's whole screen;
  - 9:16 shows 320 × 568.9 units (194.4 above and below the band);
  - shapes wider than 16:9 gain columns at the sides.
- **The text stays where the original puts it on the screen** (ruling AK8). Every string is
  centred on u = 160, at its original lines, in every shape. In 9:16 the width is still 320 units,
  so the widest string, *Additional Design* (columns 42–279), keeps its margins.
- In the shader, (u, v) becomes (x, l) = (u, v/0.6 + 50) for text and (X, Y) = (u + o, v/1.2)
  for the picture: panorama column X and band row Y (0–150).

### 4.2 The landscape (`effects/landscape`)

`HOI.U` decodes to 640 × 200 indices and a 256-entry 6-bit palette.

- **The panorama** is rows 0–149, all 640 columns. Rows 150–199 are never displayed. Its indices
  are 0–52.
- **The palette** is `HOI.U`'s entries 0–63, with 1–3 replaced by the shipped (10, 10, 10),
  (30, 30, 30), (63, 63, 63) (D24, `SHIPPED_PALETTE_ENTRIES`). Those three are the text colours
  T₁, T₂, T₃, and they are also the dimmer stars. Index 0 is black, and so is every entry the
  original shows outside the band.
- **U2A's picture is this panorama.** `U2ABG.UH` (`3016e5b2…`) satisfies:
  - pixel (x, 25 + y) = panorama(320 + x, y) + 192 for y < 150, with 0 of 48,000 differing;
  - rows 0–24 and 175–179 are 192 and rows 180–199 are 0, all black;
  - its 64-entry palette equals this palette.

  The 320 × 200 page built from the panorama at column 320 through this palette (RGB as
  round(v·255/63)) has SHA-256 `0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6`.
  That is U2A's hold and the port's boots 5954–5955.
- **The sky.** Index 47, (0, 0, 3), with stars. 622 of the 640 columns are clear of rock over band
  rows 0–64. Over those 40,430 cells there are 959 stars (2.37%): indices 1 (446), 2 (203),
  3 (118), 4 (42), 5 (28), 6 (22), 7 (15), 8 (19), 9 (25), 10 (23), 11 (18). Rock rises to row 63
  in the first and last 64 columns, and to row 81 elsewhere.

**Classic** samples the index panorama nearest-neighbour: band row ⌊Y⌋, column
clamp(⌊u⌋ + o, 0, 639). Every point outside the band (Y < 0 or Y ≥ 150) is black, as the original
screen is. So:

- 4:3 is the original screen;
- 9:16 shows the original's black above and below;
- wider shapes show the panorama's real neighbouring columns, which are painted, and repeat the
  edge column past 0 or 639 (ruling AK3).

**Smooth** samples a **canvas** built once on the CPU in linear light. It spans the whole
panorama and is the source for both parts: U2A samples this canvas at its pan of 320 instead of
building its own. It holds:

- the band, rows 0–149, as the picture;
- **above the band**, `EXTEND = 400` rows of sky. Each cell is index 47, or a star drawn from the
  histogram above by a fixed integer hash of (panorama column, canvas row);
- **below the band**, `EXTEND` rows holding the painted ice plain to continue the ground from
  (ruling AK-M2). Ground row g is band row 149 − g for g < 28, then back up to 149 and down again
  (`ground_source_row`: rows 149…122 mirror-repeating; 122–149 are ice across the middle
  columns). Each row is scaled per channel so its mean over columns 64–575 equals band row 149's.
  The painting darkens toward its last row, and the ground keeps that level instead of
  brightening again. Ground row 0 is band row 149 exactly;
- horizontally, the sampler mirror-repeats past columns 0 and 639. Vertically it clamps;
- Catmull–Rom (the 9-tap bilinear form) in linear light, mip-mapped as LNS&ZOOM's LZ5 is,
  de-ringed: clamped per channel to the range of the 2 × 2 texels it interpolates (without
  that, the undershoot around each star is a black ring).

**The ground toward the viewer** (`landscape_smooth`, ruling AK-M2). At band row Y = 150 + s
(s > 0) the texture is magnified by 1/ρ, ρ = 1/(1 + s/60), equally across and down:

- across, about the view's centre column c (`centre`, panorama column 160 + o):
  X′ = c + (X − c)·ρ;
- down, canvas ground row g = 60·ln(1 + s/60), so dg/ds = ρ;
- the mip level is max(lod − log2(1/ρ), log2(1/ρ)), so the near ground softens instead of
  turning blocky.

At s = 0, ρ = 1, so the band runs on into the ground with no line. In 9:16 the frame's bottom
is s ≈ 162: ρ ≈ 0.27, and g ≈ 78 (the rows turn twice). Because the magnification centre moves
with the pan, the near ground slides faster than the band, a gentle parallax.

The star field is in panorama coordinates, so it pans with the band and U2A's sky continues it
exactly.

**Smooth's stars (2026-11-19).** The canvas no longer carries the stars as
pixels. `landscape::stars::find` detects them once at load in the star field and the band (a
near-grey, not dark texel, clustered 8-connected, at most 4 texels, surrounded only by sky; the
field's two larger clusters split into their texels): 1131 stars in the band, 5452 in the field.
Each star texel is filled with the nearest non-star texel of its row, so the canvas (and PAM's
background page) is starless sky. `landscape_stars_at` draws every star as a pixel-integrated
Gaussian point at its cluster's centre with a faint tight halo (10 % of the peak, 2.2× as wide),
its peak texel's colour lifted toward white (luminance L drawn as L^0.5 by the HOI palette's L,
hue kept), 0.38 of a source pixel across at half maximum (4.6 px at 4K; 1.8-6 px; size 0.85-1.35
by brightness, up to 1.45 for clusters), 11 bright ones with a four-point glint, twinkling 20-40 %
about 1 at 0.5-3 Hz on one landscape clock (ALKU t, U2A 5549 + t, PAM 7100 + t). One near-map
lookup a pixel finds the stars that can reach it (`stars::near`). Classic keeps the picture's
stars. (The reviewer's note: "Stars are too blocky. Maybe we can generate nice sharp twinkling
stars?". The stars had been the canvas's own pixels, 12 × 14.4 px blocks at 4K. A first set of
2.8 px points in the source colour kept about a tenth of the blocks' light and left the sky nearly
empty at viewing distance, so the points were sized and lifted until, seen boxed down 4×, the sky
keeps about two thirds of the blocks' lit pixels and 40-46 % of their light; 835 white stars
carry most of it, and no fine point can carry a 168 px white block's light. Pinned by
`the_sky_is_a_rich_star_field_at_a_distance`: 0.6-1.3 of classic's lit sky pixels, at least 0.4
of its light. Cost at 4K on the RTX 3090: 0.36 ms a frame for ALKU smooth.)

### 4.3 The font and the texts

- **The strip.** The port's `Strip::scan`: the 76 ink runs of `FONA.UH` in `FONT_ORDER`. A
  character maps to the **last** run whose order byte it is, so `\x8f` is run 74 and `\x99` is
  run 75 (the two 215-column Dolby logos). The blank is 16 wide, and the pen advances width + 2.
- **Ink levels.** Rows 0–28 map 1/2/3 to levels 1/2/3. Row 29 keeps its raw value. Only run 74
  has ink in row 29 (119 cells), and the cards draw only 29 rows, so row 29 is never seen.
- **Cards** (the port's `prtc`/`prt`): string s at (160, y) starts at x = 160 − ⌊w(s)/2⌋, where
  w is the sum of width + 2 over the string. The glyphs are ORed in over 29 rows at lines y..y+28.
  The strings are those of the port's `CARDS`.
- **Batches** (`text_into_tbuf`, then `fmaketext`'s XOR): the same layout at tbuf row ty,
  shown at screen line 100 + ty and **two pixels right** (x + 2). Glyphs overwrite over 30 rows.
  The strings and ty are `draw_batch`'s.
- The seven level masks (320 × 400, one byte 0–3 per pixel, row-major) are each equal to the
  port's `.idx >> 6` at every visible frame of their span. Their SHA-256 values:

| mask | level 1/2/3 pixels | lines | columns | SHA-256 |
|---|---|---|---|---|
| card 1 | 230 / 243 / 1,122 | 120–213 | 74–244 | `a64805385d0beb25e8dbb56d2561024f56d2252669a7f329ebeebaf0e3ee4ce7` |
| card 2 | 353 / 385 / 1,334 | 160–217 | 52–266 | `3f5dfffa51f22253494e3d5c32714516ffd21c57e8499db1f39ef6b3b22ed9a8` |
| card 3 | 462 / 327 / 3,382 | 121–199 | 52–266 | `e594e03530f1592510525cedb50939b44818f82b8deed61ea3ed38ecdea270c8` |
| batch 0 | 212 / 243 / 1,023 | 150–243 | 105–216 | `d6e4028f061022ae77a8dbd499300155c242c7f9fac9d5cbc45fdd24b5d64f6f` |
| batch 1 | 269 / 289 / 1,317 | 150–243 | 70–252 | `bdd93cf7358c391a06ac6cbd80e8891c4ba5fb79d7f46636be0bb76cb0cc8ffe` |
| batch 2 | 221 / 230 / 1,048 | 130–261 | 108–214 | `7e7be043241516955e285b322f4c1ca3f9155af3e36b23497247d6f229ab4353` |
| batch 3 | 343 / 359 / 1,366 | 150–243 | 42–279 | `eddb217b30974a85e87385e9cc53e1de8cd1db22555b7137c7637852aa50583a` |

### 4.3.1 The data owner

`alku::Data { strip: Strip, masks: [Vec<u8>; 7], glyphs: [Vec<Glyph>; 7], atlas: srr_text::Atlas, panorama: Panorama, canvas: Canvas }`
is built once by `Data::load()`. It holds the decoded assets and everything derived from them.
`reference::rgb(&Data, t: i64)` and `AlkuPass::new(gpu, &Data)` take it.
`timeline::at(ticks, style)` stays free of it: the timeline holds only constants.

### 4.4 Colour (the original's formulas, in 6-bit units)

- P_v is the palette entry v, and T_k = (10, 30, 63)[k − 1] per channel.
- **Cards:** a level-k pixel is ⌊T_k·a/64⌋ while fading in and holding, and ⌊T_k·(64 − a)/64⌋
  while fading out. Everything else is black. The hold is at a = 63, so 62/29/9; the fade-out's
  a = 0 is the full T_k: the flash.
- **The picture's fade:** ⌊P_v·k/128⌋, k = clamp(t − P, 0, 128). It is exact because the 8.8
  increment 2·P_v leaves no fraction.
- **Text over the picture:** q = ⌊(T_k·63 + P_v·(63 − T_k))/64⌋ (`palette2`). The pixel is
  P_v + ⌊4·(q − P_v)·j/256⌋, with floor division (the 8.8 add of a signed delta), for
  j ∈ [0, 64]. At j = 0 it is P_v, so the text is invisible.
- **Output:** a 6-bit value v is shown as v/63, sRGB-decoded (`srr_gpu::srgb`). The port's dump
  writes round(v·255/63).

### 4.5 Continuous time

| t | phase | classic | smooth |
|---|---|---|---|
| [0, 1135) | Black | black | black |
| card n: [G, G + 427) | Card | a from ⌊t⌋ (§3) | fade f = clamp((t − G − 1)/63, 0, 1) up to G + 365, then (G + 427 − t)/62; no flash |
| card gaps, and [2551, 2669) | Black | black | black |
| [2669, ∞) | Landscape | k, o and j from ⌊t⌋ | f_p = clamp((t − P)/128, 0, 1); o = clamp((t − P)/9, 0, 320); f_t = clamp((t − S_in)/64, 0, 1) before S_out, then clamp(1 − (t − S_out)/64, 0, 1) |

- Smooth's o equals classic's at every step tick and leads it by less than one pixel between
  steps. Both reach 320 at t = 5549.
- After t = 5549 both styles hold the frame (pan 320, no text).

### 4.6 classic

One full-screen pass and integer maths, on the reference's own rules:

- (x, l) and (X, Y) from §4.1; ⌊ ⌋ of each; o, k, a and j from the whole tick ⌊t⌋.
- Card phase: the card's level texture (R8Uint, 320 × 400) at (⌊x⌋, ⌊l⌋), black outside
  0–319 × 0–399; §4.4's card colour.
- Landscape phase: the panorama index (R8Uint, 640 × 150) at (clamp(⌊u⌋ + o, 0, 639), ⌊Y⌋),
  black outside the band; §4.4's fade; the active batch's level texture at (⌊x⌋, ⌊l⌋) with
  §4.4's blend.
- One sample, into `view`. The result on a 320 × 400 grid is the CPU reference (§5).

### 4.7 smooth

- **Landscape:** the canvas at (X, Y + EXTEND) with smooth's o. The linear colour is encoded,
  scaled by f_p in display units (the original fades DAC values), then held for the text blend.
- **Text** (ruling AK6), from a signed distance field per glyph:
  1. **Coverage.** Each glyph's level k becomes the brightness weight c = T_k/63 (0.159, 0.476,
     1).
  2. **Outline** (ruling AK-T1, 2026-11-19, superseding the Catmull–Rom upsampling cut at 0.5). The pixels of c ≥ 0.4 (levels 2 and 3)
     are traced to closed outlines of straight lines and quadratic fillets: flat sides stay on
     the pixel edges, staircases become the lines through their steps' middles, and each line
     is placed by the grey levels of the pixels along it so the area is kept. Bends of 70° or
     more with a full corner pixel stay corners, as do bends of 110° or more; gentler ones are
     fillets. Measured over every glyph the texts use:
     - the shape's area is 99.9% of Σc (per glyph 98.1–106.2%, v the heaviest);
     - box-filtered back to the original grid, 26,576 of 26,825 cells are within 1/3 of their c
       (where a diagonal meets a serif the line takes the corner pixel: a few cells flip whole).
  3. **The distance field.** The exact signed distance from each 8× sample (a font pixel's
     8 × 8) to that outline, in reference units (a font pixel is 1 × 0.6), clamped to ±2 and
     stored as `R16Float` in one atlas. Steps 1–3 are `srr_text::build` (§4.7.1); ALKU supplies
     the coverage.
  4. **The glyph pass.** Instanced quads, one per glyph of the active block, each covering its
     atlas cell's padded extent (≥ 2 units of field around the ink, §4.7.1), are drawn into an output-size `R16Float` coverage target with blend `Max`. Each fragment
     writes α = clamp(0.5 − d / s, 0, 1), where s is the reference units per output pixel,
     taken from the view transform and the target size: s = √(2/(|sx|·w) · 2/(|sy|·h)).
     Smooth's view is always `band_transform`, which is isotropic, so s is exact for a
     distance field, and it is the same on every GPU (ruling AK-S1; `fwidth(d)` gave a 0.635%
     Dozen↔lavapipe difference on a golden).
     - d is one bilinear sample of the field (AK-T1, superseding AK-S2's 0.3-unit disc
       average, which the traced outline no longer needs: the field is a true distance to a
       smooth outline, linear within a texel of a straight edge). The edge is a one-pixel
       ramp at any size, and corners stay as sharp as the outline draws them.
- **Composite** in display units: cards are α·f; over the landscape, d′ = d + α·f_t·(1 − d).
  This is the original's `palette2` blend, T + P·(1 − T/63), in reals with T = 63·α, without
  the 63/64 dimming of its `>> 6` (ruling AK5). The result is then decoded.
- One sample (the distance field gives the edges), into `view`.

### 4.7.1 The shared glyph builder, `crates/srr-text`

A GPU-free crate (package `srr-text`, no dependencies), created by ALKU, which is implemented
before CRED and ENDSCRL; their `effects/credscrl` consumes it unchanged. It turns per-glyph
coverage bitmaps into one signed-distance atlas:

- `srr_text::Glyph { ch: u8, width: usize, rows: usize, coverage: Vec<f32> }`: row-major, 0–1,
  supplied by the part (ALKU: c = [0, 10/63, 30/63, 1][level] over rows 0–28; CRED: v/9 over
  rows 0–29; ENDSCRL: v/3 over rows 0–20).
- `srr_text::Font { pixel: [f32; 2], glyphs: Vec<Glyph> }`: one font pixel's size in the part's
  units (ALKU and CRED 1 × 0.6, ENDSCRL 1 × 1.2).
- `srr_text::build(&Font) -> Atlas`. Per glyph:
  1. **pad rule:** the bitmap is padded with zero coverage by `pad = (⌈2/pixel.x⌉ + 1, ⌈2/pixel.y⌉ + 1)`
     source pixels a side (ALKU: 3 × 5), so at least 2 units of field surround the ink;
  2. the ink (coverage ≥ `INK` = 0.4) traced to outlines (`srr_text::outline`, ruling AK-T1):
     boundary loops of unit steps (diagonal neighbours joined), cut into straight pieces (a run
     whose two turns bend the same way is a flat side of its own; the rest are regular
     staircases, the fewest pieces, then the least squared error of the run midpoints about
     each piece's line, then the evener split: the error is summed in integers, so the choice
     is the same on every platform); each piece's line fitted through its steps, each step
     moved out along the piece's normal by its pixels' shares of the grey excess (coverage − 1
     for ink, coverage for outside, shared between the steps a pixel borders; `a + b − 1` on a
     straight anti-aliased edge) so the lines keep the area; neighbouring lines meet at their
     intersection; bends ≥ 70° with a full (convex) or empty (concave) corner pixel, and bends
     ≥ 110°, stay corners, unless both sides are staircases; the rest become quadratic fillets
     over up to half of each side, and each loop then moves out by the area its fillets cut
     (over its perimeter); holes of ≤ 2 pixels, all grey, are shading and are filled;
  3. sampled ×8 at sample centres `(j + 0.5)/8` source pixels: inside by the non-zero winding
     rule;
  4. the exact distance from each sample to the outline's nearest segment (fillets flattened
     to 8 segments), signed (negative inside), clamped to ±2 units;
  5. shelf-packed, rows of glyphs in input order, 1 texel apart, at the 8× resolution.
- `srr_text::Atlas { width: u32, height: u32, texels: Vec<u16>, cells: [Option<Cell>; 256] }`:
  `texels` are `R16Float` bit patterns (a local f32 → f16 conversion), ready for
  `queue.write_texture`; a cell is
  `Cell { rect: [u32; 4] /* texel x, y, w, h */, size: [f32; 2] /* units, padded */, origin: [f32; 2] /* units: the padded quad's top-left relative to the glyph's ink origin, = −pad·pixel */ }`.
  A part places glyph `ch` with its ink origin at (x, y) by drawing the quad
  `[x, y] + origin .. + size` and sampling `rect` (bilinear) across it.
- `srr_text::mask_stats(&Font) -> Stats { area_ratio, min_ratio, max_ratio, worst_cell, cells, cells_within_third }`:
  the sampled outlines' area against Σ c, and each source cell's box-filtered round trip; the
  parts' measured tests use it.
- `Atlas::field_at(ch, at)`: the field at `at` units from `ch`'s ink origin, bilinear as the GPU
  samples it (the parts' edge tests use it).

### 4.8 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| landscape | the 640 × 150 panorama, nearest; black off the band | the canvas: band, star-field sky above, the painted ground continued toward the viewer below, mirrored past the ends; de-ringed Catmull–Rom in linear light |
| pan | a whole pixel every 9 ticks | continuous, o = (t − P)/9 |
| fades | 6-bit steps from whole ticks; the cards' one-frame flash | continuous; no flash |
| text | the original's 4-level glyph pixels | SDF glyphs from the original bitmaps, analytic AA |
| blend | the original's integer `palette2` ramp | the same screen blend in reals, display space |

### 4.9 Sharing with U2A

**ALKU provides (new crate `effects/landscape`, package `landscape`), and U2A consumes:**

| item | signature | U2A uses it for |
|---|---|---|
| the panorama | `panorama::HOI_U: &[u8]`; `Panorama::decode() -> anyhow::Result<Panorama>`, with `Panorama { pixels: Vec<u8> /* 640 × 150 */, palette: [[u8; 3]; 64] }` | its landscape, instead of decoding `U2ABG.UH` for drawing |
| the page | `panorama::page(&Panorama, column: usize) -> Vec<u8>`: 320 × 200 indices, `pixels + 192` in rows 25–174, 192 in rows 0–24 and 175–179, 0 below; `panorama::page_rgb(&Panorama, column) -> Vec<u8>` through the palette | U2A's `Clear::Picture` oracle page (a test asserts it equals `U2ABG.UH`'s pixels) |
| the canvas | `canvas::{EXTEND, STAR_COUNTS, SKY_CELLS}`; `canvas::build(&Panorama) -> Canvas` (640 × 950 linear texels; `Canvas::mips()`) | its smooth landscape, sampled at X = u + 320 |
| the GPU side | `gpu::LandscapeGpu::new(gpu, &Panorama, &Canvas)`, with `layout()`, `bind_group()` and two samplers (canvas: mirror-repeat in u, clamp in v) | its landscape pass |
| the WGSL | `landscape::WGSL`: `landscape_classic_at(u: f32, v: f32, o: i32) -> u32` (the index at column ⌊u⌋ + o, clamped, and row ⌊v/1.2⌋, both floors nudged off cell ties by `LANDSCAPE_TIE_BIAS` = 1/256; `LANDSCAPE_BLACK` off the band), `landscape_classic_index(col: i32, row: i32) -> u32`, `landscape_palette(v: u32) -> vec3<u32>` (6-bit), `landscape_view(u: f32, v: f32, o: f32, lod: f32) -> vec3<f32>` (`landscape_smooth(u + o, v/1.2, lod, 160 + o)`), `landscape_smooth(X: f32, Y: f32, lod: f32, centre: f32) -> vec3<f32>` (linear; `centre` is the panorama column at the view's centre: ALKU 160 + o, U2A 480) | its classic and smooth landscape fragments: `landscape_classic_at(u, v, 320)` and `landscape_view(u, v, 320.0, lod)`, the rules ALKU's pass uses, so the hand-over breaks ties the same way (about 14% of 180 × 320's pixel centres sit on cell boundaries) |
| the view | `band_transform(frame: &Framing) -> [f32; 4]`: fit_inside(320, 180) about (160, 90), output pixel to (u, v); `canvas_lod(xform, width) -> f32`: log2 of canvas texels per output pixel, at least 0 | the same view and level of detail, so ALKU's end and U2A's start line up pixel for pixel |

The amendments to the U2A draft follow. ALKU was built before U2A, so they were made to U2A's
drafts.

- **§4.2.** Classic samples the panorama at column ⌊u⌋ + 320, clamped to 0–639. In 16:9 and
  narrower shapes this is identical to the current rule. In wider shapes, U2A's left margin then
  shows the panorama's real columns, as ALKU's last frame does, where the current rule would
  repeat column 0.
- **§4.2.** Smooth uses `landscape::canvas`. The star rate and histogram are the whole
  panorama's (959 / 40,430 = 2.37%, against U2A's 430 / 16,640 = 2.58% over one region). The
  ±0.4-point test still passes either way. The ground below the band is AK-M2's (§4.2), not the
  blurred per-column mean, and U2A passes `centre` = 480. Past column 639
  (U2A's right margin in shapes wider than 16:9), the canvas mirrors instead of clamping.
- **§4.8.** `effects/u2a/src/canvas.rs` and the `U2ABG.UH` decode for drawing go
  away. `U2ABG.UH` stays as a test asset that pins `page(…, 320)`.
- **The hand-over test.** `the_handover_is_seamless`: ALKU at tick 5551 equals U2A at tick 0, at
  320×180, 180×320 and 420×180, in both styles.
- ALKU is implemented before U2A, so these are edits to U2A's drafts.

**U2A provides to ALKU:** nothing at run time. ALKU adopts U2A's unit convention (v = 1.2 per
200-line row) and its framing, so neither part has to adapt to the other.

### 4.10 Rendering

Per frame, one encoder:

1. In smooth, while text is visible: the glyph pass into the coverage target, cleared to 0.
2. One full-screen composite pass into `view`.

At most 4 text lines of about 17 glyphs each: the cost is negligible at 4K and ≥ 120 fps.

### 4.11 Out of scope

- The original's display machinery (§1): the 320 × 400 tweak mode, the start-address pan, the
  XOR delta lists, the palette alias and the copper.
- The invisible text writes (from t = 3236), the empty fifth batch, the final fade the release
  never runs, and the exit path.
- The 5953 line-399 artefact and the closing routine's page copies (ruling AK7).
- Any animation of the black opening or of the stars.
- The hand-over itself, as a composition: ALKU ends on U2A's first frame, and a later full-demo
  timeline simply plays them in a row.
- HDR, bloom and other post effects.

## 5. Testing

- **Music** (`srr-music`): the §3.1 anchors. If `U2A_START` exists, `U2A_START.skip ==
  ALKU_START.skip + 5552`.
- **CPU unit tests** (`effects/landscape`):
  - the panorama: 640 × 150, indices 0–52, the shipped entries 1–3;
  - `page(&p, 320)` through the palette gives the hold's SHA-256 `0a68ffb9…`;
  - `STAR_COUNTS` equals the histogram recomputed from the panorama (§4.2);
  - the canvas: the band rows equal the decoded picture. In the 400 rows above, the non-sky share
    is 959/40,430 within ±0.4 points and every non-sky texel is a star index. The rows below hold
    no black texel. Ground row g is band row `ground_source_row(g)` (149…122, mirror-repeating),
    scaled per channel to band row 149's mean over the ice; ground row 0 is band row 149.
- **GPU landscape test:** `landscape_smooth` at X and 1280 − X (X a position), with `centre` 480
  and 800, agrees within 1/255 (the mirror). `landscape_classic_at` on column and row boundaries,
  and 1/1024 short of them, is the cell after the boundary, panned 615 (so clamped at the right
  end), and black off the band.
- **CPU unit tests** (`effects/alku`):
  - the strip has 76 runs, and the release's row 29 is as §4.3 says;
  - each of the seven masks has §4.3's SHA-256;
  - the distance field (`srr_text::mask_stats` over ALKU's glyphs): per glyph, the area ratio is
    0.96–1.01, and every cell's round-trip coverage is within 1/3;
- **CPU unit tests** (`crates/srr-text`): the pad rule; a synthetic square's field is −(distance
  to the edge) inside and clamped to 2 outside; texels round-trip f16 within 1e-3; cells do not
  overlap;
  - the timeline: phases at 1134.9 / 1135 / 1561.9 / 1562; card 1's a at 1138 = 2 and at 1500 = 0
    (fade-out); P: k(2671) = 2 and k(2797) = 128; o(2677) = 0, o(2678) = 1, o(5548) = 319,
    o(5549) = 320; j(S_in + 64) = 64 and j(S_out + 64) = 0; `at(6000) == at(5549)`; smooth o is
    continuous and equals classic's at step ticks.
- **The exact port oracle** (`sha2` as a pinned dev-dependency). `reference::rgb(&Data, t)`, the CPU
  classic frame as 320 × 400 RGB bytes (round(v·255/63)), has the port's `.rgb` SHA-256 at:

| t | boot | what | `.rgb` SHA-256 |
|---|---|---|---|
| 0 | 404 | black | `fec9afb531a8e036eba1d81651896e1b2c1f78b0234dbadc8e7549563f09407b` |
| 1138 | 1542 | card 1's first light | `446a416680bc178a598e553df8195c962575f22628d58a98d15911f14841b1a8` |
| 1296 | 1700 | card 1 held | `6a27ec502abe606d39c25af842594335fb71d30e14a1f245e9492f3b4148cebe` |
| 1500 | 1904 | the flash | `9df0d0e087558f22a65cfec82e7ed94ba25504963b0f214eb0346115eb7c60db` |
| 1526 | 1930 | card 1 fading out | `5ca8d43534c3dca8ddcb53cc77491f14228c4a335bf047314e35d28078e3cbae` |
| 1896 | 2300 | card 2 held | `6a2de862df8de9a3d772813c91ec373d93da75b578c46f8386cef8bcdceabd46` |
| 2296 | 2700 | card 3 held | `5e3c38846788c1cc4d8d23c65dfdb620779d9691b598e97ee2d79a3f4f0f0bd3` |
| 2672 | 3076 | the picture's first light | `01f9ea4972cc20531452e628b9c3fb0f237603d73486ef80588fc4cc02b6389a` |
| 2746 | 3150 | fading in, o = 8 | `dcf1b5dde174eae82f3f29030925a86d02d169da942ee22f9853f8e87c76d5c3` |
| 2797 | 3201 | full | `ee6184e648d9df69de43a09fcde91e3c8aaf2b8f1d37e809a7fce9b360fcc7eb` |
| 3096 | 3500 | panning, no text | `299e082cfc21809b1a560c2c0b7cec3be6432cd8a52b27f02c2b5662c0b5c573` |
| 3426 | 3830 | batch 0 fading in | `678e61699b4d555c68365e2c837d7a4dbb2824b7b92cc588774ddcb223b01d8d` |
| 3596 | 4000 | batch 0 held | `17b3f115fdf0708245a0a817fbe5bcb39508a86682578bb78514ad4c6a66ca8d` |
| 3696 | 4100 | batch 0 fading out | `464856fb7da14b856031af0fbbb501766fcf37f4a59fbaadc36a0855a7f03256` |
| 4096 | 4500 | batch 1 | `97fb58c18315ab4ef1eeb6c178e073b0a101eddc35c509d763b4795df009aea3` |
| 4596 | 5000 | batch 2 | `f1909d2542987c42e880ab6da77e8b950e3a205c857f5284c0b3d5d2a72e97a2` |
| 5196 | 5600 | batch 3 | `d3922e1984b5d3ba29d521e99bd510b89bb2ee4a270e93a7408cedcbaccf8cf3` |
| 5496 | 5900 | late pan, no text | `9ac2768b3dcaad44bec5f3a6b332201e69ec794963213ec5bad3d511f90b09b6` |
| 5548 | 5952 | o = 319 | `df3275adb3c1fb19d785d9ef23f80425823c40d5292390758ff1f68092144355` |

  - At t = 5549 the reference's SHA-256 is
    `1e32279422c09e7a185bc13fb6295286a4f4e9df8c2eccd55d8cf0fefc22c4b4`. Boot 5953's dump
    equals it in every pixel except line 399's 224 (AK7; measured). Its even lines equal
    `page_rgb(…, 320)` (`0a68ffb9…`).
- **GPU classic against the reference.** Classic through `ORIGINAL_GRID` (u ∈ [0, 320) and
  v ∈ [−30, 210) onto a 320 × 400 target, one target pixel per original pixel) equals
  `reference::rgb` within 1/255 at all 19 ticks. At t = 5549, `HOLD_GRID` (320 × 200) equals the
  hold page within 1/255.
- **Golden images:** ticks 1296 (card 1), 2296 (card 3, the Dolby logo), 2730 (the picture fading
  in), 3550 (batch 0), 4600 (batch 2), 5200 (batch 3, the widest), 5420 (bare, late pan) and 5551
  (the end), at 320×180 and 180×320, in both styles: 32 PNGs. Every blessed PNG is looked at and
  compared by eye with the port's frame at boot 404 + tick.
- **Golden-free assertions:**
  - ticks 600 and 2600 are pure black, in both styles and both shapes;
  - ticks 5551 and 6000 equal tick 5549, in both styles and both shapes;
  - classic 180×320 at 3550: the rows above and below the band are pure black. Smooth 180×320 at
    3550: no pure black pixel in the top and bottom fifths, and at least one star pixel (a
    channel ≥ 100/255) in the top fifth;
  - classic is stepped: 320×180 ticks 3003.0 and 3007.9 are equal (o = 37), and 3011.0 differs.
    Smooth at 3003.0 and 3007.5 (half a pixel of pan) differs;
  - the flash: classic's brightest text pixel at 1500 is 255 against 251 at 1499. Smooth's at
    1500 is no brighter than at 1499;
  - wide classic (420 × 180) at 5551: the 50 columns left of the band are not all equal (they are
    the panorama's real columns).
- **Effect tests:** the name and duration. Rendering is a pure function of time: tick 4600 cold
  equals tick 4600 after 0, 3550 and 4599, in both shapes.
- **Export determinism:** two `SRR_EXPORT_LIMIT` exports give identical frames. The whole-part
  4K export is a hand check.
- **By hand:** live smoothness at 120 Hz and above on a native desktop, including the slow pan; a
  4K export of each shape; the text's edges at 4K, compared by eye with the original's at 12×.

## 6. Rulings to confirm

- **AK1 — music: block 1's alignment**, MUSIC0 order 0 with `skip` 4 (the port's `--part alku`
  and `--block 1` runs are identical). U2A's `skip` 5556 is ALKU's continued. Cost if wrong:
  the song's first 57 ms (polls 1–4, which play before ALKU's first frame in the demo) are not
  heard in a stand-alone ALKU. The alternative is `pre_roll` 4, which delays the audio 4 ticks
  against the picture.
- **AK2 — one shared landscape crate**, `effects/landscape`, from `HOI.U`, and U2A moves onto it.
  This is the §4.9 amendments: classic in wider shapes shows the panorama's real columns, and the
  smooth canvas's star statistics are the whole panorama's. Cost if wrong: two copies of the
  landscape, and a visible seam at the ALKU→U2A hand-over in wide and tall smooth shapes.
- **AK3 — recomposition:** fit_inside(320, 180) about the band, as U2A.
  - Classic keeps the original's black above and below the band (TC6, LZ8, UA5). In wider shapes
    it shows the panorama's neighbouring columns and repeats the edge past 0 or 639.
  - Smooth continues the sky with picture-statistics stars, continues the painted ground toward
    the viewer below (AK-M2), and mirrors past the panorama's ends.

  Cost if wrong: look only.
- **AK4 — continuous time in smooth.** The pan is o = (t − P)/9; the fades are linear in display
  units. Classic keeps the whole-tick steps (a pixel every 9 ticks, which is 12 output pixels at
  4K). Cost if wrong: classic's pan judders at 4K, as the original does.
- **AK5 — smooth drops the cards' one-frame flash** at each fade-out's start and the 63/64 dimming
  of the `>> 6` blend. Classic keeps both. Cost if wrong: look only.
- **AK6 — smooth text from signed distance fields** built from the original bitmaps. The
  bitmaps are weighted by the text palette's brightness and (since 2026-11-19, AK-T1) traced to
  vector outlines: area 99.9%, 99.1% of cells within 1/3 (it was: upsampled 8× with Catmull–Rom
  and cut at 0.5, area 98.6%, every cell within 1/3, but the edges waved). The font keeps the original's proportions (a pixel is
  1 × 0.6). The builder is the shared `crates/srr-text` (ruling, superseding
  CRED/ENDSCRL's CS3). Cost if wrong: the glyph shapes are reinterpretations at their edges;
  serifs and the logo's 1-pixel strokes are the risk, which the round-trip test bounds.
- **AK7 — ALKU ends on the landscape at pan 320**, held for ticks 5549–5551. The closing
  routine's 320 × 200 pages show the same image, so they are not modelled, and neither is boot
  5953's line-399 artefact. For one frame that line has 224 non-black pixels: 222 of (0, 0, 12),
  one (121, 121, 121) and one (255, 255, 255). Cost if wrong: none
  visible.
- **AK8 — the text stays at its original screen position**, centred on u = 160 at its original
  lines, in every shape, with no rescaling for 9:16. Cost if wrong: look only.
- **AK-M1 — the mirror test uses 1280 − X** (Task 5). X is a position (column c spans
  [c, c + 1)), so mirroring past column 640 takes X to 1280 − X; the test's first 1279 − X was off
  by one. Cost if wrong: none (a test's formula).
- **AK-M2 — the ground below the band (ruling, Task 6).** Smooth continues the painted
  ice toward the viewer in perspective (§4.2), at the band's last row's brightness, blurring
  with nearness, instead of a per-column constant. Shared, so U2A gets it. Cost if wrong: look
  only.
- **AK-M2a — the ground's source rows and parallax** (ruling, Task 6). The ground
  below the band repeats band rows 122–149 (clean ice), brightness-matched to row 149.
  `landscape_smooth` takes a `centre` argument, the panorama column at the view's centre that the
  ground is magnified about: ALKU 160 + o, U2A 480. The near ground's parallax reaches 3.7× the
  band's at the bottom of 9:16, as a translating viewer would see it. Cost if wrong: the ground's
  motion reads too fast. Pending the reviewer's motion check of
  `alku-smooth-2160x3840-t3000-3100.mp4`.
- **AK-M2b — the mirror-turn chevron** (ruling, Task 6). Where the mirror-repeated
  source rows turn (ground rows g = 28 and 56), the ground shows a chevron; it reads as a path
  curving away and is accepted. Cost if wrong: a visible symmetry artefact in 9:16.
- **AK-S1 — the glyph AA ramp uses the view's pixel scale** (Task 6): α = clamp(0.5 − d/s, 0, 1)
  with s the units per output pixel from the view transform, not `fwidth(d)` (§4.7 step 4).
  Deterministic across GPUs; `fwidth` gave 0.635% of a golden's pixels differing between Dozen
  and lavapipe, over the 0.5% rule. Cost if wrong: none for smooth's isotropic view.
- **AK-S2 — the glyph field is averaged over a 0.3-unit disc** (9 taps, Task 6), removing the
  0.28-unit row notches that read as stair-steps at 4K. Cost if wrong: corners round slightly
  (by up to 0.3 units). *Superseded on 2026-11-19 by AK-T1: the traced outline has no notches, and
  the field is sampled once.*
- **AK-S3 — `landscape_smooth` de-rings its Catmull–Rom** (Task 6): each level's result is
  clamped to the range of the 2 × 2 texels it interpolates, as CRED's CR4. Without it,
  undershoot around stars clamped to black. Shared, so U2A gets it. Cost if wrong: look only.
- **AK-T1 — the glyphs are traced outlines** (2026-11-19, the reviewer's note on ALKU: "Fonts have
  sharp edges but are wave and look a bit odd."). The shared glyph builder (`srr_text`, §4.7.1)
  traces each glyph's ink to a vector outline of straight lines and fillets and stores the exact
  distance to it; the parts sample the field once (§4.7 step 4). The 0.5 cut of a Catmull–Rom
  upsampling it replaces overshot about 7 % past a step, so stroke ends and serifs swelled into
  knobs, and followed the pixel art's staircases and hand-placed grey levels, so bowls waved
  (`a_bowl_turns_one_way` pins the cure: the o's outer edge turns one way only). CRED and
  ENDSCRL use the same builder; at the ink threshold 0.4 CRED's 4/9 pixels stay ink. Cost if wrong: the glyph
  shapes are reinterpretations at their edges; the round-trip test bounds them (area 99.9 %,
  99.1 % of cells within 1/3).
