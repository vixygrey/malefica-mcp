---
spec: settings-source
paths: [crates/malefica/src/base_config*.rs]
anchored: true
type: security
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# Where the settings come from

## Purpose

Malefica reads `.malefica/config/gates.toml` and `rules.toml` from one commit, the base a person chose or `HEAD`, so a change to the settings takes effect only once it is merged.
In these requirements, the reader is Malefica.
These requirements say which commit that is, and what happens to settings that differ from it.
[gates-format](gates-format.md) and [rules-format](rules-format.md) say how each file is read, and [docs/formats/gates.md](../formats/gates.md#where-the-file-is-read-from) is the byte-level reference.

## Requirements

- **SOURCE-1:** The reader MUST read `gates.toml` only from a commit: the base a person last chose with `malefica trust --base`, otherwise `HEAD`, and never from the working tree.
  Test: `base_config::tests::uncommitted_settings_are_never_read`, `base_config::tests::with_no_base_settings_come_from_head_and_nothing_is_pending`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **SOURCE-2:** When a base is chosen and the tree of `.malefica/config/` at `HEAD` differs from the base's, the reader MUST show in `malefica status` that the settings at `HEAD` are pending.
  Test: `base_config::tests::a_settings_change_on_head_is_pending_and_never_applied`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **SOURCE-3:** When a base is chosen and the tree of `.malefica/config/` at `HEAD` differs from the base's, the reader MUST NOT apply the difference.
  Test: `base_config::tests::a_settings_change_on_head_is_pending_and_never_applied`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **SOURCE-4:** If the commit SOURCE-1 reads from has no `gates.toml`, the reader MUST treat the repository as not configured, so no gate runs.
  Test: `base_config::tests::a_base_without_settings_is_not_configured_and_says_to_merge`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **SOURCE-5:** The reader MUST read `rules.toml` from the commit SOURCE-1 reads `gates.toml` from, and never from the working tree.
  Test: `base_config::tests::rules_come_from_the_base_and_head_changes_are_pending`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **SOURCE-6:** The reader MUST NOT let the working tree, the environment, or the command line change any value read from `rules.toml`, except by choosing the base under SOURCE-1.
  Test: `base_config::tests::rules_come_from_the_base_and_head_changes_are_pending`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)
- **SOURCE-7:** If the commit SOURCE-1 reads from has no `rules.toml`, the reader MUST give every setting its default.
  Test: `base_config::tests::without_rules_toml_every_rule_is_the_default`
  Why: [settings-from-the-base](../decisions/settings-from-the-base.md)

## Non-goals

- Changing the settings from the working tree, the environment, or the command line; only the committed files count.
- Applying settings before they reach the base.

## Related decisions

- [settings-from-the-base](../decisions/settings-from-the-base.md)
- [gates-configuration](../decisions/gates-configuration.md)

## History

- 2026-12-24: first recorded, from GATES-1, GATES-2, GATES-16, and GATES-17 in [gates-format](gates-format.md), and RULES-1 and RULES-2 in [rules-format](rules-format.md), which it split from; and after the cold read, SOURCE-1 to SOURCE-3, SOURCE-6, and SOURCE-7 say more exactly which base, which difference, and which commit they mean (#207).
