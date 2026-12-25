---
status: built
decisions: [evidence-slices, gates-configuration, many-agents, project-trust, settings-from-the-base]
specs: [gates-format, gate-runs]
---

# Gates configuration

<!-- markdownlint-disable MD013 -->

`.malefica/config/gates.toml` names the commands that produce evidence and the files they judge ([gates-configuration](../decisions/gates-configuration.md)).
[formats/gates.md](../formats/gates.md) specifies every key, limit, and default, the command and pattern rules, and what `malefica init` writes.

- Malefica parses the file with the `toml` crate into typed structs and validates it against the published schema, [gates.schema.json](../gates.schema.json), which editors and CI can also check the file against before Malefica reads it.
- The verify gate runs every command in the same worktree, and records each command's result as its own receipt in the `verify_gate` entry, so a reviewer sees which checks ran.
  A project that only runs tests lists one command.
- `verify.timeout` applies to each command, and a command may set its own `timeout`.
- The time a run waits for the gate queue does not count against any timeout ([many-agents](../decisions/many-agents.md)).
- `malefica init` detects the commands from the project's files, for example for `cargo test`, `go test`, or `pytest`, and writes the matching defaults; it runs nothing to detect them.
- Trust covers exactly the commands that run, so no separate allowlist limits which program a command may start ([project-trust](../decisions/project-trust.md)).
- File classes follow every settings protection: they are read only from a committed tree, a change to them is a commit on its own, and the pull request check uses the base branch's classes ([evidence-slices](../decisions/evidence-slices.md), [settings-from-the-base](../decisions/settings-from-the-base.md)).
  The adoption report and the pull request check name every path that a change to `files` moves out of the implementation class, whether into `test`, `build`, or `other`, so a reviewer cannot miss a directory being exempted.
- Editing a timeout or a file class never asks for trust, but a file class change is shown to reviewers.
