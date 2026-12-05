/**
 * The importer against a clone rebuilt from the vendored copy, so these run
 * offline: what a later pin may bring, and what the checkout must not decide.
 *
 *   node --test scripts/import-github-gitignore.test.ts
 */

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import {
  appendFileSync,
  cpSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  readlinkSync,
  rmSync
} from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

import {
  type Target,
  curatedStacks,
  importClone,
  names
} from './import-github-gitignore.ts';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const VENDORED = join(root, 'templates/github');
const scratch = mkdtempSync(join(tmpdir(), 'gis-import-'));
after(() => rmSync(scratch, { recursive: true, force: true }));

function git(dir: string, ...args: string[]): string {
  return execFileSync(
    'git',
    [
      '-c',
      'user.name=fixture',
      '-c',
      'user.email=fixture@example.invalid',
      '-c',
      'commit.gpgsign=false',
      '-c',
      'core.hooksPath=/dev/null',
      '-C',
      dir,
      ...args
    ],
    { encoding: 'utf8' }
  );
}

/** A github/gitignore clone at the pinned content, as a fresh repository. */
function fixture(name: string): string {
  const clone = join(scratch, name);
  cpSync(VENDORED, clone, { recursive: true, verbatimSymlinks: true });
  rmSync(join(clone, 'SOURCE.md'));
  git(clone, 'init', '-q');
  git(clone, 'add', '-A');
  git(clone, 'commit', '-q', '-m', 'pin');
  return clone;
}

function target(name: string, data?: string): Target {
  const out = join(scratch, `${name}-out`);
  const target = {
    copy: join(out, 'github'),
    data: join(out, 'imported.json'),
    curated: curatedStacks()
  };
  if (data) cpSync(data, target.data);
  return target;
}

type Data = {
  stacks: { stack: string; versions: { version: number; lines: string[] }[] }[];
};

/** Every entry under `dir` but its directories, and whether it is a link. */
function files(dir: string): { path: string; link: boolean }[] {
  return readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((e) => !e.isDirectory())
    .map((e) => ({
      path: relative(dir, join(e.parentPath, e.name)),
      link: e.isSymbolicLink()
    }))
    .toSorted((a, b) => (a.path < b.path ? -1 : a.path > b.path ? 1 : 0));
}

test('imports a literal rule named like an inherited object property', () => {
  const clone = fixture('literal');
  const out = target('literal');
  importClone(clone, out);
  const cmake = (d: Data) => d.stacks.find((s) => s.stack === 'cmake');
  const first = cmake(JSON.parse(readFileSync(out.data, 'utf8')) as Data);
  assert.ok(first, 'the first pin imports cmake');
  appendFileSync(join(clone, 'CMake.gitignore'), 'constructor\n');
  git(clone, 'commit', '-q', '-am', 'a later pin');
  importClone(clone, out);
  const versions =
    cmake(JSON.parse(readFileSync(out.data, 'utf8')) as Data)?.versions ?? [];
  assert.deepEqual(versions.slice(0, -1), first.versions);
  const newest = versions.at(-1);
  assert.equal(newest?.version, (first.versions.at(-1)?.version ?? 0) + 1);
  assert.ok(newest?.lines.includes('constructor'), String(newest?.lines));
});

test('copies the pinned bytes whatever the checkout converted', () => {
  const pin = fixture('pin');
  const clone = join(scratch, 'crlf');
  execFileSync('git', ['clone', '-q', '-c', 'core.autocrlf=true', pin, clone]);
  const checkout = readFileSync(join(clone, 'CMake.gitignore'), 'utf8');
  assert.ok(checkout.includes('\r\n'), 'the checkout converts line endings');
  const out = target('crlf');
  importClone(clone, out);
  const expected = files(VENDORED).filter((f) => f.path !== 'SOURCE.md');
  assert.deepEqual(
    files(out.copy).filter((f) => f.path !== 'SOURCE.md'),
    expected
  );
  for (const { path, link } of expected) {
    const want = join(VENDORED, path);
    const got = join(out.copy, path);
    if (link) {
      assert.equal(readlinkSync(got), readlinkSync(want), path);
    } else {
      assert.deepEqual(readFileSync(got), readFileSync(want), path);
    }
  }
});

test('keeps a retired name reserved against a new curated stack', () => {
  const shipped = new Map([
    ['TeX.gitignore', 'tex'],
    ['Racket.gitignore', 'racket']
  ]);
  assert.throws(
    () => names(['TeX.gitignore'], new Set(['core', 'racket']), shipped),
    /not unique: racket/
  );
});
