import type { DuxtResolvedSource } from '@kirchdev/duxt/sources-resolve';

export default defineNuxtPlugin(() => {
  const { duxt } = useAppConfig();
  if (duxt.version !== 'main') return;

  // The checkout serves upcoming docs by default and loads one published
  // edition beside them. Use that edition for the release badge.
  const sources = duxt.resolvedSources as
    | readonly DuxtResolvedSource[]
    | undefined;
  const release = sources?.find(
    ({ generated, refKind, status }) =>
      !generated && refKind === 'tag' && status === 'current'
  );
  if (release?.ref) duxt.version = release.ref;
});
