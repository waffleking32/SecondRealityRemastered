//! Helpers shared by GLENZ's test binaries.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Runs a binary's GPU tests one at a time, so no other device in the process allocates while
/// one renders. On Dozen (RTX 3090, WSL2) an identical command stream sometimes reads one wrong
/// coverage sample in one 8-pixel run of one row (6 pixels of row 141 at tick 2700, 320×180),
/// depending on depth textures created elsewhere, on this device or another, that nothing here
/// touches: 10 of 250 parallel runs of the golden binary failed, 0 of 150 with this lock, never on
/// lavapipe. It works around the driver; it is not a fix. The measurements are in
/// `docs/superpowers/rulings/2026-11-19-review-round3.md`, "GLENZ flaky test".
pub fn one_device_at_a_time() -> MutexGuard<'static, ()> {
    static GPU: Mutex<()> = Mutex::new(());
    GPU.lock().unwrap_or_else(PoisonError::into_inner)
}
