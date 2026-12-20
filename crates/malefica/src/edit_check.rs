//! The edit check [the edit Interdict]: decides whether a host's file-edit tool may
//! change the files it names (the evidence-slices decision, the many-agents decision,
//! the git-only decision, the protected-directory decision, decided on #10).
//!
//! A host runs it before an edit, through `malefica check-edit` (#14). The rules:
//!
//! 1. **Protected paths are refused:** anything under `.malefica/`, and anything with a
//!    `.git` or `.jj` segment, matched without ASCII case.
//! 2. **Paths outside the worktree are allowed**, because they are not this
//!    worktree's to judge. `check-edit` finds the repository each path is in with
//!    [`repository_of`] and judges each in its own (#179).
//! 3. **An implementation file needs an open cycle:** a TDD cycle of any key at red or
//!    green whose declared files cover it. Test, build, and other files need none.
//!
//! Each path is judged as it is on disk. The deepest part that exists is resolved with
//! `canonicalize`, which follows symbolic links and, on macOS, returns the stored
//! spelling, so an agent cannot name `app/answer_test.go` to get a test file's freedom
//! for an implementation file stored as `app/Answer_Test.go`. A path inside the
//! repository that cannot be resolved, or is not UTF-8 on disk, is refused rather than
//! treated as outside.
//!
//! Settings come from the base. A base that is not chosen, gone, rewritten, or holds
//! invalid settings refuses every edit, because nothing can be classified (the
//! settings-from-the-base decision). A base with no `.malefica/config/` yet, before the
//! adoption pull request merges, allows every edit but a protected one, and so does a
//! repository with no commits.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use thiserror::Error;

use crate::base_config::{SettingsError, load};
use crate::base_ref::{BaseError, current_base};
use crate::config::{RootError, repo_root};
use crate::cycle::{CoverError, covering};
use crate::file_class::{FileClass, FileClasses};
use crate::file_pattern::PathError;
use crate::record_entry::{Body, Check, Context, EntryError, config_digest};
use crate::record_hash::Link;
use crate::record_query::open_cycles;
use crate::record_store::{Record, RecordError};
use crate::repository_state::RepositoryStore;

/// The reason code of a refusal for an implementation file no open cycle covers.
pub const OUTSIDE_CYCLE: &str = "edit_outside_cycle";

/// The reason code of a refusal for a protected path.
pub const PROTECTED_PATH: &str = "edit_protected_path";

/// The most paths a refusal's message names; the entry records them all.
const MAX_LISTED: usize = 5;

/// What the edit check needs from the worktree.
pub struct Worktree<'a, G: Fn() -> Command> {
    /// The worktree root.
    pub root: &'a Path,
    /// The repository's trust and base file, or `None` when the repository has no
    /// commits, so nothing can be configured and only protected paths are refused.
    pub store: Option<&'a RepositoryStore<'a>>,
    /// The worktree's evidence record, which records each refusal.
    pub record: &'a Record<'a, G>,
    /// How to run git.
    pub git: G,
    /// The host's session ID, when its hook payload carries one (the many-agents
    /// decision).
    pub session: Option<String>,
    /// The host's name.
    pub client: Option<String>,
}

/// The edit check's answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    /// The edit may go ahead.
    Allowed,
    /// The edit is refused, and the refusal was recorded.
    Refused {
        /// What is wrong and what to do next.
        message: String,
        /// The reason code: [`OUTSIDE_CYCLE`] or [`PROTECTED_PATH`].
        reason: &'static str,
        /// The `refused` entry's link.
        link: Link,
    },
}

/// An edit Malefica cannot judge, so the host must not make it.
#[derive(Debug, Error)]
pub enum EditError {
    #[error("{0}")]
    Base(#[from] BaseError),
    #[error("{0}")]
    Settings(SettingsError),
    #[error(
        "cannot resolve `{path}`: {reason}; Malefica judges an edit by the file it reaches, so name the file by a path that exists or whose directory exists, then try again"
    )]
    Unresolvable { path: String, reason: String },
    #[error("{0}")]
    Path(#[from] PathError),
    #[error("{0}")]
    Cover(#[from] CoverError),
    #[error("{0}")]
    Record(#[from] RecordError),
    #[error("{0}")]
    Entry(#[from] EntryError),
    #[error(
        "cannot resolve the repository root {}: {source}; run the check from inside the repository",
        root.display()
    )]
    Root {
        root: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(
        "cannot tell which repository {} is in: {detail}; fix that repository, then try again",
        dir.display()
    )]
    Repository { dir: PathBuf, detail: String },
}

/// Where a named path leads.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// Outside the repository.
    Outside,
    /// A repository-relative path, as it is on disk.
    Inside(String),
}

/// Decides whether the host may edit `paths`, resolving relative ones against `cwd`.
///
/// A path in a repository nested in this worktree resolves inside it, so a caller
/// passes only the paths [`repository_of`] puts in this worktree, as `check-edit` does.
///
/// # Errors
///
/// Returns [`EditError`] when the settings, a path, or the record cannot be read, or a
/// refusal cannot be recorded. The host must treat an error as a refusal.
pub fn check<G: Fn() -> Command + Copy>(
    worktree: &Worktree<'_, G>,
    cwd: &Path,
    paths: &[String],
) -> Result<Verdict, EditError> {
    let root = worktree
        .root
        .canonicalize()
        .map_err(|source| EditError::Root {
            root: worktree.root.to_path_buf(),
            source,
        })?;
    let mut inside = Vec::new();
    for path in paths {
        if let Target::Inside(relative) = resolve(&root, cwd, path)? {
            inside.push(relative);
        }
    }
    if inside.is_empty() {
        return Ok(Verdict::Allowed);
    }
    let settings = match worktree.store {
        None => None,
        Some(store) => {
            let resolved = current_base(worktree.root, store, worktree.git)?;
            match load(worktree.root, resolved.as_base(), worktree.git) {
                Ok(settings) => Some(settings),
                Err(SettingsError::NotConfigured { .. } | SettingsError::NoCommits) => None,
                Err(error) => return Err(EditError::Settings(error)),
            }
        }
    };
    let context = Context {
        config: match &settings {
            Some(settings) => config_digest(Some(&settings.config))?,
            None => None,
        },
        commands: None,
        base: settings.as_ref().and_then(|settings| settings.base.clone()),
        session: worktree.session.clone(),
        client: worktree.client.clone(),
    };
    let refuse =
        |paths: Vec<String>, reason: &'static str, message: String| -> Result<Verdict, EditError> {
            let link = worktree.record.append(
                &context,
                &Body::Refused {
                    check: Check::Edit,
                    paths,
                    reason: reason.to_string(),
                },
            )?;
            Ok(Verdict::Refused {
                message,
                reason,
                link,
            })
        };

    let protected: Vec<String> = inside
        .iter()
        .filter(|path| is_protected(path))
        .cloned()
        .collect();
    if !protected.is_empty() {
        let message = format!(
            "refused: {} is version control or Malefica state, which edit tools may not change; edit project files instead, and change Malefica's settings through a reviewed commit to the base branch",
            listed(&protected)
        );
        return refuse(protected, PROTECTED_PATH, message);
    }
    let Some(settings) = settings else {
        // Not configured on the base yet: nothing to judge implementation edits by.
        return Ok(Verdict::Allowed);
    };
    let classes: &FileClasses = settings.gates.files();
    let entries = worktree.record.read()?;
    let open = open_cycles(&entries);
    let mut uncovered = Vec::new();
    for path in &inside {
        if classes.classify(path)? == FileClass::Implementation && covering(&open, path)?.is_empty()
        {
            uncovered.push(path.clone());
        }
    }
    if uncovered.is_empty() {
        return Ok(Verdict::Allowed);
    }
    let files = uncovered
        .iter()
        .take(MAX_LISTED)
        .map(|path| format!("\"{path}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let mut message = format!(
        "refused: {} {} not covered by an open TDD cycle. Write a failing test, then call malefica_tdd_cycle with step \"red\" and files [{files}].",
        listed(&uncovered),
        if uncovered.len() == 1 { "is" } else { "are" },
    );
    if !open.is_empty() {
        let keys: Vec<String> = open
            .iter()
            .map(|cycle| format!("`{}`", cycle.key))
            .collect();
        message.push_str(&format!(
            " The open cycles are {}; a cycle covers only the files its red step named.",
            keys.join(", ")
        ));
    }
    refuse(uncovered, OUTSIDE_CYCLE, message)
}

/// Whether a repository-relative path is under `.malefica/`, or has a `.git` or `.jj`
/// segment, ignoring ASCII case (the git-only decision, the protected-directory
/// decision).
pub fn is_protected(path: &str) -> bool {
    let under_malefica = path
        .split('/')
        .next()
        .is_some_and(|first| first.eq_ignore_ascii_case(".malefica"));
    under_malefica
        || path.split('/').any(|segment| {
            segment.eq_ignore_ascii_case(".git") || segment.eq_ignore_ascii_case(".jj")
        })
}

/// The repository `path`, named relative to `cwd` or absolutely, is in: the root of the
/// worktree git finds from the path's nearest existing directory, canonicalized, or
/// `None` when the path is in no repository.
///
/// A path with a `.git` or `.jj` segment is looked up from the directory above that
/// segment, so version control state belongs to the worktree it serves. When git
/// finds no worktree but a `.git` is there, the answer is an error, so a repository git
/// cannot read is never taken for no repository.
///
/// # Errors
///
/// Returns [`EditError`] when the path cannot be resolved, git cannot run, or git
/// cannot read the repository the path is in.
pub fn repository_of(
    cwd: &Path,
    path: &str,
    git: impl Fn() -> Command,
) -> Result<Option<PathBuf>, EditError> {
    let Some(resolved) = real_path(cwd, path)? else {
        return Ok(None);
    };
    let Some(existing) = resolved.ancestors().find(|dir| dir.is_dir()) else {
        return Ok(None);
    };
    let mut dir = PathBuf::new();
    for part in existing.components() {
        if let Component::Normal(name) = part
            && (name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case(".jj"))
        {
            break;
        }
        dir.push(part);
    }
    match repo_root(&dir, git) {
        Ok(top) => top
            .canonicalize()
            .map(Some)
            .map_err(|source| EditError::Root { root: top, source }),
        Err(RootError::NotAWorktree { .. }) if !dir.ancestors().any(may_hold_git) => Ok(None),
        Err(error) => Err(EditError::Repository {
            dir,
            detail: error.to_string(),
        }),
    }
}

/// Whether `dir` has a `.git`, or cannot be read to tell, which counts as having one.
fn may_hold_git(dir: &Path) -> bool {
    match dir.join(".git").symlink_metadata() {
        Ok(_) => true,
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

/// Where `path`, named relative to `cwd` or absolutely, leads on disk: its deepest
/// existing part resolved with `canonicalize`, then the rest as given. `None` when `..`
/// climbs above the file system root.
fn real_path(cwd: &Path, path: &str) -> Result<Option<PathBuf>, EditError> {
    let unresolvable = |reason: &str| EditError::Unresolvable {
        path: path.to_string(),
        reason: reason.to_string(),
    };
    let joined = if Path::new(path).is_absolute() {
        PathBuf::from(path)
    } else {
        cwd.join(path)
    };
    let Some(lexical) = lexical(&joined) else {
        return Ok(None);
    };
    // Resolve the deepest part that exists, and append the rest as given.
    let mut existing = lexical.as_path();
    let mut rest: Vec<OsString> = Vec::new();
    loop {
        match existing.canonicalize() {
            Ok(real) => {
                return Ok(Some(
                    rest.iter().rev().fold(real, |acc, part| acc.join(part)),
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match (existing.parent(), existing.file_name()) {
                    (Some(parent), Some(name)) => {
                        rest.push(name.to_os_string());
                        existing = parent;
                    }
                    _ => return Err(unresolvable("no part of it exists")),
                }
            }
            Err(error) => return Err(unresolvable(&error.to_string())),
        }
    }
}

/// Where `path`, named relative to `cwd` or absolutely, leads, judged on disk.
fn resolve(root: &Path, cwd: &Path, path: &str) -> Result<Target, EditError> {
    let unresolvable = |reason: &str| EditError::Unresolvable {
        path: path.to_string(),
        reason: reason.to_string(),
    };
    let Some(resolved) = real_path(cwd, path)? else {
        return Ok(Target::Outside);
    };
    let Ok(relative) = resolved.strip_prefix(root) else {
        return Ok(Target::Outside);
    };
    let mut parts = Vec::new();
    for part in relative.components() {
        match part {
            Component::Normal(name) => match name.to_str() {
                Some(name) => parts.push(name),
                None => return Err(unresolvable("it is not UTF-8 on disk")),
            },
            _ => return Err(unresolvable("it does not resolve to a plain path")),
        }
    }
    if parts.is_empty() {
        return Err(unresolvable("it is the repository root, not a file"));
    }
    Ok(Target::Inside(parts.join("/")))
}

/// Removes `.` and resolves `..` without touching the file system; `None` when `..`
/// would climb above the file system root.
fn lexical(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            other => out.push(other),
        }
    }
    Some(out)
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
#[path = "edit_check_tests.rs"]
pub(crate) mod tests;
