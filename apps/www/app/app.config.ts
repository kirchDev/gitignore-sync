import numbers from './stack-numbers.json';

export default defineAppConfig({
  duxt: {
    title: 'gitignore-sync',
    locales: ['en-GB'],
    // The answer would go nowhere: the site is static and collects nothing.
    feedback: false,
    // No single docs page here: it would become a section of its own and lose its
    // sidebar.
    navigation: [
      { label: 'Docs', icon: 'lucide:book-open-text' },
      // Built from CHANGELOG.md, see `generated` in `sources/`.
      { label: 'Releases', to: '/releases', icon: 'lucide:tag' }
    ],
    feed: { path: '/releases', title: 'gitignore-sync releases' },
    // Every section as a group that folds, instead of a picker above one section.
    sidebar: { sections: 'groups', pageIcons: false },
    sections: [
      {
        label: 'Getting started',
        to: '/getting-started',
        icon: 'lucide:rocket'
      },
      { label: 'Concepts', to: '/concepts', icon: 'lucide:compass' },
      { label: 'Guides', to: '/guides', icon: 'lucide:book-open' },
      { label: 'Reference', to: '/reference', icon: 'lucide:list' },
      {
        label: 'Contributing',
        to: '/contributing',
        icon: 'lucide:git-pull-request'
      },
      {
        label: 'Decisions',
        to: '/adr',
        icon: 'lucide:gavel'
      }
    ],
    links: [
      {
        icon: 'simple-icons:github',
        to: 'https://github.com/kirchDev/gitignore-sync',
        label: 'GitHub'
      }
    ],
    footer: {
      copyright: `© ${new Date().getFullYear()} IT-Dienstleistungen Titus Kirch`,
      legal: [
        {
          label: 'Legal notice',
          to: 'https://kirch.dev/impressum',
          external: true
        },
        {
          label: 'Privacy',
          to: 'https://kirch.dev/datenschutz',
          external: true
        }
      ]
    },
    landing: {
      headline: 'A .gitignore that stays up to date',
      description:
        'gitignore-sync looks after one region of the file and updates it whenever you run it. Every line you wrote yourself stays.',
      command: 'brew install kirchdev/tap/gitignore-sync',
      actions: [
        {
          label: 'Get started',
          to: '/getting-started',
          icon: 'lucide:arrow-right'
        },
        {
          label: 'Compare tools',
          to: '/getting-started/comparison',
          icon: 'lucide:scale',
          variant: 'outline'
        }
      ],
      stats: [
        {
          value: String(numbers.stacks),
          label: 'stacks',
          icon: 'lucide:layers'
        },
        {
          value: String(numbers.recognised),
          label: 'recognised by init',
          icon: 'lucide:scan-search'
        },
        {
          value: '0',
          label: 'config files',
          icon: 'lucide:file-x'
        }
      ],
      preview: { to: '/getting-started/first-run' },
      features: [
        {
          title: 'Run it again, any time',
          description:
            'sync renders the region from the stacks named in its header. On an up-to-date file it changes nothing.',
          icon: 'lucide:refresh-cw'
        },
        {
          title: 'Your lines are kept',
          description:
            'A line you wrote inside a managed block moves below the region. Only exact duplicates are removed.',
          icon: 'lucide:shield-check'
        },
        {
          title: 'Finds your stacks',
          description:
            'init reads the files in the repository, shows what it found and asks before it writes.',
          icon: 'lucide:scan-search'
        },
        {
          title: 'Fails CI on drift',
          description:
            'check writes nothing and exits non-zero when the file no longer matches its header.',
          icon: 'lucide:circle-check-big'
        },
        {
          title: 'Works offline',
          description:
            'Every template is in the binary. Only self-update and the update notice go online.',
          icon: 'lucide:wifi-off'
        },
        {
          title: 'Signed releases',
          description:
            'One native binary for Linux and macOS. self-update checks its signature before replacing anything.',
          icon: 'lucide:file-lock'
        },
        {
          title: 'No configuration file',
          description:
            'The stacks line in the .gitignore is the configuration. Edit it and run sync.',
          icon: 'lucide:file-check'
        },
        {
          title: 'Looks at many repositories',
          description:
            'audit shows for each one how many lines the stacks already cover.',
          icon: 'lucide:folder-git-2'
        }
      ]
    }
  }
});
