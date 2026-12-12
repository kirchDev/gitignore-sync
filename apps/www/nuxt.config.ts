import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { DuxtResolvedSource } from '@kirchdev/duxt/sources-resolve';
import { defineNuxtConfig } from 'nuxt/config';
import { duxtRedirectTables } from './node_modules/@kirchdev/duxt/modules/redirects';

// What the site publishes: the release lines when DOCS_SOURCE=releases, the
// pages of this checkout otherwise. A layer each, because Content reads the
// sources at build time and the browser reads the same file without `process`.
const released = process.env.DOCS_SOURCE === 'releases';
const sources = released ? './sources/releases' : './sources/checkout';

// Every icon is put into the site, and `provider: 'none'` below forbids asking for
// more. A static site has no server for them, so readers would load the missing
// ones from api.iconify.design. See also app/plugins/icons.server.ts.
// Keep icons used by published release lines after they leave the checkout.
const icons = new Set([
  'lucide:book-marked',
  'lucide:clipboard-list',
  'lucide:map',
  'lucide:shield'
]);
for (const folder of ['../../docs/', './node_modules/@kirchdev/duxt/app/']) {
  const base = new URL(folder, import.meta.url);
  for (const file of readdirSync(base, { recursive: true, encoding: 'utf8' })) {
    if (!/\.(md|yml|ts|vue)$/.test(file)) continue;
    const text = readFileSync(new URL(file, base), 'utf8');
    for (const [icon] of text.matchAll(
      /\b(?:lucide|simple-icons|vscode-icons):[a-z0-9-]+/g
    ))
      icons.add(icon);
  }
}

export default defineNuxtConfig({
  extends: ['@kirchdev/duxt', sources],
  modules: [
    (_options, nuxt) => {
      if (!released) return;

      // Display the release actually selected, even in a checkout of dev.
      nuxt.hook('modules:done', () => {
        const duxt = nuxt.options.appConfig.duxt as {
          resolvedSources?: DuxtResolvedSource[];
          version?: string;
        };
        const current = duxt.resolvedSources?.find(
          ({ isDefault, generated }) => isDefault && !generated
        );
        if (current?.ref) duxt.version = current.ref;
      });

      // Workers serves the generated files without duxt's redirect middleware.
      nuxt.hook('nitro:build:public-assets', (nitro) => {
        const { versionAliases, retiredSections } = duxtRedirectTables(nuxt);
        const { aliases } = versionAliases;
        const changelogRules = retiredSections.sections.flatMap(
          ({ from, to, pages, kept }) =>
            pages.flatMap((page) => {
              const oldPath = `${from}${page.slice(to.length)}`;
              return kept.includes(oldPath) ? [] : `${oldPath} ${page} 301`;
            })
        );
        const rules = [
          ...aliases.map(({ from, to }) => `${from} ${to || '/'} 301`),
          ...changelogRules,
          ...aliases.map(({ from, to }) => `${from}/* ${to}/:splat 301`)
        ];
        if (!rules.length) return;
        writeFileSync(
          join(nitro.options.output.publicDir, '_redirects'),
          `${rules.join('\n')}\n`
        );
      });
    }
  ],
  compatibilityDate: '2026-09-02',
  css: ['~/assets/css/site.css'],
  appConfig: { duxt: { version: 'main' } },
  i18n: { baseUrl: 'https://gitignore-sync.dev' },
  icon: { provider: 'none', clientBundle: { icons: [...icons] } },
  app: {
    head: {
      link: [{ rel: 'icon', type: 'image/svg+xml', href: '/favicon.svg' }]
    }
  },
  nitro: {
    prerender: {
      // The social images time out when too many pages render at once.
      concurrency: 4,
      routes: ['/llms.txt', '/llms-full.txt', '/rss.xml']
    }
  }
});
