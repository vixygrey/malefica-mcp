//! Questions the checks ask the evidence record.
//!
//! The evidence-record decision replaces TrueNorth's "a green step passed since the
//! last commit" with two questions answered from the record itself:
//!
//! - [`covering_run`]: does a passing run's content give every committed file the ID
//!   being committed? Matching content, not the same `HEAD`, is what counts, so
//!   amending a commit works, and content edited after the last passing run does not.
//! - [`cycle_state`]: what is a grouping key's current TDD step? It comes from the
//!   latest passing `tdd_step` entry, so TDD state is never a second file to keep
//!   consistent.
//!
//! The edit and commit checks (#10) decide what to do with the answers, including
//! whether a run under other settings or commands still counts.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::Command;

use crate::record_entry::{Body, GateStatus, ObjectId, RecordEntry, TestedFile};
use crate::tdd::TddStep;
use crate::tested_content::ContentError;

/// Whether a passing run covers a commit's files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Coverage {
    /// The latest passing run whose content gives every file its committed ID.
    Covered { seq: u64 },
    /// No passing run matches. `latest` is the most recent passing run and the files
    /// whose ID differs in it, or `None` when the record holds no passing run.
    NotCovered { latest: Option<Mismatch> },
}

/// The files whose committed ID differs from a passing run's content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    pub seq: u64,
    pub differing: Vec<String>,
}

/// A grouping key's current TDD step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleState {
    /// The grouping key.
    pub key: String,
    /// The step of the key's latest step that passed with its content held still.
    pub step: TddStep,
    /// That entry's `seq`.
    pub seq: u64,
    /// The files the cycle covers, as red declared them.
    pub files: Vec<String>,
    /// The `seq` of the red step that opened the current cycle, when the record holds
    /// it.
    pub red: Option<u64>,
}

impl CycleState {
    /// Whether the cycle is open: at red or green, so its files may be edited.
    pub fn is_open(&self) -> bool {
        matches!(self.step, TddStep::Red | TddStep::Green)
    }
}

/// Finds the latest passing run whose content gives every path in `committed` the ID
/// it maps to, where `None` means the commit deletes the path.
///
/// A passing run is a green or refactor `tdd_step` whose receipt passed, or a
/// `verify_gate` with at least one receipt, all passed. A run whose content changed
/// while its command ran never passes (the many-agents decision). A run's content is
/// its `HEAD` tree with its tested content applied; `head_ids` returns the IDs a
/// commit's tree gives the requested paths, leaving out paths the tree does not hold.
/// With nothing in `committed`, the latest passing run covers it.
///
/// # Errors
///
/// Returns the error `head_ids` returns.
pub fn covering_run<E>(
    entries: &[RecordEntry],
    committed: &BTreeMap<String, Option<ObjectId>>,
    mut head_ids: impl FnMut(&ObjectId, &BTreeSet<String>) -> Result<BTreeMap<String, ObjectId>, E>,
) -> Result<Coverage, E> {
    let all_paths: BTreeSet<String> = committed.keys().cloned().collect();
    let mut trees: HashMap<ObjectId, BTreeMap<String, ObjectId>> = HashMap::new();
    let mut latest = None;
    for (seq, head, tested) in passing_runs(entries) {
        let tested: BTreeMap<&str, Option<&ObjectId>> = tested
            .iter()
            .map(|file| (file.path.as_str(), file.blob.as_ref()))
            .collect();
        let needs_head = committed
            .keys()
            .any(|path| !tested.contains_key(path.as_str()));
        let tree = match head {
            Some(head) if needs_head => {
                // A tree is read for every committed path, not only the ones this run
                // needs, so a later run on the same `HEAD` that needs other paths finds
                // them in the cache.
                if !trees.contains_key(head) {
                    let ids = head_ids(head, &all_paths)?;
                    trees.insert(head.clone(), ids);
                }
                trees.get(head)
            }
            _ => None,
        };
        let differing: Vec<String> = committed
            .iter()
            .filter(|(path, id)| {
                let observed = tested
                    .get(path.as_str())
                    .copied()
                    .unwrap_or_else(|| tree.and_then(|tree| tree.get(*path)));
                observed != id.as_ref()
            })
            .map(|(path, _)| path.clone())
            .collect();
        if differing.is_empty() {
            return Ok(Coverage::Covered { seq });
        }
        latest.get_or_insert(Mismatch { seq, differing });
    }
    Ok(Coverage::NotCovered { latest })
}

/// The current TDD step of `key`: its latest `tdd_step` entry whose receipt passed and
/// whose content held still while it ran (the many-agents decision). A step that
/// failed, or saw its content change, leaves the cycle where it was.
pub fn cycle_state(entries: &[RecordEntry], key: &str) -> Option<CycleState> {
    let counts = |entry: &RecordEntry| match &entry.body {
        Body::TddStep {
            key: entry_key,
            receipt,
            changed,
            ..
        } => entry_key == key && receipt.status == GateStatus::Pass && changed.is_empty(),
        _ => false,
    };
    let latest = entries.iter().rposition(counts)?;
    let Body::TddStep { step, files, .. } = &entries[latest].body else {
        return None;
    };
    let red = entries[..=latest]
        .iter()
        .rev()
        .filter(|entry| counts(entry))
        .find(|entry| {
            matches!(
                &entry.body,
                Body::TddStep {
                    step: TddStep::Red,
                    ..
                }
            )
        })
        .map(|entry| entry.seq);
    Some(CycleState {
        key: key.to_string(),
        step: *step,
        seq: entries[latest].seq,
        files: files.clone(),
        red,
    })
}

/// Every open cycle in the record, whatever its key, ordered by key.
pub fn open_cycles(entries: &[RecordEntry]) -> Vec<CycleState> {
    let keys: BTreeSet<&str> = entries
        .iter()
        .filter_map(|entry| match &entry.body {
            Body::TddStep { key, .. } => Some(key.as_str()),
            _ => None,
        })
        .collect();
    keys.into_iter()
        .filter_map(|key| cycle_state(entries, key))
        .filter(CycleState::is_open)
        .collect()
}

/// The passing runs, newest first: each run's `seq`, `HEAD`, and tested content.
fn passing_runs(
    entries: &[RecordEntry],
) -> impl Iterator<Item = (u64, Option<&ObjectId>, &[TestedFile])> {
    entries.iter().rev().filter_map(|entry| {
        let (passed, head, tested, changed) = match &entry.body {
            Body::TddStep {
                step,
                receipt,
                head,
                tested_end,
                changed,
                ..
            } => (
                matches!(step, TddStep::Green | TddStep::Refactor)
                    && receipt.status == GateStatus::Pass,
                head,
                tested_end,
                changed,
            ),
            Body::VerifyGate {
                receipts,
                head,
                tested_end,
                changed,
                ..
            } => (
                !receipts.is_empty()
                    && receipts
                        .iter()
                        .all(|receipt| receipt.status == GateStatus::Pass),
                head,
                tested_end,
                changed,
            ),
            _ => return None,
        };
        (passed && changed.is_empty()).then_some((entry.seq, head.as_ref(), tested.as_slice()))
    })
}

/// The IDs that `commit`'s tree gives `paths`, read with `git ls-tree`, leaving out
/// paths the tree does not hold. Submodules give their commit.
///
/// # Errors
///
/// Returns [`ContentError`] when git cannot be run, fails, or prints something that
/// is not a tree listing.
pub fn tree_ids(
    repo_root: &Path,
    commit: &ObjectId,
    paths: &BTreeSet<String>,
    git: impl Fn() -> Command,
) -> Result<BTreeMap<String, ObjectId>, ContentError> {
    let args = ["ls-tree", "-r", "-z", "--full-tree", commit.as_str()];
    let failed = |detail: String| ContentError::Git {
        command: args.join(" "),
        dir: repo_root.to_path_buf(),
        detail,
    };
    // Listing the whole tree avoids pathspecs, so no path is read as a pattern, and
    // no list of paths can be too long for one command line.
    let output = git()
        .args(args)
        .current_dir(repo_root)
        .output()
        .map_err(|source| ContentError::Spawn {
            dir: repo_root.to_path_buf(),
            source,
        })?;
    if !output.status.success() {
        return Err(failed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    let mut ids = BTreeMap::new();
    for record in output.stdout.split(|byte| *byte == 0) {
        if record.is_empty() {
            continue;
        }
        let malformed = || {
            failed(format!(
                "printed {:?}, not a tree entry",
                String::from_utf8_lossy(record)
            ))
        };
        let tab = record
            .iter()
            .position(|byte| *byte == b'\t')
            .ok_or_else(malformed)?;
        // Paths are compared as bytes, so a path that is not UTF-8 never matches.
        let Some(path) = std::str::from_utf8(&record[tab + 1..])
            .ok()
            .filter(|path| paths.contains(*path))
        else {
            continue;
        };
        let id = std::str::from_utf8(&record[..tab])
            .ok()
            .and_then(|meta| meta.split(' ').nth(2))
            .and_then(ObjectId::parse)
            .ok_or_else(malformed)?;
        ids.insert(path.to_string(), id);
    }
    Ok(ids)
}

#[cfg(test)]
#[path = "record_query_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "record_query_prop_tests.rs"]
mod prop_tests;
