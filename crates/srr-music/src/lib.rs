//! Deterministic music for Second Reality Remastered: the faithful port's `sr-audio` player
//! wrapped so effects can line up with the original's cues, plus an offline WAV writer.

mod song;
pub mod wav;

pub use song::{Music, PLZPART_START, SAMPLE_RATE, Start};
pub use wav::render_wav;
