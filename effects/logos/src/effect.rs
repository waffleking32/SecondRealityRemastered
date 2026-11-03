//! The three whole effects: a part's state at time `t` ([`Timeline::at`])
//! drawn by [`LogoPass`], as a pure function of time. Classic steps the
//! port's frames per whole tick; smooth runs at continuous ticks. BEGLOGO
//! lasts 172 ticks, JPLOGO 785 and ENDLOGO 608 (spec §3); after the end the
//! last whole tick holds.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::pass::LogoPass;
use crate::picture;
use crate::timeline::{Kind, Timeline};

/// BEGLOGO, JPLOGO or ENDLOGO remastered, in one style.
pub struct Logo {
    kind: Kind,
    style: Style,
    built: Option<(Timeline, LogoPass)>,
}

impl Logo {
    /// BEGLOGO: the title picture out of white.
    pub fn beglogo(style: Style) -> Logo {
        Logo::new(Kind::Beg, style)
    }

    /// JPLOGO: the jelly picture.
    pub fn jplogo(style: Style) -> Logo {
        Logo::new(Kind::Jp, style)
    }

    /// ENDLOGO: the Future Crew logo, in from white and out to black.
    pub fn endlogo(style: Style) -> Logo {
        Logo::new(Kind::End, style)
    }

    fn new(kind: Kind, style: Style) -> Logo {
        Logo {
            kind,
            style,
            built: None,
        }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Decodes the part's picture (JPLOGO: its strip), builds the timeline
    /// (JPLOGO: the jelly) and the pass, once. The pictures are embedded, so
    /// their decode failing is a build defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, LogoPass) {
        let kind = self.kind;
        self.built.get_or_insert_with(|| {
            let picture = match kind {
                Kind::Beg => picture::beglogo(),
                Kind::Jp => picture::jplogo_strip(),
                Kind::End => picture::endlogo(),
            }
            .expect("the LOGOS pictures are embedded and decode");
            let tl = Timeline::new(kind, &picture);
            let pass = LogoPass::new(gpu, kind, &picture);
            (tl, pass)
        })
    }
}

/// Works with a target of any sample count: the pass draws single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder.
impl Effect<Gpu> for Logo {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let name = self.name();
        let (tl, pass) = self.ensure(gpu);
        // `at` clamps to [0, last tick], so the last frame holds after the end.
        let state = tl.at(t.ticks(), style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(name) });
        pass.draw(gpu, &mut enc, target, &state, frame, style);
        gpu.queue.submit([enc.finish()]);
    }

    fn duration(&self) -> Time {
        Time::from_ticks(self.kind.duration_ticks() as f64)
    }

    fn name(&self) -> &'static str {
        match self.kind {
            Kind::Beg => "beglogo",
            Kind::Jp => "jplogo",
            Kind::End => "endlogo",
        }
    }
}
