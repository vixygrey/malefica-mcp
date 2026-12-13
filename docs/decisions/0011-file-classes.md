<!-- markdownlint-disable MD013 -->

# ADR-0011: Every file is judged unless it is declared other, and build files must be observed passing

**Status:** Accepted.
[ADR-0012](0012-settings-from-the-base.md) closes the local limit named in its consequences.
**Refs:** [ADR-0002](0002-evidence-record.md), [ADR-0003](0003-evidence-slices.md), [ADR-0006](0006-many-agents.md), [ADR-0007](0007-gates-configuration.md)

## Context

File classes decide what Malefica's checks judge.
ADR-0007 lets a project replace the default patterns for `test`, `build`, and `other`, and says that everything else outside `.malefica/` is implementation.
It does not say what the default patterns are, which class wins when patterns overlap, or what judges a `build` file.

The decisions disagree on that last point.
ADR-0002's commit check and ADR-0003's pull request check judge implementation and test files.
ADR-0007 calls `other` the class "no check judges", which implies that `build` is judged.
TrueNorth's commit check required a passing run to have observed build files, and no failing test before editing one.

TrueNorth also classified the other way round from ADR-0007.
A file was implementation only when its extension was on a list of 24 source-code extensions, and everything else was `other`, judged by nothing.
Source code in a language missing from that list, such as Vue, Svelte, Elixir, Dart, Lua, or SQL, was never checked.

ADR-0007's rule without a default `other` list fails the other way: a README, an image, or a workflow file would need a failing test before every edit.

### What each rule would judge

Measured on 2026-12-13 by classifying every file `git ls-files` lists, with TrueNorth's own default test and build patterns, in this repository at `25dd9f2`, Hexward at `51cd4ef`, and TrueNorth at `24e28f74`.
The figures are the files each rule makes implementation, which the edit check judges.

| Rule | Malefica (75 files) | Hexward (121) | TrueNorth (459) |
| :--- | :--- | :--- | :--- |
| TrueNorth: only known source extensions are implementation | 30 | 33 | 202 |
| ADR-0007 with no default `other` list | 68 | 94 | 421 |
| This decision | 30 | 34 | 209 |

Under this decision, eight files across the three repositories move from TrueNorth's `other` to implementation: one `.sql`, `.html`, `.css`, and `.jinja` file each, a `pre-commit` hook script, and three dotfiles (`.node-version`, `.npm-version`, `.prettierignore`).
The first five carry logic, and the dotfiles are the cost of judging by default.

## Decision

### 1. What judges each class

| Class | Edit check | Commit check | Pull request check |
| :--- | :--- | :--- | :--- |
| Implementation | An open TDD cycle at red or green covers the file (ADR-0006) | A passing run observed its content (ADR-0002) | A passing run observed its content at the head (ADR-0003) |
| Test | Not judged | A passing run observed its content | A passing run observed its content at the head |
| Build | Not judged | A passing run observed its content | A passing run observed its content at the head |
| Other | Not judged | Not judged | Not judged |

A passing run is a passing `tdd_step` (green or refactor) or `verify_gate` entry, matched by content, as ADR-0002 defines.

- **Build files must be observed passing.** A dependency bump in a lockfile, a changed build script, or an edited configuration file changes what the code does, so it reaches a commit only after a passing run saw it.
  It needs no failing test first, because a test cannot sensibly fail before a lockfile changes.
- This extends ADR-0002's commit check and ADR-0003's pull request check from implementation and test files to implementation, test, and build files, and supersedes those two statements of scope, and only them.
- `other` stays the class no check judges, as ADR-0007 says.

### 2. Which class wins

A path takes the first class that matches:

1.
   Anything under `.malefica/` is `other`, whatever `files` says.
   Malefica owns that directory, and its slices must never count as implementation (ADR-0003).
2.
   `test`
3.
   `build`
4.
   `other`
5.
   Everything else is implementation.

Because `build` comes before `other`, `requirements.txt` is a build file even though the default `other` list covers `*.txt`.
Because `other` comes before implementation, a project that puts source code under `other` exempts it, which ADR-0007 already has the adoption report and the pull request check point out to reviewers.

### 3. The default patterns

The defaults follow three rules, and #8 sets the exact lists, publishes them with the `gates.toml` schema, and covers them with snapshot tests.

- **`test`** covers the conventions test runners actually use, narrowly, as TrueNorth's did.
  A test file still has to be observed passing, so the class only spares it the edit check.
- **`build`** covers manifests, lockfiles, and build scripts, as TrueNorth's list did, plus common configuration formats: `*.toml`, `*.json`, `*.jsonc`, `*.yaml`, `*.yml`, `*.ini`, `*.cfg`, `.*rc`, and `*.lock`.
- **`other`** covers documentation, assets, licenses, and repository metadata, such as `*.md`, `*.txt`, images, fonts, `LICENSE*`, `CODEOWNERS`, `.gitignore`, and `.editorconfig`.
  Its patterns name file types, never directories, so code under `docs/` or `.github/` is still judged.
  A pattern in `other` exempts files from every check, so the list holds only types that cannot carry program logic.

`init` writes the defaults into `gates.toml`, so a project sees exactly what each class covers and changes it by editing one reviewed file.
A project whose `gates.toml` leaves out a `files` key gets the built-in defaults for that class, and a release that changes those defaults says so in its notes.

## Consequences

- Source code in any language is judged by default, including languages Malefica has never heard of.
  Malefica no longer has to keep an extension list up to date for the checks to hold.
- Editing a configuration file, a lockfile, or a build script needs a passing run before the commit, which TrueNorth's commit check already required.
  A dependency update that breaks the tests cannot be committed.
- Unfamiliar file types that carry no logic, such as `.node-version`, need a failing test before an edit until a project adds them to `other`.
  That friction is the price of judging by default, and the adoption report shows each such file so a project can decide.
- `files.test`, `files.build`, and `files.other` replace the defaults rather than extend them (ADR-0007), so changing one list means restating it.
  `init` writing the lists into `gates.toml` keeps that a visible edit.
- A project that writes the defaults into `gates.toml` keeps them as they were when it ran `init`, and later improvements to Malefica's defaults reach it only through an edit, reviewed like any settings change.
- Classes are only as strong as the settings rules that protect them.
  Until #55 is decided, the local checks read `.malefica/config/` from `HEAD` (ADR-0003), so an agent with a shell can make one standalone settings commit, such as `files.other = ["**"]`, after which the local edit and commit checks on that machine judge nothing.
  The pull request check still judges the change under the base branch's classes, and names every path it moves out of implementation (ADR-0007), so it cannot merge unnoticed, but the local checks are switched off for the rest of that session.
  The order in section 2 makes such a pattern exempt everything it matches, as ADR-0007 already allowed.
- Configuration that encodes logic, such as a rules file in JSON, is a build file by default, so it needs a passing run but no failing test first.
  A project that wants test-first for it removes that pattern from `build`.
