//! What each stack imported from github/gitignore is recognised by: one entry
//! per stack, data only. `src/detect.rs` reads the repository and matches it.
//!
//! A stack is left out where no sign can pick it: it has none, or another
//! stack covers the same projects (`UNSIGNED` in `tests/detect.rs` says which).

use crate::detect::Source::{self, Hint, Machine, Repo};

/// One piece of evidence. "Near" is the root or one level below it, without
/// the directories `src/detect.rs` never enters. Where a template's lines are
/// anchored at the root, its signs are too.
#[derive(Debug, Clone, Copy)]
pub enum Sign {
    /// A file at this path from the root.
    Root(&'static str),
    /// A directory at this path from the root.
    RootDir(&'static str),
    /// A file of this name, near.
    Name(&'static str),
    /// A file whose name ends in this, near, in any case: `.sldprt` is as
    /// often `.SLDPRT`. Never a dotfile: `.dir-locals.el` configures an editor.
    Ext(&'static str),
    /// The same at the root only.
    RootExt(&'static str),
    /// The same as `Ext` in exactly this case: `.c` is C, `.C` is C++.
    ExactExt(&'static str),
    /// `<base>.[cm]?[jt]s` at the root.
    Config(&'static str),
    /// A directory of this name, near.
    Dir(&'static str),
    /// A directory whose name ends in this, near: `App.xcodeproj`.
    Bundle(&'static str),
    /// The same at the root only.
    RootBundle(&'static str),
    /// The `package.json` or `composer.json` at this path from the root
    /// depends on this package, for running or for development.
    Depends(&'static str, &'static str),
    /// The same for a manifest of this name, near.
    NearDepends(&'static str, &'static str),
    /// A line of the file at this path from the root starts with this, not
    /// indented: a top-level key.
    Line(&'static str, &'static str),
    /// The same for a file of this name, near.
    NearLine(&'static str, &'static str),
    /// The file at this path from the root contains this text, wherever: a
    /// comment is enough, so a `Repo` entry needs a text only the tool writes.
    Text(&'static str, &'static str),
    /// The same for a file of this name, near.
    NearText(&'static str, &'static str),
    /// The file at this path from the root does not contain this text.
    Lacks(&'static str, &'static str),
    /// `$VISUAL` / `$EDITOR` names this as a whole word.
    Editor(&'static str),
    /// Every one of these, in one project: all in one directory, or spread
    /// below a root that shows one of them itself.
    All(&'static [Sign]),
}

use Sign::{
    All, Bundle, Config, Depends, Dir, Editor, ExactExt, Ext, Lacks, Line, Name, NearDepends,
    NearLine, NearText, Root, RootBundle, RootDir, RootExt, Text,
};

/// The signs of one imported stack; any of them is enough.
pub fn imported(stack: &str) -> Option<(Source, &'static [Sign])> {
    IMPORTED
        .binary_search_by(|(name, _, _)| (*name).cmp(stack))
        .ok()
        .map(|at| (IMPORTED[at].1, IMPORTED[at].2))
}

/// Sorted by stack name; `imported` searches it.
#[rustfmt::skip]
pub static IMPORTED: &[(&str, Source, &[Sign])] = &[
    ("actionscript", Repo, &[Name("asconfig.json"), Ext(".as3proj"), Ext(".mxml"), Ext(".fla")]),
    ("ada", Repo, &[Name("alire.toml"), Ext(".gpr"), Ext(".adb"), Ext(".ads")]),
    // Not every `.agf`: optics software keeps its glass catalogues in them.
    ("adventure-game-studio", Repo, &[Name("Game.agf")]),
    ("agda", Repo, &[Ext(".agda-lib"), Ext(".agda")]),
    // Ignores `.vscode/launch.json`, which AL projects commit.
    ("al", Hint, &[All(&[Name("app.json"), Ext(".al")])]),
    // Ignores `*.yxdb`, the data files macros ship with.
    ("alteryx", Hint, &[Ext(".yxmd"), Ext(".yxmc"), Ext(".yxwz")]),
    ("altium-designer", Repo, &[Ext(".prjpcb")]),
    // Ignores `google-services.json`, which many apps commit.
    ("android", Hint, &[
        Name("AndroidManifest.xml"),
        Text("build.gradle", "com.android."),
        Text("build.gradle.kts", "com.android."),
        Text("app/build.gradle", "com.android."),
        Text("app/build.gradle.kts", "com.android."),
        Text("gradle/libs.versions.toml", "com.android.application"),
        Text("gradle/libs.versions.toml", "com.android.library"),
    ]),
    ("angular", Repo, &[Root("angular.json")]),
    ("anjuta", Machine, &[Ext(".anjuta")]),
    ("ansible", Repo, &[Name("ansible.cfg"), Root("galaxy.yml")]),
    // `app.yaml` alone is as often a Kubernetes manifest.
    ("app-engine", Repo, &[NearLine("app.yaml", "runtime:"), Name("appengine-web.xml")]),
    ("appcelerator-titanium", Repo, &[Name("tiapp.xml")]),
    // Ignores `src/`: makepkg's in a package repository, the code elsewhere.
    ("arch-linux-packages", Hint, &[Name("PKGBUILD")]),
    ("atmel-studio", Repo, &[Ext(".atsln"), Ext(".cproj"), Ext(".asmproj")]),
    ("autoit", Repo, &[Ext(".au3")]),
    ("automation-studio", Repo, &[Ext(".apj")]),
    // Ignores `Makefile`, as often written by hand.
    ("autotools", Hint, &[Root("configure.ac"), Root("Makefile.am")]),
    ("b4x", Repo, &[Ext(".b4a"), Ext(".b4i"), Ext(".b4j"), Ext(".b4r")]),
    // Ignores `Dependencies.toml`, the lock file.
    ("ballerina", Hint, &[Name("Ballerina.toml")]),
    ("bazaar", Machine, &[RootDir(".bzr")]),
    ("bazel", Repo, &[Root("MODULE.bazel"), Root("WORKSPACE"), Root("WORKSPACE.bazel")]),
    ("beef", Repo, &[Name("BeefProj.toml"), Name("BeefSpace.toml")]),
    ("bitrix", Hint, &[RootDir("bitrix")]),
    ("boxlang-coldbox", Hint, &[All(&[Text("box.json", "coldbox"), Text("box.json", "boxlang")])]),
    ("bricxcc", Machine, &[Ext(".nxc"), Ext(".nbc")]),
    ("bun", Repo, &[Root("bun.lock"), Root("bun.lockb"), Root("bunfig.toml")]),
    // Ignores `*.mod*`, a Go module's `go.mod` included, and every library.
    ("c", Hint, &[ExactExt(".c")]),
    // Ignores `config/app.php`, which the skeleton commits since CakePHP 3.
    ("cakephp", Hint, &[Root("bin/cake"), Root("bin/cake.php")]),
    // Ignores every `vendor/`.
    ("calabash", Hint, &[Text("Gemfile", "gem \"calabash"), Text("Gemfile", "gem 'calabash")]),
    ("cdk", Repo, &[Name("cdk.json")]),
    ("cfml-coldbox", Hint, &[All(&[Text("box.json", "coldbox"), Lacks("box.json", "boxlang")])]),
    ("chef-cookbook", Repo, &[
        All(&[Root("metadata.rb"), RootDir("recipes")]),
        All(&[Root("metadata.rb"), Root("Policyfile.rb")]),
        All(&[Root("metadata.rb"), Root("Berksfile")]),
    ]),
    // Ignores `pom.xml`, which a library commits.
    ("clojure", Hint, &[Root("deps.edn")]),
    ("cloud9", Machine, &[Root(".c9"), RootDir(".c9")]),
    // Ignores `Makefile`, as often written by hand.
    ("cmake", Hint, &[Name("CMakeLists.txt")]),
    ("codeigniter", Repo, &[
        Root("spark"),
        All(&[Root("application/config/config.php"), Root("system/core/CodeIgniter.php")]),
    ]),
    ("codekit", Machine, &[Name("config.codekit"), Name("config.codekit3")]),
    ("codesniffer", Repo, &[
        Root("phpcs.xml"), Root("phpcs.xml.dist"), Root(".phpcs.xml"), Root(".phpcs.xml.dist"),
    ]),
    ("common-lisp", Repo, &[Ext(".asd")]),
    ("concrete5", Hint, &[
        RootDir("concrete"), RootDir("public/concrete"),
        Depends("composer.json", "concrete5/core"), Depends("composer.json", "concretecms/core"),
    ]),
    ("coq", Repo, &[Name("_CoqProject"), Name("_RocqProject")]),
    ("cordova", Repo, &[Text("config.xml", "http://cordova.apache.org/ns/")]),
    // Ignores `Makefile`, as often written by hand.
    ("cpp", Hint, &[
        Ext(".cpp"), Ext(".cc"), Ext(".cxx"), Ext(".c++"), ExactExt(".C"),
        Ext(".hpp"), Ext(".hh"), Ext(".hxx"),
    ]),
    ("craft-cms", Repo, &[Depends("composer.json", "craftcms/cms")]),
    ("cuda", Repo, &[Ext(".cu")]),
    ("cursor", Machine, &[RootDir(".cursor"), Root(".cursorrules"), Root(".cursorignore")]),
    ("cvs", Machine, &[RootDir("CVS")]),
    // Ignores `docs/`, dub's output there and hand-written elsewhere.
    ("d", Hint, &[Name("dub.json"), Name("dub.sdl")]),
    // Ignores `*.js` and `pubspec.lock`.
    ("dart", Hint, &[Name("pubspec.yaml")]),
    ("dart-editor", Machine, &[Root(".buildlog")]),
    // Ignores `*.dll` and `*.cfg`, which projects ship.
    ("delphi", Hint, &[Root("boss.json"), Ext(".dproj"), Ext(".dpr"), Ext(".dpk")]),
    ("deno", Repo, &[Name("deno.json"), Name("deno.jsonc"), Root("deno.lock")]),
    ("dm", Repo, &[Ext(".dme")]),
    ("dotnet", Repo, &[
        Ext(".csproj"), Ext(".fsproj"), Ext(".vbproj"),
        Name("Directory.Build.props"), Name("Directory.Packages.props"),
    ]),
    ("dotter", Repo, &[Root(".dotter/global.toml")]),
    ("dreamweaver", Machine, &[Dir("_notes"), Name("dwsync.xml")]),
    ("dropbox", Machine, &[Root(".dropbox"), RootDir(".dropbox.cache")]),
    // Ignores `settings.php`, which a Composer project commits.
    ("drupal", Hint, &[
        Depends("composer.json", "drupal/core-recommended"),
        Depends("composer.json", "drupal/core-composer-scaffold"),
    ]),
    // KiCad's old schematics are `.sch` too.
    ("eagle", Hint, &[All(&[Ext(".brd"), Ext(".sch")])]),
    ("eclipse", Machine, &[Name(".project"), Name(".classpath"), Name(".cproject")]),
    ("eiffelstudio", Repo, &[Ext(".ecf")]),
    // A lone `.el` below the root is a helper for somebody's editor.
    ("elisp", Repo, &[
        Root("Cask"), Root("Eask"), Root("Eldev"), Root("Keg"), RootExt(".el"),
        All(&[RootDir("lisp"), Ext(".el")]),
    ]),
    ("elixir", Repo, &[Root("mix.exs")]),
    ("elm", Repo, &[Name("elm.json")]),
    ("emacs", Machine, &[Editor("emacs"), Editor("emacsclient")]),
    ("ensime", Machine, &[Root(".ensime"), RootDir(".ensime_cache")]),
    ("erlang", Repo, &[Name("rebar.config"), Root("erlang.mk")]),
    // Not `sdkconfig`, which the template ignores.
    ("esp-idf", Repo, &[
        Name("sdkconfig.defaults"), Name("idf_component.yml"),
        Line("CMakeLists.txt", "include($ENV{IDF_PATH}/tools/cmake/project.cmake"),
    ]),
    // A directory: Visual Studio's `.esproj` is a file.
    ("espresso", Machine, &[Bundle(".esproj")]),
    ("exercism", Machine, &[RootDir(".exercism")]),
    ("expo", Repo, &[NearDepends("package.json", "expo")]),
    // Ignores `ext/` and `bootstrap.js`, which many projects commit.
    ("ext-js", Hint, &[RootDir(".sencha")]),
    // Never seen in a real project.
    ("fancy", Hint, &[Ext(".fy")]),
    // Ignores every `*.pdf` and `*.mp3`.
    ("finale", Hint, &[Ext(".musx")]),
    // Ignores `.firebaserc`, which `firebase init` writes to be committed.
    ("firebase", Hint, &[Root("firebase.json")]),
    // Ignores anything called `repo`.
    ("flatpak", Hint, &[Root("flathub.json"), RootDir("build-aux/flatpak"), RootDir("flatpak")]),
    ("flax-engine", Repo, &[Ext(".flaxproj")]),
    ("flex-builder", Machine, &[Root(".flexProperties"), Root(".actionScriptProperties")]),
    // Upstream wrote it for the SDK's own repository; it ignores `*.lock`.
    ("flutter", Hint, &[NearText("pubspec.yaml", "sdk: flutter")]),
    ("force-com", Repo, &[Text("src/package.xml", "soap.sforce.com")]),
    // Ignores `Makefile`, as often written by hand.
    ("fortran", Hint, &[
        Name("fpm.toml"), Ext(".f90"), Ext(".f95"), Ext(".f03"), Ext(".f08"),
    ]),
    ("freecad", Repo, &[Ext(".fcstd")]),
    // Ignores `/docs/`.
    ("fuelphp", Hint, &[All(&[Root("oil"), RootDir("fuel")])]),
    // Ignores every `*.pdf`.
    ("gitbook", Hint, &[Root("book.json"), Root(".gitbook.yaml")]),
    // Ignores `Gemfile.lock`.
    ("github-pages", Hint, &[Text("Gemfile", "github-pages")]),
    ("gleam", Repo, &[Root("gleam.toml")]),
    ("gnome-shell-extension", Repo, &[NearText("metadata.json", "\"shell-version\"")]),
    ("godot", Repo, &[Name("project.godot")]),
    ("grails", Repo, &[RootDir("grails-app")]),
    // `.inp` is an input file to many simulators as well.
    ("gretl", Hint, &[Ext(".inp"), Ext(".gfn")]),
    ("gwt", Repo, &[
        Text("pom.xml", "<groupId>com.google.gwt</groupId>"),
        Text("pom.xml", "<groupId>org.gwtproject</groupId>"),
    ]),
    // Ignores `/types`, TypeChain's or written by hand.
    ("hardhat", Hint, &[Config("hardhat.config.")]),
    // `stack.yaml` alone may be a Docker stack.
    ("haskell", Repo, &[
        Ext(".cabal"), Name("cabal.project"),
        NearLine("stack.yaml", "resolver:"), NearLine("stack.yaml", "snapshot:"),
    ]),
    ("haxe", Repo, &[Ext(".hxml"), Name("haxelib.json")]),
    ("hexo", Repo, &[Depends("package.json", "hexo")]),
    // Ignores a root `Makefile`; `.hip` is a Houdini scene as well.
    ("hip", Hint, &[Ext(".hip")]),
    ("hol", Repo, &[Name("Holmakefile")]),
    // `config.*` with a `baseURL` is any client's configuration.
    ("hugo", Repo, &[
        Root("hugo.toml"), Root("hugo.yaml"), Root("hugo.yml"), Root("hugo.json"),
        RootDir("config/_default"),
        All(&[Line("config.toml", "baseURL"), RootDir("content")]),
        All(&[Line("config.toml", "baseurl"), RootDir("content")]),
        All(&[Line("config.yaml", "baseURL:"), RootDir("content")]),
        All(&[Line("config.yaml", "baseurl:"), RootDir("content")]),
    ]),
    // Ignores every `settings/`.
    ("iar", Hint, &[Ext(".eww"), Ext(".ewp")]),
    ("iar-ewarm", Repo, &[RootDir("EWARM")]),
    ("idris", Repo, &[Ext(".ipkg")]),
    // Ignores `*.pxp`, the experiments themselves.
    ("igor-pro", Hint, &[Ext(".ipf")]),
    ("jdeveloper", Machine, &[Ext(".jws"), Ext(".jpr")]),
    // Ignores every `vendor/`, `assets/vendor/` included.
    // `_config.yml` alone is Hexo's as well.
    ("jekyll", Hint, &[
        Text("Gemfile", "gem \"jekyll"), Text("Gemfile", "gem 'jekyll"),
        All(&[Root("_config.yml"), RootDir("_posts")]),
        All(&[Root("_config.yml"), RootDir("_layouts")]),
        All(&[Root("_config.yml"), RootDir("_includes")]),
    ]),
    // Ignores its own sign.
    ("jenv", Hint, &[Root(".java-version")]),
    ("jigsaw", Repo, &[Depends("composer.json", "tightenco/jigsaw")]),
    // Ignores the whole core, which a repository may have committed.
    ("joomla", Hint, &[RootDir("administrator/components")]),
    // Ignores `Manifest.toml`, the lock file an application commits.
    ("julia", Hint, &[Text("Project.toml", "uuid"), Root("JuliaProject.toml"), Ext(".jl")]),
    ("jupyter-notebooks", Repo, &[Ext(".ipynb")]),
    ("katalon", Repo, &[All(&[RootExt(".prj"), RootDir("Test Cases")])]),
    ("kate", Machine, &[Editor("kate"), Root(".kateproject")]),
    ("kdevelop4", Machine, &[Ext(".kdev4")]),
    // Ignores every `*.csv` and `*.xml`.
    ("kicad", Hint, &[Ext(".kicad_pro"), Ext(".kicad_pcb"), Ext(".kicad_sch")]),
    // The sources sit deeper than detection looks; the build files name it.
    // Ignores every `*.zip` and `*.tar.gz`, test fixtures included.
    ("kotlin", Hint, &[
        Text("build.gradle.kts", "kotlin"), Text("build.gradle", "kotlin"),
        Text("pom.xml", "kotlin-maven-plugin"), Ext(".kt"),
    ]),
    // Ignores `*.llb`, libraries of VIs, and `*.dll`.
    ("labview", Hint, &[Ext(".lvproj"), Ext(".lvlib")]),
    // Ignores every `lib/` and `*.dll`, which projects ship.
    ("lazarus", Hint, &[Ext(".lpi"), Ext(".lpk")]),
    ("lean", Repo, &[Name("lakefile.lean"), Name("lakefile.toml"), Name("lean-toolchain")]),
    ("lefthook", Repo, &[
        Root("lefthook.yml"), Root("lefthook.yaml"), Root("lefthook.toml"), Root("lefthook.json"),
        Root(".lefthook.yml"), Root(".lefthook.yaml"), Root(".lefthook.toml"), Root(".lefthook.json"),
        Root(".config/lefthook.yml"), Root(".config/lefthook.yaml"),
        Root(".config/lefthook.toml"), Root(".config/lefthook.json"),
    ]),
    // Ignores every `pom.xml`.
    ("leiningen", Hint, &[Root("project.clj")]),
    // Ignores `yarn.lock`.
    ("lens-studio", Hint, &[Ext(".lsproj")]),
    ("libreoffice", Machine, &[Ext(".odt"), Ext(".ods"), Ext(".odp"), Ext(".odg")]),
    // Ignores every `*.pdf`.
    ("lilypond", Hint, &[Ext(".ly")]),
    ("logtalk", Repo, &[Ext(".lgt")]),
    // Not every `.lua`: many programs are only scripted in it.
    // Ignores every `*.zip`, `*.dll` and `*.def`.
    ("lua", Hint, &[
        Ext(".rockspec"), Root(".luacheckrc"), Root(".luarc.json"), RootDir("lua"), RootExt(".lua"),
    ]),
    ("luau", Repo, &[Name(".luaurc"), Ext(".luau")]),
    ("lyx", Repo, &[Ext(".lyx")]),
    ("magento", Repo, &[Root("app/Mage.php")]),
    ("magento2", Repo, &[
        Root("bin/magento"),
        Depends("composer.json", "magento/product-community-edition"),
        Depends("composer.json", "magento/product-enterprise-edition"),
    ]),
    // `.m` alone is Objective-C's, Mercury's and Wolfram's as well.
    ("matlab", Repo, &[
        Ext(".mlx"), Ext(".mlapp"), Ext(".slx"), All(&[RootExt(".m"), RootExt(".prj")]),
    ]),
    ("maven", Repo, &[Name("pom.xml")]),
    ("mercurial", Machine, &[RootDir(".hg")]),
    ("mercury", Repo, &[Name("Mercury.options"), Name("Mercury.params")]),
    ("metals", Machine, &[RootDir(".metals"), RootDir(".bloop")]),
    // Ignores every `*.json`, `*.csv` and `*.ini`.
    ("metatrader5", Hint, &[Ext(".mq5")]),
    // Ignores every `settings.json`.
    ("meteor", Hint, &[Root(".meteor/release")]),
    // Ignores `mcc_generated_files/`, which projects commit.
    ("microchip-mplab-x-ide", Hint, &[Bundle(".X")]),
    ("microsoft-office", Machine, &[
        Ext(".docx"), Ext(".xlsx"), Ext(".pptx"), Ext(".doc"), Ext(".xls"), Ext(".ppt"),
    ]),
    ("mise", Repo, &[
        Root("mise.toml"), Root(".mise.toml"), Root("mise/config.toml"), Root(".mise/config.toml"),
        Root(".config/mise.toml"), Root(".config/mise/config.toml"),
    ]),
    // Ignores `*.mat`, simulation results and the tables libraries ship.
    ("modelica", Hint, &[Name("package.mo")]),
    // Ignores every `*.html` and `*.jpg`.
    ("modelsim", Hint, &[Ext(".mpf")]),
    ("momentics", Machine, &[Root("bar-descriptor.xml")]),
    ("monodevelop", Machine, &[Ext(".userprefs"), Ext(".mds")]),
    ("moonbit", Repo, &[Name("moon.mod.json"), Name("moon.mod")]),
    ("move", Repo, &[Name("Move.toml")]),
    ("nanoc", Repo, &[Root("nanoc.yaml")]),
    ("nestjs", Repo, &[Root("nest-cli.json")]),
    ("netbeans", Machine, &[Dir("nbproject")]),
    ("nextjs", Repo, &[Config("next.config.")]),
    ("nikola", Repo, &[All(&[Line("conf.py", "BLOG_TITLE ="), Text("conf.py", "nikola")])]),
    ("nim", Repo, &[Ext(".nimble")]),
    // Usually written by a generator, so it describes the checkout.
    ("ninja", Machine, &[Root("build.ninja")]),
    ("nix", Repo, &[Root("flake.nix"), Root("default.nix"), Root("shell.nix")]),
    // Three templates for one `.obsidian/`; this is the middle one.
    ("notes-and-core-configuration", Hint, &[RootDir(".obsidian")]),
    ("objective-c", Repo, &[All(&[Bundle(".xcodeproj"), Ext(".m")])]),
    ("ocaml", Repo, &[Name("dune-project"), Name("dune-workspace"), Ext(".opam")]),
    // fastlane has an `Appfile` as well.
    ("otto", Hint, &[Root("Appfile")]),
    // Ignores `*.pkrvars.hcl`, committed where it holds no secret.
    ("packer", Hint, &[Ext(".pkr.hcl")]),
    // Ignores a root `Makefile`, as often written by hand.
    ("perl", Hint, &[Root("Makefile.PL"), Root("Build.PL"), Root("cpanfile"), Root("dist.ini")]),
    // Ignores `priv/static/`, where the generator puts committed files.
    ("phoenix", Hint, &[Text("mix.exs", "{:phoenix,")]),
    // Written for the layout before Pimcore 5.
    ("pimcore", Hint, &[Depends("composer.json", "pimcore/pimcore")]),
    ("platformio", Repo, &[Name("platformio.ini")]),
    // Ignores `/lib/`, where Play keeps unmanaged jars, and every `bin/`.
    ("play-framework", Hint, &[Root("conf/routes")]),
    // `.pde` is an Arduino sketch as well.
    ("processing", Hint, &[Ext(".pde")]),
    ("psoc-creator", Repo, &[Ext(".cywrk"), Ext(".cyprj")]),
    // Ignores `Gemfile.lock` and `spec/fixtures/`.
    ("puppet", Hint, &[All(&[Root("metadata.json"), RootDir("manifests")]), Root("Puppetfile")]),
    ("purescript", Repo, &[Name("spago.yaml"), Name("spago.dhall")]),
    ("putty", Machine, &[Ext(".ppk")]),
    // Ignores anything called `api` or `cache`.
    ("qooxdoo", Hint, &[Text("compile.json", "qx."), Text("Manifest.json", "qooxdoo")]),
    // Not `.pro`, which IDL, Prolog and ProGuard use as well.
    // Ignores `Makefile`, as often written by hand.
    ("qt", Hint, &[
        Ext(".qrc"), Ext(".qml"), Ext(".qbs"),
        Text("CMakeLists.txt", "Qt5"), Text("CMakeLists.txt", "Qt6"),
    ]),
    // Ignores `docs/`.
    ("r", Hint, &[All(&[Text("DESCRIPTION", "Package:"), Root("NAMESPACE")]), Ext(".rproj")]),
    ("racket", Repo, &[Name("info.rkt"), Ext(".rkt")]),
    // Ignores `.rspec`.
    ("rails", Hint, &[All(&[Root("config/application.rb"), Text("Gemfile", "rails")])]),
    ("raku", Repo, &[Root("META6.json")]),
    // Ignores `*.red`, the sources themselves.
    ("red", Hint, &[Ext(".red"), Ext(".reds")]),
    ("redcar", Machine, &[RootDir(".redcar")]),
    ("renpy", Repo, &[Ext(".rpy")]),
    // `bsconfig.json` is BrighterScript's as well.
    ("rescript", Repo, &[
        Root("rescript.json"),
        All(&[Root("bsconfig.json"), Depends("package.json", "rescript")]),
        All(&[Root("bsconfig.json"), Depends("package.json", "bs-platform")]),
    ]),
    // Ignores every `bin/` and `lib/`.
    ("ros", Hint, &[NearText("package.xml", ">catkin<")]),
    // Ignores `COLCON_IGNORE`, which keeps a directory out of the build.
    ("ros2", Hint, &[NearText("package.xml", ">ament_")]),
    ("ruby", Repo, &[Root("Gemfile"), Root("gems.rb"), RootExt(".gemspec")]),
    ("salesforce", Repo, &[Root("sfdx-project.json")]),
    ("sam", Repo, &[
        Root("samconfig.toml"),
        All(&[Line("template.yaml", "Transform:"), Text("template.yaml", "AWS::Serverless-")]),
        All(&[Line("template.yml", "Transform:"), Text("template.yml", "AWS::Serverless-")]),
    ]),
    // Ignores `*.css.map`, which a library ships in its `dist/`.
    ("sass", Hint, &[Ext(".scss"), Ext(".sass")]),
    ("sbt", Repo, &[Root("build.sbt"), Root("project/build.properties")]),
    ("scala", Repo, &[
        Root("build.sbt"), Root("build.sc"), Root("build.mill"), Root("project.scala"), Ext(".scala"),
    ]),
    // `.scm` is a tree-sitter query as well.
    ("scheme", Hint, &[Ext(".scm"), Ext(".sld"), Ext(".sls")]),
    ("scons", Repo, &[Name("SConstruct")]),
    ("scrivener", Repo, &[RootBundle(".scriv")]),
    ("sketchup", Repo, &[Ext(".skp")]),
    ("slickedit", Machine, &[Ext(".vpw"), Ext(".vpj")]),
    // Ignores `*.snap`, which Jest and insta snapshots are called too.
    ("snap", Hint, &[Root("snapcraft.yaml"), Root("snap/snapcraft.yaml")]),
    // Written for Remix, not for every Solidity project.
    ("solidity-remix", Hint, &[Ext(".sol")]),
    ("solidworks", Repo, &[Ext(".sldprt"), Ext(".sldasm"), Ext(".slddrw")]),
    ("spfx", Repo, &[Text(".yo-rc.json", "@microsoft/generator-sharepoint")]),
    ("splunk", Repo, &[Root("default/app.conf")]),
    // Ignores `*.publish.xml`, the shared deployment profiles.
    ("ssdt-sqlproj", Hint, &[Ext(".sqlproj")]),
    // `.do` is a ModelSim script as well, and the template ignores `*.dta`.
    ("stata", Hint, &[Ext(".do"), Ext(".ado")]),
    // Ignores `*.a`, as which ST ships its middleware.
    ("stm32cubeide", Hint, &[Ext(".ioc")]),
    // Ignores `package-lock.json` and every `*.csv`.
    ("strapi", Hint, &[NearDepends("package.json", "@strapi/strapi")]),
    ("sublime-text", Machine, &[Editor("subl"), Editor("sublime_text"), Ext(".sublime-project")]),
    ("svn", Machine, &[RootDir(".svn")]),
    ("swift", Repo, &[Name("Package.swift"), All(&[Bundle(".xcodeproj"), Ext(".swift")])]),
    // Ignores `bin/*` but `bin/console`.
    ("symfony", Hint, &[Root("symfony.lock"), Depends("composer.json", "symfony/framework-bundle")]),
    ("syncthing", Machine, &[RootDir(".stfolder"), Root(".stignore")]),
    // `root.hcl` is any HCL file's name.
    ("terragrunt", Repo, &[
        Name("terragrunt.hcl"), NearLine("root.hcl", "remote_state"), NearLine("root.hcl", "generate "),
    ]),
    ("testcomplete", Repo, &[Ext(".pjs")]),
    ("tex", Repo, &[Ext(".tex")]),
    ("textmate", Machine, &[Editor("mate"), Ext(".tmproj"), Root(".tm_properties")]),
    ("thinkphp", Repo, &[
        Depends("composer.json", "topthink/framework"), Depends("composer.json", "topthink/think"),
    ]),
    ("toit", Repo, &[Ext(".toit")]),
    ("tortoisegit", Machine, &[Root(".tgitconfig")]),
    ("touchdesigner", Repo, &[Ext(".toe")]),
    ("twincat3", Repo, &[Ext(".tsproj"), Ext(".tspproj")]),
    // Ignores a root `index.php` and `.htaccess`.
    ("typo3", Hint, &[Depends("composer.json", "typo3/cms-core"), RootDir("typo3conf")]),
    // Ignores `.objects/`, the object repository.
    ("uipath", Hint, &[Text("project.json", "\"UiPath.System.Activities\"")]),
    ("umbraco", Hint, &[Dir("umbraco"), Dir("Umbraco")]),
    // Every Unity project commits it, and the template's paths are anchored
    // at the project root.
    ("unity", Repo, &[Root("ProjectSettings/ProjectVersion.txt")]),
    ("unreal-engine", Repo, &[Ext(".uproject"), Ext(".uplugin")]),
    ("uvision", Repo, &[Ext(".uvprojx"), Ext(".uvproj"), Ext(".uvmpw")]),
    ("v", Repo, &[Name("v.mod")]),
    ("vagrant", Repo, &[Name("Vagrantfile")]),
    // Ignores `*.meta`, half of a Unity project, and every `packages/*`.
    ("visual-studio", Hint, &[Ext(".sln"), Ext(".slnx"), Ext(".vcxproj")]),
    // Ignores every `test/`.
    ("vue", Hint, &[Config("vue.config.")]),
    ("vvvv", Repo, &[Ext(".v4p")]),
    ("waf", Repo, &[Root("wscript")]),
    // Ignores the whole core, which a repository may have committed.
    ("wordpress", Hint, &[RootDir("wp-content")]),
    ("xcode", Repo, &[Bundle(".xcodeproj"), Bundle(".xcworkspace")]),
    // Ignores every `*.js`, `*.zip` and `*.rst`.
    ("xilinx", Hint, &[Ext(".xpr")]),
    // Ignores `*.ngc`, as which generated cores are committed.
    ("xilinx-ise", Hint, &[Ext(".xise")]),
    ("xojo", Repo, &[Ext(".xojo_project")]),
    ("yeoman", Repo, &[Root(".yo-rc.json")]),
    // The template is Yii 1's; Yii 2 has no `protected/`.
    ("yii", Repo, &[Root("protected/yiic"), Root("protected/yiic.php")]),
    ("zed", Machine, &[Editor("zed"), Editor("zeditor"), RootDir(".zed")]),
    // Ignores `ext/config*`, where `config.m4` is committed.
    ("zephir", Hint, &[All(&[Root("config.json"), Ext(".zep")])]),
    ("zig", Repo, &[Name("build.zig"), Name("build.zig.zon")]),
];
