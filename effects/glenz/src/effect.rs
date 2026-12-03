//! The whole GLENZ effect (spec §3): BEGLOGO's title picture held through the
//! music wait, the wipe closing over it as it greys, the plate's bounce and the
//! main loop, as a pure function of time, and the last frame held from tick 3313
//! on.
//!
//! The title picture is BEGLOGO's own pass ([`logos::TitlePicture`]): GLENZ draws
//! it first while it is on screen (ticks 0–755), and its own passes draw the
//! wipe's bands over it (spec §1, §4.2; ruling G4).

use logos::TitlePicture;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::pass::GlenzPass;
use crate::timeline::{DURATION_TICKS, Phase, Timeline};

/// GLENZ remastered, in one style.
pub struct Glenz {
    style: Style,
    built: Option<(Timeline, GlenzPass)>,
    /// BEGLOGO's picture, built the first time a frame before tick 756 is drawn.
    title: Option<TitlePicture>,
}

impl Glenz {
    pub fn new(style: Style) -> Glenz {
        Glenz {
            style,
            built: None,
            title: None,
        }
    }

    /// Builds the timeline (the replays) and the pass, once.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, GlenzPass) {
        self.built
            .get_or_insert_with(|| (Timeline::new(), GlenzPass::new(gpu)))
    }
}

/// Works with a target of any sample count: the pass keeps its own coverage
/// texture at the style's sample count and composites into the target's
/// resolved `view`, as the title picture's pass draws into it. `render` records
/// and submits its own encoder.
impl Effect<Gpu> for Glenz {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let state = {
            let (timeline, _) = self.ensure(gpu);
            timeline.at_in(t.ticks(), style, frame)
        };
        let shows_title = matches!(state.phase, Phase::Title | Phase::Wipe);
        if shows_title && self.title.is_none() {
            self.title = Some(TitlePicture::new(gpu, style));
        }
        let (_, pass) = self.built.as_mut().expect("ensured above");
        let title = self.title.as_mut();
        gpu.submit("glenz", |enc| {
            if shows_title {
                let title = title.expect("built above");
                title.draw(gpu, enc, target, frame, state.wipe.2);
            }
            pass.draw(gpu, enc, target, &state, frame, style)
        });
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "glenz"
    }
}
