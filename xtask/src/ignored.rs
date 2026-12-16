//! No tracked file may match an ignore rule (#118).
//!
//! Ignored files are generated or private: build output, fuzz corpora, the evidence
//! record. git keeps tracking a file after a rule starts ignoring it, and `git add -f`
//! or a version control tool's snapshot can add one, so this asks git which tracked
//! files its ignore rules cover, and reports each directory they are in.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use crate::error::XtaskError;
use crate::finding::{Check, Finding};

/// How many path segments name the directory a finding reports.
const DEPTH: usize = 2;

/// Checks the repository at `root`.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--ignored",
        "--exclude-standard",
    ];
    let output = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|source| XtaskError::Spawn {
            command: format!("git {}", args.join(" ")),
            source,
        })?;
    if !output.status.success() {
        return Err(XtaskError::CommandFailed {
            command: format!("git {}", args.join(" ")),
            status: output.status.to_string(),
        });
    }
    Ok(findings(&output.stdout))
}

/// One finding for each directory holding tracked files the ignore rules cover.
fn findings(listing: &[u8]) -> Vec<Finding> {
    let mut by_dir: BTreeMap<String, usize> = BTreeMap::new();
    for path in listing
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        let path = String::from_utf8_lossy(path);
        let segments: Vec<&str> = path.split('/').collect();
        let dir = if segments.len() > DEPTH {
            segments[..DEPTH].join("/")
        } else {
            path.to_string()
        };
        *by_dir.entry(dir).or_default() += 1;
    }
    by_dir
        .into_iter()
        .map(|(dir, count)| {
            Finding::new(
                Check::Ignored,
                &dir,
                format!("{count} tracked file(s) match an ignore rule, so they are generated or private and must not be committed"),
                format!("run `git rm -r --cached {dir}`, which keeps them on disk, and commit the removal"),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracked_ignored_files_are_reported_by_directory() {
        let found = findings(b"fuzz/target/a.o\0fuzz/target/b/c.o\0fuzz/corpus/x\0notes.log\0");
        let summary: Vec<(String, String)> = found
            .iter()
            .map(|finding| (finding.location.clone(), finding.problem.clone()))
            .collect();
        assert_eq!(summary.len(), 3);
        assert_eq!(summary[0].0, "fuzz/corpus");
        assert!(summary[1].1.starts_with("2 tracked file(s)"), "{summary:?}");
        assert_eq!(summary[2].0, "notes.log");
        assert!(found[1].fix.contains("git rm -r --cached fuzz/target"));
    }

    #[test]
    fn nothing_tracked_and_ignored_is_nothing_reported() {
        assert!(findings(b"").is_empty());
    }

    #[test]
    fn a_file_added_past_an_ignore_rule_is_found_in_a_real_repository() {
        let dir = tempfile::TempDir::new().unwrap();
        let git = |args: &[&str]| {
            let status = Command::new("git")
                .args([
                    "-c",
                    "user.email=t@e.st",
                    "-c",
                    "user.name=T",
                    "-c",
                    "commit.gpgSign=false",
                ])
                .args(args)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .current_dir(dir.path())
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?}");
        };
        git(&["init", "-q"]);
        std::fs::write(dir.path().join(".gitignore"), "/target/\n").unwrap();
        std::fs::create_dir(dir.path().join("target")).unwrap();
        std::fs::write(dir.path().join("target/out.o"), "o").unwrap();
        git(&["add", ".gitignore"]);
        assert!(check(dir.path()).unwrap().is_empty());
        git(&["add", "-f", "target/out.o"]);
        let found = check(dir.path()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].location, "target/out.o");
    }

    #[test]
    fn the_repository_tracks_no_ignored_file() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let found = check(root).unwrap();
        assert!(found.is_empty(), "{found:?}");
    }
}
