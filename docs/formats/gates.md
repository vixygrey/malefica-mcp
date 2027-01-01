<!-- markdownlint-disable MD013 -->

# The `gates.toml` format

This page specifies `.malefica/config/gates.toml`, so editors, CI, and tools without Malefica can check the file and apply it exactly as Malefica does.
[gates-configuration](../decisions/gates-configuration.md) decides what the file holds and why, and [file-classes](../decisions/file-classes.md) decides the file classes.
This page adds the details those decisions leave open, and does not change them.

[gates.schema.json](../gates.schema.json) publishes the file as a JSON Schema, for editors and CI.
The schema checks the file's shape; Malefica also checks the rules the schema cannot express, noted below, and property tests check that the schema never rejects a file Malefica accepts.

## Where the file is read from

Malefica reads `gates.toml` only from a commit, never from the working tree ([evidence-slices](../decisions/evidence-slices.md)).
Locally, that commit is the base: the tip of the remote-tracking ref the developer chose, as last fetched ([settings-from-the-base](../decisions/settings-from-the-base.md)).
A repository whose developer chose no base reads it from `HEAD`, and its settings take effect on commit.

When `.malefica/config/` at `HEAD` differs from the base, the difference is pending: Malefica reports it and never applies it until it is merged and fetched.
A `.malefica/config/` at `HEAD` that could not be read as settings at all, such as one holding a symbolic link, is reported as pending with the reason.

Without a `gates.toml` on the base, Malefica is not configured there, and nothing runs.

## The file

```toml
version = 1

[verify]
timeout = "10m"

[[verify.command]]
name = "test"
run = "cargo test --locked"

[[verify.command]]
name = "lint"
run = "cargo clippy --locked -- -D warnings"
timeout = "20m"

[test]
template = "cargo test --locked {name}"
timeout = "5m"

[files]
test = ["**/tests/**"]

[environment]
allow = ["DATABASE_HOST"]

[queue]
max_wait = "15m"
```

| Key | Required | Value | Default |
| :--- | :--- | :--- | :--- |
| `version` | Yes | The integer `1` | |
| `verify.timeout` | No | A duration | `"10m"` |
| `verify.command` | Yes | 1 to 20 tables, run in order | |
| `verify.command.name` | Yes | 1 to 32 lowercase ASCII letters, digits, `_`, or `-`, starting with a letter, unique in the file | |
| `verify.command.run` | Yes | A command | |
| `verify.command.timeout` | No | A duration | `verify.timeout` |
| `test.template` | Yes | A command with `{file}` or `{name}`, as below | |
| `test.timeout` | No | A duration | `"5m"` |
| `files.test`, `files.build`, `files.other` | No | Up to 200 patterns each, as below | The defaults below |
| `environment.allow` | No | Up to 100 variable names, as below | None beyond the built-in names |
| `queue.max_wait` | No | A duration | `"15m"` |

- **The version** is the integer `1`, and Malefica refuses the float `1.0`.
  JSON has one kind of number, so the schema cannot tell them apart.
- **Commands** run through `/bin/sh -c` in the worktree root, with standard input closed.
  A command is one line of plain text, at most 4096 bytes, with no control characters, so the trust prompt shows exactly what will run.
  Longer steps belong in a script in the repository.
- **Durations** are a whole number from 1, with no leading zero, followed by `s`, `m`, or `h`, and at most 24 hours: `"90s"`, `"10m"`, `"1h"`.
  The schema cannot check the 24-hour limit.
- **The verify gate** runs every `verify.command` in order, each of them even after one fails, and passes only when all of them exit 0 and no file's content changed while they ran ([many-agents](../decisions/many-agents.md)).
- **The test template** runs one TDD step.
  Malefica replaces `{file}` with the selected test file and `{name}` with the test name, each single-quoted, so the agent's selector reaches the command as one literal word.
  Each placeholder must therefore stand in plain shell text: not inside single quotes, double quotes, or backquotes, not right after `\` or `$`, and not in a comment.
  `pytest {file}::{name}` is accepted, and `pytest -k "{name}"` is rejected, because the quotes Malefica adds would end inside the ones already there.
  The schema checks only that a placeholder is present.
- **Environment names** are ASCII letters, digits, and `_`, not starting with a digit, at most 128 bytes.
  Every gate inherits `PATH`, `HOME`, `TMPDIR`, `TMP`, and `TEMP` when they are set, and nothing else unless it is listed.
  Names that look like credentials, such as any with a `TOKEN`, `SECRET`, `PASSWORD`, `CREDENTIAL`, `CREDENTIALS`, `JWT`, or `AUTH` segment, or containing `API_KEY`, `ACCESS_KEY`, or `PRIVATE_KEY`, and names starting with `MALEFICA_`, in any case, are refused.
  The schema cannot check those.
- **The queue limit** is how long a run waits for another gate in the same worktree to finish before it gives up ([many-agents](../decisions/many-agents.md)).
  The wait does not count against any timeout.

Trust covers each verify command's `name` and `run`, in order, the `test.template`, and every name a gate inherits ([project-trust](../decisions/project-trust.md), [gates-configuration](../decisions/gates-configuration.md)); changing any of them asks for trust again, and changing anything else does not.
[The command set digest](record-v1.md#the-command-set-digest) specifies exactly what is hashed.

## Problems

Malefica reads the whole file before using any of it.
Unknown keys, values of the wrong type, and values that break a rule above are each reported with the key, the entry for an array, and what to write instead, all at once, and none of the file is applied.
A file whose `version` is not `1` is reported for that alone, because the rest may follow another version's rules.

## File classes

Every file in the repository has one class, which decides the checks that judge it ([file-classes](../decisions/file-classes.md)):

| Class | Edit check | Commit check | Pull request check |
| :--- | :--- | :--- | :--- |
| Implementation | Judged | Judged | Judged |
| Test | Not judged | Judged | Judged |
| Build | Not judged | Judged | Judged |
| Other | Not judged | Not judged | Not judged |

A path takes the first class that matches:

1. A path under `.malefica/`, at the repository root, is other, whatever the lists say.
2. A path that matches a `files.test` pattern is test.
3. A path that matches a `files.build` pattern is build.
4. A path that matches a `files.other` pattern is other.
5. Every other path is implementation.

`files.test`, `files.build`, and `files.other` are each a list of patterns.
A list that is present replaces Malefica's defaults for that class, even when it is empty.
A list that is left out keeps the defaults below.
Each list holds at most 200 patterns.

Paths are matched as git lists them: relative to the repository root, with `/` between segments, and with no empty, `.`, or `..` segments.
Matching is case-sensitive, even on a file system that ignores case, so `README.MD` does not match `*.md`.

A pattern in `files.other` exempts the files it matches from every check, so the adoption report and the pull request check name every path that a change to `files` moves out of implementation ([gates-configuration](../decisions/gates-configuration.md)).

## Patterns, version 1

Malefica owns these matching rules, and they are fixed for `version = 1` of the file.
They are close to gitignore patterns and shell globs, but smaller, and syntax that those dialects give a meaning to is rejected rather than read literally.

A pattern is a list of segments separated by `/`:

| Syntax | Matches |
| :--- | :--- |
| `*` | Any run of characters within one segment, including none, and including a leading `.` |
| `?` | Exactly one character within one segment |
| `**`, as a whole segment | Zero or more segments; as the last segment, one or more |
| Any other character | Itself |

- **A pattern with no `/` matches a file name at any depth**, as if it began with `**/`.
  `*.md` matches `README.md` and `docs/guide.md`.
- **A pattern with a `/` is anchored at the repository root.**
  `docs/*.md` matches `docs/guide.md`, and not `site/docs/guide.md` or `docs/deep/guide.md`.
- **A trailing `**` matches what is inside a directory, and never the name itself.**
  `docs/**` matches `docs/guide.md` and `docs/a/b.png`, and not a file named `docs`.

A pattern is rejected, with its key, its position in the list, and the reason, when it:

- is empty, longer than 256 characters, or contains a control character;
- starts or ends with whitespace;
- contains `!`, `[`, `]`, `{`, `}`, or `\` anywhere;
- starts or ends with `/`;
- has an empty (`//`), `.`, or `..` segment; or
- uses `**` inside a segment, as in `src**` or `**.rs`.

One rejected pattern rejects the whole file, and Malefica applies none of it.

These rules leave out negation, character classes, brace alternation, and escapes.
List each alternative as its own pattern.
A file name that contains a reserved character, such as a route file `app/[id]/page.tsx`, is matched with `?` or `*` in that position, as in `app/?id?/page.tsx` or `app/*/page.tsx`.

## What `malefica init` writes

When `.malefica/config/` does not exist, `malefica init` writes `gates.toml` from the files at the repository root, and never replaces a file (decided on [#12](https://github.com/vixygrey/malefica-mcp/issues/12) and [#144](https://github.com/vixygrey/malefica-mcp/issues/144)).
It only reads those files and runs nothing, so detecting commands never runs a project's code ([project-trust](../decisions/project-trust.md)).

| Language | Found by | Verify commands | Test template |
| :--- | :--- | :--- | :--- |
| Rust | `Cargo.toml` | `rust-test`: `cargo test --locked`; `rust-lint`: `cargo clippy --locked -- -D warnings` | `cargo test --locked {name}` |
| Go | `go.mod` | `go-test`: `go test ./...` | `go test ./... -run {name}` |
| Python | `pytest.ini`, `pyproject.toml` with `[tool.pytest.ini_options]`, `setup.cfg` with `[tool:pytest]`, `tox.ini` with `[pytest]`, or `conftest.py` | `python-test`: `python3 -m pytest` | `python3 -m pytest {file}::{name}` |
| JavaScript | `package.json` with a `test` script other than the one `npm init` writes | `javascript-test`: `npm test` | `npm test -- {file}` |

Each language found adds its verify commands, in the order of the table, and the first one found gives the test template.
The JavaScript template is the weakest, because test runners select tests differently, so check it, and the adoption report shows it in full.
`init` also writes the default file classes below, and `rules.toml` with every default ([rules.md](rules.md)).
It records the SHA-256 of each command it wrote in a `detected` entry ([project-trust](../decisions/project-trust.md)), so the adoption report warns about each command a person changed before the adoption merged.
When it finds none of these files, it writes no settings and says to write `gates.toml` by hand.

## Default file classes

These are the lists Malefica uses for each list a project leaves out, and the lists `malefica init` writes.
A release that changes them says so in its notes.

```toml
[files]
test = [
    "**/test/**",
    "**/tests/**",
    "**/__tests__/**",
    "**/__mocks__/**",
    "**/e2e/**",
    "**/benches/**",
    "**/testdata/**",
    "**/spec/**",
    "**/src/androidTest/**",
    "**/Tests/**",
    "**/*.Tests/**",
    "tests.rs",
    "*_test.go",
    "test_*.py",
    "*_test.py",
    "conftest.py",
    "tests.py",
    "*Test.java",
    "*Test.kt",
    "*Tests.kt",
    "*_spec.rb",
    "*_test.rb",
    "*Tests.cs",
    "*Test.cs",
    "*Tests.swift",
    "*Test.php",
    "*Spec.scala",
    "*Test.scala",
    "*_test.cc",
    "*_test.cpp",
    "*_unittest.cc",
    "*.test.js",
    "*.test.jsx",
    "*.test.ts",
    "*.test.tsx",
    "*.test.mjs",
    "*.test.cjs",
    "*.test.mts",
    "*.test.cts",
    "*.spec.js",
    "*.spec.jsx",
    "*.spec.ts",
    "*.spec.tsx",
    "*.spec.mjs",
    "*.spec.cjs",
    "*.spec.mts",
    "*.spec.cts",
]
build = [
    "*.toml",
    "*.json",
    "*.jsonc",
    "*.yaml",
    "*.yml",
    "*.ini",
    "*.cfg",
    ".*rc",
    "*.lock",
    ".gitattributes",
    "build.rs",
    "bun.lockb",
    "go.mod",
    "go.sum",
    "requirements*.txt",
    "Pipfile",
    "setup.py",
    "Gemfile",
    "pom.xml",
    "*.gradle",
    "*.gradle.kts",
    "build.sbt",
    "Package.swift",
    "*.csproj",
    "*.sln",
    "Directory.Build.props",
    "CMakeLists.txt",
    "*.cmake",
    "meson.build",
    "Makefile",
]
other = [
    "*.md",
    "*.markdown",
    "*.rst",
    "*.adoc",
    "*.txt",
    "*.png",
    "*.jpg",
    "*.jpeg",
    "*.gif",
    "*.webp",
    "*.avif",
    "*.bmp",
    "*.ico",
    "*.woff",
    "*.woff2",
    "*.ttf",
    "*.otf",
    "*.eot",
    "*.pdf",
    "LICENSE",
    "LICENSE-*",
    "COPYING",
    "NOTICE",
    "AUTHORS",
    "CODEOWNERS",
    ".gitignore",
    ".editorconfig",
    ".mailmap",
    ".git-blame-ignore-revs",
]
```

The defaults follow three rules ([file-classes](../decisions/file-classes.md)):

- **`test`** covers the conventions test runners use, narrowly, because a test file skips the edit check.
  It does not cover project conventions, such as Rust test modules kept in sibling `*_tests.rs` files; a project that uses one adds it to its own `files.test`.
- **`build`** covers manifests, lockfiles, build scripts, and common configuration formats.
  A build file needs no failing test before an edit, but a passing run must observe it before a commit.
  `.gitattributes` is build, because it decides how git stores file content.
- **`other`** covers documentation, assets, licenses, and repository metadata.
  Each pattern names a file type that cannot carry program logic, and none names a directory, so code under `docs/` or `.github/` is still judged.
  SVG images and MDX documents can hold scripts, so they are implementation unless a project lists them.
