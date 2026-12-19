<!-- markdownlint-disable MD013 -->

# Security Policy

Malefica is pre-release, but security reports are welcome at any stage.
For a tool whose job is evidence, a way to fake evidence is a security problem.

## Reporting a vulnerability

Report vulnerabilities privately through GitHub's private vulnerability reporting on this repository, not in a public issue.
Include the affected version or commit, the steps to reproduce, and the impact you observed.

You can expect an acknowledgement within a week.

## What counts

Report it privately if you find a way to do any of these:

- Make a check pass without the work it requires: an edit, a commit, or a pull request that should be refused but is not.
- Change settings or gate commands in a way that takes effect without a standalone, reviewed commit, or that the pull request check judges by anything other than the base branch's rules.
- Make Malefica run a project command that the developer has not trusted.
- Alter, remove, or forge evidence in a way that the record's verification does not detect, beyond the documented limits below.
- Learn anything about an uncommitted file, including its name, from a shared slice.
- Get the pull request check to run code from a pull request, or to expose repository secrets.
- Cause Malefica to store source text, command output, command lines, or environment values in its record.

## Documented limits

The decision records name these limits, and they are not vulnerabilities on their own.
A report that shows one is easier to exploit than documented is still welcome.

- The evidence record is tamper-evident, not tamper-proof, until its chain heads are signed. Someone with local access can rewrite entries written after the last head that left the machine ([evidence-record](docs/decisions/evidence-record.md)).
- Evidence slices are self-reported by the contributor's runtime until signing arrives ([evidence-slices](docs/decisions/evidence-slices.md)).
- The edit check runs on host edit tools. A shell command can still change files; the commit check and the pull request check catch the result ([evidence-slices](docs/decisions/evidence-slices.md)).
- An agent with shell access can run a project's commands directly. Project trust closes the route around the host's approval, not the shell itself ([project-trust](docs/decisions/project-trust.md)).
- Session and client names in the record are self-reported and are never used for enforcement ([many-agents](docs/decisions/many-agents.md)).

## Supported versions

Until 1.0, only the latest release receives security fixes.
