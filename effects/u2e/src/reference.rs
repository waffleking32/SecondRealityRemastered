//! U2E's CPU reference: [`visu::reference`] at the stream set, cleared to
//! [`CLEAR`], with U2E's projection and order hacks.

pub use visu::reference::*;

use visu::fixed::{DrawConfig, OrderHacks};
use visu::poses::Stream;

use crate::extended::Extended;
use crate::scene::Scene;

/// The page at whole state `n`, drawn as the port's `Driver::draw_frame`
/// draws it (`U2E.C:394-431`): cleared to 255, the shipped window and
/// `camera_angle(0x1c00, 225)`, the stream set in painter's order, with the
/// object-level `project_all` early-out and the per-face screen-flag cull.
pub fn frame(scene: &Scene, ext: &Extended, n: u32) -> Vec<u8> {
    let replay = ext.replay();
    visu::reference::frame(
        scene,
        &Stream(replay),
        n,
        &DrawConfig::at(replay, n, OrderHacks::U2e),
        Clear::Byte(CLEAR),
    )
}
