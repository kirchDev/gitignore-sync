---
title: Introduction
description: What gitignore-sync does with a .gitignore, which commands you need, and what it leaves alone.
icon: lucide:rocket
---

gitignore-sync keeps the common part of a `.gitignore` up to date. You name the
stacks a repository uses, such as `node` or `rust`, and `gitignore-sync init`
writes the matching lines into one marked region:

```gitignore
# region gitignore-sync
# stacks: core, node
# ─────────────────────────────────────────

# region core@v1
.DS_Store
# endregion

# region node@v1
node_modules
dist
...
# endregion

# endregion

/my/own/rule
```

Everything below the region is yours. When a block gets new lines in a later
release, `gitignore-sync sync` brings them into the file and keeps your rules.

## Learn the three commands you need

| Command | What it does                                                     |
| :------ | :--------------------------------------------------------------- |
| `init`  | Finds the stacks in a repository, asks, and writes the region    |
| `sync`  | Updates the region                                               |
| `check` | Writes nothing, and fails when the region is out of date, for CI |

The others change the stacks (`edit`, `add`, `remove`), measure files
(`audit`), describe what is installed (`info`, `list`) and update the tool
(`self-update`). Each has a page under [Manage the file](/manage/set-up-a-repository),
[Check and measure](/check/gate-drift-in-ci) or [The binary](/binary/update-the-binary).

## Know what it does not do

- **It does not guess again later.** Only `init` looks for stacks. A new
  `package.json` never changes your `.gitignore` by itself.
- **It does not delete your rules.** Only an exact duplicate of a managed line is
  removed.
- **It does not need a configuration file or a network.** The `# stacks:` line is
  the configuration, and the templates are in the binary.

Next: [install it](/getting-started/installation), then go through the
[first run](/getting-started/first-run).
