//! The two whole effects: CRED's iris state ([`cred::classic_state`] / [`cred::smooth_state`])
//! drawn by [`CredPass`], and ENDSCRL's scroll ([`endscrl::steps`] / [`endscrl::smooth_steps`])
//! drawn by [`EndscrlPass`], each a pure function of time. Classic steps the port's frames per
//! whole tick; smooth runs at continuous ticks. CRED lasts 7623 ticks and ENDSCRL 23,052
//! (spec §3); after the end the last frame, black, holds.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::cred::{self, Credits};
use crate::endscrl::{self, Scroller};
use crate::pass::{ArtBytes, CredPass, EndscrlPass};

/// CRED remastered: the 21 credit screens.
pub struct Cred {
    style: Style,
    /// The replacement art the pass is built with; `None`: the bundled art.
    art: Option<Vec<ArtBytes>>,
    built: Option<(Credits, CredPass)>,
}

impl Cred {
    pub fn new(style: Style) -> Cred {
        Cred {
            style,
            art: None,
            built: None,
        }
    }

    /// CRED with `art` as the 21 screens' replacement art instead of the bundled art
    /// ([`CredPass::with_art`]): `tools/cred-stills` renders screen 20 with its own new picture.
    pub fn with_art(style: Style, art: Vec<ArtBytes>) -> Cred {
        Cred {
            style,
            art: Some(art),
            built: None,
        }
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// What the pass has loaded so far (`None` before it is built).
    pub fn loads(&self) -> Option<crate::pass::Loads> {
        self.built.as_ref().map(|(_, pass)| pass.loads())
    }

    /// Reads the screens out of the embedded `CRED.EXE` and builds the pass (with its atlas and
    /// backdrops), once. The data is embedded, so its read failing is a build defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Credits, CredPass) {
        let art = &mut self.art;
        self.built.get_or_insert_with(|| {
            let credits = Credits::new().expect("CRED.EXE is embedded and reads");
            let pass = match art.take() {
                Some(art) => CredPass::with_art(gpu, &credits, art),
                None => CredPass::new(gpu, &credits),
            };
            (credits, pass)
        })
    }
}

/// Works with a target of any sample count: the pass draws single-sample into the target's
/// resolved `view`. `render` records and submits its own encoder.
impl Effect<Gpu> for Cred {
    /// Builds the pass and, in smooth, loads the first screen's picture (decoding a picture
    /// takes a few frames' time), so the part's first frame does not wait for it.
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        let smooth = self.style == Style::Smooth;
        let (_, pass) = self.ensure(gpu);
        if smooth {
            pass.preload(gpu, 0);
        }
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
