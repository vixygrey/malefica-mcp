//! The adoption report: what a pull request that adopts Malefica decides, for a
//! reviewer to check before it takes effect (the evidence-slices decision, the
//! gates-configuration decision, the pull-request-check decision, the project-trust
//! decision, decided on #108).
//!
//! A base with no `.malefica/config/` has no rules to judge by, so nothing is judged
//! and no result is produced. The report lists every command in full, warns where they
//! differ from what `malefica init` detected and about commands that cannot fail, lists
//! every setting that differs from its default and every path the classes move out of
//! implementation compared with Malefica's defaults, lists the CODEOWNERS rules the
//! pull request adds, and names any problem in the pull request's evidence slices.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::time::Duration;

use crate::file_class::{ClassKey, FileClass, FileClasses};
use crate::gate_environment::GateEnvironment;
use crate::gates_config::{
    DEFAULT_MAX_WAIT, DEFAULT_TEST_TIMEOUT, DEFAULT_VERIFY_TIMEOUT, GatesConfig,
};
use crate::record_entry::{ChainId, DetectedCommand, ObjectId};
use crate::record_hash::Sha256Digest;
use crate::rules_config::{Refusals, RulesConfig, Share, Time};

/// Where GitHub looks for CODEOWNERS, in the order it looks.
pub const CODEOWNERS_PATHS: [&str; 3] = [".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"];

/// The most items the report lists under one heading.
const MAX_LISTED: usize = 50;

/// One verify command, as the adoption sets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandLine {
    pub name: String,
    pub run: String,
    pub timeout: Duration,
}

/// What the settings an adoption adds decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decisions {
    pub verify: Vec<CommandLine>,
    pub template: String,
    pub test_timeout: Duration,
    /// Each command, or the test template, that exits 0 whatever the code does.
    pub cannot_fail: Vec<String>,
    /// Each setting that is not its default, as `key: value (default …)`.
    pub differing: Vec<String>,
    /// Each head path the defaults call implementation and these classes do not,
    /// with its class.
    pub moved: Vec<(String, FileClass)>,
}

/// What `malefica init` detected, as one chain's newest disclosed `detected` entry
/// records it (the project-trust decision).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detection {
    pub chain: ChainId,
    pub seq: u64,
    /// Each verify command it detected, in the order it wrote them.
    pub verify: Vec<DetectedCommand>,
    /// The digest of the test template it detected, or `None` when it detected nothing.
    pub test: Option<Sha256Digest>,
}

/// What the pull request's evidence slices hold for the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptionSlices {
    /// Every problem found in the slices.
    pub problems: Vec<String>,
    /// Each chain's newest disclosed `detected` entry, or `None` when the slices could
    /// not be merged, so nothing could be read from them.
    pub detected: Option<Vec<Detection>>,
}

/// The adoption report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Adoption {
    pub base: ObjectId,
    pub head: ObjectId,
    /// What the settings decide, or why they cannot be used.
    pub decisions: Result<Decisions, String>,
    /// The CODEOWNERS file GitHub would read at the head, and the rules it adds.
    pub codeowners: Option<(String, Vec<String>)>,
    /// What the pull request's evidence slices hold.
    pub slices: AdoptionSlices,
}

impl Adoption {
    /// Whether the settings the pull request adds can be used. When they cannot,
    /// every local run would fail closed after the merge, so the adoption fails.
    pub fn passed(&self) -> bool {
        self.decisions.is_ok()
    }

    /// The plain report, in Markdown.
    ///
    /// # Errors
    ///
    /// Returns [`std::fmt::Error`] only if formatting fails, which writing to a
    /// `String` never does.
    pub fn report(&self) -> Result<String, std::fmt::Error> {
        let mut out = String::new();
        writeln!(
            out,
            "# Malefica pull request check: adoption\n\nThe base commit {} has no `.malefica/config/`, so this pull request, at {}, adopts Malefica. There are no rules to judge it by, so nothing is judged and no result is produced. Every decision below takes effect when it merges, so check each one.\n",
            self.base, self.head
        )?;
        let decisions = match &self.decisions {
            Ok(decisions) => decisions,
            Err(reason) => {
                writeln!(
                    out,
                    "## The settings cannot be used\n\n{reason}\n\nAfter this merges, every gate and check would refuse to run until the settings are fixed, so fix them in this pull request."
                )?;
                self.slice_problems(&mut out)?;
                return Ok(out);
            }
        };
        writeln!(
            out,
            "## The commands Malefica will run\n\nA person grants trust to these commands before any of them runs, and the verify gate passes only when all of them pass.\n"
        )?;
        for command in &decisions.verify {
            writeln!(
                out,
                "- verify `{}`, timeout {}: `{}`",
                command.name,
                duration(command.timeout),
                command.run
            )?;
        }
        writeln!(
            out,
            "- test template, timeout {}: `{}`",
            duration(decisions.test_timeout),
            decisions.template
        )?;
        self.comparison(&mut out, decisions)?;
        if !decisions.cannot_fail.is_empty() {
            writeln!(out, "\n## Commands that cannot fail\n")?;
            let lines: Vec<String> = decisions
                .cannot_fail
                .iter()
                .map(|command| {
                    format!(
                        "`{command}` exits 0 whatever the code does, so the gate would pass without testing anything; check that it runs the project's tests"
                    )
                })
                .collect();
            list(&mut out, &lines)?;
            writeln!(
                out,
                "\nThis is a simple pattern check, so a command it does not flag can still hide failures, for example in a script that always exits 0."
            )?;
        }
        if !decisions.differing.is_empty() {
            writeln!(out, "\n## Settings that differ from their defaults\n")?;
            list(&mut out, &decisions.differing)?;
        }
        if !decisions.moved.is_empty() {
            writeln!(
                out,
                "\n## Paths moved out of implementation\n\nCompared with Malefica's default file classes. A path in test or build is still judged by the commit and pull request checks, but not the edit check; a path in other is judged by nothing.\n"
            )?;
            let lines: Vec<String> = decisions
                .moved
                .iter()
                .map(|(path, class)| format!("`{path}`: {}", class_name(*class)))
                .collect();
            list(&mut out, &lines)?;
        }
        if let Some((file, added)) = &self.codeowners
            && !added.is_empty()
        {
            writeln!(
                out,
                "\n## CODEOWNERS rules this pull request adds, in `{file}`\n\nGitHub reads CODEOWNERS from the base branch, so these take effect only after this pull request merges; they do not guard it.\n"
            )?;
            let lines: Vec<String> = added.iter().map(|rule| format!("`{rule}`")).collect();
            list(&mut out, &lines)?;
        }
        self.slice_problems(&mut out)?;
        Ok(out)
    }

    /// The commands compared with what `malefica init` detected (the project-trust
    /// decision).
    fn comparison(&self, out: &mut String, decisions: &Decisions) -> std::fmt::Result {
        writeln!(out, "\n## Compared with what `malefica init` detected\n")?;
        let Some(detected) = &self.slices.detected else {
            return writeln!(
                out,
                "The evidence slices could not be read, so these commands could not be compared with what `malefica init` detected; see the slice problems below."
            );
        };
        if detected.is_empty() {
            return writeln!(
                out,
                "No evidence slice in this pull request discloses a `detected` entry, so these commands could not be compared with what `malefica init` detected. That happens when the settings were written by hand or `init`'s slice was not committed, so check every command above yourself."
            );
        }
        for detection in detected {
            let differences = compare(decisions, detection);
            let source = format!("record {}, entry {}", detection.chain, detection.seq);
            if differences.is_empty() {
                writeln!(
                    out,
                    "Every command matches what `malefica init` detected ({source})."
                )?;
            } else {
                writeln!(
                    out,
                    "Warning: these differ from what `malefica init` detected ({source}), so check that each change is intended:\n"
                )?;
                list(out, &differences)?;
            }
        }
        Ok(())
    }

    /// The problems found in the pull request's evidence slices, when there are any.
    fn slice_problems(&self, out: &mut String) -> std::fmt::Result {
        if self.slices.problems.is_empty() {
            return Ok(());
        }
        writeln!(
            out,
            "\n## Evidence slice problems\n\nSlices never change once merged, so fix these in this pull request.\n"
        )?;
        list(out, &self.slices.problems)
    }
}

/// How the commands `decisions` holds differ from what `detection` records, one line
/// for each verify command that changed, was added by hand, or was dropped, and one
/// for a test template that differs. Empty when everything matches.
pub fn compare(decisions: &Decisions, detection: &Detection) -> Vec<String> {
    let digest = |command: &str| Sha256Digest::of(command.as_bytes());
    let mut lines = Vec::new();
    for command in &decisions.verify {
        match detection
            .verify
            .iter()
            .find(|detected| detected.name == command.name)
        {
            Some(detected) if detected.command == digest(&command.run) => {}
            Some(_) => lines.push(format!(
                "verify `{}` changed after `malefica init` detected it",
                command.name
            )),
            None => lines.push(format!(
                "verify `{}` was added by hand; `malefica init` did not detect it",
                command.name
            )),
        }
    }
    for detected in &detection.verify {
        if !decisions
            .verify
            .iter()
            .any(|command| command.name == detected.name)
        {
            lines.push(format!(
                "verify `{}`, which `malefica init` detected, was dropped",
                detected.name
            ));
        }
    }
    match &detection.test {
        Some(test) if *test == digest(&decisions.template) => {}
        Some(_) => {
            lines.push("the test template changed after `malefica init` detected it".to_string());
        }
        None => lines.push(
            "the test template was written by hand; `malefica init` detected none".to_string(),
        ),
    }
    lines
}

fn list(out: &mut String, lines: &[String]) -> std::fmt::Result {
    for line in lines.iter().take(MAX_LISTED) {
        writeln!(out, "- {line}")?;
    }
    if lines.len() > MAX_LISTED {
        writeln!(out, "- and {} more", lines.len() - MAX_LISTED)?;
    }
    Ok(())
}

const fn class_name(class: FileClass) -> &'static str {
    match class {
        FileClass::Implementation => "implementation",
        FileClass::Test => "test",
        FileClass::Build => "build",
        FileClass::Other => "other",
    }
}

/// A duration as `gates.toml` writes it: the largest whole unit.
pub fn duration(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds.is_multiple_of(3600) {
        format!("{}h", seconds / 3600)
    } else if seconds.is_multiple_of(60) {
        format!("{}m", seconds / 60)
    } else {
        format!("{seconds}s")
    }
}

/// What `gates` and `rules` decide, with the classes compared on `paths`.
pub fn decisions<'a>(
    gates: &GatesConfig,
    rules: &RulesConfig,
    paths: impl IntoIterator<Item = &'a String>,
) -> Decisions {
    let verify: Vec<CommandLine> = gates
        .verify()
        .iter()
        .map(|command| CommandLine {
            name: command.name().to_string(),
            run: command.run().to_string(),
            timeout: command.timeout(),
        })
        .collect();
    let template = gates.test().template().to_string();
    let mut flagged: Vec<String> = verify
        .iter()
        .filter(|command| cannot_fail(&command.run))
        .map(|command| command.run.clone())
        .collect();
    if cannot_fail(&template.replace("{file}", "").replace("{name}", "")) {
        flagged.push(template.clone());
    }
    let defaults = FileClasses::defaults();
    let moved = paths
        .into_iter()
        .filter_map(
            |path| match (defaults.classify(path), gates.files().classify(path)) {
                (Ok(FileClass::Implementation), Ok(class))
                    if class != FileClass::Implementation =>
                {
                    Some((path.clone(), class))
                }
                _ => None,
            },
        )
        .collect();
    Decisions {
        differing: differing(gates, rules, &verify),
        verify,
        template,
        test_timeout: gates.test().timeout(),
        cannot_fail: flagged,
        moved,
    }
}

/// Each setting that is not its default.
fn differing(gates: &GatesConfig, rules: &RulesConfig, verify: &[CommandLine]) -> Vec<String> {
    let quoted = |text: &str| toml::Value::String(text.to_string()).to_string();
    let mut lines = Vec::new();
    for command in verify {
        if command.timeout != DEFAULT_VERIFY_TIMEOUT {
            lines.push(format!(
                "the timeout of verify command `{}`: {} (default {})",
                command.name,
                quoted(&duration(command.timeout)),
                quoted(&duration(DEFAULT_VERIFY_TIMEOUT))
            ));
        }
    }
    let timed = |key: &str, value: Duration, default: Duration, lines: &mut Vec<String>| {
        if value != default {
            lines.push(format!(
                "`{key}`: {} (default {})",
                quoted(&duration(value)),
                quoted(&duration(default))
            ));
        }
    };
    timed(
        "test.timeout",
        gates.test().timeout(),
        DEFAULT_TEST_TIMEOUT,
        &mut lines,
    );
    timed(
        "queue.max_wait",
        gates.max_wait(),
        DEFAULT_MAX_WAIT,
        &mut lines,
    );
    let defaults_environment = GateEnvironment::defaults();
    let builtin: BTreeSet<&String> = defaults_environment.names().iter().collect();
    let allowed: Vec<String> = gates
        .environment()
        .names()
        .iter()
        .filter(|name| !builtin.contains(name))
        .map(|name| quoted(name))
        .collect();
    if !allowed.is_empty() {
        lines.push(format!(
            "`environment.allow`: [{}] (default none beyond the built-in names); gates will see these variables' values",
            allowed.join(", ")
        ));
    }
    let defaults = FileClasses::defaults();
    for key in [ClassKey::Test, ClassKey::Build, ClassKey::Other] {
        let ours: Vec<&str> = gates
            .files()
            .patterns(key)
            .iter()
            .map(|p| p.as_str())
            .collect();
        let theirs: Vec<&str> = defaults.patterns(key).iter().map(|p| p.as_str()).collect();
        if ours != theirs {
            let written: Vec<String> = ours.iter().map(|pattern| quoted(pattern)).collect();
            lines.push(format!(
                "`{}`: [{}] (default: Malefica's {} patterns)",
                key.key(),
                written.join(", "),
                theirs.len()
            ));
        }
    }
    let defaults = RulesConfig::default();
    let evidence = rules.evidence();
    let mut setting = |key: &str, value: String, default: &str| {
        lines.push(format!("`{key}`: {value} (default {default})"));
    };
    if evidence.share != defaults.evidence().share {
        setting(
            "evidence.share",
            quoted(share(evidence.share)),
            "\"commit\"",
        );
    }
    if evidence.time != defaults.evidence().time {
        setting("evidence.time", quoted(time(evidence.time)), "\"date\"");
    }
    if evidence.refusals != defaults.evidence().refusals {
        setting(
            "evidence.refusals",
            quoted(refusals(evidence.refusals)),
            "\"reasons\"",
        );
    }
    if evidence.commit_trailer != defaults.evidence().commit_trailer {
        setting(
            "evidence.commit_trailer",
            evidence.commit_trailer.to_string(),
            "true",
        );
    }
    if let Some(path) = rules.signed_by() {
        setting("settings.signed_by", quoted(path), "none");
    }
    if rules.commits().require_reference() != defaults.commits().require_reference() {
        setting(
            "commits.require_reference",
            rules.commits().require_reference().to_string(),
            "false",
        );
    }
    let pattern = rules.commits().reference_pattern().as_str();
    let default_pattern = quoted(defaults.commits().reference_pattern().as_str());
    if pattern != defaults.commits().reference_pattern().as_str() {
        setting(
            "commits.reference_pattern",
            quoted(pattern),
            &default_pattern,
        );
    }
    lines
}

const fn share(share: Share) -> &'static str {
    match share {
        Share::Commit => "commit",
        Share::None => "none",
    }
}

const fn time(time: Time) -> &'static str {
    match time {
        Time::Date => "date",
        Time::Full => "full",
        Time::None => "none",
    }
}

const fn refusals(refusals: Refusals) -> &'static str {
    match refusals {
        Refusals::Reasons => "reasons",
        Refusals::CheckOnly => "check-only",
    }
}

/// Endings that make a command exit 0 whatever ran before them.
const FORCED_SUCCESS: [&str; 6] = ["|| true", "|| :", "|| exit 0", "; true", "; :", "; exit 0"];

/// Whether `command` exits 0 whatever the code does, by decision 2's simple pattern
/// rule on #108. It flags only what it is sure of; it is not a guarantee either way.
pub fn cannot_fail(command: &str) -> bool {
    let command = command.split_whitespace().collect::<Vec<_>>().join(" ");
    if matches!(command.as_str(), "true" | ":" | "exit 0" | "exit") {
        return true;
    }
    let first = command.split(' ').next().unwrap_or_default();
    let compound = command.contains(';') || command.contains('|') || command.contains("&&");
    if matches!(first, "echo" | "printf") && !compound {
        return true;
    }
    FORCED_SUCCESS
        .iter()
        .any(|ending| command.ends_with(ending))
}

/// The rule lines `head` adds to what `base` holds of one CODEOWNERS file: lines that
/// are not blank or a comment, trimmed, that `base` lacks.
pub fn added_rules(head: &str, base: Option<&str>) -> Vec<String> {
    let rules = |text: &str| -> Vec<String> {
        text.lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(str::to_string)
            .collect()
    };
    let existing: BTreeSet<String> = base.map(rules).unwrap_or_default().into_iter().collect();
    rules(head)
        .into_iter()
        .filter(|rule| !existing.contains(rule))
        .collect()
}

#[cfg(test)]
#[path = "adoption_tests.rs"]
mod tests;
