//! The output frame's size, and how effects fit their picture to its aspect.

use crate::Style;

/// The original's 4:3 screen in reference units, 320 × 240: the frame most parts fit inside the
/// output. Units are square, so a row of the original's 320 × 200 mode is [`ROW_200`] units tall
/// and a line of its 320 × 400 mode [`ROW_400`].
pub const SCREEN_W: f64 = 320.0;
pub const SCREEN_H: f64 = 240.0;
/// One row of a 200-line screen in reference units (240 / 200).
pub const ROW_200: f64 = 1.2;
/// One line of a 400-line screen in reference units (240 / 400).
pub const ROW_400: f64 = 0.6;

/// The size, in pixels, of the frame an effect renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Framing {
    pub width: u32,
    pub height: u32,
}

impl Framing {
    pub const fn new(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    pub fn aspect(&self) -> f64 {
        self.width as f64 / self.height as f64
    }

    pub fn is_portrait(&self) -> bool {
        self.height > self.width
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

    /// `[sx, sy, ox, oy]`: reference units (x right, y down) to NDC (y up), `ndc = ref·s + o`,
    /// through `fit_inside(ref_w, ref_h)` centred on `(ref_w / 2, ref_h / 2)`.
    pub fn reference_to_ndc(&self, ref_w: f64, ref_h: f64) -> [f32; 4] {
        let (ew, eh) = self.fit_inside(ref_w, ref_h);
        [
            (2.0 / ew) as f32,
            (-2.0 / eh) as f32,
            (-ref_w / ew) as f32,
            (ref_h / eh) as f32,
        ]
    }

    /// `[kx, ky, cx, cy]`: an output pixel position (pixels, y down) to units, `units = p·k + c`,
    /// for an extent `(ew, eh)` whose top-left is `(left, top)`.
    pub fn pixel_to_units(&self, (ew, eh): (f64, f64), left: f64, top: f64) -> [f32; 4] {
        [
            (ew / f64::from(self.width)) as f32,
            (eh / f64::from(self.height)) as f32,
            left as f32,
            top as f32,
        ]
    }

    /// The inverse of [`Framing::reference_to_ndc`]: an output pixel position to reference units.
    pub fn pixel_to_reference(&self, ref_w: f64, ref_h: f64) -> [f32; 4] {
        let (ew, eh) = self.fit_inside(ref_w, ref_h);
        self.pixel_to_units((ew, eh), (ref_w - ew) / 2.0, (ref_h - eh) / 2.0)
    }
}

/// The centre of an `ew`-unit-wide view that sits at `centre` while that still shows the painted
/// columns `painted.0..painted.1`, and otherwise slides toward their middle, so a narrow output
/// crops neither edge more than it must.
pub fn slide_centre(centre: f64, painted: (f64, f64), ew: f64) -> f64 {
    centre.max(painted.1 - ew / 2.0).min(painted.0 + ew / 2.0)
}

/// The middle `max` cells at most of the `len` cells from `start`, as `(start, len)`: how a
/// part's covering grid is cut to the largest texture the GPU allows. Only frames wider or taller
/// than about 50:1 lose cells.
pub fn middle_cells(start: i32, len: u32, max: u32) -> (i32, u32) {
    let kept = len.min(max);
    (start + ((len - kept) / 2) as i32, kept)
}

/// How a full-screen transition made of strips is laid out in a frame:
/// TECHNO's four wipes and U2E's column.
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
            Framing::new(frame.height, frame.width)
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
    fn middle_cells_keeps_the_middle() {
        assert_eq!(middle_cells(-54, 428, 428), (-54, 428));
        assert_eq!(middle_cells(-54, 428, 400), (-40, 400));
        assert_eq!(middle_cells(0, 200, 100), (50, 100));
        assert_eq!(middle_cells(-3, 7, 4), (-2, 4));
    }

    #[test]
    fn a_portrait_smooth_frame_lays_strips_out_on_its_side() {
        let frame = Framing::new;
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
    fn pixel_to_reference_inverts_reference_to_ndc() {
        for (w, h) in [(320, 240), (320, 180), (180, 320), (3840, 2160)] {
            let frame = Framing::new(w, h);
            let t = frame.reference_to_ndc(320.0, 240.0);
            let k = frame.pixel_to_reference(320.0, 240.0);
            let ndc = |x: f32, y: f32| (x * t[0] + t[2], y * t[1] + t[3]);
            // The reference frame is centred.
            let (cx, cy) = ndc(160.0, 120.0);
            assert!(cx.abs() < 1e-6 && cy.abs() < 1e-6, "{w}x{h}");
            for (px, py) in [
                (0.5f32, 0.5f32),
                (w as f32 - 0.5, h as f32 - 0.5),
                (17.5, 3.5),
            ] {
                let (nx, ny) = ndc(px * k[0] + k[2], py * k[1] + k[3]);
                assert!((nx - (px / w as f32 * 2.0 - 1.0)).abs() < 1e-5, "{w}x{h}");
                assert!((ny - (1.0 - py / h as f32 * 2.0)).abs() < 1e-5, "{w}x{h}");
            }
        }
        // At 4:3 the reference frame is the whole output.
        let t = Framing::new(320, 240).reference_to_ndc(320.0, 240.0);
        assert_eq!((t[2], t[3]), (-1.0, 1.0));
        assert_eq!((320.0 * t[0] + t[2], 240.0 * t[1] + t[3]), (1.0, -1.0));
    }

    #[test]
    fn fit_inside_contains_the_4_3_frame_at_any_aspect() {
        for (w, h) in [(3840, 2160), (2160, 3840), (1024, 768), (1081, 1921)] {
            let (ew, eh) = Framing::new(w, h).fit_inside(4.0, 3.0);
            assert!(ew >= 4.0 - 1e-9 && eh >= 3.0 - 1e-9);
            assert!((ew / eh - w as f64 / h as f64).abs() < 1e-9);
            assert!((ew - 4.0).abs() < 1e-9 || (eh - 3.0).abs() < 1e-9);
        }
    }
}
