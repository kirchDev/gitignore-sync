//! The one line after a command's own output that says a newer release
//! exists. A run never waits for the network for it: the line comes from
//! the cache `self-update` and the background refresh write, and the
//! refresh is a detached copy of this binary, started at most once a day.

use std::io::{IsTerminal, Write};
use std::process::{Command, Stdio};

use crate::install::{Install, Probe};
use crate::ui;
use crate::update_check;

/// The hidden command the refresh runs as.
pub const REFRESH_COMMAND: &str = "__refresh-update-check";

fn set(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty())
}

/// `CI=false` and `CI=0` are how a CI says it is not one.
fn in_ci() -> bool {
    let ci = std::env::var("CI").unwrap_or_default();
    (!ci.is_empty() && ci != "false" && ci != "0")
        || ["TF_BUILD", "JENKINS_URL", "TEAMCITY_VERSION"]
            .iter()
            .any(|v| set(v))
}

/// Switched off by the user or by a CI: what the background refresh checks
/// again itself, since it has no terminal to look at.
fn switched_off() -> bool {
    let off = |name| std::env::var(name).is_ok_and(|v| !v.is_empty() && v != "0" && v != "false");
    off("GITIGNORE_SYNC_NO_UPDATE_CHECK") || off("NO_UPDATE_NOTIFIER") || in_ci()
}

/// Switched off by the user or by where it runs — before anything is read.
pub fn disabled() -> bool {
    switched_off()
        // Output that goes to a file or another program is being read by
        // something other than a person.
        || !std::io::stdout().is_terminal()
        || !std::io::stderr().is_terminal()
}

/// Print the notice when the cache knows a newer release, and start the
/// background refresh when the cache is due. Call after a command's output,
/// never for `--json`, `--version` or `self-update`. `build_flags` is
/// [`crate::commands::info::build_flags`], asked only when it matters.
pub fn after_run(build_flags: impl FnOnce() -> (bool, bool)) {
    if disabled() {
        return;
    }
    let cache = update_check::read();
    let due = update_check::due();
    let outdated = cache
        .as_ref()
        .filter(|c| crate::version::is_outdated(crate::VERSION, &c.latest));
    if outdated.is_none() && !due {
        return;
    }
    // Only an install this user can update hears about updates: a dev
    // build, a pinned devDependency, an npx copy or a directory owned by
    // someone else would be told about something they cannot act on.
    let (linked, source_build) = build_flags();
    let install = Install::detect(&Probe::current(linked, source_build));
    if install.blocker().is_some() {
        return;
    }
    if let Some(cache) = outdated
        && let Some(hint) = install.update_hint(&cache.latest)
    {
        // Not through `ui`: a notice that cannot be written is no reason to
        // fail the command it follows.
        let _ = writeln!(
            std::io::stderr(),
            "{} gitignore-sync {} is available (you have {}). Run {}",
            ui::cyan("ℹ"),
            ui::green(&cache.latest),
            crate::VERSION,
            ui::cyan(&hint)
        );
    }
    if due {
        spawn_refresh();
    }
}

/// Start this binary again as the refresh, detached: no stdio, its own
/// process group so the terminal's Ctrl+C does not reach it, and never
/// waited for. Only under a reservation ([`update_check::reserve`]): two
/// runs at once start one refresh, and a run that cannot record its
/// attempt starts none. A refresh that could not be started gives its
/// reservation back.
fn spawn_refresh() {
    let Some(reservation) = update_check::reserve() else {
        return;
    };
    let Ok(exe) = std::env::current_exe() else {
        reservation.abandon();
        return;
    };
    let mut command = Command::new(exe);
    command
        .arg(REFRESH_COMMAND)
        .env(update_check::CLAIM_VAR, reservation.claim())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    if command.spawn().is_err() {
        reservation.abandon();
    }
}

/// The refresh itself: one lookup, cached. Silent, whatever happens. The
/// hidden command can be run by hand too, so it checks again what the run
/// that started it checked — the opt-outs, a CI, an install this user cannot
/// update — and runs only by spending the claim of the reservation that
/// started it, made moments ago, once ([`update_check::claim`]).
pub fn refresh(build_flags: impl FnOnce() -> (bool, bool)) {
    let claim = std::env::var(update_check::CLAIM_VAR).unwrap_or_default();
    if switched_off() || !update_check::claim(&claim) {
        return;
    }
    let (linked, source_build) = build_flags();
    if Install::detect(&Probe::current(linked, source_build))
        .blocker()
        .is_some()
    {
        return;
    }
    if let Ok(latest) = crate::release::latest_version() {
        update_check::write(&latest);
    }
}
