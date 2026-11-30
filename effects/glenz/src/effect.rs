//! The whole GLENZ effect (spec §3): the music wait, the wipe, the plate's
//! bounce and the main loop, as a pure function of time, and the last
//! frame held from tick 3313 on.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::pass::GlenzPass;
use crate::timeline::{DURATION_TICKS, Timeline};

/// GLENZ remastered, in one style.
pub struct Glenz {
    style: Style,
    state: Option<(Timeline, GlenzPass)>,
}

impl Glenz {
    pub fn new(style: Style) -> Glenz {
        Glenz { style, state: None }
    }

    /// Builds the timeline (the replays) and the pass, once.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, GlenzPass) {
        self.state
            .get_or_insert_with(|| (Timeline::new(), GlenzPass::new(gpu)))
    }
}

/// Works with a target of any sample count: the pass keeps its own coverage
/// texture at the style's sample count and composites into the target's
/// resolved `view`. `render` records and submits its own encoder.
impl Effect<Gpu> for Glenz {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let (timeline, pass) = self.ensure(gpu);
        let state = timeline.at_in(t.ticks(), style, frame);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("glenz"),
            });
        pass.draw(gpu, &mut enc, target, &state, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "glenz"
    }
}
