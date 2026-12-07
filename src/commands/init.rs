use std::collections::HashSet;

use super::prompt::{StackPrompt, can_prompt, confirm, prompt_stacks};
use super::report::report;
use super::{Outcome, add_with, refuse_newer, write_checked};
use crate::detect::{committed_only, detect, hints, proposed, stacks_of};
use crate::gitignore::markers::{DIVIDER, stacks_line};
use crate::gitignore::{Document, parse, reconcile, render};
use crate::io::{gitignore_path, read_gitignore};
use crate::templates::stack_order;
use crate::ui::{self, cyan, dim, join_with};

pub struct Args<'a> {
    pub dir: &'a str,
    pub stacks: Option<&'a str>,
    pub yes: bool,
    pub dry_run: bool,
    pub force: bool,
}

fn cancelled() -> Outcome {
    ui::info("Cancelled — nothing written.");
    Ok(0)
}

/// Name what a file points at without settling it. Never part of what is
/// written unless someone picks it.
pub(crate) fn name_hints(hinted: &[String], next: &str) {
    if !hinted.is_empty() {
        ui::log(&format!(
            "  {}",
            dim(&format!(
                "Possible: {} — the evidence is ambiguous, or the template ignores files projects commit. {next}",
                hinted.join(", ")
            ))
        ));
    }
}

/// Fingerprint the repo, confirm the stacks in a prompt and write the region.
pub fn run(args: Args<'_>) -> Outcome {
    let dir = args.dir;
    let file = gitignore_path(dir)?;
    let text = read_gitignore(dir)?;
    let existing = parse(&text)?;

    // Before the region conflict: its advice (edit, sync, --force) would all
    // end in this same refusal.
    if let Some(code) = refuse_newer(&file, &text) {
        return Ok(code);
    }
    if existing.has_region && !args.force {
        ui::error(&format!(
            "{file} already carries a managed region. Use {} to change it, {} to re-render, or pass --force to start over.",
            cyan("gitignore-sync edit"),
            cyan("sync")
        ));
        return Ok(1);
    }

    let found = detect(dir);
    let detected = proposed(&found);
    let hinted = hints(&found);
    let stacks: Vec<String> = if let Some(list) = args.stacks.filter(|s| !s.is_empty()) {
        list.split(',')
            .map(crate::js::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    } else if args.yes || !can_prompt() {
        // No terminal, or told not to ask: only committed evidence writes.
        // This is the path CI takes, so it must never wait for input — and a
        // runner's platform must not claim something for the whole team.
        let stacks = stacks_of(&committed_only(&found));
        ui::info(&format!("Detected {}", join_with(&stacks, cyan, ", ")));
        let skipped: Vec<String> = detected
            .iter()
            .filter(|s| !stacks.contains(s))
            .cloned()
            .collect();
        if !skipped.is_empty() {
            ui::log(&format!(
                "  {}",
                dim(&format!(
                    "Skipped {} — the platform and the programs someone works with need a human to confirm them. {}",
                    skipped.join(", "),
                    add_with(dir, &skipped)
                ))
            ));
        }
        name_hints(&hinted, &add_with(dir, &hinted));
        stacks
    } else {
        // Two steps rather than one long multiselect: confirm what was found,
        // then offer the rest.
        ui::info(&format!(
            "Found {} stack{}: {}",
            detected.len(),
            if detected.len() == 1 { "" } else { "s" },
            join_with(&detected, cyan, ", ")
        ));
        name_hints(&hinted, "Not included; pick them in the next step.");
        let Some(take) = confirm("Use them?")? else {
            return cancelled();
        };
        let none = HashSet::new();
        if take {
            let rest: Vec<String> = stack_order()
                .into_iter()
                .filter(|s| !detected.iter().any(|d| d == s))
                .map(str::to_owned)
                .collect();
            let Some(extra) = prompt_stacks(StackPrompt {
                message: "Anything else?",
                initial: &none,
                found: &found,
                declared: &[],
                choices: Some(rest),
            })?
            else {
                return cancelled();
            };
            stack_order()
                .into_iter()
                .filter(|s| detected.iter().any(|d| d == s) || extra.iter().any(|e| e == s))
                .map(str::to_owned)
                .collect()
        } else {
            // Nothing pre-ticked: "no" rejected the proposal, so re-offering
            // it as the default would just be something to un-tick.
            let Some(picked) = prompt_stacks(StackPrompt {
                message: "Pick the stacks yourself:",
                initial: &none,
                found: &found,
                declared: &[],
                choices: None,
            })?
            else {
                return cancelled();
            };
            picked
        }
    };

    // The header is input, the sections are output: init only ever writes
    // the declaration, and reconcile renders the blocks from it.
    let seeded = Document {
        header: vec![stacks_line(&stacks), DIVIDER.to_owned()],
        has_region: true,
        ..existing
    };
    let result = reconcile(&seeded);
    let output = render(&result.document);

    ui::log(&format!("  {}", dim(&stacks_line(&stacks))));
    report(&result);

    if args.dry_run {
        ui::log(&output);
        return Ok(0);
    }
    write_checked(dir, &file, &text, &output)
}
