//! Classic's first-frame group quirk: the slot allocator's replay (spec §4.5
//! "Colours").
//!
//! Adapted from the port's `bins/secondreality/src/parts/glenz/poly.rs`
//! (`build`, lines 343-372, over `ColourState::face`, `hidden_face` and
//! `visible_face`'s allocation, `VEC.ASM:413-462`). The port keys slots by
//! the colour word's low byte (A37); the first solid's words are distinct,
//! so the key is the face.

use srr_core::Style;

use crate::geometry::{cross, pose1, project};
use crate::model::{POINTS, TRIANGLES};
use crate::physics::MainFrame;

/// The allocator's even candidates (`mov cx,15; mov bp,2`, `VEC.ASM:454`).
const CANDIDATES: std::ops::RangeInclusive<u8> = 2..=30;
/// What the scan leaves when every candidate is taken (never reached).
const EXHAUSTED: u8 = 32;

/// For each frame F (index F; entry 0 and frames without the first solid are
/// all `None`), the slot each first-solid face was freshly given on F.
///
/// The walk is the port's `build`: faces in table order, interleaved. A
/// hidden face (`cross < 0`) frees its slot when the walk reaches it; a
/// visible face with no slot takes the lowest even slot 2..=30 free at that
/// moment. Visibility is classic's, at whole frames.
pub fn replay(frames: &[MainFrame]) -> Vec<[Option<u8>; 24]> {
    let mut owned = [0u8; 24];
    let mut used = [false; EXHAUSTED as usize + 1];
    let mut out = vec![[None; 24]; frames.len()];
    for (f, fresh) in out.iter_mut().enumerate().skip(1) {
        let Some(pose) = pose1(frames, f as f64, Style::Classic) else {
            continue;
        };
        let p = project(&POINTS, &pose);
        for (face, &tri) in TRIANGLES.iter().enumerate() {
            if cross(&p, tri) < 0.0 {
                // `hidden_face`: the entry and its pool bit.
                used[owned[face] as usize] = false;
                owned[face] = 0;
            } else if owned[face] == 0 {
                let slot = CANDIDATES
                    .step_by(2)
                    .find(|&s| !used[s as usize])
                    .unwrap_or(EXHAUSTED);
                owned[face] = slot;
                used[slot as usize] = true;
                fresh[face] = Some(slot);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::physics::{replay as replay_main, tests::FC_BACKPAL};
    use crate::timeline::MAIN_LAST_FRAME;

    fn visible(frames: &[MainFrame], f: usize) -> Option<[bool; 24]> {
        let p = project(&POINTS, &pose1(frames, f as f64, Style::Classic)?);
        Some(TRIANGLES.map(|t| cross(&p, t) >= 0.0))
    }

    #[test]
    fn slots_are_handed_out_in_table_order() {
        let frames = replay_main(FC_BACKPAL);
        let slots = replay(&frames);
        assert_eq!(slots.len(), frames.len());
        assert_eq!(slots[0], [None; 24]);
        let vis1 = visible(&frames, 1).unwrap();
        let first: Vec<u8> = slots[1].iter().flatten().copied().collect();
        let expected: Vec<u8> = (0..vis1.iter().filter(|&&v| v).count() as u8)
            .map(|i| 2 + 2 * i)
            .collect();
        assert_eq!(first, expected);
        for (i, slot) in slots[1].iter().enumerate() {
            assert_eq!(slot.is_some(), vis1[i], "face {i}");
        }
        // A face is fresh exactly when it turns visible (F 0 draws nothing);
        // no slot above 30 is ever handed out.
        let last = MAIN_LAST_FRAME as usize;
        for (f, fresh) in slots.iter().enumerate().take(last + 1).skip(1) {
            let now = visible(&frames, f).unwrap_or([false; 24]);
            let before = visible(&frames, f - 1)
                .filter(|_| f > 1)
                .unwrap_or([false; 24]);
            for (i, slot) in fresh.iter().enumerate() {
                assert_eq!(slot.is_some(), now[i] && !before[i], "F {f} face {i}");
                if let Some(slot) = *slot {
                    assert!((2..=30).contains(&slot) && slot % 2 == 0, "F {f}: {slot}");
                }
            }
        }
        assert!(slots[2120..].iter().all(|s| *s == [None; 24]));
    }

    /// The walk is interleaved: a hidden face frees its slot only when the
    /// walk reaches it. An allocator that frees every hidden face first
    /// differs on 207 frames, the first F 96 (face 2: 14, not 12).
    #[test]
    fn a_hidden_face_frees_its_slot_when_the_walk_reaches_it() {
        let frames = replay_main(FC_BACKPAL);
        let slots = replay(&frames);
        assert_eq!(slots[96][2], Some(14));
        let (mut owner, mut differs, mut first) = ([0u8; 24], 0, None);
        for (f, interleaved) in slots
            .iter()
            .enumerate()
            .take(MAIN_LAST_FRAME as usize + 1)
            .skip(1)
        {
            let Some(vis) = visible(&frames, f) else {
                break;
            };
            for i in 0..24 {
                if !vis[i] {
                    owner[i] = 0;
                }
            }
            let mut free_first = [None; 24];
            for i in 0..24 {
                if vis[i] && owner[i] == 0 {
                    let slot = (2..=30)
                        .step_by(2)
                        .find(|s| !owner.contains(s))
                        .unwrap_or(32);
                    owner[i] = slot;
                    free_first[i] = Some(slot);
                }
            }
            if free_first != *interleaved {
                differs += 1;
                first.get_or_insert(f);
            }
        }
        assert_eq!((first, differs), (Some(96), 207));
    }
}
