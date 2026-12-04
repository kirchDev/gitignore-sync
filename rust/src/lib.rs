//! gitignore-sync: keep a repo's `.gitignore` maintained.
//!
//! `gitignore` (parse, render, reconcile) and `templates` touch no filesystem.
//! Filesystem contact is limited to `io`, `detect`, `discover` and the
//! `check`, `audit` and `info` commands.

pub mod commands;
pub mod detect;
pub mod discover;
pub mod gitignore;
pub mod io;
pub mod js;
pub mod templates;
pub mod ui;

/// Injected by `build.rs` from ../package.json.
pub const VERSION: &str = env!("APP_VERSION");
