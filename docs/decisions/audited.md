---
status: accepted
area: process
scope: repo
sources: [NIST SP 800-218 v1.1, SLSA v1.0, SOC 2 CC8.1, ISO/IEC 27001:2022]
adopted: 2027-01-02
---

# Audited

Malefica follows Muniment's audited profile, because teams in regulated organisations review it as a supplier before relying on its record as evidence, rather than leaving that proof to be rebuilt when the first review comes.
The cost is the threat model, documents, checks, and release evidence the profile switches on.

## Decision

- Malefica follows Muniment's [audited profile](https://github.com/vixygrey/muniment/blob/main/docs/decisions/audited-profile.md).
- Its auditors are its buyers' security and compliance reviewers, assessing it as a supplier, against:
  - NIST SP 800-218 v1.1 (SSDF), for testing executable code (PW.8) and keeping provenance (PS.3);
  - SLSA v1.0, the frame buyers use for provenance, which the record and slices carry from builds to tests;
  - SOC 2's CC8.1, change management, and ISO/IEC 27001:2022's Annex A controls 8.25 to 8.29 inclusive, secure development, which buyers meet with Malefica's evidence.
- Malefica certifies nothing: it answers to these as a supplier, not on its buyers' behalf.

## Options considered

- **The audited profile (chosen):** Malefica's pitch is provable verification, so its own process is the first thing a buyer checks.
- **No profile:** the proof would be rebuilt when the first review comes.

## Consequences

- Malefica has no tagged release before `adopted`, so no evidence is owed for any past release.
- If Malefica is ever made available commercially, a change to this record adds the EU Cyber Resilience Act, Regulation (EU) 2024/2847, to its sources.

## History

- 2027-01-02: first recorded (#188).
