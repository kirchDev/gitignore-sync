use std::collections::HashSet;
use std::io::{ErrorKind, IsTerminal};

use dialoguer::console::Term;
use dialoguer::{Confirm, MultiSelect, Select};

use super::Failure;
use crate::detect::{Detected, Source};
use crate::templates::{FAMILIES, current_template, family, stack_order};

static DISABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn disable() {
    DISABLED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// A prompt with no terminal to read from would hang or take its defaults,
/// and one with no terminal to draw on could not be seen.
pub fn can_prompt() -> bool {
    !DISABLED.load(std::sync::atomic::Ordering::Relaxed)
        && std::io::stdin().is_terminal()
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
/// prompt on, the signal is absorbed ([`crate::interrupt`]): the prompt's
/// read ends as an interrupt, which [`answer`] turns into a cancel. What runs
/// after a prompt is one file write, and the handler's thread may see the
/// signal only after the prompt returned — so it does not try to tell the
/// two apart.
fn absorb_interrupts() {
    crate::interrupt::install();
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

fn stack_label(stack: &str, options: &StackPrompt<'_>) -> String {
    let lines = current_template(stack).map_or(0, |t| t.lines.len());
    let mut marks = Vec::new();
    if let Some(found) = options.found.iter().find(|d| d.stack == stack) {
        marks.push(match found.source {
            Source::Hint => "possible",
            Source::Repo | Source::Machine => "detected",
        });
    }
    if options.declared.iter().any(|d| d == stack) {
        marks.push("declared");
    }
    let marks = if marks.is_empty() {
        String::new()
    } else {
        format!(" · {}", marks.join(", "))
    };
    format!("{stack}  ({lines} lines{marks})")
}

/// One multiselect over `stacks`, `picked` pre-ticked. Returns the ticked
/// ones; `Ok(None)` when cancelled.
fn tick(
    term: &Term,
    message: &str,
    stacks: &[&String],
    picked: &HashSet<String>,
    options: &StackPrompt<'_>,
) -> Result<Option<Vec<String>>, Failure> {
    let labels: Vec<String> = stacks.iter().map(|s| stack_label(s, options)).collect();
    let defaults: Vec<bool> = stacks.iter().map(|s| picked.contains(*s)).collect();
    let chosen = answer(term, |t| {
        MultiSelect::new()
            .with_prompt(message)
            .items(&labels)
            .defaults(&defaults)
            .interact_on_opt(t)
    })?;
    Ok(chosen.map(|c| c.into_iter().map(|i| stacks[i].clone()).collect()))
}

/// The one picker both `init` and `edit` show, so the two read the same
/// however you got there: the picked stacks and the families first, then one
/// family's multiselect at a time — several hundred stacks do not fit one
/// list. `Ok(None)` when cancelled — the caller writes nothing.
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
        .clone()
        .unwrap_or_else(|| stack_order().into_iter().map(str::to_owned).collect());
    let groups: Vec<(&str, Vec<&String>)> = FAMILIES
        .iter()
        .map(|f| {
            let members: Vec<&String> = offered.iter().filter(|s| family(s) == Some(*f)).collect();
            (*f, members)
        })
        .filter(|(_, members)| !members.is_empty())
        .collect();
    let mut picked: HashSet<String> = options
        .initial
        .iter()
        .filter(|s| offered.contains(s))
        .cloned()
        .collect();

    // "None of these" is a real answer — most repos want no extra stack.
    let mut cursor = 0;
    loop {
        let in_order: Vec<&String> = offered.iter().filter(|s| picked.contains(*s)).collect();
        let mut items = vec![if in_order.is_empty() {
            "Done — no stack picked".to_owned()
        } else {
            format!(
                "Done — {}",
                in_order
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }];
        if !in_order.is_empty() {
            items.push(format!("Picked ({})", in_order.len()));
        }
        let first_group = items.len();
        for (name, members) in &groups {
            let ticked = members.iter().filter(|s| picked.contains(**s)).count();
            items.push(if ticked == 0 {
                format!("{name} ({})", members.len())
            } else {
                format!("{name} ({}, {ticked} picked)", members.len())
            });
        }
        let Some(choice) = answer(&term, |t| {
            Select::new()
                .with_prompt(options.message)
                .items(&items)
                .default(cursor.min(items.len() - 1))
                .interact_on_opt(t)
        })?
        else {
            return Ok(None);
        };
        cursor = choice;
        if choice == 0 {
            break;
        }
        let (message, stacks) = if choice < first_group {
            ("Keep which stacks?".to_owned(), in_order)
        } else {
            let (name, members) = &groups[choice - first_group];
            (format!("Which {name} stacks?"), members.clone())
        };
        // Esc inside a family goes back to the list, changing nothing.
        if let Some(ticked) = tick(&term, &message, &stacks, &picked, &options)? {
            for stack in &stacks {
                picked.remove(*stack);
            }
            picked.extend(ticked);
        }
    }

    let mut result: Vec<String> = offered.into_iter().filter(|s| picked.contains(s)).collect();
    // A declared stack this binary ships no template for is kept: neither verb
    // may quietly drop something it simply cannot render.
    let order = stack_order();
    for stack in options.declared {
        if !result.contains(stack) && !order.contains(&stack.as_str()) {
            result.push(stack.clone());
        }
    }
    Ok(Some(result))
}
