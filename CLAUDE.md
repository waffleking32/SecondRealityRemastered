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
- Commit trailer: `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- GPU tests need an adapter (Mesa Dozen locally, lavapipe in CI). With none, print `skipped: no adapter` and return, unless `SRR_REQUIRE_GPU=1` (set by CI).
- Golden images are PNGs under `tests/golden/`; `SRR_BLESS=1` rewrites them; pass when <= 0.5% of pixels differ by more than 3/255 in any channel.
- Reference: the faithful port at `/home/ew/workplace/reality/SecondRealityRust`, `bins/secondreality/src/parts/plzpart/`. MIT, same author; CPU code and tests may be adapted. Note the source port file in each adapted file.
- Where a plan's expected value disagrees with the port, the port wins: fix the test and say so in the commit message.
