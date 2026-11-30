//! The whole PANICEND effect: [`PanicendPass`] at time `t`, as a pure
//! function of time. Classic steps the port's frames per whole tick; smooth
//! runs at continuous ticks. The part lasts 452 ticks, the shell's wait for
//! MNTSCRL's cue included; the last frame holds after that.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::pass::PanicendPass;

/// The part's length in ticks: 121 ticks of the part, then the cue wait to
/// MNTSCRL's first frame at 452 (spec §3).
pub const DURATION_TICKS: f64 = 452.0;
/// The last whole tick, held after the end.
const LAST_TICK: f64 = DURATION_TICKS - 1.0;

/// PANICEND remastered, in one style.
pub struct Panicend {
    style: Style,
    pass: Option<PanicendPass>,
}

impl Panicend {
    pub fn new(style: Style) -> Panicend {
        Panicend { style, pass: None }
    }

    /// Builds the pass, once, and in classic its replay. The troll is
    /// TECHNO's embedded asset, so its decode failing is a build defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut PanicendPass {
        let style = self.style;
        self.pass.get_or_insert_with(|| {
            let picture = techno::troll::decode().expect("TECHNO's embedded troll decodes");
            let mut pass = PanicendPass::new(gpu, &picture);
            if style == Style::Classic {
                pass.prepare_classic();
            }
            pass
        })
    }
}

/// Works with a target of any sample count: the pass draws single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder.
impl Effect<Gpu> for Panicend {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let pass = self.ensure(gpu);
        let ticks = t.ticks().clamp(0.0, LAST_TICK);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("panicend"),
            });
        pass.draw(gpu, &mut enc, target, ticks, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "panicend"
    }
}
