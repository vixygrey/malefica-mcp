<!-- markdownlint-disable MD013 -->

# Specs

Malefica's requirements for the formats other tools read and for its behavior, one spec per file, in the format Muniment's [specs](https://github.com/vixygrey/muniment/blob/main/docs/decisions/specs.md) sets out.
Each requirement has an ID such as `SLICE-3`, says MUST, SHOULD, or MAY, and names the `Test:` that shows it, or a `Check:` where no test does yet.
Every spec is anchored: a pull request that changes a spec's `paths` also changes the spec, or one of its commits carries `Spec-unchanged: <spec>, <reason>`, and every `Test:` names a test that `cargo test --workspace -- --list` prints.
`cargo xtask check hedgewitch` checks both, in CI too ([docs/tooling.md](../tooling.md#checks)).
The byte-level reference for each format is in [docs/formats/](../formats/), and how Malefica uses the formats is in [docs/design/](../design/README.md).

## Specs

| Spec | Prefix | Requirements | Reference | Decisions |
| :--- | :--- | ---: | :--- | :--- |
| [Evidence record format](record-format.md) | `RECORD` | 13 | [record-v1.md](../formats/record-v1.md) | [evidence-record](../decisions/evidence-record.md), [red-records](../decisions/red-records.md) |
| [What a record entry ran, and on what](record-inputs.md) | `INPUT` | 5 | [record-v1.md](../formats/record-v1.md) | [evidence-record](../decisions/evidence-record.md), [project-trust](../decisions/project-trust.md) |
| [Evidence slice format](slice-format.md) | `SLICE` | 15 | [slice-v1.md](../formats/slice-v1.md) | [evidence-slices](../decisions/evidence-slices.md) |
| [What an evidence slice discloses](slice-disclosure.md) | `DISCLOSE` | 13 | [slice-v1.md](../formats/slice-v1.md) | [slice-disclosure](../decisions/slice-disclosure.md), [evidence-slices](../decisions/evidence-slices.md) |
| [The gates.toml format](gates-format.md) | `GATES` | 15 | [gates.md](../formats/gates.md) | [gates-configuration](../decisions/gates-configuration.md) |
| [File classes](file-classes.md) | `CLASS` | 5 | [gates.md](../formats/gates.md) | [file-classes](../decisions/file-classes.md), [gates-configuration](../decisions/gates-configuration.md) |
| [The rules.toml format](rules-format.md) | `RULES` | 14 | [rules.md](../formats/rules.md) | [settings-from-the-base](../decisions/settings-from-the-base.md), [slice-disclosure](../decisions/slice-disclosure.md) |
| [Signed settings commits](settings-signing.md) | `SIGNING` | 8 | [rules.md](../formats/rules.md) | [settings-from-the-base](../decisions/settings-from-the-base.md), [pull-request-check](../decisions/pull-request-check.md) |
| [The pull request result](pull-request-result.md) | `RESULT` | 14 | [pull-request-check.md](../design/pull-request-check.md) | [pull-request-check](../decisions/pull-request-check.md), [settings-from-the-base](../decisions/settings-from-the-base.md), [evidence-slices](../decisions/evidence-slices.md) |
| [Final code](final-code.md) | `FINAL` | 4 | [pull-request-check.md](../design/pull-request-check.md) | [pull-request-check](../decisions/pull-request-check.md), [evidence-slices](../decisions/evidence-slices.md), [many-agents](../decisions/many-agents.md) |
| [The result's statement](result-statement.md) | `STATEMENT` | 6 | [pull-request-check.md](../design/pull-request-check.md) | [pull-request-check](../decisions/pull-request-check.md) |
| [Record entries by kind](record-entries.md) | `ENTRY` | 6 | [record-v1.md](../formats/record-v1.md) | [evidence-record](../decisions/evidence-record.md), [red-records](../decisions/red-records.md) |
| [The local record store](record-store.md) | `STORE` | 3 | [record-v1.md](../formats/record-v1.md) | [evidence-record](../decisions/evidence-record.md) |
| [Record heads and trailers](record-heads.md) | `HEAD` | 5 | [record-v1.md](../formats/record-v1.md) | [evidence-record](../decisions/evidence-record.md), [git-only](../decisions/git-only.md) |
| [Merging slices](slice-merge.md) | `MERGE` | 3 | [slice-v1.md](../formats/slice-v1.md) | [evidence-slices](../decisions/evidence-slices.md) |
| [Where the settings come from](settings-source.md) | `SOURCE` | 7 | [gates.md](../formats/gates.md) | [settings-from-the-base](../decisions/settings-from-the-base.md), [gates-configuration](../decisions/gates-configuration.md) |
| [How the gates run](gate-runs.md) | `RUN` | 7 | [gates.md](../formats/gates.md) | [gates-configuration](../decisions/gates-configuration.md), [project-trust](../decisions/project-trust.md) |
| [The edit check at the host](edit-check.md) | `EDIT` | 15 | [host-adapters.md](../design/host-adapters.md) | [host-adapters](../decisions/host-adapters.md), [many-agents](../decisions/many-agents.md), [evidence-record](../decisions/evidence-record.md) |
| [Project trust](project-trust.md) | `TRUST` | 15 | [project-trust.md](../design/project-trust.md) | [project-trust](../decisions/project-trust.md), [settings-from-the-base](../decisions/settings-from-the-base.md), [many-agents](../decisions/many-agents.md) |
| [TDD cycles](tdd-cycles.md) | `CYCLE` | 11 | [many-agents.md](../design/many-agents.md) | [many-agents](../decisions/many-agents.md), [red-records](../decisions/red-records.md), [file-classes](../decisions/file-classes.md) |
| [Tampering between red and green](test-tamper.md) | `TAMPER` | 4 | [record-v1.md](../formats/record-v1.md) | [red-records](../decisions/red-records.md), [many-agents](../decisions/many-agents.md) |
| [Test selector](test-selector.md) | `SELECT` | 8 | [gates.md](../formats/gates.md) | [gates-configuration](../decisions/gates-configuration.md) |
| [The commit check](commit-check.md) | `COMMIT` | 9 | [evidence-record.md](../design/evidence-record.md) | [evidence-record](../decisions/evidence-record.md), [file-classes](../decisions/file-classes.md), [settings-from-the-base](../decisions/settings-from-the-base.md) |
| [What a commit refusal says](commit-refusals.md) | `REFUSE` | 4 | [evidence-record.md](../design/evidence-record.md) | [evidence-record](../decisions/evidence-record.md), [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md), [settings-from-the-base](../decisions/settings-from-the-base.md) |
| [The commit hooks](commit-hooks.md) | `HOOK` | 12 | [evidence-slices.md](../design/evidence-slices.md) | [evidence-slices](../decisions/evidence-slices.md), [evidence-record](../decisions/evidence-record.md), [settings-from-the-base](../decisions/settings-from-the-base.md) |
| [The push check](push-check.md) | `PUSH` | 11 | [git-only.md](../design/git-only.md) | [git-only](../decisions/git-only.md), [pull-request-check](../decisions/pull-request-check.md), [settings-from-the-base](../decisions/settings-from-the-base.md) |
| [The evidence commit](evidence-commit.md) | `EVIDENCE` | 6 | [git-only.md](../design/git-only.md) | [git-only](../decisions/git-only.md), [slice-disclosure](../decisions/slice-disclosure.md), [evidence-record](../decisions/evidence-record.md) |
| [The MCP tools](mcp-tools.md) | `TOOL` | 12 | [verification-and-provenance-layer.md](../design/verification-and-provenance-layer.md) | [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md), [many-agents](../decisions/many-agents.md), [identity](../decisions/identity.md) |
| [The MCP tool results](tool-results.md) | `REPLY` | 10 | [verification-and-provenance-layer.md](../design/verification-and-provenance-layer.md) | [verification-and-provenance-layer](../decisions/verification-and-provenance-layer.md), [evidence-record](../decisions/evidence-record.md), [project-trust](../decisions/project-trust.md) |
