use super::Outcome;
use crate::gitignore::{parse, read_stacks};
use crate::io::read_gitignore;
use crate::templates::{FAMILIES, Template, current_template, family, known_stacks, resolve};
use crate::ui::{self, bold, cyan, dim, green, yellow};

fn count(n: usize) -> String {
    format!("{n} {}", if n == 1 { "line" } else { "lines" })
}

/// `C++.gitignore@34e7fdd` for an imported template, nothing for ours.
fn source(template: &Template) -> String {
    template.source.map_or_else(String::new, |s| {
        let commit = s.commit.get(..7).unwrap_or(s.commit);
        format!(
            "  {}",
            dim(&format!("github/gitignore {}@{commit}", s.path))
        )
    })
}

/// List the stacks this binary ships, grouped by family, and which the repo
/// declares — with the lines an earlier declared block already renders.
pub fn run(dir: &str) -> Outcome {
    let declared = read_stacks(&parse(&read_gitignore(dir)?)?);
    let resolved = resolve(&declared);
    let stacks = known_stacks();
    for group in FAMILIES {
        let members: Vec<&str> = stacks
            .iter()
            .copied()
            .filter(|s| family(s) == Some(group))
            .collect();
        if members.is_empty() {
            continue;
        }
        ui::log(&format!(
            "{}  {}",
            bold(group),
            dim(&members.len().to_string())
        ));
        for stack in members {
            let Some(template) = current_template(stack) else {
                continue;
            };
            let mark = if declared.iter().any(|d| d == stack) {
                green("●")
            } else {
                dim("○")
            };
            ui::log(&format!(
                "  {mark} {}@v{}  {}{}",
                cyan(stack),
                template.version,
                dim(&count(template.lines.len())),
                source(template)
            ));
            let Some(block) = resolved.iter().find(|r| r.template.stack == stack) else {
                continue;
            };
            // Grouped by the stack that renders them, in the order they come.
            let mut by: Vec<(&str, Vec<&str>)> = Vec::new();
            for covered in &block.covered {
                match by.iter_mut().find(|(s, _)| *s == covered.by) {
                    Some((_, lines)) => lines.push(covered.line),
                    None => by.push((covered.by, vec![covered.line])),
                }
            }
            for (owner, lines) in by {
                ui::log(&format!(
                    "      {} {}",
                    dim(&format!("{} covered by {owner}:", count(lines.len()))),
                    lines.join(", ")
                ));
            }
        }
    }
    for stack in &declared {
        if current_template(stack).is_none() {
            ui::log(&format!(
                "  {} {}  {}",
                yellow("?"),
                cyan(stack),
                dim("declared, no template")
            ));
        }
    }
    Ok(0)
}

pub fn machine(dir: &str) -> Outcome {
    let declared = read_stacks(&parse(&read_gitignore(dir)?)?);
    super::emit(
        &serde_json::json!({"declared":declared,"available":known_stacks()}),
        super::Format::V1("list"),
    )?;
    Ok(0)
}
