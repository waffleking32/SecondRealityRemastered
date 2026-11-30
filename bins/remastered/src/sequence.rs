//! The demo as one sequence (`docs/superpowers/specs/2026-11-29-demo-sequence-design.md` §2,
//! §4): which part is on screen at a time since the start, at what local time, and which music
//! run plays under it.
//!
//! No GPU and no audio device: the player and the exporter share it, and both hear the music
//! runs of [`Sequence::music_runs`].
//!
//! The run order is `MAIN/U2.ASM:788-918` (the port's `shell/plan.rs` `PART_ORDER`, without the
//! hidden part). The music has three stretches, each one song played on without a break
//! (the port's `docs/fidelity/part-sequence.md` §3): MUSIC0 from order 0 (ALKU to BEGLOGO),
//! MUSIC1 from order 0 (GLENZ to JPLOGO) and MUSIC0 from order 18 (U2E to ENDSCRL). Each part starts at the stretch tick where
//! its stretch's song reaches the position its `srr_music::*_START` names. The song wins over the
//! part's own length, so the parts stay on the music: a longer part is cut where the next starts,
//! a shorter one is held on its last frame.

use anyhow::Context;
use srr_core::{Time, tick_seconds};
use srr_music::Start;

use crate::assets;
use crate::registry::{self, EffectEntry};

/// One part of the run: its stretch, the stretch tick its tick 0 lands on, and its own length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub name: &'static str,
    /// 0, 1 or 2: MUSIC0 from order 0, MUSIC1 from order 0, MUSIC0 from order 18.
    pub stretch: u8,
    /// Ticks since the stretch's first part's tick 0 (its song's effect tick).
    pub at: i64,
    /// The effect's `duration()`, in ticks.
    pub ticks: i64,
}

const fn slot(name: &'static str, stretch: u8, at: i64, ticks: i64) -> Slot {
    Slot {
        name,
        stretch,
        at,
        ticks,
    }
}

/// The run (spec §2's table). A part with its stretch head's song and order sits at
/// `(skip + tick_offset) - (head.skip + head.tick_offset)`; a part started at its own order sits
/// where the stretch's song publishes its own song's positions (measured; the test
/// `the_order_started_parts_land_on_their_song_positions` pins each).
pub const RUN: [Slot; 19] = [
    slot("alku", 0, 0, 5552),
    slot("u2a", 0, 5552, 1552),
    slot("pam", 0, 7104, 377),
    slot("beglogo", 0, 7481, 172),
    slot("glenz", 1, 0, 3313),
    slot("tunneli", 1, 3313, 1061),
    slot("techno", 1, 4394, 3968),
    slot("panicend", 1, 8362, 452),
    slot("mntscrl", 1, 8807, 2044),
    slot("lnszoom", 1, 10838, 3196),
    slot("plzpart", 1, 14107, 4643),
    slot("minvball", 1, 18753, 2580),
    slot("rayscrl", 1, 21352, 2053),
    slot("3dsinfld", 1, 23422, 2015),
    slot("jplogo", 1, 25448, 785),
    slot("u2e", 2, 0, 3899),
    slot("endlogo", 2, 3899, 608),
    slot("cred", 2, 4507, 7623),
    slot("endscrl", 2, 12130, 23052),
];

/// The length of the hidden part, which plays alone.
pub const DDSTARS_TICKS: i64 = 5170;

/// The part the demo starts with.
pub const FIRST: &str = "alku";

/// One part on screen: global ticks `[begin, end)`, its tick 0 at `begin`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Segment {
    pub name: &'static str,
    pub begin: i64,
    pub end: i64,
    /// Its own length: from local tick `ticks` on, its last frame is held.
    pub ticks: i64,
    /// The music run playing under it.
    pub music: usize,
}

/// One song played on without a break: `start` from global tick `begin` (its effect tick 0).
#[derive(Debug, Clone, Copy)]
pub struct MusicRun {
    pub start: Start,
    pub begin: i64,
}

/// One music run's audio ([`Sequence::audio`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunAudio {
    /// Stereo frames at 48 kHz.
    pub frames: u64,
    /// Whether the run drops its pre-roll's lead (`srr_music::Run::drop_lead`).
    pub drop_lead: bool,
}

/// What is on screen at one time.
#[derive(Debug, Clone, Copy)]
pub struct Moment {
    /// Index into [`Sequence::segments`].
    pub segment: usize,
    pub name: &'static str,
    /// The part's own time: its export's time for the same picture.
    pub local: Time,
}

/// A run from one part to the end of the demo (or the hidden part alone).
#[derive(Debug, Clone)]
pub struct Sequence {
    pub segments: Vec<Segment>,
    pub music: Vec<MusicRun>,
}

/// `global` seconds as the local time of a part whose tick 0 is global tick `origin`: the same
/// fraction of a tick, and `whole_tick(local) == whole_tick(global) - origin` exactly.
pub fn local_time(global: f64, origin: i64) -> Time {
    let g = Time { seconds: global }.whole_tick();
    let frac = global - tick_seconds(g);
    let tick = g - origin;
    let mut seconds = tick_seconds(tick) + frac.max(0.0);
    let next = tick_seconds(tick + 1);
    if seconds >= next {
        seconds = next.next_down();
    }
    Time { seconds }
}

fn entry(name: &str) -> &'static EffectEntry {
    registry::find(name).expect("every run part is registered")
}

impl Sequence {
    /// The run from part `name` to the demo's end; the hidden part `ddstars` alone.
    pub fn from_start(name: &str) -> Result<Sequence, String> {
        if name == "ddstars" {
            let e = entry("ddstars");
            return Ok(Sequence {
                segments: vec![Segment {
                    name: e.name,
                    begin: 0,
                    end: DDSTARS_TICKS,
                    ticks: DDSTARS_TICKS,
                    music: 0,
                }],
                music: vec![MusicRun {
                    start: e.music,
                    begin: 0,
                }],
            });
        }
        registry::find(name)?;
        let first = RUN
            .iter()
            .position(|s| s.name == name)
            .expect("every registered part but ddstars is in the run");
        let mut segments = Vec::new();
        let mut music: Vec<MusicRun> = Vec::new();
        // The global tick of the current stretch's tick 0.
        let mut base = -RUN[first].at;
        let mut stretch = RUN[first].stretch;
        for (i, s) in RUN.iter().enumerate().skip(first) {
            if s.stretch != stretch {
                // The new stretch starts on the tick after the old one's last part ends.
                let prev = &RUN[i - 1];
                base += prev.at + prev.ticks;
                stretch = s.stretch;
            }
            let begin = base + s.at;
            if i == first || s.at == 0 {
                music.push(MusicRun {
                    start: entry(s.name).music,
                    begin,
                });
            }
            let end = match RUN.get(i + 1) {
                Some(next) if next.stretch == s.stretch => base + next.at,
                _ => begin + s.ticks,
            };
            segments.push(Segment {
                name: s.name,
                begin,
                end,
                ticks: s.ticks,
                music: music.len() - 1,
            });
        }
        let last = *segments.last().expect("at least one part");
        let run = music.last_mut().expect("at least one music run");
        // The exit stage's fade is ENDSCRL's (`ENDSCRL_START.fade_from`), but its song is the
        // stretch head's: the fade moves onto that song at ENDSCRL's place in it (spec §8.2).
        if let Some(from) = entry(last.name).music.fade_from {
            run.start.fade_from = Some(last.begin - run.begin + from);
        }
        Ok(Sequence { segments, music })
    }

    /// The run's length in ticks.
    pub fn ticks(&self) -> i64 {
        self.segments.last().map_or(0, |s| s.end)
    }

    /// The run's length in seconds: the time of its end tick.
    pub fn seconds(&self) -> f64 {
        tick_seconds(self.ticks())
    }

    /// Each music run's share of `seconds` of audio (48 kHz stereo frames), given each run's
    /// lead (`srr_music::lead_frames` of its `start`): the samples its pre-roll leaves before its
    /// effect tick 0's poll. Every run's effect tick 0's poll lands on its first part's begin
    /// sample, `round(tick_seconds(begin) * 48000)` (spec §8.1): the first run drops its lead
    /// (nothing comes before it), a later one starts its lead early, cutting the run before it
    /// that much short. All are cut at the total, and the last plays on to it (an export's last
    /// video frame ends up to a frame after the demo's last tick, and the song goes on under it
    /// as a part's own export's does). The export writes these and the live player plays them
    /// (spec §5, §6.2).
    pub fn audio(&self, seconds: f64, leads: &[u64]) -> Vec<RunAudio> {
        assert_eq!(leads.len(), self.music.len(), "one lead a run");
        let rate = f64::from(srr_music::SAMPLE_RATE);
        let total = (seconds * rate).round() as u64;
        let at = |tick: i64| (tick_seconds(tick) * rate).round() as u64;
        // Where each run's first sample goes.
        let mut starts: Vec<u64> = Vec::with_capacity(self.music.len());
        for (k, m) in self.music.iter().enumerate() {
            let s = match k {
                0 => 0,
                _ => at(m.begin).saturating_sub(leads[k]).max(starts[k - 1]),
            };
            starts.push(s.min(total));
        }
        (0..self.music.len())
            .map(|k| RunAudio {
                frames: starts.get(k + 1).copied().unwrap_or(total) - starts[k],
                drop_lead: k == 0,
            })
            .collect()
    }

    /// The music runs for `seconds` of audio, as `srr_music::render_runs` writes them and the
    /// live playlist plays them: each run's module, `Start` (the exit fade moved onto it) and
    /// share ([`Sequence::audio`], given each run's lead, so every run's effect tick 0 is heard at
    /// its first part's begin sample).
    pub fn music_runs(&self, seconds: f64) -> anyhow::Result<Vec<srr_music::Run<'static>>> {
        let mut modules = Vec::with_capacity(self.music.len());
        let mut leads = Vec::with_capacity(self.music.len());
        for m in &self.music {
            let module = assets::module(m.start.song)
                .with_context(|| format!("no embedded module {}", m.start.song))?;
            leads.push(srr_music::lead_frames(module, &m.start)?);
            modules.push(module);
        }
        Ok(self
            .music
            .iter()
            .zip(modules)
            .zip(self.audio(seconds, &leads))
            .map(|((m, module), a)| srr_music::Run {
                module,
                start: m.start,
                frames: a.frames,
                drop_lead: a.drop_lead,
            })
            .collect())
    }

    /// What is on screen at `seconds` since the start, or `None` at or past the end.
    pub fn at(&self, seconds: f64) -> Option<Moment> {
        let tick = Time { seconds }.whole_tick();
        if seconds < 0.0 || tick >= self.ticks() {
            return None;
        }
        let segment = self.segments.partition_point(|s| s.end <= tick);
        let s = &self.segments[segment];
        let mut local = local_time(seconds, s.begin);
        if local.whole_tick() >= s.ticks {
            // Held: the part's last frame, the latest time of its last tick.
            local = Time {
                seconds: tick_seconds(s.ticks).next_down(),
            };
        }
        Some(Moment {
            segment,
            name: s.name,
            local,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use srr_core::{Style, TICK_HZ};

    /// The run is the registry in its order, without the hidden part, which comes last.
    #[test]
    fn the_run_is_the_registrys_run_in_order() {
        let run: Vec<_> = RUN.iter().map(|s| s.name).collect();
        let (hidden, registered) = registry::EFFECTS.split_last().unwrap();
        let registered: Vec<_> = registered.iter().map(|e| e.name).collect();
        assert_eq!(run, registered);
        assert_eq!(hidden.name, "ddstars");
    }

    #[test]
    fn the_lengths_are_the_effects_durations() {
        for s in RUN {
            let d = (entry(s.name).make)(Style::Classic).duration().ticks();
            assert_eq!(d.round() as i64, s.ticks, "{}", s.name);
            assert!((d - s.ticks as f64).abs() < 1e-6, "{}", s.name);
        }
        let d = (entry("ddstars").make)(Style::Classic).duration().ticks();
        assert_eq!(d.round() as i64, DDSTARS_TICKS);
    }

    /// The parts with their stretch head's song and order land where their skips say: the song
    /// has been polled `skip + tick_offset` times at their tick 0.
    #[test]
    fn the_skip_chained_parts_land_on_their_skips() {
        let mut chained = 0;
        for s in RUN {
            let head = RUN.iter().find(|h| h.stretch == s.stretch).unwrap();
            let (m, h) = (entry(s.name).music, entry(head.name).music);
            if m.song == h.song && m.order == h.order {
                let polls = |m: Start| i64::from(m.skip) + m.tick_offset;
                assert_eq!(s.at, polls(m) - polls(h), "{}", s.name);
                chained += 1;
            }
        }
        assert_eq!(chained, 11);
    }

    #[test]
    fn the_demo_is_69068_ticks_and_ends_with_endscrl() {
        let seq = Sequence::from_start(FIRST).unwrap();
        assert_eq!(seq.segments.len(), 19);
        assert_eq!(seq.ticks(), 7653 + 26233 + 35182);
        assert!((seq.seconds() - 69068.0 / TICK_HZ).abs() < 1e-9);
        let last = seq.at(tick_seconds(seq.ticks()).next_down()).unwrap();
        assert_eq!(last.name, "endscrl");
        assert_eq!(last.local.whole_tick(), 23051);
        assert!(seq.at(seq.seconds()).is_none());
        assert!(seq.at(1e9).is_none());
        assert!(seq.at(-0.001).is_none());
    }

    /// No gaps and no overlaps: each segment begins where the one before ends, and every part
    /// begins on its stretch tick (stretches back to back).
    #[test]
    fn the_segments_tile_the_run_at_the_start_values() {
        let seq = Sequence::from_start(FIRST).unwrap();
        assert_eq!(seq.segments[0].begin, 0);
        for w in seq.segments.windows(2) {
            assert_eq!(w[0].end, w[1].begin, "{} -> {}", w[0].name, w[1].name);
        }
        let stretch_begin = [0, 7653, 7653 + 26233];
        for (seg, s) in seq.segments.iter().zip(RUN) {
            assert_eq!(seg.name, s.name);
            assert_eq!(
                seg.begin,
                stretch_begin[s.stretch as usize] + s.at,
                "{}",
                s.name
            );
        }
        // The cuts and holds of spec §2: end - begin against the part's own length.
        let diffs: Vec<_> = seq
            .segments
            .iter()
            .map(|s| (s.name, s.end - s.begin - s.ticks))
            .filter(|(_, d)| *d != 0)
            .collect();
        assert_eq!(
            diffs,
            [
                ("tunneli", 20),
                ("panicend", -7),
                ("mntscrl", -13),
                ("lnszoom", 73),
                ("plzpart", 3),
                ("minvball", 19),
                ("rayscrl", 17),
                ("3dsinfld", 11),
            ]
        );
    }

    /// Three music runs, each its stretch head's `Start` from the stretch's first tick, played
    /// under the stretch's parts.
    #[test]
    fn the_music_is_three_stretches() {
        let seq = Sequence::from_start(FIRST).unwrap();
        let runs: Vec<_> = seq
            .music
            .iter()
            .map(|m| (m.start.song, m.start.order, m.start.skip, m.begin))
            .collect();
        assert_eq!(
            runs,
            [
                ("MUSIC0", 0, 4, 0),
                ("MUSIC1", 0, 0, 7653),
                ("MUSIC0", 18, 0, 33886),
            ]
        );
        for (seg, s) in seq.segments.iter().zip(RUN) {
            assert_eq!(seg.music, usize::from(s.stretch), "{}", s.name);
        }
        let mut last: Option<Moment> = None;
        for tick in 0..seq.ticks() {
            let m = seq.at(tick_seconds(tick)).unwrap();
            if let Some(l) = last {
                assert!(m.segment == l.segment || m.segment == l.segment + 1);
            }
            last = Some(m);
        }
    }

    /// Every part's tick 0 is its music's position: the music tick at a part's start is its
    /// stretch tick, offset by the run's own start.
    #[test]
    fn each_part_starts_at_its_stretch_tick_of_the_music() {
        let seq = Sequence::from_start(FIRST).unwrap();
        for (seg, s) in seq.segments.iter().zip(RUN) {
            let m = seq.at(tick_seconds(seg.begin)).unwrap();
            assert_eq!(m.name, s.name);
            assert_eq!(m.local.whole_tick(), 0, "{}", s.name);
            assert_eq!(seg.begin - seq.music[seg.music].begin, s.at, "{}", s.name);
        }
    }

    /// Local time runs one tick a tick, monotonic and with the global fraction, then holds the
    /// last frame; classic's whole tick is exact.
    #[test]
    fn local_time_is_monotonic_and_holds_the_last_frame() {
        let seq = Sequence::from_start(FIRST).unwrap();
        let fps = 120.0;
        let mut last: Option<Moment> = None;
        let frames = (seq.seconds() * fps) as u64;
        for i in 0..frames {
            let t = i as f64 / fps;
            let m = seq.at(t).unwrap();
            let seg = &seq.segments[m.segment];
            let g = Time { seconds: t }.whole_tick();
            let want = (g - seg.begin).min(seg.ticks - 1);
            assert_eq!(m.local.whole_tick(), want, "frame {i} {}", m.name);
            if g - seg.begin < seg.ticks {
                assert!(
                    (m.local.tick_fraction() - Time { seconds: t }.tick_fraction()).abs() < 1e-6,
                    "frame {i}"
                );
            }
            if let Some(l) = last.filter(|l| l.segment == m.segment) {
                assert!(m.local.seconds >= l.local.seconds, "frame {i}");
            }
            last = Some(m);
        }
    }

    #[test]
    fn local_time_keeps_the_whole_tick() {
        for origin in [0, 1, 3313, 7653, 33886, 69067] {
            for g in [0i64, 1, 42, 43, 999, 5552, 40_000, 69_067] {
                for frac in [0.0, 1e-9, 0.25, 0.5, 0.999_999] {
                    let t = tick_seconds(g) + frac / TICK_HZ;
                    let gw = Time { seconds: t }.whole_tick();
                    let l = local_time(t, origin);
                    assert_eq!(l.whole_tick(), gw - origin, "{origin} {g} {frac}");
                }
            }
        }
    }

    /// A start mid-stretch starts the song at that part's own `Start` and runs on; the later
    /// parts keep their places relative to it.
    #[test]
    fn a_start_mid_stretch_starts_the_song_there() {
        let full = Sequence::from_start(FIRST).unwrap();
        for (i, s) in RUN.iter().enumerate() {
            let seq = Sequence::from_start(s.name).unwrap();
            assert_eq!(seq.segments[0].name, s.name);
            assert_eq!(seq.segments[0].begin, 0);
            assert_eq!(seq.segments.len(), RUN.len() - i);
            let offset = full.segments[i].begin;
            for (a, b) in seq.segments.iter().zip(&full.segments[i..]) {
                assert_eq!(
                    (a.name, a.begin + offset, a.end + offset),
                    (b.name, b.begin, b.end)
                );
            }
            let first = &seq.music[0];
            assert_eq!(first.begin, 0);
            let own = entry(s.name).music;
            assert_eq!(
                (
                    first.start.song,
                    first.start.order,
                    first.start.skip,
                    first.start.pre_roll
                ),
                (own.song, own.order, own.skip, own.pre_roll),
                "{}",
                s.name
            );
            let stretches = 3 - s.stretch as usize;
            assert_eq!(seq.music.len(), stretches, "{}", s.name);
            assert_eq!(seq.ticks() + offset, full.ticks());
        }
    }

    /// Every run that reaches ENDSCRL fades where `--part endscrl` does: the fade moves onto
    /// stretch 3's song at ENDSCRL's place in it; nothing else fades.
    #[test]
    fn the_exit_fade_moves_onto_stretch_threes_song() {
        let own = entry("endscrl").music.fade_from.unwrap();
        assert_eq!(own, 22968);
        for s in RUN {
            let seq = Sequence::from_start(s.name).unwrap();
            let (last, runs) = (seq.segments.last().unwrap(), &seq.music);
            assert_eq!(last.name, "endscrl");
            let run = &runs[last.music];
            assert_eq!(
                run.start.fade_from,
                Some(last.begin - run.begin + own),
                "{}",
                s.name
            );
            assert!(
                runs[..last.music]
                    .iter()
                    .all(|m| m.start.fade_from.is_none())
            );
        }
        let full = Sequence::from_start(FIRST).unwrap();
        assert_eq!(full.music[2].start.song, "MUSIC0");
        assert_eq!(full.music[2].start.fade_from, Some(12130 + 22968));
        let alone = Sequence::from_start("ddstars").unwrap();
        assert_eq!(alone.music[0].start.fade_from, None);
    }

    /// Each run's effect tick 0's poll is at its first part's begin sample: the first run drops
    /// its lead, a later one starts that many frames early, the one before it cut as much; the
    /// shares fill the total, and a total cut short cuts them.
    #[test]
    fn each_run_starts_its_lead_before_its_first_part() {
        let seq = Sequence::from_start(FIRST).unwrap();
        let sample = |tick: i64| (tick_seconds(tick) * 48_000.0).round() as u64;
        let leads = [0, 0, 6849];
        let audio = seq.audio(seq.seconds(), &leads);
        let total = (seq.seconds() * 48_000.0).round() as u64;
        assert_eq!(audio.iter().map(|a| a.frames).sum::<u64>(), total);
        assert_eq!(
            audio.iter().map(|a| a.drop_lead).collect::<Vec<_>>(),
            [true, false, false]
        );
        assert_eq!(audio[0].frames, sample(7653));
        assert_eq!(audio[0].frames + audio[1].frames, sample(33886) - 6849);
        // From JPLOGO (pre-rolled, dropped) to U2E (led in).
        let seq = Sequence::from_start("jplogo").unwrap();
        let audio = seq.audio(20.0, &[9_000, 6849]);
        assert_eq!(
            audio[0],
            RunAudio {
                frames: sample(785) - 6849,
                drop_lead: true
            }
        );
        assert_eq!(audio[1].frames, 960_000 - audio[0].frames);
        // Cut before the lead (11.06 s), inside it, and after the change (11.20 s).
        for (seconds, first) in [
            (5.0, 240_000),
            (11.0, 528_000),
            (11.1, sample(785) - 6849),
            (11.3, sample(785) - 6849),
        ] {
            let audio = seq.audio(seconds, &[9_000, 6849]);
            assert_eq!(audio[0].frames, first, "{seconds}");
            assert_eq!(
                audio[0].frames + audio[1].frames,
                (seconds * 48_000.0) as u64
            );
        }
    }

    #[test]
    fn ddstars_plays_alone_and_unknown_names_are_refused() {
        let seq = Sequence::from_start("ddstars").unwrap();
        assert_eq!(seq.segments.len(), 1);
        assert_eq!(seq.ticks(), DDSTARS_TICKS);
        assert_eq!(seq.music[0].start.order, 70);
        let e = Sequence::from_start("nosuch").unwrap_err();
        assert!(e.contains("nosuch") && e.contains("alku"), "{e}");
    }

    /// The order-started parts: the stretch's song, from its head's `Start`, publishes the part's
    /// own song's positions at the part's place in at least 90% of its first 600 ticks (row
    /// changes may fall a poll apart: `play_song` resets the tick-in-row phase), and better there
    /// than one tick either side.
    #[test]
    fn the_order_started_parts_land_on_their_song_positions() {
        use srr_music::Music;
        let positions = |start: &Start, ticks: usize| {
            let module = crate::assets::module(start.song).unwrap();
            let mut m = Music::new(module, start).unwrap();
            while m.effect_tick() < 0 {
                m.poll();
            }
            let mut out = Vec::with_capacity(ticks);
            for _ in 0..ticks {
                out.push(m.position());
                m.poll();
            }
            out
        };
        const N: usize = 600;
        let mut checked = 0;
        for stretch in 0..3u8 {
            let slots: Vec<_> = RUN.iter().filter(|s| s.stretch == stretch).collect();
            let head = entry(slots[0].name).music;
            let last = slots.last().unwrap();
            let song = positions(&head, (last.at + 2) as usize + N);
            for s in &slots[1..] {
                let own_start = entry(s.name).music;
                if own_start.order == head.order {
                    continue;
                }
                let own = positions(&own_start, N);
                let score = |at: i64| {
                    (0..N)
                        .filter(|&k| own[k] != (0, 0))
                        .filter(|&k| song[at as usize + k] == own[k])
                        .count()
                };
                let counted = own.iter().filter(|p| **p != (0, 0)).count();
                let here = score(s.at);
                assert!(here * 100 >= counted * 90, "{}: {here}/{counted}", s.name);
                assert!(here > score(s.at - 1), "{}", s.name);
                assert!(here > score(s.at + 1), "{}", s.name);
                checked += 1;
            }
        }
        assert_eq!(checked, 8);
    }
}
