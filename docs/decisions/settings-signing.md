---
status: accepted
area: configuration
scope: repo
---

# Settings signing

When `settings.signed_by` names an allowed-signers file, Malefica counts a settings commit, one changing `.malefica/config/`, only if `git verify-commit` finds it signed by a listed key, over trusting review alone.
A key kept from agents is the one layer telling a person's settings change from an agent's.
The cost is key management, so it is off by default.

## Decision

- A plain root-relative path names it, under `.malefica/config/` and not `gates.toml` or `rules.toml`, so changing it is a settings change.
- It is a regular file in the commit holding the rest of the settings; a working-tree copy never counts.
- When the base sets it, the pull request check judges the pull request's settings commits against the base's file.
- Locally, each settings commit the base moves forward over is judged against its first parent's file, so a commit can't add the key that signs it.
- A merge is a settings commit only where its settings differ from every parent's, so merging a signed change needs none.
- Only git reads the file, as `gpg.ssh.allowedSignersFile`.

## Options considered

- **Signatures git checks against committed keys (chosen):** keys change only by a reviewed, signed commit.
- **Review alone:** shows a person approved a change, not that a person made it.
- **Malefica reading the file:** a second reader that could disagree with git.

## Consequences

- A base whose settings commits fail is refused until a person accepts it ([settings-from-the-base](settings-from-the-base.md)).
- An agent that can reach a listed key, as through an SSH agent, signs as a person (#39).

## History

- 2027-01-02: first recorded (#270).
