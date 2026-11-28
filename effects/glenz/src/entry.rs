//! Smooth's fall-in from above a tall frame's top edge (review round 5,
//! ruling R5-G1).
//!
//! The source drops the first solid from rest at `ypos = −9000` (frame 0,
//! `MAIN.C:273`), which projects just above row 0: off screen in 4:3 and in
//! every wider frame, but inside a frame narrower than 4:3, whose visible
//! extent reaches above row 0 (`fit_inside(320, 240)`). There the solid
//! appeared at tick 1160, at rest, cut by nothing.
//!
//! In such a frame smooth drops it instead from rest at the height where
//! its bounding sphere lies just above the frame's top edge, as one
//! free fall of constant acceleration that reaches the source's lowest
//! point before the first bounce (frame 149, `ypos −413`) at the source's
//! moment and speed (115 a frame). From there on everything is the source's:
//! the landing at frame 150, the bounces and the rest. The longer fall
//! takes longer, so it starts before the main loop, during the plate's rest,
//! and, with the same landing speed over a longer drop, its acceleration is
//! lower than the source's 31/40 a frame² (0.49 at 9:16).
//!
//! Why not keep the source's fall below row 0 and add the extra height
//! above it: the source's fall starts from rest, so the only fall of the
//! source's gravity through its position and speed at any frame is the
//! source's own; meeting it continuously from higher means a far lower
//! acceleration above (1/8 of it at 9:16, for 5 s) and then a sudden
//! jump to full gravity in the middle of a tall frame.

use crate::model::POINTS;
use crate::physics::MainFrame;

/// The projection's centre row and its scale (`INIT_320X200`).
const ROW_CENTRE: f64 = 130.0;
const ROW_SCALE: f64 = 213.0;
/// The reference frame's height in square units, and a 200-line row's.
const REF_H: f64 = 240.0;
const ROW: f64 = 1.2;
/// `zpos` (`MAIN.C:277`).
const ZPOS: f64 = 7500.0;
/// `ypos + 1500` (`MAIN.C:606`).
const Y_OFFSET: f64 = 1500.0;
/// The scale the first solid falls at, before the jello (`MAIN.C:281`).
const FALL_SCALE: f64 = 120.0;

/// The 200-line reference row at the top edge of a frame whose
/// `fit_inside(320, 240)` height is `eh` square units: 0 at 4:3 and wider,
/// negative for a narrower frame (−137.0 at 9:16).
pub fn top_row(eh: f64) -> f64 {
    (REF_H - eh) / 2.0 / ROW
}

/// The first solid's vertical offset at `ypos` before frame 900:
/// `ypos + 1500` (`oyp` is 0).
pub fn offset_y(ypos: f64) -> f64 {
    ypos + Y_OFFSET
}

/// The lowest projected row of the first solid's bounding sphere at `ypos`
/// (radius `5000·√3·120/512`, no offsets: before frame 900): the row of
/// the sphere's lower tangent through the eye.
pub fn sphere_bottom_row(ypos: f64) -> f64 {
    let radius = POINTS
        .iter()
        .map(|p| (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt())
        .fold(0.0, f64::max)
        * FALL_SCALE
        / 512.0;
    let y = ypos + Y_OFFSET;
    let distance = y.hypot(ZPOS);
    let angle = y.atan2(ZPOS) + (radius / distance).asin();
    ROW_CENTRE + ROW_SCALE * angle.tan()
}

/// The lowest `ypos` at which the bounding sphere lies wholly above `row`.
pub fn hidden_ypos(row: f64) -> f64 {
    // `sphere_bottom_row` rises with `ypos` over this range.
    let (mut high, mut low) = (-1.0e6, -1500.0);
    for _ in 0..200 {
        let mid = (high + low) / 2.0;
        if sphere_bottom_row(mid) <= row {
            high = mid;
        } else {
            low = mid;
        }
    }
    high
}

/// The source's lowest frame before the first bounce: the last frame
/// `ypos` grows into (149).
pub fn lowest_frame(frames: &[MainFrame]) -> usize {
    (1..frames.len() - 1)
        .find(|&k| frames[k + 1].ypos <= frames[k].ypos)
        .expect("the solid lands")
}

/// Smooth's first fall for one frame shape: `ypos` before the source's
/// lowest frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fall {
    /// The source's lowest frame, and its `ypos` and speed into it.
    pub join: f64,
    join_ypos: f64,
    join_speed: f64,
    /// The constant acceleration, per frame².
    pub accel: f64,
    /// The (fractional, maybe negative) main frame the fall starts at.
    pub start: f64,
}

impl Fall {
    /// The fall for a frame whose top edge is at `row`, or `None` where the
    /// source's own start is already hidden (4:3 and wider). `earliest` is
    /// the first main frame the solid may be drawn at (negative: before the
    /// main loop); if the fall from rest would need to start before it, it
    /// starts there already moving, still above the edge.
    pub fn new(frames: &[MainFrame], row: f64, earliest: f64) -> Option<Fall> {
        let start_ypos = hidden_ypos(row);
        if start_ypos >= f64::from(frames[0].ypos) {
            return None;
        }
        let join = lowest_frame(frames);
        let join_ypos = f64::from(frames[join].ypos);
        let join_speed = join_ypos - f64::from(frames[join - 1].ypos);
        let length = join_ypos - start_ypos;
        // From rest, `length = speed·T/2`.
        let duration = (2.0 * length / join_speed).min(join as f64 - earliest);
        let accel = 2.0 * (join_speed * duration - length) / (duration * duration);
        Some(Fall {
            join: join as f64,
            join_ypos,
            join_speed,
            accel,
            start: join as f64 - duration,
        })
    }

    /// `ypos` at main frame `f ≤ join`; before the start, the start's.
    pub fn ypos(&self, f: f64) -> f64 {
        let s = (self.join - f).clamp(0.0, self.join - self.start);
        self.join_ypos - self.join_speed * s + self.accel / 2.0 * s * s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{replay, tests::FC_BACKPAL};

    const PORTRAIT: f64 = 320.0 * 16.0 / 9.0;

    #[test]
    fn the_top_row_is_zero_at_4_3_and_rises_in_a_tall_frame() {
        assert_eq!(top_row(240.0), 0.0);
        assert!((top_row(PORTRAIT) + 137.04).abs() < 0.01);
    }

    #[test]
    fn only_a_frame_narrower_than_4_3_gets_a_new_fall() {
        let frames = replay(FC_BACKPAL);
        assert!(sphere_bottom_row(-9000.0) <= 0.0);
        assert!(Fall::new(&frames, 0.0, -227.0).is_none());
        assert!(Fall::new(&frames, top_row(320.0), -227.0).is_some());
        assert!(Fall::new(&frames, top_row(PORTRAIT), -227.0).is_some());
    }

    #[test]
    fn the_fall_starts_hidden_from_rest_and_meets_the_source_at_its_lowest_frame() {
        let frames = replay(FC_BACKPAL);
        assert_eq!(lowest_frame(&frames), 149);
        let fall = Fall::new(&frames, top_row(PORTRAIT), -227.0).unwrap();
        assert_eq!(fall.join, 149.0);
        assert_eq!(fall.ypos(149.0), -413.0);
        let into = (fall.ypos(149.0) - fall.ypos(149.0 - 1e-6)) / 1e-6;
        assert!((into - 115.0).abs() < 1e-3, "speed into the bounce {into}");
        let at_rest = (fall.ypos(fall.start + 1e-6) - fall.ypos(fall.start)) / 1e-6;
        assert!(at_rest.abs() < 1e-3, "starts from rest: {at_rest}");
        assert!(sphere_bottom_row(fall.ypos(fall.start)) <= top_row(PORTRAIT));
        assert!(fall.start > -227.0 && fall.start < 0.0, "{fall:?}");
        assert!(fall.accel > 0.3 && fall.accel < 31.0 / 40.0, "{fall:?}");
    }

    #[test]
    fn a_fall_that_would_start_too_early_starts_moving() {
        let frames = replay(FC_BACKPAL);
        let row = top_row(320.0 * 4.0);
        let fall = Fall::new(&frames, row, -227.0).unwrap();
        assert_eq!(fall.start, -227.0);
        assert!(sphere_bottom_row(fall.ypos(fall.start)) <= row);
        assert_eq!(fall.ypos(149.0), -413.0);
        let into = (fall.ypos(149.0) - fall.ypos(149.0 - 1e-6)) / 1e-6;
        assert!((into - 115.0).abs() < 1e-3);
        assert!(fall.accel > 0.0);
    }
}
