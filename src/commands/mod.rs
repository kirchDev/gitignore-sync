//! Thin commands over the pure core. Each returns the process exit code.

pub mod audit;
pub mod check;
pub mod edit;
pub mod info;
pub mod init;
pub mod list;
pub mod prompt;
pub mod report;
pub mod self_update;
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
pub const UPDATE_COMMAND: &str = "gitignore-sync self-update";

/// Refuse to rewrite a file a newer binary rendered: re-rendering it would
/// quietly downgrade its blocks. Returns the exit code when it refused.
pub(crate) fn refuse_newer(file: &str, text: &str) -> Option<i32> {
    let newer = crate::gitignore::newer_markers(text);
    if newer.is_empty() {
        return None;
    }
    for n in &newer {
        crate::ui::error(&format!(
            "{file} names {}, but this gitignore-sync ({}) only knows {} up to v{}.",
            crate::ui::cyan(&n.marker),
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
pub(crate) fn newer_than_binary(file: &str, text: &str) -> bool {
    let newer = crate::gitignore::newer_markers(text);
    if newer.is_empty() {
        return false;
    }
    for n in &newer {
        crate::ui::error(&format!(
            "{file} names {}, newer than this gitignore-sync ({}) knows.",
            crate::ui::cyan(&n.marker),
            crate::VERSION
        ));
    }
    crate::ui::detail(&format!(
        "Update gitignore-sync before checking: {}",
        crate::ui::cyan(UPDATE_COMMAND)
    ));
    true
}

/// Write `output` over the `.gitignore` that read as `before` — unless the
/// file changed in between. A prompt can stay open for minutes, and whatever
/// landed meanwhile (a newer version's blocks, a teammate's pull) would
/// otherwise be overwritten from the stale read, and so would a second
/// gitignore-sync run that wrote in between.
pub fn write_checked(dir: &str, file: &str, before: &str, output: &str) -> Outcome {
    // Held from the last read to the rename, then released on return.
    let _lock = crate::io::lock_dir(dir)?;
    let now = crate::io::read_gitignore(dir)?;
    if let Some(code) = refuse_newer(file, &now) {
        return Ok(code);
    }
    if now != before {
        crate::ui::error(&format!(
            "{file} changed while this command ran. Nothing was written — run it again."
        ));
        return Ok(1);
    }
    crate::io::write_gitignore(dir, output)?;
    crate::ui::success(&format!("Wrote {file}"));
    Ok(0)
}
