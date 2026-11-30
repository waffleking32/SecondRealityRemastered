# Design documents

- `superpowers/specs/`: the design of each part and of the shared pieces, one document each. Code
  comments cite them by section ("spec §4.3").
- `superpowers/rulings/`: decisions recorded while building and reviewing, each with its reason.
  Each has an id (R5-E1, MS-P1, ...) whose prefix names the part or the review round; specs and
  other rulings cite them by it, code comments by file name.
- `superpowers/plans/`: the step-by-step implementation plans the parts were built from. They are
  finished and kept for the record; the specs and rulings hold the decisions.

The dated file names give the order. A later document can supersede part of an earlier one, which
then carries a note saying so. Measurements name the adapter they ran on: "Dozen" is Mesa's
Vulkan-on-Direct3D 12 driver under WSL2 (the author's RTX 3090), "lavapipe" Mesa's software
Vulkan driver, which CI uses. Images and scripts the documents mention by file name were working
files of the review and are not in the repository.
