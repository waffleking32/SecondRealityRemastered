# Working rules

- Branch `main`, remote `origin` (private). Push, merge and tag only with the user's explicit go-ahead.
- Git dependencies: `{ git = "https://github.com/waffleking32/SecondRealityRust", tag = "v2026-10-31.0" }` for `sr-audio`, `sr-assets`, `sr-engine` (HTTPS).
- Pin every direct dependency with `=x.y.z` in `[workspace.dependencies]`; commit `Cargo.lock`.
- Music: `PlayerOptions { quality: Quality::Enhanced, ..Default::default() }`, 48,000 Hz, stereo, never altered.
- `TICK_HZ = 70.086` (`f64`). Cues stay integer ticks.
- Never spin-wait; block on vsync, channels or condvars.
- One build at a time (shared `target/`). No git worktrees.
- Gate before each code commit: `cargo test --workspace` (0 failures, 0 warnings); `cargo clippy --workspace --all-targets -- -D warnings`, and again with `--release`.
- Run `cargo fmt`; the repo stays rustfmt-clean.
- Before a push, also run the suite on lavapipe, as CI does: `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json SRR_REQUIRE_GPU=1 cargo test --workspace --no-fail-fast`. Adapters differ; a test that only ran on Dozen has broken CI before.
- CI minutes are limited: merge finished branches locally and push once; `[skip ci]` on docs-only or CI-only pushes. macOS is off in the build matrix for now.
- Commit trailer: the attribution lines the session gives (a `Co-Authored-By` line for the model in use, and its `Claude-Session` line).
- GPU tests need an adapter (Mesa Dozen locally, lavapipe in CI). With none, print `skipped: no adapter` and return, unless `SRR_REQUIRE_GPU=1` (set by CI).
- Golden images are PNGs under `tests/golden/`; `SRR_BLESS=1` rewrites them; pass when <= 0.5% of pixels differ by more than 3/255 in any channel.
- Reference: the faithful port at `/home/ew/workplace/reality/SecondRealityRust`, `bins/secondreality/src/parts/plzpart/`. MIT, same author; CPU code and tests may be adapted. Note the source port file in each adapted file.
- Where a plan's expected value disagrees with the port, the port wins: fix the test and say so in the commit message. Where the port disagrees with the original source or binary (`/home/ew/workplace/reality/SecondReality`), the original wins.
