<!-- markdownlint-disable MD013 -->

# The `gates.toml` format

This page specifies `.malefica/config/gates.toml`, so editors, CI, and tools without Malefica can check the file and apply it exactly as Malefica does.
[ADR-0007](decisions/0007-gates-configuration.md) decides what the file holds and why, and [ADR-0011](decisions/0011-file-classes.md) decides the file classes.
This page adds the details those decisions leave open, and does not change them.

So far it specifies the `files` table.
The other tables, `verify`, `test`, `environment`, and `queue`, are specified here as their parts of [#8](https://github.com/vixygrey/malefica-mcp/issues/8) land; until then, ADR-0007 describes them.

## File classes

Every file in the repository has one class, which decides the checks that judge it ([ADR-0011](decisions/0011-file-classes.md), section 1):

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

A pattern in `files.other` exempts the files it matches from every check, so the adoption report and the pull request check name every path that a change to `files` moves out of implementation ([ADR-0007](decisions/0007-gates-configuration.md)).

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

The defaults follow three rules ([ADR-0011](decisions/0011-file-classes.md), section 3):

- **`test`** covers the conventions test runners use, narrowly, because a test file skips the edit check.
  It does not cover project conventions, such as Rust test modules kept in sibling `*_tests.rs` files; a project that uses one adds it to its own `files.test`.
- **`build`** covers manifests, lockfiles, build scripts, and common configuration formats.
  A build file needs no failing test before an edit, but a passing run must observe it before a commit.
  `.gitattributes` is build, because it decides how git stores file content.
- **`other`** covers documentation, assets, licenses, and repository metadata.
  Each pattern names a file type that cannot carry program logic, and none names a directory, so code under `docs/` or `.github/` is still judged.
  SVG images and MDX documents can hold scripts, so they are implementation unless a project lists them.
