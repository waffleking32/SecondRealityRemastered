# Smooth gradients: palettes, fades and the last 8 bits

Second Reality is full of slow gradients: the plasma's ramps, the shading of polygons and hills,
fades from black and to white. Carried to a 4K screen, these gradients break into visible
bands, flat stripes with a step between them. The
bands are made in three places: the 6-bit palette, the integer arithmetic that builds and fades
it, and the 8-bit output at the end. This page explains each and what smooth does about it.
Classic keeps the original's steps, as it keeps its pixels.

In short:

- Smooth's palettes are real numbers, not 6-bit integers; where a part reads a palette ramp, it
  reads between entries; fades are continuous in time.
- Every part renders into a linear-light `Rgba16Float` target, so nothing rounds the colour on
  the way.
- The one output pass converts to the display's format, with a noise dither of one output step
  that turns the last bands into fine grain: moving in the window, standing still for a video.
- The window takes a 10-bit surface where the system offers one. For a video upload, a 10-bit
  HEVC file with a static dither keeps the gradients clean through the encoder.

![PLZPART's grey plasma at 4K, real pixels, contrast-stretched: on the left clear contour bands of grey; on the right the same gradient as smooth fine grain](images/gradients-dither-pair.png)

PLZPART's grey plasma at 3840x2160, tick 2120, a 430x360 crop of smooth's frame without a dither
(left) and with the static dither (right). The crop's grey spans display codes 73 to 89, so it is
contrast-stretched (codes 70 to 95 to the full range) to make the bands visible; unstretched,
the bands on the left are each one code apart. The diagonal texture of the grain is the noise
pattern, also stretched.

## Where bands come from

**The 6-bit palette.** The VGA's palette gives each of the 256 colours a level from 0 to 63 per
channel. A ramp from black to a full colour has at most 64 steps, so a ramp across a 4K screen
is at best 64 stripes, each tens of pixels wide; most ramps use fewer levels. 3DSINFLD's hills,
for example, use 14 levels of red, 28 of green and 41 of blue.

**Integer tables and fades.** The palettes themselves are computed with integer arithmetic, and
each truncation can merge neighbouring levels: the grey palette of PLZPART has 65 of its 127 ramp
intervals flat, two entries with the same value. Shading picks one palette entry per polygon or
per pixel, so the colour jumps from entry to entry. Fades rewrite the palette a whole step at a
time, once a tick, so a slow fade stutters and its colours move in steps.

**The 8-bit output.** Even exact values end on a display with 256 codes per channel (8 bits).
The grey plasma spans only display codes 0 to 125, so a whole 4K screen of it has about 125 steps
to share. That is the stripe on the left of the picture above.

## Real-valued palettes and continuous fades

Smooth keeps each part's colours as the original's formulas, evaluated in real numbers:

- **PLZPART** builds its palettes from the formula that generated the original's ease table,
  `cos(a·2π/128 + π)·31 + 32`, without truncation, less half a step so that each entry stays
  within half a 6-bit step of the original's and black stays black. The shader reads between
  neighbouring entries. The grey ramps went from 65 flat intervals to 1 ([PLZPART](PLZPART)).
- **3DSINFLD** makes the five truncating divisions of its palette formula real, and takes a real
  index between entries: 57, 73 and 103 levels of red, green and blue where the original has 14,
  28 and 41. A GPU test reads a hillside and requires green and blue to pass through every 8-bit
  code between the ends ([3DSINFLD](3DSINFLD)).
- **U2A and U2E** compute the original's light per pixel in floating point and read between
  neighbouring entries of each material's palette ramp, so the colours are the original's without
  the steps between them ([U2E](U2E)).
- **Fades** become continuous functions of time on the same arithmetic: BEGLOGO's fade from white
  is `((128 − c)·63 + p·c) / 128` with a real `c` ([BEGLOGO](BEGLOGO)); MNTSCRL's groups rise as
  `min(τ − 1, target)`; LNS&ZOOM's flash and whitening, RAYSCRL's and MINVBALL's fades, U2E's fade
  to white, PAM's wash and DDSTARS's palette fade work the same way. Tests hold several of them
  to the original's values at whole ticks.

![A Gouraud-shaded tree in U2E at 4K, real pixels: on the left diagonal bands of green, one palette step each; on the right a continuous green gradient](images/u2e-tree-pair.png)

U2E at 3840x2160, tick 1182, a crop at real pixels: classic's shading in palette steps, smooth's
light in floating point, read between entries.

The palettes stay in the original's 6-bit units, as fractions: the shared picture decoder and
the shaders divide by 63 and convert to linear light (`srgb_decode6` in the shared WGSL).

## A float render target

Every part, in both styles, renders into the same kind of target
([`crates/srr-gpu/src/target.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-gpu/src/target.rs)):
`Rgba16Float`, linear light, with 4 samples a pixel. Half floats are finer than any display
format the player writes: near display code 100 neighbouring half-float values are about a fifth
of a 10-bit step apart. Palettes reach the shaders as 32-bit floats (PLZPART's in a storage
buffer, the shared picture palette as `f32` values). So nothing between
a palette and the output pass rounds a colour; the only quantisation is the last one.

## The output pass and its dither

The output pass, the *tonemap*, turns the target into the display's format
([`tonemap.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-gpu/src/tonemap.wgsl)).
There is no tone curve: it clamps each value to 0-1 and encodes it to sRGB in the shader. Before
the display format rounds it, it can add noise of plus or minus one output step. The rounding
error then averages out over any small area, so a slow gradient shows as fine grain whose mean is
the true value, instead of bands. The eye averages the grain away.

```wgsl
let q = vec2<f32>(p) + 0.5 + dither.offset;
let n = ign(q) + ign(q.yx + vec2<f32>(19.19, 73.31)) - 1.0;   // triangular in (-1, 1)
let e = srgb_encode(c.rgb);
let room = min(e, vec3<f32>(1.0) - e) / dither.lsb;
let amp = clamp(room + dither.end, vec3<f32>(dither.end), vec3<f32>(1.0));
let s = clamp(e + n * amp * dither.lsb, vec3<f32>(0.0), vec3<f32>(1.0));
```

- The noise is *interleaved gradient noise* (`ign`, Jimenez 2014), a cheap formula that is
  evenly spread over any small neighbourhood of pixels.
- Two samples, with their gradients along different axes, are added: the sum is triangular
  rather than flat, which makes the rounding error's mean zero and its spread the same at every
  value, so a ramp shows neither steps nor patches of more and less grain.
- The same noise goes on red, green and blue, so greys stay grey.
- Near pure black and white the noise shrinks, from a full step 0.75 of a step from either end to
  a quarter step (`END_AMPLITUDE = 0.25`) at the end itself. Otherwise a black field would have
  one pixel in eight at code 1, and letterbox bars and fades to black would flicker.

`--dither` chooses the mode:

| mode | what it does | used for |
|---|---|---|
| `off` | no noise; the plain encode | classic in the window; every export, golden test and picture on this wiki unless asked |
| `static` | one fixed pattern (phase 0) | a video upload, when asked |
| `temporal` | the pattern moves `5.588238` pixels on both axes each frame, repeating after 64 frames | smooth in the window |

In the window the moving pattern is the better choice: from frame to frame the grain changes, and
the eye averages it in time too. In an export the temporal pattern follows the frame number, so
the same command gives the same file.

## A 10-bit window

Where the window's surface offers a 10-bit format (`Rgb10a2Unorm`), the player takes it
(`--bit-depth auto`, the default), and the output pass encodes into it as into an 8-bit one.
Ten bits are four times finer steps. But a surface that offers 10 bits says nothing about the
display: Direct3D 12 lists the format always, Metal wherever it can render to it, and the desktop
or the cable to the monitor may then reduce the picture to 8 bits. Noise of one 10-bit step does
not survive that reduction and the bands come back. So the dither stays one 8-bit step unless the
display is known to show 10 bits: it reports so (on Windows, through DXGI), or `--bit-depth 10`
says so. `--bit-depth 8` avoids the 10-bit format for a driver that presents it wrongly.

## Exporting a video without bands

An exported frame is 8-bit RGB. A video encoder then converts it to YUV and compresses it, and
compression smooths away fine noise, which brings the bands back. The remaster's design document
for exports records a measurement on the grey plasma at 4K, 300 frames, as the mean width of the
runs of equal codes the pixels sit in (smaller is better):

| encode | no dither | static dither |
|---|---|---|
| the frames themselves, 8-bit | 76.7 px | 9.6 px |
| HEVC (`hevc_nvenc`), 8-bit | 75.6 px | 29.4 px |
| HEVC (`hevc_nvenc`, preset p7), 10-bit | 44.3 px | 5.2 px |
| HEVC (`libx265`), 10-bit | 25.3 px | 8.6 px |

Undithered, every encode keeps the bands: the frames are 8-bit, and 10 bits of video cannot add
steps that are not there. Dithered, an 8-bit encode smooths much of the noise away and the bands
return; a 10-bit encode keeps it. Static and temporal dither measured the same, and static cost
fewer bits (5.1 against 5.5 Mb/s with `hevc_nvenc`), its pattern standing still in the picture.
Hence the README's commands for an upload:

```sh
remastered --export second-reality-16x9.mp4 --size 3840x2160 --fps 60 \
    --codec hevc_nvenc --pix-fmt yuv420p10le --dither static
```

## Classic

Classic keeps every step the original has: 6-bit palettes from the original's integer
arithmetic, fades a whole step a tick, and no dither in the window, so its pixels are exactly
the original's colours. Its output pass is the plain encode. `--dither` can still add the noise
to classic, if asked.

## In the code

- [`crates/srr-gpu/src/tonemap.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-gpu/src/tonemap.rs)
  and [`tonemap.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/crates/srr-gpu/src/tonemap.wgsl):
  the output pass, `Dither`, `output_step`, `END_AMPLITUDE`.
- [`bins/remastered/src/app.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/app.rs):
  `choose_format` and `dither_step`, the window's format and dither;
  [`cli.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/bins/remastered/src/cli.rs):
  `--dither`, `--bit-depth` and `--pix-fmt`.
- [`effects/plzpart/src/palette.rs`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/plzpart/src/palette.rs):
  the first real-valued palettes.
- The decisions:
  [plasma-fixes rulings](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-13-plasma-fixes.md)
  (the dither, the real palettes, the 10-bit window) and the
  [demo sequence spec](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-29-demo-sequence-design.md)
  §7.2 (banding after encoding).
