//! Smooth's fall-in from above the top edge in every frame shape (review
//! round 5, ruling R5-G1): in a frame narrower than 4:3 the first solid is
//! first drawn wholly above the frame's top edge, falls continuously and
//! monotonically to the source's lowest point (frame 149) and lands at the
//! source's frame 150; in 4:3 and wider frames, and in classic, nothing
//! changes.

use glenz::timeline::{GlenzState, MAIN_ORIGIN, Timeline};
use srr_core::{Framing, Style};

const STEP: f64 = 0.125;

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

/// The 200-line reference row of the frame's top edge.
fn top_row(frame: &Framing) -> f64 {
    let (_, eh) = frame.fit_inside(320.0, 240.0);
    (240.0 - eh) / 2.0 / 1.2
}

/// `(lowest row, centre row)` of the first solid.
fn rows(state: &GlenzState) -> Option<(f64, f64)> {
    state.solids[0].map(|p| {
        let lowest = p.iter().map(|v| v[1]).fold(f64::MIN, f64::max);
        // The centre, from the vertices' unprojected Y and Z (the solid is
        // symmetric about it), projected: free of the spin's perspective.
        let y = p.iter().map(|v| (v[1] - 130.0) * v[2] / 213.0).sum::<f64>() / 14.0;
        let z = p.iter().map(|v| v[2]).sum::<f64>() / 14.0;
        (lowest, 130.0 + 213.0 * y / z)
    })
}

/// Ticks from the plate's first bounce to just past the first landing.
fn ticks() -> impl Iterator<Item = f64> {
    let last = (MAIN_ORIGIN + 152) as f64;
    (0..)
        .map(|i| 756.0 + f64::from(i) * STEP)
        .take_while(move |&t| t <= last)
}

#[test]
fn in_a_tall_frame_the_solid_falls_in_from_above_the_top_edge() {
    let timeline = Timeline::new();
    for (w, h) in [(2160, 3840), (1080, 1080), (900, 1200), (1000, 1600)] {
        let frame = framing(w, h);
        let top = top_row(&frame);
        let first = ticks()
            .find(|&t| timeline.at_in(t, Style::Smooth, &frame).solids[0].is_some())
            .expect("the solid is drawn");
        let (lowest, _) = rows(&timeline.at_in(first, Style::Smooth, &frame)).unwrap();
        assert!(
            lowest <= top,
            "{w}x{h}: first drawn at tick {first} reaching row {lowest}, top edge {top}"
        );
        // Continuous and monotone down to the source's lowest frame (149).
        let mut previous = f64::MIN;
        let mut t = first;
        while t <= (MAIN_ORIGIN + 149) as f64 {
            let state = timeline.at_in(t, Style::Smooth, &frame);
            let (_, mean) = rows(&state).expect("drawn throughout the fall");
            assert!(mean >= previous, "{w}x{h}: rises at tick {t}");
            assert!(
                previous == f64::MIN || mean - previous < 2.0,
                "{w}x{h}: jumps {} rows at tick {t}",
                mean - previous
            );
            previous = mean;
            t += STEP;
        }
        // From the source's lowest frame on, the state is the source's.
        for t in [149.0, 149.5, 150.0, 151.0, 200.0, 400.0, 671.0] {
            let tick = MAIN_ORIGIN as f64 + t;
            assert_eq!(
                timeline.at_in(tick, Style::Smooth, &frame),
                timeline.at(tick, Style::Smooth),
                "{w}x{h} at frame {t}"
            );
        }
    }
}

#[test]
fn the_first_landing_is_the_sources() {
    let timeline = Timeline::new();
    let frame = framing(2160, 3840);
    let centre_at = |t: f64| rows(&timeline.at_in(t, Style::Smooth, &frame)).unwrap().1;
    let origin = MAIN_ORIGIN as f64;
    // Down into frame 149, up again after 150 (the source's bounce at 150).
    assert!(centre_at(origin + 148.5) < centre_at(origin + 149.0));
    assert!(centre_at(origin + 150.5) < centre_at(origin + 150.0));
}

#[test]
fn wide_frames_and_classic_are_unchanged() {
    let timeline = Timeline::new();
    for (w, h) in [
        (3840, 2160),
        (1024, 768),
        (5040, 2160),
        (2160, 3840),
        (1080, 1080),
    ] {
        let frame = framing(w, h);
        for t in ticks().step_by(3) {
            let classic = timeline.at_in(t, Style::Classic, &frame);
            assert_eq!(
                classic,
                timeline.at(t, Style::Classic),
                "classic {w}x{h} {t}"
            );
            if w * 3 >= h * 4 {
                let smooth = timeline.at_in(t, Style::Smooth, &frame);
                assert_eq!(smooth, timeline.at(t, Style::Smooth), "smooth {w}x{h} {t}");
            }
        }
    }
}
