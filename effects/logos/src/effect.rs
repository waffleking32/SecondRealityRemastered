//! The three whole effects: a part's state at time `t` ([`Timeline::at`])
//! drawn by [`LogoPass`], as a pure function of time. Classic steps the
//! port's frames per whole tick; smooth runs at continuous ticks. BEGLOGO
//! lasts 172 ticks, JPLOGO 785 and ENDLOGO 608 (spec §3); after the end the
//! last whole tick holds. Smooth ENDLOGO draws its two nuts as ray-marched
//! geometry instead ([`NutsPass`], ruling R7-E1), under the picture's fades.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::fade::{self, Part};
use crate::nuts_pass::NutsPass;
use crate::pass::LogoPass;
use crate::picture;
use crate::timeline::{Kind, Timeline};

/// BEGLOGO, JPLOGO or ENDLOGO remastered, in one style.
pub struct Logo {
    kind: Kind,
    style: Style,
    built: Option<Draw>,
}

/// What draws the part's frames, built on first use (both boxed: the jelly's tables and the
/// pass's palettes are inline, and the variants stay one pointer each).
enum Draw {
    /// The picture or the jelly through its timeline: every part in classic, BEGLOGO and
    /// JPLOGO in smooth.
    Pass(Box<(Timeline, LogoPass)>),
    /// ENDLOGO in smooth: the nuts, under the picture's smooth fade.
    Nuts(Box<NutsPass>),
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

    /// ENDLOGO: the Future Crew logo, in from white and out to black. Classic shows the
    /// picture; smooth its two nuts as ray-marched geometry ([`NutsPass`]).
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

    /// Whether this part draws ENDLOGO's nuts (ENDLOGO in smooth).
    pub fn draws_nuts(&self) -> bool {
        self.kind == Kind::End && self.style == Style::Smooth
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn style(&self) -> Style {
        self.style
    }

    /// Builds what draws the part, once: the nuts' pass, or the part's picture (JPLOGO: its
    /// strip) decoded, its timeline (JPLOGO: the jelly) and the picture pass. The pictures are
    /// embedded, so their decode failing is a build defect.
    fn ensure(&mut self, gpu: &Gpu) -> &mut Draw {
        let (kind, nuts) = (self.kind, self.draws_nuts());
        self.built.get_or_insert_with(|| {
            if nuts {
                return Draw::Nuts(Box::new(NutsPass::new(gpu)));
            }
            let picture = match kind {
                Kind::Beg => picture::beglogo(),
                Kind::Jp => picture::jplogo_strip(),
                Kind::End => picture::endlogo(),
            }
            .expect("the LOGOS pictures are embedded and decode");
            Draw::Pass(Box::new((
                Timeline::new(kind, &picture),
                LogoPass::new(gpu, kind, &picture),
            )))
        })
    }
}

/// Works with a target of any sample count: the passes draw single-sample
/// into the target's resolved `view`. `render` records and submits its own
/// encoder.
impl Effect<Gpu> for Logo {
    fn prepare(&mut self, gpu: &Gpu, frame: &Framing) {
        if let Draw::Nuts(nuts) = self.ensure(gpu) {
            nuts.prepare(gpu, frame);
        }
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let (style, name, last) = (self.style, self.name(), self.kind.last_tick());
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(name) });
        // Both clamp to [0, last tick], so the last frame holds after the end.
        match self.ensure(gpu) {
            Draw::Pass(built) => {
                let (tl, pass) = &mut **built;
                let state = tl.at(t.ticks(), style);
                pass.draw(gpu, &mut enc, target, &state, frame, style);
            }
            Draw::Nuts(nuts) => {
                let tick = t.ticks().clamp(0.0, last as f64);
                let fade = fade::smooth_c(Part::End, tick);
                nuts.draw(gpu, &mut enc, target, fade, tick, frame);
            }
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
