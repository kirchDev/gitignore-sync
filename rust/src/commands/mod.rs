//! Thin commands over the pure core. Each returns the process exit code.

pub mod audit;
pub mod check;
pub mod edit;
pub mod info;
pub mod init;
pub mod list;
pub mod prompt;
pub mod report;
pub mod stacks;
pub mod sync;

use std::fmt::Display;

/// What a command can fail with beyond its own reported exit code.
#[derive(Debug)]
pub struct Failure(pub String);

impl<E: Display> From<E> for Failure {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

pub type Outcome = Result<i32, Failure>;

/// The message every command that needs a region gives when there is none.
pub(crate) fn no_region(file: &str) -> i32 {
    crate::ui::error(&format!(
        "{file} has no managed region — run {} first.",
        crate::ui::cyan("gitignore-sync init")
    ));
    1
}
