//! Writes `tests/templates.lock.json`: every stack version this binary
//! defines, with its lines. Run it as `pnpm templates:lock`, which formats
//! the file with oxfmt afterwards.
//!
//! The lock is what makes "a template version is immutable" a check rather
//! than a promise. `tests/templates.rs` fails when a version already in the
//! lock has changed, so editing `node@v1` in place cannot pass CI unless
//! someone also re-runs this — and that shows up as a diff on the lock,
//! which is exactly the thing a reviewer should be asked about. It also
//! fails for a version the lock does not know yet: run this when you add
//! one.

use gitignore_sync::templates::{current_template, stack_order, template_at};

fn main() {
    // Every version, not only the current one: a stack's older versions stay
    // in the registry so `reconcile` can read what a section put there
    // itself, and a version that is still read must stay guarded after its
    // successor ships. In registry order, as the file has always been.
    let mut entries = Vec::new();
    for stack in stack_order() {
        let current = current_template(stack).map_or(0, |t| t.version);
        for version in 1..=current {
            if let Some(template) = template_at(stack, version) {
                let key = format!("{stack}@v{}", template.version);
                let lines = serde_json::to_string(&template.lines).expect("lines are strings");
                entries.push(format!("  {}: {lines}", serde_json::Value::from(key)));
            }
        }
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/templates.lock.json");
    let text = format!("{{\n{}\n}}\n", entries.join(",\n"));
    std::fs::write(&path, text).expect("writes the lock");
    println!("Wrote {} versions to {}", entries.len(), path.display());
}
