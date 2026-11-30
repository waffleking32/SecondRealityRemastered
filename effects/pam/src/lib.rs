//! PAM remastered: the explosion over the landscape between U2A and BEGLOGO.
//! Spec `docs/superpowers/specs/2026-11-02-remastered-pam-design.md`.
//!
//! The landscape hold (ticks 0–195) is `landscape`'s, exactly as U2A's Done
//! phase draws it. PAM's own: the original's `PAM/OUT.ANI` animation and
//! `PAL.PAL` palette (`ANIM.C`; read as the port's `parts/pam.rs` does,
//! [`anim`]), the palette washes ([`wash`], §3, §4.3), the tick-to-frame
//! [`timeline`] (§3, §4.4) and the classic CPU picture the port's dumps pin
//! ([`reference`](mod@reference)). Smooth's: the [`grade`] and background page, the frames
//! and the page through `srr-picture` (their difference the delta added to
//! the landscape) and the pinned motion-compensated in-betweens ([`warp`]).
//! Both styles in one full-screen [`pass`], and the whole part as an
//! `Effect` ([`Pam`]).

pub mod anim;
pub mod effect;
pub mod grade;
pub mod pass;
pub mod reference;
pub mod timeline;
pub mod warp;
pub mod wash;

pub use effect::{DURATION_TICKS, Pam};
