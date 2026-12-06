//! `add` and `remove` edit one line: the `# stacks:` declaration. Everything
//! below it is re-rendered from that line, so the two verbs stay a
//! convenience over an edit you could also make by hand.

use super::report::report;
use super::{Outcome, no_region, refuse_newer, write_checked};
use crate::gitignore::markers::dedup;
use crate::gitignore::{parse, read_stacks, reconcile, render, with_stacks};
use crate::io::{gitignore_path, read_gitignore};
use crate::js::locale_compare;
use crate::templates::{is_known_stack, known_stacks, stack_order};
use crate::ui::{self, cyan, dim, join_with, yellow};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Add,
    Remove,
}

pub fn run(mode: Mode, names: &[String], dir: &str, dry_run: bool) -> Outcome {
    let names: Vec<String> = dedup(names).into_iter().filter(|n| !n.is_empty()).collect();
    if names.is_empty() {
        ui::error("Name at least one stack.");
        ui::info(&format!(
            "{} stacks ship — {} lists them by family.",
            known_stacks().len(),
            cyan("gitignore-sync list")
        ));
        return Ok(1);
    }

    let file = gitignore_path(dir)?;
    let text = read_gitignore(dir)?;
    let doc = parse(&text)?;
    if !doc.has_region {
        return Ok(no_region(&file));
    }
    if let Some(code) = refuse_newer(&file, &text) {
        return Ok(code);
    }

    if mode == Mode::Add {
        let unknown: Vec<&String> = names.iter().filter(|n| !is_known_stack(n)).collect();
        if !unknown.is_empty() {
            ui::error(&format!(
                "Unknown stack: {}",
                join_with(&unknown, yellow, ", ")
            ));
            ui::info(&format!(
                "{} stacks ship — {} lists them by family.",
                known_stacks().len(),
                cyan("gitignore-sync list")
            ));
            return Ok(1);
        }
    }

    let mut set = read_stacks(&doc);
    let mut changed: Vec<String> = Vec::new();
    for name in names {
        let present = set.contains(&name);
        match mode {
            Mode::Add if !present => set.push(name.clone()),
            Mode::Remove if present => set.retain(|s| *s != name),
            _ => continue,
        }
        changed.push(name);
    }

    if changed.is_empty() {
        ui::info(match mode {
            Mode::Add => "Already declared — nothing to add.",
            Mode::Remove => "Not declared — nothing to remove.",
        });
        return Ok(0);
    }

    // Registry order, so the header reads the same however the stacks arrived.
    let order = stack_order();
    let position = |s: &str| order.iter().position(|o| *o == s);
    let mut next = set;
    next.sort_by(|x, y| match (position(x), position(y)) {
        (None, None) => locale_compare(x, y),
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (Some(_), None) => std::cmp::Ordering::Less,
        (Some(ix), Some(iy)) => ix.cmp(&iy),
    });

    let result = reconcile(&with_stacks(&doc, &next));
    let output = render(&result.document);

    ui::info(&format!(
        "{} {}",
        if mode == Mode::Add {
            "Added"
        } else {
            "Removed"
        },
        join_with(&changed, cyan, ", ")
    ));
    ui::log(&format!(
        "  {}",
        dim(&format!("# stacks: {}", next.join(", ")))
    ));
    report(&result);

    if dry_run {
        ui::log(&output);
        return Ok(0);
    }
    write_checked(dir, &file, &text, &output)
}
