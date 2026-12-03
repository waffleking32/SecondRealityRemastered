# Second Reality Remastered: BEGLOGO, JPLOGO and ENDLOGO

Date: 2026-11-02. Status: implemented (branch `remaster-logos`, 2026-11-02). Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface and lifecycle amendment, §3 time, music and output, §5 testing, §6 rules).
Nothing here changes the foundation. Outside the new crate the changes are three
`srr_music::Start` constants, three registry entries, `MUSIC0` in `assets::module` if no earlier
merge added it, three pictures in `assets/`, and the README.

## 1. Intent

The three picture parts of Second Reality. They are short and artwork-heavy, so one crate,
`effects/logos`, holds all three, and the registry gets three effects: `beglogo`, `jplogo` and
`endlogo`.

- **BEGLOGO** is the title card. On a white screen, the *Second Reality* title picture (the
  lettering and the crouching creature, `BEG/SRTITLE.UP`) fades in out of white over about two
  seconds, then holds. 172 ticks.
- **JPLOGO** is the jelly picture. A tall painting of an armoured rider on a white horse
  (`JPLOGO/ICEKNGDM.UP`, cropped to 184 columns) drops in from the top, hits the floor and wobbles
  like jelly: it squashes and bulges, springs up, stretches thin, and settles. 785 ticks.
- **ENDLOGO** is the end picture. The Future Crew logo (`END/PIC.UH`) fades in out of white,
  holds until a music cue, then fades to black. 608 ticks. Since ruling EL-N1 (2026-11-28)
  the smooth style draws the logo's two hex nuts as ray-marched 3D geometry under the picture's
  fades (§4.4.1); classic draws the picture.

The foundation's binding decisions apply unchanged: 4K at ≥ 120 fps; 16:9 and 9:16 recomposed
natively, with no bars and no crop; continuous time; the music unchanged (48 kHz enhanced); the
look chosen per effect with `--style smooth|classic`; creative liberties allowed; each effect a
pure function of time.

### Choices made for these effects (stated, not asked; §7 lists them as rulings to confirm)

- **The music is the demo's, not always the `--part` run's** (§3).
  - BEGLOGO plays where the full demo (block 1) plays it: PAM's MUSIC0 continued, via
    `Start::skip` 7485. The port's `--part beglogo` is block 2's entry, which starts MUSIC1 at
    order 0, the music GLENZ then restarts. Ruling BL1.
  - ENDLOGO plays where every block that reaches it through U2E plays it (blocks 1–4): U2E's
    MUSIC0 continued, via `Start::skip` 3909. The port's `--part endlogo` is block 5's entry
    (`SECOND 5`), which restarts MUSIC0 at order 25 and holds the logo 200 ticks longer. Ruling
    EL1.
  - JPLOGO keeps the `--part` alignment, which is fitted to the original's `second3d` trace
    (`docs/fidelity/jplogo.md` §5). The port's block-3 chain is 11 ticks later. No skip.
    Ruling JL1.
- **The pictures are the originals,** used as index textures with their 6-bit palettes: nearest
  in `classic`. `smooth` draws BEGLOGO's title and JPLOGO's painting from learned replacement
  art since 2026-12-02 (ruling LG-A1, §4.2: `assets/art/beglogo.png`, `jplogo.png`, the
  owner's choice D); before that, and whenever no art is bundled, as sharp pixels (the
  sharp-pixels spec §4.1, §4.2). Smooth ENDLOGO draws the nuts instead (§4.4.1).
- **Classic is the faithful look; smooth is the remaster.** Classic reproduces the port's indices
  and DAC values tick by tick, including JPLOGO's palimpsest. Smooth uses the same models in
  floating point: continuous fades, continuous spring motion and bulge, the learned art (§4.2)
  and antialiased edges.
- **Outside the original screen** each part shows its own background: BEGLOGO's white (index 1),
  ENDLOGO's black (index 0), JPLOGO's black stage. BEGLOGO and ENDLOGO have a uniform background
  at every edge (BEGLOGO all but three pixels), so this *is* the artwork's edge extended (the
  TC4/LZ8 rule). JPLOGO's stage is the original's black in `classic`; in `smooth` it is an
  ambient backdrop made of the jelly's own picture, blurred and darkened (ruling JL-M2), because
  a uniform black stage over up to 44% of the output is a bar. No part shows bars (§4.1).

### Success criteria

1. `remastered --part beglogo`, `--part jplogo` and `--part endlogo` each play with their music,
   live, at any refresh rate, landscape or portrait, in both styles.
2. `--export out.mp4 --size 3840x2160 --fps 120` writes each part deterministically, and so does
   `--size 2160x3840`. The parts last 172, 785 and 608 ticks (2.454 s, 11.200 s, 8.675 s).
3. In `classic` at 4:3, each part's index plane and DAC equal the port's at the ticks of §5,
   hashed with SHA-256 against the port's dumps.
4. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/`:
  - `logo.rs`: `load_picture`, `white_to_picture`, `setpalarea` (shared by BEGLOGO and ENDLOGO);
  - `beglogo.rs`: `LEAD_IN_TICKS` 32, `FADE_FIRST_INDEX` 446 (tick 42), `FADE_STEPS` 129;
  - `endlogo.rs`: the lead-in, `Gate`, `GATE_ALIGNMENT_TICKS` 1, `fade_out_step`;
  - `jplogo.rs`: `spring_tables`, `interpolate_800`, `entry_scrolls`, `zoom_row`,
    `Jplogo::read_rows`, `draw_doit_frame`, `palette_upload`, JPLOGO's own `SIN1024`;
  - `sin1024.rs` (the common table JPLOGO patches at 256 and 768);
- `shell/music.rs` (`music_for_part`, `MusicStart`, `BLOCK_ONE_MUSIC_START_FRAME` 400);
- `wiki/BEGLOGO.md`, `wiki/JPLOGO.md`, `wiki/ENDLOGO.md`; `docs/fidelity/beglogo.md`,
  `jplogo.md`, `endlogo.md`;
- the original source: `upstream/SecondReality/BEG/BEG.C`, `END/END.C`, `JPLOGO/JP.C`,
  `JPLOGO/DOL.C`;
- the assets, copied byte for byte into `assets/`:
  - `assets/BEG/SRTITLE.UP` (44,575 bytes, SHA-256 `ad251af7…ece28d`);
  - `assets/END/PIC.UH` (45,884, `551b7e73…a1066f`);
  - `assets/JPLOGO/ICEKNGDM.UP` (58,566, `d24f095d…570ab6`).
  All three are `FD FC` Origin RLE, 320×400, 256 colours, pixels at byte 784, palette at 16, and
  decode with `sr_assets::load_any`.

## 3. Timelines and music

All rows were **measured on 2026-11-02** from the port's release binary:

```
secondreality --part <name> | --block <n>  --headless --no-audio \
    --dump-dir DIR --dump-frames … --positions …
```

from the per-tick CSV and the dumped `.idx`/`.rgb` frames, with Python models of the source's
loops checked against those frames (§3.4). Each part's tick n is its own frame index, counted
from its first frame in the run named.

### 3.1 BEGLOGO

Tick n is `--part beglogo` boot index 404 + n, and `--block 1` boot index 7885 + n. From tick 32
on, the two runs' frames are byte-identical (RGB and indices: ticks 32, 33, 41–45, 100, 128, 170,
171).

| tick | event | how it is known |
|---|---|---|
| 0–31 | white: 64 KB of index 15 through the previous part's DAC (`BEG.C:18-24`) | measured: `--part` (255,255,255); block 1 (251,251,251), PAM's entry 15 = 62 |
| 32 | the white DAC (0–254 = 63, 255 black) and the blit, still white | measured: `.idx` changes to the picture at 32, RGB white |
| 33–41 | white; nine ticks the source does not explain (port A5) | measured |
| 42–170 | the fade, `c = n − 42` (0–128), `pal = ((128 − c)·63 + p·c) / 128` | measured: RGB of 43 (c 1), 45, 100, 128, 170 reproduced exactly |
| 170, 171 | the picture's own palette (c = 128 equals it; 171 is `:86`'s rewrite) | measured: 170 = 171 |

The effect lasts **172 ticks** (2.454 s). GLENZ starts at the next tick in both blocks (block-1
boot 8057). After that the last frame holds.

The picture: indices 1–3, 14–58 and 71–79 (57 distinct). Index 1 is the white background
(63, 63, 63) at 72,570 pixels and on every edge pixel but three (column 0, rows 213, 216 and 217,
index 71 = (60, 62, 63), the mist). Painted columns 0–317, rows 28–379. The lettering's "S" touches
column 1 (rows 81–92): the artwork's own left edge cuts it. `setpalarea`'s 508-byte upload
(`bugs.md` §4) is invisible here: every index used is below 169.

**Music: block 1, ruling BL1.** In the full demo BEGLOGO runs at block-1 boot 7885–8056 over PAM's
MUSIC0, which started at frame 400 (`BLOCK_ONE_MUSIC_START_FRAME`) and is never restarted before
GLENZ (`MUSIC_RESTART_AT`: GLENZ restarts MUSIC1 at 8057). So:

- `BEGLOGO_START = Start { song: "MUSIC0", order: 0, skip: 7485, pre_roll: 0, tick_offset: <found> }`.
  7485 = 7885 − 400, the U2A draft's method (its skip 5556 = 5956 − 400). Expect `tick_offset` 1.
- Anchors (effect tick, published), from the `--block 1` CSV; each pair is a row's last tick and
  the next row's first:

| tick | published | | tick | published |
|---|---|---|---|---|
| 2 | (13, 21) | | 125 | (13, 35) |
| 3 | (13, 22) first | | 126 | (14, 0) first |
| 11 | (13, 22) | | 169 | (14, 4) |
| 12 | (13, 23) first | | 170 | (14, 5) first |
| | | | 171 | (14, 5) |

- Rows of 13:21–14:5 last 8–9 ticks. BEGLOGO reads no music.
- The port's `--part beglogo` instead starts MUSIC1 at order 0 four ticks after tick 0 (manifest
  `start_frame` 408; 0:1 first at boot 422, which is `--part glenz` tick 14). That is the music the
  remastered GLENZ already plays from its own tick 0, so using it here would play GLENZ's opening
  twice in a row.

### 3.2 ENDLOGO

Tick n is `--block 4` boot index 4317 + n. `--block 3` puts ENDLOGO at 21331 with the same
published row at every tick checked (25:21 at tick 0, 25:22 at 6, 26:49 first at 540, CRED at
608), so blocks 1–4 agree. The port's `--part endlogo` (block 5) is the same part 200 ticks longer
(§3.2.1).

| tick | event | how it is known |
|---|---|---|
| 0–35 | white: 63 written to DAC entries 0–254 (`END.C:62-63`, `:89-91`) over U2E's last (white) frame; then 32 blanks | measured: all (255,255,255) |
| 36 | the blit, still white | measured: `.idx` changes at 36 |
| 37–46 | white; ten ticks the source does not explain (port A7) | measured |
| 47–175 | the fade-in, `c = n − 47`, `pal = ((128 − c)·63 + p·c) / 128` | measured: RGB of 48 (c 1), 96 (c 49), 175 (c 128) reproduced exactly |
| 175–542 | the hold (the settled logo, 69 colours, mean 33.23) | measured: 175 = 176 = 300 = 539–542 |
| 540 | 26:49 first published; `musplus` −16 → −15, so `dis_musplus() > −16` passes | 26:49 measured (CSV); `musplus` derived (zplus 1, rows 48/49; the Task 1 test confirms it) |
| 541 | the check breaks (it reads the previous tick's words, port §5.1) | port |
| 542 | the port's one-tick alignment hold (`GATE_ALIGNMENT_TICKS`) | port |
| 543–606 | the fade-out, `c = 63 − (n − 543)` (63 → 0), `pal = p·c / 64` | measured: RGB of 543 (c 63), 544, 576 (c 30), 605 (c 1) reproduced exactly |
| 605–607 | black (c ≤ 1 makes every entry 0) | measured |

The effect lasts **608 ticks** (8.675 s): CRED is the next tick (block-4 boot 4925). The last frame
(black) holds after it.

The picture: indices 0–71 (72 distinct). Index 0 is the black background (0,0,0) at 72,501
pixels and on every edge pixel. Painted columns 12–305, rows 72–364.

**Music: block 4, ruling EL1.** ENDLOGO continues U2E's music. The U2E draft keeps the `--part u2e`
alignment, which is `--block 4` exactly: `U2E_START = { MUSIC0, order 18, pre_roll 10,
tick_offset 11 (expected) }` and 3,899 ticks. So ENDLOGO's tick n is U2E tick 3899 + n:

- `ENDLOGO_START = Start { song: "MUSIC0", order: 18, skip: 3909, pre_roll: 0, tick_offset: <found> }`.
  3909 = U2E's 10 pre-polls + its 3,899 ticks. Expect `tick_offset` 1. Only `skip + tick_offset`
  decides the positions; if nothing in 0..=20 fits, report rather than move `skip`.
- Anchors:

| tick | published | | tick | published |
|---|---|---|---|---|
| 5 | (25, 21) | | 539 | (26, 48), `musplus` −16 |
| 6 | (25, 22) first | | 540 | (26, 49) first, `musplus` −15 |
| 14 | (25, 22) | | 601 | (26, 55) |
| 15 | (25, 23) first | | 602 | (26, 56) first |
| 373 | (25, 63) | | 607 | (26, 56) |
| 374 | (26, 0) first | | | |

- Also asserted: `musplus ≤ −16` at every tick 0–539. Pattern 26's rows 1–36 publish about every
  1.5 ticks (374–744 in `--part`, 374–427 here); that is the module, not a fault.
- The fade-out tick 543 is a fixed cue in the remaster (540 + the check's one-tick read + the
  port's one-tick alignment + 1). The music tests above tie it to the player.

#### 3.2.1 What `--part endlogo` (`SECOND 5`) does

MUSIC0 restarted at order 25, four ticks after tick 0. Tick 0 is black (the shell's cleared screen
through its DAC), 1–46 white, fade-in 47–175, hold 176–742 (567 ticks), 26:49 first at 740,
fade-out 743–806, `Finished` at 807. Its hold is 200 ticks longer than the demo's, because its
music starts 21 rows earlier. The remaster does not use it (EL1); the classic picture model is
the same, shifted.

### 3.3 JPLOGO

Tick n is the `--part jplogo` frame index (the port numbers this run from 0; the original's boot
is 17065 + n).

| tick | event | how it is known |
|---|---|---|
| 0 | black: `scrolly(400)` shows the cleared memory below the picture | measured |
| 1–83 | the entry: the display start walks rows 399, 397, 396, 395, …, 23, 15, 6, 0 (`y −= a; a += 6` in 1/64 rows from 25600, a from 64). The picture's bottom shows first, at the top of the screen | measured: 0 differing indices at 1, 40, 83 under the model |
| 84 | `:221`'s extra wait: the settled picture at scale 184 | measured: 84 = 83 |
| 85–462 | `doit`, its counter `f = n − 84` (1–378): rows `[y1, y2)` with `y1 = t1[f]/16`, `y2 = t2[f]/16`, each row source `b = (y − y1)·400/(y2 − y1)` at width `a = (184 + (SIN[b·32/25]·xsc + 32)/64) & ~1`, `xsc = (400 − (y2 − y1))/8`, all C divisions; rows outside cleared; the palimpsest guard | measured: 0 differing indices at 85, 100, 150, 235, 300, 378, 435, 462 under the model |
| 85 | the first jelly state: `y1` 39, `y2` 398 (the top jumps 39 rows in one tick, as the original) | model |
| 463–784 | the hold: counter 379 on is `(0, 400)` with `xsc` 0, and the guard leaves exactly the initial picture | measured: 463 = 500 = 635 = 784 = 84 (`ec3de2bb…` RGB) |
| 785 | `frame ≥ 700`: `Finished` | port |

The effect lasts **785 ticks** (11.200 s). The last frame holds after it.

The spring (`spring_tables`, 16-bit C arithmetic): `framey1 = [500, 885, 1172, 1323, 1317, 1153,
…]`, `framey2 = [6368, 6370, 6354, 6338, 6322, 6306, …]`, settled (0, 6400) from step 95. Over
counters 1–511: `y1` from −132 (f 91, bottom 303: the picture leaves the floor) to 82 (f 11); the
height from 313 rows (f 13: 82–395) to 440 (f 43: −64–376); first settled counter 379. The
interpolation `t[a] = (fy[b]·(3 − c) + fy[b+1]·c)/3` (b = a/4, c = a & 3) uses thirds, so each
spring step is held for two entries; the reachable widths are 164–224.

The strip: `ICEKNGDM.UP` columns 70–253 (184 bytes), every 0 remapped to 64 (whose entry is
blacked), and byte 184 = 65 (white, the synthetic right border). The DAC is the file's entries
0–169 with 64 black (the 512-byte upload over a cleared DAC; the strip uses ≤ 65). Index 0 is
(0,0,0): the stage. On screen the strip at scale 184 is x 68–251 plus the border at 252.

**The palimpsest** (`JP.C:96-99`): a row whose `(b, a)` equals what it last drew is not redrawn,
even if it was cleared since. Against an always-redraw model it changes 84 of the 700 doit frames,
ticks 109–444, at most 925 pixels (tick 210). The hold is unaffected.

**Music: `--part`, ruling JL1.**

- `JPLOGO_START = Start { song: "MUSIC1", order: 96, skip: 0, pre_roll: 483, tick_offset: <found> }`.
  483 is the port's `MUSIC_PRE_ROLL`, fitted to the original's trace (96:58 at tick 0, its row
  boundary five ticks before). It overflows the player's ring, as TECHNO's does. Expect
  `tick_offset` 484.
- Anchors:

| tick | published | | tick | published |
|---|---|---|---|---|
| 2 | (96, 58) | | 431 | (98, 47) |
| 3 | (96, 59) first | | 432 | (98, 48) first |
| 43 | (96, 63) | | 602 | (98, 48) |
| 44 | (98, 0) first | | 603 | (98, 49) first |
| 75 | (98, 3), `musplus` 3 | | 773 | (98, 49) |
| 76 | (98, 4) first, `musplus` 4 | | 774 | (98, 50) first |
| | | | 784 | (98, 50) |

- The gate `musplus ≥ 4` is open from 76, before `doit`'s first tick 85, so it costs no tick. The
  remaster's 85 is a fixed cue; the test ties it to the player.
- The port's `--block 3` starts JPLOGO at 96:57 and publishes 96:58 first at tick 6 and 98:4 first
  at 87, so its gate opens at 87 and U2E follows at 788: 11 ticks later music than the original's
  trace. Not used (JL1, as MINVBALL's M4).

### 3.4 How the models were checked

- `fade.py`: the fade formulas with the port's DAC widening `(v·259 + 33) >> 6`, over the decoded
  pictures, reproduce the port's `.rgb` dumps byte for byte at every tick listed in §3.1 and §3.2.
- `jpcheck.py`: the spring, interpolation, entry and `doit` with the guard and `zoom_row`
  reproduce all 31 dumped `.idx` frames (ticks 0–786).
- Scripts and dumps: a scratch folder.

## 4. The remaster

### 4.1 Screens and recomposition

All three originals are 320×400 screens at 4:3, so a row is 0.6 units and the screen is
**320 × 240 units**. A transform `[kx, ky, cx, cy]` maps an output pixel to units, as TECHNO's
`view_transform`; rows are `units / 0.6`.

- **BEGLOGO:** `fit_inside(320, 240)`, centred on (160, 120). 16:9 gains white at the sides, 9:16
  white above and below (the painted columns 0–317 already span the width).
- **ENDLOGO:** `fit_inside(294, 240)` over the painted columns 12–305, centred on x 160 where the
  output covers them and sliding toward their centre 159 where it does not (TECHNO's
  `troll_transform` rule, TC2). 16:9 is the whole screen with black sides; 9:16 is 1.088× larger
  than a width fit, and only index-0 columns leave the output.
- **JPLOGO:** `fit_inside(240, 240)`, centred on x 160. 4:3, 16:9 and every frame no taller
  than it is wide are height-limited, so they show the original's 400 rows, the floor (row
  400) at the bottom edge. A portrait frame is width-limited (240 units, enough for the widest
  jelly, 224 columns) and taller than the picture; where the picture stands in it differs by
  style:
  - **Classic is anchored at the bottom** (ruling JL2): the output's bottom edge is row 400,
    the floor. 9:16 shows rows −311 to 400.
  - **Smooth centres the settled picture** (2026-11-19: "In 9:16 the image end
    up at the bottom of the screen. Would be nice if it ended up centered"): the picture at
    rest, rows 0–400, is as far from the top edge as from the bottom. 9:16 shows rows −155.6
    to 555.6, so the floor is mid-frame, 155.6 rows above the bottom edge, with stage below
    it; the top's flight to row −132 stays on screen. The spring, its timing, the bounce and
    the squash are the same; only the frame around them moved. In a frame no taller than it
    is wide this is classic's frame, to the bit. A portrait frame of width w and height h
    shows `200·(h/w − 1)` rows above row 0, so one less tall than 1 : 1.66 (3:4 shows 66.7)
    has fewer than the flight's 132 and the jelly's top leaves it at the peak of the bounce,
    as it does in landscape (ruling JL-M3).
  - **The entry is output-anchored** (ruling JL3): the display-start offset s (rows) is scaled by
    `k = max(1, rows / 400)`, with `rows` the rows from the output's top edge down to the
    floor: the output's height in rows for classic, `(height + 400) / 2` for smooth. The
    picture's top is at row `−s·k`, so at tick 0 it is fully above the output in every shape,
    and lands on the floor at tick 83. k is 1 in 4:3 and 16:9; in 9:16 it is 1.778 for classic
    and 1.389 for smooth.
- **Outside the picture.** BEGLOGO and ENDLOGO: any texel outside 0–319 × 0–399 is the
  background index (1 and 0), in both styles and per filter tap. Every edge texel is already that
  index except BEGLOGO's three mist pixels (index 71, near-white), so this extends the painted
  edge without smearing them (ruling BL3). The "S" cut at column 1 stays: it is the artwork's own
  edge. JPLOGO classic: everything outside the strip is index 0, the original's black stage.
  JPLOGO smooth: outside the jelly's silhouette is the ambient backdrop (§4.5, ruling JL-M2).
- **JPLOGO's flight in 16:9** (ruling JL-M3): 4:3 and 16:9 show rows 0–399, so the top of the
  jelly leaves the output while it flies above row 0 (to −132). That is the original frame's own
  composition (its screen has no rows above 0), not a crop of it, and it stays; 9:16 shows the
  flight because its rows reach −311 (classic) or −155.6 (smooth). Smooth's centred frame shows
  part of it in a portrait frame less tall than 1 : 1.66 (§4.1's JPLOGO entry).

### 4.2 Shared: palettes, colour and the smooth filter

- **Colour order** (as TECHNO): fades are formed in 6-bit display units, then `v/63` is decoded
  with `srgb_decode` (srr-gpu's snippet). Smooth interpolates before the decode.
- **Classic** samples one texel per output pixel (the cell its centre falls in) and the exact
  integer palette of the tick.
- **Smooth's art** (2026-12-02, ruling LG-A1). Smooth draws `assets/art/beglogo.png` and
  `jplogo.png` (1280×1600, 4× the 320×400 pictures; recipe D in `assets/art/README.md`: pixels
  made square, Real-ESRGAN `realesr-animevideov3` 4×, lanczos3 back to 4×) through
  `picture_sample`, filtered, with the art's mips when minified. The fades go on the art's display
  value as on a palette entry (`fade::art_fade`: BEGLOGO's fade from white, GLENZ's grey wipe).
  BEGLOGO's flat white is exactly (255, 255, 255) wherever the source is white 1.25 texels from
  any other colour, so it meets the white that continues to the frame's edges (§4.1) without a
  join. JPLOGO's art is the model's only inside the painting (whole-picture columns 72–252); the
  frame lines (70, 71, 253, 254), the black sides and the mark are the source's texels, so the
  strip (columns 70–253) reads the original's white lines; the jelly keeps its samples half a
  texel of the coarsest level read inside column 70, so no tap reaches the black column 69, and
  its level rises with the jelly's own minification (a squash) in the art's texels. The ambient
  backdrop stays built from the strip's pixels (blurred by σ 16 texels, the art's mean differs by
  about 2/255 at most). Classic never reads the art. Without art (none bundled, or a test's pass
  built with none) the pictures are drawn as sharp pixels, as from 2026-11-13.
- **Smooth's filter** *(superseded on 2026-11-13 by the sharp-pixels spec §4.1 and §4.2, and for
  the shipped look on 2026-12-02 by the art above; it is now only `picture_sample`'s, which
  draws the art)* was Catmull-Rom over 4×4 texels, each tap a palette lookup plus the fade in
  6-bit units, decoded to linear before weighting. Its result is then **clamped per channel to
  the min/max of the 2×2 nearest taps** (de-ringing), so the white border, the black stage and the
  lettering's edges do not get dark or bright halos at 5–10× magnification (ruling SR1). Background
  taps outside the picture follow §4.1.

### 4.3 BEGLOGO

- **Classic:** white (all 63) for ticks < 42; `c = T − 42` for 42 ≤ T < 170, with the integer
  ramp per entry; the picture palette from 170. The 32-tick lead-in is plain white (`--part`'s
  255), not block 1's (251) (ruling BL2).
- **Smooth:** `c = clamp(t − 42, 0, 128)` real, `pal = ((128 − c)·63 + p·c)/128` without
  truncation.

### 4.4 ENDLOGO

- **Classic:** white for T < 47; fade-in `c = T − 47` for 47 ≤ T < 175; the picture 175–542;
  fade-out `c = 63 − (T − 543)` for 543 ≤ T ≤ 606 (entries `p·c/64`, truncated); black after.
- **Smooth:** fade-in `c = clamp(t − 47, 0, 128)`. Fade-out `c = clamp(64 − (t − 542), 0, 64)`,
  `pal = p·c/64`: it starts from the held picture at 542 (classic's first step already drops 63 to
  62) and reaches black at 606 (ruling EL3). Since ruling EL-N1 this fade is applied to the nuts
  (§4.4.1), not to the picture: smooth ENDLOGO no longer draws the picture.

#### 4.4.1 The 3D nuts: smooth's ENDLOGO (built 2026-11-20; the default since ruling EL-N1)

Smooth ENDLOGO draws its two hex nuts as geometry instead of the picture (`nuts.rs`,
`nuts_pass.rs`, `nuts.wgsl`). They were built on 2026-11-20 behind `--experiment endlogo-3d`
and refined on 2026-11-26 (the fillets, the letters' highlights) and 2026-11-27 (the moving
camera, the rough surface, the stability below); the reviewer approved them on 2026-11-28
("Looks good! Let's use the new 3d nut scene."), and ruling EL-N1 made them smooth's ENDLOGO and
retired the switch. `Logo::endlogo(Style::Smooth)` builds only the nuts' pass (no
picture, no timeline, no enhancer); classic builds only the picture pass and is the picture
byte for byte, as before. ENDLOGO has no replacement-art slot.

- **Scene.** Two identical chamfered hex nuts (apothem 1, height 0.718, end-face radius 0.953,
  30° chamfer both ends) at the pose fitted to the painting (focal 683.7 screen units; refitted
  on 2026-11-26 to the chamfer arcs painted on the E W face); the FUTURE nut
  is scaled about the camera by 0.8928 (same projection) so it rests on the CREW nut. Edges
  rounded as sharply as painted: every blend's band at most one picture pixel on the CREW nut
  (0.005–0.0097 apothems). A 60° internal thread of pitch 0.12, root radius 0.58, under a 45°
  countersink from the fitted rim 0.601. Letters engraved 0.035 deep: hand-authored geometric outlines (cap height
  0.47, stroke 0.2 cap), centred where the painting has them on its five lettered faces. Each
  letter is a union of convex pieces, its outline, plus *bridges*: convex pieces inside the
  outline that straddle its joints (the U's stems on its bowl, the R's bars and leg on its
  bowl, the W's crossing strokes), so the union's distance bound `min(dᵢ)` stays near the true
  depth inside the letter (at least half of it past two fillets) and the floor's fillet and the
  soft shadow see no joints.
- **Camera and framing.** A pinhole through screen units: for the fitted camera, the ray
  through `(x, y)` (units of §4.1's ENDLOGO transform) is `((x − 160)/f, (120 − y)/f, −1)`,
  so every shape frames the scene by the picture's fit-inside rule. Since 2026-11-27 the camera
  moves, a pure function of the tick (`nuts::Camera::at`), at the reviewer's request for "some
  subtle animation moving the camera", to make it obvious that this is a real-time render.
  - It orbits the point between the nuts' centres. Azimuth is −7°·`sin(π (t − 358) / 900)`;
    elevation is 1.2°·`sin(π (t − 358) / 1400)`.
  - The push-in and the aim follow the two angles, solved so that the outline's left and right
    extremes stay put to first order. The FUTURE nut slides in behind the CREW nut, 2.1 % of
    the 16:9 width, and the camera closes in by 11 % over the part.
  - It passes through the fitted pose at tick 358.
  - Both nuts stay in every frame shape, never overhanging the cropped 9:16 and 1:1 frames
    more than the fit does (the framing rule crops those to the painted width, screen units 12
    to 306, and the fitted nuts already reach 11.9 and 307.9). A wider orbit would need more
    push-in to keep the portrait frame.
  - The eye moves 0.0018–0.0036 apothems a tick and never stops between the white and the
    black; azimuth runs from −0.95·7° at tick 0 to +0.76·7° at 607.
- **Light.** A key light from the right, a little in front and low (`nuts::KEY`), fixed in
  the world. Its ±15° sweep over the hold went on 2026-11-27, when the camera started to
  move: one motion is subtler than two, and a still light on a moving object shades as a real
  one does. A blue fill from the upper left; a studio reflection.
  Soft shadows (closest-approach penumbra, a plain bore in the shadow scene; inside the bore an
  analytic tube visibility) and five-tap ambient occlusion. The letters' floors are dark
  violet-grey metal with faint brushed lines along the strokes. They reflect the
  studio's lamps (`nuts::LAMPS`), each placed where one face's
  floor reflects it at a glow the painting has (the E's top bar, the W's right inner stroke,
  the T bar's left end, the U's right stem, the R's leg on C R, a sheen on F U), its lobe
  widened by the reflection's sweep across the pixel. The lamps stand still in
  the world, 0.2 apothems off their streaks, each lighting only its own face's letters (lamps at infinity,
  placed for the fitted camera, would let the streaks glide 0.8 to 1.0 apothems and leave every
  letter as the camera moves; a lamp farther out lets its streak leave its letter). The
  lobe is measured as the eye sees the lamp's mirror image in the floor, so the streaks glide
  0.05–0.10 apothems over their letters as the camera moves. The letters' walls are the
  body's satin: a light rim where lit, a dark line where not.
- **Surface** (2026-11-27, at the reviewer's note "the nuts are very smooth. I think some rough
  texture could help"). The bodies are rough cast steel, as the painting's speckle reads. A micro-relief fixed in each nut's own frame (`relief` in
  `nuts.wgsl`):
  - Four octaves of value noise, wavelengths 0.0035–0.028 apothems, each turned against the
    last. They tilt the shading normal and shade the tone a little.
  - A broad unevenness (0.35 apothems) that tilts the big faces slightly and varies their tone
    and roughness.
  - Faint turning marks, rings 0.006 apart about the axis, on the end faces and chamfers.
  - The bore's polished steel takes 4 % of the slopes and 30 % of the tone; the letters none.

  The noise is a 64³ `Rgba8Snorm` texture of value and gradient (`nuts::grain_texels`,
  periodic), one filtered fetch an octave. Band-limited: an octave fades out between four and
  two pixel footprints a wavelength, its slopes going into the highlight's roughness (Toksvig);
  the satin's base lobe is sharpened by the grain's whole slope variance, so a face keeps its
  tone at every size. The letters' floors carry the first version's marbling again (asked for: "a little bit of the
  texture in the letters"), fixed to the letters,
  soft-edged, a quarter of its strength, its mean taken out (`marble`), faded out where a vein
  nears a pixel's footprint.
- **Passes.** All every frame (the camera moves, so the geometry is found anew each frame); only
  the buffers are made once per output size.
  1. The geometry buffer (`Rgba32Float`: octahedral normal, occlusion, nut·64 + material·16 +
     distance). Each ray is marched only within the nuts' prisms, found exactly.
  2. `cs_edges` lists the pixels whose 3×3 neighbourhood shows a silhouette, material, depth
     or normal step. There is room for every pixel up to 2^19 pixels, else 8 %; 1.7 % are
     edges at 4K.
  3. `cs_edge_rays` marches four rotated-grid samples in each, one invocation per sample.
  4. `cs_edge_shade` lights them and eases the pixel from its centre's colour to the five
     samples' mean, by a soft edge weight, so pixels do not flicker as edges move. Where the
     countersink's lip (its `R_BORE` rounding) is narrower than a pixel, its polished
     reflection fades out (`lip_keep`, between a quarter and half the rounding's radius a
     footprint), as the crests' does where their normal turns within the pixel: five samples
     caught the lip's thin reflection in one frame and missed it in the next.
  5. `fs_shade` lights the rest.

  Each ray is marched only inside the two nuts' prisms, from the prism's surface (so a flat face
  is hit at once), over-relaxed (ω 1.4) away from the bores and the contact; a letter far from
  the point is skipped by its cell box; the normal comes from the hit nut alone; the soft shadow
  is five samples on the own nut, followed out of an engraving in the face's plane, and marched
  against the other nut only within its widened prism. Without these, marching every frame
  took 25.8 ms at 4K. A pixel eases from its centre's colour to the samples' mean from a depth
  step of 0.9 of the threshold or a normal turn of 22°; a silhouette, the other nut or another
  material counts in full only when one of the pixel's own samples meets it, so pixels beside a
  crease do not switch between the two from frame to frame. The edge list's binding limit
  (128 MiB) is why supersampled references above about 26 M pixels cannot be rendered.

  **Budget.** The frame should stay within 8 ms at 3840×2160, so 120 fps holds with room for the
  rest of the frame. It takes 7.85–8.0 ms at 3840×2160 and 5.8–6.0 ms at 2160×3840 (RTX 3090
  through Dozen; `frame_time_at_4k`, ignored by default), at that edge, so new shading must pay
  for itself: the surface's noise is a 64³ texture made once on the CPU (1 MB, no asset) because
  hashing it in the shader cost 0.39 ms, and `letters` and `floor_tone` keep one call site each
  (with two, register pressure cost 0.3 ms).
- **Stability** (2026-11-27). A moving camera makes any detail narrower than a pixel twinkle,
  caught by a sample in one frame and missed in the next. The measures, each found by switching
  shading terms off in turn and counting "bounces" (a change of 10/255 or more that the next
  significant change reverses) over one second at 120 fps:
  - **The thread's reflection.** The thread's profile has sharp corners, and a normal from finite
    differences rounds each by about a pixel, drawing a glint along every crest where it turns
    through the bore's way out to the sky. On the thread (not the countersink) the reflection
    takes the profile's analytic normal, its corners rounded `THREAD_ROUND` = 5 pixel footprints
    wide along the axis (at most `THREAD_ROUND_MAX` = 0.012 apothems), keeps the energy the
    one-pixel rounding gave it, and sees the sky through a softened way out
    (`bore_light_soft`): a crest's glint is a soft band a few pixels wide at about its old mean.
    The sharp profile alone was calmer but at 640×480 lost 13–14 levels of the bores' tone
    against the painting.
  - **The letters' top fillet.** The fillet from a face down into a letter's wall is body down
    to 0.002 apothems and letter below; shaded as satin, the body's part was a dark line past
    the key's terminator, moving a third of a pixel a frame. A body point within 0.01 of a
    lettered face's plane, within `R_LETTER` of a letter and turned toward a wall now takes the
    wall's shading by the same weight as the letter's side.
  - **The lamps** are widened by the pixel's own angle only, not by the normal spread of the
    whole pixel, which in an edge pixel included the wall samples and lit the floor samples'
    tails for the frame the wall was inside.
  - **The countersink's lip** fades its reflection where it is narrower than a pixel
    (`lip_keep`, pass 4 above).

  Measured at 3840×2160 from tick 330: 21,185 bounces in the whole frame before these, 731
  after; at 1920×1080 7,936 and 359. What is left is sampling: the thread's bands where the CREW
  nut's silhouette crosses the FUTURE bore, and in 9:16 one band edge. The `tests/nuts_3d.rs`
  twinkle tests bound it (below).
- **Fades.** The shaded colour's display value goes through `fade::art_fade`: white before 47,
  in over 47–175, out over 542–606, black after, as the picture.
- **Tests.**
  - `nuts.rs`:
    - the pose, the silhouette IoU ≥ 0.95, the contact and the letter placement;
    - the floor flat across the U's joints, the letters' bound against their depth, the
      bridges inside the outlines;
    - the chamfer arc and the fillets against the painting;
    - each lamp on its own face, each streak on its letter;
    - the camera through the fit, smooth, in frame, with parallax;
    - the grain texture is the shader's noise, periodic, with the slope variance the shader
      assumes.
  - `tests/nuts_3d.rs`:
    - goldens `endlogo-{96,300,358,576}-smooth-{320x180, 180x320}` (named
      `endlogo-3d-*` until ruling EL-N1);
    - rendered silhouette IoU ≥ 0.95 at tick 358;
    - the faces' tones and the letters' highlights against the painting's, per face;
    - whites and blacks; which style draws what (`only_endlogo_smooth_draws_the_nuts`; smooth
      byte-identical to `NutsPass`'s draw, classic to `LogoPass`'s draw of the classic state);
    - each frame has its own geometry, and the edge buffer has room;
    - no sparkling chrome;
    - at 4K: the bodies' grain within bounds and their tone unchanged by size, the grain fixed
      to the nut as the camera moves, and the letters' faint marbling within bounds;
    - the CREW bore's lip does not twinkle as the camera moves: bounces of 10 levels both ways
      over 24 frames at 120 fps, in a window about the bore's right tip at 4K (at most 20) and
      about the whole bore at 1920×1080 (at most 40);
    - an ignored 4K timing, every frame at its own tick.

### 4.5 JPLOGO

**State per tick** (whole ticks, classic): the display offset s (rows) for T ≤ 84 (400 at 0, the
83 scrolls at 1–83, 0 at 84), and the jelly rows for T ≥ 85 from the `doit` replay with counter
`f = min(T − 84, 700)` (frozen `y1`/`y2` after 511).

**Classic** keeps a per-tick **row table** from a CPU replay run once (`Jelly::new`): for every
screen row r in **[−160, 400)** either black or the `(b, a)` it last drew, with the guard. Rows
−160..−1 are rows the original never had; the replay marches them with the same rules (their own
`lasty`/`lasts`), so 9:16 shows the picture's top where it flies above row 0 (ruling JL4, as
SF6); y1 never goes below −132, so −160 is enough for every doit tick. Rows 0–399 are unaffected
and equal the port's. **During the entry (T ≤ 84) the shader computes the row analytically:** any
output row r shows memory row `r + ⌊s·k⌋` at scale 184 when that is in 0–399, else black. This
covers the whole 9:16 output (rows −311..399), where the falling picture occupies rows down to
−711 at the start; the table and its 560-entry buffer are used only for doit ticks. A pixel in a drawn row
at column x (integer) takes `DOL.C`'s byte: with `a` clamped as `zoom_row` (`min(a as u16, 318)
& ~1`, then 140–244, 0 → black), `le = 160 − a/2`, `ri = 160 + a/2`, `c = ri − le + 1`; x in
`[le, ri]` and in the window 32–287 gives `strip[b][((x − le)·185 + c/2)/c]`, else index 0.

**Smooth** (ruling JL5):

- **The entry:** `s(t) = max(0, (25600 − 64t − 3t(t − 1)) / 64)`, the closed form of the scroll
  loop (400 at 0, 399 at 1, 6.66 at 82, 0 from ≈ 82.98), scaled by smooth's k (§4.1).
- **The spring:** `y1(f)`, `y2(f)` linear through the 200-step spring at `f/4` (`fy1`, `fy2` in
  1/16 rows, not truncated), with `f = t − 84` for t ≥ 85. Between 84 and 85 it moves linearly
  from (0, 400) to the f = 1 state. This drops the table's held entries (the thirds
  interpolation), at a phase cost of at most one tick.
- **The rows:** source row `v = (r − y1)·400/(y2 − y1)`, real; width
  `a(v) = 184 + 256·sin(2π·v·32/25/1024)·xsc/64` with `xsc = (400 − (y2 − y1))/8`, real, not
  rounded to even; source column `u = (x − (160.5 − (a + 1)/2))·185/(a + 1)` over the 185 strip
  bytes. The strip is sampled as sharp pixels (§4.2; clamp-to-edge inside the strip).
- **The silhouette:** coverage is `y1 ≤ r < y2` and `|x − 160.5| < (a + 1)/2`, evaluated at 4
  rotated-grid samples a pixel, so the jelly's curved sides and its top and bottom are
  antialiased against the stage. No palimpsest.
- **The rest** (ruling JL-M1): the spring's step 94 is (−22, 6378), so smooth reaches (0, 400)
  at tick 464, one tick after classic's 463; within JL5's ≤ 1-tick phase. The test asserts the
  computed value.
- **The ambient backdrop** (ruling JL-M2), every shape, smooth only; it replaces the black stage
  wherever a sample misses the silhouette, and nothing inside the silhouette changes:
  - *The picture:* the strip's colours in linear light (constant in smooth: no fade), box-reduced
    to mip level `stage::LEVEL` = 1 (93 × 200), then a separable Gaussian of
    `stage::SIGMA` = 16 strip texels (about 9% of the strip's width), clamp-to-edge, stored
    sRGB-encoded in an `Rgba8Unorm` texture and sampled bilinear (`backdrop.rs`, through
    `srr_picture::stage`). Built once on
    the CPU, because the image is constant; the tracking is in the mapping.
  - *The mapping* (per pixel, `logos.wgsl` `backdrop`): the jelly's current box (rows y1..y2
    about their centre yc; half-width `(a(v) + 1)/2` about x 160.5) is stretched about its
    centre, per axis, by the least factor ≥ 1 that makes it cover the output:
    `zy = max(1, max(yc − top, bottom − yc)/hh)`, `v = 200 + (r − yc)/hh · 200/zy`, then
    `zx = max(1, max(160.5 − left, right − 160.5)/hw(v))`, `u = 92.5 + (x − 160.5)/hw · 92.5/zx`.
    So it follows the jelly's rows, bulge and fall continuously, in time and in aspect, and where
    the jelly already covers an axis (16:9 vertically) it is the jelly's own mapping.
  - *The entry:* scaled by the square root of the share of the falling picture already on
    screen, `√clamp(((400 − s·k) − max(−s·k, top))/400, 0, 1)`: 0 at tick 0 (still black), up
    quickly (half brightness with a quarter of the picture in), 1 from the landing.
  - *The look:* the blurred display value keeps `stage::SATURATION` = 0.7 of its chroma
    (mixed toward its Rec. 709 luma) and is scaled to `stage::GAIN` = 0.2 of its display
    brightness, then decoded. The painting's grey sky gives a dark grey field (about 25–45/255),
    with the hair's warm glow above the jelly in 9:16 (and, since 2026-11-19 centred
    smooth's frame, the grey of the painting's lower half below it). Chosen by eye at
    3840×2160 and 2160×3840.
  - *Test:* in held smooth frames (ticks 175, 300, 635) at 16:9 and 9:16 no full-width row band
    over 2% of the height, and no full-height column band over 2% of the width, is uniformly
    below 4/255; the entry's first ticks (fading up from black) are exempt. Before the ruling the
    worst bands were 43.8% of the height (9:16, tick 635) and 28.4% of the width (16:9, tick
    635).

### 4.6 Rendering

One crate, one WGSL module, `effects/logos/src/logos.wgsl`, one full-screen pass drawn
single-sample into the target's `view`, with a mode branch (picture or jelly). Resources:

- a uniform block written per draw (`queue.write_buffer`): mode, style, transform, fade c and its
  kind (in/out), background index, k, s, y1, y2, the output size;
- an `R8Uint` texture: the 320×400 picture (BEGLOGO, ENDLOGO) or the 185×400 strip (JPLOGO);
- BEGLOGO's and JPLOGO's smooth picture (`SmoothPicture`: the enhancer's decode or art).
  ENDLOGO's pass draws in classic only (smooth ENDLOGO is the nuts, §4.4.1) and binds a 1×1
  stand-in there;
- a storage buffer: the 256-entry 6-bit palette (JPLOGO: after its upload rules). Classic
  BEGLOGO/ENDLOGO write the tick's DAC per draw; smooth and JPLOGO use the picture's own palette,
  written once at creation (and again only if a classic draw replaced it);
- JPLOGO smooth's backdrop: an `Rgba8Unorm` texture (93 × 200) and a linear clamp sampler; the
  other parts bind a 1×1 stand-in;
- JPLOGO classic, doit ticks only: a storage buffer of 560 `vec2<i32>` row entries for rows
  −160..399 (b, a; b = −1 for black), written per draw. Entry ticks send s·k in the uniform
  instead and the shader maps rows analytically (§4.5).

Each `Logo` effect uploads only its own picture; smooth ENDLOGO uploads none (its nuts' pass
has its own resources, §4.4.1).

### 4.7 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks | continuous |
| fades | integer ramps, the port's DAC per tick | real ramps; ENDLOGO's fade-out from c 64 |
| filter | nearest | BEGLOGO and JPLOGO: the learned art, filtered (§4.2, ruling LG-A1); without art, sharp pixels (`picture_pixels`, sharp-pixels spec §4.1, §4.2) |
| JPLOGO entry | the 83 integer scrolls | the closed-form fall |
| JPLOGO jelly | `doit` with the guard, integer rows and even widths | the spring at f/4, real rows and widths, AA silhouette |
| recomposed rows above JPLOGO's screen | marched by the replay | analytic |
| ENDLOGO | the picture | the two nuts, ray-marched (§4.4.1, ruling EL-N1) |

### 4.8 Out of scope

- Nothing of the pictures the next part inherits: BEGLOGO's title under GLENZ's wait and wipe
  is in scope since 2026-12-02 (GLENZ ruling G4): GLENZ draws it with BEGLOGO's own pass,
  `logos::TitlePicture` (`src/title.rs`), BEGLOGO's state at its last tick under `zoomer2`'s
  grey fade (`fade::Kind::Grey`, `fade::zoomer_classic`). JPLOGO's settled picture under U2E's
  whitening is in scope since the same day (U2E rulings U16–U18): U2E draws it with JPLOGO's
  own pass, `logos::JellyPicture` (`src/jelly_picture.rs`), JPLOGO's state at its last tick
  under U2E's fade-in (`LogoPass::draw_whitened`: `fade::whiten_classic` in classic,
  `fade::Kind::Whiten` and `fade::art_add` in smooth, the backdrop scaled to black by step 32).
- `setpalarea`'s short upload and the DAC each part hands on (entries 170–254), invisible here.
  JPLOGO's strip palette carries it (entries 171–255 black), and U2E's whitening uses that as
  the DAC it inherits; no index on JPLOGO's screen is above 65 (U2E spec §3.3).
- JPLOGO's Scroll Lock border, the `0x80` RLE wrap, the interpolation overrun (unreachable),
  `frame += c` (A27: one counter step a tick, as the port).
- The nine (BEGLOGO) and ten (ENDLOGO) unexplained white ticks are kept, as the port keeps them.
- HDR, bloom and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/logos`):
  - the decodes: `SRTITLE.UP`'s indices hash to the port's held `.idx`
    (`e10481c71b2ac341c8424a071e59c0a5c652c0517687f0c1f7d6817d5c004b08`); `PIC.UH`'s to
    `c0e0e259e96dfffd984763818a7891c6af610bdcd8e282375a10336c6637b03c`; the backgrounds (1, 0) and
    painted boxes of §3;
  - the classic DACs, widened as the port's dump `(v·259 + 33) >> 6` and rendered over the
    picture, hash to the port's `.rgb`: BEGLOGO ticks 0, 43, 45, 100, 170; ENDLOGO ticks 48, 96,
    175, 543, 576, 605 (the hashes are pinned in `fade.rs`'s tests);
  - the spring's first entries and the extremes of §3.3; the 83 scrolls; the widths 164–224;
  - the classic JPLOGO row table, rasterised to 320×400 indices for rows 0–399 with the entry's
    offset, hashes to the port's `.idx` at ticks 0, 1, 40, 84, 85, 100, 150, 235, 300, 378, 435,
    462, 635;
  - the extended rows: at counter 91 (tick 175) rows −132..−1 are drawn or guarded and row −133 is
    black; at tick 463 every row below 0 is black;
  - the entry in 9:16 classic: at tick 40 the output's top row has ink (the analytic entry rows
    reach above −160);
  - smooth state: continuity across 84→85, f/4 interpolation at sample points, the closed-form
    entry at 0, 1, 82, 83;
  - `Timeline::at` at every boundary of §3 for each part.
- **Music** (`srr-music`): the anchor tables of §3.1–§3.3, the ENDLOGO `musplus` facts, the
  JPLOGO gate facts, and JPLOGO's ring overflow.
- **Golden images** at 320×180 and 180×320, both styles: BEGLOGO 20, 100, 171; JPLOGO 40, 100,
  235, 300, 635; ENDLOGO 96, 300, 576: 44 PNGs. Since ruling EL-N1 the smooth ENDLOGO ones are
  the nuts' (`tests/nuts_3d.rs`, with 358 too); the pass draws ENDLOGO's in classic only.
  Golden-free:
  - classic at 1600×1200 (5 × 3 output pixels per original pixel): every cell centre equals the
    CPU classic colour within 1/255, at BEGLOGO 100, ENDLOGO 576, JPLOGO 235 and 435;
  - white everywhere at BEGLOGO 10 and ENDLOGO 20; black everywhere at ENDLOGO 607 and JPLOGO 0;
  - JPLOGO 9:16 smooth at tick 300 has ink above the 4:3 screen's top row.
  - JPLOGO smooth, settled (ticks 464 and 700) in 180×320, 360×640 and 300×400: the picture's
    bounding box has the same rows above it as below, within one, and is the picture's own
    size; classic 180×320 still stands on the bottom edge; in 320×180, 320×240 and 240×240
    both styles fill the height; the portrait entry shows nothing at tick 0, is at rest at 84,
    and never passes the floor.
  - Every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
- **Export:** the registry entries export like any other; no new export test.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.

## 6. Repository changes

- `assets/BEG/SRTITLE.UP`, `assets/END/PIC.UH`, `assets/JPLOGO/ICEKNGDM.UP` and their
  `PROVENANCE.md` rows.
- `effects/logos` (srr-core, srr-gpu, sr-assets, wgpu, bytemuck, anyhow; dev: sha2).
- `srr-music`: `BEGLOGO_START`, `JPLOGO_START`, `ENDLOGO_START`.
- `bins/remastered`: three registry entries; `assets::module("MUSIC0")` if absent.
- README: the three parts in the effect list and `--part` names.

## 7. Rulings to confirm

- **BL1 — BEGLOGO music is block 1's** (MUSIC0 continued from PAM, skip 7485), not the port's
  `--part beglogo` (block 2: MUSIC1 from order 0, GLENZ's opening). Cost if wrong: different music
  under the 2.5 s title card.
- **BL2 — BEGLOGO's lead-in white is 63** (`--part`), not block 1's 62 for ticks 0–31. Cost: none
  visible.
- **BL3 — outside BEGLOGO/ENDLOGO's picture is the background index** (white / black), both styles,
  in place of clamp-to-edge; the "S" cut at column 1 stays. Cost if wrong: three faint near-white
  streaks at rows 213–217 in 16:9, smooth and classic.
- **EL1 — ENDLOGO music is U2E's continued** (blocks 1–4, skip 3909): hold 175–542, fade-out
  543–606, 608 ticks; not `SECOND 5`'s 808. Cost if wrong: a 200-tick shorter hold than the port's
  `--part` run.
- **EL2 — ENDLOGO opens white from tick 0** (block 4), not `--part`'s black tick 0. Cost: none.
- **EL3 — smooth fade-out starts at the held picture** (c 64 at 542). Cost: look only.
- **JL1 — JPLOGO keeps the `--part` alignment** (the original's trace), not the port's block-3
  chain (11 ticks later). Cost if wrong: the jelly lands 11 ticks earlier relative to the music
  than in the port's block 3.
- **JL2 — JPLOGO is floor-anchored**, `fit_inside(240, 240)`; 9:16 shows 311 rows above the screen.
  Cost: look only. **Classic only since 2026-11-19**: smooth centres the
  settled picture in a portrait frame (§4.1).
- **JL3 — the entry is scaled to the output height** in 9:16 (k = H_rows/400 ≈ 1.78), so the fall
  is faster there. Cost: look only. Since 2026-11-19 the scale is the rows from the top
  edge to the floor over 400: still 1.78 for classic, 1.39 for smooth's centred frame.
- **JL4 — classic marches rows above the screen** with the same replay and guard. Cost: none in
  4:3/16:9.
- **JL5 — smooth's jelly**: the spring at f/4 (no held entries, ≤ 1 tick phase), real widths, no
  palimpsest, AA silhouette, linear 84→85. Cost: look only.
- **JL-M1 — smooth settles at tick 464**, one tick after classic's 463 (spring step 94 is
  (−22, 6378)); within JL5's phase. Cost: none visible.
- **JL-M2 — smooth JPLOGO's stage is an ambient backdrop** (§4.5): the jelly's picture blurred
  (σ 16 strip texels at mip 1), stretched to cover the output through the jelly's current
  mapping, at 0.7 saturation and 0.2 display brightness, in every shape, because the black
  stage (43.8% of the height in 9:16 for 4.6 s, 28% each side in 16:9) is a bar under the
  binding no-bars rule. **Classic keeps the original's black stage** (the TC6 precedent),
  **flagged for the reviewer's look check**. Cost if wrong: smooth no longer shows the original's
  black stage.
- **JL-M3 — in 16:9 the jelly's flight above row 0 leaves the output** (§4.1): the original
  frame's own composition, not a crop of it. Cost: look only.
- **SR1 — smooth's de-ringed Catmull-Rom** (clamp to the 2×2 nearest taps). Cost: slightly softer
  edges than plain Catmull-Rom. *Since 2026-11-13 the filtered path only (`picture_sample`, for
  replacement art): smooth draws the pictures as sharp pixels (sharp-pixels spec §4.1, §4.2).*
- **EL-N1 — smooth ENDLOGO is the 3D nuts** (2026-11-28, the reviewer's "Looks good! Let's use
  the new 3d nut scene."; §4.4.1). Smooth ENDLOGO draws the ray-marched nuts under the picture's
  fades and builds no picture, timeline or decode; classic ENDLOGO stays the original picture,
  byte for byte; BEGLOGO and JPLOGO are untouched in both styles. `endlogo-3d` was the last
  experiment, so `--experiment` went with it (foundation spec §3), and ENDLOGO's replacement-art
  slot went too (nothing read it, and no `endlogo.png` ever shipped). The credit still `cred-19`
  shows the nuts at tick 358, the painting's pose. Cost if wrong: a 4K frame costs about 8 ms
  where the picture cost almost nothing.
- **sha2** stays a dev-dependency (TC3).
