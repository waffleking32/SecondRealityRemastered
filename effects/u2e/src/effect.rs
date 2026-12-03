//! The whole U2E effect: the state at time `t` ([`Timeline::at`]) drawn by
//! [`U2ePass`], as a pure function of time. Classic steps the intro and the
//! fade at whole ticks; smooth runs at continuous ticks. From tick 3,899 on,
//! the last frame (tick 3,898, all white) holds.
//!
//! Ticks 0–48 show JPLOGO's settled picture whitening, drawn by JPLOGO's own
//! pass ([`logos::JellyPicture`]): tick 0 is JPLOGO's last frame (spec §4.2,
//! ruling U16).

use logos::JellyPicture;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, Target};

use crate::extended::set_for;
use crate::mesh;
use crate::pass::{U2ePass, view_transform};
use crate::timeline::{DURATION_TICKS, Phase, Timeline};

/// U2E remastered, in one style.
pub struct U2e {
    style: Style,
    built: Option<(Timeline, U2ePass)>,
    /// JPLOGO's picture, built the first time a frame before tick 49 is drawn.
    picture: Option<JellyPicture>,
}

impl U2e {
    pub fn new(style: Style) -> U2e {
        U2e {
            style,
            built: None,
            picture: None,
        }
    }

    /// Builds the timeline (the scene, its replay and extended set) and the
    /// pass, once.
    fn ensure(&mut self, gpu: &Gpu) -> &mut (Timeline, U2ePass) {
        self.built
            .get_or_insert_with(|| (Timeline::new(), U2ePass::new(gpu)))
    }
}

/// Works with a target of any sample count: classic draws into the
/// resolved `view`, smooth into `msaa_view` (resolved) or `view`. `render`
/// records and submits its own encoder.
impl Effect<Gpu> for U2e {
    fn prepare(&mut self, gpu: &Gpu, _frame: &Framing) {
        self.ensure(gpu);
    }

    fn render(&mut self, gpu: &Gpu, target: &Target, t: &Time, frame: &Framing) {
        let style = self.style;
        let state = self.ensure(gpu).0.at(t.ticks(), style);
        if state.phase == Phase::Picture {
            let picture = self
                .picture
                .get_or_insert_with(|| JellyPicture::new(gpu, style));
            gpu.submit("u2e", |enc| {
                picture.draw(gpu, enc, target, frame, f64::from(state.whiten))
            });
            return;
        }
        let (tl, pass) = self.built.as_mut().expect("ensured above");
        let vertices = mesh::build(tl, &state, set_for(frame));
        gpu.submit("u2e", |enc| {
            pass.draw(gpu, enc, target, &state, &vertices, view_transform(frame))
        });
    }

    fn duration(&self) -> Time {
        Time::from_ticks(DURATION_TICKS)
    }

    fn name(&self) -> &'static str {
        "u2e"
    }
}
