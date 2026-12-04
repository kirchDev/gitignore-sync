use super::markers::{end_line, outer_start_line, section_start_line};
use super::types::Document;

/// Document back to text. The managed region comes first, the free zone below
/// it, exactly one blank line between every block — so a second render of a
/// rendered document is a no-op, which is what makes `check` a usable CI gate.
pub fn render(doc: &Document) -> String {
    let mut out: Vec<String> = Vec::new();

    if doc.has_region || !doc.header.is_empty() || !doc.sections.is_empty() {
        out.push(outer_start_line());
        out.extend(doc.header.iter().cloned());
        for section in &doc.sections {
            out.push(String::new());
            out.push(section_start_line(&section.stack, section.version));
            out.extend(section.lines.iter().cloned());
            out.push(end_line().to_owned());
        }
        out.push(String::new());
        out.push(end_line().to_owned());
    }

    if !doc.free_zone.is_empty() {
        if !out.is_empty() {
            out.push(String::new());
        }
        out.extend(doc.free_zone.iter().cloned());
    }

    if out.is_empty() {
        String::new()
    } else {
        out.join("\n") + "\n"
    }
}
