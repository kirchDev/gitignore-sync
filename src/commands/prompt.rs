use std::collections::HashSet;
use std::io::{ErrorKind, IsTerminal};
use std::sync::Once;

use dialoguer::console::Term;
use dialoguer::{Confirm, MultiSelect, Select};

use super::Failure;
use crate::detect::Detected;
use crate::templates::{current_template, stack_order};

/// A prompt with no terminal to read from would hang or take its defaults,
/// and one with no terminal to draw on could not be seen.
pub fn can_prompt() -> bool {
    std::io::stdin().is_terminal()
        && (std::io::stderr().is_terminal() || std::io::stdout().is_terminal())
}

/// Where the prompt draws: stderr, as dialoguer does, unless it is redirected
/// (`init 2>log`) — then stdout, which is still the terminal.
fn term() -> Term {
    if std::io::stderr().is_terminal() {
        Term::stderr()
    } else {
        Term::stdout()
    }
}

/// Ctrl+C makes the terminal library raise SIGINT (or the terminal sends it),
/// which would kill the process with the cursor still hidden. From the first
/// prompt on, the signal is absorbed: the prompt's read ends as an interrupt,
/// which [`answer`] turns into a cancel. What runs after a prompt is one
/// file write, and the handler's thread may see the signal only after the
/// prompt returned — so it does not try to tell the two apart.
fn absorb_interrupts() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let _ = ctrlc::set_handler(|| {});
    });
}

/// Run one prompt. `Ok(None)` is a cancel — Esc, `q` or Ctrl+C — and the
/// caller writes nothing. A terminal that fails is an error, never a cancel.
fn answer<T>(
    term: &Term,
    run: impl FnOnce(&Term) -> dialoguer::Result<Option<T>>,
) -> Result<Option<T>, Failure> {
    absorb_interrupts();
    match run(term) {
        Ok(value) => Ok(value),
        Err(dialoguer::Error::IO(e)) if e.kind() == ErrorKind::Interrupted => {
            let _ = term.show_cursor();
            let _ = term.write_line("");
            Ok(None)
        }
        Err(e) => {
            let _ = term.show_cursor();
            Err(Failure(format!("the prompt failed: {e}")))
        }
    }
}

/// `Ok(None)` when the prompt was cancelled.
pub fn confirm(message: &str) -> Result<Option<bool>, Failure> {
    answer(&term(), |t| {
        Confirm::new()
            .with_prompt(message)
            .default(true)
            .interact_on_opt(t)
    })
}

/// dialoguer 0.12 panics drawing a list on a terminal under three rows.
const MIN_ROWS: u16 = 3;

/// One choice from `items`, `default` highlighted. `Ok(None)` when cancelled.
pub fn select(message: &str, items: &[String], default: usize) -> Result<Option<usize>, Failure> {
    let term = term();
    let (rows, _) = term.size();
    if rows < MIN_ROWS {
        return Err(Failure(format!(
            "the terminal is {rows} row(s) high; the list needs at least {MIN_ROWS}. Enlarge it, or use --yes."
        )));
    }
    answer(&term, |t| {
        Select::new()
            .with_prompt(message)
            .items(items)
            .default(default)
            .interact_on_opt(t)
    })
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
/// however you got there. `Ok(None)` when cancelled — the caller writes
/// nothing.
pub fn prompt_stacks(options: StackPrompt<'_>) -> Result<Option<Vec<String>>, Failure> {
    let term = term();
    let (rows, _) = term.size();
    if rows < MIN_ROWS {
        return Err(Failure(format!(
            "the terminal is {rows} row(s) high; the stack list needs at least {MIN_ROWS}. Enlarge it, or use add / remove or --stacks."
        )));
    }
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
    let Some(chosen) = answer(&term, |t| {
        MultiSelect::new()
            .with_prompt(options.message)
            .items(&labels)
            .defaults(&defaults)
            .interact_on_opt(t)
    })?
    else {
        return Ok(None);
    };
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
    Ok(Some(picked))
}
