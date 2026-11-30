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
    /// The shell's exit fade (`MAIN/U2.ASM:935-942`, the port's `Stage::Hold` and
    /// `audio::fade_music(player, 1)`): from the poll of this effect tick on, each poll is
    /// followed by lowering the module's global volume by one, saturating. `None` for every
    /// part but ENDSCRL, the demo's last.
    pub fade_from: Option<i64>,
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
    fade_from: None,
};

/// GLENZ: MUSIC1 from order 0 (port `music_for_part("glenz")`), no part pre-roll.
/// `tick_offset` found by trying 0..=20 against the port's per-tick CSV (spec section 3).
pub const GLENZ_START: Start = Start {
    song: "MUSIC1",
    order: 0,
    skip: 0,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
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
    fade_from: None,
};

/// PANICEND: block 2's music. PANICEND's tick 0 is GLENZ's tick 8362: block index 8770, with
/// GLENZ tick g = block - 408. That held at all 5,049 TUNNELI/TECHNO ticks and all 461 PANICEND
/// and cue-wait ticks. The port's `music_for_part("panicend")` (order 37) is not used: it
/// publishes (0, 0) until tick 13, while the demo has 37:50 at tick 0. `tick_offset` was found
/// by search: 0..=20 against the block-2 anchors, only 1 holds.
pub const PANICEND_START: Start = Start {
    song: "MUSIC1",
    order: 0,
    skip: 8362,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
};

/// TECHNO: MUSIC1 from order 18 (the port's `music_for_part("techno")`). The 255 pre-roll is the
/// port's 253 entry polls plus its two `extra_polls` on ticks 1 and 2, folded together. It
/// overflows the player's ring, as the port's does. `tick_offset` was found by search against the
/// port's per-tick CSV (spec section 3.2). No `skip`: block 2's music is this music shifted by 20
/// ticks (spec section 3.1).
pub const TECHNO_START: Start = Start {
    song: "MUSIC1",
    order: 18,
    skip: 0,
    pre_roll: 255,
    tick_offset: 256,
    fade_from: None,
};

/// MINVBALL: MUSIC1 from order 75 (the port's `music_for_part("minvball")`). The 256 pre-roll is
/// the port's `MUSIC_PRE_ROLL`, fitted to the original's trace (75:61 at the part's tick 0); it
/// overflows the player's ring, as the port's does. `tick_offset` was found by search against the
/// port's per-tick CSV (spec section 3.1). No `skip`: the port's block-3 chain starts the part 3
/// ticks early (A53), so the `--part` alignment is the original's.
pub const MINVBALL_START: Start = Start {
    song: "MUSIC1",
    order: 75,
    skip: 0,
    pre_roll: 256,
    tick_offset: 257,
    fade_from: None,
};

/// 3DSINFLD: MUSIC1 from order 91 (the port's `music_for_part("3dsinfld")`). The 527 pre-roll is
/// the port's `coman::MUSIC_PRE_ROLL`: it leaves the published row at 91:63, and the effect's
/// tick 0 reads 93:0, where `MAIN.C:56`'s gate opens. It overflows the player's ring, as the
/// port's does. `tick_offset` was found by search against the port's per-tick CSV (spec section
/// 3.1). No `skip`: block 3 is the `--part` run shifted by 14,615 ticks (spec section 3.1).
pub const SINFLD_START: Start = Start {
    song: "MUSIC1",
    order: 91,
    skip: 0,
    pre_roll: 527,
    tick_offset: 528,
    fade_from: None,
};

/// LNSZOOM: MUSIC1 from order 45 (the port's `music_for_part("lnszoom")`); the 490 pre-roll is its
/// `MUSIC_PRE_ROLL`. The original's block-3 trace resets `zframe` (the part's `setmframe(0)`) at
/// boot 2452, at 45:59, the `--part` run's tick 0, and the `--part` run follows the trace within
/// +-2 ticks. No `skip`: the port's block-3 chain reaches the part 12-13 ticks late against the
/// music (the full run's seam is +14, a residual A53 does not attribute to the loader), so the
/// `--part` run is the original's alignment (spec section 3.1). `tick_offset` was found by search.
pub const LNSZOOM_START: Start = Start {
    song: "MUSIC1",
    order: 45,
    skip: 0,
    pre_roll: 490,
    tick_offset: 491,
    fade_from: None,
};

/// DDSTARS: MUSIC0 from order 70, the port's `music_for_part("ddstars")` (`SECOND U`'s restart,
/// `MAIN/U2.ASM:889-894`). No pre-roll: the port's `MusicStart::for_part("ddstars", None)` starts
/// the music with frame 0, and `--block U` is identical. `tick_offset` was found by search
/// against the port's per-tick CSV (spec section 3.1). No `skip` (ruling DS1).
pub const DDSTARS_START: Start = Start {
    song: "MUSIC0",
    order: 70,
    skip: 0,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
};

/// U2E: MUSIC0 from order 18, the port's `music_for_part("u2e")`. The 10 pre-polls are
/// `MusicStart::for_part("u2e", Some(418))` (the clock starts at 408). `tick_offset` was found by
/// search against the port's per-tick CSV (spec section 3.2). No `skip`: this is the demo's own
/// `SECOND 4` run exactly (`--block 4`); mid-chain runs land 14 ticks later, which ruling U1
/// accepts.
pub const U2E_START: Start = Start {
    song: "MUSIC0",
    order: 18,
    skip: 0,
    pre_roll: 10,
    tick_offset: 11,
    fade_from: None,
};

/// ALKU: block 1's MUSIC0 from order 0. Block 1's MUSIC0 starts at boot 400 and ALKU's first
/// frame is boot 404, so four polls are skipped (silent, uncounted). In the port,
/// `--part alku` and `--block 1` are the same run through effect tick 5551, ALKU's last;
/// after it the two diverge. `tick_offset` was found by search against the port's per-tick
/// CSV (spec section 3.1).
pub const ALKU_START: Start = Start {
    song: "MUSIC0",
    order: 0,
    skip: 4,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
};

/// U2A: block 1's MUSIC0 from order 0 (`music_for_part("u2a")`, `MAIN/U2.ASM:766-786`). U2A's
/// tick 0 is block-1 boot 5956 and block 1's clock starts at frame 400, so 5,556 polls are skipped
/// silently (as TUNNELI does, ruling T2). `tick_offset` was found by search against the port's
/// `--block 1` per-tick CSV (spec section 3.2). The port's `--part u2a` run is not used: its gate
/// would open at tick 6,586 (ruling UA1).
pub const U2A_START: Start = Start {
    song: "MUSIC0",
    order: 0,
    skip: 5556,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
};

/// PAM: block 1's MUSIC0 continued from U2A. PAM's tick 0 is block-1 boot 7508 = 400 + 7108,
/// and block 1's clock first polls on frame 400, so 7,108 polls are skipped silently; 7108 =
/// U2A's 5556 + its 1,552 ticks, and BEGLOGO's skip is this plus PAM's 377 (ruling PM1). The
/// port's `--part pam` entry is not used (its pictures are 4 ticks later). `tick_offset` was
/// found by search against the `--block 1` per-tick CSV.
pub const PAM_START: Start = Start {
    song: "MUSIC0",
    order: 0,
    skip: 7108,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
};

/// MNTSCRL: MUSIC1 from order 42, block 3's `restartmus` row (`MAIN/U2.ASM:856-863`), the port's
/// `music_for_part("mntscrl")`. The 11 pre-roll is the port's `MUSIC_PRE_ROLL` (boot 419 minus
/// the clock's 408). `tick_offset` was found by search against the port's per-tick CSV (spec
/// section 3.2). No `skip`: the `--part` run is the port's `--block 3` run, which matches the
/// reference's `second3` trace (ruling MS1).
pub const MNTSCRL_START: Start = Start {
    song: "MUSIC1",
    order: 42,
    skip: 0,
    pre_roll: 11,
    tick_offset: 12,
    fade_from: None,
};

/// RAYSCRL: MUSIC1 from order 86, the port's `music_for_part("rayscrl")`. Playing through the
/// `254` marker at order-list entry 87 sets `zplus` bit 1, which the part's init gate
/// (`musplus >= 0`) needs. The 268 pre-roll is the port's `MUSIC_PRE_ROLL`: `play_song(86)`
/// publishes 88:0 on its 269th poll, the part's tick 0; the pre-roll overflows the player's ring,
/// as TECHNO's does (`Music::opening` handles it). `tick_offset` was found by search against the
/// port's per-tick CSV (spec section 3.2). No `skip`: the port's fidelity doc pins the `--part`
/// start to the reference trace, and block 3 is the same music shifted by the gate's wait
/// (ruling RS1).
pub const RAYSCRL_START: Start = Start {
    song: "MUSIC1",
    order: 86,
    skip: 0,
    pre_roll: 268,
    tick_offset: 269,
    fade_from: None,
};

/// BEGLOGO: block 1 plays it over PAM's MUSIC0, first polled at frame 400 and not restarted
/// before GLENZ, so tick 0 (boot 7885) is 7,485 polls in (spec 3.1, ruling BL1); the port's
/// `--part beglogo` (block 2, MUSIC1 from 0) is not used. `tick_offset` found by search against
/// the `--block 1` per-tick CSV.
pub const BEGLOGO_START: Start = Start {
    song: "MUSIC0",
    order: 0,
    skip: 7485,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
};

/// JPLOGO: the port's `music_for_part("jplogo")` and `MUSIC_PRE_ROLL`, fitted to the original's
/// trace; it overflows the ring, as TECHNO's; no skip, the block-3 chain is 11 ticks later
/// (spec 3.3, JL1). `tick_offset` found by search against the `--part jplogo` per-tick CSV.
pub const JPLOGO_START: Start = Start {
    song: "MUSIC1",
    order: 96,
    skip: 0,
    pre_roll: 483,
    tick_offset: 484,
    fade_from: None,
};

/// ENDLOGO: U2E's music continued, its 10 pre-polls plus its 3,899 ticks (blocks 1-4; spec 3.2,
/// EL1); `--part endlogo` (`SECOND 5`) is not used. `tick_offset` found by search against the
/// `--block 4` per-tick CSV.
pub const ENDLOGO_START: Start = Start {
    song: "MUSIC0",
    order: 18,
    skip: 3909,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
};

/// CRED: blocks 1-4 play MUSIC0 on from U2E through ENDLOGO and CRED with no restart, so CRED's
/// tick 0 is ENDLOGO's 608: `skip` = `ENDLOGO_START.skip` + 608 (spec 3.1, ruling CS1). The port's
/// `--part cred` (MUSIC0@26) is not used. `tick_offset` found by search against the `--block 4`
/// per-tick CSV: 0..=20 over all 7,623 CRED ticks leaves exactly 1 (0 and 2 each miss 864).
pub const CRED_START: Start = Start {
    song: "MUSIC0",
    order: 18,
    skip: 4517,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: None,
};

/// ENDSCRL: CRED's chain continued by its 7,623 ticks. The fade is the demo's exit stage, 64
/// ticks from the tick after the `%` line (spec 3.2-3.3, rulings CS1, ES1). `tick_offset` found
/// by search against the `--block 4` per-tick CSV: 0..=20 over ticks 0..=23,051 leaves exactly 1
/// (0 and 2 each miss 2,030).
pub const ENDSCRL_START: Start = Start {
    song: "MUSIC0",
    order: 18,
    skip: 12140,
    pre_roll: 0,
    tick_offset: 1,
    fade_from: Some(22968),
};

/// The frames a pre-rolled `start` leaves pending in [`Music::new`] (0 without a pre-roll, so
/// nothing is decoded): what its own export plays before effect tick 0's poll. A run that starts
/// this song mid-way plays them that much before the song's first part (spec
/// `2026-11-29-demo-sequence-design.md` §8.1).
pub fn lead_frames(module_bytes: &[u8], start: &Start) -> Result<u64> {
    if start.pre_roll == 0 {
        return Ok(0);
    }
    Ok(Music::new(module_bytes, start)?.pending_frames())
}

/// A player plus the poll count the effect clock derives from.
pub struct Music {
    player: Player,
    polls: u64,
    tick_offset: i64,
    fade_from: Option<i64>,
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
            fade_from: start.fade_from,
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
        if self
            .fade_from
            .is_some_and(|from| self.effect_tick() >= from)
        {
            let v = self.player.global_volume();
            self.player.set_global_volume(v.saturating_sub(1));
        }
    }

    /// The module's global volume (64 for MUSIC0 until a fade lowers it).
    pub fn global_volume(&self) -> u8 {
        self.player.global_volume()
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

    /// The song's opening samples, as both the export and Live's first callback hear them: drain
    /// what `new` left pending (the pre-roll's), then poll and drain until `out` holds at least
    /// `target` samples. Draining first matters when the pre-roll overflows the player's ring
    /// (TECHNO): polling first would push out one more poll's worth of the oldest samples.
    /// Stops early on a silent poll.
    pub(crate) fn opening(&mut self, out: &mut Vec<i16>, target: usize) {
        self.drain(out);
        while out.len() < target {
            let before = out.len();
            self.poll();
            self.drain(out);
            if out.len() == before {
                break;
            }
        }
    }

    /// Stereo frames waiting to be taken: right after [`Music::new`], the pre-roll's (its lead).
    pub fn pending_frames(&self) -> u64 {
        self.player.pending_samples() as u64 / 2
    }

    /// Throws away what is pending: right after [`Music::new`], the pre-roll's samples, so the
    /// next samples are effect tick 0's poll's (spec `2026-11-29-demo-sequence-design.md` §8.1).
    pub fn discard_pending(&mut self) {
        let mut scratch = Vec::new();
        self.drain(&mut scratch);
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

    const MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");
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

    // Block 2 (`secondreality --block 2 --headless --positions`, measured 2026-11-02): PANICEND's
    // tick k is index 8770 + k. Each pair is the last tick of a row, then the first of the next.
    const PANICEND_ANCHORS: [(i64, (u8, u8)); 11] = [
        (0, (37, 50)),
        (2, (37, 50)),
        (3, (37, 51)),
        (54, (37, 63)),
        (55, (39, 0)),
        (119, (39, 15)),
        (120, (39, 16)),
        (442, (40, 31)),
        (443, (42, 0)),
        (450, (42, 0)),
        (451, (42, 1)),
    ];

    // One `Music` (8,362 skipped polls are slow in debug): the skip is silent and uncounted, the
    // anchors to tick 120 hold, then the cue wait of `shell/idle.rs` `CueWait` (the part's last
    // call is tick 121; the wait reads musplus from tick 122, until a negative is seen, then
    // while <= 0, ending on the first positive) ends on tick 451 (block 2: 9221); the later
    // anchors are checked on the way.
    #[test]
    fn panicend_publishes_the_demos_positions_and_the_cue_ends_on_tick_451() {
        let mut m = Music::new(MUSIC1, &PANICEND_START).unwrap();
        assert_eq!(m.polls(), 0);
        let mut out = Vec::new();
        m.drain(&mut out);
        assert!(out.is_empty(), "skipped samples leaked: {}", out.len());
        for (tick, pos) in PANICEND_ANCHORS.iter().filter(|a| a.0 <= 120) {
            while m.effect_tick() < *tick {
                m.poll();
            }
            assert_eq!(m.position(), *pos, "at effect tick {tick}");
        }
        while m.effect_tick() < 122 {
            m.poll();
        }
        let mut saw_negative = false;
        let end = loop {
            let t = m.effect_tick();
            if let Some((_, pos)) = PANICEND_ANCHORS.iter().find(|a| a.0 == t && a.0 > 120) {
                assert_eq!(m.position(), *pos, "at effect tick {t}");
            }
            let p = m.musplus();
            if !saw_negative && p < 0 {
                saw_negative = true;
            }
            if saw_negative && p > 0 {
                break t;
            }
            m.poll();
        };
        assert_eq!(end, 451);
    }

    // As `the_skipped_music_is_glenz_continued`: three polls drained after the 8,362-poll skip
    // equal a fresh `skip: 0` run's polls 8,363..=8,365, exactly.
    #[test]
    fn the_panicend_music_is_glenz_continued() {
        let mut a = Music::new(MUSIC1, &PANICEND_START).unwrap();
        let mut sa = Vec::new();
        for _ in 0..3 {
            a.poll();
            a.drain(&mut sa);
        }
        let fresh = Start {
            skip: 0,
            ..PANICEND_START
        };
        let mut b = Music::new(MUSIC1, &fresh).unwrap();
        let mut dropped = Vec::new();
        for _ in 0..8362 {
            b.poll();
            dropped.clear();
            b.drain(&mut dropped);
        }
        let mut sb = Vec::new();
        for _ in 0..3 {
            b.poll();
            b.drain(&mut sb);
        }
        assert!(sa.len() > 4000, "three polls drained {}", sa.len());
        assert_eq!(sa, sb);
    }

    // The port's `--part techno --headless --positions` run (measured 2026-11-02): the published
    // position at these effect ticks. Each pair is the last tick of a row, then the first of the
    // next.
    const TECHNO_ANCHORS: [(i64, (u8, u8)); 14] = [
        (4, (18, 61)),
        (5, (18, 62)),
        (12, (18, 63)),
        (13, (20, 0)),
        (1294, (24, 60)),
        (1295, (24, 61)),
        (1302, (24, 62)),
        (1303, (24, 63)),
        (1463, (28, 6)),
        (1464, (28, 7)),
        (3444, (35, 48)),
        (3445, (35, 49)),
        (3965, (37, 49)),
        (3966, (37, 50)),
    ];

    #[test]
    fn techno_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC1, &TECHNO_START).unwrap();
        for (tick, pos) in TECHNO_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_techno_gates_read_musplus() {
        let mut m = Music::new(MUSIC1, &TECHNO_START).unwrap();
        while m.effect_tick() < 1294 {
            m.poll();
        }
        assert_eq!(m.musplus(), -4);
        m.poll();
        assert_eq!(m.musplus(), -3); // tick 1295: KOE.C:275's wait ends
        while m.effect_tick() < 3548 {
            m.poll();
        }
        while m.effect_tick() <= 3966 {
            let p = m.musplus();
            assert!(
                !(p > -6 && p < 16),
                "final wait would end early ({p}) at {}",
                m.effect_tick()
            );
            m.poll();
        }
    }

    // The first ticks of rows with row & 7 == 7 between the second gate and the troll: the wipe
    // beats and the bars' BEATS (spec sections 4.4, 4.5).
    #[test]
    fn the_beats_are_the_rows_ending_in_seven() {
        let mut m = Music::new(MUSIC1, &TECHNO_START).unwrap();
        while m.effect_tick() < 1294 {
            m.poll();
        }
        let mut last = m.position();
        let mut beats = Vec::new();
        while m.effect_tick() < 3395 {
            m.poll();
            let p = m.position();
            if p != last && p.1 & 7 == 7 {
                beats.push(m.effect_tick());
            }
            last = p;
        }
        let mut want = vec![1303, 1335, 1367, 1400, 1432];
        want.extend([
            1464, 1497, 1529, 1561, 1594, 1626, 1658, 1691, 1723, 1755, 1788, 1820, 1852, 1885,
            1917, 1949, 1982, 2014, 2046, 2079, 2111, 2143, 2176, 2208, 2240, 2273, 2305, 2337,
            2370, 2402, 2434, 2467, 2499, 2531, 2564, 2596, 2629, 2661, 2693, 2726, 2758, 2790,
            2823, 2855, 2887, 2920, 2952, 2984, 3017, 3049, 3081, 3114, 3146, 3178, 3211, 3243,
            3275, 3308, 3340, 3372,
        ]);
        assert_eq!(beats, want);
    }

    // The 255-poll pre-roll overflows the player's ring, as the port's does: the newest samples
    // are kept, the oldest dropped.
    #[test]
    fn the_pre_roll_overflows_the_ring_as_the_port() {
        let mut a = Music::new(MUSIC1, &TECHNO_START).unwrap();
        let mut sa = Vec::new();
        a.drain(&mut sa);
        let cap = a.player.ring_capacity();
        assert_eq!(cap, 19_660);
        assert_eq!(sa.len(), cap);

        // The reference: polled 255 times, drained after every poll, all samples kept.
        let mut c = Music::new(
            MUSIC1,
            &Start {
                pre_roll: 0,
                ..TECHNO_START
            },
        )
        .unwrap();
        let mut hist = Vec::new();
        for _ in 0..255 {
            c.poll();
            c.drain(&mut hist);
        }
        assert_eq!(sa, hist[hist.len() - cap..]);

        a.poll();
        c.poll();
        let (mut na, mut nc) = (Vec::new(), Vec::new());
        a.drain(&mut na);
        c.drain(&mut nc);
        assert!(!na.is_empty());
        assert_eq!(na, nc);
    }

    // The port's `--part minvball --headless --positions` run (measured 2026-11-02): the published
    // position at these effect ticks. Each pair is the last tick of a row, then the first of the
    // next.
    const MINVBALL_ANCHORS: [(i64, (u8, u8)); 11] = [
        (0, (75, 61)),
        (3, (75, 61)),
        (4, (75, 62)),
        (11, (75, 63)),
        (12, (77, 0)),
        (270, (77, 63)),
        (271, (78, 0)),
        (2340, (85, 63)),
        (2341, (86, 0)),
        (2578, (86, 58)),
        (2579, (86, 59)),
    ];

    #[test]
    fn minvball_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC1, &MINVBALL_START).unwrap();
        for (tick, pos) in MINVBALL_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_minvball_cue_never_fires_before_the_cap() {
        let mut m = Music::new(MUSIC1, &MINVBALL_START).unwrap();
        while m.effect_tick() < 0 {
            m.poll();
        }
        assert_eq!(m.musplus(), -3); // tick 0: the trace's 75:61, zplus 1
        while m.effect_tick() < 130 {
            m.poll();
        }
        while m.effect_tick() <= 2579 {
            let p = m.musplus();
            assert!(
                !(p > -4 && p < 0),
                "MAIN.C:194 would break ({p}) at {}",
                m.effect_tick()
            );
            m.poll();
        }
    }

    #[test]
    fn the_minvball_pre_roll_fills_the_ring() {
        let mut m = Music::new(MUSIC1, &MINVBALL_START).unwrap();
        let mut s = Vec::new();
        m.drain(&mut s);
        assert_eq!(s.len(), m.player.ring_capacity());
    }

    // The port's `--part 3dsinfld --headless --positions` run (measured 2026-11-02): the published
    // position at these effect ticks. Each pair is the last tick of a row, then the first of the next.
    const SINFLD_ANCHORS: [(i64, (u8, u8)); 14] = [
        (-1, (91, 63)),
        (0, (93, 0)),
        (7, (93, 0)),
        (8, (93, 1)),
        (516, (93, 63)),
        (517, (94, 0)),
        (1034, (94, 63)),
        (1035, (95, 0)),
        (1551, (95, 63)),
        (1552, (96, 0)),
        (1834, (96, 34)),
        (1835, (96, 35)),
        (2012, (96, 56)),
        (2013, (96, 57)),
    ];

    #[test]
    fn sinfld_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC1, &SINFLD_START).unwrap();
        for (tick, pos) in SINFLD_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_sinfld_gate_sink_and_break_read_musplus() {
        let mut m = Music::new(MUSIC1, &SINFLD_START).unwrap();
        assert_eq!(m.effect_tick(), -1);
        assert_eq!(m.musplus(), -1); // the gate is still shut
        m.poll();
        assert_eq!(m.musplus(), 0); // tick 0: MAIN.C:56 passes
        while m.effect_tick() < 1835 {
            let p = m.musplus();
            assert!(
                !(p > -30 && p < 0),
                "early sink cue {p} at {}",
                m.effect_tick()
            );
            m.poll();
        }
        assert_eq!(m.musplus(), -29); // tick 1835: 96:35, the sink's cue
        while m.effect_tick() < 2013 {
            let p = m.musplus();
            assert!(!(p > -8 && p < 0), "early break {p} at {}", m.effect_tick());
            m.poll();
        }
        assert_eq!(m.musplus(), -7); // tick 2013: 96:57; the render at 2014 breaks
    }

    #[test]
    fn the_sinfld_pre_roll_fills_the_ring() {
        let mut m = Music::new(MUSIC1, &SINFLD_START).unwrap();
        let mut s = Vec::new();
        m.drain(&mut s);
        assert_eq!(s.len(), m.player.ring_capacity());
    }

    // The port's `--part ddstars --headless --positions` run (measured 2026-11-02; `--block U` is
    // identical): the published position at these effect ticks. Each pair is the last tick of a
    // row, then the first of the next.
    const DDSTARS_ANCHORS: [(i64, (u8, u8)); 10] = [
        (20, (0, 0)),
        (21, (70, 1)),
        (32, (70, 1)),
        (33, (70, 2)),
        (756, (70, 63)),
        (757, (71, 0)),
        (3488, (74, 41)),
        (3489, (75, 0)),
        (5169, (77, 63)),
        (5170, (25, 0)),
    ];

    #[test]
    fn ddstars_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC0, &DDSTARS_START).unwrap();
        for (tick, pos) in DDSTARS_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn ddstars_orders_start_on_the_ports_ticks() {
        // First tick of orders 72, 73, 74, 76, 77.
        let mut m = Music::new(MUSIC0, &DDSTARS_START).unwrap();
        for (tick, order) in [(1504, 72), (2251, 73), (2999, 74), (4050, 76), (4610, 77)] {
            while m.effect_tick() < tick - 1 {
                m.poll();
            }
            assert_eq!(m.position().0, order - 1, "before {tick}");
            m.poll();
            assert_eq!(m.position(), (order, 0), "at {tick}");
        }
    }

    // The port's `--part lnszoom --headless --positions` run (measured 2026-11-02). Each pair is the
    // last tick of a row, then the first of the next. Order 46 is skipped by the song's order list.
    const LNSZOOM_ANCHORS: [(i64, (u8, u8)); 8] = [
        (4, (45, 59)),
        (5, (45, 60)),
        (36, (45, 63)),
        (37, (47, 0)),
        (472, (48, 43)),
        (473, (48, 44)),
        (3193, (60, 44)),
        (3194, (60, 45)),
    ];

    #[test]
    fn lnszoom_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC1, &LNSZOOM_START).unwrap();
        for (tick, pos) in LNSZOOM_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_lnszoom_gates_read_musplus() {
        let mut m = Music::new(MUSIC1, &LNSZOOM_START).unwrap();
        while m.effect_tick() < 0 {
            m.poll();
        }
        assert_eq!(m.musplus(), -5); // MAIN.C:104's `< -6` wait passes at once
        while m.effect_tick() < 472 {
            m.poll();
        }
        assert!(m.musplus() < -20, "{}", m.musplus());
        m.poll();
        assert_eq!(m.musplus(), -20); // tick 473: MAIN.C:380's wait ends
        while m.effect_tick() < 1196 {
            m.poll();
        }
        while m.effect_tick() <= 3195 {
            assert!(
                m.musplus() <= -4,
                "MAIN.C:213's break would fire at {}",
                m.effect_tick()
            );
            m.poll();
        }
    }

    #[test]
    fn the_lnszoom_pre_roll_overflows_the_ring() {
        let mut m = Music::new(MUSIC1, &LNSZOOM_START).unwrap();
        let mut out = Vec::new();
        m.drain(&mut out);
        assert_eq!(out.len(), m.player.ring_capacity());
    }

    // The port's `--part u2e --headless --positions` run (measured 2026-11-02), boot - 418: the
    // published position at these effect ticks; each pair is the last tick of a row, then the
    // first of the next.
    const U2E_ANCHORS: [(i64, (u8, u8)); 13] = [
        (7, (0, 0)),
        (8, (18, 1)),
        (16, (18, 1)),
        (17, (18, 2)),
        (279, (18, 31)),
        (280, (19, 0)),
        (839, (19, 63)),
        (840, (20, 0)),
        (3712, (24, 63)),
        (3713, (25, 0)),
        (3895, (25, 20)),
        (3896, (25, 21)),
        (3898, (25, 21)),
    ];

    #[test]
    fn u2e_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC0, &U2E_START).unwrap();
        for (tick, pos) in U2E_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_u2e_gate_opens_on_tick_280() {
        let mut m = Music::new(MUSIC0, &U2E_START).unwrap();
        while m.effect_tick() < 280 {
            assert!(m.position().0 <= 18, "early gate at {}", m.effect_tick());
            m.poll();
        }
        assert_eq!(m.position(), (19, 0));
    }

    // The port's `--part alku --headless --positions` run (measured 2026-11-02; identical to
    // `--block 1` through t = 5551): the published position at these effect ticks (t = boot - 404). Pairs are the
    // last tick of a row, then the first of the next.
    const ALKU_ANCHORS: [(i64, (u8, u8)); 18] = [
        (0, (0, 0)),
        (13, (0, 0)),
        (14, (0, 1)),
        (1134, (2, 0)),
        (1135, (2, 1)),
        (1695, (3, 0)),
        (1696, (3, 1)),
        (2115, (3, 48)),
        (2116, (3, 49)),
        (2667, (4, 47)),
        (2668, (4, 48)),
        (3227, (5, 47)),
        (3228, (5, 48)),
        (4909, (8, 47)),
        (4910, (8, 48)),
        (5548, (9, 56)),
        (5549, (9, 57)),
        (5551, (9, 57)),
    ];

    #[test]
    fn alku_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC0, &ALKU_START).unwrap();
        for (tick, pos) in ALKU_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn alkus_skip_is_silent() {
        let mut m = Music::new(MUSIC0, &ALKU_START).unwrap();
        assert_eq!(m.polls(), 0);
        let mut out = Vec::new();
        m.drain(&mut out);
        assert!(out.is_empty(), "skipped samples leaked: {}", out.len());
    }

    // The port's `--block 1 --headless --positions` run (measured 2026-11-02), boot - 5956: the
    // published position at these effect ticks; the entries marked first are a row's first tick.
    const U2A_ANCHORS: [(i64, (u8, u8)); 12] = [
        (0, (9, 57)),
        (5, (9, 57)),
        (6, (9, 58)), // first
        (618, (10, 63)),
        (619, (11, 0)), // first
        (1029, (11, 46)),
        (1030, (11, 47)), // first
        (1178, (11, 63)),
        (1179, (12, 0)), // first
        (1546, (12, 41)),
        (1547, (12, 42)), // first
        (1551, (12, 42)),
    ];

    #[test]
    fn u2a_effect_ticks_publish_the_demos_positions() {
        let mut m = Music::new(MUSIC0, &U2A_START).unwrap();
        for (tick, pos) in U2A_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_u2a_gate_opens_on_tick_1030() {
        let mut m = Music::new(MUSIC0, &U2A_START).unwrap();
        while m.effect_tick() < 1030 {
            let (order, row) = m.position();
            assert!(
                !(order > 10 && row > 46),
                "early gate at {}",
                m.effect_tick()
            );
            m.poll();
        }
        assert_eq!(m.position(), (11, 47));
    }

    #[test]
    fn the_u2a_skip_is_silent() {
        let mut m = Music::new(MUSIC0, &U2A_START).unwrap();
        assert_eq!(m.polls(), 0);
        let mut out = Vec::new();
        m.drain(&mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn u2a_continues_alkus_music() {
        assert_eq!(U2A_START.skip, ALKU_START.skip + 5552);
    }

    // The port's `--part mntscrl --headless --positions` run (measured 2026-11-02): the published
    // position at these effect ticks. Each pair is the last tick of a row, then the first of the next.
    const MNTSCRL_ANCHORS: [(i64, (u8, u8)); 10] = [
        (6, (0, 0)),
        (7, (42, 1)),
        (78, (42, 9)),
        (79, (42, 10)),
        (135, (42, 16)),
        (136, (42, 17)),
        (1978, (45, 52)),
        (1979, (45, 53)),
        (2043, (45, 60)),
        (2044, (45, 61)),
    ];

    #[test]
    fn mntscrl_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC1, &MNTSCRL_START).unwrap();
        for (tick, pos) in MNTSCRL_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_mntscrl_cue_fires_first_at_1979() {
        let mut m = Music::new(MUSIC1, &MNTSCRL_START).unwrap();
        while m.effect_tick() < 263 {
            m.poll();
        }
        while m.effect_tick() < 1979 {
            assert_ne!(
                m.musplus(),
                -11,
                "READ2.PAS:200 would fire at {}",
                m.effect_tick()
            );
            m.poll();
        }
        assert_eq!(m.musplus(), -11);
    }

    // The port's `--part rayscrl --headless --positions` run (measured 2026-11-02): the published
    // position at these effect ticks. Each pair is the last tick of a row, then the first of the
    // next.
    const RAYSCRL_ANCHORS: [(i64, (u8, u8)); 11] = [
        (0, (88, 0)),
        (7, (88, 0)),
        (8, (88, 1)),
        (646, (89, 15)),
        (647, (89, 16)),
        (1980, (91, 52)),
        (1981, (91, 53)),
        (1988, (91, 53)),
        (1989, (91, 54)),
        (2045, (91, 60)),
        (2046, (91, 61)),
    ];

    #[test]
    fn rayscrl_effect_ticks_publish_the_ports_positions() {
        let mut m = Music::new(MUSIC1, &RAYSCRL_START).unwrap();
        for (tick, pos) in RAYSCRL_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_rayscrl_gates_read_musplus() {
        let mut m = Music::new(MUSIC1, &RAYSCRL_START).unwrap();
        while m.effect_tick() < 0 {
            m.poll();
        }
        for t in 0..=6 {
            while m.effect_tick() < t {
                m.poll();
            }
            assert!(m.musplus() >= 0, "DEMO.PAS:98-104 init gate at {t}");
        }
        let mut run = 0;
        while m.effect_tick() < 1981 {
            if m.effect_tick() >= 654 {
                run = if m.musplus() == -11 { run + 1 } else { 0 };
                assert!(run < 7, "the cue would fire early at {}", m.effect_tick());
            }
            m.poll();
        }
        for t in 1981..=1988 {
            while m.effect_tick() < t {
                m.poll();
            }
            assert_eq!(m.musplus(), -11, "at {t}");
        }
    }

    #[test]
    fn the_rayscrl_pre_roll_fills_the_ring() {
        let mut m = Music::new(MUSIC1, &RAYSCRL_START).unwrap();
        let mut s = Vec::new();
        m.drain(&mut s);
        assert_eq!(s.len(), m.player.ring_capacity());
    }

    // `--block 1 --headless --positions` run (measured 2026-11-02): PAM tick = boot - 7508.
    const PAM_ANCHORS: [(i64, (u8, u8)); 12] = [
        (0, (12, 42)),
        (3, (12, 42)),
        (4, (12, 43)),
        (187, (12, 63)),
        (188, (13, 0)),
        (195, (13, 0)),
        (196, (13, 1)),
        (204, (13, 1)),
        (205, (13, 2)),
        (370, (13, 20)),
        (371, (13, 21)),
        (376, (13, 21)),
    ];

    #[test]
    fn pam_effect_ticks_publish_the_demos_positions() {
        check_logo(MUSIC0, &PAM_START, &PAM_ANCHORS);
    }

    #[test]
    fn the_pam_gate_opens_on_tick_196() {
        let mut m = Music::new(MUSIC0, &PAM_START).unwrap();
        while m.effect_tick() < 196 {
            let (order, row) = m.position();
            assert!(
                !(order == 13 && row >= 1) && order <= 13,
                "early gate at {}",
                m.effect_tick()
            );
            m.poll();
        }
        assert_eq!(m.position(), (13, 1));
    }

    #[test]
    fn the_pam_skip_is_silent() {
        let mut m = Music::new(MUSIC0, &PAM_START).unwrap();
        assert_eq!(m.polls(), 0);
        let mut out = Vec::new();
        m.drain(&mut out);
        assert!(out.is_empty());
    }

    /// Block 1's skips chain with no gap and no overlap: U2A 5556 + its 1552 ticks = PAM 7108,
    /// and PAM 7108 + its 377 ticks = BEGLOGO 7485.
    #[test]
    fn block_ones_skips_chain() {
        const U2A_TICKS: u32 = 1552;
        const PAM_TICKS: u32 = 377;
        assert_eq!(PAM_START.skip, U2A_START.skip + U2A_TICKS);
        assert_eq!(BEGLOGO_START.skip, PAM_START.skip + PAM_TICKS);
        assert_eq!(PAM_START.tick_offset, U2A_START.tick_offset);
    }

    // `--block 1` positions (measured 2026-11-02): BEGLOGO tick = boot - 7885.
    const BEGLOGO_ANCHORS: [(i64, (u8, u8)); 9] = [
        (2, (13, 21)),
        (3, (13, 22)),
        (11, (13, 22)),
        (12, (13, 23)),
        (125, (13, 35)),
        (126, (14, 0)),
        (169, (14, 4)),
        (170, (14, 5)),
        (171, (14, 5)),
    ];
    // `--part jplogo` positions: the frame index.
    const JPLOGO_ANCHORS: [(i64, (u8, u8)); 13] = [
        (2, (96, 58)),
        (3, (96, 59)),
        (43, (96, 63)),
        (44, (98, 0)),
        (75, (98, 3)),
        (76, (98, 4)),
        (431, (98, 47)),
        (432, (98, 48)),
        (602, (98, 48)),
        (603, (98, 49)),
        (773, (98, 49)),
        (774, (98, 50)),
        (784, (98, 50)),
    ];
    // `--block 4` positions: ENDLOGO tick = boot - 4317 (`--block 3` agrees from 21331).
    const ENDLOGO_ANCHORS: [(i64, (u8, u8)); 11] = [
        (5, (25, 21)),
        (6, (25, 22)),
        (14, (25, 22)),
        (15, (25, 23)),
        (373, (25, 63)),
        (374, (26, 0)),
        (539, (26, 48)),
        (540, (26, 49)),
        (601, (26, 55)),
        (602, (26, 56)),
        (607, (26, 56)),
    ];

    fn check_logo(module: &[u8], start: &Start, anchors: &[(i64, (u8, u8))]) {
        let mut m = Music::new(module, start).unwrap();
        for &(tick, pos) in anchors {
            while m.effect_tick() < tick {
                m.poll();
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn beglogo_ticks_publish_block_ones_positions() {
        check_logo(MUSIC0, &BEGLOGO_START, &BEGLOGO_ANCHORS);
    }

    #[test]
    fn jplogo_ticks_publish_the_ports_positions() {
        check_logo(MUSIC1, &JPLOGO_START, &JPLOGO_ANCHORS);
    }

    #[test]
    fn endlogo_ticks_publish_block_fours_positions() {
        check_logo(MUSIC0, &ENDLOGO_START, &ENDLOGO_ANCHORS);
    }

    #[test]
    fn the_endlogo_cue_is_musplus_minus_fifteen_at_540() {
        let mut m = Music::new(MUSIC0, &ENDLOGO_START).unwrap();
        while m.effect_tick() < 539 {
            assert!(m.musplus() <= -16, "gate would open at {}", m.effect_tick());
            m.poll();
        }
        assert_eq!(m.musplus(), -16);
        m.poll();
        assert_eq!(m.musplus(), -15);
    }

    #[test]
    fn the_jplogo_gate_is_open_before_doit() {
        let mut m = Music::new(MUSIC1, &JPLOGO_START).unwrap();
        while m.effect_tick() < 75 {
            m.poll();
        }
        assert_eq!(m.musplus(), 3);
        m.poll();
        assert_eq!(m.musplus(), 4); // tick 76; doit's first tick is 85
    }

    #[test]
    fn the_jplogo_pre_roll_fills_the_ring() {
        let mut m = Music::new(MUSIC1, &JPLOGO_START).unwrap();
        let mut s = Vec::new();
        m.drain(&mut s);
        assert_eq!(s.len(), m.player.ring_capacity());
    }

    // `--block 4` positions (measured 2026-11-02): CRED tick = boot - 4925, ENDSCRL tick =
    // boot - 12548.
    const CRED_ANCHORS: [(i64, (u8, u8)); 13] = [
        (1, (26, 56)),
        (2, (26, 57)),
        (45, (26, 61)),
        (46, (28, 0)),
        (606, (28, 63)),
        (607, (29, 0)),
        (3969, (34, 63)),
        (3970, (35, 0)),
        (7390, (42, 63)),
        (7391, (43, 0)),
        (7617, (43, 25)),
        (7618, (43, 26)),
        (7622, (43, 26)),
    ];
    const ENDSCRL_ANCHORS: [(i64, (u8, u8)); 13] = [
        (3, (43, 26)),
        (4, (43, 27)),
        (327, (43, 63)),
        (328, (44, 0)),
        (13320, (63, 63)),
        (13321, (33, 0)),
        (22906, (47, 63)),
        (22907, (48, 0)),
        (22959, (48, 2)),
        (22960, (48, 3)),
        (23046, (48, 7)),
        (23047, (48, 8)),
        (23051, (48, 8)),
    ];

    #[test]
    fn cred_ticks_publish_block_fours_positions() {
        check_logo(MUSIC0, &CRED_START, &CRED_ANCHORS);
    }

    /// Block 4's skips chain: ENDLOGO's 608 ticks, then CRED's 7,623, on one tick numbering.
    #[test]
    fn block_fours_skips_chain() {
        assert_eq!(CRED_START.skip, ENDLOGO_START.skip + 608);
        assert_eq!(ENDSCRL_START.skip, CRED_START.skip + 7623);
        assert_eq!(CRED_START.tick_offset, ENDLOGO_START.tick_offset);
        assert_eq!(ENDSCRL_START.tick_offset, CRED_START.tick_offset);
    }

    #[test]
    fn endscrl_ticks_publish_block_fours_positions_and_fade_out() {
        // One Music for all of it: the skip is 12,140 polls.
        let mut m = Music::new(MUSIC0, &ENDSCRL_START).unwrap();
        for &(tick, pos) in &ENDSCRL_ANCHORS {
            while m.effect_tick() < tick {
                m.poll();
                match m.effect_tick() {
                    t if t < 22968 => assert_eq!(m.global_volume(), 64, "tick {t}"),
                    t if t < 23032 => {
                        assert_eq!(m.global_volume(), (64 - (t - 22967)) as u8, "tick {t}")
                    }
                    t => assert_eq!(m.global_volume(), 0, "tick {t}"),
                }
            }
            assert_eq!(m.position(), pos, "at effect tick {tick}");
        }
    }

    #[test]
    fn the_exit_fade_is_silent_from_tick_23032() {
        let mut m = Music::new(MUSIC0, &ENDSCRL_START).unwrap();
        let mut out = Vec::new();
        while m.effect_tick() < 23031 {
            m.poll();
        }
        m.drain(&mut out);
        out.clear();
        while m.effect_tick() < 23051 {
            m.poll();
            m.drain(&mut out);
        }
        assert!(!out.is_empty() && out.iter().all(|s| *s == 0));
    }

    #[test]
    fn only_endscrl_fades() {
        for s in [
            PLZPART_START,
            GLENZ_START,
            TUNNELI_START,
            PANICEND_START,
            TECHNO_START,
            MINVBALL_START,
            SINFLD_START,
            LNSZOOM_START,
            DDSTARS_START,
            U2E_START,
            ALKU_START,
            U2A_START,
            PAM_START,
            MNTSCRL_START,
            RAYSCRL_START,
            BEGLOGO_START,
            JPLOGO_START,
            ENDLOGO_START,
            CRED_START,
        ] {
            assert_eq!(s.fade_from, None, "{} order {}", s.song, s.order);
        }
        assert_eq!(ENDSCRL_START.fade_from, Some(22968));
    }

    /// A pre-rolled start's lead is what its pre-roll left pending, the frames of its polls
    /// (capped by the player's ring); without a pre-roll there is none. Discarding it leaves the
    /// song on its effect tick 0's poll: what follows is the opening's samples after the lead.
    #[test]
    fn the_lead_is_the_pre_rolls_pending_frames() {
        assert_eq!(lead_frames(MUSIC0, &ENDLOGO_START).unwrap(), 0);
        assert_eq!(lead_frames(MUSIC0, &ALKU_START).unwrap(), 0);
        let u2e = lead_frames(MUSIC0, &U2E_START).unwrap();
        // Ten polls at 48,000 / 70.086 frames each.
        assert!((6840..=6860).contains(&u2e), "{u2e}");
        let techno = lead_frames(MUSIC1, &TECHNO_START).unwrap();
        assert!(
            techno > 0 && techno < 255 * 684,
            "{techno}: the ring caps it"
        );
        for (module, start, lead) in [(MUSIC0, U2E_START, u2e), (MUSIC1, TECHNO_START, techno)] {
            let mut whole = Vec::new();
            Music::new(module, &start)
                .unwrap()
                .opening(&mut whole, 2 * lead as usize + 20_000);
            let mut m = Music::new(module, &start).unwrap();
            assert_eq!(m.pending_frames(), lead);
            m.discard_pending();
            assert_eq!(m.pending_frames(), 0);
            assert_eq!(m.effect_tick(), -1);
            let mut rest = Vec::new();
            m.opening(&mut rest, 20_000);
            let n = rest.len().min(whole.len() - 2 * lead as usize);
            assert!(n >= 20_000);
            assert_eq!(&rest[..n], &whole[2 * lead as usize..][..n]);
        }
    }
}
