//! The whole TUNNELI effect: the rings at time `s`, their dots and the dot
//! pass, as a pure function of time, and the last frame (black, the tunnel
//! emptied) held from tick 1060 on.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::dots::dots;
use crate::pass::TunneliPass;
use crate::rings::{DURATION_TICKS, rings_at};

/// The last whole tick, `veke`, held after the end.
const LAST_TICK: f64 = DURATION_TICKS - 1.0;

/// TUNNELI remastered, in one style.
pub struct Tunneli {
    style: Style,
    pass: Option<TunneliPass>,
}

impl Tunneli {
    pub fn new(style: Style) -> Tunneli {
        Tunneli { style, pass: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds the pass, once.
    fn ensure(&mut self, gpu: &Gpu) {
        self.pass.get_or_insert_with(|| TunneliPass::new(gpu));
    }
}

/// Works with a target of any sample count: the pass draws single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder.
impl Effect<Gpu> for Tunneli {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        self.ensure(gpu);
        let s = t.ticks().min(LAST_TICK);
        let dots = dots(&rings_at(s, self.style), s, self.style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("tunneli"),
            });
        let pass = self.pass.as_ref().expect("ensured");
        pass.draw(gpu, &mut enc, target, &dots, frame, self.style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "tunneli"
    }
}
