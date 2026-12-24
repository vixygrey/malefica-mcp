//! What an evidence slice discloses (the slice-disclosure decision, the
//! evidence-slices decision): the paths a slice may disclose evidence about, the runs
//! whose history it is committed on, and, for each entry, whether it is disclosed or a
//! stub and which of its values are hidden. [`crate::slice`] cuts slices with these.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

use crate::record_entry::{Body, ObjectId, RecordEntry};
use crate::record_hash::Entry;
use crate::rules_config::{Refusals, Time};
use crate::slice::{Cut, SliceError};

/// The paths a slice may disclose evidence about: every path in each of `trees`, given
/// as tree or commit IDs, read with git (the slice-disclosure decision). For a slice,
/// they are the tree being committed and the base's commit, or the parent's when no
/// base was chosen.
///
/// # Errors
///
/// Returns [`SliceError::Git`] when git cannot list a tree.
pub fn published_paths(
    repo_root: &Path,
    trees: &[&str],
    git: impl Fn() -> Command,
) -> Result<BTreeSet<String>, SliceError> {
    let mut paths = BTreeSet::new();
    for tree in trees {
        let args = ["ls-tree", "-r", "-z", "--full-tree", "--name-only", tree];
        let failed = |detail: String| SliceError::Git {
            args: args.join(" "),
            detail,
        };
        let output = git()
            .args(args)
            .current_dir(repo_root)
            .output()
            .map_err(|error| failed(error.to_string()))?;
        if !output.status.success() {
            return Err(failed(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ));
        }
        for name in output.stdout.split(|byte| *byte == 0) {
            if name.is_empty() {
                continue;
            }
            let name =
                std::str::from_utf8(name).map_err(|_| failed("a path is not UTF-8".to_string()))?;
            paths.insert(name.to_string());
        }
    }
    Ok(paths)
}

/// The `head` commits of the runs in `record` that are `tip` or its ancestors, as git
/// decides, so a slice committed on top of `tip` discloses them (the slice-disclosure
/// decision). There are none when `tip` is `None`, before the first commit. A `head`
/// the repository no longer holds is not in the history.
///
/// # Errors
///
/// Returns [`SliceError::Git`] when git cannot answer.
pub fn history_heads(
    repo_root: &Path,
    tip: Option<&ObjectId>,
    record: &[(Entry, RecordEntry)],
    git: impl Fn() -> Command,
) -> Result<BTreeSet<ObjectId>, SliceError> {
    let Some(tip) = tip else {
        return Ok(BTreeSet::new());
    };
    let heads: BTreeSet<&ObjectId> = record
        .iter()
        .filter_map(|(_, entry)| match &entry.body {
            Body::TddStep { head, .. } | Body::VerifyGate { head, .. } => head.as_ref(),
            _ => None,
        })
        .collect();
    let mut found = BTreeSet::new();
    for head in heads {
        let ask = |args: &[&str]| {
            git()
                .args(args)
                .current_dir(repo_root)
                .output()
                .map_err(|error| SliceError::Git {
                    args: args.join(" "),
                    detail: error.to_string(),
                })
        };
        let spec = format!("{head}^{{commit}}");
        if !ask(&["cat-file", "-e", &spec])?.status.success() {
            continue;
        }
        let args = ["merge-base", "--is-ancestor", head.as_str(), tip.as_str()];
        let output = ask(&args)?;
        match output.status.code() {
            Some(0) => {
                found.insert(head.clone());
            }
            Some(1) => {}
            _ => {
                return Err(SliceError::Git {
                    args: args.join(" "),
                    detail: String::from_utf8_lossy(&output.stderr).trim().to_string(),
                });
            }
        }
    }
    Ok(found)
}

/// The entries of `range` a slice discloses (the slice-disclosure decision).
pub(crate) fn disclosed_seqs(
    range: &[(Entry, RecordEntry)],
    published: &BTreeSet<String>,
    history: &BTreeSet<ObjectId>,
) -> BTreeSet<u64> {
    let is_published = |path: &str| published.contains(path);
    let mut disclosed = BTreeSet::new();
    let mut steps = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for (_, entry) in range {
        let bears = match &entry.body {
            Body::TddStep {
                tested_start,
                tested_end,
                head,
                ..
            }
            | Body::VerifyGate {
                tested_start,
                tested_end,
                head,
                ..
            } => {
                head.as_ref().is_some_and(|head| history.contains(head))
                    || tested_start
                        .iter()
                        .chain(tested_end)
                        .any(|file| is_published(&file.path))
            }
            Body::Refused { paths, .. } => paths.iter().any(|path| is_published(path)),
            Body::Opened { .. } | Body::Trusted { .. } | Body::Detected { .. } => true,
            Body::Task { .. } | Body::Bug { .. } => false,
        };
        if bears {
            disclosed.insert(entry.seq);
            if let Body::TddStep { key, .. } = &entry.body {
                keys.insert(key.as_str());
                steps.insert(entry.seq);
            }
        }
    }
    for (_, entry) in range {
        let refers = match &entry.body {
            Body::Task { key, .. } => keys.contains(key.as_str()),
            Body::Bug { red, .. } => steps.contains(red),
            _ => false,
        };
        if refers {
            disclosed.insert(entry.seq);
        }
    }
    disclosed
}

/// `entry` with every field hidden.
pub(crate) fn stub(entry: &Entry) -> Result<Entry, SliceError> {
    let mut stub = entry.clone();
    for name in entry.fields().keys() {
        stub.hide(name)?;
    }
    Ok(stub)
}

/// `entry` as a slice discloses it: every value naming an unpublished path hidden,
/// and the date, time, and refusal reason as the `[evidence]` settings say
/// (the evidence-slices decision, the slice-disclosure decision).
pub(crate) fn disclose(
    entry: &Entry,
    typed: &RecordEntry,
    cut: &Cut<'_>,
) -> Result<Entry, SliceError> {
    let published = |path: Option<&str>| path.is_some_and(|path| cut.published.contains(path));
    let mut disclosed = entry.clone();
    for name in entry.fields().keys() {
        let base = name.split_once('.').map_or(name.as_str(), |(base, _)| base);
        let value = entry.value(name);
        let path_in = |key: &str| {
            value
                .and_then(|value| value.get(key))
                .and_then(Value::as_str)
        };
        let hide = match base {
            "date" => cut.evidence.time == Time::None,
            "time" => cut.evidence.time != Time::Full,
            "reason" => {
                matches!(typed.body, Body::Refused { .. })
                    && cut.evidence.refusals == Refusals::CheckOnly
            }
            "tested_start" | "tested_end" | "markers" => !published(path_in("path")),
            "changed" | "files" => {
                matches!(typed.body, Body::TddStep { .. } | Body::VerifyGate { .. })
                    && !published(value.and_then(Value::as_str))
            }
            "paths" => {
                matches!(typed.body, Body::Refused { .. })
                    && !published(value.and_then(Value::as_str))
            }
            "selector" => {
                value.is_some_and(|value| !value.is_null()) && !published(path_in("file"))
            }
            "test_file" => {
                value.is_some_and(|value| !value.is_null()) && !published(path_in("path"))
            }
            _ => false,
        };
        if hide {
            disclosed.hide(name)?;
        }
    }
    Ok(disclosed)
}

#[cfg(test)]
#[path = "disclosure_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "disclosure_prop_tests.rs"]
mod prop_tests;
