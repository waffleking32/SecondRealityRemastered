//! The three whole effects: a part's state at time `t` ([`Timeline::at`])
//! drawn by [`LogoPass`], as a pure function of time. Classic steps the
//! port's frames per whole tick; smooth runs at continuous ticks. BEGLOGO
//! lasts 172 ticks, JPLOGO 785 and ENDLOGO 608 (spec §3); after the end the
//! last whole tick holds.

use srr_core::{Effect, Experiment, Experiments, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::nuts_pass::NutsPass;
use crate::pass::LogoPass;
use crate::picture;
use crate::timeline::{Kind, LogoState, PictureFade, Timeline};

/// BEGLOGO, JPLOGO or ENDLOGO remastered, in one style.
pub struct Logo {
    kind: Kind,
    style: Style,
    built: Option<(Timeline, LogoPass)>,
    /// The `endlogo-3d` experiment (ENDLOGO, smooth only): the nuts as real geometry.
    nuts: Option<NutsPass>,
    three_d: bool,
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

    /// ENDLOGO with the experiments switched on; it reads [`Experiment::Endlogo3d`], which in
    /// the smooth style draws the two nuts as ray-marched geometry ([`NutsPass`]).
    pub fn endlogo_with(style: Style, experiments: Experiments) -> Logo {
        let mut logo = Logo::new(Kind::End, style);
        logo.three_d = style == Style::Smooth && experiments.has(Experiment::Endlogo3d);
        logo
    }

    fn new(kind: Kind, style: Style) -> Logo {
        Logo {
            kind,
            style,
            built: None,
            nuts: None,
            three_d: false,
        }
    }

    /// Whether the `endlogo-3d` experiment draws this part.
    pub fn three_d(&self) -> bool {
        self.three_d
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
        self.built.get_or_insert_with(|| build(kind, gpu))
    }
}

fn build(kind: Kind, gpu: &Gpu) -> (Timeline, LogoPass) {
    let picture = match kind {
        Kind::Beg => picture::beglogo(),
        Kind::Jp => picture::jplogo_strip(),
        Kind::End => picture::endlogo(),
    }
    .expect("the LOGOS pictures are embedded and decode");
    let tl = Timeline::new(kind, &picture);
    let pass = LogoPass::new(gpu, kind, &picture);
    (tl, pass)
}

/// Works with a target of any sample count: the pass draws single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder.
impl Effect<Gpu> for Logo {
    fn prepare(&mut self, gpu: &Gpu, frame: &Framing) {
        self.ensure(gpu);
        if self.three_d {
            self.nuts
                .get_or_insert_with(|| NutsPass::new(gpu))
                .prepare(gpu, frame);
        }
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let name = self.name();
        let three_d = self.three_d;
        if three_d && self.nuts.is_none() {
            self.nuts = Some(NutsPass::new(gpu));
        }
        let (tl, pass) = self.built.get_or_insert_with(|| build(self.kind, gpu));
        // `at` clamps to [0, last tick], so the last frame holds after the end.
        let state = tl.at(t.ticks(), style);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(name) });
        match (&mut self.nuts, state) {
            (
                Some(nuts),
                LogoState::Picture {
                    fade: PictureFade::Smooth(f),
                },
            ) if three_d => {
                let tick = t.ticks().clamp(0.0, self.kind.last_tick() as f64);
                nuts.draw(gpu, &mut enc, target, f, tick, frame);
            }
            _ => pass.draw(gpu, &mut enc, target, &state, frame, style),
        }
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
