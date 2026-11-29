# Rulings of the demo-sequence round (2026-11-29)

The owner's request (2026-11-28, verbatim):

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
  no-op; `--aspect` keeps its meaning.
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
is built on `GLENZ_START`); the whole demo is that much longer at GLENZ. Likewise U2E's music is 14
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
frames `Sequence::music_frames` gives it (the export's numbers, so live and export hear the same
samples; tested), the last playing on; the song switches inside the audio thread's ring, so the
stream never stops. The audio is the clock, as for a single part. The next part is made ready on
a worker thread (make, prepare, one warm-up render, the GPU waited for) while the current one
plays, and swapped in at its tick; a late part leaves the current one on its last frame while the
music plays on, and comes in at its correct local time. A run passes two targets back and forth
instead of making one per part (a new 4K target stalls the render thread on Dozen). Spec §6.

## DS8: the flow

- ESC while anything plays (the demo, a `--start` run, a `--part` part) shows the menu with the
  part on screen selected; ESC in the menu quits. Before, ESC quit a `--part` run; the owner's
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
