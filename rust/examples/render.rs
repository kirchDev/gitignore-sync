//! Parity harness: for every path on stdin, print the reconciled render (or
//! the parse error) as one JSON object, so it can be diffed against the
//! TypeScript implementation's output for the same files.

use std::io::BufRead;

use gitignore_sync::gitignore::{parse, reconcile, render};

fn main() {
    let mut out = serde_json::Map::new();
    for path in std::io::stdin().lock().lines().map_while(Result::ok) {
        let text = gitignore_sync::io::read_text(&path).unwrap_or_default();
        let value = match parse(&text) {
            Ok(doc) => render(&reconcile(&doc).document),
            Err(e) => format!("ERROR {e}"),
        };
        out.insert(path, value.into());
    }
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
