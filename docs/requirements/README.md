<!-- markdownlint-disable MD013 -->

# Requirements

Malefica's requirements for the formats other tools read, one file per area, in the format Muniment's [requirement-areas](https://github.com/vixygrey/muniment/blob/main/docs/decisions/requirement-areas.md) sets out.
Each requirement has an ID such as `SLICE-3`, says MUST, SHOULD, or MAY, and names the `Test:` that shows it, or a `Check:` where no test does yet.
Every area is anchored: a pull request that changes an area's `paths` also changes the area, and every `Test:` names a test that `cargo test --workspace -- --list` prints.
`cargo xtask check hedgewitch` checks both, in CI too ([docs/tooling.md](../tooling.md#checks)).
The byte-level reference for each format is in [docs/formats/](../formats/), and how Malefica uses the formats is in [docs/design/](../design/README.md).

## Areas

| Area | Prefix | Requirements | Reference | Decisions |
| :--- | :--- | ---: | :--- | :--- |
| [Evidence record format](record-format.md) | `RECORD` | 15 | [record.md](../formats/record.md) | [evidence-record](../decisions/evidence-record.md), [red-records](../decisions/red-records.md) |
| [Evidence slice format](slice-format.md) | `SLICE` | 15 | [slice.md](../formats/slice.md) | [evidence-slices](../decisions/evidence-slices.md), [slice-disclosure](../decisions/slice-disclosure.md) |
| [The gates.toml format](gates-format.md) | `GATES` | 15 | [gates.md](../formats/gates.md) | [gates-configuration](../decisions/gates-configuration.md), [file-classes](../decisions/file-classes.md) |
| [The rules.toml format](rules-format.md) | `RULES` | 15 | [rules.md](../formats/rules.md) | [settings-from-the-base](../decisions/settings-from-the-base.md), [slice-disclosure](../decisions/slice-disclosure.md) |
| [The pull request result](pull-request-result.md) | `RESULT` | 15 | [pull-request-check.md](../design/pull-request-check.md) | [pull-request-check](../decisions/pull-request-check.md), [settings-from-the-base](../decisions/settings-from-the-base.md), [evidence-slices](../decisions/evidence-slices.md) |
