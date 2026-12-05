# Second Reality Remastered

**Second Reality** is the demo Future Crew released at Assembly '93. It ran on a DOS PC with a
VGA card at 320x200 (some parts 320x400), 256 colours from a palette of 6-bit levels, and an
internal clock of 70.086 ticks a second. **The remaster** plays the whole demo again, with its
music, on today's GPUs: every part is re-rendered with wgpu at any resolution, at the display's
refresh rate, and in any picture shape, from 16:9 and ultrawide to a 9:16 phone screen.

It keeps what makes the demo itself: the order of the parts, the music, and every event on the
original's music cue. What it changes is how each picture is made. Where the original stepped,
the remaster is continuous: motion between ticks, palettes in real numbers instead of 6-bit
steps, dots and letters as anti-aliased shapes. Where a picture was hand-drawn, its pixels are
drawn crisply at any size, or replaced by an upscale made offline. A few scenes are rebuilt
outright: RAYSCRL's pool and mirror spheres, rendered in 1993 with POV-Ray, are ray-traced at
every output pixel, and ENDLOGO's painted nuts become 3D geometry. This look is the **smooth**
style, the default. The original look stays available as the **classic** style.

The remaster is built on a faithful Rust port of the demo by the same author,
[SecondRealityRust](https://github.com/waffleking32/SecondRealityRust). The port supplies the
music player and the data, and it is the reference every part is checked against. Its
[wiki](https://github.com/waffleking32/SecondRealityRust/wiki) explains how the original effects
work; this wiki explains what the remaster does differently, and how.

**[Watch the whole demo on YouTube](https://www.youtube.com/watch?v=BMiK_73BTAI)**: 16 minutes,
rendered at 3840x2160 and 60 frames a second by the remaster's own exporter.

![LNS&ZOOM in smooth: the bald demon face behind a glass ball that refracts it, with a bright rim and a glint](images/home-lnszoom.jpg)

LNS&ZOOM: the lens is a ray-traced glass sphere over the upscaled face.

![ENDLOGO, the whole frame in each style: the original painting of two hex nuts on the left, the nuts as ray-marched geometry on the right](images/home-endlogo-pair.jpg)

ENDLOGO, classic on the left and smooth on the right.

![PLZPART's plasma at real 4K pixels: the original's checkerboard of two plasmas on the left, one continuous gradient on the right](images/home-plzpart-pair.png)

PLZPART at 3840x2160, a crop at real pixels: classic's alternating checkerboard of two plasmas,
and smooth's blend of the two, evaluated at every output pixel.

![U2E in smooth: the camera ends its flight on the 3D Future Crew lettering, a ship below it](images/home-u2e.jpg)

U2E: the city flight ends on the Future Crew lettering.

## Getting it and running it

Packaged builds for Linux x64, Windows x64 and macOS arm64 come from the repository's *Build*
workflow (the Actions tab; a `v*` tag publishes them as a release). To build it yourself you need
Rust from rustup and a GPU with Vulkan, Direct3D 12 or Metal:

```sh
git clone https://github.com/waffleking32/SecondRealityRemastered
cd SecondRealityRemastered
cargo build --release -p remastered
target/release/remastered                            # the whole demo, fullscreen
target/release/remastered --part rayscrl --windowed  # one part, in a window
target/release/remastered --aspect 9:16 --windowed   # the portrait demo
target/release/remastered --style classic            # the original look
```

**Esc** stops the demo and shows a menu of the parts; Enter plays the demo from the selected one,
and Esc again quits. The
[README](https://github.com/waffleking32/SecondRealityRemastered/blob/main/README.md) has the
Linux packages, every option and how to export the demo as a video.

## Reading order

1. [Smooth and classic](Smooth-and-classic): the two styles, what each promises, and what
   smooth may and may not change.
2. [Any screen shape](Any-screen-shape): how a 4:3 demo is laid out for 16:9, ultrawide and
   9:16.
3. The techniques several parts share: [Sharp pixels](Sharp-pixels) (hand-drawn pictures at
   any size), [Replacement art](Replacement-art) (the pictures upscaled offline) and
   [Smooth gradients](Smooth-gradients) (palettes and fades without 6-bit steps).
4. The parts, in the order the demo plays them (the table below).
5. [How the remaster works](How-the-remaster-works) and
   [How it is verified](How-it-is-verified): the code, and how it is checked.

## The parts

The start is the part's place in the whole-demo run, which lasts 16:25. The music runs in three
stretches, each one song played without a break: MUSIC0 from ALKU to BEGLOGO, MUSIC1 from GLENZ to
JPLOGO, and MUSIC0 again from U2E to the end.

| # | Part | Starts | What the remaster changes |
|---|---|---|---|
| 1 | [ALKU](ALKU) | 0:00 | credits and the Dolby logo as outlines traced from the original font, anti-aliased at any size; a continuous pan over the upscaled landscape; the stars drawn as round points that twinkle; more sky and ice in taller frames |
| 2 | [U2A](U2A) | 1:19 | the ships keep their models, motion and light, drawn with a depth buffer, 4x multisampling and per-pixel light in floating point; one state a tick, interpolated between; the last ships fade into the landscape |
| 3 | [PAM](PAM) | 1:41 | the explosion's frames filtered and added to the landscape, upscaled in PAM's colours; in-betweens that grow the cloud between its 40 frames; washes that reach pure white |
| 4 | [BEGLOGO](BEGLOGO) | 1:46 | the title picture as a learned upscale ([replacement art](Replacement-art)), fading in from white without 6-bit steps; the white continues to the frame's edges |
| 5 | [GLENZ](GLENZ) | 1:49 | opens on BEGLOGO's title, held and then wiped as in the original; the palette-index glass evaluated at four samples a pixel; motion, shades and fades between the original's frames; an exact perspective checkerboard plate; in tall frames the first solid falls in from above |
| 6 | [TUNNELI](TUNNELI) | 2:36 | rings at a continuous depth with ellipses from exact sines; round anti-aliased dots at sub-pixel positions; continuous fog; the camera on a smooth curve between ticks |
| 7 | [TECHNO](TECHNO) | 2:51 | rings and bars as exact formulas, 4 samples a pixel, moving between ticks; colour tables read as ramps; the troll a learned upscale on a stage of its own light; the wipes turned in a portrait frame |
| 8 | [PANICEND](PANICEND) | 3:48 | the collapse to a line and a dot as continuous curves across the whole width, the squeeze averaged over the rows, with a glow |
| 9 | [MNTSCRL](MNTSCRL) | 3:54 | the lettering on a surface fitted to the original's position lists, scrolling continuously at full resolution; tree and sky upscaled offline; a blurred mirror outside the frame |
| 10 | [LNS&ZOOM](LNS-ZOOM) | 4:23 | a ray-traced glass ball; the face upscaled offline; the original's simulations without rounding; the rotozoomer continuous, tilting into a floor that recedes to a horizon |
| 11 | [PLZPART](PLZPART) | 5:10 | the plasma evaluated at every output pixel, its two plasmas blended, its palettes real-valued; the cube's textures computed per pixel, with 4x multisampling |
| 12 | [MINVBALL](MINVBALL) | 6:16 | the balls as lit perspective spheres with soft shadows, from the original's simulation interpolated between frames; more floor and sky in wide and tall frames |
| 13 | [RAYSCRL](RAYSCRL) | 6:53 | the 1993 POV-Ray scene ray-traced again at every pixel, with real reflections and rippling water; the sword as crisp square pixels |
| 14 | [3DSINFLD](3DSINFLD) | 7:23 | the column march becomes a depth-tested 3D mesh with smoothed heights, relief light and a real-valued palette; a faded far edge and a night sky |
| 15 | [JPLOGO](JPLOGO) | 7:52 | the jelly as a continuous spring with anti-aliased sides and the painting as a learned upscale; a blurred backdrop made from the painting; centred in a portrait frame |
| 16 | [U2E](U2E) | 8:03 | opens on JPLOGO's picture and whitens it as in the original; depth buffer, per-pixel light and 4x multisampling, in continuous time; no letterbox; a road plane and a night sky beyond the original's city |
| 17 | [ENDLOGO](ENDLOGO) | 8:59 | the painted nuts rebuilt as ray-marched 3D geometry, with a slow camera that passes through the painting's pose |
| 18 | [CRED](CRED) | 9:07 | each credit picture a still of the remaster's own part; captions as outlines, crisp at any size; continuous motion; a blurred backdrop |
| 19 | [ENDSCRL](ENDSCRL) | 10:56 | the text as anti-aliased outlines and a continuous scroll, at a rate fitted to the frame's height |
| - | [DDSTARS](DDSTARS) | alone | anti-aliased stars with comet tails, tiled to fill any shape; the text on a dimmed panel instead of scanlines; an end where the music loops |

DDSTARS is the hidden part, which the original plays only when started as `SECOND U`. The
remaster plays it from the menu's last item or with `--start ddstars`, on its own music.

## Where the details live

- [`docs/superpowers/specs/`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/docs/superpowers/specs):
  the design of each part and of the shared pieces, one document each.
- [`docs/superpowers/rulings/`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/docs/superpowers/rulings):
  the decisions taken while building, each with its reason.
- [`assets/art/README.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/assets/art/README.md):
  how every replacement picture was made.
- The pictures on these pages are made by
  [`scripts/wiki/wiki.py`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/scripts/wiki/wiki.py)
  from the release player, so they show the code as it is.
