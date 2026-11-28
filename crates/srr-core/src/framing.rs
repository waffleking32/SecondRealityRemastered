//! Output framing: aspect handling for the reference-unit effects.

use crate::Style;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framing {
    pub width: u32,
    pub height: u32,
}

impl Framing {
    pub fn aspect(&self) -> f64 {
        self.width as f64 / self.height as f64
    }

    pub fn is_portrait(&self) -> bool {
        self.height > self.width
    }

    /// Visible extent in reference units: landscape/square keeps the height,
    /// portrait keeps the width.
    pub fn match_reference(&self, ref_w: f64, ref_h: f64) -> (f64, f64) {
        let a = self.aspect();
        if self.is_portrait() {
            (ref_w, ref_w / a)
        } else {
            (ref_h * a, ref_h)
        }
    }

    /// Smallest extent containing `ref_w x ref_h` at the output aspect.
    pub fn fit_inside(&self, ref_w: f64, ref_h: f64) -> (f64, f64) {
        let a = self.aspect();
        if a >= ref_w / ref_h {
            (ref_h * a, ref_h)
        } else {
            (ref_w, ref_w / a)
        }
    }
}

/// How a full-screen transition made of strips is laid out in a frame:
/// TECHNO's four wipes and U2E's column (review round 3).
///
/// A landscape or square frame (width ≥ height) is its own layout, and so is
/// every frame in classic. A portrait frame in smooth takes the layout of the
/// same frame lying on its side, `height × width`, and shows it turned a
/// quarter turn clockwise, the way classic TUNNELI turns its tunnel: the layout's
/// left edge is the output's top edge and its top edge the output's right
/// edge. Strips that stand side by side in landscape then lie one under
/// another, the first at the top, and what falls down a strip in landscape
/// runs from right to left.
///
/// Only the transition's geometry turns: which strip, where it is, and
/// which way it moves. Its timing is the same, and a picture it reveals
/// stays upright.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripLayout {
    /// The frame the transition is laid out in.
    pub frame: Framing,
    /// Whether the output shows it turned a quarter turn clockwise.
    pub turned: bool,
}

impl StripLayout {
    pub fn of(frame: &Framing, style: Style) -> StripLayout {
        let turned = style == Style::Smooth && frame.is_portrait();
        let frame = if turned {
            Framing {
                width: frame.height,
                height: frame.width,
            }
        } else {
            *frame
        };
        StripLayout { frame, turned }
    }

    /// An output position in pixels (x right, y down) as a position in the
    /// layout's pixels.
    pub fn place(&self, x: f64, y: f64) -> (f64, f64) {
        if self.turned {
            (y, f64::from(self.frame.height) - x)
        } else {
            (x, y)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portrait_smooth_frame_lays_strips_out_on_its_side() {
        let frame = |width, height| Framing { width, height };
        // Landscape, 4:3 and square frames are their own layout, and so is
        // every classic frame.
        for (f, style) in [
            (frame(3840, 2160), Style::Smooth),
            (frame(1600, 1200), Style::Smooth),
            (frame(1000, 1000), Style::Smooth),
            (frame(2160, 3840), Style::Classic),
        ] {
            let layout = StripLayout::of(&f, style);
            assert_eq!(
                layout,
                StripLayout {
                    frame: f,
                    turned: false
                }
            );
            assert_eq!(layout.place(12.5, 700.0), (12.5, 700.0));
        }
        let layout = StripLayout::of(&frame(2160, 3840), Style::Smooth);
        assert_eq!(
            layout,
            StripLayout {
                frame: frame(3840, 2160),
                turned: true
            }
        );
        // A quarter turn clockwise: the output's top edge is the layout's
        // left edge, its right edge the layout's top.
        assert_eq!(layout.place(0.0, 0.0), (0.0, 2160.0));
        assert_eq!(layout.place(2160.0, 0.0), (0.0, 0.0));
        assert_eq!(layout.place(2160.0, 3840.0), (3840.0, 0.0));
        assert_eq!(layout.place(0.0, 3840.0), (3840.0, 2160.0));
        assert_eq!(layout.place(1080.0, 960.0), (960.0, 1080.0));
        // One pixel taller than wide is already portrait.
        assert!(StripLayout::of(&frame(1000, 1001), Style::Smooth).turned);
    }

    #[test]
    fn landscape_keeps_the_reference_height_and_portrait_the_width() {
        let w = Framing {
            width: 3840,
            height: 2160,
        }
        .match_reference(320.0, 280.0);
        assert!((w.1 - 280.0).abs() < 1e-9 && (w.0 - 280.0 * 16.0 / 9.0).abs() < 1e-9);
        let p = Framing {
            width: 2160,
            height: 3840,
        }
        .match_reference(320.0, 280.0);
        assert!((p.0 - 320.0).abs() < 1e-9 && (p.1 - 320.0 * 16.0 / 9.0).abs() < 1e-9);
    }

    #[test]
    fn fit_inside_contains_the_4_3_frame_at_any_aspect() {
        for (w, h) in [(3840, 2160), (2160, 3840), (1024, 768), (1081, 1921)] {
            let (ew, eh) = Framing {
                width: w,
                height: h,
            }
            .fit_inside(4.0, 3.0);
            assert!(ew >= 4.0 - 1e-9 && eh >= 3.0 - 1e-9);
            assert!((ew / eh - w as f64 / h as f64).abs() < 1e-9);
            assert!((ew - 4.0).abs() < 1e-9 || (eh - 3.0).abs() < 1e-9);
        }
    }
}
