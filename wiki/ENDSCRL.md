# ENDSCRL: the end scroller, crisp and continuous

ENDSCRL is the demo's last part: grey-on-black text on a 640 x 400 screen rising one scanline
every two ticks, with the copyright, the thanks to the Assembly '93 sponsors, how to reach
Future Crew, and the long list of greetings, ending on "Thank you for experiencing Second
Reality". It starts at 10:56 in the remaster's run, after [CRED](CRED), and lasts 328.9
seconds, 23,052 ticks, including the demo's closing music fade. The original draws one new
scanline a step and moves the display start; the port's
[ENDSCRL page](https://github.com/waffleking32/SecondRealityRust/wiki/ENDSCRL) explains how.

What the remaster changes:

- The text is drawn as outlines from the font's glyphs, crisp and anti-aliased at any size,
  instead of the font's 4-level pixels.
- The scroll is continuous instead of one row every second tick.
- A portrait frame shows 2.2 times as many lines, and scrolls a little faster so the text still
  ends on time.
- The demo's ending, the music fading over 64 ticks and 20 ticks of black, is part of the
  effect.

What it keeps: the text, its layout and pace, the black around it, and the original's
invisible quotation marks.

![ENDSCRL at 16:9 at tick 1000, classic on the left and smooth on the right: the Assembly '93 paragraph and the sponsors list, centred white text on black, the same at this size](images/endscrl-frame-pair.jpg)

Tick 1000, classic and smooth, scaled down: at this size the two are nearly the same picture.

## The text as outlines

The scroller's font has 4 levels (black and three greys) and is 21 rows tall, so at 3840x2160 a
font pixel is 4.5 output pixels wide and 5.4 tall, and its edges show as steps of grey. Smooth
draws the text the way [ALKU](ALKU) and [CRED](CRED) do, from signed distance fields made by
the shared crate `crates/srr-text`: the font pixels of at least 0.4 coverage (grey 2 and 3) are
traced to straight lines and fillets placed by the grey levels along them, the exact distance to
that outline is stored at 8 times the font's resolution, and each output pixel takes

```
α = clamp(0.5 − d / s, 0, 1)        // d: the field's distance, s: units per output pixel
```

Over the 70 glyphs the text uses, the traced area is 1.003 times the font's summed coverage, so
the letters keep their weight. The text is drawn at 60/63 grey, the original's brightest grey.
Lines are laid out exactly as the original lays them out: centred, each character advancing its
scanned width plus 2. The double quote is not in the font's character order, so it has width 0
and draws nothing in the original; both styles keep it that way, since there is no glyph to
draw.

![The start of Advanced Gravis at 4K, real pixels: on the left serif letters in grey-edged blocks; on the right the same letters as smooth outlines with clean serifs](images/endscrl-text-pair.png)

Tick 1000 at 3840x2160, a crop at real pixels.

## The scroll

The original scrolls one row on every odd tick from tick 3: after tick `T` it has scrolled
`⌊(T − 1)/2⌋` rows. Smooth uses the line through those steps (`smooth_steps` in
`endscrl.rs`):

```
s(t) = 0            t ≤ 2
       t − 2        2 ≤ t ≤ 3
       (t − 1)/2    t ≥ 3
```

It equals the original's count at every odd tick from 3 on and leads it by half a row between,
so at 120 frames a second the text glides instead of stepping every 28.5 ms. At 4K one row is
5.4 output pixels, and the glyph pass places the text at that real offset.

## Wide and tall screens

Both styles fit 600 x 480 units of the 640 x 480 screen (`ENDSCRL_FIT`), centred on the text
column, whose ink spans columns 23 to 612. The bottom edge of the output is the original's
bottom row, so text always enters there.

- **16:9** and wider frames are fitted by height and show the original's 400 rows, with black
  at the sides. That black is a decision: the original's whole screen is the scroller's black
  text field, its 4:3 frame already has side margins of 15.6% on average and empty bands of up
  to 71% between paragraphs, and 16:9 adds about 15% at each side. A backdrop would be
  invented artwork under the part where Future Crew thank their audience, so nothing is added.
- **9:16** is fitted by width (the widest line, 592 pixels, fits) and is 888.9 rows tall, so it
  shows 2.2 times the original's lines. Scrolled at the original's rate, the last lines would
  still be on screen when the text ends: "Second Reality" would be 180 rows from the top at the
  end marker. So the column moves `v` rows per step,

  ```
  v = (H + 10773) / 11173        // H: the output's height in rows; 1 at 400, 1.04376 in 9:16
  ```

  chosen so that the first row enters at the bottom on tick 3 and the last inked row, 10,774,
  leaves the top on tick 22,351, as in the original. The text is 4.4% faster in 9:16; nothing
  in the music depends on the scroll.

<img src="images/endscrl-9x16-pair.jpg" width="300" alt="ENDSCRL at 9:16 at tick 1000, classic and smooth: the opening lines from Second Reality and the copyright down to the sponsors, in the lower two thirds of a tall black frame">

Tick 1000 at 9:16, classic and smooth: the whole opening is on screen at once.

## The ending

When the scroller reaches its end marker at tick 22,967, the original returns and the shell
ends the demo: it lowers the music's global volume by one step a tick for 64 ticks, then shows
20 ticks of a blank screen. The remaster includes that ending in the
effect: from tick 22,968 the music player lowers the volume one step a poll (`fade_from` on the
music's start), the last audible tick is 23,030, and the effect ends at 23,052 on black. The
text-mode box the original prints after the blank is not shown.

## Classic

Classic shows the original's rows tick by tick: the 4-level pixels through the grey palette
(20, 40 and 60 of 63), one row every second tick. In 9:16 the faster column is quantised to
whole rows, rounded toward leaving, so the last inked row leaves on tick 22,351 in every shape.
At 4:3 its index frames and colours hash to the port's at ticks 3, 1000, 5000 and 22,350, and
it is black at tick 2 and from 22,351 on; on the GPU every cell's centre at 1920x1440 matches the
CPU model within 1/255 at ticks 1000 and 5000.

## In the code

- [`effects/credscrl`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/effects/credscrl),
  shared with CRED: the text, the layout and the scroll (`endscrl.rs`: `steps`,
  `smooth_steps`, `rate`, `classic_lead`), the glyphs (`glyphs.rs`, with
  [`crates/srr-text`](https://github.com/waffleking32/SecondRealityRemastered/tree/main/crates/srr-text)),
  the passes (`pass.rs`) and the shader
  ([`credscrl.wgsl`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/effects/credscrl/src/credscrl.wgsl):
  `fs_endscrl`).
- The design:
  [`2026-11-02-remastered-credscrl-design.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/specs/2026-11-02-remastered-credscrl-design.md)
  §3.2, §3.3, §4.3 and §4.4 (rulings ES1 to ES5 in §7), with the notes in
  [`rulings/2026-11-02-credscrl.md`](https://github.com/waffleking32/SecondRealityRemastered/blob/main/docs/superpowers/rulings/2026-11-02-credscrl.md).
