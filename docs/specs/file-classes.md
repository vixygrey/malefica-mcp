---
spec: file-classes
paths: [crates/malefica/src/file_class*.rs, crates/malefica/src/file_pattern*.rs]
anchored: true
type: functional
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
---

# File classes

## Purpose

The `files` lists in `.malefica/config/gates.toml` sort every path into a class, test, build, other, or implementation, and the gates treat each class by its own rules.
In these requirements, the reader is any program that reads the file, Malefica or another, as in [gates-format](gates-format.md).
The byte-level reference, with every default pattern, is [docs/formats/gates.md](../formats/gates.md).

## Requirements

- **CLASS-1:** The class of a path MUST be the first that matches, in this order: `other` for a path under `.malefica/` at the repository root; `test`, `build`, and `other` by their `files` lists; and `implementation` for every other path.
  Test: `file_class::prop_tests::a_path_takes_the_first_class_that_matches`
  Why: [file-classes](../decisions/file-classes.md)
- **CLASS-2:** The file patterns MUST each match case-sensitively against the path as git lists it: with no `/` it matches a file name at any depth, with a `/` it is anchored at the repository root, and a trailing `**` matches what is inside a directory, never the name itself.
  Test: `file_pattern::prop_tests::matching_agrees_with_the_reference_model`, `file_pattern::tests::matching_is_case_sensitive`
  Why: [file-classes](../decisions/file-classes.md)
- **CLASS-3:** The reader MUST reject a pattern that is empty, longer than 256 Unicode characters, holds a control character, `!`, `[`, `]`, `{`, `}`, or `\`, starts or ends with whitespace or `/`, has an empty, `.`, or `..` segment, or uses `**` inside a segment.
  Test: `file_pattern::tests::each_unsupported_form_is_rejected_with_its_reason`
  Why: [file-classes](../decisions/file-classes.md)
- **CLASS-4:** The `files` list of a class MUST replace that class's defaults when present, even when empty, and the defaults the reference publishes MUST apply when it is left out.
  Test: `file_class::tests::a_list_replaces_its_defaults_and_a_missing_list_keeps_them`
  Why: [gates-configuration](../decisions/gates-configuration.md)
- **CLASS-5:** When the reader rejects one pattern, the reader MUST reject the whole file.
  Test: `file_class::prop_tests::one_rejected_pattern_rejects_the_whole_settings`
  Why: [gates-configuration](../decisions/gates-configuration.md)

## Non-goals

- Negation, character classes, brace alternation, and escapes in patterns; each alternative is its own pattern.

## Related decisions

- [file-classes](../decisions/file-classes.md)
- [gates-configuration](../decisions/gates-configuration.md)

## History

- 2026-12-24: first recorded, from GATES-11 to GATES-13 in [gates-format](gates-format.md), which it split from (#203).
- 2026-12-24: CLASS-1 orders the classes without naming `other` twice as one step, and CLASS-1 and CLASS-3 split into CLASS-4 and CLASS-5, because each requirement should hold one testable behaviour (#195); [the old text](https://github.com/vixygrey/malefica-mcp/blob/8df95a3d1cc1af43f1bd777ccdb98a03167fe4b1/docs/requirements/file-classes.md).
