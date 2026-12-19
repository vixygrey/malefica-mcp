<!-- markdownlint-disable MD013 -->

# Malefica Vision

**Proof, not testimony.**
*Agents testify. Malefica observes.*

## The North Star

Malefica exists so that anyone reviewing agent-written code can tell, from evidence rather than the agent's word, whether that code was tested.

> **Make every change an agent calls tested provably so, without replacing the agent, the host, or the planning tools you already use.**

## Where Malefica sits

Coding agents report their own work, and their reports are testimony.
"All tests pass" is a sentence a model can write whether or not a test ever ran.
Planning and spec workflows are well served already: Spec Kit, OpenSpec, BMAD, and GSD are free, and agent hosts ship their own skills.
Malefica competes with none of them.

Malefica sits underneath all of them.
It runs the project's committed test commands itself and observes the exit code.
It blocks code that no observed failing test asked for, and commits whose content no passing run observed.
It keeps a record that only it writes, and it puts a redacted slice of that record beside every commit for reviewers to check.
None of that gets better as models get smarter, because it is about what happened on the machine, not about the quality of the reasoning.

Malefica's sibling, [Hexward](https://github.com/vixygrey/hexward-mcp), helps the agent change code correctly.
Malefica records what was tested.
Each works without the other, and they are better together.

## What We Believe

- **Observation beats testimony.** The only result Malefica trusts is one it saw: a command it ran, from a file the project committed, with an exit code it observed. Everything else is a claim.
- **Evidence binds to content.** A passing run counts for the exact files it ran against. If the code changed afterwards, the evidence no longer covers it.
- **Failures stay on the record.** A record of only passes would let retrying until green hide every failure, so failures and refusals are kept too.
- **Private by default.** What leaves the machine is what a reviewer needs: evidence about the files in the commit. Nothing about uncommitted files, not even their names, is shared.
- **Agents are not trusted, and neither are their settings.** Anything an agent can edit, it eventually will. Settings take effect only once committed, judged by the rules already merged, and the commands Malefica runs need the developer's trust first.
- **Honest about limits.** The record is tamper-evident, not tamper-proof, until its heads are signed. Slices are self-reported until then. Malefica says so wherever it matters.
- **Plain where it matters.** Models and people who must act get plain words. The tribunal theme lives only where a person is informed, never asked.
- **Small and complete.** Eight tools, a few skills, one job. A feature that helps an agent plan, design, or review belongs in another tool.
- **Measure, don't assume.** The Trials, the eval suite, try every way of cheating that Malefica claims to stop. The Jury, the outcome benchmark, decides whether Malefica makes a measurable difference. Claims wait for results.

## What Malefica Is Not

- Not a planning, spec, or workflow framework. It works beneath them, and it never reads their files.
- Not an agent, a host, or a model router. It never calls a model.
- Not a code editor or code index. That is Hexward's job.
- Not a code reviewer or security scanner. Those produce findings, not evidence.
- Not a CI system. It adds one pull request check and works inside the CI a project already has.
- Not a compliance certification. It produces evidence a regulated team can use. It certifies nothing.

## How We Judge Our Work

A feature belongs in Malefica only if it produces, stores, checks, or presents evidence that the server observed ([verification-and-provenance-layer](decisions/verification-and-provenance-layer.md)).
Among the features that pass that test, a change should make Malefica better on at least one of these axes, and any cost on another is stated and accepted on purpose:

- **Proven:** more of what agents claim is backed by observed evidence.
- **Hard to fake:** fewer ways for an agent to pass a check without doing the work.
- **Private:** less leaves the machine, and nothing that was never committed.
- **Out of the way:** honest agents and developers are slowed as little as possible.
- **Clear:** a reviewer can see what was observed, what was not, and why.

## The Outcome We Want

A developer runs `malefica init` in a project they already have, confirms the commands it found, and keeps using the agents and tools they like.
Their agents find that code only lands after a failing test asked for it, and that "tests pass" means a passing run was actually observed.
A reviewer opens a pull request and sees which runs observed the code, which checks ran, and where anything is missing, without taking the agent's word for any of it.
That is the whole product.
