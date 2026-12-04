use crate::gitignore::Reconciliation;
use crate::ui::{self, cyan, dim, green, join_with, yellow};

/// Everything a run wants to say about a reconciliation, in one place.
pub fn report(result: &Reconciliation) {
    for stack in &result.unknown_stacks {
        ui::warn(&format!(
            "Header declares unknown stack {} — no template ships for it, its block is left untouched.",
            cyan(stack)
        ));
    }
    for stale in &result.stale_sections {
        ui::info(&format!(
            "{} block is at v{}, this binary ships v{}.",
            cyan(&stale.stack),
            stale.from,
            stale.to
        ));
    }
    if !result.rescued.is_empty() {
        ui::info(&format!(
            "Rescued {} hand-written line(s) from managed blocks into the free zone:",
            result.rescued.len()
        ));
        for line in &result.rescued {
            ui::log(&format!("    {}", green(line)));
        }
    }
    let lists: [(&Vec<String>, &str); 3] = [
        (
            &result.covered,
            "free-zone line(s) a managed block already covers:",
        ),
        (
            &result.orphaned_comments,
            "heading(s) left pointing at nothing:",
        ),
        (&result.duplicates, "exact duplicate(s):"),
    ];
    for (lines, what) in lists {
        if !lines.is_empty() {
            ui::info(&format!("Removed {} {what}", lines.len()));
            for line in lines {
                ui::log(&format!("    {}", dim(line)));
            }
        }
    }
    for s in &result.smothered {
        // Not a style note: git never descends into an ignored directory.
        ui::warn(&format!(
            "{} ignores the whole directory, which disables {}. Remove it — the managed block already covers it.",
            yellow(&s.line),
            join_with(&s.exceptions, cyan, ", ")
        ));
    }
    for eq in &result.equivalences {
        // Reported, never merged: these are different patterns to git.
        ui::warn(&format!(
            "{} mean different things to git — reported, not merged.",
            join_with(&eq.spellings, yellow, " / ")
        ));
    }
}
