use std::collections::HashSet;

use super::prompt::{StackPrompt, can_prompt, prompt_stacks};
use super::report::report;
use super::sync::write_or_print;
use super::{Outcome, no_region, refuse_newer};
use crate::detect::detect;
use crate::gitignore::markers::stacks_line;
use crate::gitignore::{parse, read_stacks, reconcile, render, with_stacks};
use crate::io::{gitignore_path, read_gitignore};
use crate::ui::{self, cyan, dim};

/// Tick stacks on and off in a prompt, then re-render.
pub fn run(dir: &str, dry_run: bool) -> Outcome {
    let file = gitignore_path(dir)?;
    let text = read_gitignore(dir)?;
    let doc = parse(&text)?;

    // The state of the file first, the state of the terminal second: without
    // a region there is nothing to edit however you invoked this.
    if !doc.has_region {
        return Ok(no_region(&file));
    }
    if let Some(code) = refuse_newer(&file, &text) {
        return Ok(code);
    }
    if !can_prompt() {
        ui::error(&format!(
            "{} needs an interactive terminal. Use {} / {} in a script or CI.",
            cyan("edit"),
            cyan("add"),
            cyan("remove")
        ));
        return Ok(1);
    }

    let declared = read_stacks(&doc);
    let initial: HashSet<String> = declared.iter().cloned().collect();
    let found = detect(dir);
    let Some(next) = prompt_stacks(StackPrompt {
        message: "Which stacks does this repo want?",
        initial: &initial,
        found: &found,
        declared: &declared,
        choices: None,
    })?
    else {
        ui::info("Cancelled — nothing written.");
        return Ok(0);
    };

    let result = reconcile(&with_stacks(&doc, &next));
    let output = render(&result.document);
    ui::log(&format!("  {}", dim(&stacks_line(&next))));
    report(&result);
    write_or_print(dir, &file, &text, &output, dry_run)
}
