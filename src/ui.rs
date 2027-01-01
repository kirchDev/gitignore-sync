//! Terminal output in consola's shape: info, success and plain lines on
//! stdout, warnings and errors on stderr.
//!
//! A write that fails is never swallowed into a success: `main` turns it into
//! exit 1 (a full disk under `info --json > file`, a closed stderr under a
//! failing `check`). The one quiet case is a stdout pipe its reader closed
//! (`| head`): later output is dropped, the command's own exit code stands.

use std::io::{ErrorKind, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

static STDOUT_CLOSED: AtomicBool = AtomicBool::new(false);
static WRITE_ERROR: Mutex<Option<String>> = Mutex::new(None);

#[derive(Clone, Copy)]
enum Stream {
    Out,
    Err,
}

fn record(stream: Stream, result: std::io::Result<()>) {
    let Err(e) = result else { return };
    if matches!(stream, Stream::Out) && e.kind() == ErrorKind::BrokenPipe {
        STDOUT_CLOSED.store(true, Ordering::Relaxed);
        return;
    }
    let what = match stream {
        Stream::Out => "stdout",
        Stream::Err => "stderr",
    };
    let mut slot = WRITE_ERROR.lock().unwrap_or_else(|p| p.into_inner());
    slot.get_or_insert_with(|| format!("could not write to {what}: {e}"));
}

fn write_to(stream: Stream, bytes: &[u8]) {
    let result = match stream {
        Stream::Out => {
            if STDOUT_CLOSED.load(Ordering::Relaxed) {
                return;
            }
            let mut out = std::io::stdout().lock();
            out.write_all(bytes).and_then(|()| out.flush())
        }
        Stream::Err => {
            let mut err = std::io::stderr().lock();
            err.write_all(bytes).and_then(|()| err.flush())
        }
    };
    record(stream, result);
}

/// The first output error of this run, if any. `main` makes it exit 1.
pub fn write_error() -> Option<String> {
    WRITE_ERROR
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

fn stdout_color_enabled(disabled: bool, forced: bool) -> bool {
    !disabled && (forced || std::io::stdout().is_terminal())
}

static ON: OnceLock<bool> = OnceLock::new();
static QUIET: AtomicBool = AtomicBool::new(false);

pub fn configure(globals: &zunder::Globals) {
    QUIET.store(globals.quiet, Ordering::Relaxed);
    if globals.format != "human" || globals.color != clap::ColorChoice::Auto {
        let _ = ON.set(globals.format == "human" && globals.color == clap::ColorChoice::Always);
    }
}

fn enabled() -> bool {
    *ON.get_or_init(|| {
        stdout_color_enabled(
            std::env::var_os("NO_COLOR").is_some(),
            std::env::var_os("FORCE_COLOR").is_some(),
        )
    })
}

fn paint(open: u8, close: u8, s: &str) -> String {
    if enabled() {
        format!("\x1b[{open}m{s}\x1b[{close}m")
    } else {
        s.to_owned()
    }
}

pub fn dim(s: &str) -> String {
    paint(2, 22, s)
}
pub fn bold(s: &str) -> String {
    paint(1, 22, s)
}
pub fn red(s: &str) -> String {
    paint(31, 39, s)
}
pub fn green(s: &str) -> String {
    paint(32, 39, s)
}
pub fn yellow(s: &str) -> String {
    paint(33, 39, s)
}
pub fn cyan(s: &str) -> String {
    paint(36, 39, s)
}

fn line(stream: Stream, s: &str) {
    write_to(stream, format!("{s}\n").as_bytes());
}

/// Raw text to stdout, no newline added — for `--json` and `info`.
pub fn print(s: &str) {
    write_to(Stream::Out, s.as_bytes());
}

pub fn log(s: &str) {
    line(Stream::Out, s);
}

/// Installers read the bare version from a pipe, even with `FORCE_COLOR`.
pub fn log_version(version: &str) {
    let disabled = std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
        || std::env::var("TERM").as_deref() == Ok("dumb");
    if stdout_color_enabled(disabled, false) {
        let colorterm = std::env::var("COLORTERM").ok();
        log(&colored_version(version, colorterm.as_deref()));
    } else {
        log(version);
    }
}

fn colored_version(version: &str, colorterm: Option<&str>) -> String {
    let blue = match colorterm {
        Some("truecolor" | "24bit") => "\x1b[38;2;56;189;248m",
        _ => "\x1b[38;5;75m",
    };
    format!("\x1b[1m{blue}#\x1b[39mgitignore-sync{blue}:\x1b[39m\x1b[0m {version}")
}

pub fn info(s: &str) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    line(Stream::Out, &format!("{} {s}", cyan("ℹ")));
}
pub fn success(s: &str) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    line(Stream::Out, &format!("{} {s}", green("✔")));
}
pub fn warn(s: &str) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    line(Stream::Err, &format!("{} {s}", yellow("⚠")));
}
pub fn error(s: &str) {
    line(Stream::Err, &format!("{} {s}", red("✖")));
}

/// An indented follow-up line under a warning or an error, on stderr with it.
pub fn detail(s: &str) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    line(Stream::Err, &format!("  {s}"));
}

pub fn join_with<S: AsRef<str>>(items: &[S], paint: fn(&str) -> String, sep: &str) -> String {
    items
        .iter()
        .map(|s| paint(s.as_ref()))
        .collect::<Vec<_>>()
        .join(sep)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truecolor_version_colors_the_punctuation_and_resets_before_the_number() {
        for colorterm in ["truecolor", "24bit"] {
            assert_eq!(
                colored_version("1.2.3", Some(colorterm)),
                "\x1b[1m\x1b[38;2;56;189;248m#\x1b[39mgitignore-sync\x1b[38;2;56;189;248m:\x1b[39m\x1b[0m 1.2.3"
            );
        }
    }
}
