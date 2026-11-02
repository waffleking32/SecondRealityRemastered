//! The whole TECHNO effect: the timeline's scene at time `s` drawn by the
//! full-screen pass, as a pure function of time, and the last frame (the
//! troll at rest) held from tick 3967 on.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::pass::TechnoPass;
use crate::timeline::Timeline;

/// The part's length in ticks.
pub const DURATION_TICKS: f64 = 3968.0;
/// The last whole tick, held after the end.
const LAST_TICK: f64 = crate::timeline::LAST as f64;

/// TECHNO remastered, in one style.
pub struct Techno {
    style: Style,
    state: Option<(Timeline, TechnoPass)>,
}

impl Techno {
    pub fn new(style: Style) -> Techno {
        Techno { style, state: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the timeline and the pass, once. The troll is an embedded
    /// asset, so its decode failing is a build defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, TechnoPass) {
        self.state.get_or_insert_with(|| {
            let timeline = Timeline::new().expect("TECHNO's embedded assets decode");
            let pass = TechnoPass::new(gpu, timeline.picture());
            (timeline, pass)
        })
    }
}

/// Works with a target of any sample count: the pass draws single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder.
impl Effect<Gpu> for Techno {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let (timeline, pass) = self.ensure(gpu);
        let scene = timeline.at(t.ticks().min(LAST_TICK), style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("techno"),
            });
        pass.draw(gpu, &mut enc, target, &scene, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "techno"
    }
}
