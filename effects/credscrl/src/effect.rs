//! The two whole effects: CRED's iris state ([`cred::classic_state`] / [`cred::smooth_state`])
//! drawn by [`CredPass`], and ENDSCRL's scroll ([`endscrl::steps`] / [`endscrl::smooth_steps`])
//! drawn by [`EndscrlPass`], each a pure function of time. Classic steps the port's frames per
//! whole tick; smooth runs at continuous ticks. CRED lasts 7623 ticks and ENDSCRL 23,052
//! (spec §3); after the end the last frame, black, holds.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::cred::{self, Credits};
use crate::endscrl::{self, Scroller};
use crate::pass::{CredPass, EndscrlPass};

/// CRED remastered: the 21 credit screens.
pub struct Cred {
    style: Style,
    built: Option<(Credits, CredPass)>,
}

impl Cred {
    pub fn new(style: Style) -> Cred {
        Cred { style, built: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Reads the screens out of the embedded `CRED.EXE` and builds the pass (with its atlas and
    /// backdrops), once. The data is embedded, so its read failing is a build defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Credits, CredPass) {
        self.built.get_or_insert_with(|| {
            let credits = Credits::new().expect("CRED.EXE is embedded and reads");
            let pass = CredPass::new(gpu, &credits);
            (credits, pass)
        })
    }
}

/// Works with a target of any sample count: the pass draws single-sample into the target's
/// resolved `view`. `render` records and submits its own encoder.
impl Effect<Gpu> for Cred {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        // Both states clamp to the last tick, which is black, so the end holds.
        let state = match style {
            Style::Classic => cred::classic_state(t.whole_tick()),
            Style::Smooth => cred::smooth_state(t.ticks()),
        };
        let (_, pass) = self.ensure(gpu);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cred"),
            });
        pass.draw(gpu, &mut enc, target, &state, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(cred::TICKS as f64)
    }

    fn name(&self) -> &'static str {
        "cred"
    }
}

/// ENDSCRL remastered: the end scroller.
pub struct Endscrl {
    style: Style,
    built: Option<(Scroller, EndscrlPass)>,
}

impl Endscrl {
    pub fn new(style: Style) -> Endscrl {
        Endscrl { style, built: None }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Reads the font out of the embedded `ENDSCRL.EXE`, lays out the shipped text and builds
    /// the pass (with its atlas), once. The data is embedded, so its read failing is a build
    /// defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Scroller, EndscrlPass) {
        self.built.get_or_insert_with(|| {
            let scroller = Scroller::new().expect("ENDSCRL.EXE and its text are embedded");
            let pass = EndscrlPass::new(gpu, &scroller);
            (scroller, pass)
        })
    }
}

/// As [`Cred`]'s: any sample count, its own encoder.
impl Effect<Gpu> for Endscrl {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        // Both freeze at the `%` (11,483 steps), past the last line: black from there on.
        let steps = match style {
            Style::Classic => endscrl::steps(t.whole_tick()) as f64,
            Style::Smooth => endscrl::smooth_steps(t.ticks()),
        };
        let (_, pass) = self.ensure(gpu);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("endscrl"),
            });
        pass.draw(gpu, &mut enc, target, steps, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(endscrl::TICKS as f64)
    }

    fn name(&self) -> &'static str {
        "endscrl"
    }
}
