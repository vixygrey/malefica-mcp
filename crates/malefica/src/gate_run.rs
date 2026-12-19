//! What every gate run shares: the worktree it runs in, and the content it saw
//! (the evidence-record decision, the many-agents decision).
//!
//! The verify gate and the TDD step both record `HEAD` and the tested content when
//! their commands start and end. [`watch`] does that around a run, and reports every
//! path whose content changed while it ran, including paths a commit or checkout
//! changed by moving `HEAD`. A run whose content changed never counts as passing.

use std::path::Path;
use std::process::Command;

use thiserror::Error;

use crate::cancel::Cancel;
use crate::committed_config::{ConfigReadError, head_commit};
use crate::fs_boundary::RepositoryFs;
use crate::progress::Progress;
use crate::record_entry::{ObjectId, TestedFile};
use crate::record_store::Record;
use crate::repository_state::RepositoryStore;
use crate::tested_content::{ContentError, changed_paths, tested_content};

/// What a gate run needs from the worktree it runs in.
pub struct Worktree<'a, G: Fn() -> Command> {
    /// The worktree root, where every command runs.
    pub root: &'a Path,
    /// The worktree, opened, for the gate queue.
    pub fs: &'a RepositoryFs,
    /// The repository's trust and base file.
    pub store: &'a RepositoryStore<'a>,
    /// The worktree's evidence record.
    pub record: &'a Record<'a, G>,
    /// How to run git.
    pub git: G,
    /// The writing server's session ID, when there is one (the many-agents decision).
    pub session: Option<String>,
    /// The client name the host reports, when there is one.
    pub client: Option<String>,
    /// Raised to stop the run while it waits for its turn or its command runs.
    pub cancel: &'a Cancel,
    /// Where the run reports its stages.
    pub progress: &'a Progress,
}

/// The content a run saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Watched {
    /// `HEAD` when the run started, or `None` before the first commit.
    pub head: Option<ObjectId>,
    /// The tested content when the run started.
    pub tested_start: Vec<TestedFile>,
    /// The tested content when the run ended.
    pub tested_end: Vec<TestedFile>,
    /// Every path whose content changed while the run ran, sorted.
    pub changed: Vec<String>,
}

/// The content around a run could not be read.
#[derive(Debug, Error)]
pub enum WatchError {
    #[error("{0}")]
    Content(#[from] ContentError),
    #[error("{0}")]
    Head(#[from] ConfigReadError),
    #[error(
        "`git {args}` failed in {}: {detail}; check that git works in this repository, then run the gate again",
        dir.display()
    )]
    Git {
        args: String,
        dir: std::path::PathBuf,
        detail: String,
    },
}

/// Runs `run`, recording the content before and after it.
///
/// # Errors
///
/// Returns the error `run` returns, or a [`WatchError`] when the content cannot be
/// read, converted to the caller's error type.
pub fn watch<G, T, E>(
    root: &Path,
    git: G,
    run: impl FnOnce() -> Result<T, E>,
) -> Result<(T, Watched), E>
where
    G: Fn() -> Command + Copy,
    E: From<WatchError>,
{
    let head = head(root, git)?;
    let tested_start = tested_content(root, git).map_err(WatchError::from)?;
    let value = run()?;
    let tested_end = tested_content(root, git).map_err(WatchError::from)?;
    let head_after = self::head(root, git)?;
    let mut changed = changed_paths(&tested_start, &tested_end);
    if head != head_after {
        changed.extend(moved_paths(root, git, head.as_ref(), head_after.as_ref())?);
        changed.sort();
        changed.dedup();
    }
    Ok((
        value,
        Watched {
            head,
            tested_start,
            tested_end,
            changed,
        },
    ))
}

fn head<G: Fn() -> Command + Copy>(root: &Path, git: G) -> Result<Option<ObjectId>, WatchError> {
    let head = head_commit(root, git)?;
    Ok(head.as_deref().and_then(ObjectId::parse))
}

/// The paths whose content differs between two `HEAD`s, because a commit or checkout
/// during the run changed what the commands read.
fn moved_paths<G: Fn() -> Command + Copy>(
    root: &Path,
    git: G,
    before: Option<&ObjectId>,
    after: Option<&ObjectId>,
) -> Result<Vec<String>, WatchError> {
    // An unborn HEAD compares as the empty tree, in the repository's object format.
    let empty = || -> Result<String, WatchError> {
        git_output(root, git, &["hash-object", "-t", "tree", "/dev/null"])
            .map(|stdout| String::from_utf8_lossy(&stdout).trim().to_string())
    };
    let before = match before {
        Some(commit) => commit.as_str().to_string(),
        None => empty()?,
    };
    let after = match after {
        Some(commit) => commit.as_str().to_string(),
        None => empty()?,
    };
    let args = [
        "diff",
        "--name-only",
        "-z",
        "--no-renames",
        "--no-ext-diff",
        before.as_str(),
        after.as_str(),
        "--",
    ];
    let output = git_output(root, git, &args)?;
    Ok(output
        .split(|byte| *byte == 0)
        .filter(|raw| !raw.is_empty())
        .map(|raw| String::from_utf8_lossy(raw).into_owned())
        .filter(|path| !path.starts_with(".malefica/"))
        .collect())
}

fn git_output<G: Fn() -> Command + Copy>(
    root: &Path,
    git: G,
    args: &[&str],
) -> Result<Vec<u8>, WatchError> {
    let failed = |detail: String| WatchError::Git {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_git::{committed_repo, hermetic_git};

    #[test]
    fn a_run_that_changes_nothing_reports_nothing_changed() {
        let repo = committed_repo(&[("a.txt", "a\n")]);
        let ((), watched) = watch(repo.path(), hermetic_git, || Ok::<_, WatchError>(())).unwrap();
        assert!(watched.head.is_some());
        assert!(watched.changed.is_empty());
    }

    #[test]
    fn git_failures_around_the_run_are_errors() {
        let repo = committed_repo(&[("a.txt", "a\n")]);
        let broken = || Command::new("malefica-no-such-git");
        let error = watch(repo.path(), broken, || Ok::<_, WatchError>(())).unwrap_err();
        assert!(matches!(error, WatchError::Head(_)), "{error:?}");
        let error = git_output(repo.path(), hermetic_git, &["no-such-subcommand"]).unwrap_err();
        assert!(
            error.to_string().contains("check that git works"),
            "{error}"
        );
        let error = git_output(repo.path(), broken, &["status"]).unwrap_err();
        assert!(matches!(error, WatchError::Git { .. }), "{error:?}");
    }

    #[test]
    fn an_unborn_head_compares_as_the_empty_tree() {
        let repo = tempfile::TempDir::new().unwrap();
        crate::test_git::git(repo.path(), &["init", "-q"]);
        let head = ObjectId::parse(&"a".repeat(40));
        let error = moved_paths(repo.path(), hermetic_git, None, head.as_ref()).unwrap_err();
        // The unknown commit is the error, after the empty tree was found.
        assert!(matches!(error, WatchError::Git { .. }), "{error:?}");
    }
}
