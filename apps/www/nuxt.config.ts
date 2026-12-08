import { readFileSync } from 'node:fs';
import { defineNuxtConfig } from 'nuxt/config';

// release-please keeps this number. Without one, duxt hides the version switcher.
const { version } = JSON.parse(
  readFileSync(new URL('../../package.json', import.meta.url), 'utf8')
) as { version: string };

// What the site publishes: the released docs when DOCS_SOURCE=releases, the
// pages of this checkout otherwise. A layer each, because Content reads the
// sources at build time and the browser reads the same file without `process`.
const released = process.env.DOCS_SOURCE === 'releases';
const sources = released ? './sources/releases' : './sources/checkout';

export default defineNuxtConfig({
  extends: ['@kirchdev/duxt', sources],
  compatibilityDate: '2026-09-02',
  css: ['~/assets/css/site.css'],
  appConfig: { duxt: { version: released ? `v${version}` : 'main' } },
  i18n: { baseUrl: 'https://gitignore-sync.dev' },
  nitro: {
    prerender: {
      // The social images time out when too many pages render at once.
      concurrency: 4,
      routes: ['/llms.txt', '/llms-full.txt', '/rss.xml']
    }
  }
});
