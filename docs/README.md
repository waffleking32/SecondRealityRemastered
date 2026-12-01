# Design documents

For a readable account of what the remaster does, with pictures, see the
[wiki](https://github.com/waffleking32/SecondRealityRemastered/wiki); the documents here are the
working record it is drawn from. The specs are the designs as they were decided and amended:
where one disagrees with the code, the code is right, and the wiki is the account of what each
part does now.

- `superpowers/specs/`: the design of each part and of the shared pieces, one document each: the
  foundation (`2026-11-01-remastered-plzpart-design.md`, also PLZPART's), one per part, sharp
  pixels (how smooth draws the hand-drawn pictures) and the demo sequence. Code comments cite
  them by section ("spec §4.3"). Each spec holds the part's present design, including what was
  changed after the reviewer watched it, and ends with its rulings.
- `superpowers/rulings/`: decisions recorded while building, each with its reason: one file per
  part, and files for the cross-part changes (the plasma fixes, sharp pixels, the demo sequence,
  the landscape band's glow). Each ruling has an id (MS-P1, AK-T1, EL-N1, ...) whose prefix names
  the part; specs and other rulings cite them by it, code comments by file name. The build
  rulings are grouped by the step of the part's implementation plan they were made in ("Task 3");
  the plans themselves were checklists, finished, and are not kept.
- The replacement art, its recipes and the reviewer's choices of them are in
  `assets/art/README.md`.

The dated file names give the order. A later document can supersede part of an earlier one, which
then carries a note saying so. Changes made after review are dated by the day they were made.
Measurements name the adapter they ran on: "Dozen" is Mesa's Vulkan-on-Direct3D 12 driver under
WSL2 (the author's RTX 3090), "lavapipe" Mesa's software Vulkan driver, which CI uses. Images and
scripts the documents mention by file name were working files of the review and are not in the
repository.
