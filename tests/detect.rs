use std::fs;
use std::path::Path;

use gitignore_sync::detect::{
    Detected, Machine, Source, committed_marker, committed_only, detect_with, stacks_of,
};

fn fresh() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn touch(root: &Path, rel: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "").unwrap();
}

/// A machine that matches no platform or editor stack, unless asked to.
fn quiet() -> Machine {
    Machine {
        platform: "aix",
        editor: String::new(),
    }
}

fn names(dir: &Path) -> Vec<String> {
    stacks_of(&detect_with(dir.to_str().unwrap(), &quiet()))
}

#[test]
fn always_proposes_core() {
    assert!(names(fresh().path()).contains(&"core".into()));
}

#[test]
fn fingerprints_committed_markers() {
    for (file, stack) in [
        ("package.json", "node"),
        ("main.tf", "tofu"),
        ("composer.json", "php"),
        ("artisan", "laravel"),
        ("config/octane.php", "octane"),
        ("apps/build.gradle.kts", "gradle"),
        ("ansible/requirements.txt", "python"),
        ("Chart.yaml", "helm"),
        (".env.example", "dotenv"),
        ("playwright.config.mts", "playwright"),
        ("nuxt.config.ts", "nuxt"),
        ("Cargo.toml", "rust"),
        (".tituskirch-skills.json", "tituskirch-skills"),
        ("src/main.c", "c"),
        ("src/main.cpp", "cpp"),
        ("lib.hpp", "cpp"),
        ("App/App.csproj", "dotnet"),
        ("Directory.Build.props", "dotnet"),
        ("CMakeLists.txt", "cmake"),
        ("App.sln", "visual-studio"),
        ("native/core.vcxproj", "visual-studio"),
        ("ProjectSettings/ProjectVersion.txt", "unity"),
        ("Game.uproject", "unreal-engine"),
        ("Plugins/Tool.uplugin", "unreal-engine"),
        ("project.godot", "godot"),
    ] {
        let dir = fresh();
        touch(dir.path(), file);
        assert!(
            names(dir.path()).contains(&stack.into()),
            "{file} → {stack}"
        );
    }
}

#[test]
fn does_not_take_a_docs_requirements_file_for_python() {
    let dir = fresh();
    touch(dir.path(), "package.json");
    touch(dir.path(), "docs/requirements.txt");
    assert!(!names(dir.path()).contains(&"python".into()));
}

#[test]
fn does_not_look_below_pattern_depth_or_into_examples() {
    let dir = fresh();
    touch(dir.path(), "a/b/main.tf");
    touch(dir.path(), "examples/main.tf");
    assert!(!names(dir.path()).contains(&"tofu".into()));
}

#[test]
fn fingerprints_vite_only_beside_an_index_html() {
    let dir = fresh();
    touch(dir.path(), "web/vite.config.ts");
    touch(dir.path(), "web/index.html");
    assert!(names(dir.path()).contains(&"vite".into()));

    let lib = fresh();
    touch(lib.path(), "vite.config.ts");
    assert!(!names(lib.path()).contains(&"vite".into()));
}

#[test]
fn proposes_git_only_inside_a_repository() {
    let dir = fresh();
    assert!(!names(dir.path()).contains(&"git".into()));
    fs::create_dir(dir.path().join(".git")).unwrap();
    assert!(names(dir.path()).contains(&"git".into()));
}

#[test]
fn returns_stacks_in_a_stable_registry_order() {
    let dir = fresh();
    touch(dir.path(), "go.mod");
    touch(dir.path(), "package.json");
    let found = names(dir.path());
    let at = |s: &str| found.iter().position(|f| f == s).unwrap();
    assert!(at("node") < at("go"));
}

#[test]
fn labels_sources() {
    let dir = fresh();
    touch(dir.path(), "package.json");
    fs::create_dir(dir.path().join(".vscode")).unwrap();
    let found = detect_with(dir.path().to_str().unwrap(), &quiet());
    assert!(found.contains(&Detected {
        stack: "node",
        source: Source::Repo
    }));
    assert!(found.contains(&Detected {
        stack: "vscode",
        source: Source::Machine
    }));
}

#[test]
fn labels_the_platform_as_coming_from_the_machine() {
    let machine = Machine {
        platform: "darwin",
        editor: String::new(),
    };
    let found = detect_with(fresh().path().to_str().unwrap(), &machine);
    assert!(found.contains(&Detected {
        stack: "macos",
        source: Source::Machine
    }));
}

#[test]
fn reads_vim_from_the_editor_as_a_whole_word() {
    let dir = fresh();
    let at = |editor: &str| {
        let m = Machine {
            platform: "aix",
            editor: editor.into(),
        };
        stacks_of(&detect_with(dir.path().to_str().unwrap(), &m)).contains(&"vim".into())
    };
    assert!(at("/usr/bin/nvim"));
    assert!(at("vim -u NONE"));
    assert!(!at("vimdiff"));
    assert!(!at("code --wait"));
}

// The header is committed. A CI runner's platform is nobody's but the
// runner's, so it must not write itself into a claim about the whole team.
#[test]
fn committed_only_drops_every_machine_signal() {
    let dir = fresh();
    touch(dir.path(), "package.json");
    fs::create_dir(dir.path().join(".vscode")).unwrap();
    fs::create_dir(dir.path().join(".idea")).unwrap();
    let machine = Machine {
        platform: "linux",
        editor: "nvim".into(),
    };
    let found = detect_with(dir.path().to_str().unwrap(), &machine);
    let all = stacks_of(&found);
    for s in ["vscode", "intellij", "linux", "vim"] {
        assert!(all.contains(&s.into()), "{s}");
    }
    assert_eq!(stacks_of(&committed_only(&found)), ["core", "node"]);
}

#[cfg(unix)]
#[test]
fn reads_a_dot_dot_through_a_symlink_lexically_like_the_write_target() {
    let root = fresh();
    touch(root.path(), "project/package.json");
    touch(root.path(), "other/project/go.mod");
    fs::create_dir_all(root.path().join("other/child")).unwrap();
    std::os::unix::fs::symlink(root.path().join("other/child"), root.path().join("link")).unwrap();
    let dir = format!("{}/link/../project", root.path().to_str().unwrap());
    let found = stacks_of(&detect_with(&dir, &quiet()));
    assert!(found.contains(&"node".into()), "{found:?}");
    assert!(!found.contains(&"go".into()), "{found:?}");
}

#[test]
fn takes_the_skills_config_as_committed_evidence() {
    let dir = fresh();
    touch(dir.path(), ".tituskirch-skills.json");
    let found = detect_with(dir.path().to_str().unwrap(), &quiet());
    assert!(stacks_of(&committed_only(&found)).contains(&"tituskirch-skills".into()));
}

#[test]
fn takes_only_a_file_as_the_skills_config() {
    let dir = fresh();
    let path = dir.path().to_str().unwrap();
    touch(dir.path(), ".tituskirch-skills.json/readme");
    // Other stacks' directory markers still count.
    touch(dir.path(), ".claude/settings.json");
    let found = stacks_of(&detect_with(path, &quiet()));
    assert!(!found.contains(&"tituskirch-skills".into()), "{found:?}");
    assert!(found.contains(&"agents".into()), "{found:?}");
    assert_eq!(committed_marker(path, "tituskirch-skills"), None);
    assert_eq!(committed_marker(path, "agents"), Some(".claude"));
}

#[test]
fn names_the_committed_marker_without_walking_the_tree() {
    let dir = fresh();
    let path = dir.path().to_str().unwrap();
    assert_eq!(committed_marker(path, "tituskirch-skills"), None);
    touch(dir.path(), ".tituskirch-skills.json");
    assert_eq!(
        committed_marker(path, "tituskirch-skills"),
        Some(".tituskirch-skills.json")
    );
    // A machine signal is no evidence about the repository.
    fs::create_dir_all(dir.path().join(".vscode")).unwrap();
    assert_eq!(committed_marker(path, "vscode"), None);
    // A pattern fingerprint would need a walk, so it never counts here.
    touch(dir.path(), "main.tf");
    assert_eq!(committed_marker(path, "tofu"), None);
}

#[test]
fn takes_the_first_wave_of_imported_stacks_as_committed_evidence() {
    let dir = fresh();
    touch(dir.path(), "src/main.cpp");
    touch(dir.path(), "CMakeLists.txt");
    let found = detect_with(dir.path().to_str().unwrap(), &quiet());
    let committed = stacks_of(&committed_only(&found));
    assert!(committed.contains(&"cpp".into()));
    assert!(committed.contains(&"cmake".into()));
    assert!(!committed.contains(&"c".into()));
}

#[test]
fn needs_unity_s_project_version_not_just_an_assets_directory() {
    let dir = fresh();
    touch(dir.path(), "Assets/readme.txt");
    touch(dir.path(), "ProjectSettings/other.asset");
    assert!(!names(dir.path()).contains(&"unity".into()));
}

#[test]
fn proposes_no_imported_stack_outside_the_first_wave() {
    let dir = fresh();
    for file in [
        "Gemfile",
        "pom.xml",
        "mix.exs",
        "pubspec.yaml",
        "Package.swift",
    ] {
        touch(dir.path(), file);
    }
    let found = names(dir.path());
    for stack in ["ruby", "maven", "elixir", "dart", "swift"] {
        assert!(!found.contains(&stack.into()), "{stack}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn passes_over_a_name_that_is_not_utf8_and_reads_its_lossy_twin_once() {
    use std::os::unix::ffi::OsStrExt;
    let raw = std::ffi::OsStr::from_bytes(b"pkg-\xff");
    // The raw directory holds the marker: never read, so never found.
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(raw)).unwrap();
    fs::write(dir.path().join(raw).join("Chart.yaml"), "").unwrap();
    fs::create_dir_all(dir.path().join("pkg-\u{FFFD}")).unwrap();
    assert!(!names(dir.path()).contains(&"helm".into()));
    // The lossy spelling is a directory of its own, read as such.
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(raw)).unwrap();
    fs::create_dir_all(dir.path().join("pkg-\u{FFFD}")).unwrap();
    fs::write(dir.path().join("pkg-\u{FFFD}/Chart.yaml"), "").unwrap();
    assert!(names(dir.path()).contains(&"helm".into()));
}
