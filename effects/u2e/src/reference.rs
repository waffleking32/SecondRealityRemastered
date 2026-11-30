//! U2E's CPU reference page: [`visu::reference`] at the stream set, cleared
//! to [`CLEAR`], with U2E's order hacks.

use visu::fixed::{DrawConfig, OrderHacks};
use visu::poses::Stream;
use visu::reference::{CLEAR, Clear};
use visu::replay::Replay;
use visu::scene::Scene;

/// The page at whole state `n`, drawn as the port's `Driver::draw_frame`
/// draws it (`U2E.C:394-431`): cleared to 255, the shipped window and
/// `camera_angle(0x1c00, 225)`, the stream set in painter's order, with the
/// object-level `project_all` early-out and the per-face screen-flag cull.
pub fn frame(scene: &Scene, replay: &Replay, n: u32) -> Vec<u8> {
    visu::reference::frame(
        scene,
        &Stream(replay),
        n,
        &DrawConfig::at(replay, n, OrderHacks::U2e),
        Clear::Byte(CLEAR),
    )
}
