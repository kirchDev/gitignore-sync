#!/usr/bin/env node
// The npm package's whole runtime: find the binary the platform package
// brought along and hand it the command line. No postinstall — pnpm 10 and
// later block install scripts — so the binary arrives as an optional
// dependency that only installs where its `os` and `cpu` match.
import { spawnSync } from 'node:child_process';
import { chmodSync } from 'node:fs';
import { createRequire } from 'node:module';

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

let binary;
try {
  binary = createRequire(import.meta.url).resolve(
    `${platformPackage}/bin/gitignore-sync`
  );
} catch {
  fail(
    `${platformPackage} is not installed. It is an optional dependency: reinstall without --omit=optional / --no-optional.`
  );
}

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
