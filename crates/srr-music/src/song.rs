//! The deterministic music: `sr-audio`'s player, started and polled by the caller.
//! Adapted from the port's `bins/secondreality/src/audio.rs` (`load_player`) and
//! `shell/music.rs` (`MusicStart`, restart table).

use anyhow::{Context, Result};
use sr_audio::{Player, PlayerOptions, Quality, Song};
use sr_engine::music::musplus_from;

/// Output rate, frames a second (stereo).
pub const SAMPLE_RATE: u32 = 48_000;

/// Where and how a part's music starts.
#[derive(Debug, Clone, Copy)]
pub struct Start {
    pub song: &'static str,
    pub order: u8,
    /// Polls run right after `play_song`, with their samples discarded and not counted in
    /// `polls`.
    pub skip: u32,
    /// Polls applied in `new` right after `play_song`.
    pub pre_roll: u32,
    /// Maps polls to the effect tick: `effect_tick = polls - tick_offset`.
    pub tick_offset: i64,
}

/// PLZPART: MUSIC1 from order 62 (port `music_for_part`), 8 pre-rolled polls (spec).
/// `tick_offset` is set so effect tick 0 matches the port's part frame 0, found by trying
/// 0..=20 against the port's measured positions: the four ANCHORS admit 9..=12, but the
/// per-tick CSV (first rows at ticks 10 and 18) leaves exactly 9.
pub const PLZPART_START: Start = Start {
    song: "MUSIC1",
    order: 62,
    skip: 0,
    pre_roll: 8,
    tick_offset: 9,
};

/// GLENZ: MUSIC1 from order 0 (port `music_for_part("glenz")`), no part pre-roll.
/// `tick_offset` found by trying 0..=20 against the port's per-tick CSV (spec section 3).
pub const GLENZ_START: Start = Start {
    song: "MUSIC1",
    order: 0,
    skip: 0,
    pre_roll: 0,
    tick_offset: 1,
};

/// TUNNELI: the demo's block-2 music, where TUNNELI's tick 0 is GLENZ's tick 3313 (spec section
/// 3.1), so MUSIC1 from order 0 with 3,313 silent polls skipped. The port's
/// `music_for_part("tunneli")` (order 0) is not used: that order is unmeasured and TUNNELI reads
/// no cue. `tick_offset` was found by search: 0..=20 against the block-2 anchors.
pub const TUNNELI_START: Start = Start {
    song: "MUSIC1",
    order: 0,
    skip: 3313,
    pre_roll: 0,
    tick_offset: 1,
};

/// A player plus the poll count the effect clock derives from.
pub struct Music {
    player: Player,
    polls: u64,
    tick_offset: i64,
}

impl Music {
    pub fn new(module_bytes: &[u8], start: &Start) -> Result<Music> {
        let song =
            Song::named(start.song).with_context(|| format!("unknown song {}", start.song))?;
        let module = song.decode(module_bytes).context("decoding module")?;
        let options = PlayerOptions {
            quality: Quality::Enhanced,
            ..Default::default()
        };
        let mut player = Player::new(module, options);
        player.play_song(start.order);
        let mut music = Music {
            player,
            polls: 0,
            tick_offset: start.tick_offset,
        };
        let mut scratch = [0i16; 4096];
        for _ in 0..start.skip {
            music.player.poll();
            while music.player.pending_samples() > 0 {
                if music.player.take_samples(&mut scratch) == 0 {
                    break;
                }
            }
        }
        for _ in 0..start.pre_roll {
            music.poll();
        }
        Ok(music)
    }

    pub fn poll(&mut self) {
        self.player.poll();
        self.polls += 1;
    }

    pub fn polls(&self) -> u64 {
        self.polls
    }

    pub fn effect_tick(&self) -> i64 {
        self.polls as i64 - self.tick_offset
    }

    /// The published (order, row).
    pub fn position(&self) -> (u8, u8) {
        let p = self.player.state();
        (p.order, p.row)
    }

    pub fn musplus(&self) -> i32 {
        musplus_from(self.player.zplus(), i32::from(self.player.state().row))
    }

    /// Append every pending sample (interleaved stereo) to `out`.
    pub fn drain(&mut self, out: &mut Vec<i16>) {
        let mut buf = [0i16; 4096];
        while self.player.pending_samples() > 0 {
            let n = self.player.take_samples(&mut buf);
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MUSIC1: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC1.S3M");

    // The port's `--part plzpart --headless --positions` run (measured 2026-11-01) publishes
    // these positions at these part ticks; the remaster's effect tick must line up with them.
    const ANCHORS: [(i64, (u8, u8)); 4] = [
        (10, (62, 1)),
        (975, (63, 56)),
        (2641, (68, 13)),
        (4642, (75, 60)),
    ];

    #[test]
    fn effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC1, &PLZPART_START).unwrap();
        for (tick, pos) in ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    // The port's per-tick CSV: (0,0) through tick 9, (62,1) first at 10, (62,2) first at 18.
    #[test]
    fn the_first_rows_start_on_the_ports_ticks() {
        let mut m = Music::new(MUSIC1, &PLZPART_START).unwrap();
        for (tick, pos) in [(9, (0, 0)), (10, (62, 1)), (17, (62, 1)), (18, (62, 2))] {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_cube_gate_and_exit_read_musplus() {
        let mut m = Music::new(MUSIC1, &PLZPART_START).unwrap();
        while m.effect_tick() < 2641 {
            m.poll();
        }
        assert!(m.musplus() >= 13);
        while m.effect_tick() < 4642 {
            m.poll();
        }
        assert_eq!(m.musplus(), -4);
    }

    // The port's `--part glenz --headless --positions` run (measured 2026-11-02): the published
    // position at these effect ticks; (14,(0,1)) and (18,(0,2)) are the first ticks of a row.
    const GLENZ_ANCHORS: [(i64, (u8, u8)); 10] = [
        (13, (0, 0)),
        (14, (0, 1)),
        (17, (0, 1)),
        (18, (0, 2)),
        (267, (0, 63)),
        (268, (1, 0)),
        (708, (2, 44)),
        (709, (2, 45)),
        (3311, (13, 48)),
        (3312, (13, 49)),
    ];

    #[test]
    fn glenz_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC1, &GLENZ_START).unwrap();
        for (tick, pos) in GLENZ_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_glenz_gate_and_exit_read_musplus() {
        let mut m = Music::new(MUSIC1, &GLENZ_START).unwrap();
        while m.effect_tick() < 708 {
            m.poll();
        }
        assert_eq!(m.musplus(), -20);
        m.poll();
        assert_eq!(m.musplus(), -19); // tick 709: the wait ends
        while m.effect_tick() < 1159 {
            m.poll();
        }
        while m.effect_tick() < 3312 {
            let p = m.musplus();
            assert!(
                !(p < 0 && p > -16),
                "early exit cue {p} at tick {}",
                m.effect_tick()
            );
            m.poll();
        }
        assert_eq!(m.musplus(), -15); // tick 3312: the exit
    }

    // Block 2 (`secondreality --block 2 --headless --positions`, measured 2026-11-02): TUNNELI's
    // tick k is index 3721 + k. The --part glenz CSV agrees at 3313 + k. "first" entries begin a row.
    const TUNNELI_ANCHORS: [(i64, (u8, u8)); 8] = [
        (0, (13, 49)),
        (2, (13, 49)),
        (3, (13, 50)),
        (59, (13, 63)),
        (60, (15, 0)),
        (1057, (18, 54)),
        (1058, (18, 55)),
        (1060, (18, 55)),
    ];

    #[test]
    fn tunneli_effect_ticks_publish_the_demos_positions() {
        let mut m = Music::new(MUSIC1, &TUNNELI_START).unwrap();
        for (tick, pos) in TUNNELI_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_skip_is_silent_and_uncounted() {
        let mut m = Music::new(MUSIC1, &TUNNELI_START).unwrap();
        assert_eq!(m.polls(), 0);
        let mut out = Vec::new();
        m.drain(&mut out);
        assert!(out.is_empty(), "skipped samples leaked: {}", out.len());
    }

    // One enhanced poll yields about 1,370 i16, so compare three whole polls' drains, exactly.
    #[test]
    fn the_skipped_music_is_glenz_continued() {
        let mut a = Music::new(MUSIC1, &TUNNELI_START).unwrap();
        let mut sa = Vec::new();
        for _ in 0..3 {
            a.poll();
            a.drain(&mut sa);
        }
        let fresh = Start {
            skip: 0,
            ..TUNNELI_START
        };
        let mut b = Music::new(MUSIC1, &fresh).unwrap();
        let mut dropped = Vec::new();
        for _ in 0..3313 {
            b.poll();
            dropped.clear();
            b.drain(&mut dropped);
        }
        let mut sb = Vec::new();
        for _ in 0..3 {
            b.poll();
            b.drain(&mut sb); // polls 3,314..=3,316
        }
        assert!(sa.len() > 4000, "three polls drained {}", sa.len());
        assert_eq!(sa, sb);
    }
}
