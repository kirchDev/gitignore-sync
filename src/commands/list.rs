use super::Outcome;
use crate::gitignore::{parse, read_stacks};
use crate::io::read_gitignore;
use crate::templates::{current_template, known_stacks};
use crate::ui::{self, cyan, dim, green, yellow};

/// List the stacks this binary ships and which the repo declares.
pub fn run(dir: &str) -> Outcome {
    let declared = read_stacks(&parse(&read_gitignore(dir)?)?);
    for stack in known_stacks() {
        let template = current_template(stack);
        let mark = if declared.iter().any(|d| d == stack) {
            green("●")
        } else {
            dim("○")
        };
        let lines = template.map_or(0, |t| t.lines.len());
        ui::log(&format!(
            "  {mark} {}@v{}  {}",
            cyan(stack),
            template.map_or("?".to_owned(), |t| t.version.to_string()),
            dim(&format!(
                "{lines} {}",
                if lines == 1 { "line" } else { "lines" }
            ))
        ));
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
