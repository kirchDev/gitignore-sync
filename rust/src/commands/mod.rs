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

/// The command that updates this binary, for messages that ask for it.
pub(crate) const UPDATE_COMMAND: &str = "gitignore-sync self-update";

/// Refuse to rewrite a file a newer binary rendered: re-rendering it would
/// quietly downgrade its blocks. Returns the exit code when it refused.
pub(crate) fn refuse_newer(file: &str, doc: &crate::gitignore::Document) -> Option<i32> {
    let newer = crate::gitignore::newer_sections(doc);
    if newer.is_empty() {
        return None;
    }
    for n in &newer {
        crate::ui::error(&format!(
            "{file} names {}, but this gitignore-sync ({}) only knows {} up to v{}.",
            crate::ui::cyan(&format!("{}@v{}", n.stack, n.version)),
            crate::VERSION,
            n.stack,
            n.known
        ));
    }
    crate::ui::detail("It was written by a newer version. Nothing was written.");
    crate::ui::detail(&format!(
        "Update first: {}",
        crate::ui::cyan(UPDATE_COMMAND)
    ));
    Some(1)
}

/// `check`'s side of [`refuse_newer`]: the gate fails rather than report a
/// drift that is really this binary being too old.
pub(crate) fn newer_than_binary(file: &str, newer: &[crate::gitignore::NewerSection]) -> bool {
    if newer.is_empty() {
        return false;
    }
    for n in newer {
        crate::ui::error(&format!(
            "{file} names {}, newer than this gitignore-sync ({}) knows.",
            crate::ui::cyan(&format!("{}@v{}", n.stack, n.version)),
            crate::VERSION
        ));
    }
    crate::ui::detail(&format!(
        "Update gitignore-sync before checking: {}",
        crate::ui::cyan(UPDATE_COMMAND)
    ));
    true
}
