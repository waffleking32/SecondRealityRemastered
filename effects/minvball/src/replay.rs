//! The port's simulation, replayed once (spec §4.1).
//!
//! Adapted from the port's `bins/secondreality/src/parts/minvball.rs`
//! (`setup_dots`, `physics`, `build_depth_tables`, `project_xz`, `project_y`,
//! `integrate`, `drawdots`). `DOTS/MAIN.C` is the part and `DOTS/ASM.ASM:52-218`
//! its `drawdots`. Arithmetic is the port's: `i16` wrapping, truncating
//! division, the high-word depth `bp`.
//!
//! [`Replay::new`] runs `setup_dots`, then for F = 1..=2450 the port's
//! `physics` and `drawdots` (on a scratch 64 KB buffer, which is how the
//! stored offsets `old1`/`old2` get their stale and garbage values, the port's
//! `docs/fidelity/bugs.md` §18.2), and keeps every frame's state after its draw.

use crate::msrand::MsRand;
use crate::tables::{icos, isin};

/// `MAIN.C:91` `dotnum=512`.
pub const DOTS: usize = 512;
/// `MAIN.C:185` `frame<2450`: the loop draws frames 1 through 2,450.
pub const LAST_FRAME: usize = 2450;
/// `MAIN.C:87`'s uninitialized `j`, fitted to the reference (port `INITIAL_J`).
pub const INITIAL_J: usize = 88;
/// The floor plane a shadow is projected at: `ASM.ASM:98-105`'s `8<<16`
/// over `bp` is `(8192 << 6) / bp`.
pub const FLOOR_Y: i16 = 8192;
/// `MAIN.C:113` `gravitybottom=8105`, the bounce line.
pub const GRAVITY_BOTTOM: i16 = 8105;

/// `MAIN.C:102-113`: `dropper=22000`, `grav=3`, `gravd=13`.
const DROPPER_START: i16 = 22_000;
const GRAV_START: i16 = 3;
const GRAVD: i16 = 13;
/// `MAIN.C:270` `if(dropper>4000) dropper-=100`.
const DROPPER_FLOOR: i16 = 4000;
/// `MAIN.C:84` `int rota=-1*64`.
const ROTA_START: i32 = -64;
/// `MAIN.C:224-241`'s scatter ends here; later frames launch nothing.
const LAUNCH_END: i32 = 2360;
/// The shadow's colour: `ASM.ASM:116` `mov ax,87+87*256`.
pub(crate) const SHADOW: u8 = 87;
/// `bx` addresses the whole 64 KB segment; `ASM.ASM:177`'s `bx+641` reaches 64,640.
pub(crate) const FRAME_MEMORY: usize = 65_536;
/// The 320×200 screen's bytes.
pub(crate) const VIDEO_BYTES: usize = 64_000;

/// One `struct dot` (`MAIN.C:42-52`) after the frame's draw: `old1` is the
/// stored shadow offset and `old2` the stored ball offset.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Dot {
    pub x: i16,
    pub y: i16,
    pub z: i16,
    pub yadd: i16,
    pub old1: u16,
    pub old2: u16,
}

/// One main-loop frame's state.
#[derive(Clone, Debug)]
pub struct Frame {
    /// The `rot` the frame's draw used: `rotcos = icos(rot)·64`, `rotsin = isin(rot)·64`.
    pub rot: i32,
    /// The gravity the frame's draw used.
    pub grav: i16,
    /// The ball the frame's physics relaunched (`None` from F 2,360 and at F 0).
    pub launched: Option<u16>,
    /// Every ball after the frame's draw.
    pub dots: Box<[Dot; DOTS]>,
}

/// The whole run: frame 0 (the initial state) through [`LAST_FRAME`].
pub struct Replay {
    frames: Vec<Frame>,
    order: [u16; DOTS],
}

/// `MAIN.C:156-167`: one depth table's value for entry `a`:
/// `c=a-(43+20)/2; c=c*3/4; c+=8;` clamped to 0..15, then `15-c`.
const fn depth_value(a: usize, base: u32) -> u32 {
    let mut c = (a as i32 - (43 + 20) / 2) * 3 / 4 + 8;
    if c < 0 {
        c = 0;
    }
    if c > 15 {
        c = 15;
    }
    base.wrapping_add(0x0404_0404u32.wrapping_mul((15 - c) as u32))
}

const fn depth_table(base: u32) -> [u32; 128] {
    let mut t = [0u32; 128];
    let mut a = 0;
    while a < 128 {
        t[a] = depth_value(a, base);
        a += 1;
    }
    t
}

/// `MAIN.C:163-166` `depthtable1/2/3` (port `build_depth_tables`): per entry,
/// the ball's top/bottom row word, middle row dword, and bottom row word.
pub const DEPTH: [[u32; 128]; 3] = [
    depth_table(0x0202),
    depth_table(0x0203_0302),
    depth_table(0x0202),
];

/// `ASM.ASM:162-165`: the depth table entry for `bp`.
pub fn depth_entry(bp: i16) -> usize {
    (((bp as u16) >> 6) & 0xFFFC) as usize / 4
}

/// `ASM.ASM:61-105`: the x/z projection at `rot`. Returns `(sx, shadow row, bp)`.
///
/// `sub dx,cx` ignores the carry and `ax` is overwritten at `:74`, so `bp` is
/// `hi(Z*cos) - hi(X*sin) + 9000` (the port's `docs/fidelity/bugs.md` §18.1).
pub fn project_xz(x: i16, z: i16, rot: i32) -> (i16, i16, i16) {
    let rotcos = icos(rot) * 64;
    let rotsin = isin(rot) * 64;
    let xsin = i32::from(x) * rotsin;
    let zcos = i32::from(z) * rotcos;
    let high = ((zcos >> 16) as u16).wrapping_sub((xsin >> 16) as u16);
    let bp = (high as i16).wrapping_add(9000);

    // `:74-93`: x' = X*cos + Z*sin; the screen x is (x'>>8 + x'>>11)/bp+160.
    let x32 = i32::from(x)
        .wrapping_mul(rotcos)
        .wrapping_add(i32::from(z).wrapping_mul(rotsin));
    let v = (x32 >> 8).wrapping_add(x32 >> 11);
    let sx = ((v / i32::from(bp)) as i16).wrapping_add(160);

    // `:98-105`: the shadow's row, (8<<16)/bp + 100.
    let shadow = (((8 << 16) / i32::from(bp)) as i16).wrapping_add(100);
    (sx, shadow, bp)
}

/// `ASM.ASM:120-141`: the ball row, `(y<<6)/bp + 100`.
pub fn project_y(y: i16, bp: i16) -> i16 {
    (((i32::from(y) << 6) / i32::from(bp)) as i16).wrapping_add(100)
}

/// `ASM.ASM:122-136`: the y integration and its floor bounce.
pub fn integrate(dot: &mut Dot, gravity: i16) {
    dot.yadd = dot.yadd.wrapping_add(gravity);
    dot.y = dot.y.wrapping_add(dot.yadd);
    if dot.y >= GRAVITY_BOTTOM {
        // `neg ax; imul gravityd; sar ax,4`: the product's low word.
        dot.yadd = dot.yadd.wrapping_neg().wrapping_mul(GRAVD) >> 4;
        dot.y = dot.y.wrapping_add(dot.yadd);
    }
}

/// `ASM.ASM:96`, `:105`: the shadow is on the 320×200 screen. When it is not,
/// the original skips the ball's integration and drawing: the ball freezes.
pub fn on_screen(sx: i16, shadow: i16) -> bool {
    sx as u16 <= 319 && shadow as u16 <= 199
}

/// `MAIN.C:152-155`, `:168-169`: `bgpic`, the floor ramp over the full 64 KB
/// segment (zero past 64,000, as the port fills it).
pub(crate) fn bgpic() -> Vec<u8> {
    let mut bg = vec![0u8; FRAME_MEMORY];
    for a in 0..100usize {
        let row = 100 + a;
        bg[row * 320..(row + 1) * 320].fill((a + 64) as u8);
    }
    bg
}

fn restore(video: &mut [u8], bgpic: &[u8], at: u16, bytes: usize) {
    let at = at as usize;
    video[at..at + bytes].copy_from_slice(&bgpic[at..at + bytes]);
}

fn restore_ball(video: &mut [u8], bgpic: &[u8], old2: u16) {
    restore(video, bgpic, old2, 4);
    restore(video, bgpic, old2.wrapping_add(320), 4);
    restore(video, bgpic, old2.wrapping_add(640), 4);
}

fn write_table(video: &mut [u8], at: u16, value: u32, bytes: usize) {
    let at = at as usize;
    for i in 0..bytes {
        video[at + i] = (value >> (8 * i)) as u8;
    }
}

/// `ASM.ASM:52-218`'s `_drawdots`, unit for unit, into a 64 KB segment
/// (`video` and `bgpic` are [`FRAME_MEMORY`] bytes; the port's indices stay
/// below 64,644). With `integrate_y` false the gravity step is skipped: the
/// stored `y` is already post-integration (spec §4.3's original mode).
pub(crate) fn drawdots(
    dots: &mut [Dot; DOTS],
    bgpic: &[u8],
    video: &mut [u8],
    rot: i32,
    gravity: i16,
    integrate_y: bool,
) {
    for dot in dots.iter_mut() {
        let (x, shadow, bp) = project_xz(dot.x, dot.z, rot);
        if on_screen(x, shadow) {
            // `:106-118`: restore the old shadow and write the two-pixel one.
            let at = (shadow as u16).wrapping_mul(320).wrapping_add(x as u16);
            restore(video, bgpic, dot.old1, 2);
            video[at as usize..at as usize + 2].fill(SHADOW);
            dot.old1 = at;

            // `:120-141`: the y integration and the ball row.
            if integrate_y {
                integrate(dot, gravity);
            }
            let row = project_y(dot.y, bp);
            restore_ball(video, bgpic, dot.old2);
            if (x as u16) <= 319 && (row as u16) <= 199 {
                // `:162-177`: the depth entry and the three rows.
                let at = (row as u16).wrapping_mul(320).wrapping_add(x as u16);
                let entry = depth_entry(bp);
                write_table(video, at.wrapping_add(1), DEPTH[0][entry], 2);
                write_table(video, at.wrapping_add(320), DEPTH[1][entry], 4);
                write_table(video, at.wrapping_add(641), DEPTH[2][entry], 2);
                dot.old2 = at;
            }
        } else {
            // `@@2` (`:185-202`): the stored shadow offset becomes the low
            // word of the old ball's third row in `bgpic` (the port's
            // `docs/fidelity/bugs.md` §18.2).
            let third = dot.old2.wrapping_add(640) as usize;
            let stored = u16::from_le_bytes([bgpic[third], bgpic[third + 1]]);
            restore_ball(video, bgpic, dot.old2);
            restore(video, bgpic, dot.old1, 2);
            dot.old1 = stored;
        }
    }
}

/// The port's `physics` state (`MAIN.C:83-113`).
struct Sim {
    dots: Box<[Dot; DOTS]>,
    order: [u16; DOTS],
    next: usize,
    frame: i32,
    f: i32,
    dropper: i16,
    grav: i16,
    rota: i32,
    rot: i32,
    rots: i32,
    rng: MsRand,
}

impl Sim {
    /// `MAIN.C:92-123` (port `setup_dots`): the `dottaul` shuffle, then the
    /// scramble, whose 1,000 `rand()` calls move nothing (every dot starts at
    /// `(0, 2560-dropper, 0)`) but set the scatter's stream.
    fn new() -> Sim {
        let mut rng = MsRand::new();
        let mut order: [u16; DOTS] = std::array::from_fn(|i| i as u16);
        for _ in 0..500 {
            let b = (rng.next() % DOTS as i32) as usize;
            let c = (rng.next() % DOTS as i32) as usize;
            order.swap(b, c);
        }
        for _ in 0..1000 {
            rng.next();
        }
        let start = Dot {
            y: 2560 - DROPPER_START,
            ..Dot::default()
        };
        Sim {
            dots: Box::new([start; DOTS]),
            order,
            next: INITIAL_J,
            frame: 0,
            f: 0,
            dropper: DROPPER_START,
            grav: GRAV_START,
            rota: ROTA_START,
            rot: 0,
            rots: 0,
            rng,
        }
    }

    /// One iteration of `MAIN.C:196-282` (port `physics`). Returns the
    /// launched ball and the `rot` the draw uses.
    fn physics(&mut self) -> (Option<u16>, i32) {
        self.frame += 1;
        let frame = self.frame;
        if frame == 500 {
            self.f = 0;
        }
        let i = self.order[self.next];
        self.next = (self.next + 1) % DOTS;
        let dot = &mut self.dots[i as usize];
        let mut launched = Some(i);
        if frame < 500 {
            // `:202-208`.
            dot.x = (isin(self.f * 11) * 40) as i16;
            dot.y = (icos(self.f * 13) * 10 - i32::from(self.dropper)) as i16;
            dot.z = (isin(self.f * 17) * 40) as i16;
            dot.yadd = 0;
        } else if frame < 900 {
            // `:209-215`.
            dot.x = (icos(self.f * 15) * 55) as i16;
            dot.y = self.dropper;
            dot.z = (isin(self.f * 15) * 55) as i16;
            dot.yadd = -260;
        } else if frame < 1700 {
            // `:216-223`.
            let a = isin(frame & 1023) / 8;
            dot.x = (icos(self.f * 66) * a) as i16;
            dot.y = 8000;
            dot.z = (isin(self.f * 66) * a) as i16;
            dot.yadd = -300;
        } else if frame < LAUNCH_END {
            // `:224-241`.
            dot.x = (self.rng.next() - 16384) as i16;
            dot.y = (8000 - self.rng.next() / 2) as i16;
            dot.z = (self.rng.next() - 16384) as i16;
            dot.yadd = 0;
            if frame > 1900 && frame & 31 == 0 && self.grav > 0 {
                self.grav -= 1;
            }
        } else {
            // `:242-269` only change the palette (see `palette`).
            launched = None;
        }
        if self.dropper > DROPPER_FLOOR {
            self.dropper -= 100;
        }
        // `:271-281`.
        let used = self.rot;
        self.rots += 2;
        if frame > 1900 {
            self.rot += self.rota / 64;
            self.rota -= 1;
        } else {
            self.rot = isin(self.rots);
        }
        self.f += 1;
        (launched, used)
    }
}

impl Default for Replay {
    fn default() -> Replay {
        Replay::new()
    }
}

impl Replay {
    /// The port, run once: frame 0 and frames 1 through [`LAST_FRAME`].
    pub fn new() -> Replay {
        let mut sim = Sim::new();
        let bg = bgpic();
        let mut video = bg.clone();
        let mut frames = Vec::with_capacity(LAST_FRAME + 1);
        frames.push(Frame {
            rot: 0,
            grav: sim.grav,
            launched: None,
            dots: sim.dots.clone(),
        });
        for _ in 1..=LAST_FRAME {
            let (launched, rot) = sim.physics();
            drawdots(&mut sim.dots, &bg, &mut video, rot, sim.grav, true);
            frames.push(Frame {
                rot,
                grav: sim.grav,
                launched,
                dots: sim.dots.clone(),
            });
        }
        Replay {
            frames,
            order: sim.order,
        }
    }

    /// Frame `f`: 0 is the initial state, 1..=2450 the state after that frame's draw.
    ///
    /// # Panics
    ///
    /// If `f > 2450`. Callers showing tick `T` clamp `F = min(T − 129, 2450)`.
    pub fn frame(&self, f: usize) -> &Frame {
        &self.frames[f]
    }

    /// `MAIN.C:77` `dottaul`, the launch order (its 512 used entries).
    pub fn order(&self) -> &[u16; DOTS] {
        &self.order
    }
}

/// The replay, built once for the crate's tests.
#[cfg(test)]
pub(crate) fn replay() -> &'static Replay {
    static R: std::sync::OnceLock<Replay> = std::sync::OnceLock::new();
    R.get_or_init(Replay::new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xyz(d: &Dot) -> (i16, i16, i16) {
        (d.x, d.y, d.z)
    }

    fn xyzy(d: &Dot) -> (i16, i16, i16, i16) {
        (d.x, d.y, d.z, d.yadd)
    }

    fn frozen(f: usize) -> usize {
        let fr = replay().frame(f);
        fr.dots
            .iter()
            .filter(|d| {
                let (sx, sh, _) = project_xz(d.x, d.z, fr.rot);
                !on_screen(sx, sh)
            })
            .count()
    }

    #[test]
    fn the_shuffle_is_the_ports() {
        let order = replay().order();
        assert_eq!(order[..4], [223, 464, 331, 287]);
        assert_eq!(order[INITIAL_J], 97);
        let mut sorted = order.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..DOTS as u16).collect::<Vec<_>>());
    }

    #[test]
    fn the_replay_matches_the_port() {
        let r = replay();
        let f0 = r.frame(0);
        assert_eq!((f0.rot, f0.grav, f0.launched), (0, 3, None));
        assert!(f0.dots.iter().all(|d| xyzy(d) == (0, -19440, 0, 0)));

        let f = r.frame(1);
        assert_eq!((f.launched, f.rot), (Some(97), 0));
        assert!(f.dots.iter().all(|d| xyzy(d) == (0, -19437, 0, 3)));

        let f = r.frame(403);
        assert_eq!(f.rot, -249);
        assert_eq!(xyz(&f.dots[0]), (9280, -1967, -9080));
        assert_eq!(xyz(&f.dots[1]), (5760, 6349, -9560));
        assert_eq!(xyz(&f.dots[2]), (7680, 2720, 6440));
        assert_eq!((f.dots[0].old1, f.dots[0].old2), (46940, 28700));

        let f = r.frame(500);
        assert_eq!(f.launched, Some(75));
        assert_eq!(xyzy(&f.dots[75]), (14080, 3743, 0, -257));

        let f = r.frame(1303);
        assert_eq!((f.launched, f.rot), (Some(366), -68));

        let f = r.frame(1903);
        assert_eq!((f.launched, f.rot, f.grav), (Some(21), -250, 3));

        let f = r.frame(2200);
        assert_eq!((f.launched, f.rot, f.grav), (Some(239), -1103, 0));
        assert_eq!(xyz(&f.dots[1]), (-15558, -30, -12480));

        let f = r.frame(LAST_FRAME);
        assert_eq!((f.launched, f.rot), (None, -2885));
    }

    #[test]
    fn the_acts_change_launchers_on_their_frames() {
        let r = replay();
        for (frame, ball, state) in [
            (499, 85, (8280, -5117, 10160, 3)),
            (500, 75, (14080, 3743, 0, -257)),
            (899, 54, (7865, 3743, -11605, -257)),
            (900, 289, (-1078, 7703, 5522, -297)),
            (1699, 401, (1196, 7703, -6526, -297)),
            (1700, 251, (-14776, 1676, -12562, 3)),
            (2359, 398, (-13174, -888, -10692, 0)),
        ] {
            let f = r.frame(frame);
            assert_eq!(f.launched, Some(ball), "frame {frame}");
            assert_eq!(xyzy(&f.dots[ball as usize]), state, "frame {frame}");
        }
        assert_eq!(r.frame(2360).launched, None);
    }

    #[test]
    fn the_spin_starts_after_1900() {
        let rots: Vec<i32> = (1900..=1903).map(|f| replay().frame(f).rot).collect();
        assert_eq!(rots, [-247, -248, -249, -250]);
    }

    #[test]
    fn gravity_counts_down_after_1900() {
        let r = replay();
        for (f, g) in [
            (1919, 3),
            (1920, 2),
            (1951, 2),
            (1952, 1),
            (1983, 1),
            (1984, 0),
        ] {
            assert_eq!(r.frame(f).grav, g, "frame {f}");
        }
        assert!((1984..=LAST_FRAME).all(|f| r.frame(f).grav == 0));
    }

    #[test]
    fn balls_freeze_only_in_the_scatter() {
        let first = (1..=LAST_FRAME).find(|&f| frozen(f) > 0);
        assert_eq!(first, Some(1701));
        assert_eq!([frozen(1903), frozen(2071), frozen(2200)], [13, 26, 45]);
        let (max, at) = (1..=LAST_FRAME)
            .map(|f| (frozen(f), f))
            .max_by_key(|&(n, f)| (n, std::cmp::Reverse(f)))
            .unwrap();
        assert_eq!((max, at), (50, 2209));
    }

    #[test]
    fn rising_balls_wrap_five_times() {
        let r = replay();
        let mut wraps = Vec::new();
        for f in 1..=LAST_FRAME {
            let (prev, now) = (r.frame(f - 1), r.frame(f));
            for k in 0..DOTS {
                if now.launched == Some(k as u16) {
                    continue;
                }
                let (a, b) = (i32::from(prev.dots[k].y), i32::from(now.dots[k].y));
                if (b - a).abs() > 16_384 && b > 0 {
                    wraps.push((f, k));
                }
            }
        }
        assert_eq!(
            wraps,
            [(2253, 339), (2339, 384), (2362, 58), (2383, 333), (2446, 8)]
        );
    }

    #[test]
    fn the_depth_groups() {
        let e = depth_entry(9000);
        assert_eq!(e, 35);
        assert_eq!((DEPTH[0][e] - 0x0202) / 0x0404_0404, 4);
        assert_eq!(DEPTH[0][0], 0x0202 + 0x0404_0404 * 15);
        assert_eq!(DEPTH[0][127], 0x0202);
        assert_eq!(DEPTH[1][0], 0x0203_0302u32.wrapping_add(0x0404_0404 * 15));
    }

    /// Port `the_shadow_restore_bug_stores_the_old_balls_third_row_word`'s
    /// projection, and `the_stale_bx_never_reaches_bp`'s.
    #[test]
    fn the_ports_projections() {
        assert_eq!(project_xz(16384, 16384, 128), (345, 158, 9000));
        assert_eq!(project_xz(0, -3228, 0), (160, 163, 8193));
        assert_eq!(project_xz(0, -4000, 0), (160, 165, 8000));
        assert_eq!(project_y(7125, 8000), 157);
        assert!(!on_screen(345, 158) && on_screen(319, 199) && !on_screen(-1, 100));
        let mut dot = Dot {
            y: 100,
            yadd: 7,
            ..Dot::default()
        };
        integrate(&mut dot, 3);
        assert_eq!((dot.yadd, dot.y), (10, 110));
        let mut dot = Dot {
            y: 8100,
            yadd: 10,
            ..Dot::default()
        };
        integrate(&mut dot, 0);
        assert_eq!((dot.yadd, dot.y), (-9, 8101));
    }
}
