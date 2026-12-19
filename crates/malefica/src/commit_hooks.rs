//! The commit hooks: `malefica hook pre-commit` and `malefica hook commit-msg`, which
//! git runs for each commit (the evidence-record decision, the evidence-slices decision, #12 decisions 4 and 5).
//!
//! - **`pre-commit`** runs the commit check under the base's settings. When the commit
//!   may go ahead and the base shares evidence, it writes a slice of every entry no
//!   staged slice holds yet, under the disclosure rules of the slice-disclosure decision and the slice-disclosure decision, and
//!   stages it, so the slice is part of the commit it describes.
//! - **`commit-msg`** refuses a message that names no issue or ticket when the base
//!   requires a reference, and adds the `Malefica-Record` trailer when the base asks
//!   for trailers. The trailer names the last entry a staged slice holds, so it always
//!   names a head the commit's own slices reach, even when another run was recorded
//!   since `pre-commit` cut them.
//!
//! - **`post-commit`** puts the commit's slices back into the index wherever the index
//!   dropped them. A partial commit (`git commit <paths>`) is made from a temporary
//!   index, which is the one `pre-commit` stages into, and git then updates the real
//!   index only for the paths given, so the slice would show as deleted and the next
//!   commit would remove it. Otherwise it changes nothing.
//!
//! They run git with the environment git gives hooks, so a partial commit's temporary
//! index (`GIT_INDEX_FILE`) is the one `pre-commit` and `commit-msg` read and stage
//! into. Before the base has settings, and in a repository's first commit, they allow
//! the commit and add nothing.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use thiserror::Error;

use crate::base_config::{Settings, SettingsError, load};
use crate::base_ref::{BaseError, current_base};
use crate::commit_check::{self, CommitError, Verdict};
use crate::committed_config::{ConfigReadError, head_commit};
use crate::fs_boundary::{FsError, RepositoryFs};
use crate::record_entry::{Body, ChainId, EntryError, ObjectId, RecordEntry, config_digest};
use crate::record_hash::Entry;
use crate::record_store::{Head, Record, RecordError};
use crate::repository_state::{RepositoryStore, StateError};
use crate::rules_config::Share;
use crate::slice::{self, Cut, EVIDENCE_DIR, SliceError};

/// What the hooks work on: one worktree, its trust and base file, and its record.
pub struct Repository<'a, G: Fn() -> Command> {
    /// The worktree root.
    pub root: &'a Path,
    /// The worktree, opened for Malefica's own writes.
    pub fs: &'a RepositoryFs,
    /// The repository's trust and base file, or `None` before the first commit, when
    /// there is nothing to judge yet.
    pub store: Option<&'a RepositoryStore<'a>>,
    /// The worktree's evidence record.
    pub record: &'a Record<'a, G>,
    /// How to run git.
    pub git: G,
}

/// What `pre-commit` decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreCommit {
    /// The commit may go ahead, with these slices staged into it.
    Allowed { staged: Vec<String> },
    /// The commit is refused, and the refusal was recorded.
    Refused { message: String },
}

/// What `commit-msg` decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommitMsg {
    /// The message is accepted, with this trailer added.
    Accepted { trailer: Option<String> },
    /// The message is refused.
    Refused { message: String },
}

/// A hook that cannot decide, so the commit must not go ahead.
#[derive(Debug, Error)]
pub enum HookError {
    #[error("{0}")]
    Commit(#[from] CommitError),
    #[error("{0}")]
    Base(#[from] BaseError),
    #[error("{0}")]
    Settings(#[from] SettingsError),
    #[error("{0}")]
    Config(#[from] ConfigReadError),
    #[error("{0}")]
    Record(#[from] RecordError),
    #[error("{0}")]
    Entry(#[from] EntryError),
    #[error("{0}")]
    Slice(#[from] SliceError),
    #[error("cannot write the slice {}: {source}; check that `.malefica/evidence/` is a directory Malefica can write, then commit again", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: FsError,
    },
    #[error(
        "cannot read the commit message in {}: {source}; git passes the message file to `malefica hook commit-msg`, so run the hook only from git",
        path.display()
    )]
    Message {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(
        "the staged slices reach entry {seq} of chain {chain}, which this worktree's record does not hold; run `malefica record verify` to see what happened to the record"
    )]
    Unrecorded { chain: ChainId, seq: u64 },
    #[error(
        "`git {args}` failed in {}: {detail}; check that git works in this repository, then commit again",
        root.display()
    )]
    Git {
        args: String,
        root: PathBuf,
        detail: String,
    },
}

/// Opens the repository's trust and base file for the hooks, or `None` when the
/// repository has no commits yet.
///
/// # Errors
///
/// Returns [`StateError`] when the file cannot be opened for another reason.
pub fn open_store<'a>(
    root: &Path,
    state: &'a crate::state_dir::StateDir,
    git: impl Fn() -> Command,
) -> Result<Option<RepositoryStore<'a>>, StateError> {
    match RepositoryStore::open(root, state, git) {
        Ok(store) => Ok(Some(store)),
        Err(StateError::NoCommits) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Runs the commit check, then writes and stages the commit's slice.
///
/// # Errors
///
/// Returns [`HookError`] when the check, the settings, the record, or git fails, or a
/// slice cannot be written. The hook must refuse the commit on an error.
pub fn pre_commit<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
) -> Result<PreCommit, HookError> {
    let Some(store) = repo.store else {
        return Ok(PreCommit::Allowed { staged: Vec::new() });
    };
    let worktree = commit_check::Worktree {
        root: repo.root,
        store,
        record: repo.record,
        git: repo.git,
    };
    if let Verdict::Refused { message, .. } = commit_check::check(&worktree)? {
        return Ok(PreCommit::Refused { message });
    }
    let Some(settings) = settings(repo, store)? else {
        return Ok(PreCommit::Allowed { staged: Vec::new() });
    };
    if settings.rules.evidence().share != Share::Commit {
        return Ok(PreCommit::Allowed { staged: Vec::new() });
    }
    let staged = stage_slices(repo, &settings)?;
    Ok(PreCommit::Allowed { staged })
}

/// Writes a slice of every entry no staged slice holds yet, under the base's
/// disclosure rules, and stages it. Returns the paths staged, none when nothing is new.
///
/// # Errors
///
/// Returns [`HookError`] when the record or git fails, or a slice cannot be written.
pub(crate) fn stage_slices<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
    settings: &Settings,
) -> Result<Vec<String>, HookError> {
    let entries = repo.record.read_entries()?;
    let Some(chain) = chain_of(&entries) else {
        return Ok(Vec::new());
    };
    let names = staged_slice_names(repo)?;
    let from = slice::next_from(&chain, names.iter().map(String::as_str));
    if entries.last().is_none_or(|(entry, _)| entry.seq() < from) {
        return Ok(Vec::new());
    }
    let tree = git_text(repo, &["write-tree"])?;
    let head = head_commit(repo.root, repo.git)?;
    // The base's commit, or the parent's when no base was chosen (the slice-disclosure decision).
    let base = settings
        .base
        .as_ref()
        .map(ObjectId::as_str)
        .or(head.as_deref());
    let trees: Vec<&str> = std::iter::once(tree.as_str()).chain(base).collect();
    let published = slice::published_paths(repo.root, &trees, repo.git)?;
    let tip = head.as_deref().and_then(ObjectId::parse);
    let history = slice::history_heads(repo.root, tip.as_ref(), &entries, repo.git)?;
    let config = config_digest(Some(&settings.config))?;
    let slices = slice::cut(
        &entries,
        &Cut {
            from,
            config: config.as_ref(),
            published: &published,
            history: &history,
            evidence: settings.rules.evidence(),
        },
    )?;
    let dir = Path::new(EVIDENCE_DIR);
    let mut staged = Vec::new();
    for cut in slices {
        let path = dir.join(cut.file_name());
        let bytes = cut.to_bytes()?;
        repo.fs
            .create_dir_all(dir)
            .and_then(|()| repo.fs.write_new(&path, &bytes))
            .map_err(|source| HookError::Write {
                path: path.clone(),
                source,
            })?;
        let relative = path.to_string_lossy().into_owned();
        git_text(repo, &["add", "--", &relative])?;
        staged.push(relative);
    }
    Ok(staged)
}

/// Checks the message in `message` for a reference, then adds the trailer to it.
///
/// # Errors
///
/// Returns [`HookError`] when the settings, the record, the message, or git fails. The
/// hook must refuse the commit on an error.
pub fn commit_msg<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
    message: &Path,
) -> Result<CommitMsg, HookError> {
    let Some(store) = repo.store else {
        return Ok(CommitMsg::Accepted { trailer: None });
    };
    let Some(settings) = settings(repo, store)? else {
        return Ok(CommitMsg::Accepted { trailer: None });
    };
    let commits = settings.rules.commits();
    if commits.require_reference() && !changes_only_evidence(repo)? {
        let text = std::fs::read_to_string(message).map_err(|source| HookError::Message {
            path: message.to_path_buf(),
            source,
        })?;
        let cleaned = stripped(repo, &text)?;
        if !commits.reference_pattern().is_match(&cleaned) {
            return Ok(CommitMsg::Refused {
                message: format!(
                    "the commit message names no issue or ticket, and the base's rules require one: nothing in it matches `{}`; add a reference, such as `Refs: #12`, then commit again",
                    commits.reference_pattern().as_str()
                ),
            });
        }
    }
    let evidence = settings.rules.evidence();
    if !evidence.commit_trailer {
        return Ok(CommitMsg::Accepted { trailer: None });
    }
    let entries = repo.record.read_entries()?;
    let Some(head) = trailer_head(repo, &entries, evidence.share)? else {
        return Ok(CommitMsg::Accepted { trailer: None });
    };
    let trailer = head.trailer();
    let file = message.to_string_lossy().into_owned();
    git_text(
        repo,
        &[
            "interpret-trailers",
            "--in-place",
            "--if-exists",
            "replace",
            "--trailer",
            &trailer,
            "--",
            &file,
        ],
    )?;
    Ok(CommitMsg::Accepted {
        trailer: Some(trailer),
    })
}

/// Puts the slices `HEAD` holds back into the index where it dropped them, and returns
/// their paths.
///
/// # Errors
///
/// Returns [`HookError`] when git fails. git ignores the result of `post-commit`, so
/// the hook says what to run instead.
pub fn post_commit<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
) -> Result<Vec<String>, HookError> {
    if head_commit(repo.root, repo.git)?.is_none() {
        return Ok(Vec::new());
    }
    let prefix = format!("{EVIDENCE_DIR}/");
    let listing = git_bytes(
        repo,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=D",
            "HEAD",
            "--",
            &prefix,
        ],
    )?;
    let dropped: Vec<String> = paths(&listing).map(str::to_string).collect();
    if dropped.is_empty() {
        return Ok(dropped);
    }
    let mut args = vec!["reset", "-q", "HEAD", "--"];
    args.extend(dropped.iter().map(String::as_str));
    git_bytes(repo, &args)?;
    Ok(dropped)
}

/// The settings at the base, or `None` before the base has any.
pub(crate) fn settings<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
    store: &RepositoryStore<'_>,
) -> Result<Option<Settings>, HookError> {
    let resolved = current_base(repo.root, store, repo.git)?;
    match load(repo.root, resolved.as_base(), repo.git) {
        Ok(settings) => Ok(Some(settings)),
        Err(SettingsError::NotConfigured { .. } | SettingsError::NoCommits) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The record's chain, from its `opened` entry.
fn chain_of(entries: &[(Entry, RecordEntry)]) -> Option<ChainId> {
    entries.iter().find_map(|(_, entry)| match &entry.body {
        Body::Opened { chain, .. } => Some(chain.clone()),
        _ => None,
    })
}

/// The head the trailer names: the last entry the staged slices of this record hold,
/// or, when the base shares no slices, the record's last entry.
pub(crate) fn trailer_head<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
    entries: &[(Entry, RecordEntry)],
    share: Share,
) -> Result<Option<Head>, HookError> {
    let Some(chain) = chain_of(entries) else {
        return Ok(None);
    };
    let last = match share {
        Share::Commit => {
            let names = staged_slice_names(repo)?;
            let Some(to) =
                slice::next_from(&chain, names.iter().map(String::as_str)).checked_sub(1)
            else {
                return Ok(None);
            };
            let found = entries.iter().find(|(entry, _)| entry.seq() == to);
            if found.is_none() {
                return Err(HookError::Unrecorded { chain, seq: to });
            }
            found
        }
        Share::None => entries.last(),
    };
    Ok(last.map(|(entry, _)| Head {
        chain,
        seq: entry.seq(),
        hash: entry.hash().clone(),
    }))
}

/// The file names of the slices in the index.
fn staged_slice_names<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
) -> Result<Vec<String>, HookError> {
    let prefix = format!("{EVIDENCE_DIR}/");
    let listing = git_bytes(repo, &["ls-files", "-z", "--", &prefix])?;
    Ok(paths(&listing)
        .filter_map(|path| path.strip_prefix(&prefix).map(str::to_string))
        .filter(|name| !name.contains('/'))
        .collect())
}

/// Whether the staged commit changes `.malefica/evidence/` and nothing else, as an
/// evidence commit does.
fn changes_only_evidence<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
) -> Result<bool, HookError> {
    let listing = git_bytes(
        repo,
        &["diff", "--cached", "--name-only", "-z", "--no-renames"],
    )?;
    let prefix = format!("{EVIDENCE_DIR}/").into_bytes();
    let changed: BTreeSet<&[u8]> = listing
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .collect();
    Ok(!changed.is_empty() && changed.iter().all(|path| path.starts_with(&prefix)))
}

/// `text` as git keeps it as a commit message, with comment lines removed, so a
/// reference in a comment does not count.
fn stripped<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
    text: &str,
) -> Result<String, HookError> {
    use std::io::Write as _;
    let args = ["stripspace", "--strip-comments"];
    let failed = |detail: String| HookError::Git {
        args: args.join(" "),
        root: repo.root.to_path_buf(),
        detail,
    };
    let mut child = (repo.git)()
        .args(args)
        .current_dir(repo.root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|error| failed(error.to_string()))?;
    if let Some(mut stdin) = child.stdin.take() {
        match stdin.write_all(text.as_bytes()) {
            Ok(()) => {}
            // git closed its input before reading all of it, as a git that fails
            // early does, so its exit status and error below say what happened
            // (#155).
            Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {}
            Err(error) => return Err(failed(error.to_string())),
        }
    }
    let output = child
        .wait_with_output()
        .map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        return Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The UTF-8 paths in a NUL-separated listing. A path that is not UTF-8 cannot be a
/// slice Malefica wrote, so it is skipped.
pub(crate) fn paths(listing: &[u8]) -> impl Iterator<Item = &str> {
    listing
        .split(|byte| *byte == 0)
        .filter(|name| !name.is_empty())
        .filter_map(|name| std::str::from_utf8(name).ok())
}

pub(crate) fn git_bytes<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
    args: &[&str],
) -> Result<Vec<u8>, HookError> {
    let failed = |detail: String| HookError::Git {
        args: args.join(" "),
        root: repo.root.to_path_buf(),
        detail,
    };
    let output = (repo.git)()
        .args(args)
        .current_dir(repo.root)
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        return Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(output.stdout)
}

fn git_text<G: Fn() -> Command + Copy>(
    repo: &Repository<'_, G>,
    args: &[&str],
) -> Result<String, HookError> {
    Ok(String::from_utf8_lossy(&git_bytes(repo, args)?)
        .trim()
        .to_string())
}

#[cfg(test)]
#[path = "commit_hooks_tests.rs"]
mod tests;
