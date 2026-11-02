//! The whole MNTSCRL effect: the state at time `t` ([`Timeline::at`]) drawn
//! by [`MntscrlPass`], as a pure function of time. Classic steps the port's
//! frames per whole tick; smooth runs at continuous ticks. The part lasts
//! 2,044 ticks (spec §3); from tick 2,043 on the last (black) frame holds.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::classic::LAST_TICK;
use crate::pass::MntscrlPass;
use crate::timeline::Timeline;

/// The part's length in ticks: frames 0 ..= 2043.
pub const DURATION_TICKS: f64 = (LAST_TICK + 1) as f64;

/// MNTSCRL remastered, in one style.
pub struct Mntscrl {
    style: Style,
    built: Option<(Timeline, MntscrlPass)>,
}

impl Mntscrl {
    pub fn new(style: Style) -> Mntscrl {
        Mntscrl { style, built: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the timeline (the assets, the fitted surface and its mesh, the
    /// sky level) and the pass, once. The assets are embedded, so their
    /// decode failing is a build defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, MntscrlPass) {
        self.built.get_or_insert_with(|| {
            let tl = Timeline::new().expect("MNTSCRL's embedded assets decode");
            let pass = MntscrlPass::new(gpu, &tl);
            (tl, pass)
        })
    }
}

/// Works with a target of any sample count: the passes draw single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder.
impl Effect<Gpu> for Mntscrl {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let (tl, pass) = self.ensure(gpu);
        // `at` clamps to [0, 2043], so the last frame holds after the end.
        let state = tl.at(t.ticks(), style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("mntscrl"),
            });
        pass.draw(gpu, &mut enc, target, &state, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "mntscrl"
    }
}
