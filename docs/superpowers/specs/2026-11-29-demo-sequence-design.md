# The demo as one sequence (design, 2026-11-29)

The reviewer's request (2026-11-28): play the whole demo by default, the menu picks a starting
position, the menu in the demo's order, and 16:9 and 9:16 videos of the whole demo. This spec
covers the headless half: the running order and timing, the registry order, a pure sequencer the
player and the exporter share, and the whole-demo export. Decisions are in
`docs/superpowers/rulings/2026-11-29-demo-sequence.md` (rulings DS-n).

## 1. The original's running order

`MAIN/U2.ASM:788-918` runs the parts in a fixed order, each `partexecute` guarded by a
`whattorun` bit; a full run (`SECOND`, `SECOND 1`) has every bit but the hidden part's (0x80).
The port transcribes it as `shell/plan.rs` `PART_ORDER`. Music (`part-sequence.md` §3, "What a
full run hears"):

| Stretch | Music | Starts | Parts | Ends |
|---|---|---|---|---|
| 1 | MUSIC0 from order 0 | `_zplaysong(0)` before ALKU (`:766-786`) | ALKU, U2A, PAM, BEGLOGO | `restartmus` MUSIC1 order 0 after BEGLOGO (`:813-818`) |
| 2 | MUSIC1 from order 0 | that restart, just before GLENZ | GLENZ, TUNNELI, TECHNO, PANICEND, (cue wait), MNTSCRL, LNS&ZOOM, PLZPART, MINVBALL, RAYSCRL, 3DSINFLD, JPLOGO | `restartmus` MUSIC0 order 18 before U2E (`:880-885`) |
| 3 | MUSIC0 from order 18 | that restart | U2E, ENDLOGO, CRED, ENDSCRL | the exit stage: 64 ticks of volume fade, 20 of blank (`:935-973`) |

Inside a stretch nothing restarts the song: the `[entry]` restarts (MUSIC1 at 42, MUSIC0 at 25)
fire only when a run *begins* at block 3 or 5 (their guards test that the earlier block did not
run). The hidden part (DDSTARS, MUSIC0 from order 70, `:889-896`) runs only under `SECOND U`.
Between two stretches the original stops the old song and loads the new one (`restartmus`,
`:347-396`): a few frames of silence under the previous part's last screen; the port models the
new clock as starting 4 frames after the boundary (D34).

Between two parts the original shows whatever the last part left: the parts are separate EXEs
and nothing clears the screen between them (port `shell/sequence.rs`). A part that waits for the
music before drawing (PLZPART, TECHNO, ...) therefore shows the previous part's last frame until
it draws, and the shell's post-PANICEND cue wait (`:829-853`) holds PANICEND's last screen until
`musplus` passes a boundary.

## 2. The remaster's timeline

Every part's place in its song is its `srr_music::*_START` (song, order, skip, pre_roll,
tick_offset): at effect tick `t` the song has been polled `skip + tick_offset + t` times since its
`play_song(order)` (the skip polls silent and uncounted). A stretch's song is its first part's:
`ALKU_START`, `GLENZ_START`, `U2E_START`. Measured with the release build against the songs
themselves (`bins/remastered/src/sequence.rs` tests, `the_order_started_parts_land_on_their_song_positions`):

- A part with its stretch head's song and order (U2A, PAM, BEGLOGO; TUNNELI, PANICEND; ENDLOGO,
  CRED, ENDSCRL) lands at stretch tick `(skip + tick_offset) - (head.skip + head.tick_offset)`.
  Its own `--part` music is the stretch's song continued, sample for sample, within the two
  frames the ticks' sample rounding allows (tests `the_skipped_music_is_glenz_continued`,
  `block_ones_skips_chain`, `block_fours_skips_chain`, the export test of §5, and for stretch 3,
  whose head is pre-rolled, only since the lead-in of §8.1:
  `stretch_three_hears_its_parts_on_their_ticks_and_fades_out`).
- A part started at its own order (TECHNO, MNTSCRL, LNS&ZOOM, PLZPART, MINVBALL, RAYSCRL,
  3DSINFLD, JPLOGO, all in stretch 2) lands at the stretch tick where the stretch's song publishes
  the same `(order, row)` sequence as the part's own song: the best of all shifts, matching
  94.5-99.1% of the part's first 3,000 ticks (TECHNO the least, 3DSINFLD the most; the test asks 90% of 600 and that one tick either side is worse) (the misses are row changes one poll apart: `play_song`
  resets the tick-in-row phase). Its own export's audio is a fresh `play_song(order)` and is not
  the stretch's samples (ruling DS3).

| # | Part | Stretch | Stretch tick of tick 0 | `*_START` | Own length (ticks) | Next starts at | Between | How the original ends it |
|---|---|---|---|---|---|---|---|---|
| 1 | ALKU | 1 | 0 | MUSIC0@0 skip 4 | 5,552 | 5,552 | cut on the tick | its own frame count (pan end 5,549, held) |
| 2 | U2A | 1 | 5,552 | skip 5,556 | 1,552 | 7,104 | cut on the tick | its own animation (1,552 ticks) |
| 3 | PAM | 1 | 7,104 | skip 7,108 | 377 | 7,481 | cut on the tick | its own animation (white from 361) |
| 4 | BEGLOGO | 1 | 7,481 | skip 7,485 | 172 | stretch ends 7,653 | MUSIC1 starts | its own fade and hold |
| 5 | GLENZ | 2 | 0 | MUSIC1@0 | 3,313 | 3,313 | cut on the tick | music cue (`-16 < musplus < 0`, tick 3,312) |
| 6 | TUNNELI | 2 | 3,313 | skip 3,313 | 1,061 | 4,394 | 20 ticks held | its own frame count (`veke` 1,060) |
| 7 | TECHNO | 2 | 4,394 | MUSIC1@18 pre 255 | 3,968 | 8,362 | cut on the tick | music waits (`KOE.C`), last at 3,967 |
| 8 | PANICEND | 2 | 8,362 | skip 8,362 | 452 | 8,807 | cut 7 ticks early | 121 frames, then the shell's cue wait (in its 452) |
| 9 | MNTSCRL | 2 | 8,807 | MUSIC1@42 pre 11 | 2,044 | 10,838 | cut 13 ticks early | music cue (`READ2.PAS:200`, -11) |
| 10 | LNS&ZOOM | 2 | 10,838 | MUSIC1@45 pre 490 | 3,196 | 14,107 | 73 ticks held | music break (`MAIN.C:213`) |
| 11 | PLZPART | 2 | 14,107 | MUSIC1@62 pre 8 | 4,643 | 18,753 | 3 ticks held | music (`musplus` -4) |
| 12 | MINVBALL | 2 | 18,753 | MUSIC1@75 pre 256 | 2,580 | 21,352 | 19 ticks held | its frame cap (the cue never fires first) |
| 13 | RAYSCRL | 2 | 21,352 | MUSIC1@86 pre 268 | 2,053 | 23,422 | 17 ticks held | music cue (-11 for 7 ticks) |
| 14 | 3DSINFLD | 2 | 23,422 | MUSIC1@91 pre 527 | 2,015 | 25,448 | 11 ticks held | music break (-7 at 2,013) |
| 15 | JPLOGO | 2 | 25,448 | MUSIC1@96 pre 483 | 785 | stretch ends 26,233 | MUSIC0@18 starts | its own phases |
| 16 | U2E | 3 | 0 | MUSIC0@18 pre 10 | 3,899 | 3,899 | cut on the tick | its own animation, white fade at 3,882 |
| 17 | ENDLOGO | 3 | 3,899 | skip 3,909 | 608 | 4,507 | cut on the tick | music cue (-15 at 540), then its fade |
| 18 | CRED | 3 | 4,507 | skip 4,517 | 7,623 | 12,130 | cut on the tick | its own 21 screens |
| 19 | ENDSCRL | 3 | 12,130 | skip 12,140 | 23,052 | demo ends 35,182 | menu | its text's end (`%`), then the exit stage's 64-tick fade and 20 blank, in its 23,052 |
| — | DDSTARS | alone | — | MUSIC0@70 | 5,170 | — | — | not in the run (`SECOND U` only) |

Every part also ends early on a key in the original; the remaster's parts are pure functions of
time and do not.

**Where the parts' own lengths disagree with the song, the song wins** (ruling DS2). The next
part starts at its song position; a part longer than its gap is cut there (PANICEND by 7 ticks,
MNTSCRL by 13: the original's own seams agree, PANICEND→MNTSCRL 444 ticks first frame to first
frame against the remaster's 445, and the port's LNS&ZOOM is the one 12-14 ticks late, per
`LNSZOOM_START`); a part shorter than its gap is held on its last frame, as the original leaves its
last screen up (TUNNELI's 20 ticks are the "block 2 is this music shifted by 20 ticks" of
`TECHNO_START`; LNS&ZOOM's 73 are PLZPART's wait before its first draw, the port's 75 between
PLZPART's start and first frame in `FULLRUN_SEAMS`).

Between stretches there is no gap: the new stretch's first part starts on the tick after the last
part of the old one, with its song (ruling DS4).

Lengths: stretch 1 is 7,653 ticks, stretch 2 26,233, stretch 3 35,182; the demo is 69,068 ticks,
985.5 s (16:25.5).

## 3. Registry order

`registry::EFFECTS` lists the run in the table's order, then DDSTARS, marked `in_run: false`. The
menu shows the list in this order. `registry::find` keeps every name working for `--part` and the
tools.

## 4. The sequencer (`bins/remastered/src/sequence.rs`)

Pure (no GPU, no audio): built from the run table above (`RUN`: name, stretch, stretch tick, own
length; a test pins each length to the effect's `duration()`).

- `Sequence::from_start(name)`: the run from that part to the demo's end; DDSTARS alone for
  `ddstars`; an unknown name is an error listing the names.
- Global ticks count from the start part's tick 0. A segment is one part on screen: global ticks
  `[begin, end)`, its tick 0 at `origin` (= `begin`), its local time held at its last tick past its
  own length.
- Music runs: the start part's own `Start` from global tick 0 (so starting mid-stretch starts the
  song at that part's position and runs on), then each later stretch's head `Start` from its
  first global tick.
- `at(seconds)` returns the segment index, the part, the local `Time` and the music (run index,
  its `Start`, the music's effect tick), or `None` past the end. Local time keeps
  `whole_tick(local) == whole_tick(global) - origin` exactly, so classic sees the same tick.

## 5. Whole-demo export

`--export FILE` / `--frames DIR` without `--part` renders `Sequence::from_start(--start or
alku)`; `--limit` caps it; `--at` needs `--part`. Frames: frame `i` at `i / fps`, each part made
and prepared when the sequence first reaches it and dropped when it leaves (one effect alive at a
time). Audio: one WAV, the music runs back to back, each from its own sample 0 for the run's span
(`round(tick_seconds(begin) * 48000)` to the next run's), streamed to disk per poll
(`srr_music::wav::render_runs`), so memory does not grow with the length. A `--part` export is
the same code path as before and byte-identical (test).

The video's last frame ends up to one frame after the demo's last tick (29,565 frames at 30 fps
are 985.500 s against the demo's 985.475 s), so the last song plays on to the end of that frame,
as a part's own export's song does (ruling DS6; `export::run_frames`, test
`the_runs_audio_fills_the_export`).

Measured (release, RTX 3090 through Dozen, 2026-11-29). The whole demo at 640x360, 30 fps,
`hevc_nvenc`: 29,565 frames, 19 parts switched in order, 47 s; video and audio streams both
985.500 s. Peak memory of the player process (VmHWM; ffmpeg, its child, measured apart), 3840x2160
at 30 fps: `--start pam --limit 10` (PAM, BEGLOGO, GLENZ) 434 MiB; `--start tunneli --limit 18`
(TUNNELI, TECHNO) 428 MiB; `--part techno --limit 30` 404 MiB, `--part tunneli` 426 MiB; the whole
demo at 640x360 439 MiB. The player's memory does not grow with the parts it has passed. ffmpeg's
does grow with the content at 4K, up to its encoder's buffers: `hevc_nvenc` 0.7-4.3 GB
(`--part techno --limit 30` 4.3 GB, `--part alku --limit 20` 3.5 GB, `--limit 60` 4.4 GB, the same
before this change), `libx264` 8.4 GB for techno; it levels off rather than growing with the length.

`--part` exports are unchanged: the PNG frames and `audio.wav` of `--part P --style S --frames D
--size 320x180 --fps 30 --limit 2` are byte-identical between the player before this round
and after, for alku, glenz, plzpart, u2e and ddstars in both styles
(10 runs, 61 files each), and the test `a_part_exports_audio_is_unchanged` pins two parts' WAVs.

## 6. The live player

### 6.1 What it starts with, and the keys

- Fullscreen (borderless, on the current monitor) unless `--windowed`; `--fullscreen` is still
  accepted and does nothing (superseded: `--fullscreen` was removed before the first public
  release; fullscreen is the default and `--windowed` turns it off). `--aspect` is the window's shape, or the letterbox in fullscreen.
- No `--part`, no `--start`: the demo from ALKU. `--start NAME`: the demo from that part
  (`ddstars` alone). `--part NAME`: that part alone, exactly as before (its own music, its clock
  clamped to its length, its last frame held at the end).
- The flow is a pure type (`bins/remastered/src/flow.rs`, `Flow`): `Playing { from, on, alone }`,
  `Menu(MenuState)`, `Quit`. ESC while playing: the music stops and the menu shows with the part
  on screen (`on`) selected. ESC in the menu: quit (so ESC twice quits). Enter in the menu: the
  demo from that item on (`Sequence::from_start`; DDSTARS, the last item, alone). The end of a
  demo run: the menu, with the item the run started from selected, so Enter plays it again. The
  end of a `--part` part: its last frame holds, as before. Arrows move in the menu as before;
  closing the window quits.

### 6.2 One audio stream for the run

The run's music is one `Live` stream over a playlist (`srr_music::Live::start_runs`): the runs of
`Sequence::music` back to back, run `k` for exactly the stereo frames the export gives it
(`Sequence::music_frames`, moved from `export::run_frames`; since §8.1 `Sequence::audio` via
`export::music_runs`), the last one playing on. The audio
thread switches songs at that sample, inside its ring, so the stream never stops and the song
is never restarted inside a stretch: no click, no skip. Its samples are `render_runs`'s, sample
for sample (test), so live and export hear the same demo. Every run's `Music` is made before the
stream starts (the stretch heads `GLENZ_START` and `U2E_START` are cheap; a mid-stretch start
pays its skip, as its `--part` does today). The clock is the audio heard (`Live::time`), clamped
to the run's length; `Sequence::at(t)` gives the part, its local time and the music; past the
end the run is over.

Between stretches the table's rule holds (DS4): the next stretch's song starts on the sample
after the last one's, no silence.

### 6.3 Preloading

Measured (release, RTX 3090 through Dozen, 3840x2160, with a timing test since removed;
the git history has it as `bins/remastered/tests/prepare_times.rs`): `make` is free;
`prepare` is CPU work, 9 ms (TUNNELI) to 1,386 ms (smooth ENDLOGO; MNTSCRL 880, PAM 490, the rest
under 310); the first `render` costs extra CPU once, up to 47 ms (smooth ENDLOGO; DDSTARS 22,
MNTSCRL 14, MINVBALL 14, GLENZ 9), later ones 0.2-2.3 ms. A normal 120 Hz frame is 8.3 ms.

So the next part is made, prepared and rendered once on a worker thread (`preload.rs`) while the
current one plays:

- The effects are `Send` (`EffectEntry::make` returns `Box<dyn Effect<Gpu> + Send>`; visu's
  shared objects are `Arc`, not `Rc`), the device is shared (`Arc<Gpu>`; wgpu's device and queue
  are thread-safe).
- When part `k` comes on screen the worker is asked for part `k + 1`: make, `prepare` at the
  picture's size, and one warm-up `render` at its tick 0 (the local time it first shows) so its
  first-frame CPU work is done too; then it submits what `prepare` left queued and waits for the
  GPU, so the part arrives with none of its own work still running. A test checks that a part made
  this way renders byte for byte as a fresh one (every part, both styles, at tick 0 and later).
- Targets are not made per part: a new 4K MSAA `Target` on the worker stalled the render
  thread's next frame by 11-17 ms (Dozen; a probe making only targets showed it), so a run has
  two, made before its clock starts, and passes them back and forth: the request carries the
  target of the part that just left (`Request::spare`). The test above renders every part into
  the previous part's used target, so no part depends on a cleared one.
- At the boundary the main thread swaps in the ready effect and target (no allocation, no
  prepare) and sends the finished effect to the worker to drop.
- If the next part is not ready at its time (a slow machine), the current part stays on its held
  last frame and the music plays on; the new part comes in at its correct local time as soon as
  it is ready. The main thread never waits for the worker.
- A size change after the preload: the effect gets the new framing at render, as a resize does
  today.

The run's first part is prepared on the main thread before the clock starts, as `--part` does.
At most two effects are alive (the current one and the next).

Measured (release, 3840x2160, smooth, RTX 3090 through Dozen, with a timing test since
removed, `print_frame_times_across_the_boundaries` in the git history of
`bins/remastered/tests/preload.rs`: the part on screen renders a frame every 1/120 s,
each waited for on the GPU, while the worker makes the next ready, then the swap):

- The three frames from the swap on: 0.3-3.2 ms for 16 of the 18 boundaries, as the parts' own
  frames before (median 0.6-3.9 ms). MNTSCRL's first frames are 12.6-15.3 ms and ENDLOGO's
  26.9-32.7 ms, their own steady cost at 4K on this adapter (ENDLOGO's ray-marched nuts), not the
  boundary's: without the warm-up ENDLOGO's first frame was 118 ms.
- While the worker prepares (9 ms to 1.5 s): the render thread's longest frame is within
  0.7-6.3 ms for 13 boundaries; 11.7-16.6 ms while GLENZ, PANICEND or MINVBALL are prepared,
  26 ms during MNTSCRL's warm-up (its first frame's 24 ms of GPU work shares the queue) and 70 ms
  during ENDLOGO's (prepare's 4K allocations block a render call for 39 ms). The longest frame of
  half a second with nothing being prepared is 0.8-82 ms on this adapter (Dozen under WSL has its
  own stalls). Classic: 0.4-4.7 ms for the three frames from the swap at all 18 boundaries, and
  1.0-7.6 ms while preparing except PANICEND's 19.0 ms.
- Before the preload: making the next part on the render thread at the boundary freezes the
  picture for the whole make + prepare + first render, 9 ms to 1.5 s.

Printed: one line when a part comes on (`remastered: glenz at 109.24 s`, with how late it was if
it was), and at the run's end its frames, mean rate and longest frame interval; nothing per frame.

## 7. Exporting the demo as video

Goal: the reviewer uploads the whole demo as 3840x2160 and 2160x3840 videos at 60 fps (YouTube's
highest rate). Measured on this machine (release; RTX 3090 through Dozen; 16 threads; ffmpeg
8.0.1), 2026-11-29.

### 7.1 Speed

`--start u2a --limit 25 --fps 60 --export` (1,500 frames, U2A then PAM from frame 1,329),
`hevc_nvenc` at `-cq 18`:

| | 3840x2160 | 2160x3840 |
|---|---|---|
| before (b5f8e2f) | 25.8-31.9 fps | 31.8-32.3 fps |
| after the pipe, 8-bit | 79.0-81.4 fps | 78.5-79.5 fps |
| after the pipe, `--pix-fmt yuv420p10le --dither static` | 64.1 fps | 60.9 fps |
| and without `-shortest` (§7.3), 8-bit | 80.4 fps | 82.0 fps |
| and without `-shortest`, `--pix-fmt yuv420p10le --dither static` | 69.0 fps | 71.8 fps |

Where the time went before (the export's new last line, seconds of 47.0): render (effects and
tonemap, CPU side) 1.6, GPU wait 1.0, unpack 3.9, render thread blocked handing frames to the
writer 39.9; the writer was in `write` to ffmpeg's stdin for 46.5. ffmpeg alone takes the same
frames from `/dev/zero` at 98 fps (its RGBA to YUV conversion alone at 275). The cause was the
pipe: Linux's default 64 KiB pipe hands a 33 MB frame over in about 500 wake-ups of ffmpeg's
reader; a Python writer showed the same 32 fps with 64 KiB, and 80-86 fps with the pipe grown to
1 MiB. The exporter now sets `F_SETPIPE_SZ` to `/proc/sys/fs/pipe-max-size` (1 MiB) on ffmpeg's
stdin (`export::widen_pipe`; Linux only, a failure only costs speed). After: writer 17.8 of 18.4 s,
i.e. ffmpeg's encoder is now the limit; render 1.7, unpack 4.4, GPU wait 0.2.

The reported stall at 2160-wide rows (8,640 bytes, padded to 8,704 for the copy) is not real
here: 2160x3840 was as fast as 3840x2160 before and after. The readback ring already kept four
persistent mapped buffers, mapped without a blocking wait while the ring has room, and removes
the padding in one pass per frame. Changed anyway: the frame buffers the writer has written go
back to the ring and are refilled (`Readback::recycle`, a pool of 8) instead of a 33 MB
allocation per frame, and an unpadded frame is copied in one piece. Neither changed the measured
rate (unpack is about 3 ms a frame). The exported bytes are unchanged: `--part` PNG frames of
plzpart and glenz, smooth and classic, at 216x384 (padded rows) and 256x144 (unpadded) are
byte-identical to the before player's, and the export determinism tests hold.

### 7.2 Banding after encoding

`--dither off|static|temporal` now applies to exports when given (default off: exports and the
tools are unchanged); temporal is keyed on the export's frame index, so a run is reproducible
(ruling DS11).

Test clip: PLZPART's grey plasma, `--part plzpart --at 2120 --limit 5`, 3840x2160, 60 fps, 300
frames, each dither mode, encoded through the exporter's own colour conversion (BT.709 limited).
Measured on frames 60, 150 and 240 of the decoded luma, in the grey right part of the screen
(x >= 1600; the left is black), every 8th row: the run length of equal codes each pixel sits in
(pixel-weighted mean, "band width"), and the share of pixels in runs of 16 px or more. The
source row is the frames converted losslessly (FFV1).

| encode (`-crf`/`-cq` 18) | off | static | temporal | Mb/s (static) | s for 300 frames |
|---|---|---|---|---|---|
| source, 8-bit | 76.7 px (79%) | 9.6 (11%) | 9.6 (11%) | | |
| source, 10-bit | 64.3 (74%) | 5.4 (1%) | 5.4 (1%) | | |
| libx264 slow, 8-bit | 74.7 (79%) | 36.3 (52%) | 40.8 (54%) | 7.7 | 10 |
| libx264 slow, 10-bit | 47.4 (53%) | 8.4 (8%) | 6.3 (4%) | 4.8 | 14 |
| libx265 medium, 8-bit | 62.1 (73%) | 31.4 (49%) | 29.3 (47%) | 1.7 | 16 |
| libx265 medium, 10-bit | 25.3 (33%) | 8.6 (8%) | 8.9 (8%) | 1.2 | 19 |
| hevc_nvenc p4 (default), 8-bit | 75.6 (79%) | 29.4 (40%) | 29.8 (39%) | 7.8 | 4 |
| hevc_nvenc p7 hq, 8-bit | 75.4 (79%) | 29.1 (38%) | 29.4 (38%) | 7.8 | 8 |
| hevc_nvenc p7 hq, 10-bit (p010le) | 44.3 (48%) | 5.2 (2%) | 5.4 (3%) | 5.1 | 8 |
| h264_nvenc p7 hq, 8-bit | 75.1 (79%) | 53.3 (65%) | 52.0 (64%) | 13.1 | 9 |
| h264_nvenc, 10-bit | fails: Ampere's NVENC has no H.264 10-bit | | | | |

(Times include decoding the PNGs; the 10-bit rows count 10-bit codes.)

Findings:
- Undithered, every encode keeps the bands (45-76 px): the frames are 8-bit, so 10 bits of
  container cannot add steps that are not there.
- Dithered, an 8-bit encode smooths much of the noise away and the bands come back (29-53 px,
  40-65% of pixels in 16 px runs). A 10-bit encode keeps it: HEVC 10-bit 5.2-5.4 px with 2-3% in
  long runs, the source's own 5.4 px; x264/x265 10-bit 6-9 px.
- Static and temporal measure the same (5.2 against 5.4 px with `hevc_nvenc` 10-bit); static
  costs fewer bits (5.1 against 5.5 Mb/s), its pattern standing still in the picture.
- `-preset p7 -tune hq` changes nothing measurable over NVENC's default p4 and takes twice as
  long; no preset option was added.
- Seen on an 8-bit pipeline that simply rounds the 10-bit picture (the worst case for a player),
  HEVC 10-bit dithered is 24-25 px against 29 px for HEVC 8-bit dithered, and 75 px for
  undithered: still the best of the set.

So: `--dither static --pix-fmt yuv420p10le` with `hevc_nvenc` (the automatic codec here) at the
default `-cq 18`. `--pix-fmt` is new (ruling DS12): `yuv420p` (default, as before) or
`yuv420p10le` (`p010le` for NVENC, HEVC Main 10). How the upload service re-encodes the 10-bit
picture is outside what can be measured here.

### 7.3 Sound

The muxed track is AAC-LC (ffmpeg's encoder) at `-b:a 320k`, 48 kHz stereo, from the 48 kHz
WAV of the sequence's music runs (measured 306.6 kb/s over U2A to PAM). Its sync: the WAV's runs
start at their ticks' samples (`the_runs_audio_fills_the_export`, every start, frame rate and
limit) and the WAV is as long as the frames (DS6); in the muxed file both streams start at 0 and
end with the frames, and the decoded sound lines up with the WAV at a lag of 0 samples (the
encoder's priming is trimmed by the MP4 edit list): test `a_demo_videos_sound_is_in_step_with_its_frames`.
Since both come from one sample clock and one frame clock with no resampling, nothing drifts
over the run.

`-shortest` is gone from the ffmpeg command (ruling DS13). The streams are equally long by
construction (the whole-demo videos below: video and audio both 985.483 s), and `-shortest` made
ffmpeg hold `-shortest_buf_duration` (10 s) of frames: ffmpeg's resident memory reached 16.5 GB
in the first 20 s of a 4K 60 fps 10-bit export (600 frames of 25 MB) and stayed there. Without
it the whole export, player and ffmpeg, peaks at 1.2 GB (the 25 s stretch, both shapes), and it
is 8-18% faster.

### 7.4 The two videos

Rendered once each to check the numbers (with `-shortest` still in; then deleted), the whole demo
with `--fps 60 --codec hevc_nvenc --pix-fmt yuv420p10le --dither static`:

| | 3840x2160 | 2160x3840 |
|---|---|---|
| frames | 59,129 | 59,129 |
| duration (video and audio) | 985.483 s (16:25.5) | 985.483 s |
| render | 931.7 s, 63.5 fps | 945.3 s, 62.5 fps |
| file | 1.72 GB (13.96 Mb/s; video 13.6, audio 0.32) | 2.06 GB (16.7 Mb/s) |
| time spent | render 44.7 s, GPU wait 3.1, unpack 188, writer (ffmpeg) 926 | render 45.9, GPU wait 2.8, unpack 198, writer 940 |

Without `-shortest` the 25 s stretches ran 8-18% faster, so expect about 14-16 minutes each; the
encode settings are unchanged, so the sizes hold. A contact sheet of each (one frame a minute)
showed the parts in order, in their shapes. The commands are in the README and ruling DS14.


## 8. Review fixes (the run's sound against its pictures, the preload's size)

### 8.1 Every run hears its song on its parts' calibration

A part's `Start` is calibrated so that, in its own export, the song's sample 0 is its first
poll's: for a `pre_roll` of 0 (`tick_offset` 1) that poll is effect tick 0's, so the song is heard
on the effect clock. A pre-rolled `Start` (`pre_roll` p, `tick_offset` p + 1) leaves its p polls'
samples pending in the player (fewer when they overflow its ring: TECHNO, MINVBALL, ...), and its
own export plays them first, so it hears its song p polls behind its clock. That is the part's own
opening and stays so under `--part`. But in a run every later part of the stretch was calibrated
on the clock (the skip-chained ones' `pre_roll` 0, the order-started ones placed by measurement on
the head's effect ticks), so a pre-rolled head put the whole rest of its stretch that far behind
(ENDLOGO, CRED and ENDSCRL 6,849 frames, 10 polls, in the default demo; PANICEND about 9,840 under
`--start techno`). Now every run's audio has its effect tick 0's poll at its first part's begin
sample:

- A stretch head reached mid-run (U2E, the only pre-rolled one; GLENZ has none) starts its song's
  samples its lead earlier, under the old stretch's last part, as the original's `restartmus`
  runs before U2E loads; the old song is cut that much earlier. The lead is the pending samples
  `Music::new` leaves (`srr_music::lead_frames`; U2E 6,849 frames).
- The run's first song, when its `Start` is pre-rolled (a `--start` or menu choice at TECHNO,
  MNTSCRL, LNS&ZOOM, PLZPART, MINVBALL, RAYSCRL, 3DSINFLD, JPLOGO or U2E), drops those pending
  samples (`wav::Run::drop_lead`, `Music::discard_pending`): there is nothing before its first
  picture to play them under. Only that part's first p polls of song are not heard.

`Sequence::audio` gives each run its frames and whether it drops its lead; the export
(`render_runs`) and the live playlist play exactly that (tests: the run's audio holds each
skip-chained part's own `--part` audio at the part's begin sample, ENDLOGO and CRED from JPLOGO,
PANICEND under `--start techno`; live equals export).

### 8.2 The exit fade in every run

The exit stage's fade (`MAIN/U2.ASM:935-942`) lives in `ENDSCRL_START.fade_from` (22,968). A run
reaching ENDSCRL plays it on stretch 3's head's song, so `Sequence::from_start` moves the fade onto
that song: `fade_from = endscrl.begin - run.begin + 22,968` in the run's effect ticks (U2E's: 35,098).
The run ends as `--part endscrl` does: fading over ENDSCRL's ticks 22,968-23,031, silent over its
last 20.

### 8.3 The preload follows the picture's size

Under X11 a borderless fullscreen window takes the monitor's size only after it is mapped, so the
first part was made, and the second asked, at the window's pre-fullscreen size (1536x864 on a
1920x1080 screen). The fullscreen window is now created with the monitor's physical size as its
inner size. And `step_demo` checks the ready part's size and the request in flight against the
picture's size every frame: a mismatch (a resize, or fullscreen arriving late) throws the stale
one away and asks again at the new size, so no part swaps in with a target to remake on the
render thread. Tested (`app::tests::the_demo_steps_through_its_parts`, with a real preloader).
