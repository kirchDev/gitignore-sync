use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::markers::{is_any_start, is_end, is_outer_start, match_section_marker, version_number};
use super::parse::{parse, read_stacks};
use super::types::{Document, ParseError, Section};
use crate::js::{is_blank, is_comment, trim};
use crate::templates::{current_template, is_known_stack, resolve, template_at};

/// Distinct spellings git treats as distinct, that a human reads as the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Equivalence {
    pub key: String,
    pub spellings: Vec<String>,
}

/// A free-zone line that ignores a whole directory a managed block carves `!`
/// exceptions out of. Not a style problem: git does not descend into an
/// ignored directory, so the exceptions below it stop working entirely.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SmotheredExceptions {
    /// The offending free-zone line, e.g. `.idea` or `.vscode`.
    pub line: String,
    /// The `!` lines it silently disables.
    pub exceptions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StaleSection {
    pub stack: String,
    pub from: u64,
    pub to: u64,
}

/// A section rendered by a newer binary: its marker names a version of a known
/// stack beyond the last one this binary ships.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NewerSection {
    pub stack: String,
    /// The version the marker names, e.g. 3 for `agents@v3`; saturated at
    /// `u64::MAX`, so [`Self::marker`] is the one to show.
    pub version: u64,
    /// The marker as written, without `# region`: `agents@v3`.
    pub marker: String,
    /// The newest version this binary ships.
    pub known: u64,
}

fn newer(stack: &str, version: u64, marker: String) -> Option<NewerSection> {
    let current = current_template(stack)?;
    (version > current.version).then(|| NewerSection {
        stack: stack.to_owned(),
        version,
        marker,
        known: current.version,
    })
}

/// Every section of the document a newer binary wrote. Re-rendering one would
/// quietly downgrade it — lines the newer template added would be "rescued"
/// into the free zone and the marker rewritten to the older version — so
/// [`reconcile`] keeps such a block exactly as it is.
pub fn newer_sections(doc: &Document) -> Vec<NewerSection> {
    doc.sections
        .iter()
        .filter_map(|s| newer(&s.stack, s.version, format!("{}@v{}", s.stack, s.version)))
        .collect()
}

/// Every section marker in a managed region that names a version newer than
/// this binary ships, spelled as written — in every `gitignore-sync` region,
/// also a second one, which the parser reads as free zone. Only a block
/// directly inside such a region counts: a user's own `# region node@v99`
/// elsewhere in the file is content, not a marker. The commands refuse to
/// write, and `check` fails, while this is non-empty.
pub fn newer_markers(text: &str) -> Vec<NewerSection> {
    let mut found: Vec<NewerSection> = Vec::new();
    // Depth inside a gitignore-sync region; 0 is outside any.
    let mut depth = 0usize;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if depth == 0 {
            if is_outer_start(line) {
                depth = 1;
            }
            continue;
        }
        if is_end(line) {
            depth -= 1;
            continue;
        }
        if !is_any_start(line) {
            continue;
        }
        depth += 1;
        if depth != 2 {
            continue;
        }
        let Some((stack, digits)) = match_section_marker(line) else {
            continue;
        };
        let marker = format!("{stack}@v{digits}");
        if found.iter().any(|n| n.marker == marker) {
            continue;
        }
        if let Some(n) = newer(stack, version_number(digits), marker) {
            found.push(n);
        }
    }
    found
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reconciliation {
    pub document: Document,
    /// Hand-written lines lifted out of a managed section. Never dropped.
    pub rescued: Vec<String>,
    /// Exact duplicates removed from the free zone.
    pub duplicates: Vec<String>,
    /// Free-zone lines a managed section already covers, verbatim.
    pub covered: Vec<String>,
    /// Headings whose every pattern a managed block absorbed.
    pub orphaned_comments: Vec<String>,
    /// Free-zone lines that disable a managed block's `!` exceptions.
    pub smothered: Vec<SmotheredExceptions>,
    /// Reported only — `.idea`, `.idea/` and `/.idea` are not the same to git.
    pub equivalences: Vec<Equivalence>,
    /// Declared in the header but shipped by no template.
    pub unknown_stacks: Vec<String>,
    /// Rendered at an older version than the binary ships.
    pub stale_sections: Vec<StaleSection>,
    /// Rendered by a newer binary; kept untouched, see [`newer_sections`].
    pub newer_sections: Vec<NewerSection>,
}

/// Free-zone lines grouped the way a human reads them: blank lines separate.
fn split_blocks<'a>(lines: impl Iterator<Item = &'a String>) -> Vec<Vec<&'a String>> {
    let mut blocks = Vec::new();
    let mut current = Vec::new();
    for line in lines {
        if is_blank(line) {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
            continue;
        }
        current.push(line);
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
}

/// A human-eye normalisation, used for **reporting only**. `/.idea` anchors to
/// the repo root and `.idea/` matches directories only, so collapsing them
/// would change what git ignores — hence never a merge, only a note.
fn equivalence_key(line: &str) -> String {
    let mut key = trim(line);
    let negated = key.starts_with('!');
    if negated {
        key = &key[1..];
    }
    key = key.trim_start_matches('/');
    key = key
        .strip_suffix("/**")
        .or_else(|| key.strip_suffix("/*"))
        .unwrap_or(key);
    key = key.trim_end_matches('/');
    if negated {
        format!("!{key}")
    } else {
        key.to_owned()
    }
}

/// Bring a document in line with the templates its header declares.
///
/// Pure: a Document in, a Document out. The rule that makes running this twice
/// safe lives here — a line inside a managed section that no template version
/// put there is moved to the free zone, never deleted.
pub fn reconcile(doc: &Document) -> Reconciliation {
    let declared = read_stacks(doc);
    let unknown_stacks: Vec<String> = declared
        .iter()
        .filter(|s| !is_known_stack(s))
        .cloned()
        .collect();
    let mut rescued: Vec<String> = Vec::new();
    let mut stale_sections = Vec::new();
    let newer = newer_sections(doc);
    let is_newer = |section: &Section| {
        newer
            .iter()
            .any(|n| n.stack == section.stack && n.version == section.version)
    };

    for section in &doc.sections {
        // A newer binary's block: this one cannot tell that template's lines
        // from hand-written ones, so it rescues nothing and keeps the block.
        if is_newer(section) {
            continue;
        }
        let shipped = template_at(&section.stack, section.version)
            .or_else(|| current_template(&section.stack));
        // No template at all for this stack: this binary cannot tell a
        // template line from a hand-written one, so it rescues nothing and
        // leaves the block exactly as it found it.
        if let Some(shipped) = shipped {
            for line in &section.lines {
                if !is_blank(line) && !shipped.lines.contains(&line.as_str()) {
                    rescued.push(line.clone());
                }
            }
        }
        if let Some(current) = current_template(&section.stack)
            && current.version != section.version
        {
            stale_sections.push(StaleSection {
                stack: section.stack.clone(),
                from: section.version,
                to: current.version,
            });
        }
    }

    // A stack named twice in the header renders its block twice, and the
    // duplicate lines then read as drift on every later run. First mention
    // wins — `read_stacks` already deduplicates.
    let resolved = resolve(&declared);
    let mut sections: Vec<Section> = Vec::new();
    for stack in &declared {
        // Every block a newer binary wrote for this stack stands in for the
        // template: replacing it would be the downgrade.
        let kept: Vec<&Section> = doc
            .sections
            .iter()
            .filter(|s| &s.stack == stack && is_newer(s))
            .collect();
        if !kept.is_empty() {
            sections.extend(kept.into_iter().cloned());
            continue;
        }
        // A line an earlier stack already renders is left out here, with no
        // marker in its place: a section holds only what its template
        // renders, so reading it back needs nothing new.
        if let Some(block) = resolved.iter().find(|r| r.template.stack == stack) {
            sections.push(Section {
                stack: block.template.stack.to_owned(),
                version: block.template.version,
                digits: None,
                lines: block.lines.iter().map(|l| (*l).to_owned()).collect(),
            });
            continue;
        }
        // Unknown stack: keep whatever is already there rather than delete a
        // block this binary simply does not understand.
        if let Some(existing) = doc.sections.iter().find(|s| &s.stack == stack) {
            sections.push(existing.clone());
        }
    }
    // Not declared any more, but this binary cannot tell what dropping it
    // would lose either: a newer block outlives its header entry here.
    for section in &doc.sections {
        if is_newer(section) && !declared.contains(&section.stack) {
            sections.push(section.clone());
        }
    }

    // Insertion-ordered set, as JavaScript's `Set` is.
    let mut managed: Vec<&str> = Vec::new();
    let mut managed_set: HashSet<&str> = HashSet::new();
    for line in sections.iter().flat_map(|s| s.lines.iter()) {
        if managed_set.insert(line) {
            managed.push(line);
        }
    }

    let mut duplicates = Vec::new();
    let mut covered = Vec::new();
    let mut orphaned_comments = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();

    // Filtered block by block, not line by line. A comment is a heading for
    // the patterns under it: once a managed block has absorbed every one of
    // them, the heading is left pointing at nothing — which is most of what
    // makes a fetch-and-dump file long. A block that was only ever a note
    // keeps standing.
    let mut free_zone: Vec<String> = Vec::new();
    for block in split_blocks(doc.free_zone.iter().chain(rescued.iter())) {
        let mut kept: Vec<String> = Vec::new();
        let mut had_pattern = false;
        let mut kept_pattern = false;

        for line in block {
            if is_comment(line) {
                kept.push(line.clone());
                continue;
            }
            had_pattern = true;
            if managed_set.contains(line.as_str()) {
                covered.push(line.clone());
                continue;
            }
            if !seen.insert(line.as_str()) {
                duplicates.push(line.clone());
                continue;
            }
            kept_pattern = true;
            kept.push(line.clone());
        }

        if had_pattern && !kept_pattern {
            orphaned_comments.extend(kept);
            continue;
        }
        if !kept.is_empty() {
            if !free_zone.is_empty() {
                free_zone.push(String::new());
            }
            free_zone.extend(kept);
        }
    }

    // A managed block that unignores `.vscode/extensions.json` is dead the
    // moment anything ignores `.vscode` outright — git never looks inside.
    // This is the single most common leftover across the estate, so it is
    // worth its own finding rather than a note about equivalent spellings.
    let negations: Vec<&str> = managed
        .iter()
        .copied()
        .filter(|l| l.starts_with('!'))
        .collect();
    let mut smothered = Vec::new();
    for line in &free_zone {
        if is_blank(line) || is_comment(line) || line.starts_with('!') {
            continue;
        }
        let dir = trim(line).trim_start_matches('/').trim_end_matches('/');
        if dir.is_empty() || dir.contains('*') {
            continue;
        }
        let prefix = format!("{dir}/");
        let exceptions: Vec<String> = negations
            .iter()
            .filter(|n| n[1..].trim_start_matches('/').starts_with(&prefix))
            .map(|n| (*n).to_owned())
            .collect();
        if !exceptions.is_empty() {
            smothered.push(SmotheredExceptions {
                line: line.clone(),
                exceptions,
            });
        }
    }

    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for line in managed
        .iter()
        .copied()
        .chain(free_zone.iter().map(String::as_str))
    {
        if is_blank(line) || is_comment(line) {
            continue;
        }
        let key = equivalence_key(line);
        match index.get(&key) {
            Some(&i) => {
                let spellings = &mut groups[i].1;
                if !spellings.iter().any(|s| s == line) {
                    spellings.push(line.to_owned());
                }
            }
            None => {
                index.insert(key.clone(), groups.len());
                groups.push((key, vec![line.to_owned()]));
            }
        }
    }
    // A line already reported as smothering a block's `!` exceptions does not
    // also need the general "these are different patterns to git" note — the
    // specific finding says everything the vague one would, and says what to
    // do. Other spellings in the same group still get theirs.
    let smothered_lines: HashSet<&str> = smothered.iter().map(|s| s.line.as_str()).collect();
    // Spellings the managed blocks alone bring together are the templates'
    // business: nothing in the file the user owns could change them.
    let free_lines: HashSet<&str> = free_zone.iter().map(String::as_str).collect();
    let equivalences = groups
        .into_iter()
        .filter(|(_, spellings)| spellings.iter().any(|s| free_lines.contains(s.as_str())))
        .map(|(key, spellings)| Equivalence {
            key,
            spellings: spellings
                .into_iter()
                .filter(|s| !smothered_lines.contains(s.as_str()))
                .collect(),
        })
        .filter(|e| e.spellings.len() > 1)
        .collect();

    Reconciliation {
        document: Document {
            header: doc.header.clone(),
            sections,
            free_zone,
            has_region: doc.has_region,
        },
        rescued,
        duplicates,
        covered,
        orphaned_comments,
        smothered,
        equivalences,
        unknown_stacks,
        stale_sections,
        newer_sections: newer,
    }
}

/// Convenience for the commands and the tests: text in, reconciliation out.
pub fn reconcile_text(text: &str) -> Result<Reconciliation, ParseError> {
    parse(text).map(|doc| reconcile(&doc))
}
