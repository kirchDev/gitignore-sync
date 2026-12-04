#!/usr/bin/env node
/**
 * Builds the npm packages from the release archives:
 *
 *   node scripts/npm-packages.ts <archives-dir> <out-dir>
 *
 * - `@kirchdev/gitignore-sync`, the package people install: the shim in
 *   `npm/gitignore-sync.mjs` as `gitignore-sync` and `gis`, and one optional
 *   dependency per platform, pinned to this exact version.
 * - `@kirchdev/gitignore-sync-<os>-<cpu>`, one per archive: the binary, with
 *   `os` and `cpu` set so a package manager installs only the matching one.
 *
 * The version is package.json's, which release-please keeps equal to
 * Cargo.toml's. The binaries are the release's own archives, so the npm
 * packages carry the bytes the SHA256SUMS and the signatures describe.
 */
import { execFileSync } from 'node:child_process';
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  rmSync,
  writeFileSync
} from 'node:fs';
import { join, resolve } from 'node:path';

const SCOPE = '@kirchdev';
const NAME = 'gitignore-sync';

/** Rust target triple → npm's `os` and `cpu`. */
const PLATFORMS = [
  { target: 'aarch64-apple-darwin', os: 'darwin', cpu: 'arm64' },
  { target: 'x86_64-apple-darwin', os: 'darwin', cpu: 'x64' },
  { target: 'aarch64-unknown-linux-musl', os: 'linux', cpu: 'arm64' },
  { target: 'x86_64-unknown-linux-musl', os: 'linux', cpu: 'x64' }
] as const;

const [archives, out] = process.argv.slice(2);
if (!archives || !out) {
  console.error('usage: node scripts/npm-packages.ts <archives-dir> <out-dir>');
  process.exit(2);
}

const root = resolve(import.meta.dirname, '..');
const manifest = JSON.parse(readFileSync(join(root, 'package.json'), 'utf8'));
const version: string = manifest.version;

const common = {
  version,
  license: manifest.license,
  author: manifest.author,
  homepage: manifest.homepage,
  bugs: manifest.bugs,
  // npm's provenance check compares this with the repository that built it.
  repository: manifest.repository,
  publishConfig: { access: 'public', provenance: true }
};

const write = (dir: string, pkg: object) =>
  writeFileSync(join(dir, 'package.json'), `${JSON.stringify(pkg, null, 2)}\n`);

rmSync(out, { recursive: true, force: true });

const optionalDependencies: Record<string, string> = {};
for (const { target, os, cpu } of PLATFORMS) {
  const archive = join(archives, `${NAME}-${target}.tar.gz`);
  if (!existsSync(archive)) {
    console.error(`missing ${archive}`);
    process.exit(1);
  }
  const name = `${SCOPE}/${NAME}-${os}-${cpu}`;
  const dir = join(out, `${NAME}-${os}-${cpu}`);
  mkdirSync(join(dir, 'bin'), { recursive: true });
  execFileSync('tar', ['-xzf', archive, '-C', join(dir, 'bin'), NAME]);
  chmodSync(join(dir, 'bin', NAME), 0o755);
  copyFileSync(join(root, 'LICENSE'), join(dir, 'LICENSE'));
  writeFileSync(
    join(dir, 'README.md'),
    `# ${name}\n\nThe \`${NAME}\` binary for ${os}-${cpu}. Install [\`${SCOPE}/${NAME}\`](https://www.npmjs.com/package/${SCOPE}/${NAME}) instead; it picks this package when it matches.\n`
  );
  write(dir, {
    name,
    description: `The ${NAME} binary for ${os}-${cpu}.`,
    ...common,
    os: [os],
    cpu: [cpu],
    files: ['bin', 'LICENSE', 'README.md'],
    // Yarn PnP would otherwise keep the binary inside a zip archive.
    preferUnplugged: true
  });
  optionalDependencies[name] = version;
}

const wrapper = join(out, NAME);
mkdirSync(join(wrapper, 'bin'), { recursive: true });
copyFileSync(
  join(root, 'npm', `${NAME}.mjs`),
  join(wrapper, 'bin', `${NAME}.mjs`)
);
chmodSync(join(wrapper, 'bin', `${NAME}.mjs`), 0o755);
copyFileSync(join(root, 'LICENSE'), join(wrapper, 'LICENSE'));
copyFileSync(join(root, 'README.md'), join(wrapper, 'README.md'));
write(wrapper, {
  name: `${SCOPE}/${NAME}`,
  description: manifest.description,
  keywords: manifest.keywords,
  ...common,
  type: 'module',
  bin: {
    gis: `./bin/${NAME}.mjs`,
    [NAME]: `./bin/${NAME}.mjs`
  },
  files: ['bin', 'LICENSE', 'README.md'],
  engines: { node: '>=18' },
  optionalDependencies
});

console.log(`wrote ${PLATFORMS.length + 1} packages for ${version} to ${out}`);
