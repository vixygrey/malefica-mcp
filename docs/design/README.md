# Design

*How Malefica works.*

This document describes the mechanism behind each decision in [docs/decisions/](../decisions/README.md): what Malefica does, with the values, names, and limits a contributor needs.
Each section follows the decision record it belongs to, and the record says why.
The requirements on those formats are in [docs/requirements/](../requirements/README.md), and the byte-level formats are in [formats/record.md](../formats/record.md), [formats/slice.md](../formats/slice.md), [formats/gates.md](../formats/gates.md), and [formats/rules.md](../formats/rules.md), and the pull request workflows in [pull-request-workflows.md](../pull-request-workflows.md); this document links them rather than repeating them.

Design that isn't built yet opens with `> **Target design, not built:** #N.`, naming the issue that builds it; the change that builds it removes the marker.

<!-- tend:design -->

| Design | Status |
| :--- | :--- |
| [Branch protection](branch-protection.md) | partly-built |
| [Evidence record](evidence-record.md) | built |
| [Evidence slices](evidence-slices.md) | built |
| [File classes](file-classes.md) | partly-built |
| [Gates configuration](gates-configuration.md) | built |
| [Git only](git-only.md) | built |
| [Host adapters](host-adapters.md) | partly-built |
| [Identity](identity.md) | built |
| [Many agents](many-agents.md) | partly-built |
| [Project trust](project-trust.md) | built |
| [Protected directory](protected-directory.md) | built |
| [Pull request check](pull-request-check.md) | partly-built |
| [Red records](red-records.md) | partly-built |
| [Settings from the base](settings-from-the-base.md) | partly-built |
| [Signing the pull request result](pull-request-signing.md) | planned |
| [Slice disclosure](slice-disclosure.md) | partly-built |
| [Supported platforms](supported-platforms.md) | built |
| [Verification and provenance layer](verification-and-provenance-layer.md) | partly-built |

<!-- /tend:design -->
