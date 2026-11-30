//! Deterministic music for Second Reality Remastered: the faithful port's `sr-audio` player
//! wrapped so effects can line up with the original's cues, plus an offline WAV writer.

mod clock;
mod live;
mod song;
pub mod wav;

pub use clock::Clock;
pub use live::{Live, Playlist};
pub use song::{
    ALKU_START, BEGLOGO_START, CRED_START, DDSTARS_START, ENDLOGO_START, ENDSCRL_START,
    GLENZ_START, JPLOGO_START, LNSZOOM_START, MINVBALL_START, MNTSCRL_START, Music, PAM_START,
    PANICEND_START, PLZPART_START, RAYSCRL_START, SAMPLE_RATE, SINFLD_START, Start, TECHNO_START,
    TUNNELI_START, U2A_START, U2E_START, lead_frames,
};
pub use wav::{render_wav, render_wav_from};
