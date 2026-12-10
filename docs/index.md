---
title: gitignore-sync documentation
description: How gitignore-sync keeps a .gitignore maintained rather than generated, and how to install, set up, gate and extend it.
icon: lucide:book-open-text
navigation: false
---

gitignore-sync owns one managed region inside a repository's `.gitignore`,
renders it again from a declaration in the same file, and never writes outside
it. Run `gitignore-sync init` in a repository to start.

::page-cards
::

New here? Start with the [first run](/getting-started/first-run). The tasks are
in the [guides](/guides), the model behind them in the [concepts](/concepts),
and the supported stacks in the [stack list](/reference/stacks). Every command
documents its own options through `--help`.
