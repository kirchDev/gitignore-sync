---
title: gitignore-sync documentation
description: How gitignore-sync keeps a .gitignore maintained rather than generated, and how to install, set up, gate and extend it.
icon: lucide:book-open-text
navigation: false
---

gitignore-sync owns one managed region inside a repository's `.gitignore`,
renders it again from a declaration in the same file, and never writes outside
it. Run `gitignore-sync init` in a repository to start.

New here? Start with the [first run](/getting-started/first-run). The supported
stacks are in the [stack list](/reference/stacks). Every command documents its
own options through `--help`.

## Getting started

::page-cards{path="/getting-started"}
::

## Concepts

The feature pages below show what each command does. These pages explain the
model the commands share: where the seams sit, which rules make a second run
safe, and the alternatives that were turned down on the way.

::page-cards{path="/concepts"}
::

## Manage the file

Each feature page covers one feature of the command line: what to run, what you
get, the variations and edge cases, and why it works that way. Changes to the
stacks the tool ships are in [Contributing](/contributing/code-boundaries).

::page-cards{path="/manage"}
::

## Check and measure

::page-cards{path="/check"}
::

## The binary

::page-cards{path="/binary"}
::

## Reference

::page-cards{path="/reference"}
::

## Contributing

::page-cards{path="/contributing"}
::
