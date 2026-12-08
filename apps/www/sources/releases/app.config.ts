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
        // v0.8.0 is the first release whose docs have this layout, so older
        // ones are not listed.
        refs: [
          { tag: 'latest', default: true },
          { branch: 'main', status: 'upcoming' }
        ]
      }
    ],
    sourceOptions: { showRepo: false }
  }
});
