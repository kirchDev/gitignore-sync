//! `# region` / `# endregion` rather than `# start` / `# end` for one concrete
//! reader: VSCode folds `#region`, so a 40-line managed block collapses to a
//! single line — and the nested form folds at both levels.
//!
//! The matchers are hand-written equivalents of the regexes the former
//! TypeScript implementation used, with JavaScript's `\s` and ASCII `\w`.

use crate::js::{is_space, is_word};

pub const REGION_NAME: &str = "gitignore-sync";

/// Cosmetic rule under the header; regenerated on every render.
pub const DIVIDER: &str = "# ─────────────────────────────────────────";

fn skip_spaces(s: &str) -> &str {
    s.trim_start_matches(is_space)
}

/// `^#\s*<word>` — the text after the keyword, or `None`.
fn after_keyword<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    skip_spaces(line.strip_prefix('#')?).strip_prefix(keyword)
}

/// `\s+` then the rest, or `None` when no space follows.
fn after_spaces(s: &str) -> Option<&str> {
    let rest = skip_spaces(s);
    (rest.len() < s.len()).then_some(rest)
}

fn only_spaces(s: &str) -> bool {
    s.chars().all(is_space)
}

/// `^#\s*region\s+gitignore-sync\s*$` — the outer marker, lenient on spacing.
pub fn is_outer_start(line: &str) -> bool {
    after_keyword(line, "region")
        .and_then(after_spaces)
        .and_then(|rest| rest.strip_prefix(REGION_NAME))
        .is_some_and(only_spaces)
}

/// `^#\s*region\b` — any region opener, whichever level it belongs to.
pub fn is_any_start(line: &str) -> bool {
    after_keyword(line, "region").is_some_and(|rest| !rest.starts_with(is_word))
}

/// `^#\s*endregion\s*$`.
pub fn is_end(line: &str) -> bool {
    after_keyword(line, "endregion").is_some_and(only_spaces)
}

/// `^#\s*region\s+([A-Za-z0-9][\w.-]*)@v(\d+)\s*$` — a section marker, with
/// its version digits as written.
pub fn match_section_marker(line: &str) -> Option<(&str, &str)> {
    let rest = after_spaces(after_keyword(line, "region")?)?;
    if !rest.starts_with(|c: char| c.is_ascii_alphanumeric()) {
        return None;
    }
    let name_len = rest
        .find(|c: char| !(is_word(c) || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    let (name, rest) = rest.split_at(name_len);
    let rest = rest.strip_prefix("@v")?;
    let digits_len = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (digits, rest) = rest.split_at(digits_len);
    if digits.is_empty() || !only_spaces(rest) {
        return None;
    }
    Some((name, digits))
}

/// A section marker's version as a number. `Number("…")` never fails; a
/// marker beyond u64 is not one we wrote, and saturates.
pub fn version_number(digits: &str) -> u64 {
    digits.parse().unwrap_or(u64::MAX)
}

/// [`match_section_marker`] with the version as a number, and the digits as
/// written when the number saturated.
pub fn match_section_start(line: &str) -> Option<(String, u64, Option<String>)> {
    let (name, digits) = match_section_marker(line)?;
    let version = version_number(digits);
    let overflow = digits.parse::<u64>().is_err();
    Some((
        name.to_owned(),
        version,
        overflow.then(|| digits.to_owned()),
    ))
}

pub fn outer_start_line() -> String {
    format!("# region {REGION_NAME}")
}

pub fn section_start_line(stack: &str, version: u64) -> String {
    format!("# region {stack}@v{version}")
}

/// A section's opening marker, with its original digits where it has them.
pub fn section_marker_line(section: &super::types::Section) -> String {
    match &section.digits {
        Some(digits) => format!("# region {}@v{digits}", section.stack),
        None => section_start_line(&section.stack, section.version),
    }
}

pub fn end_line() -> &'static str {
    "# endregion"
}

/// `^#\s*stacks:\s*(.*)$` — the declaration the whole tool reads.
pub fn match_stacks(line: &str) -> Option<Vec<String>> {
    // `\s*` takes every ECMAScript space, line terminators included; `.*`
    // then stops at the next one, where `$` (no `m` flag) cannot match, so a
    // terminator left in the value fails the whole line.
    let rest = skip_spaces(after_keyword(line, "stacks:")?);
    if rest.contains(crate::js::is_line_terminator) {
        return None;
    }
    Some(
        rest.split(',')
            .map(crate::js::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// `/^#\s*region\s+gitignore-sync\s*$/m` over a whole text: `^` and `$` at
/// every ECMAScript line terminator, and `\s` free to cross one.
pub fn has_outer_start(text: &str) -> bool {
    let starts = std::iter::once(0).chain(
        text.char_indices()
            .filter(|(_, c)| crate::js::is_line_terminator(*c))
            .map(|(i, c)| i + c.len_utf8()),
    );
    starts.into_iter().any(|start| {
        let Some(rest) = after_keyword(&text[start..], "region")
            .and_then(after_spaces)
            .and_then(|rest| rest.strip_prefix(REGION_NAME))
        else {
            return false;
        };
        // `\s*$`: the spaces after the name may run to the end, or reach a
        // line terminator, before anything else appears.
        for c in rest.chars() {
            if crate::js::is_line_terminator(c) {
                return true;
            }
            if !is_space(c) {
                return false;
            }
        }
        true
    })
}

/// Deduplicated, first mention winning — a name twice says nothing twice.
pub fn stacks_line<S: AsRef<str>>(stacks: &[S]) -> String {
    format!("# stacks: {}", dedup(stacks).join(", "))
}

pub fn dedup<S: AsRef<str>>(items: &[S]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    items
        .iter()
        .map(AsRef::as_ref)
        .filter(|s| seen.insert(*s))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_markers_like_the_regexes() {
        assert!(is_outer_start("# region gitignore-sync"));
        assert!(is_outer_start("#region   gitignore-sync  "));
        assert!(!is_outer_start("# regiongitignore-sync"));
        assert!(!is_outer_start("# region gitignore-sync x"));
        assert!(is_any_start("# region"));
        assert!(is_any_start("# region-x"));
        assert!(!is_any_start("# regions"));
        assert!(is_end("#endregion "));
        assert!(!is_end("# endregion x"));
        assert_eq!(
            match_section_start("# region node@v12"),
            Some(("node".into(), 12, None))
        );
        assert_eq!(
            match_section_start("# region a.b-c_d@v1 "),
            Some(("a.b-c_d".into(), 1, None))
        );
        assert_eq!(
            match_section_start("# region future@v18446744073709552000"),
            Some((
                "future".into(),
                u64::MAX,
                Some("18446744073709552000".into())
            ))
        );
        assert_eq!(match_section_start("# region -x@v1"), None);
        assert_eq!(match_section_start("# region node@v"), None);
        assert_eq!(match_section_start("# region node@v1x"), None);
        assert_eq!(match_stacks("# stacks:"), Some(vec![]));
        assert_eq!(
            match_stacks("#stacks: a, ,b "),
            Some(vec!["a".into(), "b".into()])
        );
        assert_eq!(match_stacks("# stack: a"), None);
        assert_eq!(
            match_stacks("# stacks: \u{2028}custom"),
            Some(vec!["custom".into()])
        );
        assert_eq!(match_stacks("# stacks: core\u{2028}x"), None);
        assert_eq!(match_stacks("# stacks: core\r"), None);
    }

    #[test]
    fn finds_the_outer_marker_at_any_line_terminator() {
        assert!(has_outer_start("# region gitignore-sync\n"));
        assert!(has_outer_start("x\r# region gitignore-sync\r# endregion\r"));
        assert!(has_outer_start(
            "x\u{2028}#region\ngitignore-sync  \u{2029}"
        ));
        assert!(has_outer_start("# region gitignore-sync"));
        assert!(!has_outer_start("x # region gitignore-sync\n"));
        assert!(!has_outer_start("# region gitignore-sync x\n"));
        assert!(!has_outer_start("# region gitignore-syncx\n"));
    }

    #[test]
    fn the_divider_is_41_rules_wide() {
        assert_eq!(DIVIDER.chars().filter(|c| *c == '─').count(), 41);
    }
}
