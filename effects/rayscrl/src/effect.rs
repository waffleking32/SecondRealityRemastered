//! The whole RAYSCRL effect: the state at time `t` ([`Timeline::at`]) drawn
//! by [`RayscrlPass`], as a pure function of time. Classic steps the port's
//! frames per whole tick; smooth runs at continuous ticks. The part lasts
//! 2,053 ticks (spec §3); from tick 2,052 on the last (black) frame holds.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::classic::LAST_TICK;
use crate::pass::RayscrlPass;
use crate::timeline::Timeline;

/// The part's length in ticks: frames 0 ..= 2052.
pub const DURATION_TICKS: f64 = (LAST_TICK + 1) as f64;

/// RAYSCRL remastered, in one style.
pub struct Rayscrl {
    style: Style,
    built: Option<(Timeline, RayscrlPass)>,
}

impl Rayscrl {
    pub fn new(style: Style) -> Rayscrl {
        Rayscrl { style, built: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the timeline (the assets) and the pass, once. The assets are
    /// embedded, so their decode failing is a build defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, RayscrlPass) {
        self.built.get_or_insert_with(|| {
            let tl = Timeline::new().expect("RAYSCRL's embedded assets decode");
            let pass = RayscrlPass::new(gpu, &tl);
            (tl, pass)
        })
    }
}

/// Works with a target of any sample count: the pass draws single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder. `prepare` computes the scene's top visible row (which places
/// tall views; once a run) and, in classic, builds the grid for the initial
/// frame; a later render at a new extent rebuilds the grid synchronously.
impl Effect<Gpu> for Rayscrl {
    fn prepare(&mut self, gpu: &Gpu, frame: &Framing) {
        let style = self.style;
        let (tl, pass) = self.ensure(gpu);
        crate::grid::top_row();
        if style == Style::Classic {
            pass.prepare_classic(gpu, tl, frame);
        }
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let (tl, pass) = self.ensure(gpu);
        // `at` clamps to [0, 2052], so the last frame holds after the end.
        let state = tl.at(t.ticks(), style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("rayscrl"),
            });
        pass.draw(gpu, &mut enc, target, tl, &state, frame);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "rayscrl"
    }
}
