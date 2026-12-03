# Rulings of the demo-sequence round (2026-11-29)

The reviewer's request (2026-11-28, verbatim):

> "Few small changes:
>  * Make full screen the default.
>  * Play the whole demo by default. ESC shows menu. 2xESC quits.
>  * When a scene is selected from the menu that part and all parts after should play. So the
>    menu really picks a starting position.
>  * Put the menu items in the order they appear in the demo."

and afterwards "Render 16:9 and 9:16 videos" of the demo, and make the repository public. The
owner was away; the open points were decided for them (DS0) and the rest here. Design:
`docs/superpowers/specs/2026-11-29-demo-sequence-design.md`.

## DS0: the decisions given with the task

- The whole demo plays the parts in the original's order with the music as the original runs it:
  three stretches (MUSIC0 from order 0, MUSIC1 from order 0, MUSIC0 from order 18), the song
  playing on without a break inside a stretch while the parts change at fixed song positions. The
  truth is the original source and the port; every part's place in its song is its
  `srr_music::*_START`.
- DDSTARS, the hidden part, is not in the run; it is the menu's last item and plays alone.
- At the end of the demo the player shows the menu.
- ESC while a part plays shows the menu; ESC in the menu quits.
- Fullscreen is the default, `--windowed` gives a window, `--fullscreen` stays accepted as a
  no-op (superseded: `--fullscreen` was removed before the first public release; fullscreen is
  the default and `--windowed` turns it off); `--aspect` keeps its meaning.
- `--part NAME` is that part only (live and export); `--start NAME` starts the demo there and
  plays on, as choosing a menu item does; with neither the demo plays from the beginning.
- `--export`/`--frames` without `--part` render the whole demo (from `--start` if given) with its
  music; with `--part`, one part as before.

## DS1: the song's positions place the parts

Each part starts at the stretch tick where the stretch's song reaches the position its `*_START`
names: by the skip arithmetic for the eleven parts that share their stretch head's song and order,
and, for the eight started at their own order (TECHNO, MNTSCRL, LNS&ZOOM, PLZPART, MINVBALL,
RAYSCRL, 3DSINFLD, JPLOGO), at the shift where the stretch's song publishes the part's own song's
`(order, row)` sequence best (94.5-99.1% of 3,000 ticks; a test pins each, and that one tick
either side matches worse). The port's full run (`FULLRUN_SEAMS`) was not used for placement: its
loader-free one-tick handovers drift from the original by up to 45 ticks (U2E), while the song
positions are the original's alignment by construction.

## DS2: the song wins over a part's own length

A part longer than the time to the next part's song position is cut there; a shorter one is held
on its last frame, as the original's separate EXEs leave their last screen up. Cut: PANICEND by 7
ticks (inside its cue-wait hold), MNTSCRL by 13 (the original's MNTSCRL→LNS&ZOOM seam is 2,019
ticks first frame to first frame; the remaster's part is 2,044 long because the port's LNS&ZOOM
arrives 12-14 ticks late). Held: TUNNELI 20, LNS&ZOOM 73 (its white; PLZPART's wait before its
first draw), PLZPART 3, MINVBALL 19, RAYSCRL 17, 3DSINFLD 11. The hold renders the part at the
latest time of its last tick (`tick_seconds(ticks).next_down()`), so smooth does not step back and
classic shows the last tick.

## DS3: inside a stretch the audio is the stretch's song, straight through

One song per stretch, never restarted at a part change, so there is no click. For the eleven
skip-chained parts this is their own `--part` audio sample for sample at the same song position
(tested). The eight order-started parts' own exports start a fresh `play_song(order)` with a
pre-roll, whose mixer state and row phase differ from the song arriving there; in the whole demo
they hear the arriving song, as in the original, so their whole-demo audio is not their own
export's. A run that starts at one of them (`--start`, the menu) starts with its own `Start`, so
that part's opening sounds exactly as its own export, and the song runs on from there.

## DS4: no gap between stretches

The original stops the old song and loads the new one between BEGLOGO and GLENZ and between
JPLOGO and U2E (`restartmus`), a few frames under the old screen. The remaster's GLENZ and U2E
already begin with their own song's start (`GLENZ_START`, `U2E_START`), so the new stretch starts
on the tick after the old one's last part; no silence is added.

Known difference: on the original's full run the MUSIC1 restart keeps the MUSIC0 channels
(`restartmus`, the port's D45) and order 0 of MUSIC1 lasts about 30 ticks instead of 268, so GLENZ's
music gate opens about 242 ticks sooner than in `GLENZ_START` (the port's full run: 2:45 at 466
ticks after GLENZ starts, against 708). The remaster keeps GLENZ as its `--part` run (its timeline
is built on `GLENZ_START`); the whole demo is that much longer at GLENZ. What GLENZ shows over that
wait is the demo's, not the `--part` run's black: BEGLOGO's title picture, held, then wiped (GLENZ
ruling G4, 2026-12-02). Likewise U2E opens on JPLOGO's settled picture and whitens it, as the
demo does, not on the `--part` run's black (U2E ruling U16, 2026-12-02); U2E's music is 14
ticks earlier against the part than on the full run (ruling U1).

## DS5: `--at` needs `--part`

`--at TICK` is a tick of one part; a whole-demo export refuses it rather than guess a numbering.
`--limit` caps a whole-demo export as it caps a part's.

## DS6: the last song plays under the last frame

A whole-demo export has `ceil(seconds * fps)` frames, so its last frame ends up to one frame after
the demo's last tick (985.500 s at 30 fps against 985.475 s), and its audio is that long. The last
music run plays on to that end, as a part's own export's song
plays to its last frame's end. Found by the first whole-demo export, which refused its own audio
(47,302,799 frames written against 47,304,000).

## DS7: the live player plays the demo as the export does

One audio stream per run over the run's songs back to back (`srr_music::Playlist`), each for the
frames `Sequence::music_frames` gives it (since DS15 `Sequence::audio`; the export's numbers, so live and export hear the same
samples; tested), the last playing on; the song switches inside the audio thread's ring, so the
stream never stops. The audio is the clock, as for a single part. The next part is made ready on
a worker thread (make, prepare, one warm-up render, the GPU waited for) while the current one
plays, and swapped in at its tick; a late part leaves the current one on its last frame while the
music plays on, and comes in at its correct local time. A run passes two targets back and forth
instead of making one per part (a new 4K target stalls the render thread on Dozen). Spec §6.

## DS8: the flow

- ESC while anything plays (the demo, a `--start` run, a `--part` part) shows the menu with the
  part on screen selected; ESC in the menu quits. Before, ESC quit a `--part` run; the reviewer's
  "ESC shows menu. 2xESC quits" is taken for every run.
- Enter plays the demo from the selected item on (DDSTARS alone).
- The end of a demo run shows the menu with the item the run started from selected, so Enter
  plays the same run again (the whole demo from ALKU after a full run).
- The end of a `--part` part holds its last frame, as before (`--part` is for checking a part,
  its ending included).

## DS9: the menu

The titles stay as they were (each the part's name, then what it shows), now in demo order; they
read in that order as a programme of the demo. DDSTARS is marked "hidden stars (plays alone)".
The hint reads "ARROWS  ENTER PLAY FROM HERE  ESC QUIT", no wider than the longest item, so the
menu's scale in every window shape is unchanged.

## DS10: what the player prints

Nothing per frame: one line as each part of a run comes on (with how long the worker took and,
when over 20 ms, how late it came), and at the end of the run its frames, mean rate and longest
frame interval, overall and at part changes.

## DS11: `--dither` applies to exports when given

The reviewer found the plasma's bands objectionable live, and the live window dithers; exports did
not. `--dither static|temporal` now applies to `--export` and `--frames` too. The default stays
off for exports (not the window's style default), so every existing export, golden comparison and
tool is unchanged. Temporal's phase is the export's frame index (from 0 at the export's first
frame), so the same command gives the same bytes. Spec §7.2.

## DS12: `--pix-fmt yuv420p|yuv420p10le`, no preset option

Measured on the grey plasma (spec §7.2): undithered, every encoder keeps 45-76 px bands; dithered
then encoded in 8 bits, the encoders smooth the noise and bands of 29-53 px come back; dithered and
encoded in 10 bits, 5-9 px, the source's own. So a 10-bit option matters and was added
(`yuv420p10le`; NVENC is given `p010le`; H.264 NVENC has no 10-bit on this GPU and fails, as
ffmpeg reports). The default stays `yuv420p`. NVENC's `-preset p7 -tune hq` measured no different
from its default and takes twice as long, so no preset option. Static and temporal measured the
same after encoding (5.2 and 5.4 px) and static costs 7% fewer bits, so the videos use static.

## DS13: no `-shortest`

The WAV is exactly as long as the frames (DS6), so `-shortest` only guarded against a mismatch that
cannot happen, and it cost ffmpeg 10 s of buffered frames: 16.5 GB at 4K 60 fps 10-bit. Dropped;
the A/V test checks both streams end with the frames. Cost if wrong: an export whose audio came
out longer than its frames would end in black, not be cut.

## DS14: the commands for the two videos

    remastered --export second-reality-16x9.mp4 --size 3840x2160 --fps 60 --codec hevc_nvenc --pix-fmt yuv420p10le --dither static
    remastered --export second-reality-9x16.mp4 --size 2160x3840 --fps 60 --codec hevc_nvenc --pix-fmt yuv420p10le --dither static

60 fps because the upload target shows at most 60 (the remaster's own default is 120); smooth
style (the default); HEVC Main 10 at `-cq 18` (the default quality); AAC 320 kb/s stereo at
48 kHz. Each: 59,129 frames, 985.483 s (16:25.5), about 1.7 GB (16:9) and 2.1 GB (9:16), about
14-16 minutes on this machine. `--codec hevc_nvenc` is spelled out so a machine without NVENC
fails loudly rather than silently falling back to `libx264`;
there `--codec libx265` (10-bit measured 8.6 px, about 4x slower) is the substitute.

## DS15: a run hears its song on its parts' calibration (review fix)

A pre-rolled `Start` plays its pre-roll's pending samples before effect tick 0's poll; that is the
part's own `--part` opening and stays. In a run, every run's effect tick 0's poll is now heard at
its first part's begin sample, the clock every later part of its stretch was calibrated on:

- A stretch head reached mid-run (only U2E is pre-rolled) is led in: its song starts its lead
  (6,849 frames, 10 polls) early, under JPLOGO's last ticks, which are silent in MUSIC1 (tested),
  and MUSIC1 is cut that much earlier. This is the original's order too: `restartmus` runs before
  U2E loads. U2E's own first 10 polls are therefore heard before its first frame, as in the
  original, not after it as under `--part u2e`.
- The run's first song, when pre-rolled (a `--start`/menu choice at TECHNO, MNTSCRL, LNS&ZOOM,
  PLZPART, MINVBALL, RAYSCRL, 3DSINFLD, JPLOGO or U2E), drops its lead. Chosen over delaying the
  first picture by the lead: the lead is not a whole number of ticks when the ring caps it
  (TECHNO's is about 14.4 polls), and a black lead-in before the chosen part would be a new
  screen the original never shows. Cost: that part's first p polls of song are not heard (at
  most the ring's worth, a fifth of a second); every later part is in step.
- Order-started parts after an order-started head (PANICEND under `--start techno`) are a
  separate `play_song` from the stretch's chain (DS3): they line up within a poll, as measured.

## DS16: the exit fade is the run's

`Sequence::from_start` moves `ENDSCRL_START.fade_from` onto the run's last song at ENDSCRL's
place in it (U2E's effect tick 35,098 in the default demo). Every run that reaches ENDSCRL (all
but DDSTARS alone) fades and falls silent as `--part endscrl` does, over the same ticks.

## DS17: the preload follows the size

The fullscreen window is created at the monitor's physical size; and a ready or pending preload
whose size is not the picture's is asked again at the picture's (the stale one dropped on the
worker), each frame. A resize mid-part therefore costs one preload more, made off the render
thread. The part on screen still remakes its own target on the render thread at a resize, as
before.

## DS18: held keys

ESC and Enter act on the press, not on the OS's key repeat, so a long ESC shows the menu and does
not go on to quit; held arrows still repeat in the menu.

## DS19: review findings, as known

- Fixed: the run's audio offset after a pre-rolled head (DS15), the exit fade (DS16), the
  preload's size (DS17), held keys (DS18), and a test of the live part-change machine
  (`app::tests::the_demo_steps_through_its_parts`: swap, hold while late, an older run's result
  dropped, a jump past a ready part, a size change for a ready and a pending part, the end).
- Still known: the end of a demo run returning to the menu has not been watched live (the flow's
  unit tests and the step test's `Ended` cover it).
