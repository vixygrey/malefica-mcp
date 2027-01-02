<!-- markdownlint-disable MD013 -->

# AI Declaration

This page states how AI tools are used in Malefica and what is expected of contributors who use them, as Muniment's [authorship-and-review](https://github.com/vixygrey/muniment/blob/main/docs/decisions/authorship-and-review.md) record sets out.
The goal is for readers to know what they are looking at and who stands behind it.

## Summary

- An AI coding agent helps draft the documents, decision records, specs, code, tests, and workflows in this repository.
- The maintainer decides what goes in, reviews every change, and is accountable for it.
- Malefica itself never calls a model.

## Tools in use

| Tool | Use |
| --- | --- |
| Claude Code, Anthropic's coding agent, running Claude Opus models | Drafting and revising documents, decision records, specs, code, tests, and workflows, and opening the pull requests that carry them |

A pull request that first uses another AI tool adds it here.
The git history and pull requests are the record of what was done.

## What AI has produced so far

The vision, decision records, design, specs, formats, threat model, glossary, and the guides for contributors and agents were drafted with Claude Code.
The maintainer chose the direction, settled each decision and requirement, and reviews the result.
Claude Code has also helped write the Rust code and tests in `crates/` and `xtask/`, including the parts carried over from TrueNorth MCP, the fuzz targets, and the CI workflows.
Pull requests Claude Code opened say so at the end of their body.
Nine commits on 2026-12-12 name it as their author, and commits from then until 2026-12-19 don't name it; since then, the commits it wrote carry a `Co-Authored-By:` trailer naming it, except three in #175 and #176.
From now on, a commit an agent wrote carries that trailer, and each pull request's AI assistance section says which tools helped with it and how.

## Human accountability

- The maintainer reads, understands, and approves every change before it merges.
  Nobody merges AI output unreviewed.
- The maintainer's merge is the approval, and GitHub records it.
- The maintainer's own changes, with or without AI help, have no second reviewer.
  Malefica has one maintainer, so nobody else reviews them before they merge.
- A passing test suite does not replace review.
  Tests written by an AI tool are checked for whether they test the right thing.
- A new or changed decision record or requirement needs its text approved in an issue before the pull request, as [AGENTS.md](AGENTS.md#what-a-change-needs) says.

## Limits

- **No second reviewer.**
  As above, the maintainer's own changes merge on the maintainer's review alone.
- **No gaming the checks.**
  Code never detects or bends around a test or an eval, and no test, lint, or check is skipped or weakened to let a change pass ([AGENTS.md](AGENTS.md#do-it-right-the-first-time)).
- **What a hosted model sees.**
  Claude Code sends Anthropic's models what it reads in the repository and the maintainer's instructions.
- **Licensing.**
  Contributions must not include code or text copied from a source whose license is incompatible with MIT OR Apache-2.0.

## For contributors

You may use AI tools.
When you do:

1. Say in the pull request's AI assistance section which tool helped, and how (drafting, tests, refactoring, review).
2. Make sure you understand every line and can explain it in review.
3. Run the checks yourself, with `cargo xtask ci`, rather than relying on the tool's report that they pass.
4. Do not paste secrets or anyone's private data into any tool.
5. Do not submit large generated changes you have not read.

A pull request that the author cannot explain will not be merged.

## Changes to this page

Changes to this declaration go through a pull request like any other document.
