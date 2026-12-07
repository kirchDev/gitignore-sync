//! gitignore-sync: keep a repo's `.gitignore` maintained.
//!
//! `gitignore` (parse, render, reconcile) and `templates` touch no filesystem.
//! Filesystem contact is limited to `io`, `detect`, `discover`, `install`,
//! `update_check`, `update_notice` and the `check`, `audit`, `info` and
//! `self-update` commands. Network access is limited to `release`.

pub mod commands;
pub mod detect;
pub mod discover;
pub mod fingerprints;
pub mod gitignore;
pub mod install;
pub mod interrupt;
pub mod io;
pub mod js;
pub mod release;
pub mod templates;
pub mod ui;
pub mod update_check;
pub mod update_notice;
pub mod version;

/// Cargo.toml's version, which release-please keeps equal to package.json's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
