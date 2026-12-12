import numbers from './stack-numbers.json';

export default defineAppConfig({
  duxt: {
    title: 'gitignore-sync',
    logo: {
      src: '/wordmark.svg',
      srcDark: '/wordmark-dark.svg',
      alt: 'gitignore-sync'
    },
    ogImage: { accent: '#38bdf8', theme: 'dark' },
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
    sidebar: { pageIcons: false },
    // Nobody needs the decisions to use the tool, so they stand with the other
    // pages about the project.
    decisionLog: { section: 'contributing' },
    sections: [
      {
        label: 'Getting started',
        to: '/getting-started',
        icon: 'lucide:rocket'
      },
      { label: 'Concepts', to: '/concepts', icon: 'lucide:compass' },
      // The releases up to 0.9 have this folder, and the docs after them split it
      // into the three below. The sidebar draws only the sections an edition has,
      // so each reader sees one set. It goes once those releases are no longer
      // published.
      { label: 'Guides', to: '/guides', icon: 'lucide:book-open' },
      { label: 'Manage the file', to: '/manage', icon: 'lucide:file-pen-line' },
      { label: 'Check and measure', to: '/check', icon: 'lucide:shield-check' },
      { label: 'The binary', to: '/binary', icon: 'lucide:package' },
      { label: 'Reference', to: '/reference', icon: 'lucide:list' },
      {
        label: 'Contributing',
        to: '/contributing',
        icon: 'lucide:git-pull-request'
      }
    ],
    links: [
      {
        icon: 'simple-icons:github',
        to: 'https://github.com/kirchDev/gitignore-sync',
        label: 'GitHub'
      }
    ],
    legal: {
      imprint: 'https://kirch.dev/impressum',
      privacyPolicy: 'https://kirch.dev/datenschutz'
    },
    footer: {
      copyright: `© ${new Date().getFullYear()} IT-Dienstleistungen Titus Kirch`
    },
    landing: {
      headline: 'A .gitignore that stays up to date',
      description:
        'gitignore-sync looks after one region of the file and updates it whenever you run it. Every line you wrote yourself stays.',
      // The names are those of the tabs on the installation page, so that a
      // reader's pick holds there too.
      command: {
        sync: 'install',
        choices: [
          {
            label: 'Install script',
            icon: 'lucide:square-terminal',
            os: ['linux'],
            command:
              'curl -fsSL https://raw.githubusercontent.com/kirchDev/gitignore-sync/main/install.sh | sh'
          },
          {
            label: 'Homebrew',
            os: ['macos'],
            command: 'brew install kirchdev/tap/gitignore-sync'
          },
          {
            label: 'npm',
            command: 'npm install -g @kirchdev/gitignore-sync'
          },
          {
            label: 'cargo binstall',
            command: 'cargo binstall --only-signed gitignore-sync'
          },
          {
            label: 'cargo install',
            command: 'cargo install --locked gitignore-sync'
          }
        ]
      },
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
      demo: {
        height: '20rem',
        tabs: [
          {
            label: 'Terminal',
            // What the tool prints, in a small Nuxt repository.
            terminal: [
              { prompt: '~/web-shop $' },
              { command: 'gitignore-sync init' },
              {
                output:
                  '\u001B[36mℹ\u001B[39m Found 5 stacks: \u001B[36mcore\u001B[39m, \u001B[36mgit\u001B[39m, \u001B[36mnode\u001B[39m, \u001B[36mnuxt\u001B[39m, \u001B[36mlinux\u001B[39m'
              },
              { frames: ['Use them? [Y/n]', 'Use them? yes'], delay: 900 },
              {
                frames: [
                  [
                    'Anything else?:',
                    '> Done — no stack picked',
                    ...numbers.menu.map((family) => `  ${family}`)
                  ].join('\n'),
                  'Anything else?: Done — no stack picked'
                ],
                delay: 1600
              },
              {
                output:
                  '  \u001B[2m# stacks: core, git, node, nuxt, linux\u001B[22m\n\u001B[32m✔\u001B[39m Wrote /home/ada/web-shop/.gitignore'
              },
              { command: 'gitignore-sync add vscode' },
              {
                output:
                  '\u001B[36mℹ\u001B[39m Added \u001B[36mvscode\u001B[39m\n  \u001B[2m# stacks: core, git, node, nuxt, vscode, linux\u001B[22m\n\u001B[32m✔\u001B[39m Wrote /home/ada/web-shop/.gitignore'
              },
              { command: 'gitignore-sync check' },
              {
                output:
                  '\u001B[32m✔\u001B[39m /home/ada/web-shop/.gitignore is in sync.'
              }
            ]
          }
        ]
      },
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
