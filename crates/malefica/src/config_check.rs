//! `malefica check-config` [`examine`]: one report of everything a developer sets up
//! for Malefica, each missing piece with what to do (the evidence-slices decision, the
//! settings-from-the-base decision; #12 decision 11).
//!
//! It reports the base, its commit and that commit's date, and when the clone last
//! fetched, so stale rules are visible (the settings-from-the-base decision); the
//! settings at the base and their verify commands; whether a person trusted them;
//! settings on `HEAD` that wait for a merge, with every path they would move out of the
//! implementation class; each git hook; the ignore rule that keeps `.malefica/runtime/`
//! out of commits; and the pull request workflows on the base. Host edit adapters join
//! it with #14.
//!
//! It only reads: it accepts no base that moved forward, as a run would, and changes
//! nothing.

use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::base_config::{Base, Pending, load};
use crate::base_ref::Standing;
use crate::ci_install::{EVIDENCE_WORKFLOW, TEST_WORKFLOW};
use crate::committed_config::{CONFIG_DIR, read_at};
use crate::fs_boundary::RepositoryFs;
use crate::record_entry::ObjectId;
use crate::record_store::{RECORD_PATH, Record};
use crate::repository_state::RepositoryStore;
use crate::status::{BaseStatus, SettingsStatus, StatusError, status};

/// One line of the report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Whether this part of the setup is in place. A line that is not says what to do.
    pub ok: bool,
    /// The line, in plain words.
    pub text: String,
}

impl Line {
    fn ok(text: impl Into<String>) -> Self {
        Self {
            ok: true,
            text: text.into(),
        }
    }

    fn missing(text: impl Into<String>) -> Self {
        Self {
            ok: false,
            text: text.into(),
        }
    }
}

/// The whole report, in the order it is printed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigReport {
    pub lines: Vec<Line>,
}

impl ConfigReport {
    /// Whether every part of the setup is in place.
    pub fn passed(&self) -> bool {
        self.lines.iter().all(|line| line.ok)
    }

    /// The report as plain lines, each marked `ok` or `missing`, then a last line
    /// saying whether anything is missing.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            out.push_str(if line.ok { "ok       " } else { "missing  " });
            out.push_str(&line.text);
            out.push('\n');
        }
        let missing = self.lines.iter().filter(|line| !line.ok).count();
        out.push_str(&match missing {
            0 => "Everything Malefica needs here is in place.\n".to_string(),
            1 => "1 part of the setup is missing; the line above says what to do.\n".to_string(),
            n => format!("{n} parts of the setup are missing; each line above says what to do.\n"),
        });
        out
    }
}

/// A setup Malefica could not read.
#[derive(Debug, Error)]
pub enum ConfigCheckError {
    #[error("{0}")]
    Status(#[from] StatusError),
    #[error(
        "`git {args}` failed in {}: {detail}; check that git works in this repository",
        root.display()
    )]
    Git {
        args: String,
        root: std::path::PathBuf,
        detail: String,
    },
}

/// Reports the setup of the worktree at `root`.
///
/// # Errors
///
/// Returns [`ConfigCheckError`] when the trust file, the record, or git cannot be read.
/// Settings that cannot be used are part of the report, not an error.
pub fn check_config<G: Fn() -> Command + Copy>(
    root: &Path,
    fs: &RepositoryFs,
    store: &RepositoryStore<'_>,
    record: &Record<'_, G>,
    git: G,
) -> Result<ConfigReport, ConfigCheckError> {
    let status = status(root, fs, store, record, git)?;
    let mut lines = Vec::new();
    let base = base_lines(root, &status.base, git, &mut lines)?;
    // With no base chosen, the base's line already says what to do, and the settings
    // cannot be read until it is chosen.
    if status.base != BaseStatus::NotChosen {
        settings_lines(root, &status.settings, base.as_ref(), git, &mut lines)?;
    }
    let base = base.map(|(_, commit)| commit);
    for hook in &status.hooks {
        match hook.warning() {
            None => lines.push(Line::ok(format!("hook {}: runs", hook.name))),
            Some(warning) => lines.push(Line::missing(format!("hook {}: {warning}", hook.name))),
        }
    }
    lines.push(ignore_line(root, git)?);
    // GitHub runs the base branch's copy of the evidence workflow, so the base is where
    // it must be; with no base, HEAD stands in.
    let (commit, place) = match &base {
        Some(base) => (Some(base.as_str().to_string()), "the base"),
        None => (head(root, git)?, "HEAD"),
    };
    for path in [EVIDENCE_WORKFLOW, TEST_WORKFLOW] {
        lines.push(workflow_line(root, commit.as_deref(), place, path, git)?);
    }
    Ok(ConfigReport { lines })
}

/// The base's lines, and the base's name and the commit its settings come from, if any.
fn base_lines<G: Fn() -> Command + Copy>(
    root: &Path,
    base: &BaseStatus,
    git: G,
    lines: &mut Vec<Line>,
) -> Result<Option<(String, ObjectId)>, ConfigCheckError> {
    let (name, commit) = match base {
        BaseStatus::NotChosen => {
            lines.push(Line::missing(
                "base: none chosen yet, so nothing runs; run `malefica trust` in a terminal to choose one",
            ));
            return Ok(None);
        }
        BaseStatus::NoBase => {
            lines.push(Line::ok(
                "base: none, by choice, so settings come from HEAD and a settings change applies as soon as it is committed",
            ));
            return Ok(None);
        }
        BaseStatus::Ref {
            name,
            accepted,
            standing,
        } => match standing {
            Some(Standing::Current) => (name, accepted.clone()),
            Some(Standing::MovedForward(commit)) => (name, commit.clone()),
            None => {
                lines.push(Line::missing(format!(
                    "base: `{name}` no longer exists; run `git fetch` to bring it back, or choose another base with `malefica trust --base`"
                )));
                return Ok(None);
            }
            Some(Standing::Rewritten(commit)) => {
                lines.push(Line::missing(format!(
                    "base: `{name}` moved from {accepted} to {commit}, which does not descend from it; if the change is expected, confirm it with `malefica trust --base`"
                )));
                return Ok(None);
            }
            Some(Standing::AcceptedMissing(_)) => {
                lines.push(Line::missing(format!(
                    "base: the last accepted commit of `{name}`, {accepted}, is no longer in this repository; confirm the base with `malefica trust --base`"
                )));
                return Ok(None);
            }
        },
    };
    let date = git_text(
        root,
        git,
        &[
            "show",
            "-s",
            "--date=format-local:%Y-%m-%d %H:%M UTC",
            "--format=%cd",
            commit.as_str(),
        ],
        &[("TZ", "UTC")],
    )?;
    lines.push(Line::ok(format!(
        "base: `{name}` at {commit}, committed {date}"
    )));
    lines.push(Line::ok(fetched(root, git)?));
    Ok(Some((name.clone(), commit)))
}

/// When this clone last fetched, from `FETCH_HEAD`'s time, so stale rules are visible.
fn fetched<G: Fn() -> Command + Copy>(root: &Path, git: G) -> Result<String, ConfigCheckError> {
    let path = git_text(
        root,
        git,
        &[
            "rev-parse",
            "--path-format=absolute",
            "--git-path",
            "FETCH_HEAD",
        ],
        &[],
    )?;
    let Ok(modified) = std::fs::metadata(&path).and_then(|metadata| metadata.modified()) else {
        return Ok("fetched: not since this clone was made; run `git fetch` to bring in rules merged since".to_string());
    };
    match jiff::Timestamp::try_from(modified) {
        Ok(time) => Ok(format!(
            "fetched: last at {} UTC; run `git fetch` to bring in rules merged since",
            time.strftime("%Y-%m-%d %H:%M")
        )),
        Err(_) => Ok("fetched: at a time Malefica cannot read; run `git fetch` to bring in rules merged since".to_string()),
    }
}

/// The settings' lines: what they are, whether they are trusted, and what waits.
fn settings_lines<G: Fn() -> Command + Copy>(
    root: &Path,
    settings: &SettingsStatus,
    base: Option<&(String, ObjectId)>,
    git: G,
    lines: &mut Vec<Line>,
) -> Result<(), ConfigCheckError> {
    let (trusted, pending) = match settings {
        SettingsStatus::NotConfigured => {
            lines.push(Line::missing(format!(
                "settings: the base has no `{CONFIG_DIR}/`; commit `{CONFIG_DIR}/gates.toml` and merge it into the base"
            )));
            return Ok(());
        }
        SettingsStatus::Unusable { reason } => {
            lines.push(Line::missing(format!("settings: {reason}")));
            return Ok(());
        }
        SettingsStatus::Configured {
            trusted, pending, ..
        } => (*trusted, pending),
    };
    let loaded = match base {
        Some((name, commit)) => load(
            root,
            Base::Ref {
                name,
                commit: commit.as_str(),
            },
            git,
        ),
        None => load(root, Base::NoBase, git),
    };
    let settings = match loaded {
        Ok(settings) => settings,
        Err(error) => {
            lines.push(Line::missing(format!("settings: {error}")));
            return Ok(());
        }
    };
    let names: Vec<&str> = settings
        .gates
        .verify()
        .iter()
        .map(|command| command.name())
        .collect();
    lines.push(Line::ok(format!(
        "settings: verify commands {}, and a test template",
        names
            .iter()
            .map(|name| format!("`{name}`"))
            .collect::<Vec<_>>()
            .join(", ")
    )));
    lines.push(if trusted {
        Line::ok("trust: a person trusted these commands")
    } else {
        Line::missing(
            "trust: nobody has trusted these commands, so none of them runs; run `malefica trust` in a terminal",
        )
    });
    match pending {
        Pending::None => {}
        Pending::Differs => {
            lines.push(Line::ok(
                "pending: HEAD has settings changes that apply once they are merged into the base and fetched",
            ));
            if let Some(head) = head(root, git)? {
                let moved = match read_at(root, &head, git) {
                    Ok(Some(config)) => {
                        let listing = git_bytes(
                            root,
                            git,
                            &["ls-tree", "-r", "-z", "--name-only", "--full-tree", &head],
                        )?;
                        let paths: Vec<&str> = listing
                            .split(|byte| *byte == 0)
                            .filter(|name| !name.is_empty())
                            .filter_map(|name| std::str::from_utf8(name).ok())
                            .collect();
                        config.moved_out_of_implementation(settings.gates.files(), paths)
                    }
                    Ok(None) => Ok(Vec::new()),
                    Err(error) => Err(error.to_string()),
                };
                match moved {
                    Ok(paths) if paths.is_empty() => {}
                    Ok(paths) => lines.push(Line::ok(format!(
                        "pending: once merged, the edit and commit checks stop judging {}",
                        paths
                            .iter()
                            .map(|path| format!("`{path}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))),
                    Err(reason) => lines.push(Line::missing(format!(
                        "pending: HEAD's settings cannot be read ({reason}); fix them before they are merged"
                    ))),
                }
            }
        }
        Pending::Unreadable { reason } => lines.push(Line::missing(format!(
            "pending: HEAD's settings cannot be read, and would be refused once merged: {reason}"
        ))),
    }
    Ok(())
}

/// Whether git ignores the record, so it is never committed (the evidence-record
/// decision).
fn ignore_line<G: Fn() -> Command + Copy>(root: &Path, git: G) -> Result<Line, ConfigCheckError> {
    Ok(if record_ignored(root, git)? {
        Line::ok("ignore rule: git ignores `.malefica/runtime/`")
    } else {
        Line::missing(
            "ignore rule: git does not ignore `.malefica/runtime/`, where the record lives, so it could be committed; run `malefica init`, or add `.malefica/runtime/` to `.gitignore`",
        )
    })
}

/// Whether git ignores the record's path, so the record is never committed (the
/// evidence-record decision). `malefica init` asks before and after it adds the ignore
/// rule.
///
/// # Errors
///
/// Returns [`ConfigCheckError::Git`] when git cannot answer.
pub fn record_ignored<G: Fn() -> Command>(root: &Path, git: G) -> Result<bool, ConfigCheckError> {
    let args = ["check-ignore", "-q", "--no-index", RECORD_PATH];
    let output = git()
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| failed(root, &args, error.to_string()))?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(failed(
            root,
            &args,
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        )),
    }
}

/// Whether the workflow at `path` is in `commit`, which `place` names, and which
/// release it pins.
fn workflow_line<G: Fn() -> Command + Copy>(
    root: &Path,
    commit: Option<&str>,
    place: &str,
    path: &str,
    git: G,
) -> Result<Line, ConfigCheckError> {
    let Some(tree) = commit else {
        return Ok(Line::missing(format!(
            "workflow: there is no commit yet to hold `{path}`; run `malefica ci install`, then commit it"
        )));
    };
    let spec = format!("{tree}:{path}");
    let output = git()
        .args(["cat-file", "blob", &spec])
        .current_dir(root)
        .output()
        .map_err(|error| failed(root, &["cat-file", "blob", &spec], error.to_string()))?;
    if !output.status.success() {
        return Ok(Line::missing(format!(
            "workflow: `{path}` is not on {place}, so pull requests are not judged by it; run `malefica ci install`, then commit and merge it"
        )));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let version = text.lines().find_map(|line| {
        line.trim()
            .strip_prefix("MALEFICA_VERSION: \"")
            .and_then(|rest| rest.strip_suffix('"'))
    });
    Ok(match version {
        Some(version) => Line::ok(format!(
            "workflow: `{path}` on {place} pins Malefica {version}"
        )),
        None => Line::missing(format!(
            "workflow: `{path}` on {place} pins no Malefica release that `ci install` wrote; delete it, then run `malefica ci install` again"
        )),
    })
}

/// The commit `HEAD` names, or `None` before the first commit.
fn head<G: Fn() -> Command + Copy>(
    root: &Path,
    git: G,
) -> Result<Option<String>, ConfigCheckError> {
    crate::committed_config::head_commit(root, git).map_err(|error| ConfigCheckError::Git {
        args: "rev-parse HEAD".to_string(),
        root: root.to_path_buf(),
        detail: error.to_string(),
    })
}

fn failed(root: &Path, args: &[&str], detail: String) -> ConfigCheckError {
    ConfigCheckError::Git {
        args: args.join(" "),
        root: root.to_path_buf(),
        detail,
    }
}

fn git_bytes<G: Fn() -> Command + Copy>(
    root: &Path,
    git: G,
    args: &[&str],
) -> Result<Vec<u8>, ConfigCheckError> {
    let output = git()
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| failed(root, args, error.to_string()))?;
    if !output.status.success() {
        return Err(failed(
            root,
            args,
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(output.stdout)
}

fn git_text<G: Fn() -> Command + Copy>(
    root: &Path,
    git: G,
    args: &[&str],
    env: &[(&str, &str)],
) -> Result<String, ConfigCheckError> {
    let output = git()
        .args(args)
        .envs(env.iter().copied())
        .current_dir(root)
        .output()
        .map_err(|error| failed(root, args, error.to_string()))?;
    if !output.status.success() {
        return Err(failed(
            root,
            args,
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(test)]
#[path = "config_check_tests.rs"]
mod tests;
