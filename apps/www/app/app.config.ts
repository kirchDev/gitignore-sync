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
      badge: {
        label: '{version} released',
        icon: 'lucide:rocket',
        variant: 'default',
        to: '/releases'
      },
      headline: 'A .gitignore that stays up to date',
      description:
        'gitignore-sync keeps the ignore rules for your stacks up to date in one managed region. Your own rules stay in the same file.',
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
          label: 'extra config files',
          icon: 'lucide:file-x'
        }
      ],
      demo: {
        tabs: [
          {
            label: 'Set up and check a repository',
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
      showcase: [
        {
          badge: 'Managed region',
          icon: 'lucide:layers',
          title: 'Update the managed region',
          description:
            'Add rust to the # stacks: line and run gitignore-sync sync to apply the new rules.',
          bullets: [
            {
              label: 'Each managed block records its template version.',
              icon: 'lucide:history'
            },
            {
              label: 'Your /scratch/ rule stays below the managed region.',
              icon: 'lucide:shield-check'
            },
            {
              label: 'Preview the result with gitignore-sync sync --dry-run.',
              icon: 'lucide:eye'
            }
          ],
          action: {
            label: 'See how the region works',
            to: '/concepts/the-managed-region',
            icon: 'lucide:arrow-right'
          },
          demo: {
            type: 'code',
            files: [
              {
                name: 'Before sync',
                language: 'gitignore',
                code: `# region gitignore-sync
# stacks: core, rust
# ─────────────────────────────────────────

# region core@v1
.DS_Store
# endregion

# endregion

/scratch/`
              },
              {
                name: 'After sync',
                language: 'gitignore',
                code: `# region gitignore-sync
# stacks: core, rust
# ─────────────────────────────────────────

# region core@v1
.DS_Store
# endregion

# region rust@v1
/target
**/*.rs.bk
# endregion

# endregion

/scratch/`
              }
            ]
          }
        },
        {
          badge: 'Continuous integration',
          icon: 'lucide:shield-check',
          title: 'Catch drift in CI',
          description:
            'Run the GitHub Action on pull requests to check the file against its declared stacks.',
          bullets: [
            {
              label: 'A drifted file fails the job and stays untouched.',
              icon: 'lucide:list-checks'
            },
            {
              label: 'Pin the version to use the same templates in each run.',
              icon: 'lucide:file-lock'
            },
            {
              label:
                'The action verifies the release binary before running it.',
              icon: 'lucide:shield-check'
            }
          ],
          action: {
            label: 'Set up the CI check',
            to: '/check/gate-drift-in-ci',
            icon: 'lucide:arrow-right'
          },
          demo: {
            type: 'code',
            files: [
              {
                name: '.github/workflows/gitignore.yml',
                language: 'yaml',
                code: `name: Check .gitignore

on: [pull_request]

jobs:
  gitignore:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v7
      - uses: kirchDev/gitignore-sync@v0.10.0
        with:
          version: '0.10.0'`
              }
            ]
          }
        }
      ],
      featuresTitle: 'How gitignore-sync works',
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
            'On a terminal, init detects stacks from the repository and asks you to confirm them.',
          icon: 'lucide:scan-search'
        },
        {
          title: 'Configuration in the file',
          description:
            'The # stacks: line in .gitignore declares which stacks to render.',
          icon: 'lucide:file-check'
        }
      ],
      highlightsTitle: 'More ways to use the CLI',
      highlights: [
        {
          title: 'Works offline',
          description: 'The binary includes every template for offline use.',
          icon: 'lucide:wifi-off'
        },
        {
          title: 'Signed releases',
          description:
            'Native release binaries for Linux and macOS are signed.',
          icon: 'lucide:file-lock'
        },
        {
          title: 'Audit several repositories',
          description:
            'audit reports how many ignore rules the templates cover in each repository.',
          icon: 'lucide:folder-git-2'
        },
        {
          title: 'Check nested files',
          description:
            'Run check --recursive to check managed files in a monorepo.',
          icon: 'lucide:folder-tree'
        },
        {
          title: 'Export audit reports',
          description: 'Write audit results as JSON or YAML for other tools.',
          icon: 'lucide:list-checks'
        },
        {
          title: 'Manage stacks by name',
          description: 'Use add and remove to update the stacks in the header.',
          icon: 'lucide:layers'
        }
      ]
    }
  }
});
