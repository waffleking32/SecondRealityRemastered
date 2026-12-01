//! The glyph outline tracer: a glyph's ink, as whole font pixels, to closed outlines of
//! straight lines and round fillets, in the manner of a vector font drawn over the pixel art.
//!
//! 1. [`loops`]: the ink's boundary as loops of unit lattice steps, ink on the right of
//!    travel (y down), diagonal ink neighbours joined.
//! 2. [`runs`]: each loop as runs of one direction.
//! 3. [`groups`]: the runs partitioned into straight pieces. A run whose two turns bend the
//!    same way (a "U": the flat side of a stroke, a serif's face) is a piece of its own and
//!    stays exactly where the pixels put it. The runs between are staircases; each is cut
//!    into the fewest regular steps (one axis's runs all 1 long, the other's within 1 of each
//!    other), least-squares error breaking ties, and the evener split breaking equal errors.
//! 4. [`fit`]: each piece is the line through its runs' midpoints, so a staircase's line
//!    runs through the middle of its steps and keeps its area.
//! 5. [`outline`]: neighbouring lines meet at their intersection (or, nearly parallel, at the
//!    junction's projection on both). A bend of [`SHARP_DEGREES`] or more stays a corner;
//!    a gentler one is a quadratic fillet over up to half of each side, so curves read as
//!    curves and serifs keep their square ends.
//! 6. [`flatten`]: fillets to [`FILLET_STEPS`] line segments.
//!
//! Clean-room: written from the description above, no tracer's code was used.

/// A bend at least this sharp, in degrees in units, stays a corner.
pub const SHARP_DEGREES: f64 = 70.0;
/// A bend at least this sharp, in degrees in units, is a corner whatever its pixel.
pub const TERMINAL_DEGREES: f64 = 110.0;
/// A fillet's sides are at most this many times each other.
const FILLET_RATIO: f64 = 2.0;
/// Line segments per flattened fillet.
pub const FILLET_STEPS: usize = 8;

type P = [f64; 2];
type Step = ([i32; 2], [i32; 2]);

/// The boundary loops of `ink` over `w` × `h` font pixels, as lattice points (a pixel's
/// top-left is its own (x, y)), one per unit step, ink on the right of travel.
pub fn loops(ink: &dyn Fn(i32, i32) -> bool, w: i32, h: i32) -> Vec<Vec<[i32; 2]>> {
    let mut edges = std::collections::BTreeSet::<Step>::new();
    for y in 0..h {
        for x in 0..w {
            if !ink(x, y) {
                continue;
            }
            if !ink(x, y - 1) {
                edges.insert(([x, y], [1, 0]));
            }
            if !ink(x + 1, y) {
                edges.insert(([x + 1, y], [0, 1]));
            }
            if !ink(x, y + 1) {
                edges.insert(([x + 1, y + 1], [-1, 0]));
            }
            if !ink(x - 1, y) {
                edges.insert(([x, y + 1], [0, -1]));
            }
        }
    }
    let mut out = Vec::new();
    while let Some(&start) = edges.iter().next() {
        let (mut p, mut d) = start;
        let mut pts = Vec::new();
        loop {
            edges.remove(&(p, d));
            pts.push(p);
            let q = [p[0] + d[0], p[1] + d[1]];
            // At a vertex two ink pixels share only diagonally, turning left keeps the
            // loop on the ink's side: diagonal neighbours are one shape.
            let left = [d[1], -d[0]];
            let right = [-d[1], d[0]];
            let next = [left, d, right]
                .into_iter()
                .find(|&nd| edges.contains(&(q, nd)) || (q, nd) == start)
                .expect("a boundary loop closes");
            p = q;
            d = next;
            if (p, d) == start {
                break;
            }
        }
        out.push(pts);
    }
    out
}

/// One run: its start, unit direction and length in steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub start: [i32; 2],
    pub dir: [i32; 2],
    pub len: i32,
}

/// A loop's runs, cyclic, the first starting at a corner.
pub fn runs(pts: &[[i32; 2]]) -> Vec<Run> {
    let n = pts.len();
    let dir = |i: usize| {
        let (a, b) = (pts[i % n], pts[(i + 1) % n]);
        [b[0] - a[0], b[1] - a[1]]
    };
    let s = (0..n)
        .find(|&i| dir(i) != dir(i + n - 1))
        .expect("a loop turns");
    let mut out = Vec::new();
    let mut i = s;
    loop {
        let d = dir(i);
        let mut len = 0;
        while dir(i + len as usize) == d && (len as usize) < n {
            len += 1;
            if (i + len as usize) % n == s {
                break;
            }
        }
        out.push(Run {
            start: pts[i % n],
            dir: d,
            len,
        });
        i += len as usize;
        if i % n == s {
            break;
        }
    }
    out
}

fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn icross(a: [i32; 2], b: [i32; 2]) -> i32 {
    a[0] * b[1] - a[1] * b[0]
}

/// Whether `rs` is one regular staircase (or a single run).
fn regular(rs: &[Run]) -> bool {
    if rs.len() == 1 {
        return true;
    }
    let a: Vec<i32> = rs.iter().step_by(2).map(|r| r.len).collect();
    let b: Vec<i32> = rs.iter().skip(1).step_by(2).map(|r| r.len).collect();
    let ones = |v: &[i32]| v.iter().all(|&l| l == 1);
    let major = match (ones(&a), ones(&b)) {
        (true, true) => return true,
        (_, true) => a,
        (true, _) => b,
        _ => return false,
    };
    let (lo, hi) = (*major.iter().min().unwrap(), *major.iter().max().unwrap());
    // An end step longer than every step between is where a flat begins (a serif's top
    // meeting a diagonal), not part of the slope: a staircase does not swallow it.
    let n = major.len();
    let flat_end = n >= 3 && {
        let inner = *major[1..n - 1].iter().max().unwrap();
        major[0] > inner || major[n - 1] > inner
    };
    hi - lo <= 1 && !(n == 1 && major[0] > 2) && !flat_end
}

fn midpoint(r: &Run) -> P {
    let l = f64::from(r.len) / 2.0;
    [
        f64::from(r.start[0]) + f64::from(r.dir[0]) * l,
        f64::from(r.start[1]) + f64::from(r.dir[1]) * l,
    ]
}

/// The two pixels either side of a run's unit steps: (ink side, outside), per step.
fn step_pixels(r: &Run) -> impl Iterator<Item = ([i32; 2], [i32; 2])> + '_ {
    let (d, out) = (r.dir, [r.dir[1], -r.dir[0]]);
    (0..r.len).map(move |k| {
        // The step's midpoint, doubled to stay on the integers.
        let m = [
            2 * (r.start[0] + k * d[0]) + d[0],
            2 * (r.start[1] + k * d[1]) + d[1],
        ];
        let pixel = |side: [i32; 2]| {
            [
                (m[0] + side[0]).div_euclid(2),
                (m[1] + side[1]).div_euclid(2),
            ]
        };
        (pixel([-out[0], -out[1]]), pixel(out))
    })
}

/// A straight piece: a point on its line and its unit direction along travel.
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub at: P,
    pub dir: P,
}

/// The line through `rs`'s midpoints, oriented along travel.
pub fn fit(rs: &[Run]) -> Line {
    let ms: Vec<P> = rs.iter().map(midpoint).collect();
    principal(&ms, [f64::from(rs[0].dir[0]), f64::from(rs[0].dir[1])])
}

/// The squared error of `rs`'s run midpoints about their best line (the smaller eigenvalue
/// of their scatter): the grouping's measure. The midpoints are half-integers, so the
/// scatter is summed in integers and only a square root touches floating point: the value
/// has the same bits on every platform and is exactly 0 for collinear midpoints. (Measured
/// through `atan2`, `cos` and `sin`, two exact fits tied on rounding noise, and the C
/// library decided the grouping: Windows drew other outlines than Linux and macOS.)
fn midpoint_error(rs: &[Run]) -> f64 {
    let n = rs.len() as i128;
    let (mut sx, mut sy, mut sxx, mut sxy, mut syy) = (0i128, 0i128, 0i128, 0i128, 0i128);
    for r in rs {
        // The midpoint, doubled.
        let x = i128::from(2 * r.start[0] + r.dir[0] * r.len);
        let y = i128::from(2 * r.start[1] + r.dir[1] * r.len);
        sx += x;
        sy += y;
        sxx += x * x;
        sxy += x * y;
        syy += y * y;
    }
    // 4n times the midpoints' scatter matrix [a b; b c].
    let (a, b, c) = (n * sxx - sx * sx, n * sxy - sx * sy, n * syy - sy * sy);
    if a * c == b * b {
        return 0.0;
    }
    let root = (((a - c) * (a - c) + 4 * b * b) as f64).sqrt();
    ((a + c) as f64 - root) / (8 * n) as f64
}

/// The principal axis of `ms`, oriented along travel (first to last point); for a single
/// point, the line along `along`.
fn principal(ms: &[P], along: P) -> Line {
    let n = ms.len() as f64;
    let c = [
        ms.iter().map(|p| p[0]).sum::<f64>() / n,
        ms.iter().map(|p| p[1]).sum::<f64>() / n,
    ];
    if ms.len() == 1 {
        return Line { at: c, dir: along };
    }
    let (mut sxx, mut syy, mut sxy) = (0.0, 0.0, 0.0);
    for p in ms {
        let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
        sxx += dx * dx;
        syy += dy * dy;
        sxy += dx * dy;
    }
    let th = 0.5 * (2.0 * sxy).atan2(sxx - syy);
    let mut dir = [th.cos(), th.sin()];
    let (first, last) = (ms[0], ms[ms.len() - 1]);
    let travel = [last[0] - first[0], last[1] - first[1]];
    let travel = if travel[0].hypot(travel[1]) > 1e-9 {
        travel
    } else {
        along
    };
    if dir[0] * travel[0] + dir[1] * travel[1] < 0.0 {
        dir = [-dir[0], -dir[1]];
    }
    Line { at: c, dir }
}

/// The runs partitioned into straight pieces, as index lists in loop order.
pub fn groups(runs: &[Run]) -> Vec<Vec<usize>> {
    let n = runs.len();
    let turn = |i: usize| icross(runs[(i + n - 1) % n].dir, runs[i % n].dir);
    let is_u = |i: usize| turn(i) == turn(i + 1);
    let s = (0..n).find(|&i| is_u(i)).expect("a loop has a U run");
    let mut out = Vec::new();
    let mut chain: Vec<usize> = Vec::new();
    let flush = |chain: &mut Vec<usize>, out: &mut Vec<Vec<usize>>| {
        if chain.is_empty() {
            return;
        }
        let m = chain.len();
        // best[k]: (pieces, error, spread, cut) of the first k runs. The spread, Σ runs² over
        // the pieces, settles equal errors for the evener split: where two exact lines
        // meet in a run that fits both, a shape and its mirror image group alike.
        let mut best: Vec<Option<(usize, f64, usize, usize)>> = vec![None; m + 1];
        best[0] = Some((0, 0.0, 0, 0));
        for k in 1..=m {
            for j in 0..k {
                let Some((count, err, spread, _)) = best[j] else {
                    continue;
                };
                let rs: Vec<Run> = chain[j..k].iter().map(|&i| runs[i]).collect();
                if !regular(&rs) {
                    continue;
                }
                let cand = (
                    count + 1,
                    err + midpoint_error(&rs),
                    spread + (k - j) * (k - j),
                    j,
                );
                let better = match best[k] {
                    None => true,
                    Some((c, e, s, _)) => (cand.0, cand.1, cand.2) < (c, e, s),
                };
                if better {
                    best[k] = Some(cand);
                }
            }
        }
        let mut cuts = Vec::new();
        let mut k = m;
        while k > 0 {
            let j = best[k].expect("single runs are regular").3;
            cuts.push((j, k));
            k = j;
        }
        for (j, k) in cuts.into_iter().rev() {
            out.push(chain[j..k].to_vec());
        }
        chain.clear();
    };
    for i in (0..n).map(|k| (s + k) % n) {
        if is_u(i) {
            flush(&mut chain, &mut out);
            out.push(vec![i]);
        } else {
            chain.push(i);
        }
    }
    flush(&mut chain, &mut out);
    out
}

/// A path segment in units: a line to a point, or a quadratic (control, end).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Line(P),
    Quad(P, P),
}

/// A polygon's signed area: positive for a loop round ink, negative round a hole.
pub fn area(poly: &[P]) -> f64 {
    (0..poly.len())
        .map(|i| cross(poly[i], poly[(i + 1) % poly.len()]))
        .sum::<f64>()
        / 2.0
}

/// One loop's closed path in units (`pixel` per font pixel), from its runs, and the
/// signed area of the polygon of its lines (the area the fillets cut into).
pub fn outline(runs: &[Run], cover: &dyn Fn(i32, i32) -> f64, pixel: [f64; 2]) -> (Vec<Seg>, f64) {
    let gs = groups(runs);
    let m = gs.len();
    // The grey levels. Every unit step of the boundary has an ink pixel on its right and an
    // outside pixel on its left; each pixel's excess over the tracer's call (coverage − 1
    // for ink, coverage for outside) is shared evenly between the steps it borders, and a
    // step's point (its midpoint) moves out along the step's normal by the shares of its
    // two pixels. For a straight anti-aliased edge that is `a + b − 1`, where the edge
    // crosses the pair; summed over the steps it is the coverage the binary ink lacks, so
    // the lines keep the glyph's area. Each piece's line is then fitted through its steps'
    // points, so even a single run tilts where the greys say its edge leans (the inner
    // edges of CRED's A). Art of full and empty pixels moves no point.
    let mut steps = std::collections::BTreeMap::<[i32; 2], (u32, bool)>::new();
    for r in runs {
        for (a, b) in step_pixels(r) {
            steps.entry(a).or_insert((0, true)).0 += 1;
            steps.entry(b).or_insert((0, false)).0 += 1;
        }
    }
    let share = |p: [i32; 2]| {
        let (n, ink) = steps[&p];
        let c = cover(p[0], p[1]);
        (if ink { c - 1.0 } else { c }) / f64::from(n)
    };
    let lines: Vec<Line> = gs
        .iter()
        .map(|g| {
            let rs: Vec<Run> = g.iter().map(|&i| runs[i]).collect();
            // The piece's own line and outward normal (left of travel). A staircase's steps
            // are more than its length: each point moves `steps/length` times its shares,
            // so the line moves (Σ shares)/length, which is the area they stand for.
            let base = fit(&rs);
            let out = [base.dir[1], -base.dir[0]];
            let (first, last) = (rs[0], rs[rs.len() - 1]);
            let end = [
                last.start[0] + last.dir[0] * last.len,
                last.start[1] + last.dir[1] * last.len,
            ];
            let length =
                f64::from(end[0] - first.start[0]).hypot(f64::from(end[1] - first.start[1]));
            let count: i32 = rs.iter().map(|r| r.len).sum();
            let gain = f64::from(count) / length;
            let points: Vec<P> = rs
                .iter()
                .flat_map(|r| {
                    step_pixels(r).enumerate().map(move |(k, (a, b))| {
                        let t = k as f64 + 0.5;
                        let mid = [
                            f64::from(r.start[0]) + f64::from(r.dir[0]) * t,
                            f64::from(r.start[1]) + f64::from(r.dir[1]) * t,
                        ];
                        (mid, a, b)
                    })
                })
                .map(|(mid, a, b)| {
                    let shift = (share(a) + share(b)) * gain;
                    [mid[0] + out[0] * shift, mid[1] + out[1] * shift]
                })
                .collect();
            principal(&points, base.dir)
        })
        .collect();
    // Vertex a is where line a meets line a + 1.
    let verts: Vec<P> = (0..m)
        .map(|a| {
            let (l1, l2) = (lines[a], lines[(a + 1) % m]);
            let js = runs[gs[(a + 1) % m][0]].start;
            let j = [f64::from(js[0]), f64::from(js[1])];
            let den = cross(l1.dir, l2.dir);
            if den.abs() > 0.05 {
                let t = cross([l2.at[0] - l1.at[0], l2.at[1] - l1.at[1]], l2.dir) / den;
                let v = [l1.at[0] + t * l1.dir[0], l1.at[1] + t * l1.dir[1]];
                if (v[0] - j[0]).abs().max((v[1] - j[1]).abs()) <= 1.5 {
                    return v;
                }
            }
            let proj = |l: Line| {
                let t = (j[0] - l.at[0]) * l.dir[0] + (j[1] - l.at[1]) * l.dir[1];
                [l.at[0] + t * l.dir[0], l.at[1] + t * l.dir[1]]
            };
            let (q1, q2) = (proj(l1), proj(l2));
            [(q1[0] + q2[0]) / 2.0, (q1[1] + q2[1]) / 2.0]
        })
        .map(|v| [v[0] * pixel[0], v[1] * pixel[1]])
        .collect();
    let unit = |a: P, b: P| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        if l > 1e-9 {
            ([dx / l, dy / l], l)
        } else {
            ([0.0, 0.0], l)
        }
    };
    let prev = |k: usize| verts[(k + m - 1) % m];
    let next = |k: usize| verts[(k + 1) % m];
    let sharp: Vec<bool> = (0..m)
        .map(|k| {
            let (din, _) = unit(prev(k), verts[k]);
            let (dout, _) = unit(verts[k], next(k));
            let dot = (din[0] * dout[0] + din[1] * dout[1]).clamp(-1.0, 1.0);
            // The pixel in the corner the junction turns round: ink at a convex turn, the
            // notch at a concave one. Grey there means the artist rounded the corner.
            let (last, first) = (runs[*gs[k].last().unwrap()], runs[gs[(k + 1) % m][0]]);
            let (d1, d2, j) = (last.dir, first.dir, first.start);
            let c = cover(
                j[0] + (d2[0] - d1[0] - 1) / 2,
                j[1] + (d2[1] - d1[1] - 1) / 2,
            );
            let square = if icross(d1, d2) > 0 {
                c >= 0.99
            } else {
                c <= 0.01
            };
            // Two staircases meeting are a curve turning fast (the inside of a bowl), never
            // a corner: pixel art draws its corners with a flat run on at least one side.
            let staircases = gs[k].len() > 1 && gs[(k + 1) % m].len() > 1;
            // A bend of TERMINAL_DEGREES or more is a stroke's acute end (a diagonal cut by
            // the baseline): its corner pixel is grey only because the diagonal is anti-
            // aliased, and a fillet there would blunt the stroke.
            let bend = dot.acos().to_degrees();
            !staircases && (bend >= TERMINAL_DEGREES || (square && bend >= SHARP_DEGREES))
        })
        .collect();
    let mut path = Vec::with_capacity(2 * m);
    for k in 0..m {
        let cur = verts[k];
        if sharp[k] {
            path.push(Seg::Line(cur));
            continue;
        }
        let (din, lin) = unit(prev(k), cur);
        let (dout, lout) = unit(cur, next(k));
        let ain = if sharp[(k + m - 1) % m] {
            lin
        } else {
            lin / 2.0
        };
        let aout = if sharp[(k + 1) % m] { lout } else { lout / 2.0 };
        let cin = ain.min(FILLET_RATIO * aout);
        let cout = aout.min(FILLET_RATIO * ain);
        path.push(Seg::Line([cur[0] - din[0] * cin, cur[1] - din[1] * cin]));
        path.push(Seg::Quad(
            cur,
            [cur[0] + dout[0] * cout, cur[1] + dout[1] * cout],
        ));
    }
    (path, area(&verts))
}

/// A closed path as a polygon (its last point closes onto its first).
pub fn flatten(path: &[Seg]) -> Vec<P> {
    let end = |s: &Seg| match *s {
        Seg::Line(p) | Seg::Quad(_, p) => p,
    };
    let mut cur = end(path.last().expect("a path has segments"));
    let mut out = Vec::new();
    for s in path {
        match *s {
            Seg::Line(p) => out.push(p),
            Seg::Quad(c, p) => {
                for i in 1..=FILLET_STEPS {
                    let t = i as f64 / FILLET_STEPS as f64;
                    let (a, b, d) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
                    out.push([
                        a * cur[0] + b * c[0] + d * p[0],
                        a * cur[1] + b * c[1] + d * p[1],
                    ]);
                }
            }
        }
        cur = end(s);
    }
    out.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12);
    out
}

/// `poly` moved `by` units outward (left of travel, away from the ink), each vertex along
/// its mitre, the mitre capped at 3×.
fn offset(poly: &[P], by: f64) -> Vec<P> {
    let n = poly.len();
    let normal = |i: usize| {
        let (a, b) = (poly[i % n], poly[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy).max(1e-12);
        [dy / l, -dx / l]
    };
    (0..n)
        .map(|i| {
            let (a, b) = (normal(i + n - 1), normal(i));
            let k = 1.0 + a[0] * b[0] + a[1] * b[1];
            let mut m = [(a[0] + b[0]) / k.max(1e-12), (a[1] + b[1]) / k.max(1e-12)];
            let len = m[0].hypot(m[1]);
            if len > 3.0 {
                m = [m[0] * 3.0 / len, m[1] * 3.0 / len];
            }
            [poly[i][0] + by * m[0], poly[i][1] + by * m[1]]
        })
        .collect()
}

/// The largest hole, in font pixels, that can be shading rather than a counter.
pub const SHADING_PIXELS: i32 = 2;

/// Whether loop `l` is a hole of at most [`SHADING_PIXELS`] pixels, every one of them
/// grey: a dark touch inside a stroke (ALKU's r has one in its ball terminal), not a
/// counter. It is left out, so the stroke is drawn whole.
fn shading(
    l: &[[i32; 2]],
    cover: &dyn Fn(i32, i32) -> f64,
    is_ink: &dyn Fn(i32, i32) -> bool,
) -> bool {
    let n = l.len();
    let twice: i32 = (0..n)
        .map(|i| l[i][0] * l[(i + 1) % n][1] - l[(i + 1) % n][0] * l[i][1])
        .sum();
    if twice >= 0 || -twice > 2 * SHADING_PIXELS {
        return false;
    }
    let (x0, x1) = (
        l.iter().map(|p| p[0]).min().unwrap(),
        l.iter().map(|p| p[0]).max().unwrap(),
    );
    let (y0, y1) = (
        l.iter().map(|p| p[1]).min().unwrap(),
        l.iter().map(|p| p[1]).max().unwrap(),
    );
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .filter(|&(x, y)| !is_ink(x, y))
        .all(|(x, y)| cover(x, y) > 0.0)
}

/// Every polygon of the glyph of coverage `cover` (0 off the glyph) over `w` × `h` font
/// pixels, its ink the pixels of coverage at least `ink`, in units.
///
/// The lines are placed to keep the ink's area; the fillets cut into it (a quadratic takes
/// a third of the corner it rounds). Each loop gives that area back: it moves out by
/// (line polygon's area − path's area) / perimeter, so a round letter keeps its weight.
pub fn polygons(
    cover: &dyn Fn(i32, i32) -> f64,
    ink: f64,
    w: i32,
    h: i32,
    pixel: [f64; 2],
) -> Vec<Vec<P>> {
    let is_ink = |x: i32, y: i32| cover(x, y) >= ink;
    loops(&is_ink, w, h)
        .iter()
        .filter(|l| !shading(l, cover, &is_ink))
        .map(|l| {
            let (path, lines_area) = outline(&runs(l), cover, pixel);
            let poly = flatten(&path);
            let perimeter: f64 = (0..poly.len())
                .map(|i| {
                    let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                    (b[0] - a[0]).hypot(b[1] - a[1])
                })
                .sum();
            offset(&poly, (lines_area - area(&poly)) / perimeter)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink_of<'a>(rows: &'a [&'a str]) -> impl Fn(i32, i32) -> bool + 'a {
        move |x, y| {
            y >= 0
                && x >= 0
                && (y as usize) < rows.len()
                && rows[y as usize].as_bytes().get(x as usize) == Some(&b'#')
        }
    }

    fn cover_of<'a>(rows: &'a [&'a str]) -> impl Fn(i32, i32) -> f64 + 'a {
        let ink = ink_of(rows);
        move |x, y| if ink(x, y) { 1.0 } else { 0.0 }
    }

    /// The run lengths of each piece of `rows`' one loop that holds more than one run.
    fn staircases(rows: &[&str]) -> Vec<Vec<i32>> {
        let ls = loops(&ink_of(rows), rows[0].len() as i32, rows.len() as i32);
        assert_eq!(ls.len(), 1);
        let rs = runs(&ls[0]);
        groups(&rs)
            .iter()
            .filter(|g| g.len() > 1)
            .map(|g| g.iter().map(|&i| rs[i].len).collect())
            .collect()
    }

    #[test]
    fn a_run_two_exact_lines_share_goes_to_the_evener_split() {
        // A 45° staircase meets a 1:2 one: steps 1 1 1 1 2 1, and the fourth fits both
        // lines exactly. A shape and its mirror image cut it alike, three runs a side.
        let shape = ["#...", "##..", "###.", "###.", "####"];
        let mirror: Vec<String> = shape.iter().map(|r| r.chars().rev().collect()).collect();
        let mirror: Vec<&str> = mirror.iter().map(String::as_str).collect();
        assert_eq!(staircases(&shape), [vec![1, 1, 1], vec![1, 2, 1]]);
        assert_eq!(staircases(&mirror), [vec![1, 2, 1], vec![1, 1, 1]]);
    }

    #[test]
    fn the_grouping_error_is_exact() {
        let run = |start, dir, len| Run { start, dir, len };
        // Midpoints (0.5, 0), (1, 1), (1.5, 2): one line.
        let line = [
            run([0, 0], [1, 0], 1),
            run([1, 0], [0, 1], 2),
            run([1, 2], [1, 0], 1),
        ];
        assert_eq!(midpoint_error(&line), 0.0);
        // Steps 1 1 1 2 1 bend: the value is the principal-axis fit's, and its mirror
        // image's to the bit.
        let bent = |sx: i32| {
            [
                run([0, 0], [0, 1], 1),
                run([0, 1], [sx, 0], 1),
                run([sx, 1], [0, 1], 1),
                run([sx, 2], [sx, 0], 2),
                run([3 * sx, 2], [0, 1], 1),
            ]
        };
        let e = midpoint_error(&bent(1));
        assert!((e - 0.05304991487570111).abs() < 1e-12, "{e}");
        assert_eq!(e.to_bits(), midpoint_error(&bent(-1)).to_bits());
    }

    #[test]
    fn a_square_is_its_four_sides() {
        let rows = ["##", "##"];
        let ink = ink_of(&rows);
        let ls = loops(&ink, 2, 2);
        assert_eq!(ls.len(), 1);
        let (path, _) = outline(&runs(&ls[0]), &cover_of(&rows), [1.0, 1.0]);
        let poly = flatten(&path);
        assert_eq!(poly.len(), 4, "{poly:?}");
        let on = |v: f64| v.abs() < 1e-9 || (v - 2.0).abs() < 1e-9;
        for p in poly {
            assert!(on(p[0]) && on(p[1]), "{p:?}");
        }
    }

    #[test]
    fn a_grey_pinhole_is_shading_and_an_empty_one_a_counter() {
        let grey = |x: i32, y: i32| {
            if !(0..3).contains(&x) || !(0..3).contains(&y) {
                0.0
            } else if (x, y) == (1, 1) {
                0.2
            } else {
                1.0
            }
        };
        assert_eq!(polygons(&grey, 0.45, 3, 3, [1.0, 1.0]).len(), 1);
        let empty = |x: i32, y: i32| if grey(x, y) == 0.2 { 0.0 } else { grey(x, y) };
        assert_eq!(polygons(&empty, 0.45, 3, 3, [1.0, 1.0]).len(), 2);
    }

    #[test]
    fn diagonal_neighbours_are_one_shape() {
        let rows = ["#.", ".#"];
        let ink = ink_of(&rows);
        assert_eq!(loops(&ink, 2, 2).len(), 1);
    }

    #[test]
    fn a_ring_has_an_inner_loop_of_the_other_turn() {
        let rows = ["###", "#.#", "###"];
        let ink = ink_of(&rows);
        let ls = loops(&ink, 3, 3);
        assert_eq!(ls.len(), 2);
        let a: Vec<f64> = ls
            .iter()
            .map(|l| area(&flatten(&outline(&runs(l), &cover_of(&rows), [1.0, 1.0]).0)))
            .collect();
        assert!(a[0] * a[1] < 0.0, "{a:?}");
    }
}
