mod common;

use common::{doc, strings};
use gitignore_sync::gitignore::{Section, parse, read_stacks, render, with_stacks};

fn region(body: &str) -> String {
    format!("# region gitignore-sync\n# stacks: core\n{body}\n# endregion\n")
}

#[test]
fn reads_a_file_with_no_region_as_pure_free_zone() {
    let d = doc("node_modules\n.DS_Store\n");
    assert!(!d.has_region);
    assert!(d.header.is_empty());
    assert!(d.sections.is_empty());
    assert_eq!(d.free_zone, strings(&["node_modules", ".DS_Store"]));
}

#[test]
fn reads_the_header_up_to_the_first_section_marker() {
    let d = doc(&region("\n# region core@v1\n.DS_Store\n# endregion\n"));
    assert_eq!(d.header, strings(&["# stacks: core"]));
    assert_eq!(read_stacks(&d), strings(&["core"]));
}

#[test]
fn reads_a_section_with_its_stack_and_version() {
    let d = doc(&region("\n# region node@v1\nnode_modules\n# endregion\n"));
    assert_eq!(
        d.sections,
        vec![Section {
            stack: "node".into(),
            version: 1,
            digits: None,
            lines: strings(&["node_modules"])
        }]
    );
}

#[test]
fn keeps_free_zone_lines_before_and_after_the_region() {
    let d = doc(&format!("before\n\n{}\nafter\n", region("")));
    assert_eq!(d.free_zone, strings(&["before", "after"]));
}

#[test]
fn collects_a_stray_line_between_two_sections() {
    let d = doc(&region(
        "\n# region core@v1\n.DS_Store\n# endregion\n\n.env.local\n\n# region node@v1\nnode_modules\n# endregion\n",
    ));
    let stacks: Vec<&str> = d.sections.iter().map(|s| s.stack.as_str()).collect();
    assert_eq!(stacks, ["core", "node"]);
    assert_eq!(d.free_zone, strings(&[".env.local"]));
}

#[test]
fn does_not_mistake_a_nested_foreign_region_for_its_own() {
    let d = doc(&region(
        "\n# region core@v1\n# region other\nx\n# endregion\n# endregion\n",
    ));
    assert_eq!(
        d.sections[0].lines,
        strings(&["# region other", "x", "# endregion"])
    );
}

#[test]
fn refuses_an_unterminated_region_rather_than_guess() {
    let err = parse("# region gitignore-sync\n# stacks: core\n").unwrap_err();
    assert_eq!(err.line, 1);
    assert_eq!(
        err.to_string(),
        "unterminated '# region gitignore-sync' — no matching '# endregion' (line 1)"
    );
}

#[test]
fn reads_an_empty_stacks_declaration_as_no_stacks() {
    assert!(read_stacks(&doc("# region gitignore-sync\n# stacks:\n# endregion\n")).is_empty());
}

#[test]
fn strips_crlf_line_endings() {
    assert_eq!(doc("a\r\nb\r\n").free_zone, strings(&["a", "b"]));
}

#[test]
fn deduplicates_the_declared_stacks() {
    assert_eq!(
        read_stacks(&doc(
            "# region gitignore-sync\n# stacks: core, node, core\n# endregion\n"
        )),
        strings(&["core", "node"])
    );
}

mod with_stacks {
    use super::*;

    fn header(h: &str) -> gitignore_sync::gitignore::Document {
        doc(&format!("# region gitignore-sync\n{h}\n# endregion\n"))
    }

    #[test]
    fn replaces_the_declaration_in_place() {
        let next = with_stacks(&header("# stacks: core"), &["core", "node"]);
        assert_eq!(next.header, strings(&["# stacks: core, node"]));
        assert_eq!(read_stacks(&next), strings(&["core", "node"]));
    }

    #[test]
    fn adds_a_declaration_to_a_header_that_has_none() {
        let next = with_stacks(&header("# just a note"), &["core"]);
        assert_eq!(next.header, strings(&["# stacks: core", "# just a note"]));
    }

    #[test]
    fn keeps_the_rest_of_the_header_untouched() {
        let next = with_stacks(&header("# stacks: core\n# ───"), &["node"]);
        assert_eq!(next.header, strings(&["# stacks: node", "# ───"]));
    }

    #[test]
    fn replaces_only_the_first_declaration() {
        let next = with_stacks(&header("# stacks: core\n# stacks: node"), &["php"]);
        assert_eq!(next.header, strings(&["# stacks: php", "# stacks: node"]));
    }

    #[test]
    fn deduplicates_the_declaration_it_writes() {
        let next = with_stacks(&header("# stacks: core"), &["core", "node", "core"]);
        assert_eq!(next.header, strings(&["# stacks: core, node"]));
    }

    #[test]
    fn writes_an_empty_declaration_for_no_stacks() {
        let none: [&str; 0] = [];
        assert_eq!(
            with_stacks(&header("# stacks: core"), &none).header,
            strings(&["# stacks: "])
        );
    }
}

mod render_ {
    use super::*;

    #[test]
    fn emits_nothing_for_an_empty_document() {
        assert_eq!(render(&doc("")), "");
    }

    #[test]
    fn emits_only_the_free_zone_when_there_is_no_region() {
        assert_eq!(render(&doc("node_modules\n")), "node_modules\n");
    }

    #[test]
    fn round_trips_a_document_parse_produced() {
        let text = "# region gitignore-sync\n# stacks: core\n\n# region core@v1\n.DS_Store\n# endregion\n\n# endregion\n\nfrankenphp\n";
        assert_eq!(render(&doc(text)), text);
    }

    #[test]
    fn always_terminates_with_a_newline() {
        assert_eq!(render(&doc("a")), "a\n");
    }
}
