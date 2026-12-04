//! Terminal output in consola's shape: info, success and plain lines on
//! stdout, warnings and errors on stderr. A closed pipe (`| head`) ends the
//! process quietly, the way every other CLI in a pipe stops.

use std::io::{ErrorKind, IsTerminal, Write};
use std::sync::OnceLock;

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        if std::env::var_os("NO_COLOR").is_some() {
            return false;
        }
        std::env::var_os("FORCE_COLOR").is_some() || std::io::stdout().is_terminal()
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

fn emit(mut stream: impl Write, s: &str) {
    if let Err(e) = writeln!(stream, "{s}")
        && e.kind() == ErrorKind::BrokenPipe
    {
        std::process::exit(0);
    }
}

/// Raw text to stdout, no newline added — for `--json` and `info`.
pub fn print(s: &str) {
    let mut out = std::io::stdout().lock();
    if let Err(e) = out.write_all(s.as_bytes()).and_then(|()| out.flush())
        && e.kind() == ErrorKind::BrokenPipe
    {
        std::process::exit(0);
    }
}

pub fn log(s: &str) {
    emit(std::io::stdout().lock(), s);
}
pub fn info(s: &str) {
    emit(std::io::stdout().lock(), &format!("{} {s}", cyan("ℹ")));
}
pub fn success(s: &str) {
    emit(std::io::stdout().lock(), &format!("{} {s}", green("✔")));
}
pub fn warn(s: &str) {
    emit(std::io::stderr().lock(), &format!("{} {s}", yellow("⚠")));
}
pub fn error(s: &str) {
    emit(std::io::stderr().lock(), &format!("{} {s}", red("✖")));
}

/// An indented follow-up line under a warning or an error, on stderr with it.
pub fn detail(s: &str) {
    emit(std::io::stderr().lock(), &format!("  {s}"));
}

pub fn join_with<S: AsRef<str>>(items: &[S], paint: fn(&str) -> String, sep: &str) -> String {
    items
        .iter()
        .map(|s| paint(s.as_ref()))
        .collect::<Vec<_>>()
        .join(sep)
}
