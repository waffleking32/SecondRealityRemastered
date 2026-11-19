//! MNTSCRL's timeline (spec §3): what a tick shows in each style.
//!
//! The port's phase machine (`bins/secondreality/src/parts/mntscrl.rs`) is
//! solved for the tick in [`crate::classic`]; this holds the part's static
//! data and picks the tick and palette per style.

use srr_core::Style;

use crate::classic::{self, LAST_TICK, SCROLL_TICK};
use crate::data::Data;
use crate::smooth;
use crate::surface::{Surface, Vertex};

/// What one frame shows.
#[derive(Debug, Clone, PartialEq)]
pub struct MntscrlState {
    pub style: Style,
    /// Classic: the whole tick T (as `f64`); smooth: τ. Clamped to [0, 2043].
    pub tick: f64,
    /// The 6-bit palette: classic's integer steps, or smooth's continuous ones.
    pub palette: [[f32; 3]; 256],
    /// Smooth's picture palette ([`smooth::picture_palette`], ruling MS-F1);
    /// classic's state repeats `palette` (classic does not decode it).
    pub picture_palette: [[f32; 3]; 256],
    /// Whether the lettering is on: τ ≥ 136.
    pub text_on: bool,
}

/// The part's data, built once: the assets, the fitted surface, its mesh and
/// the sky level.
pub struct Timeline {
    pub data: Data,
    pub surface: Surface,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub sky_level: Vec<f32>,
}

impl std::fmt::Debug for Timeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timeline")
            .field("data", &self.data)
            .field("vertices", &self.vertices.len())
            .field("indices", &self.indices.len())
            .finish_non_exhaustive()
    }
}

impl Timeline {
    pub fn new() -> anyhow::Result<Timeline> {
        let data = Data::new()?;
        let surface = Surface::fit(&data);
        let (vertices, indices) = surface.mesh();
        let sky_level = smooth::sky_level(&data);
        Ok(Timeline {
            data,
            surface,
            vertices,
            indices,
            sky_level,
        })
    }

    /// The state at continuous tick `tick`, clamped to [0, 2043].
    pub fn at(&self, tick: f64, style: Style) -> MntscrlState {
        let tau = tick.clamp(0.0, LAST_TICK as f64);
        let text_on = tau >= SCROLL_TICK as f64;
        match style {
            Style::Classic => {
                let t = tau.floor();
                let palette = classic::palette(&self.data, t as i64).map(|c| c.map(f32::from));
                MntscrlState {
                    style,
                    tick: t,
                    palette,
                    picture_palette: palette,
                    text_on,
                }
            }
            Style::Smooth => MntscrlState {
                style,
                tick: tau,
                palette: smooth::palette(&self.data, tau),
                picture_palette: smooth::picture_palette(&self.data, tau),
                text_on,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn timeline() -> &'static Timeline {
        static TL: OnceLock<Timeline> = OnceLock::new();
        TL.get_or_init(|| Timeline::new().unwrap())
    }

    const BOTH: [Style; 2] = [Style::Classic, Style::Smooth];

    #[test]
    fn the_timeline_lands_on_its_ticks() {
        let tl = timeline();
        let pal = |t: f64, s: Style| tl.at(t, s).palette;
        let black = |t: f64, s: Style| pal(t, s).iter().flatten().all(|&c| c == 0.0);
        let target = |e: usize| tl.data.pal[e].map(f32::from);

        for s in BOTH {
            // Black at 0 and 1; the leaves fade in from 2.
            assert!(black(0.0, s) && black(1.0, s), "{s:?}");
            assert_eq!(pal(2.0, s)[42], [1.0, 1.0, 1.0], "{s:?}");
            assert_eq!(pal(25.0, s)[42], target(42), "{s:?}");
            assert_eq!(pal(64.0, s)[42], target(42), "{s:?}");
            // The band is black through 136 and 137.
            for t in [64.0, 135.0, 136.0, 137.0] {
                for e in [1, 18, 128, 138, 151, 159] {
                    assert_eq!(pal(t, s)[e], [0.0; 3], "{s:?} tick {t} entry {e}");
                }
            }
            // Step 1 at 139.
            assert_eq!(pal(139.0, s)[151], [1.0, 1.0, 1.0], "{s:?}");
            // The text.
            assert!(!tl.at(135.9, s).text_on, "{s:?}");
            assert!(tl.at(136.0, s).text_on, "{s:?}");
            assert!(tl.at(263.0, s).text_on, "{s:?}");
            // The cue: the fade's first step, every entry at its target.
            assert_eq!(pal(1979.0, s)[151], [57.0, 54.0, 63.0], "{s:?}");
            assert_eq!(pal(1979.0, s), std::array::from_fn(target), "{s:?}");
            assert_eq!(pal(1980.0, s)[151], [56.0, 53.0, 62.0], "{s:?}");
            assert!(black(2043.0, s), "{s:?}");
            // Clamping.
            assert_eq!(tl.at(-4.0, s), tl.at(0.0, s));
            assert_eq!(tl.at(2044.0, s), tl.at(2043.0, s));
            assert_eq!(tl.at(1e6, s).tick, 2043.0);
        }

        // Classic: whole ticks and the 62 shortfall over 261–1978.
        let c = Style::Classic;
        assert_eq!(tl.at(1281.5, c).tick, 1281.0);
        assert_eq!(tl.at(1281.5, c).palette, tl.at(1281.0, c).palette);
        for t in [261.0, 262.0, 263.0, 1000.0, 1978.0] {
            assert_eq!(pal(t, c)[151], [57.0, 54.0, 62.0], "classic tick {t}");
        }
        assert_eq!(pal(200.0, c)[151], [31.0, 31.0, 31.0]);
        assert_eq!(pal(263.0, c), pal(262.0, c));

        // Smooth: continuous, the full ramp from (63·2 + 137) = 263.
        let s = Style::Smooth;
        assert_eq!(tl.at(1281.5, s).tick, 1281.5);
        assert_eq!(pal(138.0, s)[151], [0.5, 0.5, 0.5]);
        assert_eq!(pal(261.0, s)[151], [57.0, 54.0, 62.0]);
        assert_eq!(pal(263.0, s)[151], [57.0, 54.0, 63.0]);
        assert_eq!(pal(1978.0, s)[151], [57.0, 54.0, 63.0]);
        assert_eq!(pal(12.5, s)[42], [6.0, 11.5, 6.0]);
    }

    #[test]
    fn the_timeline_holds_the_mesh_and_sky() {
        let tl = timeline();
        assert_eq!(tl.vertices.len(), 535 * 63);
        assert_eq!(tl.indices.len(), 66_216 * 3);
        assert_eq!(tl.sky_level.len(), 64_000);
    }
}
