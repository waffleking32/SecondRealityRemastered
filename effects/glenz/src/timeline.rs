//! GLENZ as a pure function of time: the phases at the port's ticks (spec
//! §3), the wipe, the plate's band, the erase, the low palette, the solids'
//! projections and the glass groups' bases.

use srr_core::{Framing, SCREEN_H, SCREEN_W, Style};

use crate::entry::{self, Fall};
use crate::geometry::{self, lerp};
use crate::model::{POINTS, POINTSB, TRIANGLES, WORDS1};
use crate::physics::{self, MainFrame};
use crate::{fixed, intro, palette, slots};

/// Wipe body 1's tick (`musplus` reaches −19).
pub const WIPE_FIRST: i64 = 709;
/// Bounce body 1's tick (mode 13h).
pub const BOUNCE_FIRST: i64 = 756;
/// Main frame F shows at tick `MAIN_ORIGIN + F`.
pub const MAIN_ORIGIN: i64 = 1159;
/// The last main frame (`−16 < musplus < 0` at tick 3312).
pub const MAIN_LAST_FRAME: i64 = 2153;
/// The part's length in ticks.
pub const DURATION_TICKS: f64 = 3313.0;

/// What the screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The music wait, over BEGLOGO's title picture.
    Title,
    /// `zoomer2`'s closing bands over the title picture greying.
    Wipe,
    /// The plate bouncing, then resting.
    Plate,
    /// The main loop: the solids over the plate.
    Main,
}

/// Everything the renderer needs at one instant. Colours are 6-bit units,
/// before any decode.
#[derive(Clone, Debug, PartialEq)]
pub struct GlenzState {
    pub phase: Phase,
    /// `(zy, zy2, c)`: 400-line rows and the title picture's fade step toward grey
    /// (0 to 32; `logos::TitlePicture::draw`); all 0 in the music wait.
    pub wipe: (f64, f64, f64),
    /// `(y1, y2)` in 200-line rows.
    pub band: (f64, f64),
    /// The plate is hidden on rows `150 ≤ row < erase_row` (200-line rows);
    /// `f64::INFINITY` once it reaches 200, so the erase reaches the output's
    /// bottom edge.
    pub erase_row: f64,
    /// The low palette, DAC entries 0–15.
    pub pal: [[f32; 3]; 16],
    /// The groups' tint source.
    pub backpal: [[f32; 3]; 16],
    /// The solids' projected vertices `(sx, row, Z)`, if on.
    pub solids: [Option<[[f64; 3]; 14]>; 2],
    /// The first solid's group bases per face (hidden faces black).
    pub base: [[f32; 3]; 24],
    /// 1.0, except in smooth's second fade, where the groups fade with the
    /// low palette: its factor.
    pub group_fade: f32,
}

/// A 400-line row is 0.6 square units; the frame's centre is row 200.
const WIPE_ROW: f64 = SCREEN_H / 400.0;
const WIPE_CENTRE: f64 = 200.0;
/// Where the closing bands meet: the top band's last row and the bottom
/// band's first, at `zy` 260 and `zy2` 125.
const WIPE_TOP_END: f64 = 261.0;
const WIPE_BOTTOM_END: f64 = 274.0;
const ZY_MAX: f64 = 260.0;
const ZY2_MAX: f64 = 125.0;

/// The erase starts at frame 765 with rows 150–151 and rises 2 a frame.
const ERASE_FIRST: f64 = 765.0;
const ERASE_START_ROW: f64 = 152.0;
/// Once the erase reaches the picture's bottom it clears to the output's
/// bottom edge.
const ERASE_DONE_ROW: f64 = 200.0;

/// The first main frame smooth's fall-in may draw the solid at: the
/// plate's rest, from its 177th bounce body (tick 932).
const EARLIEST_FALL: f64 = (BOUNCE_FIRST - 1 + intro::BOUNCE_BODIES as i64 - MAIN_ORIGIN) as f64;

/// The last instant `at` evaluates.
const LAST_INSTANT: f64 = DURATION_TICKS - 0.001;

fn f32s(pal: [[u8; 3]; 16]) -> [[f32; 3]; 16] {
    pal.map(|rgb| rgb.map(f32::from))
}

/// The wipe's band edges in 400-line rows, anchored to the output's edges
/// under `fit_inside(320, 240)` (spec §4.1): the top band covers everything
/// above the first, the bottom band everything from the second on.
///
/// - Smooth: `lerp(out_top, 261, zy/260)` and `lerp(out_bottom, 274, zy2/125)`.
/// - Classic: `lerp(out_top, 261, (zy + 1)/261)` and `lerp(out_bottom, 274,
///   (zy2 + 1)/126)`, in a form exact in floating point, so that in a 4:3
///   output the bands are the original's rows, `0..=zy` and `399 − zy2..=399`
///   (`ZOOMER.C:45-58`), with body 1's row 0 and row 399.
pub fn wipe_edges(zy: f64, zy2: f64, frame: &Framing, style: Style) -> (f64, f64) {
    let (_, height) = frame.fit_inside(SCREEN_W, SCREEN_H);
    let half = height / 2.0 / WIPE_ROW;
    let (out_top, out_bottom) = (WIPE_CENTRE - half, WIPE_CENTRE + half);
    match style {
        Style::Smooth => (
            lerp(out_top, WIPE_TOP_END, zy / ZY_MAX),
            lerp(out_bottom, WIPE_BOTTOM_END, zy2 / ZY2_MAX),
        ),
        Style::Classic => {
            // Integer weights over an integer denominator: whole rows stay whole.
            let (top_steps, bottom_steps) = (ZY_MAX + 1.0, ZY2_MAX + 1.0);
            let (k, k2) = (zy + 1.0, zy2 + 1.0);
            (
                (out_top * (top_steps - k) + WIPE_TOP_END * k) / top_steps,
                (out_bottom * (bottom_steps - k2) + WIPE_BOTTOM_END * k2) / bottom_steps,
            )
        }
    }
}

/// The replayed part: the main loop's frames and classic's slots.
pub struct Timeline {
    frames: Vec<MainFrame>,
    slots: Vec<[Option<u8>; 24]>,
}

impl Timeline {
    /// Runs the main-loop and slot replays once.
    pub fn new() -> Timeline {
        let frames = physics::replay(palette::picture_backpal());
        let slots = slots::replay(&frames);
        Timeline { frames, slots }
    }

    /// The part at `ticks` (spec §3), as a 4:3 or wider frame shows it.
    /// From 3313 on it holds the state at 3312.999.
    pub fn at(&self, ticks: f64, style: Style) -> GlenzState {
        self.at_with(ticks, style, None)
    }

    /// The part at `ticks` for `frame`: in smooth, a frame narrower than
    /// 4:3 drops the first solid from above its own top edge ([`entry`]);
    /// otherwise [`Timeline::at`].
    pub fn at_in(&self, ticks: f64, style: Style, frame: &Framing) -> GlenzState {
        self.at_with(ticks, style, self.fall(style, frame).as_ref())
    }

    /// Smooth's fall-in for `frame`, if it has one.
    fn fall(&self, style: Style, frame: &Framing) -> Option<Fall> {
        if style != Style::Smooth {
            return None;
        }
        let (_, eh) = frame.fit_inside(SCREEN_W, SCREEN_H);
        Fall::new(&self.frames, entry::top_row(eh), EARLIEST_FALL)
    }

    fn at_with(&self, ticks: f64, style: Style, fall: Option<&Fall>) -> GlenzState {
        let ticks = ticks.min(LAST_INSTANT);
        let mut state = GlenzState {
            phase: Phase::Title,
            wipe: (0.0, 0.0, 0.0),
            band: (0.0, 0.0),
            erase_row: 0.0,
            pal: [[0.0; 3]; 16],
            backpal: [[0.0; 3]; 16],
            solids: [None, None],
            base: [[0.0; 3]; 24],
            group_fade: 1.0,
        };
        if ticks < WIPE_FIRST as f64 {
            return state;
        }
        if ticks < BOUNCE_FIRST as f64 {
            state.phase = Phase::Wipe;
            state.wipe = wipe(ticks - (WIPE_FIRST - 1) as f64, style);
            return state;
        }
        let picture_pal = f32s(palette::picture_backpal());
        if ticks < (MAIN_ORIGIN + 1) as f64 {
            state.phase = Phase::Plate;
            let n = ticks - (BOUNCE_FIRST - 1) as f64;
            let k = n.floor() as u32;
            let yy = lerp(
                f64::from(intro::bounce_yy(k)),
                f64::from(intro::bounce_yy(k + 1)),
                n.fract(),
            );
            state.band = intro::band(yy, style);
            state.pal = picture_pal;
            state.backpal = picture_pal;
            // Smooth's fall-in can start during the plate's rest.
            let f = ticks - MAIN_ORIGIN as f64;
            if let Some(fall) = fall.filter(|fall| f >= fall.start) {
                let first = self.first_solid(f, style, Some(fall));
                if let Some(p) = &first {
                    state.base = smooth_bases(p, self.frames[0].lightshift);
                }
                state.solids[0] = first;
            }
            return state;
        }
        self.main(ticks - MAIN_ORIGIN as f64, style, fall, state)
    }

    /// The first solid's projection at fractional frame `f`, on smooth's
    /// fall-in before the source's lowest frame where there is one.
    fn first_solid(&self, f: f64, style: Style, fall: Option<&Fall>) -> Option<[[f64; 3]; 14]> {
        let mut pose = geometry::pose1(&self.frames, f, style)?;
        if let Some(fall) = fall.filter(|fall| f < fall.join) {
            // `oyp` is 0 until frame 900.
            pose.offset[1] = entry::offset_y(fall.ypos(f));
        }
        Some(geometry::project(&POINTS, &pose))
    }

    /// The main loop at fractional frame `f` (≥ 1).
    fn main(&self, f: f64, style: Style, fall: Option<&Fall>, mut state: GlenzState) -> GlenzState {
        let k = (f.floor() as usize).min(self.frames.len() - 1);
        let frame = &self.frames[k];
        state.phase = Phase::Main;
        let rest = intro::bounce_yy(intro::BOUNCE_BODIES);
        state.band = intro::band(f64::from(rest), style);
        state.erase_row = erase_row(f, style);
        state.pal = palette::low_pal(&self.frames, f, style);
        // The groups are written while frame k draws, from its `backpal`.
        state.backpal = f32s(frame.backpal);
        if style == Style::Smooth && f >= palette::REBUILT_FROM {
            // The groups fade out with the low palette, not after it.
            state.group_fade = palette::smooth_fade(f).0 as f32;
        }
        let first = self.first_solid(f, style, fall);
        let second =
            geometry::pose2(&self.frames, f, style).map(|p| geometry::project(&POINTSB, &p));
        match (style, &first) {
            (_, None) => {}
            (Style::Smooth, Some(p)) => state.base = smooth_bases(p, frame.lightshift),
            (Style::Classic, Some(_)) => {
                // Classic's facing and shade are the source's integers at
                // frame k (`fixed`); the drawn geometry stays float.
                //
                // The GPU rasterizes float winding, so a face can be drawn
                // front while its integer cross says back (65 faces on 64
                // whole frames, float cross <= 60.7; more at fractional
                // frames as faces turn toward the viewer). Such faces keep
                // base [0,0,0] and show backpal/4, which equals the source's
                // own first-visible-frame colour for grey words. Forcing the
                // integer facing onto the GPU would allow two overlapping
                // fronts at fractional frames, breaking the R=face+1 sum, so
                // this is accepted.
                let crosses = fixed::first_crosses(&self.frames, k)
                    .expect("the first solid is on at frame k");
                for (face, &c) in crosses.iter().enumerate() {
                    if c < 0 {
                        continue;
                    }
                    let word = WORDS1[face];
                    state.base[face] = match self.slots[k][face] {
                        Some(slot) => palette::fresh_base(word, slot),
                        None => {
                            let shade = fixed::shade(c, frame.lightshift);
                            let mut b = palette::base(word, f64::from(shade), frame.lightshift);
                            // `shade >> 1`.
                            b[1] = b[1].floor();
                            b
                        }
                    };
                }
            }
        }
        state.solids = [first, second];
        state
    }
}

/// Smooth's group bases for the first solid's projection `p`: each front
/// face's base at its shade, hidden faces black.
fn smooth_bases(p: &[[f64; 3]; 14], lightshift: i16) -> [[f32; 3]; 24] {
    let mut base = [[0.0; 3]; 24];
    for (face, &tri) in TRIANGLES.iter().enumerate() {
        let c = geometry::cross(p, tri);
        if c >= 0.0 {
            let shade = geometry::shade(c, lightshift, Style::Smooth);
            base[face] = palette::base(WORDS1[face], shade, lightshift);
        }
    }
    base
}

/// The wipe at body `n = ticks − 708` (`ZOOMER.C:38-69`). Classic: whole
/// bodies, the source's integers. Smooth: `zy` between bodies, `zy2 =
/// 125·zy/260`, the fade step `c = clamp(n − 1, 0, 32)`, untruncated.
fn wipe(n: f64, style: Style) -> (f64, f64, f64) {
    let k = n.floor() as u32;
    match style {
        Style::Classic => {
            let w = intro::wipe_body(k);
            (f64::from(w.zy), f64::from(w.zy2), f64::from(w.c))
        }
        Style::Smooth => {
            let zy = lerp(
                f64::from(intro::wipe_body(k).zy),
                f64::from(intro::wipe_body(k + 1).zy),
                n.fract(),
            );
            let c = (n - 1.0).clamp(0.0, 32.0);
            (zy, ZY2_MAX * zy / ZY_MAX, c)
        }
    }
}

/// The erase at display frame `f`: rows `150 ≤ row < erase_row` are cleared,
/// `152 + 2(F − 765)` from frame 765 (classic whole frames), smooth the
/// same line continuous from 150 at frame 764; infinite from 200 on; 0
/// before.
fn erase_row(f: f64, style: Style) -> f64 {
    // Smooth's ramp starts one frame early, at 150 (nothing hidden), so it
    // is continuous (spec §4.5); classic steps in whole frames from 765.
    let (f, first) = match style {
        Style::Classic => (f.floor(), ERASE_FIRST),
        Style::Smooth => (f, ERASE_FIRST - 1.0),
    };
    if f < first {
        return 0.0;
    }
    let row = ERASE_START_ROW + 2.0 * (f - ERASE_FIRST);
    if row >= ERASE_DONE_ROW {
        f64::INFINITY
    } else {
        row
    }
}

impl Default for Timeline {
    fn default() -> Timeline {
        Timeline::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{picture_backpal, rebuilt_backpal};

    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn the_timeline_follows_the_ports_ticks() {
        let t = Timeline::new();
        let classic = |ticks: f64| t.at(ticks, Style::Classic);
        assert_eq!(classic(0.0).phase, Phase::Title);
        assert_eq!(classic(500.0).phase, Phase::Title);
        assert_eq!(classic(708.9).phase, Phase::Title);
        assert_eq!(classic(708.9).wipe, (0.0, 0.0, 0.0));
        let s = classic(709.0);
        assert_eq!((s.phase, s.wipe.0), (Phase::Wipe, 0.0));
        assert_eq!(classic(755.0).wipe.0, 260.0);
        let s = classic(756.0);
        assert_eq!((s.phase, s.band), (Phase::Plate, (130.0, 130.0)));
        let s = classic(1000.0);
        assert_eq!((s.phase, s.band), (Phase::Plate, (153.0, 200.0)));
        assert_eq!(
            s.pal,
            picture_backpal().map(|c| c.map(f32::from)),
            "the plate's low palette"
        );
        for style in [Style::Classic, Style::Smooth] {
            let s = t.at(1202.0, style);
            assert_eq!(s.phase, Phase::Main);
            let lowest = |s: &GlenzState| {
                s.solids[0]
                    .unwrap()
                    .iter()
                    .map(|p| p[1])
                    .fold(f64::MIN, f64::max)
            };
            assert!(lowest(&s) < 0.0, "{style:?}");
            assert!(lowest(&t.at(1203.0, style)) >= 0.0, "{style:?}");
            assert!(t.at(1961.0, style).solids[1].is_none());
            assert!(t.at(1962.0, style).solids[1].is_some());
            assert!(t.at(3290.0, style).solids[0].is_none());
            assert_eq!(t.at(5000.0, style), t.at(3312.999, style));
            assert_eq!(t.at(DURATION_TICKS, style), t.at(3312.999, style));
        }
        assert_eq!(classic(1203.0).band, (153.0, 200.0), "the plate stays");
        assert_eq!(
            classic(1160.0 + 800.0).backpal,
            rebuilt_backpal().map(|c| c.map(f32::from))
        );
    }

    #[test]
    fn the_erase_runs_two_rows_a_frame() {
        let t = Timeline::new();
        let erase = |ticks: f64| t.at(ticks, Style::Classic).erase_row;
        assert_eq!(erase(1300.0), 0.0);
        assert_eq!(erase(1923.0), 0.0);
        assert_eq!(erase(1923.9), 0.0);
        assert_eq!(erase(1924.0), 152.0);
        assert_eq!(erase(1947.0), 198.0);
        assert_eq!(erase(1948.0), f64::INFINITY);
        assert_eq!(erase(2500.0), f64::INFINITY);
        assert_eq!(t.at(1000.0, Style::Classic).erase_row, 0.0);
        let smooth = |ticks: f64| t.at(ticks, Style::Smooth).erase_row;
        // Smooth's ramp is continuous: 150 (nothing hidden) at F 764.
        assert_eq!(smooth(1922.9), 0.0);
        assert_eq!(smooth(1923.0), 150.0);
        assert_eq!(smooth(1923.5), 151.0);
        assert_eq!(smooth(1924.0), 152.0);
        assert_eq!(smooth(1924.5), 153.0);
        assert_eq!(smooth(1948.0), f64::INFINITY);
    }

    #[test]
    fn smooth_interpolates_the_wipe_band_and_fades() {
        let t = Timeline::new();
        let close = |a: (f64, f64, f64), b: (f64, f64, f64)| {
            near(a.0, b.0, 1e-9) && near(a.1, b.1, 1e-9) && near(a.2, b.2, 1e-9)
        };
        let w = t.at(730.5, Style::Smooth).wipe;
        assert!(close(w, (57.5, 125.0 * 57.5 / 260.0, 21.5)), "{w:?}");
        assert!(near(w.1, 27.644230769230, 1e-9));
        assert_eq!(t.at(730.5, Style::Classic).wipe, (55.0, 26.0, 21.0));
        assert_eq!(t.at(709.0, Style::Smooth).wipe.2, 0.0);
        assert_eq!(t.at(709.5, Style::Smooth).wipe.2, 0.5);
        assert_eq!(t.at(755.9, Style::Smooth).wipe.2, 32.0);
        assert_eq!(t.at(755.9, Style::Classic).wipe.2, 32.0);
        let b = t.at(800.5, Style::Smooth).band;
        assert!(
            near(b.0, 148.640625, 1e-9) && near(b.1, 185.921875, 1e-9),
            "{b:?}"
        );
        assert_eq!(t.at(1159.0 + 733.0, Style::Smooth).pal[1], [6.5, 4.5, 6.5]);
        let s = t.at(1159.0 + 2102.0, Style::Smooth);
        assert_eq!((s.pal[7], s.group_fade), ([30.0, 0.0, 0.0], 0.5));
        assert_eq!(t.at(1159.0 + 2102.0, Style::Classic).group_fade, 1.0);
        assert_eq!(t.at(1300.0, Style::Smooth).group_fade, 1.0);
    }

    #[test]
    fn the_groups_have_the_faces_bases() {
        let t = Timeline::new();
        // F 1: every visible face is fresh in classic: shade 0, R 16 − slot/2.
        let s = t.at(1160.0, Style::Classic);
        let fresh: Vec<[f32; 3]> = s.base.iter().copied().filter(|b| *b != [0.0; 3]).collect();
        assert!(!fresh.is_empty());
        assert!(
            fresh.iter().all(|b| b[1] == 0.0 && b[2] == 0.0),
            "{fresh:?}"
        );
        // Smooth has no quirk: some lit face has a shade.
        let s = t.at(1160.0, Style::Smooth);
        assert!(s.base.iter().any(|b| b[2] > 0.0));
        // Classic's bases are whole 6-bit values.
        let s = t.at(1300.5, Style::Classic);
        assert!(s.base.iter().flatten().all(|c| c.fract() == 0.0));
        assert!(s.base.iter().any(|b| b[2] > 0.0));
    }

    /// The port's `ColourState::face` (`poly.rs`) over the replayed
    /// frames, on `fixed`'s integer crosses and shade: per frame, each
    /// first-solid face's group base (hidden faces black), with its own slot
    /// allocator.
    fn port_bases(frames: &[MainFrame]) -> Vec<Option<[[u8; 3]; 24]>> {
        let mut slots = [0u8; 24];
        let mut used = [false; 33];
        let mut out = vec![None; frames.len()];
        for (f, m) in frames.iter().enumerate().skip(1) {
            let Some(c) = fixed::first_crosses(frames, f) else {
                continue;
            };
            let mut base = [[0u8; 3]; 24];
            for face in 0..24 {
                let colour = 0x4002 + 2 * face as u16;
                if c[face] < 0 {
                    used[slots[face] as usize] = false;
                    slots[face] = 0;
                    continue;
                }
                let fresh = slots[face] == 0;
                if fresh {
                    let slot = (2u8..=30)
                        .step_by(2)
                        .find(|&s| !used[s as usize])
                        .unwrap_or(32);
                    slots[face] = slot;
                    used[slot as usize] = true;
                }
                let shade = if fresh {
                    0
                } else {
                    fixed::shade(c[face], m.lightshift)
                };
                let r = if fresh {
                    16 - slots[face] / 2
                } else if m.lightshift == 9 {
                    7
                } else {
                    m.lightshift as u8
                };
                base[face] = if colour & 2 != 0 {
                    [r, shade >> 1, shade]
                } else {
                    [shade; 3]
                };
            }
            out[f] = Some(base);
        }
        out
    }

    /// Classic's group bases at whole frames are the port's colour rule over
    /// its integer facing and shade (a float shade differs: F 841, tick
    /// 2000, face 2 is 38 in floats where the port has 36).
    #[test]
    fn classic_bases_are_the_ports_at_whole_frames() {
        let t = Timeline::new();
        let oracle = port_bases(&t.frames);
        let mut checked = 0;
        for (f, entry) in oracle
            .iter()
            .enumerate()
            .take(MAIN_LAST_FRAME as usize + 1)
            .skip(1)
        {
            let s = t.at((MAIN_ORIGIN + f as i64) as f64, Style::Classic);
            let expected = entry.map_or([[0.0; 3]; 24], |b| b.map(|c| c.map(f32::from)));
            assert_eq!(s.base, expected, "F {f}");
            checked += 1;
        }
        assert_eq!(checked, 2153);
    }

    #[test]
    fn wipe_edges_are_anchored_to_the_output() {
        let smooth = Style::Smooth;
        let four_three = Framing::new(320, 240);
        assert_eq!(
            wipe_edges(260.0, 125.0, &four_three, smooth),
            (261.0, 274.0)
        );
        assert_eq!(wipe_edges(0.0, 0.0, &four_three, smooth), (0.0, 400.0));
        let portrait = Framing::new(180, 320);
        let (top, bottom) = wipe_edges(0.0, 0.0, &portrait, smooth);
        assert!(near(top, -274.074074, 1e-6) && near(bottom, 674.074074, 1e-6));
        let (top, bottom) = wipe_edges(130.0, 62.5, &portrait, smooth);
        assert!(
            near(top, -6.537037, 1e-6) && near(bottom, 474.037037, 1e-6),
            "{top} {bottom}"
        );
    }

    /// Classic at 4:3: every body's bands are the original's rows exactly (top `0..=zy`,
    /// bottom `399 − zy2..=399`); in other shapes they still meet at rows 261 and 274 and
    /// start at the output's edges, one step in.
    #[test]
    fn classic_wipe_edges_are_the_originals_rows_at_4_3() {
        let four_three = Framing::new(1600, 1200);
        for n in 1..=intro::WIPE_BODIES {
            let w = intro::wipe_body(n);
            let (top, bottom) = wipe_edges(
                f64::from(w.zy),
                f64::from(w.zy2),
                &four_three,
                Style::Classic,
            );
            assert_eq!(
                (top, bottom),
                (f64::from(w.zy + 1), f64::from(399 - w.zy2)),
                "body {n}"
            );
        }
        let portrait = Framing::new(180, 320);
        let (top, bottom) = wipe_edges(260.0, 125.0, &portrait, Style::Classic);
        assert!(near(top, 261.0, 1e-9) && near(bottom, 274.0, 1e-9));
        let (top, bottom) = wipe_edges(0.0, 0.0, &portrait, Style::Classic);
        assert!(near(top, -274.074074 + 535.074074 / 261.0, 1e-6), "{top}");
        assert!(
            near(bottom, 674.074074 - 400.074074 / 126.0, 1e-6),
            "{bottom}"
        );
    }
}
