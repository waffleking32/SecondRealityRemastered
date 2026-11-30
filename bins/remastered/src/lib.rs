//! The player's library half: the effect registry, the demo sequence, the preloader, the exporter
//! and the embedded music, shared by the `remastered` binary, its integration tests and
//! `tools/cred-stills`. The binary's `main.rs` maps all of its modules.

pub mod assets;
pub mod export;
pub mod preload;
pub mod registry;
pub mod sequence;
