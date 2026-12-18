//! Rules for `.github/workflows`, so a workflow can never carry what Dependabot
//! cannot keep up to date.
//!
//! - Every `uses:` pins an action to a full commit hash and names the release
//!   in a trailing `# vX.Y.Z` comment. Dependabot updates the hash and the
//!   comment together.
//! - No tool or toolchain version is written in a workflow. Tool versions live
//!   in `xtask/tools.toml` and the toolchain in `rust-toolchain.toml`, which
//!   Dependabot and `cargo xtask outdated-tools` watch.
//!
//! The check reads the files line by line and does not parse YAML. It looks for
//! the patterns below, so it catches the usual mistakes and is not a proof.
//!
//! Then the pinned actionlint checks every workflow's syntax, expressions, and
//! job and step structure. Its shellcheck and pyflakes integrations are turned
//! off, so its findings never depend on what else is installed.
//!
//! The templates `malefica ci install` writes into other projects get the same
//! checks, filled in with a sample release. Every action they use must be pinned
//! exactly as this repository's own workflows pin it, because Dependabot updates
//! only those: a pin it moves here then fails the check until the templates follow.

use std::path::{Path, PathBuf};

use crate::error::{XtaskError, pattern, read};
use crate::finding::{Check, Finding};
use crate::tools;

/// Checks every workflow under `root`.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let Some(files) = workflow_files(root)? else {
        // CI runs from these files, so their absence means a wrong root or a
        // deleted directory, never a repository with nothing to check.
        return Ok(vec![Finding::new(
            Check::Workflows,
            ".github/workflows",
            "the directory is missing, so no workflow was checked",
            "run xtask through `cargo xtask` from the repository root, or restore .github/workflows",
        )]);
    };
    let mut findings = line_findings(root, &files)?;
    let relative: Vec<PathBuf> = files.iter().map(|file| relative(root, file)).collect();
    findings.extend(actionlint(root, &relative)?);
    findings.extend(check_templates(root, &root.join(TEMPLATES), &files)?);
    Ok(findings)
}

/// Where the templates `malefica ci install` writes live, relative to the root.
const TEMPLATES: &str = "crates/malefica/templates";

/// The placeholders the templates hold, with the sample release they are checked
/// with. `ci_install.rs` fills in the same placeholders.
const PLACEHOLDERS: &[(&str, &str)] = &[
    ("@MALEFICA_VERSION@", "0.1.0"),
    (
        "@MALEFICA_SHA256@",
        "0000000000000000000000000000000000000000000000000000000000000000",
    ),
];

/// Where filled-in copies of the templates are written for actionlint.
const FILLED: &str = "target/xtask-templates";

/// The checks for the templates in `dir`, which `malefica ci install` writes,
/// against the pins in this repository's own `workflows`.
fn check_templates(
    root: &Path,
    dir: &Path,
    workflows: &[PathBuf],
) -> Result<Vec<Finding>, XtaskError> {
    let dir = dir.to_path_buf();
    let mut templates = Vec::new();
    let entries = std::fs::read_dir(&dir).map_err(|source| XtaskError::Read {
        path: dir.clone(),
        source,
    })?;
    for entry in entries {
        let path = entry
            .map_err(|source| XtaskError::Read {
                path: dir.clone(),
                source,
            })?
            .path();
        if path.extension().is_some_and(|ext| ext == "yml") {
            templates.push(path);
        }
    }
    templates.sort();
    let mut pins = std::collections::BTreeSet::new();
    for file in workflows {
        pins.extend(uses_lines(&read(file)?)?);
    }
    let filled_dir = root.join(FILLED).join(
        dir.file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("templates")),
    );
    std::fs::create_dir_all(&filled_dir).map_err(|source| XtaskError::CreateDir {
        path: filled_dir.clone(),
        source,
    })?;
    let mut findings = Vec::new();
    let mut filled = Vec::new();
    for template in &templates {
        let location = relative(root, template);
        let text = fill(&read(template)?);
        if let Some(line) = text.lines().position(|line| line.contains("@MALEFICA_")) {
            findings.push(Finding::new(
                Check::Workflows,
                format!("{}:{}", location.display(), line + 1),
                "a placeholder is not one xtask fills in",
                "use only the placeholders ci_install.rs fills in, and list them in xtask/src/workflows.rs",
            ));
        }
        findings.extend(lint(&location, &text)?);
        for (index, uses) in uses_lines(&text)?.iter().enumerate() {
            if !pins.contains(uses) {
                findings.push(Finding::new(
                    Check::Workflows,
                    location.display().to_string(),
                    format!(
                        "`{uses}` (use {} in the template) is not pinned as in .github/workflows",
                        index + 1
                    ),
                    "pin the action exactly as this repository's workflows do, which Dependabot keeps current",
                ));
            }
        }
        let name = template
            .file_name()
            .map(PathBuf::from)
            .unwrap_or_else(|| location.clone());
        let copy = filled_dir.join(&name);
        std::fs::write(&copy, &text).map_err(|source| XtaskError::Write {
            path: copy.clone(),
            source,
        })?;
        filled.push((relative(root, &copy), location));
    }
    let copies: Vec<PathBuf> = filled.iter().map(|(copy, _)| copy.clone()).collect();
    for mut finding in actionlint(root, &copies)? {
        // Name the template, not its filled-in copy.
        for (copy, template) in &filled {
            let copy = copy.display().to_string();
            if let Some(rest) = finding.location.strip_prefix(&copy) {
                finding.location = format!("{}{rest}", template.display());
            }
        }
        findings.push(finding);
    }
    Ok(findings)
}

/// `text` with every placeholder replaced by its sample value.
fn fill(text: &str) -> String {
    PLACEHOLDERS
        .iter()
        .fold(text.to_string(), |text, (placeholder, value)| {
            text.replace(placeholder, value)
        })
}

/// Every action a workflow uses, as `owner/repo@hash # vX.Y.Z`, in order.
fn uses_lines(text: &str) -> Result<Vec<String>, XtaskError> {
    let uses = pattern(r"^\s*(?:-\s+)?uses:\s*(?P<pin>\S+(?:\s+#.*)?)$")?;
    Ok(text
        .lines()
        .filter_map(|line| uses.captures(line))
        .map(|caps| caps["pin"].split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|pin| !pin.starts_with("./"))
        .collect())
}

/// The `.yml` and `.yaml` files in `root`'s `.github/workflows`, sorted, or `None`
/// when the directory is missing.
fn workflow_files(root: &Path) -> Result<Option<Vec<PathBuf>>, XtaskError> {
    let dir = root.join(".github").join("workflows");
    if !dir.is_dir() {
        return Ok(None);
    }
    let mut files = Vec::new();
    let entries = std::fs::read_dir(&dir).map_err(|source| XtaskError::Read {
        path: dir.clone(),
        source,
    })?;
    for entry in entries {
        let path = entry
            .map_err(|source| XtaskError::Read {
                path: dir.clone(),
                source,
            })?
            .path();
        if path
            .extension()
            .is_some_and(|ext| ext == "yml" || ext == "yaml")
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(Some(files))
}

/// The line-by-line findings for `files`, located relative to `root`.
fn line_findings(root: &Path, files: &[PathBuf]) -> Result<Vec<Finding>, XtaskError> {
    let mut findings = Vec::new();
    for file in files {
        findings.extend(lint(&relative(root, file), &read(file)?)?);
    }
    Ok(findings)
}

fn relative(root: &Path, file: &Path) -> PathBuf {
    file.strip_prefix(root).unwrap_or(file).to_path_buf()
}

/// One problem as actionlint reports it with `-format '{{json .}}'`.
#[derive(Debug, serde::Deserialize)]
struct ActionlintError {
    message: String,
    filepath: String,
    line: u64,
    column: u64,
    kind: String,
}

/// The pinned actionlint's findings for `files`, given relative to `root`.
pub fn actionlint(root: &Path, files: &[PathBuf]) -> Result<Vec<Finding>, XtaskError> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let mut command = tools::require(root, "actionlint")?;
    command
        .args([
            "-no-color",
            "-shellcheck=",
            "-pyflakes=",
            "-format",
            "{{json .}}",
        ])
        .args(files)
        .current_dir(root);
    let label = "actionlint";
    let output = command.output().map_err(|source| XtaskError::Spawn {
        command: label.to_string(),
        source,
    })?;
    // 0 means no problems and 1 means problems were found; anything else means
    // actionlint could not check.
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Err(XtaskError::CommandFailed {
            command: label.to_string(),
            status: format!(
                "{}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        });
    }
    parse_actionlint(&String::from_utf8_lossy(&output.stdout))
}

/// Findings from actionlint's JSON output.
fn parse_actionlint(stdout: &str) -> Result<Vec<Finding>, XtaskError> {
    let errors: Vec<ActionlintError> =
        serde_json::from_str(stdout).map_err(|error| XtaskError::UnreadableOutput {
            command: "actionlint".to_string(),
            output: format!("{error}: {}", stdout.trim()),
        })?;
    Ok(errors
        .into_iter()
        .map(|error| {
            Finding::new(
                Check::Workflows,
                format!("{}:{}:{}", error.filepath, error.line, error.column),
                format!("actionlint ({}): {}", error.kind, error.message),
                "fix the workflow, then run `cargo xtask check workflows`",
            )
        })
        .collect())
}

/// Findings for the text of one workflow.
fn lint(file: &Path, text: &str) -> Result<Vec<Finding>, XtaskError> {
    let uses = pattern(r"^\s*(?:-\s+)?uses:\s*(?P<action>\S+)(?P<rest>.*)$")?;
    let pinned = pattern(r"^[\w.-]+/[\w./-]+@[0-9a-f]{40}$")?;
    let release_comment = pattern(r"^\s+#\s*v\d+(\.\d+)*\s*$")?;
    let version_input = pattern(
        r"^\s*(?:-\s+)?(?:version|tool|tools|toolchain|node-version|python-version|go-version):",
    )?;
    let version_flag = pattern(r"cargo install|cargo binstall|--version\b|--tag\b")?;
    let mut findings = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let location = format!("{}:{}", file.display(), index + 1);
        let mut report = |problem: String, fix: &str| {
            findings.push(Finding::new(Check::Workflows, &location, problem, fix));
        };
        if let Some(caps) = uses.captures(line) {
            let action = &caps["action"];
            if action.starts_with("./") {
                continue;
            }
            if !pinned.is_match(action) {
                report(
                    format!("`{action}` is not pinned to a full commit hash"),
                    "pin the action to a 40-character commit hash",
                );
            } else if !release_comment.is_match(&caps["rest"]) {
                report(
                    format!("`{action}` has no `# vX.Y.Z` comment naming its release"),
                    "add the release as a trailing comment, as Dependabot writes it",
                );
            }
        } else if version_input.is_match(line) {
            report(
                "a workflow sets a tool or language version".to_string(),
                "read the version from xtask/tools.toml or rust-toolchain.toml instead",
            );
        } else if version_flag.is_match(line) {
            report(
                "a workflow installs or selects a version by hand".to_string(),
                "run `cargo xtask install-tools`, which reads xtask/tools.toml",
            );
        }
    }
    Ok(findings)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "3d3c42e5aac5ba805825da76410c181273ba90b1";

    fn problems(text: &str) -> Vec<String> {
        lint(Path::new("ci.yml"), text)
            .unwrap()
            .into_iter()
            .map(|f| format!("{} {}", f.location, f.problem))
            .collect()
    }

    #[test]
    fn templates_are_filled_and_their_actions_read() {
        assert_eq!(
            fill("v @MALEFICA_VERSION@ s @MALEFICA_SHA256@"),
            format!("v 0.1.0 s {}", "0".repeat(64))
        );
        let text = format!(
            "steps:\n  - uses: actions/checkout@{HASH}   # v7.0.1\n  - uses: ./local\n    uses: a/b@{HASH}\n"
        );
        assert_eq!(
            uses_lines(&text).unwrap(),
            [
                format!("actions/checkout@{HASH} # v7.0.1"),
                format!("a/b@{HASH}")
            ]
        );
    }

    #[test]
    fn the_repository_templates_pass() {
        let root = crate::workspace_root().unwrap();
        let workflows = workflow_files(&root).unwrap().unwrap();
        let findings = check_templates(&root, &root.join(TEMPLATES), &workflows).unwrap();
        assert!(findings.is_empty(), "{findings:?}");
    }

    #[test]
    fn a_template_that_breaks_a_rule_is_reported_by_its_own_name() {
        let root = crate::workspace_root().unwrap();
        let dir = tempfile::tempdir_in(root.join("target")).unwrap();
        let stale = "0".repeat(40);
        std::fs::write(
            dir.path().join("bad.yml"),
            format!(
                "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@{stale} # v7.0.0\n      - uses: actions/checkout@v7\n      - run: echo ${{{{ github.nope }}}} @MALEFICA_OTHER@\n"
            ),
        )
        .unwrap();
        std::fs::write(dir.path().join("notes.txt"), "uses: x@v1\n").unwrap();
        let workflows = workflow_files(&root).unwrap().unwrap();
        let findings = check_templates(&root, dir.path(), &workflows).unwrap();
        let template = relative(&root, &dir.path().join("bad.yml"))
            .display()
            .to_string();
        let problems: Vec<String> = findings
            .iter()
            .map(|f| format!("{} {}", f.location, f.problem))
            .collect();
        assert!(
            findings.iter().all(|f| f.location.starts_with(&template)),
            "{problems:#?}"
        );
        let has = |text: &str| problems.iter().any(|p| p.contains(text));
        assert!(
            has("a placeholder is not one xtask fills in"),
            "{problems:#?}"
        );
        assert!(has("is not pinned to a full commit hash"), "{problems:#?}");
        assert!(
            has(&format!(
                "`actions/checkout@{stale} # v7.0.0` (use 1 in the template) is not pinned as in .github/workflows"
            )),
            "{problems:#?}"
        );
        assert!(has("actionlint (expression)"), "{problems:#?}");
    }

    #[test]
    fn a_missing_templates_directory_is_an_error() {
        let root = crate::workspace_root().unwrap();
        let error =
            check_templates(&root, &root.join("target/no-such-templates"), &[]).unwrap_err();
        assert!(matches!(error, XtaskError::Read { .. }), "{error}");
    }

    #[test]
    fn actionlint_output_becomes_findings() {
        let findings = parse_actionlint(
            r#"[{"message":"property \"nope\" is not defined","filepath":".github/workflows/a.yml","line":6,"column":23,"kind":"expression","snippet":"x","end_column":33}]"#,
        )
        .unwrap();
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].location, ".github/workflows/a.yml:6:23");
        assert_eq!(
            findings[0].problem,
            "actionlint (expression): property \"nope\" is not defined"
        );
        assert!(parse_actionlint("[]").unwrap().is_empty());
        for unreadable in ["", "not json", "[{}]"] {
            let error = parse_actionlint(unreadable).unwrap_err();
            assert!(
                matches!(error, XtaskError::UnreadableOutput { .. }),
                "{unreadable:?}"
            );
        }
    }

    #[test]
    fn no_files_need_no_actionlint() {
        let dir = tempfile::tempdir().unwrap();
        assert!(actionlint(dir.path(), &[]).unwrap().is_empty());
    }

    #[test]
    fn the_pinned_actionlint_reports_a_broken_workflow() {
        let root = crate::workspace_root().unwrap();
        let dir = tempfile::tempdir_in(root.join("target")).unwrap();
        let file = dir.path().join("broken.yml");
        std::fs::write(
            &file,
            "on: push\njobs:\n  a:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo ${{ github.nope }}\n",
        )
        .unwrap();
        let relative = file.strip_prefix(&root).unwrap().to_path_buf();
        let findings = actionlint(&root, &[relative]).unwrap();
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0].problem.starts_with("actionlint (expression): "),
            "{findings:?}"
        );
    }

    #[test]
    fn a_pinned_action_with_a_release_comment_passes() {
        let text = format!("steps:\n  - uses: actions/checkout@{HASH} # v7.0.1\n");
        assert!(problems(&text).is_empty());
        let text = format!("steps:\n  - name: x\n    uses: actions/cache@{HASH}  # v6.1.0\n");
        assert!(problems(&text).is_empty());
    }

    #[test]
    fn unpinned_actions_are_reported() {
        for action in [
            "actions/checkout@v7",
            "actions/checkout@main",
            "actions/checkout",
        ] {
            let found = problems(&format!("  - uses: {action}\n"));
            assert_eq!(found.len(), 1, "{action}: {found:?}");
            assert!(found[0].contains("not pinned"));
        }
    }

    #[test]
    fn a_pin_without_a_release_comment_is_reported() {
        let found = problems(&format!("  - uses: actions/checkout@{HASH}\n"));
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("no `# vX.Y.Z` comment"));
        let found = problems(&format!("  - uses: actions/checkout@{HASH} # latest\n"));
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn local_actions_are_not_checked() {
        assert!(problems("  - uses: ./.github/actions/setup\n").is_empty());
    }

    #[test]
    fn version_inputs_are_reported() {
        for line in [
            "        with:\n          toolchain: 1.100.1",
            "          tool: cargo-deny@0.22.3",
            "          node-version: 22",
            "  - version: 1.2.3",
        ] {
            assert_eq!(problems(line).len(), 1, "{line}");
        }
    }

    #[test]
    fn hand_written_installs_are_reported() {
        for line in [
            "      - run: cargo install --locked cargo-deny",
            "      - run: cargo binstall cargo-deny",
            "      - run: rumdl --version",
        ] {
            assert_eq!(problems(line).len(), 1, "{line}");
        }
        assert!(problems("      - run: cargo xtask install-tools").is_empty());
    }

    #[test]
    fn comments_are_ignored() {
        assert!(problems("# uses: actions/checkout@v7\n    # cargo install x\n").is_empty());
    }

    #[test]
    fn a_missing_workflows_directory_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let findings = check(dir.path()).unwrap();
        let places: Vec<&str> = findings.iter().map(|f| f.location.as_str()).collect();
        assert_eq!(places, [".github/workflows"]);
    }

    #[test]
    fn every_workflow_file_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let workflows = dir.path().join(".github/workflows");
        std::fs::create_dir_all(&workflows).unwrap();
        std::fs::write(workflows.join("a.yml"), "  - uses: actions/checkout@v7\n").unwrap();
        std::fs::write(workflows.join("b.yaml"), "  - run: cargo install x\n").unwrap();
        std::fs::write(workflows.join("notes.txt"), "uses: x@v1\n").unwrap();
        let files = workflow_files(dir.path()).unwrap().unwrap();
        let findings = line_findings(dir.path(), &files).unwrap();
        let places: Vec<String> = findings.iter().map(|f| f.location.clone()).collect();
        assert_eq!(
            places,
            [".github/workflows/a.yml:1", ".github/workflows/b.yaml:1"]
        );
    }
}
