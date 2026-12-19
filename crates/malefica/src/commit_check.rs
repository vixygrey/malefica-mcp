//! The commit check [the commit Interdict]: decides whether a staged commit's judged
//! files were observed by a passing run (the evidence-record decision, the
//! evidence-slices decision, the file-classes decision, decided on #10).
//!
//! The `pre-commit` hook runs it (#12). A commit passes when:
//!
//! - it changes `.malefica/config/` and nothing else outside `.malefica/evidence/`, or
//!   does not change `.malefica/config/` at all, once `HEAD` has settings (the
//!   settings-from-the-base decision); and
//! - a passing run made under the base's current trusted commands gives every staged
//!   implementation, test, and build file the blob ID being committed, or the commit
//!   deletes it and the run saw it gone (the evidence-record decision, the file-classes
//!   decision).
//!
//! A run under other commands does not count, so a fetch that changes what passing
//! means needs a new run. Only a base with no settings yet, before adoption merges, and
//! a repository's first commit are exempt; merges, reverts, the trunk branch, and a
//! detached `HEAD` are judged like any other commit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::base_config::{SettingsError, load};
use crate::base_ref::{BaseError, current_base};
use crate::command_set::{CommandSet, CommandSetError};
use crate::committed_config::{CONFIG_DIR, ConfigReadError, head_commit, read_at};
use crate::file_class::FileClass;
use crate::file_pattern::PathError;
use crate::record_entry::{Body, Check, Context, EntryError, ObjectId, config_digest};
use crate::record_hash::Link;
use crate::record_query::{Coverage, covering_run, tree_ids};
use crate::record_store::{Record, RecordError};
use crate::repository_state::RepositoryStore;
use crate::tested_content::ContentError;
use crate::trust;

/// The reason code of a refusal for content no passing run observed.
pub const NOT_TESTED: &str = "content_not_tested";

/// The reason code of a refusal for a settings change mixed with other files.
pub const SETTINGS_NOT_ALONE: &str = "settings_not_alone";

/// Where commits keep their evidence slices, which may go with a settings change.
const EVIDENCE_DIR: &str = ".malefica/evidence";

/// The most files a refusal's message names; the entry records them all.
const MAX_LISTED: usize = 5;

/// What the commit check needs from the worktree.
pub struct Worktree<'a, G: Fn() -> Command> {
    /// The worktree root.
    pub root: &'a Path,
    /// The repository's trust and base file.
    pub store: &'a RepositoryStore<'a>,
    /// The worktree's evidence record.
    pub record: &'a Record<'a, G>,
    /// How to run git.
    pub git: G,
}

/// The commit check's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The commit may go ahead.
    Allowed {
        /// The run that observed its judged files, when it changes any.
        run: Option<u64>,
    },
    /// The commit is refused, and the refusal was recorded.
    Refused { message: String, link: Link },
}

/// A commit Malefica cannot judge, so the hook must refuse it.
#[derive(Debug, Error)]
pub enum CommitError {
    #[error("{0}")]
    Base(#[from] BaseError),
    #[error("{0}")]
    Settings(SettingsError),
    #[error("{0}")]
    Config(#[from] ConfigReadError),
    #[error("{0}")]
    Commands(#[from] CommandSetError),
    #[error("{0}")]
    Content(#[from] ContentError),
    #[error("{0}")]
    Path(#[from] PathError),
    #[error("{0}")]
    Record(#[from] RecordError),
    #[error("{0}")]
    Entry(#[from] EntryError),
    #[error("{0}")]
    Trust(#[from] trust::TrustError),
    #[error(
        "`git {args}` failed in {}: {detail}; check that git works in this repository, then commit again",
        dir.display()
    )]
    Git {
        args: String,
        dir: std::path::PathBuf,
        detail: String,
    },
}

/// Judges the commit staged in the worktree.
///
/// # Errors
///
/// Returns [`CommitError`] when the settings, the index, or the record cannot be read,
/// or a refusal cannot be recorded. The hook must treat an error as a refusal.
pub fn check<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
) -> Result<Verdict, CommitError> {
    let resolved = current_base(worktree.root, worktree.store, worktree.git)?;
    let settings = match load(worktree.root, resolved.as_base(), worktree.git) {
        Ok(settings) => settings,
        Err(SettingsError::NotConfigured { .. } | SettingsError::NoCommits) => {
            return Ok(Verdict::Allowed { run: None });
        }
        Err(error) => return Err(CommitError::Settings(error)),
    };
    let head = head_commit(worktree.root, worktree.git)?;
    let staged = staged(worktree.root, worktree.git, head.as_deref())?;
    let digest = CommandSet::of(&settings.gates).digest()?;
    let context = Context {
        config: config_digest(Some(&settings.config))?,
        commands: Some(digest.clone()),
        base: settings.base.clone(),
        session: None,
        client: None,
    };
    let refuse =
        |paths: Vec<String>, reason: &str, message: String| -> Result<Verdict, CommitError> {
            let link = worktree.record.append(
                &context,
                &Body::Refused {
                    check: Check::Commit,
                    paths,
                    reason: reason.to_string(),
                },
            )?;
            Ok(Verdict::Refused { message, link })
        };

    // Settings commits stand alone, once HEAD has settings (the settings-from-the-base
    // decision).
    let has_settings = match &head {
        Some(head) => read_at(worktree.root, head, worktree.git)?.is_some(),
        None => false,
    };
    let settings_paths: Vec<String> = staged
        .keys()
        .filter(|path| under(path, CONFIG_DIR))
        .cloned()
        .collect();
    if has_settings && !settings_paths.is_empty() {
        let others: Vec<String> = staged
            .keys()
            .filter(|path| !under(path, CONFIG_DIR) && !under(path, EVIDENCE_DIR))
            .cloned()
            .collect();
        if !others.is_empty() {
            let message = format!(
                "refused: this commit changes Malefica's settings ({}) together with other files ({}); settings changes stand alone so a reviewer sees them, so commit {CONFIG_DIR}/ on its own, then the rest",
                listed(&settings_paths),
                listed(&others)
            );
            let mut paths = settings_paths;
            paths.extend(others);
            return refuse(paths, SETTINGS_NOT_ALONE, message);
        }
    }

    let classes = settings.gates.files();
    let mut judged = BTreeMap::new();
    for (path, id) in &staged {
        if matches!(
            classes.classify(path)?,
            FileClass::Implementation | FileClass::Test | FileClass::Build
        ) {
            judged.insert(path.clone(), id.clone());
        }
    }
    if judged.is_empty() {
        return Ok(Verdict::Allowed { run: None });
    }
    let runs: Vec<_> = worktree
        .record
        .read()?
        .into_iter()
        .filter(|entry| entry.context.commands.as_ref() == Some(&digest))
        .collect();
    let coverage = covering_run(&runs, &judged, |commit, paths| {
        tree_ids(worktree.root, commit, paths, worktree.git)
    })?;
    let latest = match coverage {
        Coverage::Covered { seq } => return Ok(Verdict::Allowed { run: Some(seq) }),
        Coverage::NotCovered { latest } => latest,
    };
    let trusted = trust::check(worktree.store, &settings).is_ok();
    let judged_paths: Vec<String> = judged.keys().cloned().collect();
    let message = match (&latest, trusted) {
        (_, false) => format!(
            "refused: no passing run under the base's current commands observed {}, and those commands are not trusted yet; ask the developer to run `malefica trust` in a terminal, then run the verify gate and commit again",
            listed(&judged_paths)
        ),
        (None, true) => format!(
            "refused: no passing run under the base's current commands observed {}; run the verify gate, or the cycle's refactor step, then commit again",
            listed(&judged_paths)
        ),
        (Some(mismatch), true) => format!(
            "refused: {} {} from what the latest passing run (entry {}) observed; run the verify gate, or the cycle's refactor step, then commit again",
            listed(&mismatch.differing),
            if mismatch.differing.len() == 1 {
                "differs"
            } else {
                "differ"
            },
            mismatch.seq
        ),
    };
    let paths = latest.map_or(judged_paths, |mismatch| mismatch.differing);
    refuse(paths, NOT_TESTED, message)
}

/// Whether `path` is `dir` or under it.
fn under(path: &str, dir: &str) -> bool {
    path == dir
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Every path the commit changes, with the blob ID it commits, or `None` when it deletes
/// the path.
fn staged<G: Fn() -> Command + Copy>(
    root: &Path,
    git: G,
    head: Option<&str>,
) -> Result<BTreeMap<String, Option<ObjectId>>, CommitError> {
    let empty;
    let base = match head {
        Some(head) => head,
        None => {
            empty = text(root, git, &["hash-object", "-t", "tree", "/dev/null"])?;
            empty.as_str()
        }
    };
    let changed_args = [
        "diff",
        "--cached",
        "--name-only",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        base,
        "--",
    ];
    let changed: BTreeSet<String> = output(root, git, &changed_args)?
        .split(|byte| *byte == 0)
        .filter(|raw| !raw.is_empty())
        .map(|raw| String::from_utf8_lossy(raw).into_owned())
        .collect();
    let index_args = ["ls-files", "--stage", "-z"];
    let mut ids = BTreeMap::new();
    for record in output(root, git, &index_args)?.split(|byte| *byte == 0) {
        if record.is_empty() {
            continue;
        }
        let malformed = || CommitError::Git {
            args: index_args.join(" "),
            dir: root.to_path_buf(),
            detail: format!(
                "printed {:?}, not an index entry",
                String::from_utf8_lossy(record)
            ),
        };
        let tab = record
            .iter()
            .position(|byte| *byte == b'\t')
            .ok_or_else(malformed)?;
        let path = String::from_utf8_lossy(&record[tab + 1..]).into_owned();
        if !changed.contains(&path) {
            continue;
        }
        let meta = std::str::from_utf8(&record[..tab]).map_err(|_| malformed())?;
        let mut fields = meta.split(' ');
        let (Some(_mode), Some(id), Some(stage)) = (fields.next(), fields.next(), fields.next())
        else {
            return Err(malformed());
        };
        // Only stage 0 is what gets committed; git refuses a commit with conflicts.
        if stage == "0" {
            ids.insert(path, Some(ObjectId::parse(id).ok_or_else(malformed)?));
        }
    }
    Ok(changed
        .into_iter()
        .map(|path| {
            let id = ids.remove(&path).flatten();
            (path, id)
        })
        .collect())
}

fn output<G: Fn() -> Command + Copy>(
    root: &Path,
    git: G,
    args: &[&str],
) -> Result<Vec<u8>, CommitError> {
    let failed = |detail: String| CommitError::Git {
        args: args.join(" "),
        dir: root.to_path_buf(),
        detail,
    };
    let output = git()
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ))
    }
}

fn text<G: Fn() -> Command + Copy>(
    root: &Path,
    git: G,
    args: &[&str],
) -> Result<String, CommitError> {
    output(root, git, args).map(|stdout| String::from_utf8_lossy(&stdout).trim().to_string())
}

/// Up to [`MAX_LISTED`] paths, then a count of the rest.
fn listed(paths: &[String]) -> String {
    let shown = paths
        .iter()
        .take(MAX_LISTED)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    match paths.len().saturating_sub(MAX_LISTED) {
        0 => shown,
        rest => format!("{shown}, and {rest} more"),
    }
}

#[cfg(test)]
#[path = "commit_check_tests.rs"]
mod tests;
