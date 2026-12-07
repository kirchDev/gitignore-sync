---
title: gitignore-sync documentation
description: How gitignore-sync keeps a .gitignore maintained rather than generated, and how to install, adopt, gate and extend it.
icon: lucide:book-open-text
navigation: false
---

gitignore-sync owns one managed region inside a repository's `.gitignore`,
re-renders it from a declaration in the same file, and never writes outside it.
These pages explain why it is shaped that way and how to put it to work.

::page-cards
::

New here? Start with the [first run](/getting-started/first-run). The table of
curated stacks is in the
[README](https://github.com/kirchDev/gitignore-sync#-stacks), and every command
documents its own options through `--help`.
