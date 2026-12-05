mod common;

use std::collections::{BTreeMap, HashMap, HashSet};

use gitignore_sync::templates::{
    FAMILIES, all_versions, curated_stacks, current_template, family, handovers, known_stacks,
    resolve, stack_order, template_at,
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

/// Precedence renders a shared line once, but among the stacks curated here
/// a collision is a curation mistake: one of them has to own the line.
#[test]
fn never_puts_the_same_line_in_two_curated_stacks() {
    let mut owner: HashMap<&str, &str> = HashMap::new();
    let mut collisions = Vec::new();
    for stack in curated_stacks() {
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

#[test]
fn names_every_stack_once_and_keeps_the_curated_ones_first() {
    let order = stack_order();
    let unique: HashSet<&str> = order.iter().copied().collect();
    assert_eq!(unique.len(), order.len(), "a stack name is taken twice");
    let curated = curated_stacks();
    assert_eq!(order[..curated.len()], curated[..]);
}

#[test]
fn names_imported_stacks_in_lowercase_kebab_case() {
    let kebab = |s: &str| {
        !s.is_empty()
            && s.split('-').all(|w| {
                !w.is_empty()
                    && w.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
    };
    for stack in stack_order() {
        assert!(kebab(stack), "{stack}");
    }
    for (path, stack) in [
        ("C++.gitignore", "cpp"),
        ("Objective-C.gitignore", "objective-c"),
        ("UnrealEngine.gitignore", "unreal-engine"),
        ("community/PHP/Magento2.gitignore", "magento2"),
        ("CMake.gitignore", "cmake"),
        ("VisualStudio.gitignore", "visual-studio"),
        // A brand keeps the spelling its project uses.
        ("WordPress.gitignore", "wordpress"),
        ("TeX.gitignore", "tex"),
        ("GitHubPages.gitignore", "github-pages"),
        ("KiCad.gitignore", "kicad"),
        ("Global/PuTTY.gitignore", "putty"),
        ("Global/NetBeans.gitignore", "netbeans"),
        ("community/OpenSSL.gitignore", "openssl"),
        ("CakePHP.gitignore", "cakephp"),
        ("CodeIgniter.gitignore", "codeigniter"),
        ("community/DotNet/core.gitignore", "dotnet-core"),
        ("LangChain.gitignore", "langchain"),
        ("Global/OhMyOpenAgent.gitignore", "oh-my-openagent"),
        // The template's own header names Infor CRM.
        ("community/DotNet/InforCMS.gitignore", "infor-crm"),
    ] {
        let source = current_template(stack).and_then(|t| t.source);
        assert_eq!(source.map(|s| s.path), Some(path), "{stack}");
    }
}

#[test]
fn lets_the_curated_stack_win_over_the_imported_one() {
    // `Global/VisualStudioCode` is `vscode`: ours, with its exceptions.
    assert!(current_template("vscode").unwrap().source.is_none());
    assert!(current_template("visual-studio-code").is_none());
    for stack in curated_stacks() {
        assert!(current_template(stack).unwrap().source.is_none(), "{stack}");
    }
}

#[test]
fn imports_maven_but_not_java() {
    assert!(current_template("maven").is_some());
    assert!(current_template("java").is_none());
}

#[test]
fn ships_the_first_detection_wave() {
    for stack in [
        "c",
        "cpp",
        "dotnet",
        "cmake",
        "visual-studio",
        "unity",
        "unreal-engine",
        "godot",
    ] {
        assert!(current_template(stack).is_some(), "{stack}");
    }
}

#[test]
fn records_where_every_imported_version_came_from() {
    for t in all_versions().filter(|t| t.source.is_some()) {
        let source = t.source.unwrap();
        assert_eq!(source.repository, "https://github.com/github/gitignore");
        assert!(source.path.ends_with(".gitignore"), "{}", t.stack);
        assert_eq!(source.commit.len(), 40, "{}", t.stack);
    }
}

#[test]
fn never_imports_ballast_or_a_bare_editor_directory() {
    let ballast = [
        "*.log",
        "*.bak",
        "*.tmp",
        "*.jar",
        "composer.lock",
        ".terraform.lock.hcl",
        "Chart.lock",
        "*.py[cod]",
        ".vscode",
        ".vscode/",
        ".idea",
        ".idea/",
    ];
    // The same pattern anchored or at any depth; a lockfile under any path.
    let bare = |line: &str| {
        let line = line
            .strip_prefix("**/")
            .or_else(|| line.strip_prefix('/'))
            .unwrap_or(line);
        match line.rsplit('/').next() {
            Some(file) if file.ends_with(".lock") || file.ends_with(".lock.hcl") => file.to_owned(),
            _ => line.to_owned(),
        }
    };
    for t in all_versions().filter(|t| t.source.is_some()) {
        for line in t.lines {
            assert!(
                !ballast.contains(&bare(line).as_str()),
                "{line} in {}",
                t.stack
            );
            assert!(
                !line.starts_with('#') && !line.trim().is_empty(),
                "{}",
                t.stack
            );
        }
    }
}

#[test]
fn groups_every_stack_in_a_family() {
    for stack in stack_order() {
        let f = family(stack).unwrap();
        assert!(FAMILIES.contains(&f), "{stack}: {f}");
    }
}

#[test]
fn renders_a_shared_line_in_the_first_stack_in_registry_order() {
    // `Fortran.gitignore` is a link to `C++.gitignore`: every line is shared.
    for header in [["cpp", "fortran"], ["fortran", "cpp"]] {
        let resolved = resolve(&header);
        let by: HashMap<&str, _> = resolved.iter().map(|r| (r.template.stack, r)).collect();
        assert_eq!(by["cpp"].lines, current_template("cpp").unwrap().lines);
        assert!(by["cpp"].covered.is_empty());
        assert!(by["fortran"].lines.is_empty());
        assert!(by["fortran"].covered.iter().all(|c| c.by == "cpp"));
    }
    // A curated stack keeps its line against an imported one.
    let resolved = resolve(&["bun", "node"]);
    let bun = resolved.iter().find(|r| r.template.stack == "bun").unwrap();
    assert!(!bun.lines.contains(&"coverage"));
    assert!(
        bun.covered
            .iter()
            .any(|c| c.line == "coverage" && c.by == "node")
    );
}

#[test]
fn unignores_no_other_vscode_file_in_an_imported_stack() {
    let shared = ["extensions.json", "settings.json", "mcp.json"];
    for t in all_versions().filter(|t| t.source.is_some()) {
        for line in t.lines {
            if let Some(file) = line.strip_prefix("!.vscode/") {
                assert!(shared.contains(&file), "{line} in {}", t.stack);
            }
            assert!(!line.starts_with("!/.vscode/") && !line.starts_with("!**/.vscode/"));
        }
    }
    for header in [["vscode", "al"], ["vscode", "visual-studio"]] {
        let rendered: Vec<&str> = resolve(&header)
            .iter()
            .flat_map(|r| r.lines.clone())
            .collect();
        for line in [
            "!.vscode/tasks.json",
            "!.vscode/launch.json",
            "!.vscode/*.code-snippets",
        ] {
            assert!(!rendered.contains(&line), "{line} with {header:?}");
        }
        // Nor does the later block take back an exception `vscode` keeps.
        let later = resolve(&header)
            .into_iter()
            .find(|r| r.template.stack != "vscode")
            .unwrap();
        assert!(!later.lines.contains(&".vscode/*"), "{header:?}");
    }
}

/// Upstream links one template to another; the copy keeps the link's own
/// relative text, so the crate packages wherever it is checked out.
#[test]
fn links_in_the_imported_copy_stay_inside_it() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("templates/github");
    let mut links = 0;
    let mut stack = vec![root.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_symlink() {
                links += 1;
                let target = std::fs::read_link(&path).unwrap();
                assert!(target.is_relative(), "{}", path.display());
                let resolved = std::fs::canonicalize(&path).unwrap();
                assert!(
                    resolved.starts_with(root.canonicalize().unwrap()),
                    "{}",
                    path.display()
                );
            }
        }
    }
    assert!(links > 0);
}
