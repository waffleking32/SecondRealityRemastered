//! The whole DDSTARS effect: the timeline's state at time `t` drawn by
//! [`DdstarsPass`], as a pure function of time; from tick 5,170 on (MUSIC0's
//! loop seam) the last frame, at tick 5,169.999, holds.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, Target};

use crate::pass::DdstarsPass;
use crate::timeline::{DURATION_TICKS, Timeline};

/// DDSTARS remastered, in one style.
pub struct Ddstars {
    style: Style,
    state: Option<(Timeline, DdstarsPass)>,
}

impl Ddstars {
    pub fn new(style: Style) -> Ddstars {
        Ddstars { style, state: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the timeline (the lives replay, run once) and the pass, once.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, DdstarsPass) {
        self.state.get_or_insert_with(|| {
            let timeline = Timeline::new();
            let pass = DdstarsPass::new(gpu, &timeline);
            (timeline, pass)
        })
    }
}

/// Works with a target of any sample count: the pass draws into the
/// target's `msaa_view` and resolves into `view` when it has samples, else
/// straight into `view`. `render` records and submits its own encoder.
impl Effect<Gpu> for Ddstars {
    /// Builds the timeline, the pass, its pipelines for [`SAMPLES`] and, in
    /// smooth, the comet buffers for `frame`, so the first frame does not.
    fn prepare(&mut self, gpu: &Gpu, frame: &Framing) {
        let style = self.style;
        let (_, pass) = self.ensure(gpu);
        pass.prepare(gpu, frame, style, SAMPLES);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let (timeline, pass) = self.ensure(gpu);
        // `Timeline::at` holds its last instant (5,169.999) past the end.
        let state = timeline.at(t.ticks(), style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("ddstars"),
            });
        pass.draw(gpu, &mut enc, target, &state, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "ddstars"
    }
}
