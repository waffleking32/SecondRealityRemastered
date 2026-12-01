# Second Reality Remastered: CRED and ENDSCRL

Date: 2026-11-02. Status: implemented (branch `remaster-credscrl`). Builds on the foundation spec
`docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§1 intent and decisions, §2 the
`Effect` interface and lifecycle amendment, §3 time, music and output, §5 testing, §6 rules).
The new crate depends on `crates/srr-text`, the shared glyph distance-field builder that ALKU
creates (ALKU is implemented first; its spec §4.7.1 defines the API). Outside the new crate the
changes are:

- `srr_music::Start` gains one field, `fade_from: Option<i64>` (§3.3), set to `None` in every
  existing `Start` literal;
- two `Start` constants, `CRED_START` and `ENDSCRL_START`;
- two registry entries, `cred` and `endscrl`;
- `MUSIC0` in `bins/remastered/src/assets.rs` if no earlier merge has added it;
- three assets in `assets/MAIN/DATA/`;
- the README.

## 1. Intent

The last two parts of Second Reality. Both draw text from a proportional font that the part
finds by scanning a glyph strip, so one crate, `effects/credscrl`, holds both, with the strip
scan, the text layout and the smooth glyph renderer shared. The registry gets two effects,
`cred` and `endscrl`.

- **CRED** is the credits. There are 21 screens. On each, a 160×100 picture (most are scenes
  from the demo's parts) slides in from the right, and a centred caption of one to four lines
  ("GRAPHICS - MARVEL", "MUSIC - SKAVEN", …) rises from the bottom edge. Both decelerate into
  place, hold for 200 ticks, then accelerate away: the picture to the left, the caption back down.
  Each screen lasts 363 ticks, and the whole part lasts 7,623 ticks (108.766 s).
- **ENDSCRL** is the end scroller. Grey-on-black text on a 640×400 screen scrolls up one
  scanline every two ticks. It holds the copyright, the Assembly '93 sponsors, contact details
  and the greetings, and it ends by itself when the text reaches its `%` line (tick 22,967).
  The demo then ends: the shell fades the music over 64 ticks and shows 20 ticks of blank
  screen. The remastered effect includes that ending (ruling ES1), so it lasts 23,052 ticks
  (328.910 s).

The foundation's binding decisions apply unchanged:

- 4K at ≥ 120 fps;
- 16:9 and 9:16 recomposed natively, with no bars and no crop;
- continuous time;
- the music unchanged (48 kHz, enhanced);
- the look chosen per effect with `--style smooth|classic`;
- each effect a pure function of time.

### Choices made for these effects (stated, not asked; §7 lists them as rulings to confirm)

- **The music is the demo's chain, not the port's `--part` runs** (§3).
  - In blocks 1–4, MUSIC0 plays on from U2E (order 18) through ENDLOGO, CRED and ENDSCRL with no
    restart (`part-sequence.md` §5). ENDLOGO's draft already plays U2E's music continued, as
    `ENDLOGO_START { MUSIC0, 18, skip 3909 }` (ruling EL1).
  - CRED continues it with `skip` 4517 (3909 + 608), and ENDSCRL with `skip` 12,140
    (4517 + 7623). Ruling CS1.
- **The timing is the port's.** Its screens are 363 ticks, where the release's are 3 to 4
  frames longer (CPU time, A11/A53), and ENDSCRL starts where the port's chain hands it over.
  The port wins (ruling CS2).
- **Classic is the faithful look.** It reproduces the port's index planes and DACs tick by tick.
- **Smooth is the remaster.** It moves continuously and draws crisp, anti-aliased text from the
  original glyph bitmaps, using signed distance fields from the shared `crates/srr-text`
  (ALKU's AK6 method; ruling CS3).
  - CRED's smooth captions use all 30 authored rows of each glyph. The original shows only the
    even 15 (ruling CR2).
- **No bars:**
  - Both parts are text and small pictures on a uniform black screen. Black (index 0) is their
    own background at every edge (ENDLOGO's BL3 rule).
  - ENDSCRL: outside the text column both shapes show black, the scroller's own text field, and
    nothing is invented around it (ruling ES2, confirmed by measurement at implementation).
  - CRED smooth: the picture would otherwise sit in black bands (6.4% rows at 16:9, about a
    quarter above and below at 9:16), so it gets JPLOGO's ambient backdrop, and the pictures'
    edge-connected black shows it (rulings CR-M1, CR-M1a). CRED classic keeps the black.
  - Every motion that crosses an edge is anchored to the output's edges, as TECHNO's slides and
    JPLOGO's entry are: the CRED picture enters from the output's right edge and leaves at its
    left, and the caption rises from the output's bottom.
  - In portrait, ENDSCRL shows more lines (§4.3, ruling ES3).

### Success criteria

1. `remastered --part cred` and `--part endscrl` each play with their music, live, at any refresh
   rate, landscape or portrait, in both styles.
2. `--export out.mp4 --size 3840x2160 --fps 120` writes each part deterministically, and so does
   `--size 2160x3840`. CRED lasts 7,623 ticks (108.766 s). ENDSCRL lasts 23,052 ticks
   (328.910 s): its music fades out from tick 22,968 and is silent from tick 23,031.
3. In `classic` at 4:3, each part's index plane and DAC equal the port's at the ticks of §5,
   hashed with SHA-256 against the port's dumps.
4. The gate passes: tests, clippy `-D warnings` in debug and release, and the goldens.

## 2. Reference

The port is the reference for the maths, timing and data, and it wins over any number here:

- `SecondRealityRust/bins/secondreality/src/parts/cred.rs`:
  - `image_data` (`main`'s 21 `screenin` calls, the captions, the font raster and
    `fonaorder`);
  - `scan_metrics`;
  - `repair_palette`;
  - `open_ramp`, `close_ramp`;
  - `Display`, `split_scanline`, `iris_display`;
  - `show_screen`, `draw_centred`, `draw_picture`.
- `parts/endscrl.rs`:
  - `image_data`, `Strip::scan`, `read_text_mode`, `line_rows`;
  - `read_line`, `render_line`, `do_scroll`;
  - the tick map: `MODE_TICK` 1, `FIRST_SCROLL_TICK` 3.
- `shell/sequence.rs` for the end of the demo: `EXIT_FADE_TICKS` 64, `EXIT_BLANK_TICKS` 20,
  `exit_stage` and `music_after_tick`; `audio::fade_music`.
- `shell/music.rs`: `music_for_part` gives `cred` MUSIC0@26 and `endscrl` MUSIC0@43. Neither is
  used.
- `wiki/CRED.md`, `wiki/ENDSCRL.md`; `docs/fidelity/cred.md`, `endscrl.md`, `part-sequence.md`.
- The original source: `upstream/SecondReality/CREDITS/MAIN.C`, `ENDSCRL/MAIN.C` (the tree's
  version; the shipped images differ, `endscrl.md` §1, `cred.md` §9).
- The assets, copied byte for byte into `assets/MAIN/DATA/`:

| file | bytes | SHA-256 |
|---|---|---|
| `CRED.EXE` | 148,711 | `aa6d3d6d977259ada269ccc89e770ba4185840e98852f8bd74e76da0468a586f` |
| `ENDSCRL.EXE` | 9,965 | `9fc42d30e5c34c4c943e557482c8a63795e3f95d861770b65d361a6b09c23236` |
| `ENDSCROL.TXT` | 6,141 | `11067c5f245a22d6a50ad366f312e562caad6958d1f73147eb667c8f2de37bed` |

  `sr_assets::exe::unpack` (in the pinned `sr-assets`) gives the 426,384-byte CRED image and the
  135,424-byte ENDSCRL image. The data sits at the offsets the port names:
  - CRED: DGROUP `0x67520`, the font `0x29f0` (1,500 × 40), `fonaorder` through the far pointer
    at DGROUP + `0x92`, the pictures at segments `0x1145 + k·0x419`, and the captions at
    DGROUP + the 21 offsets of the port's `RELEASE_SCREENS`;
  - ENDSCRL: DGROUP `0x1c890`, the raster `0x112e0` (1,550 stride, 30 rows), `fonaorder` at
    DGROUP + `0x92`, and the text array at `0x18e0`.

## 3. Timelines and music

All rows were **measured on 2026-11-02** from the port's release binary:

```
secondreality --block 4 --headless --dump-dir DIR \
    --dump-frames … --positions …/pos.csv --sound-quality enhanced --audio-dump …/audio.wav
```

Further frames come from a second `--block 4` run (`b4x`) and a `--block 5` run (`b5`). The
measurements use the per-tick CSV and the dumped `.idx`/`.rgb` frames, with Python models that
reproduce those frames byte for byte (§3.4). In `--block 4`:

| part | starts at boot index |
|---|---|
| U2E | 418 |
| ENDLOGO | 4317 |
| CRED | 4925 |
| ENDSCRL | 12548 |

CRED's tick n is boot 4925 + n, and ENDSCRL's is boot 12548 + n. The CSV labels 7,623 ticks
`cred` and 23,053 ticks `endscrl`; the last 84 of those are the shell's exit stage, which keeps
the part's name.

### 3.1 CRED

A screen k (0–20) covers ticks 363k to 363k + 362, and τ = T − 363k is the tick within it. Every
screen follows the same map (`MAIN.C:161-213`; the port's module doc):

| τ | what happens | on screen |
|---|---|---|
| 0 | `tw_setsplit(400)`, `tw_clrscr`, `tw_setstart(160*200)`: parked | black |
| 1 | the screen's repaired palette, the caption (`prtc` from logical line 16, step 42), the picture at +16 | black (the display is parked on the empty line 400) |
| 2–103 | the open loop, step i = τ − 2 (0–101), `y_i`: 25,600, then `y = y·12/13` truncated, down to 1 | the iris opens; black until τ 3 |
| 104–303 | the hold: 200 waits, nothing written | the state of `y = 1` |
| 304–362 | the close loop, step i = τ − 304 (0–58), `y_i = 15·i(i − 1)/2` (0, 0, 15, 45, … 24,795) | the iris closes; black at τ 361–362 |

From a step's y:

- `yy = 320 − y/80` when opening and `320 + y/80` when closing;
- the line compare is `y/128 + 200`;
- the split row is `s = (y/128 + 201)/2`, all integer divisions.

At the hold, yy = 320 and s = 100.

**What the display shows** (the port's `Display` and `View`; the model in §3.4):

- Above the split (rows r < s): screen column x shows picture column `px = x + yy − 400` of
  picture row r, when 0 ≤ px < 160 and r < 100, as index `pixel + 16`; otherwise index 0.
  So the picture's left edge is at x = 400 − yy:
  - 400 (off the right edge) at yy = 0;
  - 80 at the hold;
  - −229 (gone) at the last close step.
- Below the split (rows r ≥ s): screen row r shows caption-memory logical line `2(r − s)`. Only
  the even logical lines are shown, so a 32-row glyph appears as 16 display rows, and the odd
  rows are never seen. The caption's first line (logical 16) shows at display row s + 8.
- At τ 0–1 the display is parked on line 400, which is empty.
- At τ 2–3 and 361–362 nothing is on screen: the picture is past an edge, and the caption is
  below row 199.

| tick (screen 1) | yy | s | how it is known |
|---|---|---|---|
| 0–3 | parked / 0 / 25 | – / 200 / 192 | measured: all black (`4f798803…`) |
| 4 | 48 | 185 | measured: first ink, `261c18fa…` |
| 10 | 152 | 153 | measured |
| 50 | 314 | 102 | measured |
| 102–305 | 320 | 100 | measured: 102 = 103 = 104 = 200 = 303 = 304 = 305 (`8f5d0cf4…`) |
| 330 | 380 | 119 | measured |
| 361–362 | 619 / 629 | 194 / 197 | measured: black |

**The data:**

- **The font.** It is 1,500 × 40 with values 0–9. The scan over 32 rows finds the 47 runs of
  `fonaorder` (`ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789/?!:,."()+-`); the blank is column 1,468,
  width 8.
  - The glyphs are authored 30 rows tall: rows 0–29. Row 30 is empty, rows 32–39 hold A8's
    92 stray pixels, and row 31 holds 2 more (odd, so never displayed).
  - The odd rows are real artwork. Of the odd-row cells in or next to ink, 3,812 lie between
    their even neighbours and 29 do not: the font was drawn at twice the vertical resolution the
    display shows.
- **The captions** are the port's `RELEASE_SCREENS`. Their widths (Σ `fonaw + 2`) are 114–244,
  and the widest line is "MUSIC - PURPLE MOTION". `prtc` starts a line at `160 − ⌊w/2⌋`.
  - At the hold, ink spans columns 38–279 and display rows 108–185 (four lines: logical lines
    16, 58, 100 and 142).
  - Several captions begin with an empty line, which pushes them down one line step.
- **The pictures** are 21 `FC FC` blobs, each 160 × 100 with a 6-bit palette. They use 14–240
  colours, and some have bright edges (screens 4, 7, 8 and 10).
- **The palette.** `repair_palette` moves entries 0–239 to 16–255 and writes the grey ramp
  `7a` (a = 0–9) into entries 0–9. Caption values 0–9 are the greys, and 9 is 63, white. Index 0
  is black in every screen's DAC.

The effect lasts **7,623 ticks**. ENDSCRL follows on the next tick.

**Music, ruling CS1.**

- `CRED_START = Start { song: "MUSIC0", order: 18, skip: 4517, pre_roll: 0, tick_offset: <found>, fade_from: None }`.
- 4517 is `ENDLOGO_START.skip` (3909) + ENDLOGO's 608 ticks, the same tick numbering as
  ENDLOGO. Expect `tick_offset` 1, as ENDLOGO's.
- Anchors (effect tick, published), from the `--block 4` CSV. Each pair is a row's last tick and
  the next row's first:

| tick | published | | tick | published |
|---|---|---|---|---|
| 1 | (26, 56) | | 3969 | (34, 63) |
| 2 | (26, 57) first | | 3970 | (35, 0) first |
| 45 | (26, 61) | | 7390 | (42, 63) |
| 46 | (28, 0) first | | 7391 | (43, 0) first |
| 606 | (28, 63) | | 7617 | (43, 25) |
| 607 | (29, 0) first | | 7618 | (43, 26) first |
| | | | 7622 | (43, 26) |

- CRED reads no music. The anchors only tie the remaster to the chain.
- The `--block 5` chain (`SECOND 5`, MUSIC0 restarted at order 25) also publishes 26:56 at
  CRED's tick 0 and 26:57 first at tick 2.
  - Its audio is not the same samples: a 4,096-byte window of block 5's dump from CRED's span
    (near CRED tick 3,000) occurs nowhere in block 4's dump.
  - The port's `--part cred` seeks order 26 directly. So CS1 keeps the blocks 1–4 chain.

### 3.2 ENDSCRL

The tick map (the port's module doc; `endscrl.md` §1, §5):

| tick | what happens | on screen |
|---|---|---|
| 0 | `dis_partstart` and its wait | CRED's last frame: black (320×200 in the port's dump) |
| 1 | mode 0eh with CRTC 9 = 0 (640 × 400, which clears memory); DAC 1 = 20, 2 = 40, 3–15 = 60 (6-bit grey); entry 0 stays CRED's black | black (still 320×200 in the dump) |
| 2 | the loop's first wait | black, 640 × 400 |
| 3, 5, 7, … | `do_scroll`: one new scanline at the bottom; the display start moves down one line | the text rises one row per two ticks |
| 22,967 | the `do_scroll` that reads the `%` line: it draws nothing (`%` has width 0), and `exit(0)` follows | black |

**The scroll state.** After tick T, `do_scroll` has run n(T) = 0 times for T < 3, and
n(T) = ⌊(T − 1)/2⌋ times from T = 3 on. The text is one long column of **global rows**.

- Text line i lasts `rows_i` rows: 25, or a control line's count (§ below). Global row g is
  font row g − start_i of the line i that holds it.
- Screen row j (0–399) shows global row `g = n − 400 + j`, or black when g < 0.
- So a row shows at the bottom (j = 399) on the same step it is written, and leaves the top
  400 steps later.

| tick | n | ink rows | how it is known |
|---|---|---|---|
| 2 | 0 | 0 | measured: black (`24a046dc…`) |
| 3, 4 | 1 | 1 | measured: equal frames (`b6316a0a…`) |
| 5, 6 | 2 | 2 | measured |
| 100 | 49 | 18 | measured |
| 183, 184 | 91 | 36 | measured: the port's tick for the reference frame 9100 (`endscrl.md` §6.1) |
| 1000 | 499 | 161 | measured |
| 5000 | 2499 | 148 | measured |
| 22350 | 11174 | 1 | measured: the last ink, global row 10,774 at screen row 0 |
| 22351 on | 11175 | 0 | measured: black at 22,351, 22,966, 22,967, 22,968, 23,031, 23,032, 23,051, 23,052 |

**The text.**

- `ENDSCROL.TXT` is read in text mode: carriage returns are dropped, leaving 5,599 bytes kept.
  The line reader stops at the `%` line, line 537.
  - Lines 0–536 sum to 11,482 rows: n = 11,483 at the `%` step, T = 3 + 2·11,482 = 22,967.
  - With the `%` line's own 25 rows, the table has 11,507 global rows.
- **Control lines.** A line starting with `[` draws nothing and lasts its count, read as
  `(t[1] − '0')·10 + t[2] − '0'`. There are 135 `[12`, 14 `[10` and 8 `[15` lines, and 6 `[8`
  lines. A `[8` lasts 42 rows, because its newline is read as the second digit (D7, kept).
- **Layout.** Every other line lasts 25 rows. It is centred at `tstart = (639 − w)/2` (C
  division), where w = Σ (`fonaw[c]` + 2), and its pen advances `fonaw[c] + 2` per character.
  - The widest line is 592 pixels ("Syntax Error & Tempus Thales / iCE USA", line 367), and ink
    spans columns 23–612.
  - 267 text lines have ink, and there are 4,034 inked glyph instances (characters of non-zero width other than the blank).
  - The text uses 74 distinct characters. Three of them have width 0 and draw nothing: `\t`,
    `"` (not in `fonaorder`, so the original's quotes are invisible; kept, ruling ES5) and `%`.
- **The font.** The raster is 1,550 × 30 with values 0–3, ink in rows 0–20. The scan over 25
  rows follows the 80-character `fonaorder`; the blank is column 1,530, width 16. 70 inked
  glyphs are used. Glyphs XOR into four planes (`render_line`), and the shipped text has no
  overlaps.
- **Colour:**
  - value 1 is (20, 20, 20), 2 is (40, 40, 40) and 3 is (60, 60, 60) in 6-bit units;
  - the port's dump widens them to 81, 162 and 243;
  - value 0 is black.
- The last inked global row is **10,774** ("Second Reality", line 508, font row 17). After it
  come 708 blank rows before the `%` (rows 10,775–11,482): 618 ticks of black scroll, then the
  `%`.

**The end of the demo** (`shell/sequence.rs`, `MAIN/U2.ASM:935-994`):

- On the tick after the part's `Finished` (22,968) the run enters `Stage::Hold`.
- Each hold tick composes the last frame (black), and after the tick's music poll it lowers the
  module's global volume by one (`fademusic`, `audio::fade_music(player, 1)`).
- After 64 such ticks (`EXIT_FADE_TICKS`), `fatalexit`'s text mode is 20 ticks of black screen
  (`EXIT_BLANK_TICKS`), and then the run ends. The text-mode end box (`printend`) follows; it is
  printed to the terminal.

So in effect ticks:

| ticks | what plays |
|---|---|
| 22,968 | the poll at full volume (64) |
| 22,968 + j | the poll at volume 64 − j |
| 23,030 | the last audible poll (volume 2) |
| 23,031 | volume 1: silent (every sample 0) and black |
| 23,032–23,051 | silent (volume 0) and black |
| 23,052 | the end, 84 ticks after 22,967, as the port's `a_demo_run_ends_after_the_scroller_ends_itself` asserts |

Measured in the `--block 4` audio dump (enhanced, 48 kHz), with poll index = boot − 418 + 10
under U2E's draft offset:

- the per-tick peak falls roughly linearly through the fade (1,770 at tick 23,027, 115 at
  23,031);
- the last non-zero sample is at frame 24,087,663, the **last** frame of tick 23,030's poll
  (corrected at implementation: an earlier draft called it the first frame of tick 23,031's
  poll; `srr-music`'s `Music`, byte-identical to the port's dump, puts it at 23,030's end);
- everything after it is 0, so the stream is silent from tick 23,031 (the poll at volume 1
  rounds every sample to 0).

**Duration: 23,052 ticks** (ruling ES1). The last frame (black) holds after it.

**Music, ruling CS1.**

- `ENDSCRL_START = Start { song: "MUSIC0", order: 18, skip: 12140, pre_roll: 0, tick_offset: <found>, fade_from: Some(22968) }`.
- 12,140 = 4517 + 7623. Expect `tick_offset` 1.
- Anchors from the `--block 4` CSV:

| tick | published | | tick | published |
|---|---|---|---|---|
| 3 | (43, 26) | | 22906 | (47, 63) |
| 4 | (43, 27) first | | 22907 | (48, 0) first |
| 327 | (43, 63) | | 22959 | (48, 2) |
| 328 | (44, 0) first | | 22960 | (48, 3) first |
| 13320 | (63, 63) | | 23046 | (48, 7) |
| 13321 | (33, 0) first: the module's loop | | 23047 | (48, 8) first |
| | | | 23051 | (48, 8) |

- The module keeps playing (and publishing) under the fade.
- The port's `--part endscrl` seeks MUSIC0@43, derived rather than measured (`music.rs`), and is
  not used.

### 3.3 The fade in `srr-music`

The foundation already lists "the fade" among the shell pieces `srr-music` rewrites (§3). This
part needs it:

- `Start` gains `pub fade_from: Option<i64>`. `None` everywhere but ENDSCRL.
- `Music::poll`, after `player.poll()` and the count, when `effect_tick() >= F`, lowers the
  global volume by one, saturating:
  `player.set_global_volume(player.global_volume().saturating_sub(1))`, as the port's
  `fade_music`. The pinned `sr-audio` has `Player::global_volume` and `set_global_volume`.
- So the poll of tick F + j plays at 64 − j (MUSIC0's header global volume is 64), and tick
  F + 64 onwards is silent. Live and export share `Music`, so both fade identically.

### 3.4 How the models were checked

- `credmodel.py` reads the CRED image (`out/release-images/CRED.img` from the port's
  `dump_the_unpacked_images`): the 21 pictures, the captions and the font. It builds the caption
  memory as `prt` does, and renders the display from (yy, s) as above.
  - It reproduces all 42 dumped `.idx` frames: screen 1 at τ 0–4, 10, 50, 102–104, 200, 303–305,
    330, 361–365, 466; screens 4, 10 and 21 at τ 3, 5, 20, 150, 340 and 361; and 7259 and 7622.
  - With the repaired DAC widened `(v·259 + 33) >> 6`, it reproduces 13 `.rgb` frames. All
    differences are 0.
- `scrlmodel.py` reads the ENDSCRL image and the text, replays `read_line`, `line_rows` and
  `render_line` (with the XOR), and builds the 11,507-row table. It reproduces all 21 dumped
  640×400 `.idx` frames at every tick of the §3.2 table. Ticks 0 and 1 are the 320×200 black
  frames.
- `sdfcheck.py` measures §4.4's distance-field masks.
- The scripts and dumps are in a scratch folder.

## 4. The remaster

### 4.1 Shared: the crate and the text pipeline

`effects/credscrl` (package `credscrl`) holds:

- `image`: the two unpacked images and the reads of §2. Refused like the port's: the image
  layout, the call count and any relocation inside the read data (adapted from both parts'
  `image_data`).
- `strip`: one run scan, `scan(raster, stride, rows, order, blank) -> Metrics { fonap, fonaw }`,
  used by both parts with their own parameters (CRED 1,500 stride / 32 rows / blank (1468, 8);
  ENDSCRL 1,550 / 25 / (1530, 16)).
- `glyphs`: the smooth text. It hands each font's coverage bitmaps to `srr_text::build`
  (§4.4), uploads the atlas and runs the glyph instance pass into a coverage target.
- `cred`, `endscrl`: the parts' data, timelines and classic CPU frames.
- `pass` and `credscrl.wgsl`: the composite pass, the glyph pass and their resources.
- `effect`: `Cred` and `Endscrl`, each `impl Effect<Gpu>`.

The distance fields are built by `crates/srr-text` (ruling CS3): ALKU creates
it and `credscrl` consumes it unchanged. It is GPU-free; `credscrl` does the upload and the
pass.

**Colour order** (as TECHNO and LOGOS):

- values are formed in 6-bit display units, then `v/63` is decoded with `srgb_decode`
  (srr-gpu's snippet);
- smooth interpolates or blends before the decode, in display units;
- classic reads the integer DAC of the tick.

### 4.2 CRED

**Units.** The original is 320 × 200 at 4:3, so a display row is 1.2 units and the screen is
**320 × 240 units**. A transform `[kx, ky, cx, cy]` maps output pixels to units, as TECHNO's
`view_transform` does. In those units:

- the picture at the hold covers x 80–240, y 0–120;
- caption logical line L shows at y = 1.2·s + 0.6·L.

**Framing** (ruling CR1): `fit_inside(256, 240)` about (160, 120).

- 256 covers the captions' ink, columns 38–279, with margin.
- 4:3 and 16:9 are height-limited, the same as a 320-wide fit; 16:9 gains black at the sides.
- 9:16 is width-limited, 1.25× larger than a 320-wide fit, with black above and below. Black
  is the screen's own background, so this extends the artwork's edge (the BL3 rule).
- Nothing in the original sits outside 38–279 at the hold.

**The motions, output-anchored.** Let W and H be the output's width and height in units.

- Picture: its offset is `dx = y/80` pixels to the right while opening and `−y/80` while closing
  (`dx = 320 − yy`). It is drawn at `dx·k_x`, with `k_x = max(1, (W/2 + 160)/320)`. So at
  dx = 320 its left edge is 80 units beyond the output's right edge, as the original's is beyond
  x = 320. In 16:9 k_x = 1.1667; in 4:3 and 9:16 it is 1.
- Caption: its rise is `s − 100` display rows, drawn at `(s − 100)·k_y`, with
  `k_y = max(1, (H/2 − 9.6)/110.4)`. The first line's top is at y = 1.2·(100 + (s − 100)·k_y) + 9.6
  units, so at s = 192 (τ 3, the last black open step) it sits exactly on the output's bottom
  edge, as in the original. That keeps τ 0–3 and 361–362 black in every shape. In 9:16
  k_y = 1.974; in 4:3 and 16:9 it is 1.
- The picture's rows stay fixed (y 0–120). The split never covers the picture, because s ≥ 100
  always.

**Classic** (whole ticks):

- the state (screen, yy, s) of ⌊t⌋ from §3.1's integer ramps;
- the offsets quantised to whole original pixels and rows, rounded away from the hold:
  `q(x) = sign(x)·⌈|x|⌉` of `dx·k_x` and of `(s − 100)·k_y` (ruling CR-M2). A floor would put
  9:16's caption at τ 3 at 346.8 units against a bottom edge of 347.56, so its top glyph row
  would show on the last pixel row a tick early; rounding away from the hold never shows more
  of the picture or caption than the real offsets do. At 4:3 (k_x = k_y = 1) the offsets are
  whole, so the port's index frames are unchanged; at 16:9 the rise is whole (k_y = 1) and the slide
  `dx·1.1667` lands at most one original pixel further out than a floor would put it;
- per output pixel, the original's cell (⌊x⌋, ⌊y/1.2⌋):
  - the picture texel (index + 16) inside the picture;
  - else the caption-memory value of logical line 2·(row − s′) (the even rows only, as
    displayed);
  - else 0;
- then the screen's repaired DAC.

At 4:3 this is the port's frame (§5): the index planes and the DAC are byte-identical to the
port's; the GPU's RGB, through the shared sRGB path, is within 1/255 of the widened DAC (on
Dozen some entries, such as 6-bit 32 and 53, land 1/255 low).

**Smooth** (ruling CR4):

- **Open**, with u = τ − 2 real, clamped to [0, 101]:
  `y(u) = 25600·(r^u − r^101)/(1 − r^101)`, r = 12/13. It reaches 0 exactly at u = 101, and at
  every integer step it is within 2.78 of the integer ramp (0.035 px, 0.011 rows).
- **Close**, with u = τ − 304: `y(u) = 7.5·u(u − 1)` for u ≥ 1, else 0. This is the closed form
  of `y += v, v += 15`, exact at every integer step.
- Real `dx = ±y/80` and rise `y/256` (so the caption sits at s = 100 + y/256), with the same k_x
  and k_y.
- τ < 2 is the parked black, as is any state with nothing on the output.
- **Picture:** the 160 × 100 texture with the screen's palette, drawn as sharp pixels
  (`picture_pixels`; since 2026-11-13, sharp-pixels spec §4.5, which replaced LOGOS's de-ringed
  Catmull-Rom of ruling CR3 here). With a still (below) the picture is the art, filtered.
  - Taps clamp to the picture's own edge.
  - The rectangle's border is antialiased by analytic coverage against black, so a picture's
    edge stays crisp at 9× magnification instead of being smeared into the background.
- **Caption:** distance-field glyphs (§4.4) from rows 0–29 of each glyph, 1 × 0.6 units per font
  pixel. The coverage of a value v is 7v/63 = v/9, and the text is drawn in the ramp's white, 63.
  Glyph row i of line ℓ is at y = 1.2·s + 0.6·(16 + 42ℓ + i).
  - Classic shows even row i over the 1.2 units of rows i and i + 1. Smooth puts each of the 30
    rows in its own 0.6-unit slot (ruling CR2).
- **Composite:** the ambient backdrop (ruling CR-M1), then the picture in linear light
  (premultiplied, times its rectangle coverage), then the caption α in display units. The picture
  and the caption never overlap.
- **Backdrop** (ruling CR-M1, JPLOGO's JL-M2 method): the screen's picture in linear light,
  Gaussian-blurred by σ 14 units (artwork-weighted), stretched about the centre to cover the
  output, desaturated to 70% and scaled by a gain of 0.2, raised for dark pictures until its mean
  display luma reaches 0.06, at most 0.5 (screens 0 and 12). The gain is multiplied by the share
  of the picture's width on screen, so it fades with the iris and τ 0–3 and 361–362 stay black.
  Classic keeps the original's black.
- **The pictures' own black** (ruling CR-M1a): pure-black texels 4-connected to a picture's edge
  are the screen's background (the BL3 rule), so smooth shows the backdrop there; black inside
  the artwork stays.
- **The stills** (2026-11-20, ruling CR-S1): smooth draws each screen's picture from
  `assets/art/cred-NN.png`, a 1280 × 800 still of the remaster at the moment the original
  picture shows (`tools/cred-stills`; the table and masks are in `assets/art/README.md`), filtered,
  with its alpha as the cut-out (CR-M1a's background where the still is transparent). With art
  the backdrop and its gain are built from the art (boxed down to 160 × 100 in linear light, its
  alpha the artwork's weight), so they follow the still's composition. Without a file a screen
  falls back to its index picture as above. Classic never reads the art.

### 4.3 ENDSCRL

**Units.** The original is 640 × 400 at 4:3, so a row is 1.2 units and the screen is **640 × 480
units**.

**Framing** (ruling ES2): `fit_inside(600, 480)` about x = 320, with the text column centred
(lines centre at (639 − w)/2 + w/2 ≈ 319.5; ink spans 23–612).

- **16:9 and other wide shapes** are height-limited. They show the original's 400 rows exactly,
  with the text column in the middle and black to the sides.
  - Why black, and not a backdrop: the original's whole screen is black text background, so black
    *is* its edge. A plausible extension adds nothing.
  - A starfield or gradient would be invented artwork, under the part where Future Crew thank
    their audience.
  - The column is centred because every line is centred.
- **9:16** is width-limited at 600 units (the widest line, 592 pixels, fits). Its height is
  H = 888.9 rows, so it shows 2.2× the original's lines.
- The output's **bottom edge is the original's bottom row**: text enters there, as it does in
  the original.

**The scroll, output-anchored** (ruling ES3).

- A rigid column moving up at the original's rate would leave the last lines on the taller
  screen when the text ends: "Second Reality" would still be 180 rows from the top at the `%`.
- Instead the column moves at v rows per step, with
  `v = (H + 10773)/11173` (v = 1 when H = 400; 1.04376 in 9:16).
  - It is chosen so that global row 0 enters at the bottom on the original's tick 3, and the
    last ink row (10,774) leaves the top on the original's tick 22,351.
  - The text is 4.4% faster in 9:16. Nothing in the music depends on ENDSCRL's scroll.
- Row g's distance above the output's bottom edge, in rows, after s steps is
  `d(g, s) = 1 + v·(s − 1) − g`. It is drawn over output rows [H − d, H − d + 1) (from the top)
  when 0 < d ≤ H.
  - At v = 1 this is j = 400 − (s − g), the original's `g = n − 400 + j`.
- H is the output's height in rows: output height in units / 1.2.

**Classic** (whole ticks):

- s = n(⌊t⌋), and d quantised as `⌈1 + v·(n − 1)⌉ − g` (n ≥ 1; nothing for n = 0), rounded
  toward leaving: row g covers output rows [H − d, H − d + 1), so it is gone only once
  d ≥ H + 1. A floor would leave the last ink row on the top output rows at ticks
  22,351–22,352 in 9:16 (⌊889.93⌋ = 889 < H + 1 = 889.89 at step 11,175); the ceiling makes it
  leave at 22,351 for every H, and row 0 still enters at step 1 (⌈1⌉ = 1);
- per output pixel, the cell (⌊x⌋ in 0–639, the row g it falls on): the rendered row value
  (0–3) through the grey DAC; black outside 0–639, outside the table, or for g < 0.
- At 4:3 and 16:9 (v = 1) the lead is the whole n, ceiling and floor agree, and this is the
  port's frame. In 9:16 it advances by one row, and by two
  every 23rd step or so.

**Smooth** (ruling ES4):

- s(t) = 0 for t ≤ 2, t − 2 for 2 ≤ t ≤ 3, then (t − 1)/2. It is continuous, black through
  t = 2, equals classic's n at every odd tick from 3 on, and leads it by half a row between.
- Distance-field glyphs from rows 0–20 of each glyph, 1 × 1.2 units per font pixel. The coverage
  of a value v is grey/60 (1/3, 2/3, 1), and the text is drawn at 60/63 grey, the original's
  near-white.
- Control lines and zero-width characters draw nothing, as in the original.
- The duration includes the exit stage; the screen is black from 22,351 on in every shape and
  both styles.

### 4.4 The distance-field glyphs (shared)

For each glyph of a font (CRED: 47, of which every caption uses a subset; ENDSCRL: the 70 inked
glyphs the text uses), `credscrl` supplies the coverage and `srr_text::build` (ALKU spec §4.7.1)
does steps 2–3 with ALKU's AK6 method:

1. **Coverage** (`srr_text::Glyph`, in `srr_text::Font { pixel }` with pixel 1 × 0.6 for CRED and
   1 × 1.2 for ENDSCRL):
   - c = the value's display weight (CRED v/9, ENDSCRL v/3);
   - CRED rows 0–29, ENDSCRL rows 0–20;
   - c is 0 outside the glyph.
2. **Outline** (2026-11-19, ALKU's ruling AK-T1, superseding the Catmull-Rom upsampling cut at 0.5): the pixels of c ≥ 0.4 (CRED v ≥ 4,
   ENDSCRL v ≥ 2) traced to lines and fillets, each line placed by the grey levels along it
   (ALKU spec §4.7.1 step 2). Measured by the crate's tests:

| font | Σ area / Σ c | per glyph | worst cell, box-filtered back |
|---|---|---|---|
| CRED (47 glyphs) | 1.009 | 0.93 – 1.06 | 0.842 |
| ENDSCRL (70 glyphs) | 1.003 | 0.97 – 1.05 | 0.9375 |

   The worst cells are corner pixels a diagonal's line takes where it meets a serif or the
   glyph's last row (ENDSCRL's N, M, X; CRED's K, R, Y, `/`).

3. **The distance field:** the exact signed distance from each 8× sample to that outline, in
   units (sample spacing 1/8 × 0.6/8 for CRED, 1/8 × 1.2/8 for ENDSCRL), inside negative, and
   clamped to ±2 units.
   - It is stored as `R16Float` texel bits at the 8× resolution in one `srr_text::Atlas` per
     font, with a per-character `Cell` table (texel rect, padded size and origin in units).
   - srr-text's pad rule: `⌈2/pixel⌉ + 1` source pixels a side, so ≥ 2 units of field surround
     the ink (CRED 3 × 5, ENDSCRL 3 × 3).
4. **The glyph pass:**
   - instanced quads, one per visible glyph, each its cell's padded quad at the glyph's ink
     origin, drawn into an output-size `R16Float` coverage target
     cleared to 0, with blend `Max`;
   - each fragment writes α = clamp(0.5 − d/s, 0, 1), d one bilinear sample of the field and s
     the units per output pixel from the view (ALKU's AK-S1; AK-T1 dropped AK-S2's 0.3-unit
     disc average with the Catmull-Rom field it smoothed).
   - Instances are static per part, built once in `prepare`. Per draw a uniform carries the
     motion: CRED's rise and screen, ENDSCRL's s, v and H. The CPU picks the instance range: the
     screen's glyphs, or the lines whose rows can be visible, by binary search over line starts.
   - The most at once: ENDSCRL in 9:16, about 36 lines of at most 35 glyphs.

### 4.5 Rendering

Per frame, one encoder:

1. Smooth, when any text can be visible: the glyph pass into the coverage target.
2. One full-screen composite pass, single-sample into the target's `view`, with a mode for CRED
   or ENDSCRL.

Resources:

- a uniform block written per draw: mode, style, the transform, the motion, k_x/k_y or v/H, and
  the output size;
- CRED:
  - an `Rg8Uint` 2D array of the 21 index pictures (160 × 100 × 21; g marks artwork);
  - smooth only, at most two screens' decoded pictures at a time (ruling CR-S1): the screen on
    show and the next, whose art a thread decodes and mips during the current screen and which
    is uploaded as soon as it is ready (about 4.5 ms, once, mid-screen); a draw of any other
    screen (a seek) loads it on the spot. `Cred::prepare` loads screen 0. At k = 8 that is
    2 × 10.9 MB of GPU memory, not 21 × 10.9 MB;
  - an `Rgba8Unorm` 2D array of the 21 backdrops, each layer written when its screen loads;
  - an `R8Uint` 2D array of the 21 classic caption planes (320 × 100 × 21: the even logical lines
    0–198 of each screen's caption memory);
  - a storage buffer of the 21 repaired palettes (6-bit);
  - the glyph atlas and the screen's instance range.
- ENDSCRL:
  - a storage buffer of the 11,507 rendered rows, 2-bit packed, 40 `u32` a row (1.84 MB);
  - the glyph atlas and the instances.
- Size-dependent resources (the coverage target) are created lazily in `render`.

### 4.6 The styles, side by side

| | classic | smooth (default) |
|---|---|---|
| time | whole ticks | continuous |
| CRED motion | the integer ramps, whole-pixel/row offsets | normalised exponential ease-out, closed-form ease-in |
| CRED picture | nearest | the still, filtered (de-ringed Catmull-Rom); without one, sharp pixels; crisp AA border |
| CRED caption | the 15 displayed (even) rows, grey ramp | SDF from all 30 rows |
| ENDSCRL scroll | one row per two ticks | s = (t − 1)/2 |
| ENDSCRL text | the original's 4-level pixels | SDF from the 21 rows, 60/63 grey |
| recomposed shapes | the same anchors and v, quantised | the same anchors and v |

### 4.7 Out of scope

- The release's slower screens (A11/A53), the leftover `printf` and the other image differences
  of `cred.md` §9, the parked `tw_setsplit(400)` (inert).
- The text-mode end box (`printend`) after the blank: it is DOS text, printed by the port to its
  terminal, not a frame.
- ESC's early exit and the loop mode (`--loop` skips ENDSCRL): the remaster is an effect player.
- The read past `text[64000]` when there is no `%` line (unreachable).
- HDR, bloom and other post effects.

## 5. Testing

- **CPU unit tests** (`effects/credscrl`):
  - `image`:
    - the unpacked sizes (426,384; 135,424);
    - CRED's 21 calls and caption strings equal the port's `RELEASE_SCREENS`;
    - ENDSCRL's 80-byte `fonaorder`;
    - a relocated or short image is refused.
  - `strip`:
    - CRED 47 runs, 447 inked columns, last ink at column 557, widths 2–11, the blank
      (1468, 8);
    - ENDSCRL `A` at 1 width 20; `Z ä \x94 Y / &` at 1012/1029/1043/1055/1073/1088, widths
      16/13/11/17/14/13; the blank (1530, 16).
  - CRED:
    - the ramps (102 open steps from 25,600 to 1; 59 close steps to 24,795);
    - the states of §3.1's table;
    - the repaired palette (entries 0–9 = 7a; 16–255 = the picture's 0–239);
    - the caption widths (205, 166, 170 for screen 1; 244 the widest);
    - the classic CPU frame (320 × 200 indices) hashes to the port's `.idx` (byte-identical
      index planes);
    - its DAC, widened, hashes to the port's `.rgb` at the ticks below;
    - smooth: the open curve within 2.78 of every integer step and 0 at u = 101; the close curve
      exact; continuity across τ 103/104 and 303/304.
  - ENDSCRL:
    - the text-mode read keeps 5,599 bytes;
    - 538 lines to the `%` (index 537), 11,507 rows, `%` at T = 22,967;
    - the control counts (135/14/8/6, `[8` = 42);
    - the last ink row 10,774; the widest line 592 at 23–612; the zero-width characters;
    - `n(T)`;
    - `v(400) = 1` and v(888.9) = 1.04376;
    - row 0 enters at tick 3 and row 10,774 leaves at 22,351 for every H, smooth (d > H) and
      classic (`⌈1 + v·11174⌉ − 10774 ≥ H + 1`, still < H + 1 at step 11,174);
    - the classic CPU frame (640 × 400) hashes to the port's `.idx` and `.rgb`.
  - `glyphs`: `srr_text::mask_stats` gives the area ratios and the worst cell of §4.4 (to
    ±0.002); every atlas texel within ±2; a glyph's field is negative at an ink cell of value 9 (CRED) or 3 (ENDSCRL).
  - The port hashes (SHA-256, measured 2026-11-02):

| part | tick | `.idx` | `.rgb` |
|---|---|---|---|
| CRED | 0 (and 1–3, 361–365, 7259, 7622) | `4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74` | – |
| CRED | 4 | `261c18fa87851d4651df2fba0aa8323d6beaf34f0f60e899ecf6f69df4fdf2fe` | – |
| CRED | 50 | `2252f9fbf75bb3dc1ac33a0596b77cabe604267eb983b72c1450f4244065a9c8` | `445427aeb14130c97de35b76525eb3bbd6a13e0775b3cdebc6342b93184bf74b` |
| CRED | 200 (and 102–104, 303–305) | `8f5d0cf4f113820ef703506b8a234e9d4c9e982fa77e4705b2a11c9fb094b6bf` | `f1ea2ca5bb03fbd170978ea61f81357f5150f4e94e66e68a447d69a8b8d19598` |
| CRED | 330 | `1ba5982f1d9b596972ccccb1ba50ee1b2b67aaeadb25e608847b5871124c85c5` | `0502be5142cb2829a474bf83cd15512632c6d3f5b5ef86e7852ddc3aa4b1c9d0` |
| CRED | 466 | `c37528da89ff29d1bd4425ea2a0f862ab1fc5fd738c703b4e738468faa1ad656` | `1f4945b0662743055d98d98b022c8d83ea7131b53275da26e11965b95b25f2df` |
| CRED | 1109 | `98feb760bfac0e8fa9b161f4e1c3800976d1b50a98c33546eae122fb5091b2f1` | `97715286cc7e2a70afdf1b7ffd667c44b306e0a937c76773d4145055f17d2ead` |
| CRED | 1239 | `a5751a1ab97638ea8e7dbe5b32049ef302aa9efae7fa38c78193134f1dc257e2` | `7fc89a389decec8ce9a3651c84bbfdac81a6f25786dbc8400222b2dbc642a10f` |
| CRED | 3417 | `d3d91e984147b67865141d13c03c4d4bef45adafd46a02bae7612863b71c73b6` | `250d836afdac9c5aa6160c141e18d4308558a9caf38f2838a8d34996eddb98db` |
| CRED | 7410 | `709688029b22dc9edf4c81a1b6af33bc950219d112b24b934e39c499dc11c484` | `cd5f27a573c90adea0e1a98969b89b57b35b2a170ec014ffbf33d1aa07271797` |
| CRED | 7600 | `e9156b88e64c9e32450f041ad2bdcc890cfdb22610ad6931b1ad25d9fbbb2d1d` | `fae23eea5515986a1dd1a11ec4ee4c8ff3750c827629468db100b711e7d1e7aa` |
| ENDSCRL | 2 (and 22351–23051) | `24a046dc04fefdb652e4077b41162490b344a4dd45f918505477f84c592f3070` | – |
| ENDSCRL | 3 (= 4) | `b6316a0a8ea6b7edb08400a543838138baf1fb0c9054fa95c30fe9e85a4c62d7` | `428b5738a698d20fba601ef4aaaa09dcc433dbbd6422a2981b2f512ed02c8368` |
| ENDSCRL | 183 (= 184) | `7a435f91d8e791e12eeb8021f721bc5f1aa5ae2a4af71407b6440710c1f5208c` | – |
| ENDSCRL | 1000 | `3a9efdb59551fdc7fcda7ba1ce129b98e623a530b15f4a75a8f273f99df5f7f5` | `640c7ea1652f8c007e707f817bf2f9dbc453b1a3dbb87e5ac4ee5327cb507583` |
| ENDSCRL | 5000 | `0d40fd98b73480287ad2d14d296ff0aaafdb3b31eda9eb6636b0bfc5b2bb37fc` | `4fda6f21b6dee444f71500d29c5f281c114bfc55f4127f14cc49b07a002ff055` |
| ENDSCRL | 22350 | `3f22b1fba859f8f15fe3494ddc2e796d268cf1ceb376562dc252f6de0f4b2ef5` | `41e181eb78f533adedb5d3e1a954efc3bb1ca83fc9b3f468769d3a8860da5106` |

  The `.rgb` widening is the port's dump rule `(v·259 + 33) >> 6`. CRED's DAC at τ 0 is the
  previous screen's; it only colours index 0, black in every screen.

- **Music** (`srr-music`):
  - the two anchor tables;
  - `fade_from`: the global volume is 64 after the poll of tick 22,967, 63 after 22,968's, 1 after
    23,030's and 0 after 23,031's, and stays 0;
  - every sample of the polls of ticks 23,032–23,051 is 0 (conservative: 23,031's is 0 too);
  - every other `Start` constant has `fade_from: None`.
- **Golden images** at 320×180 and 180×320, both styles:
  - CRED 50, 200, 330, 3417;
  - ENDSCRL 183, 1000, 5000, 21900 ("Thank you for experiencing" on screen);
  - 32 PNGs.
- **Golden-free checks:**
  - classic at 4:3:
    - CRED at 1600×1200 (5 × 6 output pixels per cell): every cell centre equals the CPU classic
      colour within 1/255 at 50, 330 and 3417;
    - ENDSCRL at 1920×1440 (3 × 3.6 per cell): the same at 1000 and 5000;
  - black everywhere, both styles, every shape: CRED τ 0–3 of screens 1 and 21, and 7622;
    ENDSCRL 0–2, 22,351, 22,967, 23,051;
  - classic ENDSCRL at 2160×3840 and 1080×1920: ink at 22,350, black at 22,351–22,353;
  - 9:16: ENDSCRL at 5000 has ink above output row H − 400, where a 400-row window's top would
    be (194 inked global rows, 1,720–2,207, lie there); CRED at 200 has its ink inside the middle 60% of the height and none in the top or
    bottom 15%;
  - every blessed PNG is looked at and compared by eye with the port's frame at the same tick.
- **Effect tests:** pure function of time (seek order does not matter), the last frame holds, and
  the effects draw the pass goldens.
- **Export:** the registry entries export like any other. By hand: the ENDSCRL WAV's 84-tick
  exit stage fades the music from tick 22,968 and is audible through 23,030 (63 ticks, 0.899 s),
  then silent from 23,031 to the end at 23,052 (21 ticks, 0.300 s), and its
  fade can be compared with the port's `--block 4` audio dump.
- **Byte identity:** adding `fade_from` must not change any other part: PLZPART's `render_wav`
  output (a fixed length) hashes the same before and after the change.
- **By hand:** live smoothness at 120 Hz and above, on a native desktop.

## 6. Repository changes

- `assets/MAIN/DATA/{CRED.EXE,ENDSCRL.EXE,ENDSCROL.TXT}` and their `PROVENANCE.md` rows.
- `effects/credscrl` (srr-core, srr-gpu, srr-text, sr-assets, wgpu, bytemuck, anyhow; dev: sha2).
- `srr-music`: `Start::fade_from`, the fade in `Music::poll`, `CRED_START`, `ENDSCRL_START`.
- `bins/remastered`: two registry entries; `assets::module("MUSIC0")` if absent.
- README: the two parts in the effect list and `--part` names.

## 7. Rulings to confirm

- **CS1 — music is the blocks 1–4 chain:** MUSIC0 from order 18, continued from U2E and ENDLOGO,
  `skip` 4517 (CRED) and 12,140 (ENDSCRL). Not the port's `--part` seeks (MUSIC0@26, @43), and
  not block 5's restart at 25, which is not sample-identical. Cost if wrong: different music under
  the credits and the scroller. Startup cost: ENDSCRL's 12,140 skipped polls (≈ 173 s of audio)
  run before the first sample, live and on export.
- **CS2 — the port's timing:** 363-tick screens (the release's are 3–4 frames longer, A11). Cost if
  wrong: CRED ends about 80 ticks earlier than the release's, and ENDSCRL's music is the port's
  chain's, not the release's.
- **CS3 (ruling) — the glyph distance fields come from the shared
  `crates/srr-text`**, created by ALKU (implemented first) with its AK6 method; `credscrl`
  supplies the coverage and pixel size and consumes the atlas unchanged. Cost if wrong: ALKU's
  and these fonts' needs are coupled through one API.
- **CR1 — CRED framing:** `fit_inside(256, 240)`; picture and caption motions output-anchored
  (k_x = 1.1667 in 16:9; k_y = max(1, (H/2 − 9.6)/110.4), 1.974 in 9:16); black outside the content (the BL3 rule). Cost if
  wrong: 9:16 shows black above and below the composition.
- **CR2 — smooth captions use all 30 authored glyph rows** (the original displays the even 15).
  Cost if wrong: smooth captions look fuller and rounder than classic's.
- **CR3 — smooth pictures:** de-ringed Catmull-Rom, clamp-to-edge inside, AA rectangle border.
  Cost: look only. *Since 2026-11-13 the index pictures are sharp pixels (sharp-pixels spec
  §4.5); the Catmull-Rom stays for the stills (CR-S1).*
- **CR4 — smooth motion:** the normalised exponential ease-out and the closed-form ease-in, at real
  offsets. Cost: none visible. The ≤ 0.04 px bound is y's (dx); the smooth rise y/256 differs
  from classic's integer split row by up to 0.5 row.
- **ES1 — ENDSCRL includes the demo's exit stage:** the 64-tick music fade (new
  `Start::fade_from`, the shell's `fademusic`) and 20 blank ticks; duration 23,052. The text-mode
  end box is not shown. Cost if wrong: an extra 1.2 s of black, a fade the port's `--part` run
  does not have, and a new field on every `Start`.
- **ES2 — ENDSCRL framing:** `fit_inside(600, 480)`; widescreen keeps the original 400 rows, the
  column centred on black, no invented backdrop. Cost if wrong: wide black sides.
  - Confirmed at implementation: the black is the scroller's own text field, not bars. The
    original 4:3 frame's own row bands (paragraph gaps, up to 71%) and side margins (15.6% mean)
    match the remaster's; 16:9 adds about 15% black at each side; 9:16 has fewer bands than the
    original. Nothing is added. Cost if wrong: 16:9 shows about 15% side black (the reviewer's look
    check).
- **CR-M1 — smooth CRED gets the ambient backdrop** (§4.2; JPLOGO's JL-M2: σ 14 blur, cover,
  70% saturation, gain 0.2 up to 0.5 for the night screens 0 and 12, faded with the picture's
  on-screen share). Black bands go from 6.4% (16:9) and 24–27% (9:16) to 0% at all 21 screens.
  Classic keeps black. Cost if wrong: smooth no longer shows the original's black surround.
- **CR-M1a — a picture's edge-connected black is the screen's own black** (BL3), so smooth shows
  the backdrop there; black inside the artwork stays. Cost if wrong: smooth no longer shows the
  pictures' black letterboxes, and screen 20's text floats over the backdrop.
- **CR-S1 — the credit pictures are stills of the remaster** (2026-11-20, the reviewer's
  request: "Images used here should be hi-res images pulled from the remastered version."): 21 bundled `cred-NN` stills at k = 8, rendered from the remaster's own smooth parts
  by `tools/cred-stills` (`assets/art/README.md`, "The credit stills"), the backdrop built from
  the art, two screens resident. The original pictures that were edited or staged (00, 01, 10)
  take the closest real moment of the remaster, 12 and 18 the full 4:3 frame. Cost if wrong: about 7.4 MB of
  executable, and the stills go stale when a part's smooth look changes (re-run the tool).
- **CR-M2 — classic rounds the recomposed offsets away from the hold** (§4.2), not the floor of
  the draft, so 9:16's τ 3 stays black. Identical only at 4:3; at 16:9 the rise is whole but
  the slide `dx·k_x` can land one original pixel further out than a floor. Cost: none visible;
  9:16 classic's caption sits up to one row lower, and 16:9's picture up to one pixel further
  out while it slides.
- **ES3 — portrait shows more lines:** bottom-anchored, scroll rate `v = (H + 10773)/11173`
  (1.0438 in 9:16), so the first line enters on tick 3 and the last ink leaves on tick 22,351 in
  every shape. Classic quantises the offset, rounding toward leaving (`⌈1 + v·(n − 1)⌉`), so its
  last ink leaves on 22,351 too. Cost if wrong: the 9:16 scroll is 4.4% faster than
  the original.
- **ES4 — smooth scroll and text:** s = 0 to t = 2, t − 2 to t = 3, then (t − 1)/2; SDF glyphs from the 21 rows; 60/63 grey. Cost:
  look only.
- **ES5 — quotes stay invisible** (`"` is not in `fonaorder`; width 0), in both styles. Cost if
  wrong: smooth could have drawn them, but there is no glyph to draw.
- **sha2** stays a dev-dependency (TC3).
