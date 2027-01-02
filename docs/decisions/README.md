<!-- markdownlint-disable MD013 -->

# Edicts

*The decision records.*

Each file records Malefica's current decision on one topic, in the format Muniment's [decision-records](https://github.com/vixygrey/muniment/blob/main/docs/decisions/decision-records.md) sets out.
The rules every repository on the estate follows are estate-wide and live in [Muniment's decision records](https://github.com/vixygrey/muniment/tree/main/docs/decisions); Malefica keeps no copy.
How each decision works is in [docs/design/](../design/README.md).
Write a record only for a decision above the threshold that record sets: copy [_template.md](_template.md) to `<topic>.md`, then run `hedgewitch tend --index` to write its row in the table below, which Hedgewitch generates.

<!-- tend:topics -->

| Topic | Area | Scope | Status |
| :--- | :--- | :--- | :--- |
| [Audited](audited.md) | process | repo | Accepted |
| [Branch protection](branch-protection.md) | ci | repo | Proposed |
| [Evidence record](evidence-record.md) | evidence | repo | Accepted |
| [Evidence slices](evidence-slices.md) | slices | repo | Accepted |
| [File classes](file-classes.md) | evidence | repo | Accepted |
| [Gates configuration](gates-configuration.md) | configuration | repo | Accepted |
| [Git only](git-only.md) | vcs | repo | Accepted |
| [Host adapters](host-adapters.md) | adapters | repo | Accepted |
| [Identity](identity.md) | identity | repo | Accepted |
| [Many agents](many-agents.md) | concurrency | repo | Accepted |
| [Project trust](project-trust.md) | safety | repo | Accepted |
| [Protected directory](protected-directory.md) | safety | repo | Accepted |
| [Pull request check](pull-request-check.md) | ci | repo | Accepted |
| [Red records](red-records.md) | evidence | repo | Accepted |
| [Rules configuration](rules-configuration.md) | configuration | repo | Accepted |
| [Settings from the base](settings-from-the-base.md) | configuration | repo | Accepted |
| [Settings schemas](settings-schemas.md) | configuration | repo | Accepted |
| [Settings signing](settings-signing.md) | configuration | repo | Accepted |
| [Slice disclosure](slice-disclosure.md) | slices | repo | Accepted |
| [Supported platforms](supported-platforms.md) | platforms | repo | Accepted |
| [Verification and provenance layer](verification-and-provenance-layer.md) | scope | repo | Accepted |

<!-- /tend:topics -->

## Former numbers

Malefica's numbered records, and the topic each now lives in.
Each link in the first column is the record's last text.

| Former record | Now |
| :--- | :--- |
| [ADR-0001](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0001-verification-and-provenance-layer.md) | [Verification and provenance layer](verification-and-provenance-layer.md) |
| [ADR-0002](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0002-evidence-record.md) | [Evidence record](evidence-record.md) |
| [ADR-0003](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0003-evidence-slices.md) | [Evidence slices](evidence-slices.md) |
| [ADR-0004](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0004-project-trust.md) | [Project trust](project-trust.md) |
| [ADR-0005](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0005-identity.md) | [Identity](identity.md) |
| [ADR-0006](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0006-many-agents.md) | [Many agents](many-agents.md) |
| [ADR-0007](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0007-gates-configuration.md) | [Gates configuration](gates-configuration.md) |
| [ADR-0008](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0008-branch-protection.md) | [Branch protection](branch-protection.md) |
| [ADR-0009](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0009-in-toto-evidence.md) | [Pull request check](pull-request-check.md) |
| ADR-0010 | Reserved and never written; [#40](https://github.com/vixygrey/malefica-mcp/issues/40) records the key that signs chain heads |
| [ADR-0011](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0011-file-classes.md) | [File classes](file-classes.md) |
| [ADR-0012](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0012-settings-from-the-base.md) | [Settings from the base](settings-from-the-base.md) |
| [ADR-0013](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0013-jujutsu-repositories.md) | [Git only](git-only.md) |
| [ADR-0014](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0014-record-decisions.md) | Muniment's [decision-records](https://github.com/vixygrey/muniment/blob/main/docs/decisions/decision-records.md) |
| [ADR-0015](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0015-malefica-directory-protected.md) | [Protected directory](protected-directory.md) |
| [ADR-0016](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0016-red-records-selector-and-markers.md) | [Red records](red-records.md) |
| [ADR-0017](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0017-slices-disclose-committed-paths.md) | [Slice disclosure](slice-disclosure.md) |
| [ADR-0018](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0018-judge-what-the-pull-request-changed.md) | [Pull request check](pull-request-check.md) |
| [ADR-0019](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0019-disclose-runs-on-published-history.md) | [Slice disclosure](slice-disclosure.md) |
| [ADR-0020](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0020-git-only.md) | [Git only](git-only.md) |
| [ADR-0021](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0021-supported-platforms.md) | [Supported platforms](supported-platforms.md) |
| [ADR-0022](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0022-post-commit-keeps-slices.md) | [Evidence slices](evidence-slices.md) |
| [ADR-0023](https://github.com/vixygrey/malefica-mcp/blob/0d9256f405210f676b7101d8a82a396b3aa000aa/docs/decisions/0023-detected-entry.md) | [Project trust](project-trust.md) |
