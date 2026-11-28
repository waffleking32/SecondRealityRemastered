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
    timeline: Option<Timeline>,
    pass: Option<GlenzPass>,
}

impl Glenz {
    pub fn new(style: Style) -> Glenz {
        Glenz {
            style,
            timeline: None,
            pass: None,
        }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the timeline (the replays) and the pass, once.
    fn ensure(&mut self, gpu: &Gpu) {
        self.timeline.get_or_insert_with(Timeline::new);
        self.pass.get_or_insert_with(|| GlenzPass::new(gpu));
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
        self.ensure(gpu);
        let state = self
            .timeline
            .as_ref()
            .expect("ensured")
            .at_in(t.ticks(), self.style, frame);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("glenz"),
            });
        let pass = self.pass.as_mut().expect("ensured");
        pass.draw(gpu, &mut enc, target, &state, frame, self.style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "glenz"
    }
}
