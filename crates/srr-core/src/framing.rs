//! Output framing: aspect handling for the reference-unit effects.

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

#[cfg(test)]
mod tests {
    use super::*;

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
