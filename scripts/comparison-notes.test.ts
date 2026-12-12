import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

test('every partial comparison mark has a hover note', () => {
  const root = new URL('../', import.meta.url);
  for (const file of globSync('docs/**/*.{md,mdc}', {
    cwd: fileURLToPath(root)
  })) {
    const lines = readFileSync(new URL(file, root), 'utf8').split('\n');
    for (const [index, line] of lines.entries()) {
      const cells = line.split(/(?<!\\)\|/);
      if (cells.length < 2) continue;

      for (const cell of cells) {
        const mark = cell.trim();
        if (!/^:partly\b/.test(mark)) continue;
        assert.match(
          mark,
          /^:partly\[\s*\S.*\]$/,
          `${file}:${index + 1} needs a nonempty note for ${mark}`
        );
      }
    }
  }
});
