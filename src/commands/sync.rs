use std::collections::HashSet;

use super::init::name_hints;
use super::report::report;
use super::{Outcome, add_with, name_handed_over, no_region, refuse_newer, write_checked};
use crate::detect::{detect, hints, proposed};
use crate::gitignore::{parse, read_stacks, reconcile, render};
use crate::io::{gitignore_path, read_gitignore};
use crate::ui::{self, cyan, join_with};

/// Read the header, re-render the managed blocks from it. Detects nothing.
pub fn run(dir: &str, propose: bool, dry_run: bool) -> Outcome {
    let file = gitignore_path(dir)?;
    let text = read_gitignore(dir)?;
    let doc = parse(&text)?;
    if !doc.has_region {
        return Ok(no_region(&file));
    }
    if let Some(code) = refuse_newer(&file, &text) {
        return Ok(code);
    }

    let result = reconcile(&doc);
    let output = render(&result.document);
    report(&result);
    name_handed_over(dir, &doc);

    // Detection changes its moment, it does not disappear: adding a
    // package.json must not quietly rewrite someone's .gitignore, so this
    // only ever prints a suggestion.
    if propose {
        let declared: HashSet<String> = read_stacks(&doc).into_iter().collect();
        let found = detect(dir);
        let undeclared = |stacks: Vec<String>| -> Vec<String> {
            stacks
                .into_iter()
                .filter(|s| !declared.contains(s))
                .collect()
        };
        let missing = undeclared(proposed(&found));
        if missing.is_empty() {
            ui::info("Detection proposes no header change.");
        } else {
            ui::info(&format!(
                "Detection suggests adding {} to the {} line. Not applied.",
                join_with(&missing, cyan, ", "),
                cyan("# stacks:")
            ));
        }
        let hinted = undeclared(hints(&found));
        name_hints(&hinted, &add_with(dir, &hinted));
    }

    write_or_print(dir, &file, &text, &output, dry_run)
}

/// The tail every rewriting command shares.
pub(crate) fn write_or_print(
    dir: &str,
    file: &str,
    before: &str,
    output: &str,
    dry_run: bool,
) -> Outcome {
    if dry_run {
        ui::log(output);
        return Ok(0);
    }
    if output == before {
        ui::success(&format!("{file} is already in sync."));
        return Ok(0);
    }
    write_checked(dir, file, before, output)
}
