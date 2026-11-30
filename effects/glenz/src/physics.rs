//! The main loop's state, replayed once in the source's 16-bit arithmetic
//! (spec §4.4 "State replay", §4.5 "The low palette, by frame").
//!
//! Adapted from the port's `bins/secondreality/src/parts/glenz/mod.rs`
//! (`MainState::step`, `fade_pal`, `rebuilt_backpal`; `MAIN.C:417-591`). The
//! source's `int`s are 16-bit: every field is `i16`, products are `imul`'s
//! low word (`wrapping_mul`) and divisions `cwd; idiv`'s truncation
//! (`wrapping_div`). Only `−yposa·boingm` wraps in the
//! shipped run (F 667–669), but the arithmetic stays 16-bit throughout. The
//! frame-765..789 band clear's buffer writes are dropped: the erase is a row
//! the renderer derives from the frame.

use srr_core::SIN1024;

/// One main-loop frame's state after its body (`MAIN.C:417-591`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainFrame {
    pub ypos: i16,
    pub yposa: i16,
    pub jello: i16,
    pub xscale: i16,
    pub yscale: i16,
    pub zscale: i16,
    pub bscale: i16,
    pub oxp: i16,
    pub oyp: i16,
    pub ozp: i16,
    pub oxb: i16,
    pub oyb: i16,
    pub ozb: i16,
    /// `_lightshift`: 9, or 10 once `bscale` overtakes `xscale`.
    pub lightshift: i16,
    /// `pal`: the low palette entries 0..15 after the frame's body.
    pub pal: [[u8; 3]; 16],
    /// `backpal`: `FC.UH`'s entries 0..15, rebuilt red at frames 786..789.
    pub backpal: [[u8; 3]; 16],
}

/// The last frame the replay keeps.
pub const LAST_FRAME: usize = 2200;

/// Replay the main loop for frames 1..=2200 from `backpal` (`FC.UH`'s
/// entries 0..15). Entry `F` is the state after frame `F`'s body; entry 0 is
/// the initial state (`MAIN.C:273-287`).
pub fn replay(backpal: [[u8; 3]; 16]) -> Vec<MainFrame> {
    let mut state = MainState::new(backpal);
    let mut frames = Vec::with_capacity(LAST_FRAME + 1);
    frames.push(state.snapshot());
    for _ in 1..=LAST_FRAME {
        state.step();
        frames.push(state.snapshot());
    }
    frames
}

/// `sin1024[(a*n) & 1023]` with the 16-bit product's low word (`MAIN.C:456`).
fn sin1024(a: i16, n: i16) -> i16 {
    SIN1024[(a.wrapping_mul(n) as u16 & 1023) as usize]
}

/// The port's `MainState`, without its buffers.
struct MainState {
    frame: i16,
    ypos: i16,
    yposa: i16,
    jello: i16,
    jelloa: i16,
    boingm: i16,
    boingd: i16,
    xscale: i16,
    yscale: i16,
    zscale: i16,
    bscale: i16,
    oxp: i16,
    oyp: i16,
    ozp: i16,
    oxb: i16,
    oyb: i16,
    ozb: i16,
    pal: [[u8; 3]; 16],
    backpal: [[u8; 3]; 16],
    lightshift: i16,
}

impl MainState {
    /// `MAIN.C:273-287`, with `pal = backpal` (`dis_partstart`'s copy).
    fn new(backpal: [[u8; 3]; 16]) -> MainState {
        MainState {
            frame: 0,
            ypos: -9000,
            yposa: 0,
            jello: 0,
            jelloa: 0,
            boingm: 6,
            boingd: 7,
            xscale: 120,
            yscale: 120,
            zscale: 120,
            bscale: 0,
            oxp: 0,
            oyp: 0,
            ozp: 0,
            oxb: 0,
            oyb: 0,
            ozb: 0,
            pal: backpal,
            backpal,
            lightshift: 9,
        }
    }

    fn snapshot(&self) -> MainFrame {
        MainFrame {
            ypos: self.ypos,
            yposa: self.yposa,
            jello: self.jello,
            xscale: self.xscale,
            yscale: self.yscale,
            zscale: self.zscale,
            bscale: self.bscale,
            oxp: self.oxp,
            oyp: self.oyp,
            ozp: self.ozp,
            oxb: self.oxb,
            oyb: self.oyb,
            ozb: self.ozb,
            lightshift: self.lightshift,
            pal: self.pal,
            backpal: self.backpal,
        }
    }

    /// One body of `MAIN.C:417-591`. The rotations are the closed forms
    /// `rx = 32F`, `ry = 7F`, `rz = 0` (`geometry`), so they are not kept.
    fn step(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        let frame = self.frame;

        if frame > 900 {
            // `MAIN.C:454-478`.
            let a = frame.wrapping_sub(900);
            let b = if a > 50 { 50 } else { a };
            self.oxp = sin1024(a, 3).wrapping_mul(b).wrapping_div(10);
            self.oyp = sin1024(a, 5).wrapping_mul(b).wrapping_div(10);
            let half = sin1024(a, 4).wrapping_div(2);
            self.ozp = half.wrapping_add(128).wrapping_mul(b).wrapping_div(16);
            if frame > 1800 {
                // The three `(long)` products (`:459-466`).
                let mut a2 = frame.wrapping_sub(1800).wrapping_add(64);
                if a2 > 1024 {
                    a2 = 1024;
                }
                let scale = i32::from(a2);
                self.oxb = (i32::from(sin1024(a2, 6).wrapping_neg()) * scale / 40) as i16;
                self.oyb = (i32::from(sin1024(a2, 7).wrapping_neg()) * scale / 40) as i16;
                self.ozb = (i32::from(sin1024(a2, 8).wrapping_add(128)) * scale / 40) as i16;
            } else {
                self.oxb = sin1024(a, 6).wrapping_neg();
                self.oyb = sin1024(a, 7).wrapping_neg();
                self.ozb = sin1024(a, 8).wrapping_add(128);
            }
            // `b=1800-frame; if(b<0) { if(b<-99) b=-99; oyp-=b*b/2; }`.
            let mut b2 = 1800i16.wrapping_sub(frame);
            if b2 < 0 {
                if b2 < -99 {
                    b2 = -99;
                }
                self.oyp = self.oyp.wrapping_sub(b2.wrapping_mul(b2).wrapping_div(2));
            }
        }

        if frame > 800 {
            // `MAIN.C:481-501`; the `frame>1400+789` arm is unreachable
            // behind `frame>1220+789`, kept in source order.
            if frame > 1220 + 789 {
                if self.xscale > 0 {
                    self.xscale -= 1;
                }
                if self.yscale > 0 {
                    self.yscale -= 1;
                }
                if self.zscale > 0 {
                    self.zscale -= 1;
                }
                if self.bscale > 0 {
                    self.bscale -= 1;
                }
            } else if frame > 1400 + 789 {
                if self.bscale > 0 {
                    self.bscale -= 8;
                }
                if self.bscale < 0 {
                    self.bscale = 0;
                }
            } else if self.bscale < 180 {
                self.bscale += 2;
            } else {
                self.bscale = 180;
            }
            if self.bscale > self.xscale {
                self.lightshift = 10;
            }
        } else {
            // `MAIN.C:502-536`: the bounce and the jello.
            if frame < 640 + 70 {
                self.yposa = self.yposa.wrapping_add(31);
                self.ypos = self.ypos.wrapping_add(self.yposa.wrapping_div(40));
                if self.ypos > -300 {
                    self.ypos = self.ypos.wrapping_sub(self.yposa.wrapping_div(40));
                    // The product wraps at 16 bits before the divide.
                    self.yposa = self
                        .yposa
                        .wrapping_neg()
                        .wrapping_mul(self.boingm)
                        .wrapping_div(self.boingd);
                    self.boingm = self.boingm.wrapping_add(2);
                    self.boingd = self.boingd.wrapping_add(1);
                }
                if self.ypos > -900 && self.yposa > 0 {
                    self.jello = self.ypos.wrapping_add(900).wrapping_mul(5).wrapping_div(3);
                    self.jelloa = 0;
                }
            } else if self.ypos > -2800 {
                self.ypos = self.ypos.wrapping_sub(16);
            } else if self.ypos < -2800 {
                self.ypos = self.ypos.wrapping_add(16);
            }
            let jello_over_30 = self.jello.wrapping_div(30);
            self.xscale = 120i16.wrapping_add(jello_over_30);
            self.yscale = self.xscale;
            self.zscale = 120i16.wrapping_sub(jello_over_30);
            let previous = self.jello;
            self.jello = self.jello.wrapping_add(self.jelloa);
            if (previous < 0 && self.jello > 0) || (previous > 0 && self.jello < 0) {
                self.jelloa = self.jelloa.wrapping_mul(5).wrapping_div(6);
            }
            self.jelloa = self.jelloa.wrapping_sub(self.jello.wrapping_div(20));
        }

        // `MAIN.C:538-590`: the palette phases.
        if frame > 1280 + 789 {
            let b = 1280i16.wrapping_add(789 + 64).wrapping_sub(frame).max(0);
            self.fade_pal(b);
        } else if frame > 700 {
            if frame < 765 {
                self.fade_pal(764i16.wrapping_sub(frame).max(0));
            } else if frame < 790 {
                // The band clear's buffer writes are dropped here.
                if frame > 785 {
                    for (index, entry) in self.backpal.iter_mut().enumerate() {
                        *entry = rebuilt_backpal(index);
                    }
                }
            } else if frame < 795 {
                self.pal = self.backpal;
            }
        }
    }

    /// `pal[a] = backpal[a]*b/64` (`MAIN.C:542`, `:550`): reads `backpal`,
    /// so successive fades never compound.
    fn fade_pal(&mut self, b: i16) {
        for (entry, back) in self.pal.iter_mut().zip(self.backpal.iter()) {
            for (out, &channel) in entry.iter_mut().zip(back.iter()) {
                *out = ((i16::from(channel) * b) / 64) as u8;
            }
        }
    }
}

/// The frame-786 `backpal` rebuild (`MAIN.C:557-584`): R = 10·bit0 +
/// 30·bit1 + 20·bit2, plus 16 grey for bit 3, clamped to 63.
pub(crate) fn rebuilt_backpal(a: usize) -> [u8; 3] {
    let mut rgb = [0u8; 3];
    if a & 1 != 0 {
        rgb[0] += 10;
    }
    if a & 2 != 0 {
        rgb[0] += 30;
    }
    if a & 4 != 0 {
        rgb[0] += 20;
    }
    if a & 8 != 0 {
        rgb = rgb.map(|c| c + 16);
    }
    rgb.map(|c| c.min(63))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// `FC.UH`'s entries 0..15 (spec §4.3).
    pub(crate) const FC_BACKPAL: [[u8; 3]; 16] = [
        [0, 0, 0],
        [13, 9, 13],
        [16, 11, 16],
        [18, 13, 18],
        [20, 15, 20],
        [22, 16, 22],
        [24, 18, 24],
        [26, 20, 27],
        [24, 18, 27],
        [22, 16, 25],
        [20, 15, 23],
        [18, 14, 21],
        [16, 13, 19],
        [14, 11, 17],
        [12, 10, 15],
        [11, 9, 13],
    ];

    fn first(
        frames: &[MainFrame],
        from: usize,
        test: impl Fn(&MainFrame) -> bool,
    ) -> Option<usize> {
        (from..frames.len()).find(|&f| test(&frames[f]))
    }

    #[test]
    fn the_replay_matches_the_ports_oracles() {
        let frames = replay(FC_BACKPAL);
        assert_eq!(frames.len(), 2201);
        let f800 = &frames[800];
        assert_eq!(
            (f800.xscale, f800.zscale, f800.ypos, f800.jello),
            (115, 125, -2799, -123)
        );
        assert_eq!(first(&frames, 801, |m| m.bscale > 4), Some(803));
        assert_eq!(first(&frames, 0, |m| m.lightshift == 10), Some(858));
        assert_eq!(first(&frames, 0, |m| m.xscale <= 4), Some(2120));
        assert_eq!(first(&frames, 803, |m| m.bscale <= 4), Some(2185));
    }

    #[test]
    fn the_solid_lands_three_times() {
        let frames = replay(FC_BACKPAL);
        let landings: Vec<usize> = (1..frames.len())
            .filter(|&f| frames[f - 1].yposa > 0 && frames[f].yposa <= 0)
            .collect();
        assert_eq!(landings, [150, 408, 670]);
    }

    #[test]
    fn the_palette_phases_have_the_source_boundaries() {
        let frames = replay(FC_BACKPAL);
        let faded =
            |pal: [[u8; 3]; 16], b: u16| pal.map(|rgb| rgb.map(|c| (u16::from(c) * b / 64) as u8));
        let black = [[0u8; 3]; 16];
        let rebuilt: [[u8; 3]; 16] = [
            [0, 0, 0],
            [10, 0, 0],
            [30, 0, 0],
            [40, 0, 0],
            [20, 0, 0],
            [30, 0, 0],
            [50, 0, 0],
            [60, 0, 0],
            [16, 16, 16],
            [26, 16, 16],
            [46, 16, 16],
            [56, 16, 16],
            [36, 16, 16],
            [46, 16, 16],
            [63, 16, 16],
            [63, 16, 16],
        ];
        assert_eq!(frames[0].pal, FC_BACKPAL);
        assert_eq!(frames[700].pal, FC_BACKPAL);
        assert_eq!(frames[701].pal, faded(FC_BACKPAL, 63));
        assert_eq!(frames[764].pal, black);
        assert_eq!(frames[789].pal, black);
        assert_eq!(frames[785].backpal, FC_BACKPAL);
        assert_eq!(frames[789].backpal, rebuilt);
        assert_eq!(frames[790].pal, rebuilt);
        assert_eq!(frames[2069].pal, rebuilt);
        assert_eq!(frames[2070].pal, faded(rebuilt, 63));
        assert_eq!(frames[2133].pal, black);
    }
}
