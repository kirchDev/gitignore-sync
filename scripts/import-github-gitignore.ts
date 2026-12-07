#!/usr/bin/env node

/**
 * Imports github/gitignore as stacks (ADR-0015).
 *
 *   node scripts/import-github-gitignore.ts <path to a github/gitignore clone>
 *
 * Run it as `pnpm templates:import <clone>`, with the clone checked out at
 * the commit to pin. It writes two things, and neither is ever edited by
 * hand:
 *
 *   - `templates/github/` — the clone's templates byte for byte, its CC0
 *     licence, and `SOURCE.md` naming the repository and the commit.
 *   - `templates/imported.json` — what the binary embeds: every imported
 *     stack with every version it has ever shipped.
 *
 * A template whose lines changed since the last import gets a new version;
 * every earlier version stays (ADR-0005). A template that disappeared
 * upstream keeps its versions too, because files out there still name them.
 *
 * What is imported of a template is its pattern lines, as written: comments
 * and blank lines stay in the copy, the lines on `BALLAST` stay out, and a
 * line repeated within one template is kept once. Trailing spaces git itself
 * ignores are dropped, so a line renders as git reads it.
 */

import { execFileSync } from 'node:child_process';
import {
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  symlinkSync,
  writeFileSync
} from 'node:fs';
import { dirname, join, posix } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const COPY = join(root, 'templates/github');
const DATA = join(root, 'templates/imported.json');
const REPOSITORY = 'https://github.com/github/gitignore';

/**
 * Lines never imported, whichever template carries them. Generic patterns
 * belong to the project's own rules or to the stack of the tool that writes
 * them, and the rest are files meant to be committed or a reach-around of a
 * rule our own stacks keep.
 */
const BALLAST: Record<string, string> = {
  '*.log': 'generic: every tool writes logs; `node` and the free zone carry it',
  '**/*.log': 'the same generic logs as `*.log`, spelled for every depth',
  '*.bak': 'generic backup suffix, not any one tool’s output',
  '*.tmp': 'generic temporary suffix, not any one tool’s output',
  '*.jar': 'the Gradle and Maven wrapper jars are committed',
  '.mvn/wrapper/maven-wrapper.jar':
    'the same wrapper jar as under `*.jar`, named',
  '/[Aa]ssets/AddressableAssetsData/*/addressables_content_state.bin':
    'meant to be committed: Unity needs it to update a released player',
  '/.config':
    'setup.rb’s file in `ruby`; today the directory of mise, lefthook and others',
  'composer.lock':
    'a project decision: a library ignores it, an app commits it',
  '/composer.lock': 'the same project decision as `composer.lock`, anchored',
  '/web/composer.lock':
    'the same project decision as `composer.lock`, for a `web/` docroot',
  '.terraform.lock.hcl': 'meant to be committed',
  'Chart.lock': 'meant to be committed',
  '*.py[cod]': 'CPython writes bytecode into `__pycache__/` since 3.2',
  '.vscode': 'a bare editor directory disables the `vscode` stack’s exceptions',
  '.vscode/':
    'a bare editor directory disables the `vscode` stack’s exceptions',
  '.idea': 'a bare editor directory leaves no room for `!` exceptions',
  '.idea/': 'a bare editor directory leaves no room for `!` exceptions'
};

/**
 * The only `.vscode/` files a `!` line may re-include: the ones the estate
 * tracks, as the `vscode` stack does. Any other exception would hand a
 * repository its editor's machine files.
 */
const VSCODE_SHARED = new Set(['extensions.json', 'settings.json', 'mcp.json']);

/**
 * `table`'s own entry for `key`. Never `in` or a bare index: those also find
 * what every object inherits, so a rule spelled `constructor` would match.
 */
function own<T>(table: Record<string, T>, key: string): T | undefined {
  return Object.hasOwn(table, key) ? table[key] : undefined;
}

/** Why `line` is never imported, or `undefined` when it is. */
function ballast(line: string): string | undefined {
  const reason = own(BALLAST, line);
  if (reason !== undefined) return reason;
  const vscode = /^!(?:\/|\*\*\/)?\.vscode\/(.+)$/.exec(line);
  if (vscode && !VSCODE_SHARED.has(vscode[1] ?? '')) {
    return '`.vscode/` exceptions are limited to the files the estate tracks';
  }
  return undefined;
}

/** Templates never imported, by path without `.gitignore`. */
const EXCLUDED: Record<string, string> = {
  Java: 'what a JVM repository ignores follows its build tool: `gradle`, `maven`'
};

/**
 * Templates for a stack we already ship. Ours keeps its name and its
 * template, and the upstream one is not imported. Any other template whose
 * name one of ours holds is a different stack, and is qualified instead.
 */
const OURS: Record<string, string> = {
  Composer: 'php',
  'Global/Agents': 'agents',
  'Global/JetBrains': 'intellij',
  'Global/Linux': 'linux',
  'Global/Vim': 'vim',
  'Global/VisualStudioCode': 'vscode',
  'Global/Windows': 'windows',
  'Global/macOS': 'macos',
  Go: 'go',
  Gradle: 'gradle',
  Laravel: 'laravel',
  Node: 'node',
  Python: 'python',
  Rust: 'rust',
  Terraform: 'tofu',
  'community/OpenTofu': 'tofu',
  'community/Tauri': 'tauri'
};

/** The stacks this binary curates itself, from `src/templates.rs`. */
export function curatedStacks(): Set<string> {
  const source = readFileSync(join(root, 'src/templates.rs'), 'utf8');
  return new Set(
    [...source.matchAll(/^ {4}\(\s*"([a-z0-9-]+)",/gm)].map((m) => m[1] ?? '')
  );
}

const FAMILIES = [
  'language',
  'framework',
  'game engine',
  'build tool',
  'editor and IDE',
  'tool',
  'application',
  'operating system'
] as const;
type Family = (typeof FAMILIES)[number];

/** What `edit` groups a stack under. A new upstream template needs a line. */
const FAMILY: Record<string, Family> = {
  Actionscript: 'language',
  Ada: 'language',
  AdventureGameStudio: 'game engine',
  Agda: 'language',
  Android: 'framework',
  Angular: 'framework',
  AppEngine: 'framework',
  AppceleratorTitanium: 'framework',
  ArchLinuxPackages: 'tool',
  Autotools: 'build tool',
  Ballerina: 'language',
  'C++': 'language',
  C: 'language',
  CFWheels: 'framework',
  CMake: 'build tool',
  CUDA: 'language',
  CakePHP: 'framework',
  ChefCookbook: 'tool',
  Clojure: 'language',
  CodeIgniter: 'framework',
  CommonLisp: 'language',
  Concrete5: 'framework',
  Coq: 'language',
  CraftCMS: 'framework',
  D: 'language',
  DM: 'language',
  Dart: 'language',
  Delphi: 'language',
  Deno: 'language',
  Dotnet: 'language',
  Drupal: 'framework',
  EPiServer: 'framework',
  Eagle: 'application',
  Elisp: 'language',
  Elixir: 'language',
  Elm: 'language',
  Erlang: 'language',
  ExpressionEngine: 'framework',
  ExtJs: 'framework',
  Fancy: 'language',
  Finale: 'application',
  Firebase: 'tool',
  FlaxEngine: 'game engine',
  Flutter: 'framework',
  ForceDotCom: 'framework',
  Fortran: 'language',
  FuelPHP: 'framework',
  GWT: 'framework',
  Gcov: 'tool',
  GitBook: 'tool',
  GitHubPages: 'tool',
  Gleam: 'language',
  'Global/AL': 'language',
  'Global/Anjuta': 'editor and IDE',
  'Global/Ansible': 'tool',
  'Global/Archives': 'tool',
  'Global/Backup': 'tool',
  'Global/Bazaar': 'tool',
  'Global/BricxCC': 'editor and IDE',
  'Global/CVS': 'tool',
  'Global/Calabash': 'tool',
  'Global/Cloud9': 'editor and IDE',
  'Global/CodeKit': 'tool',
  'Global/Cursor': 'editor and IDE',
  'Global/DartEditor': 'editor and IDE',
  'Global/Diff': 'tool',
  'Global/Dreamweaver': 'editor and IDE',
  'Global/Dropbox': 'tool',
  'Global/Eclipse': 'editor and IDE',
  'Global/EiffelStudio': 'editor and IDE',
  'Global/Emacs': 'editor and IDE',
  'Global/Ensime': 'editor and IDE',
  'Global/Espresso': 'editor and IDE',
  'Global/FlexBuilder': 'editor and IDE',
  'Global/GPG': 'tool',
  'Global/Images': 'tool',
  'Global/JDeveloper': 'editor and IDE',
  'Global/JEnv': 'tool',
  'Global/KDevelop4': 'editor and IDE',
  'Global/Kate': 'editor and IDE',
  'Global/Lazarus': 'editor and IDE',
  'Global/Lefthook': 'tool',
  'Global/LibreOffice': 'application',
  'Global/LyX': 'application',
  'Global/MATLAB': 'language',
  'Global/Mercurial': 'tool',
  'Global/Metals': 'editor and IDE',
  'Global/MicrosoftOffice': 'application',
  'Global/Momentics': 'editor and IDE',
  'Global/MonoDevelop': 'editor and IDE',
  'Global/NetBeans': 'editor and IDE',
  'Global/Ninja': 'build tool',
  'Global/NotepadPP': 'editor and IDE',
  'Global/Octave': 'language',
  'Global/OhMyOpenAgent': 'tool',
  'Global/Otto': 'tool',
  'Global/PSoCCreator': 'editor and IDE',
  'Global/Patch': 'tool',
  'Global/PlatformIO': 'build tool',
  'Global/PuTTY': 'tool',
  'Global/Redcar': 'editor and IDE',
  'Global/Redis': 'tool',
  'Global/SBT': 'build tool',
  'Global/STM32CubeIDE': 'editor and IDE',
  'Global/SVN': 'tool',
  'Global/SlickEdit': 'editor and IDE',
  'Global/Stata': 'application',
  'Global/SublimeText': 'editor and IDE',
  'Global/Syncthing': 'tool',
  'Global/SynopsysVCS': 'application',
  'Global/Tags': 'tool',
  'Global/TextMate': 'editor and IDE',
  'Global/TortoiseGit': 'tool',
  'Global/Vagrant': 'tool',
  'Global/VirtualEnv': 'tool',
  'Global/Virtuoso': 'application',
  'Global/WebMethods': 'tool',
  'Global/Xcode': 'editor and IDE',
  'Global/XilinxISE': 'application',
  'Global/Zed': 'editor and IDE',
  'Global/mise': 'tool',
  Godot: 'game engine',
  Grails: 'framework',
  HIP: 'language',
  Haskell: 'language',
  Haxe: 'language',
  IAR: 'editor and IDE',
  IGORPro: 'application',
  Idris: 'language',
  JBoss: 'framework',
  JENKINS_HOME: 'tool',
  Jekyll: 'framework',
  Joomla: 'framework',
  Julia: 'language',
  Katalon: 'tool',
  KiCad: 'application',
  Kohana: 'framework',
  Kotlin: 'language',
  LabVIEW: 'application',
  LangChain: 'framework',
  Lasal: 'editor and IDE',
  Lean: 'language',
  Leiningen: 'build tool',
  LemonStand: 'framework',
  Lilypond: 'application',
  Lithium: 'framework',
  Lua: 'language',
  Luau: 'language',
  Magento: 'framework',
  Maven: 'build tool',
  Mercury: 'language',
  MetaProgrammingSystem: 'editor and IDE',
  ModelSim: 'application',
  Modelica: 'language',
  MoonBit: 'language',
  Nanoc: 'framework',
  Nestjs: 'framework',
  Nextjs: 'framework',
  Nim: 'language',
  Nix: 'tool',
  OCaml: 'language',
  'Objective-C': 'language',
  Opa: 'language',
  OpenCart: 'framework',
  OracleForms: 'application',
  Packer: 'tool',
  Perl: 'language',
  Phalcon: 'framework',
  PlayFramework: 'framework',
  Plone: 'framework',
  Prestashop: 'framework',
  Processing: 'language',
  PureScript: 'language',
  Qooxdoo: 'framework',
  Qt: 'framework',
  R: 'language',
  ROS: 'framework',
  Racket: 'language',
  Rails: 'framework',
  Raku: 'language',
  ReScript: 'language',
  RhodesRhomobile: 'framework',
  Ruby: 'language',
  Rux: 'language',
  SCons: 'build tool',
  'SSDT-sqlproj': 'editor and IDE',
  Salesforce: 'framework',
  Sass: 'language',
  Scala: 'language',
  Scheme: 'language',
  Scrivener: 'application',
  Sdcc: 'language',
  SeamGen: 'framework',
  SketchUp: 'application',
  Smalltalk: 'language',
  SolidWorks: 'application',
  'Solidity-Remix': 'editor and IDE',
  Stella: 'application',
  SugarCRM: 'framework',
  Swift: 'language',
  Symfony: 'framework',
  SymphonyCMS: 'framework',
  TeX: 'language',
  TestComplete: 'tool',
  Textpattern: 'framework',
  TouchDesigner: 'application',
  TurboGears2: 'framework',
  TwinCAT3: 'editor and IDE',
  Typo3: 'framework',
  Unity: 'game engine',
  UnrealEngine: 'game engine',
  VBA: 'language',
  VVVV: 'application',
  VisualStudio: 'editor and IDE',
  Waf: 'build tool',
  WordPress: 'framework',
  Xojo: 'language',
  Yeoman: 'tool',
  Yii: 'framework',
  ZendFramework: 'framework',
  Zephir: 'language',
  Zig: 'language',
  bun: 'language',
  'community/AWS/CDK': 'tool',
  'community/AWS/SAM': 'tool',
  'community/Alteryx': 'application',
  'community/AltiumDesigner': 'application',
  'community/AutoIt': 'language',
  'community/AutomationStudio': 'editor and IDE',
  'community/B4X': 'language',
  'community/Bazel': 'build tool',
  'community/Beef': 'language',
  'community/BoxLang/ColdBox': 'framework',
  'community/CFML/ColdBox': 'framework',
  'community/DotNet/InforCMS': 'framework',
  'community/DotNet/Kentico': 'framework',
  'community/DotNet/Umbraco': 'framework',
  'community/DotNet/core': 'language',
  'community/Dotter': 'tool',
  'community/Elixir/Phoenix': 'framework',
  'community/Exercism': 'tool',
  'community/FreeCAD': 'application',
  'community/GNOME/GNOMEShellExtension': 'framework',
  'community/Golang/Go.AllowList': 'language',
  'community/Golang/Hugo': 'framework',
  'community/Gretl': 'application',
  'community/HOL': 'language',
  'community/Hexo': 'framework',
  'community/Java/JBoss4': 'framework',
  'community/Java/JBoss6': 'framework',
  'community/JavaScript/Cordova': 'framework',
  'community/JavaScript/Expo': 'framework',
  'community/JavaScript/Hardhat': 'framework',
  'community/JavaScript/Meteor': 'framework',
  'community/JavaScript/NWjs': 'framework',
  'community/JavaScript/Vue': 'framework',
  'community/LensStudio': 'application',
  'community/Linux/Flatpak': 'tool',
  'community/Linux/Snap': 'tool',
  'community/Logtalk': 'language',
  'community/MetaTrader5': 'application',
  'community/Move': 'language',
  'community/NasaSpecsIntact': 'application',
  'community/Obsidian/NotesAndCoreConfiguration': 'application',
  'community/Obsidian/NotesAndExtendedConfiguration': 'application',
  'community/Obsidian/NotesOnly': 'application',
  'community/OpenSSL': 'tool',
  'community/PHP/Bitrix': 'framework',
  'community/PHP/CodeSniffer': 'tool',
  'community/PHP/Drupal7': 'framework',
  'community/PHP/Jigsaw': 'framework',
  'community/PHP/Magento1': 'framework',
  'community/PHP/Magento2': 'framework',
  'community/PHP/Pimcore': 'framework',
  'community/PHP/ThinkPHP': 'framework',
  'community/Puppet': 'tool',
  'community/Python/JupyterNotebooks': 'tool',
  'community/Python/Nikola': 'framework',
  'community/Python/RenPy': 'game engine',
  'community/ROS2': 'framework',
  'community/Racket': 'language',
  'community/Red': 'language',
  'community/SPFx': 'framework',
  'community/Splunk': 'application',
  'community/Strapi': 'framework',
  'community/Terragrunt': 'tool',
  'community/Toit': 'language',
  'community/UTAU': 'application',
  'community/UiPath': 'application',
  'community/V': 'language',
  'community/Xilinx': 'application',
  'community/embedded/AtmelStudio': 'editor and IDE',
  'community/embedded/IAR_EWARM': 'editor and IDE',
  'community/embedded/Microchip_MPLAB_X_IDE': 'editor and IDE',
  'community/embedded/esp-idf': 'framework',
  'community/embedded/uVision': 'editor and IDE',
  'community/libogc': 'framework',
  'ecu.test': 'tool'
};

/**
 * A name spelled the way its project spells itself, where splitting at the
 * capitals would cut a brand in two (`WordPress` is one word, not
 * `word-press`) or glue an acronym to the next word (`GNOMEShell`). Keyed by
 * path segment, so a parent directory that qualifies a name is spelled the
 * same way (`DotNet/core` → `dotnet-core`). Genuine multi-word names
 * (`UnrealEngine`, `VisualStudio`) need no entry. The import fails on an
 * entry no imported path uses.
 */
const NAMES: Record<string, string> = {
  AutoIt: 'autoit',
  BoxLang: 'boxlang',
  BricxCC: 'bricxcc',
  CakePHP: 'cakephp',
  CodeIgniter: 'codeigniter',
  CodeKit: 'codekit',
  CodeSniffer: 'codesniffer',
  ColdBox: 'coldbox',
  DotNet: 'dotnet',
  EiffelStudio: 'eiffelstudio',
  EPiServer: 'episerver',
  ExpressionEngine: 'expressionengine',
  ForceDotCom: 'force-com',
  FreeCAD: 'freecad',
  FuelPHP: 'fuelphp',
  GitBook: 'gitbook',
  GitHubPages: 'github-pages',
  GNOMEShellExtension: 'gnome-shell-extension',
  IGORPro: 'igor-pro',
  // The template's own header names Infor CRM; the file says CMS.
  InforCMS: 'infor-crm',
  KiCad: 'kicad',
  LabVIEW: 'labview',
  LangChain: 'langchain',
  LemonStand: 'lemonstand',
  LibreOffice: 'libreoffice',
  LyX: 'lyx',
  MetaTrader5: 'metatrader5',
  ModelSim: 'modelsim',
  MonoDevelop: 'monodevelop',
  MoonBit: 'moonbit',
  NasaSpecsIntact: 'nasa-specsintact',
  NetBeans: 'netbeans',
  NotepadPP: 'notepadpp',
  OhMyOpenAgent: 'oh-my-openagent',
  OpenCart: 'opencart',
  OpenSSL: 'openssl',
  PlatformIO: 'platformio',
  PSoCCreator: 'psoc-creator',
  PuTTY: 'putty',
  PureScript: 'purescript',
  ReScript: 'rescript',
  RenPy: 'renpy',
  SketchUp: 'sketchup',
  SlickEdit: 'slickedit',
  SolidWorks: 'solidworks',
  STM32CubeIDE: 'stm32cubeide',
  SugarCRM: 'sugarcrm',
  TestComplete: 'testcomplete',
  TeX: 'tex',
  TextMate: 'textmate',
  ThinkPHP: 'thinkphp',
  TortoiseGit: 'tortoisegit',
  TouchDesigner: 'touchdesigner',
  TurboGears2: 'turbogears2',
  TwinCAT3: 'twincat3',
  UiPath: 'uipath',
  uVision: 'uvision',
  VirtualEnv: 'virtualenv',
  WebMethods: 'webmethods',
  WordPress: 'wordpress'
};

/**
 * Lowercase kebab-case of a name, symbols spelled out: `C++` → `cpp`,
 * `UnrealEngine` → `unreal-engine`, `CMake` → `cmake`. Only a lowercase
 * letter followed by a capital starts a new word, so an acronym stays whole;
 * a brand in `NAMES` keeps its own spelling.
 */
function kebab(name: string): string {
  const spelled = own(NAMES, name);
  if (spelled !== undefined) return spelled;
  return name
    .replaceAll('++', 'pp')
    .replaceAll('#', 'sharp')
    .replaceAll(/([a-z])([A-Z])/g, '$1-$2')
    .replaceAll(/[^A-Za-z0-9]+/g, '-')
    .replaceAll(/^-+|-+$/g, '')
    .toLowerCase();
}

type Version = { version: number; commit: string; lines: string[] };
type Stack = {
  stack: string;
  path: string;
  family: Family;
  versions: Version[];
};
type Data = {
  repository: string;
  commit: string;
  date: string;
  stacks: Stack[];
};

type Entry = { mode: string; object: string };
type Tree = {
  entries: Map<string, Entry>;
  bytes: (path: string) => Buffer;
  resolve: (path: string) => string;
};

const LINK = '120000';

/**
 * The pinned commit's files as git stores them, never as the checkout shows
 * them: `core.autocrlf` or a local edit would otherwise reach the copy.
 */
function pinned(clone: string): Tree {
  const git = (...args: string[]) =>
    execFileSync('git', ['-C', clone, ...args], { maxBuffer: 1 << 26 });
  const entries = new Map<string, Entry>();
  for (const record of git('ls-tree', '-r', '-z', 'HEAD')
    .toString('utf8')
    .split('\0')) {
    const tab = record.indexOf('\t');
    if (tab === -1) continue;
    const [mode = '', , object = ''] = record.slice(0, tab).split(' ');
    entries.set(record.slice(tab + 1), { mode, object });
  }
  const bytes = (path: string): Buffer => {
    const entry = entries.get(path);
    if (!entry) throw new Error(`${path} is not in the pinned tree`);
    return git('cat-file', 'blob', entry.object);
  };
  // A link's blob is its target, relative to the link's own directory.
  const resolve = (path: string, hops = 0): string => {
    if (entries.get(path)?.mode !== LINK) return path;
    if (hops > 8) throw new Error(`${path} links in a loop`);
    const target = bytes(path).toString('utf8');
    return resolve(posix.join(posix.dirname(path), target), hops + 1);
  };
  return { entries, bytes, resolve };
}

/** The templates in the tree, outside any dot directory. */
function templates(tree: Tree): string[] {
  return [...tree.entries.keys()]
    .filter(
      (p) =>
        p.endsWith('.gitignore') &&
        !p.split('/').some((segment) => segment.startsWith('.'))
    )
    .toSorted();
}

/**
 * The pattern lines of one template, as git reads them. A repeated line is
 * kept at its last place: git takes the last pattern that matches, so an
 * earlier copy decides nothing, while the later one may undo a `!` between.
 */
function patterns(text: string): string[] {
  const lines: string[] = [];
  for (const raw of text.split('\n')) {
    // git drops trailing spaces unless the last one is escaped.
    const line = raw.replace(/\r$/, '').replace(/(?<!\\) +$/, '');
    if (line === '' || line.startsWith('#') || ballast(line)) continue;
    lines.push(line);
  }
  return lines.filter((line, i) => lines.indexOf(line, i + 1) === -1);
}

/** The last `segments` path segments of a template, kebab-cased. */
function qualified(path: string, segments: number): string | undefined {
  const parts = path.replace(/\.gitignore$/, '').split('/');
  if (segments > parts.length) return undefined;
  return parts.slice(-segments).map(kebab).join('-');
}

/**
 * The stack names, unique. A path that shipped keeps its name. A new one
 * takes the kebab-case of its file name unless a curated stack, a name that
 * ever shipped (a retired path's included) or another new template holds it;
 * then it is qualified with its parent directory — the deeper template first,
 * both on a tie — and with the next one up while that is taken too.
 */
export function names(
  paths: string[],
  curated: Set<string>,
  shipped: Map<string, string>
): Map<string, string> {
  const named = new Map<string, string>();
  const reserved = new Set([...curated, ...shipped.values()]);
  const level = new Map<string, number>();
  for (const path of paths) {
    const kept = shipped.get(path);
    if (kept) named.set(path, kept);
    else level.set(path, 1);
  }
  for (;;) {
    const fresh = new Map<string, string[]>();
    for (const [path, segments] of level) {
      const name = qualified(path, segments);
      if (!name) throw new Error(`no free name for ${path}`);
      fresh.set(name, [...(fresh.get(name) ?? []), path]);
    }
    const clash = [...fresh].find(
      ([name, held]) => held.length > 1 || reserved.has(name)
    );
    if (!clash) {
      for (const [name, [path]] of fresh) named.set(path ?? '', name);
      break;
    }
    const [name, held] = clash;
    const depth = (p: string) => p.split('/').length;
    const shallowest = Math.min(...held.map(depth));
    const qualify = reserved.has(name)
      ? held
      : held.filter(
          (p) =>
            depth(p) > shallowest || held.every((q) => depth(q) === shallowest)
        );
    for (const path of qualify) level.set(path, (level.get(path) ?? 1) + 1);
  }
  const owners = new Map<string, Set<string>>();
  for (const [path, name] of [...named, ...shipped]) {
    owners.set(name, (owners.get(name) ?? new Set()).add(path));
  }
  const twice = [...owners].filter(([, held]) => held.size > 1);
  // A retired path's name counts too: it is still in files out there.
  const ours = [...owners.keys()].filter((n) => curated.has(n));
  if (twice.length > 0 || ours.length > 0) {
    throw new Error(
      `stack names are not unique: ${[...twice.map(([n]) => n), ...ours].join(', ')}`
    );
  }
  return named;
}

/** Where an import writes, and the stacks it must leave to us. */
export type Target = { copy: string; data: string; curated: Set<string> };

/**
 * Imports the commit `clone` has checked out into `target`, keeping what
 * `target.data` already shipped. Returns the stack and changed counts.
 */
export function importClone(
  clone: string,
  target: Target
): { stacks: number; changed: number; commit: string } {
  const { copy, data: dataPath, curated } = target;
  const git = (...args: string[]) =>
    execFileSync('git', ['-C', clone, ...args], { encoding: 'utf8' }).trim();
  if (git('status', '--porcelain') !== '') {
    throw new Error(
      `${clone} has uncommitted changes — check out a clean commit`
    );
  }
  const commit = git('rev-parse', 'HEAD');
  const date = git('show', '-s', '--format=%cs', 'HEAD');

  const tree = pinned(clone);
  const all = templates(tree);
  const id = (p: string) => p.replace(/\.gitignore$/, '');
  const imported = all.filter(
    (p) => own(EXCLUDED, id(p)) === undefined && own(OURS, id(p)) === undefined
  );
  const unknown = Object.entries(OURS).filter(([, s]) => !curated.has(s));
  if (unknown.length > 0) {
    throw new Error(
      `OURS names stacks we do not ship: ${unknown.map(([, s]) => s).join(', ')}`
    );
  }
  const unclassified = imported.filter((p) => own(FAMILY, id(p)) === undefined);
  if (unclassified.length > 0) {
    throw new Error(
      `no family for ${unclassified.map(id).join(', ')} — add them to FAMILY`
    );
  }
  const stale = Object.keys(FAMILY).filter(
    (k) => !imported.some((p) => id(p) === k)
  );
  if (stale.length > 0) {
    throw new Error(
      `FAMILY names templates that are not imported: ${stale.join(', ')}`
    );
  }
  const segments = new Set(imported.flatMap((p) => id(p).split('/')));
  const unused = Object.keys(NAMES).filter((k) => !segments.has(k));
  if (unused.length > 0) {
    throw new Error(
      `NAMES spells names no imported path uses: ${unused.join(', ')}`
    );
  }

  const previous = readData(dataPath);
  const byPath = new Map(previous?.stacks.map((s) => [s.path, s]) ?? []);
  const named = names(
    imported,
    curated,
    new Map(previous?.stacks.map((s) => [s.path, s.stack]) ?? [])
  );
  let changed = 0;

  const stacks: Stack[] = imported.map((path) => {
    const stack = named.get(path) ?? '';
    const lines = patterns(tree.bytes(tree.resolve(path)).toString('utf8'));
    const before = byPath.get(path);
    const versions = [...(before?.versions ?? [])];
    const last = versions.at(-1);
    if (!last || JSON.stringify(last.lines) !== JSON.stringify(lines)) {
      versions.push({ version: (last?.version ?? 0) + 1, commit, lines });
      changed += 1;
    }
    byPath.delete(path);
    return { stack, path, family: own(FAMILY, id(path)) as Family, versions };
  });
  // Gone upstream, still named in files out there: keep every version.
  stacks.push(...byPath.values());
  stacks.sort((a, b) => (a.stack < b.stack ? -1 : a.stack > b.stack ? 1 : 0));

  rmSync(copy, { recursive: true, force: true });
  for (const path of [...all, 'LICENSE']) {
    const dest = join(copy, path);
    mkdirSync(dirname(dest), { recursive: true });
    const mode = tree.entries.get(path)?.mode;
    // A link keeps upstream's own, relative target.
    if (mode === LINK) symlinkSync(tree.bytes(path).toString('utf8'), dest);
    else {
      writeFileSync(dest, tree.bytes(path), {
        mode: mode === '100755' ? 0o755 : 0o644
      });
    }
  }
  writeFileSync(
    join(copy, 'SOURCE.md'),
    [
      '# github/gitignore',
      '',
      `A copy of [github/gitignore](${REPOSITORY}) at commit`,
      `[\`${commit.slice(0, 7)}\`](${REPOSITORY}/tree/${commit}) (${date}),`,
      'under the CC0 1.0 Universal dedication in `LICENSE`.',
      '',
      'Written by `pnpm templates:import` (`scripts/import-github-gitignore.ts`).',
      'Never edit a file here by hand: import a newer commit instead.',
      ''
    ].join('\n')
  );

  const data: Data = { repository: REPOSITORY, commit, date, stacks };
  writeFileSync(dataPath, `${JSON.stringify(data, null, 2)}\n`);
  return { stacks: stacks.length, changed, commit };
}

/** The catalogue at `path`, or none where no import has written one yet. */
function readData(path: string): Data | undefined {
  try {
    return JSON.parse(readFileSync(path, 'utf8')) as Data;
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code === 'ENOENT') return undefined;
    throw error;
  }
}

function main(): void {
  const clone = process.argv[2];
  if (!clone || !existsSync(join(clone, '.git'))) {
    throw new Error(
      'usage: import-github-gitignore.ts <github/gitignore clone>'
    );
  }
  const { stacks, changed, commit } = importClone(clone, {
    copy: COPY,
    data: DATA,
    curated: curatedStacks()
  });
  execFileSync('pnpm', ['exec', 'oxfmt', DATA, join(COPY, 'SOURCE.md')], {
    cwd: root,
    stdio: 'inherit'
  });
  console.log(
    `Imported ${stacks} stacks from ${commit.slice(0, 7)}; ${changed} new or changed.`
  );
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
