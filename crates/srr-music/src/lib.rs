//! Deterministic music for Second Reality Remastered: the faithful port's `sr-audio` player
//! (adapted from the port's `audio.rs` and `shell/music.rs`), started where each part's music
//! starts in the original so the parts line up with its cues.
//!
//! - [`Music`] and the per-part [`Start`]s (`song.rs`): the player, polled once a tick.
//! - [`Live`] (`live.rs`): plays a [`Music`] or a [`Playlist`] of them on the audio device, with
//!   a clock smoothed from the device's position (`clock.rs`) that the player's frames follow.
//! - [`render_wav`], [`render_wav_from`] and [`render_runs`] (`wav.rs`): the same music written
//!   offline as a WAV, for video export.

mod clock;
mod live;
mod song;
mod wav;

pub use live::{Live, Playlist};
pub use song::{
    ALKU_START, BEGLOGO_START, CRED_START, DDSTARS_START, ENDLOGO_START, ENDSCRL_START,
    GLENZ_START, JPLOGO_START, LNSZOOM_START, MINVBALL_START, MNTSCRL_START, Music, PAM_START,
    PANICEND_START, PLZPART_START, RAYSCRL_START, SAMPLE_RATE, SINFLD_START, Start, TECHNO_START,
    TUNNELI_START, U2A_START, U2E_START, lead_frames,
};
pub use wav::{Run, render_runs, render_wav, render_wav_from};
