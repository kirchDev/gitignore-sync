#!/usr/bin/env node
// The npm package's whole runtime: find the binary the platform package
// brought along and hand it the command line. No postinstall — pnpm 10 and
// later block install scripts — so the binary arrives as an optional
// dependency that only installs where its `os` and `cpu` match.
import { spawnSync } from 'node:child_process';
import { chmodSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';

const SUPPORTED = ['darwin-arm64', 'darwin-x64', 'linux-arm64', 'linux-x64'];
const key = `${process.platform}-${process.arch}`;
const platformPackage = `@kirchdev/gitignore-sync-${key}`;

const fail = (message) => {
  process.stderr.write(`✖ ${message}\n`);
  process.exit(1);
};

if (!SUPPORTED.includes(key)) {
  fail(
    `gitignore-sync ships no binary for ${key}. Build it with: cargo install gitignore-sync`
  );
}

// The platform package this wrapper resolves must be the one it was
// published with: a flat node_modules can hold another version of it, and
// running that would bring older or newer templates into a pinned project.
const require = createRequire(import.meta.url);
const own = JSON.parse(
  readFileSync(new URL('../package.json', import.meta.url), 'utf8')
);
let manifestPath;
try {
  manifestPath = require.resolve(`${platformPackage}/package.json`);
} catch {
  fail(
    `${platformPackage} is not installed. It is an optional dependency: reinstall without --omit=optional / --no-optional.`
  );
}
const manifest = JSON.parse(readFileSync(manifestPath, 'utf8'));
if (manifest.name !== platformPackage || manifest.version !== own.version) {
  fail(
    `${own.name}@${own.version} found ${manifest.name}@${manifest.version} instead of ${platformPackage}@${own.version}. Reinstall ${own.name} so the two match.`
  );
}
const binary = join(dirname(manifestPath), 'bin', 'gitignore-sync');

// The child gets the terminal's Ctrl+C itself and decides what it means; this
// process only waits for it.
for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP'])
  process.on(signal, () => {});

// The wrapper's own path tells the binary which manager installed it, and
// so what `self-update` should run: pnpm's lives under its global directory,
// npm's under lib/node_modules, a project's under its node_modules.
const env = { ...process.env, GITIGNORE_SYNC_NPM_BIN: process.argv[1] };
const run = () =>
  spawnSync(binary, process.argv.slice(2), { stdio: 'inherit', env });

let result = run();
// A package manager that dropped the executable bit on unpacking.
if (result.error?.code === 'EACCES') {
  chmodSync(binary, 0o755);
  result = run();
}
if (result.error) fail(`could not run ${binary}: ${result.error.message}`);
if (result.signal) process.kill(process.pid, result.signal);
process.exit(result.status ?? 1);
