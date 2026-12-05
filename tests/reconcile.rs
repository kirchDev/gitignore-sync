mod common;

use common::strings;
use gitignore_sync::gitignore::Reconciliation;
use gitignore_sync::gitignore::reconcile::{Equivalence, SmotheredExceptions};

fn doc(stacks: &str, body: &str) -> String {
    format!("# region gitignore-sync\n# stacks: {stacks}\n{body}\n# endregion\n")
}

fn rec(text: &str) -> Reconciliation {
    gitignore_sync::gitignore::reconcile_text(text).expect("parses")
}

fn eq(key: &str, spellings: &[&str]) -> Equivalence {
    Equivalence {
        key: key.into(),
        spellings: strings(spellings),
    }
}

fn smothered_lines(r: &Reconciliation) -> Vec<&str> {
    r.smothered.iter().map(|s| s.line.as_str()).collect()
}

fn section_stacks(r: &Reconciliation) -> Vec<&str> {
    r.document
        .sections
        .iter()
        .map(|s| s.stack.as_str())
        .collect()
}

#[test]
fn rescues_a_hand_written_line_instead_of_dropping_it() {
    let r = rec(&doc(
        "core",
        "\n# region core@v1\n.DS_Store\n.env.local\n# endregion\n",
    ));
    assert_eq!(r.rescued, strings(&[".env.local"]));
    assert!(r.document.free_zone.contains(&".env.local".to_owned()));
}

#[test]
fn removes_an_exact_duplicate_from_the_free_zone() {
    let r = rec(&format!("{}\nfrankenphp\nfrankenphp\n", doc("core", "")));
    assert_eq!(r.duplicates, strings(&["frankenphp"]));
    assert_eq!(r.document.free_zone, strings(&["frankenphp"]));
}

#[test]
fn removes_a_free_zone_line_a_managed_block_already_covers() {
    let r = rec(&format!("{}\n.DS_Store\n", doc("core", "")));
    assert_eq!(r.covered, strings(&[".DS_Store"]));
    assert!(r.document.free_zone.is_empty());
}

#[test]
fn reports_idea_star_against_a_bare_idea() {
    let r = rec(&format!("{}\n.idea\n", doc("core, intellij", "")));
    assert_eq!(r.equivalences, vec![eq(".idea", &[".idea/*", ".idea"])]);
    assert_eq!(r.document.free_zone, strings(&[".idea"]));
}

#[test]
fn reports_equivalent_spellings_but_never_merges_them() {
    let r = rec(&format!("{}\n.idea\n.idea/\n/.idea\n", doc("core", "")));
    assert_eq!(
        r.equivalences,
        vec![eq(".idea", &[".idea", ".idea/", "/.idea"])]
    );
    assert_eq!(
        r.document.free_zone,
        strings(&[".idea", ".idea/", "/.idea"])
    );
}

#[test]
fn keeps_duplicate_comments() {
    let r = rec(&format!("{}\n# note\na\n\n# note\nb\n", doc("core", "")));
    assert_eq!(
        r.document
            .free_zone
            .iter()
            .filter(|l| *l == "# note")
            .count(),
        2
    );
}

#[test]
fn drops_a_heading_whose_every_pattern_a_managed_block_absorbed() {
    let r = rec(&format!(
        "{}\n# Node\nnode_modules\ndist\n\n# Mine\nfrankenphp\n",
        doc("core, node", "")
    ));
    assert_eq!(r.orphaned_comments, strings(&["# Node"]));
    assert_eq!(r.document.free_zone, strings(&["# Mine", "frankenphp"]));
}

#[test]
fn keeps_a_heading_whose_block_still_has_a_pattern() {
    let r = rec(&format!(
        "{}\n# Build\ndist\nbuild/\n",
        doc("core, node", "")
    ));
    assert!(r.orphaned_comments.is_empty());
    assert_eq!(r.document.free_zone, strings(&["# Build", "build/"]));
}

#[test]
fn keeps_a_block_that_was_only_ever_a_note() {
    let r = rec(&format!("{}\n# just a note\n", doc("core", "")));
    assert!(r.orphaned_comments.is_empty());
    assert_eq!(r.document.free_zone, strings(&["# just a note"]));
}

#[test]
fn warns_when_a_bare_directory_line_kills_a_blocks_exceptions() {
    let r = rec(&format!("{}\n.vscode\n", doc("core, vscode", "")));
    assert_eq!(
        r.smothered,
        vec![SmotheredExceptions {
            line: ".vscode".into(),
            exceptions: strings(&[
                "!.vscode/extensions.json",
                "!.vscode/settings.json",
                "!.vscode/mcp.json"
            ]),
        }]
    );
}

#[test]
fn does_not_warn_when_the_block_carves_out_no_exceptions() {
    assert!(
        rec(&format!("{}\n.idea\n", doc("core, intellij", "")))
            .smothered
            .is_empty()
    );
}

#[test]
fn does_not_also_report_equivalence_for_a_smothering_line() {
    let r = rec(&format!("{}\n.vscode\n", doc("core, vscode", "")));
    assert_eq!(smothered_lines(&r), [".vscode"]);
    assert!(r.equivalences.is_empty());
}

#[test]
fn flags_every_spelling_that_blocks_the_directory() {
    let r = rec(&format!("{}\n.vscode\n/.vscode\n", doc("core, vscode", "")));
    assert_eq!(smothered_lines(&r), [".vscode", "/.vscode"]);
    assert!(r.equivalences.is_empty());
}

#[test]
fn still_reports_the_other_spellings_in_a_smothered_lines_group() {
    // `.vscode/**` matches inside the directory rather than blocking it.
    let r = rec(&format!(
        "{}\n.vscode\n.vscode/**\n",
        doc("core, vscode", "")
    ));
    assert_eq!(smothered_lines(&r), [".vscode"]);
    assert_eq!(
        r.equivalences,
        vec![eq(".vscode", &[".vscode/*", ".vscode/**"])]
    );
}

#[test]
fn reports_a_stack_the_binary_ships_no_template_for() {
    assert_eq!(
        rec(&doc("core, made-up", "")).unknown_stacks,
        strings(&["made-up"])
    );
}

#[test]
fn renders_sections_in_the_order_the_header_declares_them() {
    assert_eq!(
        section_stacks(&rec(&doc("node, core", ""))),
        ["node", "core"]
    );
}

#[test]
fn renders_a_stack_named_twice_in_the_header_only_once() {
    assert_eq!(
        section_stacks(&rec(&doc("core, node, core", ""))),
        ["core", "node"]
    );
}

#[test]
fn drops_a_section_the_header_no_longer_declares() {
    let r = rec(&doc(
        "core",
        "\n# region node@v1\nnode_modules\n# endregion\n",
    ));
    assert_eq!(section_stacks(&r), ["core"]);
    assert!(r.document.free_zone.is_empty());
}

#[test]
fn reports_a_stale_section_and_upgrades_it() {
    let r = rec(&doc(
        "agents",
        "\n# region agents@v1\n.claude/settings.local.json\n.claude/worktrees/\n# endregion\n",
    ));
    let current = gitignore_sync::templates::current_template("agents")
        .expect("agents ships")
        .version;
    assert_eq!(r.stale_sections.len(), 1);
    assert_eq!(
        (r.stale_sections[0].from, r.stale_sections[0].to),
        (1, current)
    );
    assert!(r.rescued.is_empty());
    assert_eq!(r.document.sections[0].version, current);
}

mod audit {
    use super::*;
    use gitignore_sync::gitignore::markers::{DIVIDER, stacks_line};
    use gitignore_sync::gitignore::{Document, parse, reconcile};
    use gitignore_sync::templates::stack_order;

    /// `audit` is a thin command over this composition.
    fn leftovers(text: &str) -> Vec<String> {
        let d = parse(text).unwrap();
        let result = reconcile(&Document {
            header: vec![stacks_line(&stack_order()), DIVIDER.to_owned()],
            has_region: true,
            ..d
        });
        result
            .document
            .free_zone
            .iter()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect()
    }

    #[test]
    fn reports_nothing_left_for_a_file_the_stacks_fully_cover() {
        assert!(leftovers("node_modules\ndist\n.DS_Store\n").is_empty());
    }

    #[test]
    fn leaves_a_project_rule_standing() {
        assert_eq!(
            leftovers("node_modules\nsrc/generated/prisma/\n"),
            strings(&["src/generated/prisma/"])
        );
    }

    #[test]
    fn leaves_a_differently_spelled_pattern_standing() {
        assert_eq!(leftovers(".idea\n"), strings(&[".idea"]));
    }

    #[test]
    fn counts_an_empty_file_as_fully_covered() {
        assert!(leftovers("").is_empty());
    }

    #[test]
    fn does_not_count_comments_as_patterns() {
        assert!(leftovers("# a note\nnode_modules\n").is_empty());
    }
}

/// One past the newest `agents` version this binary ships.
fn newer_agents() -> (u64, String) {
    let next = gitignore_sync::templates::current_template("agents")
        .expect("agents ships")
        .version
        + 1;
    let text = doc(
        "core, agents",
        &format!(
            "\n# region core@v1\n.DS_Store\n# endregion\n\n# region agents@v{next}\n.claude/settings.local.json\n.opencode/auth.json\n# endregion\n"
        ),
    );
    (next, text)
}

#[test]
fn keeps_a_block_a_newer_binary_rendered_instead_of_downgrading_it() {
    let (next, text) = newer_agents();
    let r = rec(&text);
    let agents = r
        .document
        .sections
        .iter()
        .find(|s| s.stack == "agents")
        .expect("agents block kept");
    assert_eq!(agents.version, next);
    assert_eq!(
        agents.lines,
        strings(&[".claude/settings.local.json", ".opencode/auth.json"])
    );
    assert!(r.rescued.is_empty(), "rescues nothing: {:?}", r.rescued);
    assert!(r.stale_sections.is_empty());
    assert_eq!(r.newer_sections.len(), 1);
    assert_eq!(r.newer_sections[0].stack, "agents");
    assert_eq!(r.newer_sections[0].version, next);
    assert_eq!(r.newer_sections[0].known, next - 1);
}

#[test]
fn reports_no_newer_section_for_a_current_or_stale_block() {
    let r = rec(&doc(
        "core, agents",
        "\n# region core@v1\n.DS_Store\n# endregion\n\n# region agents@v1\n.claude/settings.local.json\n.claude/worktrees/\n# endregion\n",
    ));
    assert!(r.newer_sections.is_empty());
    assert_eq!(r.stale_sections.len(), 1);
}

/// The whole rendered text, and a second pass that changes nothing.
fn renders(input: &str, expected: &str) {
    let once = common::run(input);
    assert_eq!(once, expected);
    assert_eq!(common::run(&once), once, "idempotent");
}

const HEAD: &str = "# region gitignore-sync\n";
const DIV: &str = "# ─────────────────────────────────────────\n";

#[test]
fn keeps_a_newer_block_whose_stack_left_the_header() {
    let next = gitignore_sync::templates::current_template("agents")
        .unwrap()
        .version
        + 8;
    let block = format!(
        "# region agents@v{next}\n.claude/settings.local.json\nlocal-review-only\n# endregion\n"
    );
    let input = format!(
        "{HEAD}# stacks: core\n{DIV}\n# region core@v1\n.DS_Store\n# endregion\n\n{block}\n# endregion\n"
    );
    renders(&input, &input);
}

#[test]
fn keeps_the_newer_of_two_blocks_for_one_stack() {
    let current = gitignore_sync::templates::current_template("agents")
        .unwrap()
        .version;
    let next = current + 8;
    let older =
        format!("# region agents@v{current}\n.claude/settings.local.json\nmine\n# endregion\n");
    let newer = format!(
        "# region agents@v{next}\n.claude/settings.local.json\nlocal-review-only\n# endregion\n"
    );
    let input = format!("{HEAD}# stacks: agents\n{DIV}\n{older}\n{newer}\n# endregion\n");
    // The older block's hand-written line is rescued as always; the newer
    // block stands in for the template.
    let expected = format!("{HEAD}# stacks: agents\n{DIV}\n{newer}\n# endregion\n\nmine\n");
    renders(&input, &expected);
}

#[test]
fn finds_newer_markers_in_every_managed_region_spelled_as_written() {
    use gitignore_sync::gitignore::newer_markers;
    let text = format!(
        "{HEAD}# stacks: core\n{DIV}\n# region core@v1\n.DS_Store\n# endregion\n\n# endregion\n\n{HEAD}# region agents@v10\nx\n# endregion\r\n# region agents@v18446744073709551616\r\n# endregion\n# endregion\n"
    );
    let markers: Vec<String> = newer_markers(&text).into_iter().map(|n| n.marker).collect();
    assert_eq!(
        markers,
        strings(&["agents@v10", "agents@v18446744073709551616"])
    );
    assert!(newer_markers("# region agents@v1\n# region nope@v99\n").is_empty());
}

#[test]
fn a_users_own_region_is_no_version_marker() {
    use gitignore_sync::gitignore::newer_markers;
    // Outside any gitignore-sync region, and nested one level too deep.
    let own = "# region node@v99\nlocal-rule\n# endregion\n";
    assert!(newer_markers(own).is_empty());
    let nested = format!(
        "{HEAD}# stacks: core\n{DIV}\n# region core@v1\n.DS_Store\n# region agents@v99\n# endregion\n# endregion\n\n# endregion\n\n{own}"
    );
    assert!(newer_markers(&nested).is_empty());
}

#[test]
fn reports_spellings_two_managed_blocks_bring_together_and_keeps_both() {
    // `node` renders `node_modules`, `bun` renders `node_modules/`.
    let r = rec(&doc("core, node, bun", ""));
    let eq = r
        .equivalences
        .iter()
        .find(|e| e.key == "node_modules")
        .unwrap();
    assert_eq!(eq.spellings, ["node_modules", "node_modules/"]);
    let rendered: Vec<&String> = r.document.sections.iter().flat_map(|s| &s.lines).collect();
    assert!(rendered.contains(&&"node_modules".to_owned()));
    assert!(rendered.contains(&&"node_modules/".to_owned()));
}

#[test]
fn keeps_a_block_whose_every_line_an_earlier_stack_renders() {
    let r = rec(&doc("core, cpp, fortran", ""));
    assert_eq!(section_stacks(&r), ["core", "cpp", "fortran"]);
    assert!(r.document.sections[2].lines.is_empty());
    assert!(r.rescued.is_empty());
}
