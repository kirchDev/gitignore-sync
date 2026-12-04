use super::markers::{
    REGION_NAME, dedup, is_any_start, is_end, is_outer_start, match_section_start, match_stacks,
    stacks_line,
};
use super::types::{Document, ParseError, Section};
use crate::js::is_blank;

/// Split text into lines, dropping the single trailing empty string a
/// newline-terminated file produces, and a `\r` before each `\n`.
fn to_lines(text: &str) -> Vec<String> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
        .into_iter()
        .map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned())
        .collect()
}

fn trim_blank_edges(lines: &[String]) -> Vec<String> {
    let start = lines
        .iter()
        .position(|l| !is_blank(l))
        .unwrap_or(lines.len());
    let end = lines
        .iter()
        .rposition(|l| !is_blank(l))
        .map_or(start, |i| i + 1);
    lines[start..end.max(start)].to_vec()
}

#[derive(Default)]
struct Region {
    header: Vec<String>,
    sections: Vec<Section>,
    /// Non-marker lines found at region level after the first section: strays.
    strays: Vec<String>,
    open: Option<Section>,
}

impl Region {
    /// A line the region holds but no marker of ours claims.
    fn keep(&mut self, line: &str) {
        if let Some(section) = &mut self.open {
            section.lines.push(line.to_owned());
        } else if self.sections.is_empty() {
            self.header.push(line.to_owned());
        } else if !is_blank(line) {
            self.strays.push(line.to_owned());
        }
    }
}

/// Recognise the header, the sections and the free zone.
///
/// A file with no managed region parses as pure free zone — that is what
/// `init` sees on its first run.
pub fn parse(text: &str) -> Result<Document, ParseError> {
    let lines = to_lines(text);
    let Some(outer_start) = lines.iter().position(|l| is_outer_start(l)) else {
        return Ok(Document {
            free_zone: trim_blank_edges(&lines),
            ..Document::default()
        });
    };

    let mut region = Region::default();
    let mut depth = 1usize;
    let mut outer_end = None;

    for (index, line) in lines.iter().enumerate().skip(outer_start + 1) {
        if is_end(line) {
            depth -= 1;
            if depth == 0 {
                outer_end = Some(index);
                break;
            }
            if depth == 1
                && let Some(section) = region.open.take()
            {
                region.sections.push(section);
                continue;
            }
            // Closes a region we do not own, so it is content, not a marker.
            region.keep(line);
            continue;
        }

        if is_any_start(line) {
            depth += 1;
            if depth == 2
                && region.open.is_none()
                && let Some((stack, version, digits)) = match_section_start(line)
            {
                region.open = Some(Section {
                    stack,
                    version,
                    digits,
                    lines: Vec::new(),
                });
                continue;
            }
            // A foreign opener still nests, so its `# endregion` cannot be
            // mistaken for one of ours.
            region.keep(line);
            continue;
        }

        region.keep(line);
    }

    let Some(outer_end) = outer_end else {
        return Err(ParseError {
            message: format!("unterminated '# region {REGION_NAME}' — no matching '# endregion'"),
            line: outer_start + 1,
        });
    };

    let Region {
        header,
        mut sections,
        strays,
        ..
    } = region;
    for section in &mut sections {
        section.lines = trim_blank_edges(&section.lines);
    }

    let mut free_zone = trim_blank_edges(&lines[..outer_start]);
    free_zone.extend(trim_blank_edges(&lines[outer_end + 1..]));
    free_zone.extend(strays);

    Ok(Document {
        header: trim_blank_edges(&header),
        sections,
        free_zone,
        has_region: true,
    })
}

/// The stacks the header declares — the input side of the document.
/// Deduplicated, first mention winning: a header that names a stack twice
/// must not render its block twice.
pub fn read_stacks(doc: &Document) -> Vec<String> {
    doc.header
        .iter()
        .find_map(|l| match_stacks(l))
        .map(|s| dedup(&s))
        .unwrap_or_default()
}

/// A copy of the document with a new `# stacks:` declaration. The header is
/// the only thing `add` and `remove` touch — the sections follow from it on
/// the next reconcile, which is the whole point of the header being input.
pub fn with_stacks<S: AsRef<str>>(doc: &Document, stacks: &[S]) -> Document {
    let line = stacks_line(stacks);
    let mut header = doc.header.clone();
    match header.iter().position(|l| match_stacks(l).is_some()) {
        Some(i) => header[i] = line,
        None => header.insert(0, line),
    }
    Document {
        header,
        ..doc.clone()
    }
}
