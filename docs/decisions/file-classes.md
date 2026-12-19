---
status: accepted
date: 2026-12-13
area: evidence
scope: repo
---

# File classes

Every file is implementation unless the project declares it test, build, or other, over judging only known source extensions.
Code in any language is judged, and build files must be observed passing.
The cost is a failing test before editing an unfamiliar file type with no logic, until the project lists it as other.

## Decision

| Class | Edit check | Commit and pull request checks |
| :--- | :--- | :--- |
| Implementation | An open TDD cycle at red or green covers it | A passing run observed its content |
| Test, build | Not judged | A passing run observed its content |
| Other | Not judged | Not judged |

- A path takes the first matching class: under `.malefica/`, other; then `files.test`, `files.build`, `files.other`; else implementation.
- Patterns in `other` name file types that cannot carry program logic, never directories.
- `init` writes the default lists into `gates.toml` ([formats/gates.md](../formats/gates.md#default-file-classes)).

## Options considered

- **Judged by default (chosen):** no extension list to maintain.
- **Only known source extensions:** code in unlisted languages, such as Vue or SQL, goes unchecked.
- **No default `other` list:** a README would need a failing test before every edit.

## Consequences

- A list replaces its defaults, so changing one means restating it; improved defaults arrive only through a reviewed edit.
- Listing source as other exempts it; the pull request check names every path a `files` change moves out of implementation.

## History

- 2026-12-13: decided as ADR-0011, partly superseded by ADR-0012; [its last text](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0011-file-classes.md).
- 2026-12-19: moved from ADR-0011 to this topic file (#152).
