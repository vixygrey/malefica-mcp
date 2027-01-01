---
status: partly-built
decisions: [evidence-record, file-classes, many-agents, pull-request-check, settings-from-the-base]
specs: [file-classes, commit-check]
---

# File classes

<!-- markdownlint-disable MD013 -->

Every file has one class, which decides the checks that judge it ([file-classes](../decisions/file-classes.md)).
[formats/gates.md](../formats/gates.md#file-classes) specifies the order classes are matched in, the pattern rules, and the default lists.
The default lists are published with the `gates.toml` schema, and snapshot tests cover them.

- A passing run is a passing `tdd_step` (green or refactor) or `verify_gate` entry, matched by content ([evidence-record](../decisions/evidence-record.md)).
- The commit check needs a passing run to have observed each judged file's committed content ([COMMIT-4](../specs/commit-check.md)), and the pull request check needs one to have observed its content at the head ([pull-request-check](../decisions/pull-request-check.md)).
- The edit check judges an implementation file only; it needs an open TDD cycle at red or green that covers the file ([CYCLE-10](../specs/tdd-cycles.md), [many-agents](../decisions/many-agents.md)).
- A build file needs no failing test before an edit, because a test cannot sensibly fail before a lockfile changes, but a dependency update that breaks the tests cannot be committed.
- Because `build` comes before `other`, `requirements.txt` is a build file even though `other` covers `*.txt`.
- Configuration that encodes logic, such as a rules file in JSON, is a build file by default: it needs a passing run but no failing test first.
  A project that wants test-first for it removes that pattern from `build`.
- Unfamiliar file types that carry no logic, such as `.node-version`, need a failing test before an edit until the project adds them to `other`, and the adoption report shows each such file so the project can decide.
- A project that wrote the defaults into `gates.toml` keeps them as they were when it ran `init`, and a release that changes Malefica's defaults says so in its notes.
- Classes are only as strong as the settings rules that protect them.
  Local checks read the classes from the base, so a commit that loosens them, such as `files.other = ["**"]`, is pending and changes nothing until it is merged and fetched ([settings-from-the-base](../decisions/settings-from-the-base.md)).
  A pattern in `other` exempts everything it matches, so the adoption report and the pull request check name every path a `files` change moves out of implementation.
