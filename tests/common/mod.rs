#![allow(dead_code)]

use std::path::{Path, PathBuf};

use gitignore_sync::gitignore::{Document, parse, reconcile, render};

/// The fixtures and the template lock, shared with the TypeScript suite.
pub fn shared(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(rel)
}

pub fn doc(text: &str) -> Document {
    parse(text).expect("parses")
}

/// The whole hard part sits behind a string-in/string-out seam.
pub fn run(text: &str) -> String {
    render(&reconcile(&doc(text)).document)
}

pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}
