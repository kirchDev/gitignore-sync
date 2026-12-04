//! gitignore-sync: keep a repo's `.gitignore` maintained.
//!
//! `gitignore` (parse, render, reconcile) and `templates` touch no filesystem.
//! Filesystem contact is limited to `io`, `detect`, `discover`, `install`
//! and the `check`, `audit` and `info` commands. Network access is limited
//! to `release`.

pub mod commands;
pub mod detect;
pub mod discover;
pub mod gitignore;
pub mod install;
pub mod io;
pub mod js;
pub mod release;
pub mod templates;
pub mod ui;
pub mod version;

/// Cargo.toml's version, which release-please keeps equal to package.json's.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
