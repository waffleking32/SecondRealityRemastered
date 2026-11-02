//! Smooth's scene (spec §4.2, §4.4): the continuous camera, the spheres and
//! their soft shadows at any fractional frame, interpolated from the replay.
//!
//! The camera is `drawdots`' projection (`ASM.ASM:61-141`, port
//! `SecondRealityRust/bins/secondreality/src/parts/minvball.rs`'s
//! `project_xz`/`project_y`) in continuous form.

use crate::replay::{Dot, GRAVITY_BOTTOM, LAST_FRAME, Replay};

/// A sphere's radius in world units, horizontally: 4 reference units across
/// at w 36,000, the sprite's width at the scene's centre.
pub const BALL_RADIUS: f64 = 250.0;
/// The radius in world Y: `250 · 15/16`, the 16/15 fold that makes the
/// spheres round in square units (vertical focal 307.2 against 288).
pub const BALL_RADIUS_Y: f64 = 234.375;
/// The centre sits this far above the ball's `y`, so its bottom is at
/// `y + 87` and a ball at the bounce line 8,105 touches the floor at 8,192.
pub const CENTRE_DROP: f64 = 147.375;
/// `x = 160 + 288·u/w`.
pub const FOCAL_X: f64 = 288.0;
/// `row = 100 + 256·Y/w`.
pub const FOCAL_Y_ROWS: f64 = 256.0;
/// `w = 36000 + Z cos θ − X sin θ`: four times the source's `bp` (`+9000`).
pub const EYE_DEPTH: f64 = 36000.0;

/// The screen's centre column and the horizon row.
const CENTRE_X: f64 = 160.0;
const HORIZON_ROW: f64 = 100.0;
/// A 320×200 row is 1.2 reference units.
const ROW_UNITS: f64 = 1.2;
/// The floor plane shadows lie on (`ASM.ASM:98-105`).
const FLOOR_Y: f64 = 8192.0;
/// A ball is hidden while its `y` is below this, and a jump in `y` larger
/// than it is not interpolated (the five 16-bit wraps, ruling M2).
const WRAP_LIMIT: f64 = 16384.0;
/// `rot` steps a full circle in 1,024.
const ROT_STEPS: f64 = 1024.0;

/// The camera's rotation about the vertical axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub theta: f64,
}

impl Camera {
    /// The source's `rot` (1,024 a turn, unbounded) as an angle.
    pub fn from_rot(rot: f64) -> Camera {
        Camera {
            theta: std::f64::consts::TAU * rot / ROT_STEPS,
        }
    }
}

/// `(x_ref, row, w)` of the world point `(x, y, z)` (spec §4.2): `x_ref` in
/// reference units (a column), `row` in 320×200 rows. `None` if `w ≤ 0`
/// (never reached: `bp` stays in 3,252–14,763 over the run).
pub fn project(cam: Camera, x: f64, y: f64, z: f64) -> Option<[f64; 3]> {
    let (sin, cos) = cam.theta.sin_cos();
    let w = EYE_DEPTH + z * cos - x * sin;
    if w <= 0.0 {
        return None;
    }
    let u = x * cos + z * sin;
    Some([
        CENTRE_X + FOCAL_X * u / w,
        HORIZON_ROW + FOCAL_Y_ROWS * y / w,
        w,
    ])
}

/// One sphere on screen, in reference units (`x`, `y = 1.2·row`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub dot: u16,
    pub centre: [f32; 2],
    pub radius: f32,
    /// The continuous depth group, 0 (far, dim) to 15 (near, bright).
    pub group: f32,
    pub w: f32,
}

/// One shadow: the floor quad under a ball, its corners projected as
/// `(x_ref, y_ref, w)` for perspective-correct varyings, in the order
/// `(−, −), (+, −), (+, +), (−, +)` in world `(X, Z)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub dot: u16,
    pub corners: [[f32; 3]; 4],
    pub strength: f32,
}

/// The scene at fractional frame `f` (1..=2450): balls sorted far to near,
/// and their shadows.
pub fn scene(replay: &Replay, f: f64) -> (Vec<Ball>, Vec<Shadow>) {
    let mut balls = Vec::new();
    let mut shadows = Vec::new();
    scene_into(replay, f, &mut balls, &mut shadows);
    (balls, shadows)
}

/// [`scene`] into reused vectors (cleared first).
///
/// Spec §4.4: positions and the rotation are interpolated linearly between
/// frames `⌊f⌋` and `⌊f⌋ + 1`, except that the ball launched at `⌊f⌋ + 1` is
/// drawn at its launch position with its radius (and its shadow) scaled by
/// `fract(f)`, and a jump in `y` of more than 16,384 holds frame `⌊f⌋`. A
/// ball with `y > 16,384` is hidden.
///
/// # Panics
///
/// If `f` is not in 1..=2450.
pub fn scene_into(replay: &Replay, f: f64, balls: &mut Vec<Ball>, shadows: &mut Vec<Shadow>) {
    assert!(
        (1.0..=LAST_FRAME as f64).contains(&f),
        "frame {f} is outside 1..=2450"
    );
    balls.clear();
    shadows.clear();
    let n = f.floor() as usize;
    let (next, t) = if n >= LAST_FRAME {
        (LAST_FRAME, 0.0)
    } else {
        (n + 1, f - n as f64)
    };
    let (a, b) = (replay.frame(n), replay.frame(next));
    let lerp = |p: i16, q: i16| f64::from(p) + (f64::from(q) - f64::from(p)) * t;
    let cam = Camera::from_rot(lerp_i32(a.rot, b.rot, t));
    let launched = if next > n { b.launched } else { None };
    for (k, (da, db)) in a.dots.iter().zip(b.dots.iter()).enumerate() {
        let (pos, grow) = if launched == Some(k as u16) {
            (world(db), t)
        } else if (f64::from(db.y) - f64::from(da.y)).abs() > WRAP_LIMIT {
            (world(da), 1.0)
        } else {
            ([lerp(da.x, db.x), lerp(da.y, db.y), lerp(da.z, db.z)], 1.0)
        };
        if grow <= 0.0 || pos[1] > WRAP_LIMIT {
            continue;
        }
        let [x, y, z] = pos;
        let Some([cx, row, w]) = project(cam, x, y - CENTRE_DROP, z) else {
            continue;
        };
        let radius = FOCAL_X * BALL_RADIUS / w * grow;
        balls.push(Ball {
            dot: k as u16,
            centre: [cx as f32, (row * ROW_UNITS) as f32],
            radius: radius as f32,
            group: depth_group(w) as f32,
            w: w as f32,
        });
        if let Some(s) = shadow(cam, k as u16, pos, grow) {
            shadows.push(s);
        }
    }
    balls.sort_unstable_by(|p, q| q.w.total_cmp(&p.w));
}

fn lerp_i32(p: i32, q: i32, t: f64) -> f64 {
    f64::from(p) + (f64::from(q) - f64::from(p)) * t
}

fn world(d: &Dot) -> [f64; 3] {
    [f64::from(d.x), f64::from(d.y), f64::from(d.z)]
}

/// Spec §4.4's continuous depth group: `a = w/1024` (the source's
/// `bp >> 8`), `g = 15 − clamp((a − 31)·0.75 + 8, 0, 15)`.
pub fn depth_group(w: f64) -> f64 {
    15.0 - ((w / 1024.0 - 31.0) * 0.75 + 8.0).clamp(0.0, 15.0)
}

/// The floor disc under a ball at `pos`: radius `R·(1 + h/4000)`, strength
/// `0.6/(1 + h/2000)`, with `h` the ball's bottom's height above the floor;
/// both scaled by `grow`.
fn shadow(cam: Camera, dot: u16, pos: [f64; 3], grow: f64) -> Option<Shadow> {
    let [x, y, z] = pos;
    let h = (f64::from(GRAVITY_BOTTOM) - y).max(0.0);
    let r = BALL_RADIUS * (1.0 + h / 4000.0) * grow;
    let strength = 0.6 / (1.0 + h / 2000.0) * grow;
    let mut corners = [[0.0f32; 3]; 4];
    for (c, (sx, sz)) in
        corners
            .iter_mut()
            .zip([(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)])
    {
        let [px, row, w] = project(cam, x + sx * r, FLOOR_Y, z + sz * r)?;
        *c = [px as f32, (row * ROW_UNITS) as f32, w as f32];
    }
    Some(Shadow {
        dot,
        corners,
        strength: strength as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::{DOTS, project_xz, project_y};
    use std::sync::OnceLock;

    fn replay() -> &'static Replay {
        static R: OnceLock<Replay> = OnceLock::new();
        R.get_or_init(Replay::new)
    }

    fn ball(balls: &[Ball], dot: usize) -> Option<Ball> {
        balls.iter().copied().find(|b| b.dot as usize == dot)
    }

    /// The centre of `dot` at whole frame `f`'s state, with the camera at `rot`.
    fn centre_at(d: &Dot, rot: f64) -> [f64; 2] {
        let [x, row, _] = project(
            Camera::from_rot(rot),
            f64::from(d.x),
            f64::from(d.y) - CENTRE_DROP,
            f64::from(d.z),
        )
        .unwrap();
        [x, row * ROW_UNITS]
    }

    #[test]
    fn smooth_projection_matches_drawdots() {
        let p = project(Camera { theta: 0.0 }, 0.0, 0.0, 0.0).unwrap();
        assert_eq!(p, [160.0, 100.0, 36000.0]);

        let fr = replay().frame(403);
        assert_eq!(fr.rot, -249);
        let cam = Camera::from_rot(f64::from(fr.rot));
        let d = fr.dots[0];
        let [x, row, w] = project(cam, f64::from(d.x), f64::from(d.y), f64::from(d.z)).unwrap();
        assert!((x - 220.769).abs() < 0.01, "{x}");
        assert!((row - 88.780).abs() < 0.01, "{row}");
        assert!((w - 44881.56).abs() < 0.01, "{w}");
        let (sx, _, bp) = project_xz(d.x, d.z, fr.rot);
        assert_eq!(
            (sx, project_y(d.y, bp), 4 * i32::from(bp)),
            (220, 89, 44888)
        );

        let (mut worst_x, mut worst_row, mut worst_w) = (0.0f64, 0.0f64, 0.0f64);
        for d in fr.dots.iter() {
            let [x, row, w] = project(cam, f64::from(d.x), f64::from(d.y), f64::from(d.z)).unwrap();
            let (sx, _, bp) = project_xz(d.x, d.z, fr.rot);
            let irow = project_y(d.y, bp);
            let iw = 4.0 * f64::from(bp);
            worst_x = worst_x.max((x - f64::from(sx)).abs());
            worst_row = worst_row.max((row - f64::from(irow)).abs());
            worst_w = worst_w.max((w - iw).abs() / iw);
        }
        assert!(worst_x < 2.0, "x {worst_x}");
        assert!(worst_row < 1.5, "row {worst_row}");
        assert!(worst_w < 0.005, "w {worst_w}");
    }

    #[test]
    fn smooth_interpolates_between_frames() {
        let r = replay();
        let (a, b) = (r.frame(403), r.frame(404));
        let launched = b.launched.unwrap() as usize;
        let (balls, _) = scene(r, 403.5);
        let rot = (f64::from(a.rot) + f64::from(b.rot)) / 2.0;
        for k in [0usize, 1, 2, 100, 300] {
            assert_ne!(k, launched);
            let (da, db) = (a.dots[k], b.dots[k]);
            let [x, row, _] = project(
                Camera::from_rot(rot),
                (f64::from(da.x) + f64::from(db.x)) / 2.0,
                (f64::from(da.y) + f64::from(db.y)) / 2.0 - CENTRE_DROP,
                (f64::from(da.z) + f64::from(db.z)) / 2.0,
            )
            .unwrap();
            let got = ball(&balls, k).expect("present");
            assert!((f64::from(got.centre[0]) - x).abs() < 1e-3, "dot {k}");
            assert!(
                (f64::from(got.centre[1]) - row * ROW_UNITS).abs() < 1e-3,
                "dot {k}"
            );
            // And about halfway between the two frames' centres.
            let (ca, cb) = (
                centre_at(&da, f64::from(a.rot)),
                centre_at(&db, f64::from(b.rot)),
            );
            for i in 0..2 {
                let half = (ca[i] + cb[i]) / 2.0;
                assert!(
                    (f64::from(got.centre[i]) - half).abs() < 0.05,
                    "dot {k} axis {i}"
                );
            }
        }
        let got = ball(&balls, launched).expect("the launched ball grows in");
        let (full, _) = scene(r, 404.0);
        let full = ball(&full, launched).unwrap();
        assert!((got.radius - full.radius / 2.0).abs() < 1e-4);
        assert_eq!(got.centre, full.centre);
        // At the whole frame 403 the launched ball's old self is gone.
        let (at403, _) = scene(r, 403.0);
        assert!(ball(&at403, launched).is_none());
    }

    #[test]
    fn smooth_hides_the_wraps() {
        let r = replay();
        for f in [2362.0, 2362.25, 2362.5, 2362.99] {
            let (balls, shadows) = scene(r, f);
            assert!(ball(&balls, 58).is_none(), "f {f}");
            assert!(shadows.iter().all(|s| s.dot != 58), "f {f}");
        }
        for f in [2361.5, 2363.5] {
            assert!(ball(&scene(r, f).0, 58).is_some(), "f {f}");
        }
        let mut f = 2200.0;
        while f < LAST_FRAME as f64 {
            let g = f + 0.25;
            let (a, _) = scene(r, f);
            let (b, _) = scene(r, g);
            let launched_between = (f.floor() as usize + 1..=g.ceil() as usize)
                .filter(|&n| n <= LAST_FRAME)
                .filter_map(|n| r.frame(n).launched)
                .collect::<Vec<_>>();
            for x in &a {
                let Some(y) = ball(&b, x.dot as usize) else {
                    continue;
                };
                if launched_between.contains(&x.dot) {
                    continue;
                }
                let d = ((x.centre[0] - y.centre[0]).powi(2) + (x.centre[1] - y.centre[1]).powi(2))
                    .sqrt();
                assert!(d < 40.0, "dot {} moved {d} from f {f}", x.dot);
            }
            f = g;
        }
    }

    #[test]
    fn balls_are_sorted_far_to_near() {
        let (balls, shadows) = scene(replay(), 1303.0);
        assert!(balls.len() > DOTS / 2);
        assert_eq!(balls.len(), shadows.len());
        assert!(balls.windows(2).all(|p| p[0].w >= p[1].w));
        assert!(balls[0].w > balls[balls.len() - 1].w);
    }
}
