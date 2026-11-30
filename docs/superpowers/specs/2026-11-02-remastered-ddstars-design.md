# Second Reality Remastered: DDSTARS

Date: 2026-11-02. Status: implemented (branch `remaster-ddstars`, 2026-11-02; approved by controller under the user's autonomy grant). Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface and its amended lifecycle, §3 time, music and output, §5 testing, §6 rules).
Nothing here changes the foundation.

## 1. Intent

DDSTARS is the demo's hidden part, played only by `SECOND U`: a field of blue-white stars rushing
at the viewer. The stars are drawn into a ring of 64 buffers that are never cleared, so each
frame shows the moving field together with its own copies from 64, 128, 192, … frames earlier.
The sky fills from sparse points to a dense blue haze. Twice, a text box rises out of a slot in
the lower middle of the screen ("A hidden part? No, just an experiment we left out…"), stays,
and sinks again. The original has no end.

The binding decisions of the foundation apply unchanged: 4K, ≥ 120 fps, 16:9 and 9:16 recomposed
natively (no bars, no crop), continuous time, the music unchanged (48 kHz enhanced), the look
chosen per effect with `--style smooth|classic`, a resemblance with creative liberties allowed,
and the effect a pure function of time.

### Choices made for this effect (stated, not asked)

- **The run is the port's `--part ddstars` run**, which in the port is identical to its
  `--block U` run: the same frames and the same per-tick music positions (both have
  `index_origin: "part"` and the music's `start_frame` 0; measured 2026-11-02, §3). The
  music is MUSIC0, restarted at order 70, as `SECOND U` does (`MAIN/U2.ASM:889-894`). It starts
  with the part's tick 0. There is no pre-roll and no skip (ruling DS1).
- **A finite length** (ruling DS2). The original runs until the viewer leaves. The remaster ends
  at tick **5,170** (73.77 s). That is where MUSIC0's order 77 ends and the module loops back to
  order 25. By then both text blocks have risen and sunk: block 1 is gone at tick 4,698.
- **One star model, two renderings.** The original's per-tick state (the 1,024-entry star table,
  its RNG, `starlimit` and the ring) is reduced to a closed form. Only the random `(x, y)` of each
  star's life needs a one-time replay (§4.1). A frame at tick `t` is then a union of whole
  passes of the star field (§4.2). `classic` draws that union with the original's integer
  projection on the original's 320×400 two-layer grid. In 4:3 it reproduces the port frame
  for frame. `smooth` draws the same union at continuous time, as anti-aliased stars with comet
  tails, culled by a compute pre-pass and drawn indirectly (ruling DS4, §4.8).
- **Recomposition by tiling** (ruling DS3). The original clips the field to its 320×200 view, and
  even inside that view its far stars only reach a central box. The remaster drops the clip and
  repeats the star square with a period of 1,024 in x and y, so 16:9 and 9:16 are filled with the
  same density as the centre. `smooth` tiles everywhere. `classic` keeps the original region
  exactly as the original draws it and tiles only outside it.

### Success criteria

1. `remastered --part ddstars` plays DDSTARS with its music, live, at any refresh rate, landscape
   or portrait. `--style classic` and `--style smooth` both work.
2. `--part ddstars --export out.mp4 --size 3840x2160 --fps 120` and `--size 2160x3840` write the
   whole part (5,170 ticks, 73.77 s) deterministically.
3. `classic` at 4:3 reproduces the port's indexed frames exactly: SHA-256 equal at the ticks of
   §5.
4. The fade, the stages of the field, the two text blocks and the end land on the ticks of §3,
   which are the port's.
5. The gate passes (tests, clippy `-D warnings` in debug and release, goldens).

## 2. Reference

The port is the reference for the maths, timing and data, and wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/ddstars.rs`: `Lcg`, `muldiv_tables`,
  `project`, `star_planes`, `fade_palette`, `Ddstars::{initial_stars, star_pass, risetext, blit,
  advance}`, and its tests;
- `SecondRealityRust/wiki/DDSTARS.md` and `docs/fidelity/ddstars.md`;
- the original `upstream/SecondReality/DDSTARS/STARS.ASM` and `KOE.ASM`;
- `SecondRealityRust/bins/secondreality/src/shell/music.rs` (`music_for_part("ddstars")` is
  `(Music0, 70)`; `MusicStart::for_part` with no anchor starts the music with frame 0);
- the asset `assets/DDSTARS/TEXTS.16`: 16,064 bytes, a 64-byte header, then 200 rows of 80
  bytes (plane 0's 40, then plane 1's 40). SHA-256
  `4a582ca51442dc2afb7f822c9b655c13361c86b4fc5dd22bcbda2805eab37912`.

**Measured** values below come from the port's release binary on 2026-11-02:
`secondreality --part ddstars --headless --no-audio --dump-frames … --positions …` (and the same
with `--block U`), plus a Python model of the port. The model's stateful form and its closed form
(§4.1–§4.2) both reproduce all 30 dumped `.idx` frames byte for byte. Those frames are ticks 0, 1,
2, 16, 32, 33, 100, 414, 415, 600, 1199, 1200, 1459, 1460, 1461, 1469, 1486, 1500, 1600, 1900, 2696,
2697, 2900, 3999, 4413, 4698, 4699, 4700, 5169 and 5170. The stateless composition also equals the
stateful one on 472 ticks, including every small-band transition.

## 3. Timeline

Ticks are counted from the part's start: the port's `--part ddstars` frame index. Frame `t`
shows the stars of the pass made at tick `t − 1` and the text of tick `t` (the text goes to the
displayed page, the stars to the back page; port module doc). `starframe = t + 1`.

| tick | event | how it is known |
|---|---|---|
| (before 0) | 100 opening passes (passes −100 … −1) fill units 37…63, 0…36 of the ring | port `init`; `emmpage4 = 36`, `starlimit = 412` after them |
| 0 | all black: the never-written page | measured: frame 0 is all index 0 |
| 1 | first stars (50 lit cells, 12 of index 3) | measured |
| 0–32 | palette fade, `b = min(8(t + 1), 255)`; 255 from tick 31 on | port `the_palette_fade_is_the_sources_thirty_three_ticks` |
| 0–899 | `staradd`: slots 0–511 move. The gate lets slot `i` draw when `512 − i ≥ limit`, with `limit = max(0, 411 − t)`, so every slot draws from pass 411 on | closed form, checked against the replay |
| 900–1199 | no pass: the ring replays, a 64-tick loop | `STARS.ASM:670-676` |
| 1199 | text block 0 is armed (`starframe` 1200) | port |
| 1200– | `staradd2`: all 1,024 slots move, and each event goes to units `u` and `u + 17` | port |
| 1455 | block 0's band opens (`A = 1`); at 1455 and 1456 (`A` 1, 2) the scanline-298 clear fires | model: `A` per §4.5 |
| 1469 | block 0's first ink, at scanline 293 (`A = 15`) | measured: 21 ink pixels |
| 1486 | `A = 32` (the reference's 1900 keyframe) | port fidelity §3 |
| 1499 | `limit = 1024` (`starframe` 1500): the field thins to slots 0–4 (4 events drawn at pass 1499), then refills 4 slots a pass. `limit` is 0 again from pass 1754 on | port |
| 1553–2599 | block 0 fully open, `A = 99` | model |
| 2600–2697 | block 0 sinks (`A` 98 → 1) | model |
| 2696, 2697 | `A = 2`, `A = 1`: `risetext`'s 80-byte clear blanks star scanline 298. It fires whenever `A ∈ {1, 2}`: also at 1455/1456, 3455/3456 and 4696/4697 | measured: scanline 298 is empty in the port's 2696 and 2697; the others from the model, fact-checked |
| 2698 | block 0 is gone (`A = 0`) | model |
| 3199 | text block 1 is armed (`starframe` 3200) | port |
| 3455 / 3464 | block 1's band opens; its first ink | model |
| 3553–4599 | block 1 fully open | model |
| 4697 / 4698 | `A = 1`; block 1 is gone | model |
| 5169 | the last frame: 39,256 lit star cells of 64,000 (61%), 13,735 of index 3 | measured |
| 5170 | MUSIC0 jumps from order 77 to order 25: the end (DS2) | measured: CSV |

The effect's duration is **5,170 ticks** (73.77 s). From 5,170 on, the state at 5,169.999 holds.

### 3.1 Music Start

- `DDSTARS_START = Start { song: "MUSIC0", order: 70, skip: 0, pre_roll: 0, tick_offset: <found> }`.
- Order 70 is the port's `music_for_part("ddstars")`. There is no pre-roll: the port's
  `MusicStart::for_part("ddstars", None)` is `{ frame: 0, waiting: 0, pre: 0 }`. MUSIC0's tempo
  patch is `sr_audio::Song::named("MUSIC0")`'s.
- `tick_offset` is pinned the GLENZ way: search 0..=20 for the value under which every anchor
  holds. The anchors are the last tick of a row and then the first tick of the next. Expect 1.

| effect tick | published (order, row) |
|---|---|
| 20 | (0, 0) |
| 21 | (70, 1), first |
| 32 | (70, 1) |
| 33 | (70, 2), first |
| 756 | (70, 63) |
| 757 | (71, 0), first |
| 3488 | (74, 41), the pattern break |
| 3489 | (75, 0), first |
| 5169 | (77, 63) |
| 5170 | (25, 0), first: the loop |

Measured from the port's positions CSV. `--block U` gives the same CSV line for line. Orders
72, 73, 74, 76 and 77 start at ticks 1504, 2251, 2999, 4050 and 4610. DDSTARS reads no music
position, so these anchors only pin the audio.

Ruling DS1 (to confirm). The real demo's restart clock starts at boot frame 408 and DDSTARS'
tick 0 is at boot 414, and the port's fidelity doc (§7) finds the hardware trace 22 frames ahead
of the port's run. The remaster follows the port (no `skip`), as the binding rule says the port
wins. Cost if wrong: the audio is up to about 0.3 s off the real demo, and no picture depends on
it.

## 4. DDSTARS remastered

### 4.1 The star model in closed form

Constants (`STARS.ASM`; port `ddstars.rs`). These are 1,024 slots `i = 0…1023`:

- **Initial depth** `z0(i) = (1023 − i) & 255`: four descending sweeps of 255…0.
- **Passes** `s` are integers. A pass is either `one` (`staradd`, walking slots 0–511) for
  `s ∈ [−100, 899]`, or `two` (`staradd2`, walking 0–1023) for `s ≥ 1200`. There is no pass for
  `s ∈ [900, 1199]` or `s < −100`. Pass `s ≥ 0` is made at tick `s`, and passes −100…−1 are
  `init_stars`' 100.
- **Walks** `W(i, s)` is the number of passes `≤ s` that walk slot `i`.
  - For `i < 512` it is `(min(s, 899) + 101) + max(0, s − 1199)`.
  - For `i ≥ 512` it is `max(0, s − 1199)`.
- **Depth after pass `s`**: `z = (z0(i) − 2·W(i, s)) & 255`.
- **Respawns.** Walk `w` respawns the slot, without drawing it, when
  `(z0(i) − 2(w − 1)) & 255 < 2`. The first respawn is at walk `⌊z0/2⌋ + 1`, then every 128
  walks. The life index is `L(i, w) = 0` if `w < ⌊z0/2⌋ + 1`, else `⌊(w − ⌊z0/2⌋ − 1)/128⌋ + 1`.
  A life is drawn on 127 of its 128 passes.
- **Lives' `(x, y)`.** Life 0 is the initial table: for `cx = 1024…1`, slot `1024 − cx` takes
  `x = (rng & 1023) − 512`, then `y` the same way. A life `L ≥ 1` takes the next two RNG values at
  its respawn. Respawns are processed in pass order and, within a pass, in slot order. The RNG is
  the port's `Lcg`: the 32-bit LCG `seed·0x343FD + 0x269EC3` from 0, returning bits 32–47 of the
  product. Its first returns are `0, 126, 25208, 45290, …`. **This replay is the only state**,
  run once at construction for passes −100…5169: 36,784 lives, 32–40 per slot.
- **The gate.** For a `one` pass, `limit(s) = max(0, 411 − s)`. For a `two` pass, `limit(s)` is 0
  for `s ≤ 1498` and `max(0, 1024 − 4(s − 1498))` from 1499 on. Slot `i` is drawn in a pass of
  `n` entries (512 or 1024) only if `n − i ≥ limit(s)`.
- **Projection** (`muldivy/x[z] = ((108 or 144) << 16) / (150 + 4z) >> 1`, integer). The row is
  `ρ = ((y·muldivy[z]) >> 14) + 100` and the column `c = ((x·muldivx[z]) >> 14) + 160`, both
  computed in `i32` (`>>` is the floor). The original keeps `0 ≤ ρ ≤ 99` and `0 ≤ c ≤ 319`. The
  extended form keeps `ρ ≤ 99` only. In the continuous form, `ρ = 100 + 216·y/D` and
  `c = 160 + 288·x/D`, with `D = 150 + 4z`.
- **Planes by depth**: `z ≥ 180` sets plane 0 (index 1), `110 ≤ z < 180` sets plane 1 (index 2),
  and `z < 110` sets both (index 3).

Checked: `events(s)` from this closed form equals the port's stateful `star_pass` write list for
every pass −100…5299 (0 mismatches). With the extended bounds there are 2,226,943 events over
passes −100…5299, against 1,058,008 with the original's.

### 4.2 A frame is a union of passes

Each event of pass `s` is ORed into unit `u(s) = (37 + s) & 63`, and from 1200 on into
`u(s) + 17` as well. No unit is ever cleared. Frame `t ≥ 1` shows unit `u(t − 1)` on the top
half and unit `u(t − 1) + 32` mirrored on the bottom half, both as they stand after pass `t − 1`.
So **frame `t` is the union of four families of whole passes**:

| family | passes `s` (each `≥ −100`, stepping by 64, only passes that exist) | half |
|---|---|---|
| top | `t − 1, t − 65, …` | top |
| top echo | `t − 18, t − 82, …`, `two` passes only | top |
| bottom | `t − 33, t − 97, …` | bottom, mirrored |
| bottom echo | `t − 50, t − 114, …`, `two` passes only | bottom, mirrored |

Every member is the whole star field at an earlier tick, so the "deposit" is not a static haze:
it is the field's own delayed copies, all moving. At `t = 5169` the families hold 79, 62, 77 and
62 passes. Frame 0 is black (the page shown at tick 0 was never written).

On the 400-line screen, a top-half event at row `ρ` lights scanline `2ρ`. A bottom-half one lights
scanline `398 − 2ρ`. Odd scanlines never hold stars.

### 4.3 Screen and recomposition

- **The reference frame** is the 4:3 frame, 320 × 240 square units. Column `c` spans
  `[c, c + 1)` and scanline `q` spans `[0.6q, 0.6q + 0.6)`. Every style uses
  `Framing::fit_inside(320.0, 240.0)`, centred.
- **The grid** (classic) is the set of cells, 1 column × 1 scanline, that covers the output:
  - 320×180 (16:9) gives columns −54…373 (428) and scanlines 0…399;
  - 180×320 (9:16) gives columns 0…319 and scanlines −275…674 (950);
  - any 4:3 output gives the original 320 × 400. Compare with a 1e-9 tolerance.
  - The GPU composite looks a pixel's cell up with a 1/1024-cell bias (§4.4).
- **Tiles** (DS3). Star `(x, y)` is also drawn at `(x + 1024a, y − 1024b)` for
  `a ∈ [−A, A]` and `b ∈ [0, B]`, with
  `A = max(0, ⌈(hw·1170/288 − 512)/1024⌉)` and `B = max(0, ⌈((100 − ρ_top)·1170/216 − 512)/1024⌉)`.
  Here `hw` is the output's half-width in columns from 160, `ρ_top` its top edge in 200-line rows,
  and 1170 is `D` at `z = 255`. That gives `A = B = 1` for 4:3, 16:9 and 9:16, so 6 tiles.
  `b < 0` would only add `y > 0`, which never draws. `A` and `B` are clamped to 8, so the `i32`
  products stay below 2^31 (8,704 × 31,457 ≈ 2.7 × 10^8).
- **Why tile.** Measured on the model, as the share of lit cells in the top unit:

  | tick | original centre | original cols 0–19 | untiled 9:16 rows −137…−69 | untiled 16:9 sides | tiled far rows −137…−100 | tiled cols −20…−1 |
  |---|---|---|---|---|---|---|
  | 600 | 0.031 | 0.015 | 0.003 | 0.011 | 0.031 | 0.033 |
  | 2900 | 0.382 | 0.253 | 0.047 | 0.133 | 0.371 | 0.368 |
  | 5169 | 0.642 | 0.472 | 0.104 | 0.278 | 0.634 | 0.634 |

  Without tiles the recomposed areas would be a sparse frame around a dense box. With tiles they
  match the centre.
- **classic** draws tile (0, 0) everywhere, and the other tiles only into cells outside the
  original region (columns 0–319 and scanlines 0–399). So the original region is always exactly
  the original. In 16:9, late in the part, the side edges show a density step: the original's
  own edge falloff (0.47 at columns 0–19) against the tiled sides (0.63). In 9:16 there is only a small step at the original's top corners (over all 320 columns, rows 0–9
  measure 0.603 against 0.626 for tiled rows −10…−1, about 4%, from the original's x-edge falloff).
- **smooth** draws every tile everywhere, the 4:3 output included. That also fills the original's
  thinner far-field edges.
- **The text** sits in the original frame in every shape: 320 columns wide, its band ending at
  scanline 293.

### 4.4 Classic

- The grid at whole tick `t = ⌊ticks⌋` holds, per cell, plane bits from the four families'
  events (§4.2), projected with the integer tables and the tiles of §4.3. An event lands in cell
  `(c, 2ρ)` (top) or `(c, 398 − 2ρ)` (bottom), with OR semantics.
- Text, on odd scanlines only (§4.5): `index = 4 | p0 | p1 << 1` from `TEXTS.16`. Where `A ≤ 2`
  (`A ∈ {1, 2}`), star scanline 298 is black, inside the original columns.
- The index then takes the faded palette (§4.6). The odd scanlines outside the text are black: the
  original's scanline look is kept.
- In 4:3 the result is the port's `.idx` frame, cell for cell (§5).
- The composite finds a pixel's cell as `⌊x + 1/1024⌋` and `⌊y/0.6 + 1/1024⌋`. At some output
  sizes pixel centres fall exactly on cell edges (at 320×180, every ninth row and every third
  column), where drivers round differently. The fixed bias keeps every pixel centre off them and
  moves no cell centre.

### 4.5 The text wipe

With the marks `M₀ = 1199` (source row 1, `startxtp0 = 80`) and `M₁ = 3199` (source row 101):
`k = t − M + 1` for the latest mark `M ≤ t`, and `A(t) = min(−256 + k, 99, 1500 − k)`. The
counters cap at 99 and floor at 0. Before 1199 there is no band.

- **classic** (port `risetext`, as the composition shows it): for `A ≥ 5`, source rows
  `src0 + m` for `m = 0 … A − 5` go to odd scanlines `2(150 − A) + 3 + 2m`, so the last is always
  293. The rows above and below the band are black (they always are on odd scanlines).
  `A ∈ {1, 2}` adds the scanline-298 clear. `A ∈ {3, 4}` shows no text.
- **smooth**: `A` is continuous (`k = ticks − M + 1`). Source row `src0 + m` (continuous `m`)
  covers `y ∈ [0.6(303 − 2A + 2m), +1.2)` units: full-height rows, no interleave. The visible
  window runs from the band's top `0.6(303 − 2A)` to the slot at `0.6·294 = 176.4` units, so the
  text scrolls up out of the slot with sub-pixel motion. Over the window's 320 columns, a 50%
  black panel dims the stars, standing in for classic's interleaved black rows. **Ruling DS6:**
  the panel's vertical edges are feathered, fading from 50% at columns 0 and 320 to nothing 16
  units outside them (smoothstep), so a frame wider than 4:3 shows no hard-edged box; at 4:3 and
  narrower the feather is off screen. Classic is unchanged. On top goes the
  ink: sharp-bilinear coverage of the 2-bit source (`α = smoothstep(0.5 − w, 0.5 + w, bilinear(ink))`,
  with `w` one output pixel in source units), coloured with entries 5–7. The panel and ink show
  while `A > 4`, faded in over `A ∈ [4, 5]`.

### 4.6 Palette

Entries are 6-bit values (`STARS.ASM:559-648`):

- entries 1, 2 and 3 are `(17, 21, 26)`, `(25, 32, 38)` and `(42, 53, 63)`, each scaled by `b/256`;
- entries 0 and 4 are black;
- entries 5, 6 and 7 are `(10, 20, 35)`, `(20, 30, 45)` and `(30, 40, 60)`, never faded.

The styles differ as follows:

- **classic** uses `b = min(8(t + 1), 255)` and `(c·b) >> 8` (truncating), so the final entries
  are `(16, 20, 25)`, `(24, 31, 37)` and `(41, 52, 62)`.
- **smooth** uses `b(τ) = clamp(8(τ + 1), 0, 255) · min(τ, 1)` without truncation. It is 0 at
  `τ = 0` and 16 at `τ = 1`, matching classic's black tick 0.

Colours are divided by 63 and decoded with `srr_gpu::srgb` (WGSL via
`srr_gpu::srgb::with_wgsl`, CPU checks via `srr_gpu::srgb::decode`).

### 4.7 Smooth stars

- **Continuous copies.** With `τ = ticks`, `t = ⌊τ⌋` and `f = τ − t`, each family member at
  integer pass `s` (§4.2, built at `t`) is drawn at depth `z_c = z(s) − 2f`. That is the same
  life, extrapolated linearly toward the next pass. At `f = 0` it is classic's event set, unrounded.
  At `τ → t + 1` it meets the member `s + 1` of the next tick's list. A member exists while
  pass `s` exists, so copies drop out across the 900–1199 gap and at respawns, as in the
  original.
- **Position**: `x_ref = 160 + 288·X/D_c` and `ρ = 100 + 216·Y/D_c`, with `D_c = 150 + 4z_c`. The
  top-half centre is at `y = 1.2ρ − 0.3` units and the bottom one at `y = 239.7 − 1.2ρ`. That is
  the mean centre of classic's dots, mirrored about 119.7.
- **Shape** (liberty, ruling DS5): an anti-aliased disc of radius `r = 0.37 + 0.10·(1 − z_c/255)`
  units at full intensity (the head), with a dim **comet tail** to the position at `z_c + 2` (one
  pass earlier along the same ray). The tail is the capsule of the same radius around the segment,
  at intensity `TAIL_GAIN·(1 − u)^2` with `TAIL_GAIN = 0.08` and `u` 0 at the head and 1 at the
  tail. A fragment takes `max(head, tail)` times the gate's opacity. A far star is a round dot;
  a near one (up to about 52 units a tick at `|x| = 512`, `z = 0`) trails a faint streak.
- **Ruling DS5 (amended).** smooth's mean linear luminance (Rec.709, of the decoded output) is
  within ±15% of classic's at ticks 1,000, 2,900 and 5,000, measured at 1280×720 and 720×1280
  (4K is the target). The 320×180 and 180×320 goldens are not held to it: one output pixel spans
  1.33–1.78 reference units there. The first shape (`r = 0.45 + 0.35·(1 − z_c/255)`, a linear
  full-intensity tail) measured 1.8–4.2× classic; the shape above measures 0.87–1.08.
- **Colour**: entries 1–3 blended by depth, with linear ramps over `z_c ∈ [172, 188]` (1 ↔ 2) and
  `[102, 118]` (2 ↔ 3), in display values, then decoded.
- **The gate fades in**: opacity `clamp(n − i − limit_c(s + f) + 1, 0, 1)`, where `limit_c` is
  `limit` interpolated linearly between passes. Inside a pass the opacity is 1 or 0, as in
  classic. The jump at 1499 stays a hard cut (the original's stage).
- **Blending is `Max`** per channel, into the target's MSAA view. It is order-independent, so it
  is deterministic, and dense haze saturates at the brightest star colour as OR does, instead of
  blowing out.

### 4.8 Rendering

One WGSL module, `effects/ddstars/src/ddstars.wgsl`, with all star arithmetic on the GPU. Two
storage buffers are uploaded once: the lives' `(x, y)` packed as `i16`×2 in a `u32`, and a
1,025-entry per-slot offset into them (slot `i`'s lives are `xy[offset[i]..offset[i + 1]]`). The muldiv tables (2 × 256) are a uniform array, and
`TEXTS.16` is an `R8Uint` 320×200 texture of 2-bit values.

A per-frame uniform block holds:

- `t` and `f`;
- the style;
- the four families' pass lists, as one array of at most 400 `(s, family)` entries;
- the tiles `A` and `B`;
- the grid `(c0, q0, cols, rows)`;
- the reference-to-NDC transform;
- `b`;
- the text block, `A`, and the scanline-298 flag.

A star index decodes to (member, tile, slot). Every function of §4.1 is evaluated on the GPU.
In classic, the vertex shader evaluates it and a culled point (no pass, a respawn, the gate,
`ρ > 99`, the mask) is placed outside the clip volume. In smooth, a compute pre-pass evaluates it
(ruling DS4).

- **classic**: a point-list pass, one vertex per event, into an effect-owned `Rgba8Unorm` grid
  texture of the grid's size, 1 sample, cleared to 0. A star writes `(plane0, plane1, 0, 0)` with
  `Max` blending, which is OR per plane. Then a full-screen composite into the target reads the
  grid cell under each pixel (`textureLoad`), adds the text on odd scanlines and the
  scanline-298 clear, and applies the palette and the decode. The grid texture is recreated only
  when the grid's size changes.
- **smooth** (ruling DS4): a **compute pre-pass** runs one thread per (member, tile, slot). It
  evaluates §4.1 and §4.7, culls stars that are absent, gated, respawning or off-screen (the
  comet's bounding box outside the output), and writes each star's comet record (head, tail,
  radius, depth, opacity; opacity 0 when culled) into the star's own slot of a storage buffer. A
  triangle-strip pass then draws one instance (4 vertices) per slot, the culled ones without area,
  with `Max` blending into `msaa_view`, resolved into `view`. `Max` is order-independent in exact
  arithmetic, but the records stay in star order anyway: an earlier design appended survivors
  through an atomic counter, and on Dozen (RTX 3090) 4-sample renders of the comets in a changing
  order differed by 1/255 at a few pixels from frame to frame. Then the text panel and ink are
  alpha-blended in the same render pass.
- **Cost**: at tick 5,169 the members number 280, so there are 280 × 1,024 × 6 ≈ 1.72 M
  evaluations. They are not mostly trivial culls: at 16:9, 1,158,219 pass the gate, respawn and
  `ρ` tests, and 91,450 are on screen (160,815 in 9:16), measured on the CPU mirror
  `comets::on_screen` and equal to the GPU counter. The cull's box is the drawn quad's: the head
  and tail widened by `r` plus one output pixel. (The fact-check's 88,989 and 155,986 used a box
  without that widening.) The compute
  pass does the evaluation once, and only the 90–160 k survivors are rasterized. Classic's
  1.72 M points stay a point-list pass (1 pixel each, into a grid of at most about 300 k cells).
  Measured on Dozen at 4K, 4 samples, near tick 5,169: smooth 16:9 median 3.8 ms, p95 4.1 ms;
  smooth 9:16 median 5.5 ms, p95 7.2 ms, max 7.9 ms; classic about 0.9 ms. The 8.33 ms budget of
  120 fps holds, but 9:16 at 4K leaves a thin margin (about 0.4 ms at the worst frame).
- **Comet buffers**: sized on the first smooth frame for the run's busiest frame (280 members,
  at tick 5,169) at the output's tiles, so a playback at one size allocates them once; they are
  regrown only when a new output shape needs more tiles, and never shrunk.

### 4.9 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks | continuous |
| stars | 1 cell (1 column × 1 scanline), integer tables | AA discs with 1-pass comet tails, sub-pixel |
| scanlines | stars on even, text on odd, odd black | none: full-height stars and text |
| colour | 3 depth bands, 6-bit truncated fade | blended across the band edges, continuous fade |
| recomposition | original region exact, tiles outside it | tiles everywhere |
| gate | per pass | fades in over one pass |
| text | odd scanlines, `A` whole, scanline-298 quirk | continuous scroll, sharp-bilinear ink, 50% panel, feathered edges (DS6) |
| blending | OR (per-plane `Max`) | `Max` |

### 4.10 Out of scope

- The real demo's music phase (DS1) and any exit: the player ends at 5,170 (DS2).
- The original's 16-colour planar mode, CRTC and set/reset tricks. These are modelled by the
  composition, not emulated.
- The star clip under the text: it is assembled out of the shipped build (port D24), and it is
  not drawn in either style.
- The packed-EXE details, EMS paging and `POLYEGA.ASM` (never called).
- HDR, bloom and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/ddstars`):
  - The LCG's first twelve returns and the table's head
    `(255,−512,−386), (254,120,−278), (253,278,244), (252,125,182)` (port test).
  - The tables: `muldivy` at z 0, 1, 109, 110, 179, 180, 255 is
    `[23592, 22980, 6039, 5998, 4086, 4067, 3024]`, and `muldivx` at 0, 110, 255 is
    `[31457, 7997, 4032]`.
  - The projection: `(0, 0, −69)` lands at row 0, column 160, and `(0, 0, −70)` is rejected
    (row −1, which wraps to 65,535 as a `u16`). `(255, −512, −512)` lands at row 5, column 34. Extended: `(0, 0, −512)` is row −638,
    and `(0, ±x)` gives columns 1141 for x = 511 and −824 for x = −512.
  - The closed form against a port-style stateful replay (`star_pass` adapted): equal write lists
    for every pass −100…5169. `W`, `limit` and the lives' counts as in §4.1.
  - `A(t)` at the ticks of §3. The families at 5169 hold 79, 62, 77 and 62 passes.
  - The palette at ticks 0, 31 and 33, and its final entries (§4.6).
  - **The port oracle.** The CPU classic frame (4:3, with text) has the SHA-256 of the port's
    `ddstars_TTTTTT.idx` at ticks 0, 1, 600, 1199, 1459, 1469, 1486, 1500, 1600, 2696, 2697,
    2900, 3999, 4698 and 5169 (hashes in the plan).
  - The grids and tiles for 320×180, 180×320, 320×240 and 1600×1200 (§4.3).
- **Music** (`srr-music`): the §3.1 anchors.
- **GPU** (golden-free):
  - classic at 1600×1200 (5 × 3 pixels a cell) equals the CPU frame cell for cell at ticks 1486
    and 2697;
  - the classic grid texture read back at 320×180 and 180×320, tick 2900, equals the CPU
    extended grid;
  - tick 0 is black in both styles and shapes;
  - in 9:16 at tick 2900, both styles' lit share in the output's top fifth is within ±30% of
    the middle fifth's;
  - smooth at tick 1600 shows ink-coloured pixels inside the text window and none below the slot.
  - DS5: smooth's mean linear luminance divided by classic's is within 0.85–1.15 at ticks 1000,
    2900 and 5000, at 1280×720 and 720×1280;
  - the smooth comet count read back from the GPU equals `comets::on_screen`.
- **Golden images**: ticks 600, 1486, 1600 and 2900, at 320×180 and 180×320, both styles
  (16 PNGs). Each blessed PNG is looked at and compared by eye with the port's frame at the same
  tick (`.rgb`, 320×400).
- **By hand**: live smoothness at 120 Hz and above, on a native desktop.
