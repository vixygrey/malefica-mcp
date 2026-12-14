<!-- markdownlint-disable MD013 -->

# ADR-0005: Malefica has a tribunal identity, plain wherever a model reads or a person must act

**Status:** Accepted, partly superseded by [ADR-0013](0013-jujutsu-repositories.md): `hook pre-push` joins the commands other programs call, and `evidence commit` joins the commands people run, with no themed alias.
**Refs:** [ADR-0001](0001-verification-and-provenance-layer.md), [TrueNorth ADR-0024](https://github.com/vixygrey/truenorth-mcp/blob/24e28f74e06cd3ca7f8536f1f5155ae77469c52e/specs/adr/0024-malefica-identity.md), [Hexward ADR-0030](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/0030-full-occult-identity.md), [Hexward ADR-0031](https://github.com/vixygrey/hexward-mcp/blob/main/docs/decisions/0031-plain-where-it-matters.md)

## Context

TrueNorth ADR-0024 chose the name Malefica, after the *Malleus Maleficarum*, and an inquisitorial tribunal as the theme: the agent's claim is the accused, and only the exit code the server observes can acquit it.
That ADR was written for a rename of TrueNorth.
Malefica is now a new repository with a smaller product (ADR-0001), so several of its entries name features that no longer exist, and its identifiers assumed the old executable and layout.

Hexward, which runs beside Malefica in the same projects, shares a set of identity rules with Malefica (Hexward ADR-0031).
This ADR restates the identity for the new repository and carries those rules.

## Decision

### Name and mark

- The product is Malefica. The repository and npm package are `malefica-mcp`, as `hexward-mcp` is Hexward.
- The mark is ⚖️, the scales. The repository description starts with it.
- The lead tagline is "Proof, not testimony." The line under it is "Agents testify. Malefica observes."
- "The Hammer of Hallucinations" stays as a secondary tagline for the README, since it explains the name. "Gates the model can't fake" may follow it where the gate is explained.

### Identifiers

Every identifier uses the project name or a plain word, never a themed word.

| Surface | Identifier |
| :--- | :--- |
| npm package and platform packages | `malefica-mcp`, `@malefica-mcp/<platform>` |
| Executable | `malefica` |
| Crates | `malefica` (library), `malefica-cli` (binary) |
| MCP server | `malefica mcp` |
| MCP tool prefix | `malefica_` |
| Environment prefix | `MALEFICA_`, reserved. No variable changes a setting or a gate command (ADR-0003). |
| Workspace | `.malefica/` |
| Configuration | `.malefica/config/gates.toml`, `.malefica/config/rules.toml` |
| Commit trailer | `Malefica-Record` |

### Two registers

- **Plain.** Model-facing text: tool names, descriptions, input schemas, results, server instructions, hook and adapter messages, and skill files. Also text that asks a person to act: errors, refusals, prompts such as the `trust` confirmation, safety notices, CLI output, release notes, and `SECURITY.md`.
- **Themed.** Text where a person is informed rather than asked: the README, the docs, CLI help, document titles, issue template names, eval titles, and release names. Each themed word shows its plain meaning near its first use on a page.

### Commands

The plain name is primary everywhere, including help text and every install instruction.
Two commands that a person runs get a themed alias:

| Plain (primary) | Themed alias |
| :--- | :--- |
| `init` | `convene` |
| `check-config` | `examine` |

Commands that other programs call have no alias: `mcp`, `hook pre-commit`, `hook commit-msg`, `check-edit`, and `check-pr`.

### The lexicon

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
| decision records | Edicts (titles only, paths stay plain) |

Changes from TrueNorth ADR-0024:

- **Dropped:** the Docket (release plan), the Tribunal (project cockpit), Custody (writer lease, removed by ADR-0006), and the Canon (`CONVENTIONS.md`, see below).
- **Changed:** the Dossier was "signed receipts bound to a commit". It is now the evidence record, which exists unsigned from the first release.
- **Avoided:** "the Judgment", because Hexward uses Judgement as a recap reading, and rule 10 below allows one meaning per word. "Attestation", "seal", and "oath" stay unused for the same reason.

### Community

- The code of conduct is The Covenant, with the substance of the Contributor Covenant and its attribution.
- The issue templates are Grievance (bug report) and Petition (feature request). Petition means the same in Hexward.
- Labels are plain.

### Releases

Releases are named for Latin legal terms, starting with 0.1.0, Onus, from *onus probandi*, the burden of proof.

### Shared identity rules

Malefica follows the identity rules it shares with Hexward, word for word as Hexward's `AGENTS.md` states them.
Malefica keeps them in its own `AGENTS.md`, the same file Hexward uses, so a contributor finds them in the same place in both repositories.
A change to them is made in both repositories together.

1. Identifiers stay plain. Package, crate, executable, file, and directory names, configuration keys, environment variables, tool names, JSON fields, and error codes use the project name or a plain word, never a themed word.
2. Model-facing text stays plain. Tool names, tool descriptions, input schemas, tool results, resource contents, and hook messages contain no themed word.
3. Plain command names are primary. Help text, shell completions, and documents lead with the plain name, and a themed name is only an alias that works the same way.
4. Install and setup instructions use only the plain command name, because people copy them from registries and host documentation.
5. Commands that other programs call have no themed alias.
6. Labels are plain. Use the GitHub default name where one exists, so `good first issue` and `help wanted` keep working.
7. Text that asks a person to act is plain in every voice. Errors, approval prompts, and safety notices contain no themed word. A glyph may stay when it has an ASCII fallback and states nothing the text does not also state. A label on a value the person reads, not follows, may keep its themed name, as Hexward's true name does.
8. The theme lives where a person is informed rather than asked: status, feeds, recaps, idle messages, document titles, issue template names, and release names.
9. Every themed word has a plain meaning, shown near its first use on a page.
10. A themed word has one meaning across both projects, or appears in only one of them.
11. The theme never makes light of real people who were persecuted, tortured, or executed.

### Boundaries of the theme

- The accused is always the agent's unverified claim, never a person.
- The theme draws on the tribunal as an institution. Rule 11 holds everywhere, including eval titles and release names.

## Consequences

- A person who knows Hexward knows where Malefica's theme appears and where it does not.
- Hexward's `AGENTS.md` says Malefica keeps the shared rules in `CONVENTIONS.md`. That line changes to `AGENTS.md` when Hexward updates its references to TrueNorth.
- Some readers, including some compliance reviewers, may dislike the theme. Everything they act on stays plain, which limits that cost.
