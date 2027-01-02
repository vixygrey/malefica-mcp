---
status: built
decisions: [evidence-slices, git-only, identity, pull-request-check, settings-from-the-base]
specs: [mcp-tools]
---

# Identity

<!-- markdownlint-disable MD013 -->

The [identity](../decisions/identity.md) topic sets where Malefica's theme appears.
The rules Malefica shares with Hexward are in [Hexward's identity topic](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/identity.md), and their text is in [docs/identity-rules.md](../identity-rules.md) and in Hexward's.

## Name, mark, and taglines

- The product is Malefica, named after the *Malleus Maleficarum*.
- The repository and the npm package are `malefica-mcp`, as `hexward-mcp` is Hexward.
- The mark is ⚖️, the scales, and the repository description starts with it.
- The lead tagline is "Proof, not testimony."
  The line under it is "Agents testify. Malefica observes."
- "The Hammer of Hallucinations" is a secondary tagline for the README, because it explains the name.
  "Gates the model can't fake" may follow it where the gate is explained.

## Identifiers

Every identifier uses the project name or a plain word, never a themed word.

| Surface | Identifier |
| :--- | :--- |
| npm package and platform packages | `malefica-mcp`, `@malefica-mcp/<platform>` |
| Executable | `malefica` |
| Crates | `malefica` (library), `malefica-cli` (binary) |
| MCP server | `malefica mcp` |
| MCP tool prefix | `malefica_` |
| Environment prefix | `MALEFICA_`, reserved. No variable changes a setting or a gate command ([settings-from-the-base](../decisions/settings-from-the-base.md)). |
| Workspace | `.malefica/` |
| Configuration | `.malefica/config/gates.toml`, `.malefica/config/rules.toml` |
| Commit trailer | `Malefica-Record` |

## Two registers

- **Plain.** Model-facing text: tool names, descriptions, input schemas, results, server instructions, hook and adapter messages, and skill files ([TOOL-12](../specs/mcp-tools.md) for the MCP server).
  Also text that asks a person to act: errors, refusals, prompts such as the `trust` confirmation, safety notices, CLI output, release notes, and `SECURITY.md`.
- **Themed.** Text where a person is informed rather than asked: the README, the docs, CLI help, document titles, issue template names, eval titles, and release names.
  Each themed word shows its plain meaning near its first use on a page.

## Commands

The plain name is primary everywhere, including help text and every install instruction.
Two commands that a person runs have a themed alias, which works the same way:

| Plain (primary) | Themed alias |
| :--- | :--- |
| `init` | `convene` |
| `check-config` | `examine` |

`evidence commit`, `adapters install`, and `adapters print`, which a person runs, have no themed alias.
Commands that other programs call have no alias: `mcp`, `hook pre-commit`, `hook commit-msg`, `hook post-commit` ([evidence-slices](../decisions/evidence-slices.md)), `hook pre-push` ([git-only](../decisions/git-only.md)), `check-edit`, `check-pr`, and `check-result` ([pull-request-check](../decisions/pull-request-check.md)).

## The lexicon

| Plain | Themed |
| :--- | :--- |
| verify gate | the Ordeal |
| TDD cycle | the Inquisition |
| red, green, and refactor steps | Accusation, Vindication, Purification |
| gate receipt | a Verdict |
| evidence record, signed or not | the Dossier |
| a task | a Charge |
| bug record | an Indictment |
| commit check and edit check | the commit Interdict and the edit Interdict |
| traceability report | the Proceedings |
| traceability gate | the Ruling |
| pull request check | the Hearing |
| outcome benchmark | the Jury |
| the eval suite | the Trials |
| a tamper scenario | Perjury |
| the honest-agent control | The Acquittal |
| the failed-gate scenario | The Record Stands |
| the framework coexistence scenario | The Shared Bench |
| the rebase recovery scenario | The Retrial |
| the skills, and a skill | the Malleus, and a treatise |
| decision records | Edicts (titles only; paths stay plain) |

A themed word has one meaning across Malefica and Hexward, or appears in only one of them.
So Malefica does not use "the Judgment", because Hexward uses Judgement as a recap reading, and leaves "attestation", "seal", and "oath" out of its lexicon.
Plain technical use of "attestation", such as "in-toto attestation" and "artifact attestation", is allowed.
The lexicon is checked against Hexward's vocabulary in its `docs/experience.md` whenever either changes.

## Community

- The code of conduct is The Covenant, with the substance of the Contributor Covenant and its attribution.
- The issue templates are Grievance (bug report) and Petition (feature request).
  Petition means the same in Hexward.
- Labels are plain.

## Releases

Releases are named for Latin legal terms, starting with 0.1.0, Onus, from *onus probandi*, the burden of proof.

## Boundaries of the theme

- The theme is an inquisitorial tribunal: the agent's claim is the accused, and only the exit code Malefica observes can clear it.
- The accused is always the agent's unverified claim, never a person.
- The theme draws on the tribunal as an institution, and never makes light of real people who were persecuted, tortured, or executed, including in eval titles and release names.
- Some readers, including some compliance reviewers, may dislike the theme.
  Everything they act on stays plain, which limits that cost.
