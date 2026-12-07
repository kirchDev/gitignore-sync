use std::fs;
use std::path::Path;

use gitignore_sync::detect::{
    Detected, Machine, Source, committed_marker, committed_only, detect_with, hints, proposed,
    stacks_of,
};
use gitignore_sync::fingerprints::{IMPORTED, Sign, imported};
use gitignore_sync::templates::{curated_stacks, current_template, known_stacks};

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
fn needs_unity_s_project_version_not_just_an_assets_directory() {
    let dir = fresh();
    touch(dir.path(), "Assets/readme.txt");
    touch(dir.path(), "ProjectSettings/other.asset");
    assert!(!names(dir.path()).contains(&"unity".into()));
}

/// Imported stacks with no fingerprint, declared by hand. A template a later
/// import adds belongs here or in `src/fingerprints.rs`.
const UNSIGNED: &[&str] = &[
    // Another stack covers the same projects and is the one proposed:
    // `racket`, `dotnet`, `magento`, `notes-and-core-configuration` (twice).
    "community-racket",
    "dotnet-core",
    "magento1",
    "notes-and-extended-configuration",
    "notes-only",
    // The import leaves it without a line.
    "notepadpp",
    // No file tells it apart.
    "archives",
    "backup",
    "cfwheels",
    "diff",
    "drupal7",
    "ecu-test",
    "episerver",
    "expressionengine",
    "gcov",
    "go-allow-list",
    "gpg",
    "images",
    "infor-crm",
    "jboss",
    "jboss4",
    "jboss6",
    "jenkins-home",
    "kentico",
    "kohana",
    "langchain",
    "lasal",
    "lemonstand",
    "libogc",
    "lithium",
    "meta-programming-system",
    "nasa-specsintact",
    "nwjs",
    "octave",
    "oh-my-openagent",
    "opa",
    "opencart",
    "openssl",
    "oracle-forms",
    "patch",
    "phalcon",
    "plone",
    "prestashop",
    "redis",
    "rhodes-rhomobile",
    "rux",
    "sdcc",
    "seam-gen",
    "smalltalk",
    "stella",
    "sugarcrm",
    "symphony-cms",
    "synopsys-vcs",
    "tags",
    "textpattern",
    "turbogears2",
    "utau",
    "vba",
    "virtualenv",
    "virtuoso",
    "webmethods",
    "zend-framework",
];

/// Put on disk what `sign` looks for; `Editor` goes into the machine.
fn plant(root: &Path, sign: &Sign, machine: &mut Machine) {
    let write = |rel: &str, text: &str| {
        let path = root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Two signs on one file: both texts.
        let before = fs::read_to_string(&path).unwrap_or_default();
        fs::write(path, format!("{before}{text}\n")).unwrap();
    };
    match *sign {
        Sign::Root(path) | Sign::Name(path) => write(path, ""),
        Sign::Ext(ext) | Sign::ExactExt(ext) => write(&format!("near/Some{ext}"), ""),
        Sign::RootExt(ext) => write(&format!("Some{ext}"), ""),
        Sign::Config(base) => write(&format!("{base}mjs"), ""),
        Sign::RootDir(path) | Sign::Dir(path) => fs::create_dir_all(root.join(path)).unwrap(),
        Sign::Bundle(ext) | Sign::RootBundle(ext) => {
            fs::create_dir_all(root.join(format!("Some{ext}"))).unwrap();
        }
        Sign::Depends(path, package) => write(path, &manifest(path, package)),
        Sign::NearDepends(name, package) => {
            write(&format!("near/{name}"), &manifest(name, package));
        }
        Sign::Line(path, text) | Sign::Text(path, text) => write(path, text),
        Sign::NearLine(name, text) | Sign::NearText(name, text) => {
            write(&format!("near/{name}"), text);
        }
        Sign::Lacks(path, _) => write(path, ""),
        Sign::Editor(name) => machine.editor = format!("/usr/bin/{name} --wait"),
        Sign::All(signs) => signs.iter().for_each(|s| plant(root, s, machine)),
    }
}

fn manifest(name: &str, package: &str) -> String {
    let kind = if name == "composer.json" {
        "require"
    } else {
        "devDependencies"
    };
    format!("{{\"{kind}\": {{\"{package}\": \"*\"}}}}")
}

#[test]
fn every_imported_stack_has_a_fingerprint_or_is_named_as_declared_by_hand() {
    let names: Vec<&str> = IMPORTED.iter().map(|(stack, _, _)| *stack).collect();
    assert!(names.is_sorted_by(|a, b| a < b), "sorted, each stack once");
    let curated = curated_stacks();
    for stack in known_stacks() {
        let signed = imported(stack).is_some();
        let by_hand = UNSIGNED.contains(&stack);
        if curated.contains(&stack) {
            assert!(!signed && !by_hand, "{stack} is curated");
        } else {
            assert!(signed != by_hand, "{stack}");
        }
    }
    for stack in names.iter().chain(UNSIGNED) {
        assert!(known_stacks().contains(stack), "{stack} does not exist");
    }
}

#[test]
fn every_sign_proposes_its_stack() {
    for (stack, source, signs) in IMPORTED {
        assert!(!signs.is_empty(), "{stack}");
        for sign in *signs {
            let dir = fresh();
            let mut machine = quiet();
            plant(dir.path(), sign, &mut machine);
            let found = detect_with(dir.path().to_str().unwrap(), &machine);
            assert!(
                found.contains(&Detected {
                    stack,
                    source: *source
                }),
                "{stack}: {sign:?} found {found:?}"
            );
        }
    }
}

/// The files below `dir` its nested `.gitignore` files hide, whatever the
/// machine's own excludes say.
fn hidden(dir: &Path) -> Vec<String> {
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap()
    };
    assert!(git(&["init", "-q"]).status.success());
    // As on macOS, so that every platform sees the same, stricter matches.
    let out = git(&[
        "-c",
        "core.ignoreCase=true",
        "ls-files",
        "--others",
        "--ignored",
        "--exclude-per-directory=.gitignore",
    ]);
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines().map(str::to_owned).collect()
}

/// Files a project of any kind commits. A template that ignores one needs a
/// human to take it, so its stack is a hint.
const COMMITTED: &[&str] = &[
    ".config/mise.toml",
    ".env.example",
    ".github/workflows/ci.yml",
    ".mvn/wrapper/maven-wrapper.jar",
    "Assets/Level.meta",
    "COLCON_IGNORE",
    "Cargo.lock",
    "Gemfile.lock",
    "Makefile",
    "README.md",
    "app/google-services.json",
    "composer.lock",
    "data/table.csv",
    "deploy/staging.publish.xml",
    "docs/index.md",
    "docs/manual.pdf",
    "go.mod",
    "gradle/wrapper/gradle-wrapper.jar",
    "module/pom.xml",
    "package-lock.json",
    "packages/app/package.json",
    "scripts/release.sh",
    "src/api/client.txt",
    "src/settings/index.txt",
    "test/main.txt",
    "tests/main.txt",
    "yarn.lock",
];

#[test]
fn no_template_written_unasked_ignores_what_projects_commit() {
    let dir = fresh();
    for (stack, source, _) in IMPORTED {
        if *source != Source::Repo {
            continue;
        }
        for file in COMMITTED {
            touch(dir.path(), &format!("{stack}/{file}"));
        }
        let lines = current_template(stack).unwrap().lines.join("\n");
        fs::write(dir.path().join(stack).join(".gitignore"), lines).unwrap();
    }
    assert_eq!(
        hidden(dir.path()),
        [
            // Files those projects do not have: B4X writes its own `.meta`,
            // Flax restores NuGet's `packages/`, Unreal holds no Go module, and
            // Yii 1 publishes to `assets/`.
            "b4x/Assets/Level.meta",
            "flax-engine/packages/app/package.json",
            "unreal-engine/go.mod",
            "yii/Assets/Level.meta",
        ]
    );
}

/// A committed marker the stack's own template ignores would be gone from the
/// next clone: such a sign describes a checkout, or needs a human.
#[test]
fn no_template_written_unasked_ignores_its_own_sign() {
    let dir = fresh();
    for (stack, source, signs) in IMPORTED {
        if *source != Source::Repo {
            continue;
        }
        for (at, sign) in signs.iter().enumerate() {
            let root = dir.path().join(format!("{stack}/{at}"));
            fs::create_dir_all(&root).unwrap();
            plant(&root, sign, &mut quiet());
            // A directory is in a clone only through a file in it.
            keep_empty_directories(&root);
            let lines = current_template(stack).unwrap().lines.join("\n");
            fs::write(root.join(".gitignore"), lines).unwrap();
        }
    }
    assert_eq!(hidden(dir.path()), [""; 0]);
}

fn keep_empty_directories(dir: &Path) {
    let entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
    if entries.is_empty() {
        fs::write(dir.join("keep"), "").unwrap();
    }
    for entry in entries {
        if entry.path().is_dir() {
            keep_empty_directories(&entry.path());
        }
    }
}

#[test]
fn a_hint_is_neither_committed_evidence_nor_proposed() {
    let dir = fresh();
    touch(dir.path(), "pubspec.yaml");
    touch(dir.path(), "pom.xml");
    let found = detect_with(dir.path().to_str().unwrap(), &quiet());
    assert_eq!(stacks_of(&found), ["core", "dart", "maven"]);
    assert_eq!(stacks_of(&committed_only(&found)), ["core", "maven"]);
    assert_eq!(proposed(&found), ["core", "maven"]);
    assert_eq!(hints(&found), ["dart"]);
}

#[test]
fn tells_apart_the_stacks_that_share_a_file() {
    /// Files with their text, and the imported stacks they give away.
    type Case = (
        &'static [(&'static str, &'static str)],
        &'static [&'static str],
    );
    let cases: &[Case] = &[
        (&[("_config.yml", "")], &[]),
        (&[("_config.yml", ""), ("_posts/a.md", "")], &["jekyll"]),
        (
            &[
                ("_config.yml", ""),
                ("package.json", "{\"dependencies\": {\"hexo\": \"7\"}}"),
            ],
            &["hexo"],
        ),
        // Named, but not depended on.
        (
            &[(
                "package.json",
                "{\"keywords\": [\"expo\", \"hexo\"], \"hexo\": {}}",
            )],
            &[],
        ),
        (&[("package.json", "{\"require\": {\"hexo\": \"7\"}}")], &[]),
        (
            &[(
                "composer.json",
                "\u{FEFF}{\"require\": {\"craftcms/cms\": \"5\"}}",
            )],
            &["craft-cms"],
        ),
        (&[("Gemfile", "# Migrated away from jekyll")], &["ruby"]),
        (
            &[(
                "template.yaml",
                "# no longer Type: AWS::Serverless::Function",
            )],
            &[],
        ),
        (
            &[("template.yaml", "Transform: 'AWS::Serverless-2016-10-31'")],
            &["sam"],
        ),
        (
            &[
                ("config.toml", "[client]\nbaseURL = \"https://a.test\""),
                ("content/a.md", ""),
            ],
            &[],
        ),
        (&[("Test Cases/a.md", ""), ("fpga/top.prj", "")], &[]),
        (&[("Test Cases/a.md", ""), ("Shop.prj", "")], &["katalon"]),
        (
            &[(
                "package.xml",
                "<buildtool_depend>catkin</buildtool_depend> Filament",
            )],
            &["ros"],
        ),
        // Nested, so some other tool's key.
        (&[("app.yaml", "data:\n  runtime: production")], &[]),
        (&[("config.yaml", "baseURL: https://api.test")], &[]),
        (
            &[
                ("config.yaml", "baseURL: https://a.test"),
                ("content/a.md", ""),
            ],
            &["hugo"],
        ),
        (&[("stack.yaml", "services:\n  web: {}")], &[]),
        (&[("stack.yaml", "resolver: lts-22.0")], &["haskell"]),
        (&[("bsconfig.json", "{\"files\": []}")], &[]),
        (
            &[
                ("bsconfig.json", "{}"),
                (
                    "package.json",
                    "{\"devDependencies\": {\"rescript\": \"10\"}}",
                ),
            ],
            &["rescript"],
        ),
        (&[("policies/root.hcl", "path \"*\" {}")], &[]),
        (&[("root.hcl", "remote_state {")], &["terragrunt"]),
        (&[("catalogs/SCHOTT.agf", "")], &[]),
        (&[("main.c", "")], &["c"]),
        (&[("model.C", "")], &["cpp"]),
        // Two projects side by side are not one.
        (
            &[
                ("ios/App.xcodeproj/project.pbxproj", ""),
                ("ios/App.swift", ""),
                ("models/plot.m", ""),
            ],
            &["swift", "xcode"],
        ),
        (&[("web/app.json", ""), ("perl/SelfLoader.al", "")], &[]),
        (&[("books/Draft.scriv/project.scrivx", "")], &[]),
        (&[("app.yaml", "kind: Deployment")], &[]),
        (&[("app.yaml", "runtime: python312")], &["app-engine"]),
        (
            &[(
                "package.xml",
                "<buildtool_depend>ament_cmake</buildtool_depend>",
            )],
            &["ros2"],
        ),
        (&[("package.xml", "<depend>catkin</depend>")], &["ros"]),
        (&[("box.json", "coldbox")], &["cfml-coldbox"]),
        (&[("box.json", "coldbox boxlang")], &["boxlang-coldbox"]),
        (&[("run.m", "")], &[]),
        (
            &[("App.xcodeproj/project.pbxproj", ""), ("App/main.m", "")],
            &["objective-c", "xcode"],
        ),
        (
            &[("App.xcodeproj/project.pbxproj", ""), ("App/App.swift", "")],
            &["swift", "xcode"],
        ),
        // Visual Studio's is a file, Espresso's a directory.
        (&[("web/web.esproj", "")], &[]),
        (&[("PART.SLDPRT", "")], &["solidworks"]),
        (&[(".dir-locals.el", ""), (".nvim.lua", "")], &[]),
        // Anchored templates would miss a project one level down.
        (&[("web/next.config.mjs", ""), ("site/hugo.toml", "")], &[]),
    ];
    for (files, stacks) in cases {
        let dir = fresh();
        for (file, text) in *files {
            touch(dir.path(), file);
            fs::write(dir.path().join(file), text).unwrap();
        }
        let found: Vec<String> = names(dir.path())
            .into_iter()
            .filter(|s| imported(s).is_some())
            .collect();
        assert_eq!(found, *stacks, "{files:?}");
    }
}

#[test]
fn takes_no_imported_stack_from_docs_tests_or_samples() {
    for skipped in [
        "demo", "demos", "doc", "docs", "example", "sample", "samples", "test", "tests",
    ] {
        let dir = fresh();
        touch(dir.path(), &format!("{skipped}/demo.ipynb"));
        assert_eq!(names(dir.path()), ["core"], "{skipped}");
    }
    let dir = fresh();
    touch(dir.path(), "notebooks/demo.ipynb");
    assert_eq!(names(dir.path()), ["core", "jupyter-notebooks"]);
}

#[test]
fn takes_no_imported_stack_from_a_directory_the_repository_ignores() {
    let dir = fresh();
    touch(dir.path(), "out/pom.xml");
    assert_eq!(names(dir.path()), ["core", "maven"]);
    fs::write(dir.path().join(".gitignore"), "/out/\n").unwrap();
    assert_eq!(names(dir.path()), ["core"]);
}

#[cfg(unix)]
#[test]
fn a_link_is_evidence_of_an_imported_stack_only_where_it_leads_to_a_file() {
    use std::os::unix::fs::symlink;
    let dir = fresh();
    fs::create_dir_all(dir.path().join("assets")).unwrap();
    symlink("assets", dir.path().join("Demo.cabal")).unwrap();
    symlink("missing", dir.path().join("ghost.ipynb")).unwrap();
    assert_eq!(names(dir.path()), ["core"]);
    fs::write(dir.path().join("missing"), "{}").unwrap();
    assert_eq!(names(dir.path()), ["core", "jupyter-notebooks"]);
}

#[test]
fn a_file_too_long_to_read_whole_proves_nothing_missing() {
    let dir = fresh();
    let box_json = dir.path().join("box.json");
    fs::write(&box_json, "coldbox").unwrap();
    assert_eq!(names(dir.path()), ["core", "cfml-coldbox"]);
    fs::write(&box_json, format!("coldbox{}", " ".repeat(1024 * 1024))).unwrap();
    assert_eq!(names(dir.path()), ["core"]);
}

#[test]
fn an_imported_stack_s_marker_is_a_root_file_of_committed_evidence() {
    let dir = fresh();
    for file in ["angular.json", "pom.xml", "firebase.json", "bun.lock/keep"] {
        touch(dir.path(), file);
    }
    let marker = |stack| committed_marker(dir.path().to_str().unwrap(), stack);
    assert_eq!(marker("angular"), Some("angular.json"));
    // Looked for below the root too, which would be a walk.
    assert_eq!(marker("maven"), None);
    // A hint, and a directory.
    assert_eq!(marker("firebase"), None);
    assert_eq!(marker("bun"), None);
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
