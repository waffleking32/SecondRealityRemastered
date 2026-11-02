//! The whole MINVBALL effect: the timeline's state at time `t` drawn by
//! [`MinvballPass`], as a pure function of time; from tick 2,580 on the last
//! frame (black) holds.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::pass::MinvballPass;
use crate::timeline::{DURATION_TICKS, Timeline};

/// MINVBALL remastered, in one style.
pub struct Minvball {
    style: Style,
    state: Option<(Timeline, MinvballPass)>,
}

impl Minvball {
    pub fn new(style: Style) -> Minvball {
        Minvball { style, state: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the timeline (the replay, run once) and the pass, once.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, MinvballPass) {
        self.state
            .get_or_insert_with(|| (Timeline::new(), MinvballPass::new(gpu)))
    }
}

/// Works with a target of any sample count: the pass draws into the
/// target's resolved `view`. `render` records and submits its own encoder.
impl Effect<Gpu> for Minvball {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let (timeline, pass) = self.ensure(gpu);
        // `Timeline::at` holds its last instant past the end.
        let state = timeline.at(t.ticks(), style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("minvball"),
            });
        pass.draw(gpu, &mut enc, target, timeline, &state, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "minvball"
    }
}
