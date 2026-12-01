# Rulings made while fixing the plasma (2026-11-13)

Two faults the reviewer saw in PLZPART: the picture cut to a new pattern the instant a drop began, and
the grey plasma showed bands.

## The switch

- Ruling: at a palette switch the plasma keeps walking; the new INITTABLE row is loaded at drop step 65 (switch tick T + 64), not at T — evidence: the original stores only `il`/`ik` at the switch (PLZ.C:79-93) and copies them into the live `l`/`k` in COPPER.ASM `initpparas` when `cop_drop == 65`, confirmed by disassembly of the shipped binary — cost if wrong: the four plasma-1000 goldens are re-blessed again.
- Ruling: here the original binary overrules the faithful port, which loads the row at T (`plasma.rs:155-156`); CLAUDE.md's "the port wins" is about a plan's expected value against the port, and the port itself is wrong on this — cost if wrong: none for the remaster; the port keeps its early load until it is fixed there.

## The banding

- Ruling: the bands are 8-bit quantisation, not the plasma's maths. Every effect renders linear `Rgba16Float`; the one final pass (`crates/srr-gpu/src/tonemap.wgsl`) wrote 8 bits with no dither, and the grey palette spans only display codes 0..125, so a full 4K screen has about 125 steps to share — cost if wrong: the noise is harmless where there were no bands.
- Ruling: `srr_gpu::Dither { Off, On { phase } }` replaces the tonemap's `bool`. `On` adds, in sRGB-encoded space just before the write, triangular noise of ±1 destination step from two interleaved-gradient-noise samples (Jimenez 2014), the same on r, g and b. The unused 4×4 Bayer ±0.5 step branch is removed — cost if wrong: a different noise is a change to one shader function.
- Ruling (review): the noise amplitude falls from a full step, 0.75 of a step from black or white, to a quarter step at the end itself, so pure black is code 0 and pure white the top code in every pixel. Evidence: with the full amplitude the clamp kept the inward half of the noise and a cleared 0.0 field had 6330 of 65536 pixels at code 1 (test `dither_leaves_pure_black_and_pure_white_alone`, before the fix); letterbox bars and fades to black would have flickered. A quarter and not just under a half: an sRGB destination re-encodes in hardware, which may round by more than half a step — cost if wrong: the mean within 0.75 of a step of either end is off by up to about a tenth of a step.
- Ruling: the two noise samples take their gradient along different axes (`ign(q)` and `ign(q.yx + c)`); a second sample at a shifted position is the same sawtooth plus a constant, so the sum would not be triangular — cost if wrong: none measured (below).
- Ruling: the phase moves the noise position by `5.588238 × (frame mod 64)` pixels on both axes; phase 0 is the static pattern — cost if wrong: a visible 64-frame cycle would need a longer one.
- Ruling: `Off` is its own fragment entry point (`fs`) and pipeline layout; the noise parameters are bind group 1 of the dithered pipeline only. Goldens (`render_to_rgba`, `RgbaOut::tonemap`), classic and export get the bytes they always did; no golden changed — cost if wrong: none.
- Ruling: a 10-bit surface (`Rgb10a2Unorm`) is dithered too, with a step of 1/1023 (`srr_gpu::output_step`) — cost if wrong: noise of a quarter of an 8-bit step where none was needed. Superseded for the player the same day: see "The dither in a 10-bit window" below.
- Ruling: `--dither off|static|temporal`, default `temporal` with `--style smooth` and `off` with `--style classic`; an explicit flag wins in both — cost if wrong: one default to flip in `DitherMode::default_for`.
- Ruling: export and `--frames` are never dithered and ignore `--dither` (said in `--help` and the README): exports stay deterministic and equal to the golden path, and video encoders spend bits on per-frame noise — cost if wrong: an exported video keeps the bands; a later `--export-dither` would be the fix. Superseded on 2026-11-29 (ruling DS11, demo-sequence spec §7.2): `--dither` applies to `--export` and `--frames` when given; without it they are still undithered.
- Ruling: the menu is an 8-bit image blitted by `MenuBlit`, not tonemapped, so it has nothing to dither and is unchanged — cost if wrong: none.

## Measured (`crates/srr-gpu/tests/headless.rs`, Dozen on an RTX 3090)

- A horizontal ramp of 4 display codes over 1024 px: the longest run of one value is 255 px (from code 40) and 264 px (from code 100) plain, 15 px dithered, at phases 0, 1 and 37.
- A flat 256×256 grey between two codes: the dithered mean is within 0.06 code of the true value through the shader's encode (`Rgba8Unorm`, what the player uses) and within 0.09 through the hardware's (`Rgba8UnormSrgb`), at true codes 3.30, 60.30, 100.27, 124.27 and 200.23; plain gives the whole field the nearest code.
- Dithered pixels differ from plain by at most 2/255, alpha is untouched, greys stay grey.

## As smooth as possible (later the same day)

The request: "Let's use floating point palette, a 10bit window and temporal dithering. I want the modern plasma effect to be smooth." Temporal dither was already the smooth style's default (above); the other two were done on branch `smooth-plasma`.

### Real-valued palettes (smooth only)

- Ruling: `PTAU.INC` is not only data. `PLZ.C:164-167` wrote it: `ptau[0] = 0`, then `ptau[a] = cos(a*DPII/128 + 3.1415926535)*31 + 32` into a `char`, which truncates. The formula truncated reproduces all 128 other entries exactly (test `the_generating_formula_truncated_is_every_ptau_entry`), so the smooth style uses the formula and not the table's knots — cost if wrong: none; the test fails if the table and formula ever part.
- Ruling: the table truncates, it does not round, so the formula itself is up to a whole step above the table. The smooth value is the real construction less half a step (zero stays zero): truncation lowers a value by half a step on average, and `value − ½` is within half a step of `⌊value⌋`. The centring is applied once, at the end: the classic's `ptau[a] / 2` is `⌊formula(a) / 2⌋`, so pals[2] is `formula(a)/2 − ½`. Halving the already-centred ease instead was tried first and was up to 0.75 of a step from the classic — cost if wrong: the smooth plasma is a quarter step brighter in the grey section.
- Ruling: `ptau[0]` stays the original's 0 (the formula gives 1.04 there), so black stays black. pals[0] and pals[1] therefore step from 0 to 0.54 of a 6-bit step between `ptau[0]` and `ptau[1]`, where later neighbours are about 0.1 apart; half a step is the least the bound allows, since the classic goes 0 → 1 there. The shader interpolates between entries, so this is a steeper segment, not an edge. pals[2] has no such step (0 → 0.02) — cost if wrong: a faint kink at the darkest red and blue.
- Ruling: pals[4]'s integer index `a*64/75` and its `*8/10`, `*9/10` are real too. That moves entries by up to 2.18 steps from the classic, outside the half step held for pals[0..4]; a real index cannot stay within half a step of a floored one where the ease climbs 1.5 steps per index. pals[3] and pals[4] are never shown (the plasma exits at the third drop's step 65, before a fade) — cost if wrong: none visible.
- Ruling: the smooth fade already interpolated in `f32` from white or black to its target and never rounded to six bits; it now ends on the real-valued target. The upload is `f32` into a storage buffer and the target `Rgba16Float`: nothing on the way quantises before the tonemap — cost if wrong: none.
- Classic is untouched: its tables, accumulators and goldens are byte for byte what they were.

Measured:

- pals[2]'s two grey ramps (entries 64–191, 127 intervals): 65 flat intervals before, 1 after (the top, where the rising and the falling ramp meet on the same value).
- Equal neighbouring entries in a whole table (255 intervals), classic → smooth: pals[0] 45 → 3, pals[1] 39 → 3, pals[2] 193 → 129, pals[3] 102 → 66, pals[4] 152 → 107. What remains is the joins between runs and the constant runs (pals[2]: black in 0–64 and 191–255).
- Largest distance from the classic, in 6-bit steps: 0.5 for pals[0..4] (asserted), 2.18 for pals[4].
- No golden changed. The six `plasma-*-smooth-*` goldens differ from the new frames by at most 2/255 in any channel (mean 0.27–0.65 of a code), no pixel by more than the 3/255 tolerance, so they were not re-blessed.
- One 3840×2160 smooth frame of the grey section (`--part plzpart --frames DIR --size 3840x2160 --fps 1 --limit 37`, frame 000033), runs of identical pixels along rows, before → after: longest 2058 → 2006 px, median run 11 → 14 px, pixel-weighted median 104 → 84 px, distinct colours 108 → 109. The export is undithered 8 bits and the grey palette spans display codes 0–125, so the frame keeps its 8-bit runs either way; the palette count above is the number that changed. The long runs are the black of the constant entries.

### A 10-bit window

- Ruling: `choose_format` takes `Rgb10a2Unorm` when the surface offers it, else what it chose before. The format has no sRGB twin, so it is its own view and the tonemap shader encodes into it, as into the 8-bit non-sRGB view — cost if wrong: `--bit-depth 8`.
- Ruling: `--bit-depth auto|8|10`, default `auto`. `8` is the old choice and avoids the 10-bit format unless the surface offers nothing else (it then prefers even a hardware-encoded 8-bit sRGB format); `10` is `auto` with a note on stderr when the surface has no 10-bit format — cost if wrong: one default to flip.
- Ruling: export is unaffected and stays 8-bit.
- The tonemap needed no change: `output_step` already gave 1/1023 for the format. (Changed by review; next section.)

Measured (`crates/srr-gpu/tests/headless.rs`, Dozen on an RTX 3090; an `Rgb10a2Unorm` texture renders and reads back headlessly there):

- A ramp of 4 display codes over 1024 px: 5 distinct levels in 8 bits, 17 in 10, from code 40 and from code 100.
- Dithered 10-bit pixels differ from plain by at most 1/1023 (the test allows 2), over the whole range and over the slow ramp; about a third of the pixels move; greys stay grey; the two alpha bits are untouched.
- Pure black and white stay 0 and 1023 in every pixel; a flat field between two codes has a dithered mean within 0.05 of a 10-bit step of the true value on Dozen.
- The conversion to 10 bits is the adapter's and is not exact. On lavapipe (CI) plain values on the slow ramp are up to 0.88 of a step below the true code (Dozen: 0.58) and the dithered mean of a flat field is up to 0.34 of a step off, so the tests hold plain values to within one step and the mean to within half a step; the first form of these tests (exact rounding, mean within 0.1) passed on Dozen and failed on lavapipe.
- Not measured: a 10-bit swapchain on a real display. The local surface (WSLg through Dozen) offers no 10-bit format, and the player there reports `surface Bgra8Unorm viewed as Bgra8Unorm` with and without `--bit-depth 8`. The half floats of the `Rgba16Float` target are about 0.18 of a 10-bit step apart at display code 100, so the target is finer than the surface, but not by much.

### The dither in a 10-bit window (review)

A reviewer's finding, verified: a surface that lists `Rgb10a2Unorm` says nothing of the display. wgpu 30.0.1 lists it always on DX12 (`wgpu-hal/src/dx12/adapter.rs:1337-1343`) and on Metal wherever the format can be rendered to (`metal/adapter.rs:438-444`), so `auto` takes 10 bits on every Windows and macOS machine. Where the desktop or the panel link then reduces the picture to 8 bits, noise of 1/1023 is a quarter of the step being rounded and the bands that `--dither temporal` removed come back.

- Ruling: the player's dither in a 10-bit buffer is one 8-bit step (1/255) unless the display is known to show 10 bits: `Surface::display_hdr_info(..).bits_per_color >= 10` (DXGI only; asked once when the window is made), or `--bit-depth 10` (`app.rs` `dither_step`). The startup line on stderr prints the reported bits and the step — cost if wrong: on a true 10-bit display that does not say so, noise of about four 10-bit steps where one would do; `--bit-depth 10` is the remedy.
- Ruling: `--bit-depth 10` now means "the display shows 10 bits" (a 1/1023 dither), not only "as `auto`, with a note". Banding with it is the sign that the display does not — cost if wrong: one flag's meaning.
- Ruling: `Tonemap::with_dither_step(gpu, format, step)`; `Tonemap::new` is it with `output_step(format)`. The shader's `DitherParams` gains `end`, the amplitude at exact black and white in noise steps, which is a quarter of a step of the destination and no longer of the noise. Evidence: with a quarter of the 8-bit noise step, a cleared black 10-bit field had 6330 of 65536 pixels at code 1 (test `eight_bit_noise_in_a_ten_bit_buffer_leaves_black_and_white_alone`, before the shader change). Where noise and destination steps are equal `end` is exactly 0.25, as before — cost if wrong: none for 8-bit destinations.
- Export, goldens and classic are untouched: they do not dither (an export does when `--dither` is given, since ruling DS11).

Measured (`crates/srr-gpu/tests/headless.rs`, Dozen on an RTX 3090; the 10-bit buffer is read back and reduced to 8 bits on the CPU, to the nearest code and by dropping two bits, which agree below 10-bit code 510):

- A ramp of 4 display codes over 1024 px, dithered, then reduced: longest run 192–205 px with 1/1023 noise, 15 px with 1/255 (from codes 40 and 100, phases 0, 1 and 37).
- Flat fields at eight places across the band between codes 100 and 101, dithered, then reduced: the mean error runs from −0.371 to +0.192 of an 8-bit code with 1/1023 noise (a swing of 0.564: the band) and from −0.092 to −0.089 with 1/255 (a swing of 0.003). The constant −0.09 is the reduction's own offset (1023/255 is not 4).
- With 1/255 noise the 10-bit pixels are at most 4/1023 from plain; black and white are 0 and 1023 in every pixel at six phases.
- On lavapipe (CI): runs of 192–208 px against 15 px; the mean error from −0.386 to +0.173 (a swing of 0.559) against −0.108 to −0.103 (0.005); at most 4/1023 from plain.
- Not measured: any real display. That an 8-bit desktop reduces a 10-bit swapchain without a dither of its own is assumed, not seen; so is the worth of DXGI's `BitsPerColor`, which wgpu calls advisory (it may say 8 on a 10-bit panel, which here only costs the coarser noise). The bits are not asked again when the window moves to another monitor.
