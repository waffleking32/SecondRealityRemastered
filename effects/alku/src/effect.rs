//! The whole ALKU effect: the state at time `t` ([`timeline::at`]) drawn by
//! [`AlkuPass`] through the band's view ([`landscape::band_transform`]), as a
//! pure function of time. Classic steps at whole ticks; smooth runs at
//! continuous ticks. From tick 5,549 (the pan's last step, `END`) on, the
//! frame holds; the part lasts 5,552 ticks.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::Data;
use crate::pass::AlkuPass;
use crate::timeline::{self, DURATION_TICKS, END};

/// ALKU remastered, in one style.
pub struct Alku {
    style: Style,
    pass: Option<AlkuPass>,
}

impl Alku {
    pub fn new(style: Style) -> Alku {
        Alku { style, pass: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Decodes the assets, builds the masks, atlas and canvas ([`Data::load`])
    /// and uploads them into the pass, once. The pass holds everything it
    /// needs, so the CPU data is dropped.
    fn ensure(&mut self, gpu: &Gpu) -> &mut AlkuPass {
        self.pass.get_or_insert_with(|| {
            let data = Data::load().expect("ALKU's embedded assets decode");
            AlkuPass::new(gpu, &data)
        })
    }
}

/// Works with a target of any sample count: the pass draws single-sample into
/// the resolved `view`. `render` records and submits its own encoder.
impl Effect<Gpu> for Alku {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let state = timeline::at(t.ticks().min(END as f64), style);
        let xform = landscape::band_transform(frame);
        let pass = self.ensure(gpu);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("alku"),
            });
        pass.draw(gpu, &mut enc, target, &state, xform, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "alku"
    }
}
