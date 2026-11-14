# Rulings made while fixing the plasma (2026-11-13)

Two faults the user saw in PLZPART: the picture cut to a new pattern the instant a drop began, and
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
- Ruling: a 10-bit surface (`Rgb10a2Unorm`) is dithered too, with a step of 1/1023 (`srr_gpu::output_step`) — cost if wrong: noise of a quarter of an 8-bit step where none was needed.
- Ruling: `--dither off|static|temporal`, default `temporal` with `--style smooth` and `off` with `--style classic`; an explicit flag wins in both — cost if wrong: one default to flip in `DitherMode::default_for`.
- Ruling: export and `--frames` are never dithered and ignore `--dither` (said in `--help` and the README): exports stay deterministic and equal to the golden path, and video encoders spend bits on per-frame noise — cost if wrong: an exported video keeps the bands; a later `--export-dither` would be the fix.
- Ruling: the menu is an 8-bit image blitted by `MenuBlit`, not tonemapped, so it has nothing to dither and is unchanged — cost if wrong: none.

## Measured (`crates/srr-gpu/tests/headless.rs`, Dozen on an RTX 3090)

- A horizontal ramp of 4 display codes over 1024 px: the longest run of one value is 255 px (from code 40) and 264 px (from code 100) plain, 15 px dithered, at phases 0, 1 and 37.
- A flat 256×256 grey between two codes: the dithered mean is within 0.06 code of the true value through the shader's encode (`Rgba8Unorm`, what the player uses) and within 0.09 through the hardware's (`Rgba8UnormSrgb`), at true codes 3.30, 60.30, 100.27, 124.27 and 200.23; plain gives the whole field the nearest code.
- Dithered pixels differ from plain by at most 2/255, alpha is untouched, greys stay grey.
