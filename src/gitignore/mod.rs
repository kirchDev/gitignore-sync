//! The pure core: string in, Document out, and back. No filesystem.

pub mod markers;
pub mod parse;
pub mod reconcile;
pub mod render;
pub mod types;

pub use parse::{parse, read_stacks, with_stacks};
pub use reconcile::{
    NewerSection, Reconciliation, newer_markers, newer_sections, reconcile, reconcile_text,
};
pub use render::render;
pub use types::{Document, ParseError, Section};
