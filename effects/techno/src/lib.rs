//! TECHNO remastered. The shared sine table ([`sin1024`]) and the
//! interference rings ([`rings`]): the two analytic pictures, their lookup
//! table, the two passes' parameters and the classic integer model. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-techno-design.md` §4.2.

pub mod rings;
pub mod sin1024;
