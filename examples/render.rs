//! Parity harness: for every path on stdin, print the reconciled render (or
//! the parse error) as one JSON object, so it can be diffed against the
//! TypeScript implementation's output for the same files.
//!
//! A path that cannot be read, or a line of stdin that is not UTF-8, is
//! reported on stderr and fails the run: a comparison that silently skipped
//! files would look like agreement.

use std::io::BufRead;
use std::process::ExitCode;

use gitignore_sync::gitignore::{parse, reconcile, render};

fn main() -> ExitCode {
    let mut out = serde_json::Map::new();
    let mut failed = false;
    for (index, line) in std::io::stdin().lock().lines().enumerate() {
        let path = match line {
            Ok(path) => path,
            Err(e) => {
                eprintln!("stdin line {}: {e}", index + 1);
                failed = true;
                continue;
            }
        };
        let text = match gitignore_sync::io::read_text(&path) {
            Ok(text) => text,
            Err(e) => {
                eprintln!("{e}");
                failed = true;
                continue;
            }
        };
        let value = match parse(&text) {
            Ok(doc) => render(&reconcile(&doc).document),
            Err(e) => format!("ERROR {e}"),
        };
        out.insert(path, value.into());
    }
    match serde_json::to_string_pretty(&out) {
        Ok(json) => println!("{json}"),
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
