//! The shipped stills: one file per slot, at the slot's size, decodable by the art slot.

use cred_stills::{Mask, SLOTS, STILL};

#[test]
fn the_table_has_every_screen_in_order() {
    for (i, slot) in SLOTS.iter().enumerate() {
        assert_eq!(slot.screen, i);
        assert!(!slot.part.is_empty() && !slot.note.is_empty());
        if slot.part != "cred" {
            remastered::registry::find(slot.part).unwrap();
        }
        if let Mask::Rect { x0, x1, y0, y1 } = slot.mask {
            assert!(0.0 <= x0 && x0 < x1 && x1 <= 320.0 && 0.0 <= y0 && y0 < y1 && y1 <= 240.0);
        }
    }
}

#[test]
fn every_slot_has_a_file_of_the_right_size() {
    for slot in &SLOTS {
        let name = format!("cred-{:02}", slot.screen);
        let png =
            srr_picture::art::lookup(&name).unwrap_or_else(|| panic!("{name} is not bundled"));
        let art = srr_picture::validate_art(png, (160, 100), true, &[8]).unwrap();
        assert_eq!((art.width as usize, art.height as usize), STILL, "{name}");
        let opaque = art.texels.iter().all(|t| t[3] >= 1.0);
        assert_eq!(
            opaque,
            slot.mask == Mask::Opaque,
            "{name}: alpha against its mask"
        );
    }
}
