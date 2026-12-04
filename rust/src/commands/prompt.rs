use std::collections::HashSet;
use std::io::IsTerminal;

use dialoguer::{Confirm, MultiSelect};

use crate::detect::Detected;
use crate::templates::{current_template, stack_order};

/// A prompt with no terminal to read from would hang or take its defaults.
pub fn can_prompt() -> bool {
    std::io::stdin().is_terminal()
}

/// `None` when the prompt was cancelled.
pub fn confirm(message: &str) -> Option<bool> {
    Confirm::new()
        .with_prompt(message)
        .default(true)
        .interact_opt()
        .ok()
        .flatten()
}

pub struct StackPrompt<'a> {
    pub message: &'a str,
    /// Pre-ticked. `init` seeds this from detection, `edit` from the header.
    pub initial: &'a HashSet<String>,
    /// What detection found.
    pub found: &'a [Detected],
    pub declared: &'a [String],
    /// Restrict the list — `init` uses it to offer only what it did not find.
    pub choices: Option<Vec<String>>,
}

/// The one multiselect both `init` and `edit` show, so the two read the same
/// however you got there. `None` when cancelled — the caller writes nothing.
pub fn prompt_stacks(options: StackPrompt<'_>) -> Option<Vec<String>> {
    let offered: Vec<String> = options
        .choices
        .unwrap_or_else(|| stack_order().into_iter().map(str::to_owned).collect());
    let labels: Vec<String> = offered
        .iter()
        .map(|stack| {
            let lines = current_template(stack).map_or(0, |t| t.lines.len());
            let mut marks = Vec::new();
            if options.found.iter().any(|d| d.stack == stack) {
                marks.push("detected");
            }
            if options.declared.contains(stack) {
                marks.push("declared");
            }
            let marks = if marks.is_empty() {
                String::new()
            } else {
                format!(" · {}", marks.join(", "))
            };
            format!("{stack}  ({lines} lines{marks})")
        })
        .collect();
    let defaults: Vec<bool> = offered
        .iter()
        .map(|s| options.initial.contains(s))
        .collect();

    // "None of these" is a real answer — most repos want no extra stack.
    let chosen = MultiSelect::new()
        .with_prompt(options.message)
        .items(&labels)
        .defaults(&defaults)
        .interact_opt()
        .ok()
        .flatten()?;
    let mut picked: Vec<String> = chosen.into_iter().map(|i| offered[i].clone()).collect();
    picked.sort_by_key(|s| offered.iter().position(|o| o == s));

    // A declared stack this binary ships no template for is kept: neither verb
    // may quietly drop something it simply cannot render.
    let order = stack_order();
    for stack in options.declared {
        if !picked.contains(stack) && !order.contains(&stack.as_str()) {
            picked.push(stack.clone());
        }
    }
    Some(picked)
}
