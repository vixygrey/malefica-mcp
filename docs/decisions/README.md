<!-- markdownlint-disable MD013 -->

# Edicts

*The decision records.*

Each edict records one design decision: the context, the decision, and its consequences.
Documents cite edicts by their plain id (for example "ADR-0002"), and file names stay as they are.
An edict changes only through a new one that supersedes it.
To add one, copy [0000-template.md](0000-template.md) to the next number and add a row below.
Number 0010 is reserved for the decision on the key that signs chain heads, which [#40](https://github.com/vixygrey/malefica-mcp/issues/40) writes and [ADR-0009](0009-in-toto-evidence.md) already cites.

| ADR | Decision | Status |
| :--- | :--- | :--- |
| [0001](0001-verification-and-provenance-layer.md) | Malefica is a verification and provenance layer, not a workflow framework | Accepted |
| [0002](0002-evidence-record.md) | The evidence record is a local hash-chained log, anchored in commit trailers | Accepted, partly superseded by ADR-0011: the commit check also judges build files. Partly superseded by ADR-0012: `config` describes the base's settings, and entries gain `base`. Partly superseded by ADR-0013: a commit without a trailer no longer fails on its own. Partly superseded by ADR-0016: red records its selector and skip-marker counts |
| [0003](0003-evidence-slices.md) | Evidence travels with each commit as a redacted slice, judged by the base branch's rules | Accepted, partly superseded by ADR-0009: the test job no longer signs, and forks stay unsigned for a new reason. Partly superseded by ADR-0011: the pull request check also judges build files. Partly superseded by ADR-0012: rule 1 reads settings from the base branch. Partly superseded by ADR-0013: `hook pre-push` and `evidence commit`. Partly superseded by ADR-0015: rule 4 protects all of `.malefica/`. Partly superseded by ADR-0017: what a slice discloses. Partly superseded by ADR-0018: the pull request check judges the files the pull request changed. Partly superseded by ADR-0020: `evidence commit` commits with git. Partly superseded by ADR-0022: `hook post-commit` |
| [0004](0004-project-trust.md) | Malefica runs no project command until the developer trusts it | Accepted, partly superseded by ADR-0012: local runs trust the base's commands, and the base is chosen like trust |
| [0005](0005-identity.md) | Malefica has a tribunal identity, plain wherever a model reads or a person must act | Accepted, partly superseded by ADR-0013: two new commands |
| [0006](0006-many-agents.md) | Many agents can work in one repository, and evidence still binds to what each run saw | Accepted |
| [0007](0007-gates-configuration.md) | `gates.toml` names the commands that produce evidence and the files they judge | Accepted |
| [0008](0008-branch-protection.md) | Malefica reports whether branch protection still guards the base branch | Proposed |
| [0009](0009-in-toto-evidence.md) | The pull request check's result is a signed in-toto statement, and phase 2 signs a chain head at every slice | Accepted, partly superseded by ADR-0018: the final-code properties cover the files the pull request changed |
| [0011](0011-file-classes.md) | Every file is judged unless it is declared other, and build files must be observed passing | Accepted. ADR-0012 closes the local limit in its consequences |
| [0012](0012-settings-from-the-base.md) | Local checks read settings from the base branch, not HEAD | Accepted |
| [0013](0013-jujutsu-repositories.md) | Colocated Jujutsu repositories are supported, with the commit check also at push time | Accepted, partly superseded by ADR-0020: git only, keeping `hook pre-push`, `evidence commit`, the trailer rule, and the `.jj/` protection |
| [0014](0014-record-decisions.md) | Malefica records its design decisions as numbered ADRs | Accepted |
| [0015](0015-malefica-directory-protected.md) | The edit check protects all of `.malefica/`, not only its settings and evidence | Accepted |
| [0016](0016-red-records-selector-and-markers.md) | A red step records its test selector and skip-marker counts, so green can be checked from the record | Accepted |
| [0017](0017-slices-disclose-committed-paths.md) | A slice discloses evidence about every path its commit or the base publishes | Accepted, partly superseded by ADR-0019: runs on published history are disclosed too |
| [0018](0018-judge-what-the-pull-request-changed.md) | The pull request check judges the files the pull request changed, at its head | Accepted |
| [0019](0019-disclose-runs-on-published-history.md) | A slice discloses a run whose HEAD is in the history it is committed on | Accepted |
| [0020](0020-git-only.md) | Malefica supports git only, and Jujutsu repositories are not a supported setup | Accepted |
| [0021](0021-supported-platforms.md) | Malefica ships for macOS arm64 and static musl Linux, and every platform passes CI before a release | Accepted |
| [0022](0022-post-commit-keeps-slices.md) | A post-commit hook keeps a partial commit's slices in the index | Accepted |
