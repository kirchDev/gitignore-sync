//! Ctrl+C. One SIGINT handler for the whole process (the `ctrlc` crate
//! allows one), installed on first need.
//!
//! By default the signal is absorbed: during a prompt its read ends as an
//! interrupt, which the prompt turns into a cancel. Once `self-update` is
//! [`armed`] — past its last question, while it downloads, stages and
//! renames — the signal ends the run instead: the staging directories this
//! run [`track`]s are removed, nothing else is, and the process exits 130.
//! A signal that arrived while unarmed is still seen by [`interrupted`].

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

static INTERRUPTED: AtomicBool = AtomicBool::new(false);
static ARMED: AtomicBool = AtomicBool::new(false);
/// Held while a staging directory is created or removed, and by the handler
/// from its cleanup to the exit: no directory appears in between.
static TRACKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Install the handler, once.
pub fn install() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let _ = ctrlc::set_handler(|| {
            INTERRUPTED.store(true, Ordering::SeqCst);
            if ARMED.load(Ordering::SeqCst) {
                let tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
                for dir in tracked.iter() {
                    let _ = std::fs::remove_dir_all(dir);
                }
                eprintln!("\nInterrupted. Nothing was replaced.");
                std::process::exit(130);
            }
        });
    });
}

/// From now on Ctrl+C ends the run, cleaning up what [`track`] holds.
/// Disarmed again when the guard drops.
pub fn armed() -> Armed {
    install();
    ARMED.store(true, Ordering::SeqCst);
    Armed
}

pub struct Armed;

impl Drop for Armed {
    fn drop(&mut self) {
        ARMED.store(false, Ordering::SeqCst);
    }
}

/// Whether Ctrl+C was pressed at any point of this run.
pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

/// Create `dir` with `create` while the handler cannot run its cleanup, and
/// remember it for that cleanup.
pub fn track<T>(dir: &Path, create: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    let value = create()?;
    tracked.push(dir.to_path_buf());
    Ok(value)
}

/// Remove `dir` with `remove`, and forget it.
pub fn untrack(dir: &Path, remove: impl FnOnce()) {
    let mut tracked = TRACKED.lock().unwrap_or_else(|e| e.into_inner());
    remove();
    tracked.retain(|d| d != dir);
}
