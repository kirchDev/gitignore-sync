mod common;

use std::collections::{BTreeMap, HashMap, HashSet};

use gitignore_sync::templates::{
    all_versions, current_template, handovers, known_stacks, stack_order, template_at,
};

fn lines(stack: &str) -> Vec<&'static str> {
    current_template(stack)
        .map(|t| t.lines.to_vec())
        .unwrap_or_default()
}

/// A shipped template version is immutable: once a `.gitignore` carries
/// `# region node@v1`, that marker is a claim about which lines the tool
/// wrote. To change a template, add a version. Editing one in place fails
/// here, against `tests/templates.lock.json` (`pnpm templates:lock` writes it).
#[test]
fn every_locked_version_is_unchanged() {
    let text = std::fs::read_to_string(common::shared("templates.lock.json")).unwrap();
    let lock: BTreeMap<String, Vec<String>> = serde_json::from_str(&text).unwrap();
    assert!(!lock.is_empty());
    for (key, locked) in &lock {
        let (stack, version) = key.split_once("@v").unwrap();
        let template = template_at(stack, version.parse().unwrap())
            .unwrap_or_else(|| panic!("{key} is in the lock but no longer defined"));
        assert_eq!(
            &template.lines.to_vec(),
            locked,
            "{key} changed since it was locked"
        );
    }
    // And the other way round: nothing ships unlocked.
    for t in all_versions() {
        assert!(
            lock.contains_key(&format!("{}@v{}", t.stack, t.version)),
            "{}@v{} is not locked",
            t.stack,
            t.version
        );
    }
}

#[test]
fn versions_ascend_per_stack() {
    let mut last: HashMap<&str, u64> = HashMap::new();
    for t in all_versions() {
        if let Some(prev) = last.insert(t.stack, t.version) {
            assert!(t.version > prev, "{} versions must ascend", t.stack);
        }
    }
}

#[test]
fn ships_core_and_node() {
    assert!(known_stacks().contains(&"core"));
    assert!(known_stacks().contains(&"node"));
}

#[test]
fn keeps_core_to_ds_store() {
    assert_eq!(lines("core"), [".DS_Store"]);
}

#[test]
fn carries_the_agent_working_files_not_the_shared_configuration() {
    let agents = lines("agents");
    assert!(agents.contains(&".claude/settings.local.json"));
    assert!(!agents.contains(&".claude/settings.json"));
    assert!(!agents.iter().any(|l| l.contains("skills/")));
}

#[test]
fn gives_the_skills_local_config_to_the_skills_stack() {
    assert_eq!(
        lines("tituskirch-skills"),
        [".tituskirch-skills.local.json"]
    );
    assert!(!lines("agents").contains(&".tituskirch-skills.local.json"));
    // Earlier versions stay as they shipped.
    assert!(
        template_at("agents", 3)
            .unwrap()
            .lines
            .contains(&".tituskirch-skills.local.json")
    );
}

#[test]
fn names_the_stack_a_newer_version_hands_a_line_to() {
    let handed = handovers(&["core", "agents"], &[]);
    assert_eq!(handed.len(), 1, "{handed:?}");
    assert_eq!(handed[0].line, ".tituskirch-skills.local.json");
    assert_eq!(handed[0].from, "agents");
    assert_eq!(handed[0].to, "tituskirch-skills");
    // Declared already, or the giving stack not declared: nothing to name.
    assert!(handovers(&["core", "agents", "tituskirch-skills"], &[]).is_empty());
    assert!(handovers(&["core"], &[]).is_empty());
}

#[test]
fn puts_node_modules_in_node_not_core() {
    assert!(lines("node").contains(&"node_modules"));
    assert!(!lines("core").contains(&"node_modules"));
}

#[test]
fn unignores_only_the_vscode_files_the_estate_tracks() {
    assert_eq!(
        lines("vscode"),
        [
            ".vscode/*",
            "!.vscode/extensions.json",
            "!.vscode/settings.json",
            "!.vscode/mcp.json"
        ]
    );
}

#[test]
fn never_uses_a_bare_editor_directory() {
    for stack in ["vscode", "intellij"] {
        let l = lines(stack);
        assert!(l.iter().any(|x| x.ends_with("/*")));
        assert!(!l.contains(&".vscode/") && !l.contains(&".idea/"));
    }
}

#[test]
fn ignores_chart_tarballs_never_the_directory() {
    let helm = lines("helm");
    assert!(!helm.is_empty());
    assert!(helm.iter().all(|l| l.ends_with(".tgz")));
}

#[test]
fn has_no_duplicate_lines_within_a_block() {
    for stack in known_stacks() {
        let l = lines(stack);
        assert_eq!(l.iter().collect::<HashSet<_>>().len(), l.len(), "{stack}");
    }
}

#[test]
fn never_puts_the_same_line_in_two_stacks() {
    let mut owner: HashMap<&str, &str> = HashMap::new();
    let mut collisions = Vec::new();
    for stack in known_stacks() {
        for line in lines(stack) {
            if let Some(first) = owner.insert(line, stack) {
                collisions.push(format!("{line} in {first} and {stack}"));
            }
        }
    }
    assert!(collisions.is_empty(), "{collisions:?}");
}

#[test]
fn ships_a_template_for_every_stack_in_the_registry() {
    for stack in stack_order() {
        assert!(current_template(stack).is_some(), "{stack}");
    }
}
