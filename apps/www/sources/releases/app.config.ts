export default defineAppConfig({
  duxt: {
    sources: [
      {
        repo: 'kirchDev/gitignore-sync',
        path: 'docs',
        generated: [
          {
            type: 'changelog',
            path: 'CHANGELOG.md',
            label: 'Releases',
            navigation: 'navigation'
          }
        ],
        // v0.8.0 is the first release with this documentation layout.
        releases: { select: 'line', min: 'v0.8.0' },
        refs: [{ branch: 'main', status: 'upcoming' }]
      }
    ],
    sourceOptions: { showRepo: false }
  }
});
