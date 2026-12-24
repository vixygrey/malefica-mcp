//! The final code a pull request brings (the pull-request-check decision, the
//! evidence-slices decision, the many-agents decision): which files [`crate::pr_check`]
//! judges, and which runs in the merged slices observed their content at the head.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::process::Command;

use serde_json::Value;

use crate::file_class::{FileClass, FileClasses};
use crate::pr_check::{CheckError, Git, Tree};
use crate::record_entry::{ChainId, GateReceipt, GateStatus, ObjectId, TestedFile};
use crate::record_hash::{Entry, Field, Sha256Digest};
use crate::slice::MergedChain;

/// Whether the base's classes judge `path`. A path the classes cannot read is judged.
pub(crate) fn is_judged(classes: &FileClasses, path: &str) -> bool {
    !matches!(classes.classify(path), Ok(FileClass::Other))
}

/// The files the pull-request-check decision judges, with their content at the head.
pub(crate) fn judged_paths(
    base: &Tree,
    head: &Tree,
    merge: Option<&Tree>,
    classes: &FileClasses,
) -> BTreeMap<String, Option<ObjectId>> {
    let id = |tree: &Tree, path: &str| tree.get(path).map(|entry| entry.id.clone());
    base.keys()
        .chain(head.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|path| {
            let at_head = id(head, path);
            at_head != id(base, path) && merge.is_none_or(|merge| at_head != id(merge, path))
        })
        .filter(|path| is_judged(classes, path))
        .map(|path| (path.clone(), id(head, path)))
        .collect()
}

/// One disclosed, passing run that held still under the base's commands.
struct Observation {
    chain: ChainId,
    seq: u64,
    tested: BTreeMap<String, Option<ObjectId>>,
    /// Whether every tested content item is disclosed, so a path missing from it
    /// still has its `HEAD` content.
    complete: bool,
    head: Option<ObjectId>,
}

/// The runs in the merged slices that can observe content.
pub(crate) struct Evidence {
    observations: Vec<Observation>,
}

#[derive(Default)]
pub(crate) struct HeadTrees {
    trees: HashMap<ObjectId, Option<BTreeMap<String, ObjectId>>>,
}

impl Evidence {
    pub(crate) fn of(chains: &BTreeMap<ChainId, MergedChain>, commands: &Sha256Digest) -> Self {
        let mut observations = Vec::new();
        for (chain, merged) in chains {
            for entry in merged.entries.values() {
                if let Some(observation) = observation(chain, entry, commands) {
                    observations.push(observation);
                }
            }
        }
        observations.sort_by(|a, b| b.seq.cmp(&a.seq).then_with(|| a.chain.cmp(&b.chain)));
        Self { observations }
    }

    /// The newest run that observed `path` with `blob` (`None`: deleted).
    pub(crate) fn observer<G: Fn() -> Command>(
        &self,
        path: &str,
        blob: Option<&ObjectId>,
        reader: &Git<'_, G>,
        heads: &mut HeadTrees,
    ) -> Result<Option<(ChainId, u64)>, CheckError> {
        for run in &self.observations {
            let seen = match run.tested.get(path) {
                Some(seen) => Some(seen.clone()),
                None if run.complete => match &run.head {
                    Some(head) => heads
                        .content(reader, head)?
                        .map(|tree| tree.get(path).cloned()),
                    None => Some(None),
                },
                None => None,
            };
            if seen.as_ref().map(Option::as_ref) == Some(blob) {
                return Ok(Some((run.chain.clone(), run.seq)));
            }
        }
        Ok(None)
    }
}

impl HeadTrees {
    /// The blob IDs of `commit`'s tree, or `None` when the clone does not hold it, as
    /// for a commit the contributor rewrote before pushing.
    fn content<G: Fn() -> Command>(
        &mut self,
        reader: &Git<'_, G>,
        commit: &ObjectId,
    ) -> Result<Option<&BTreeMap<String, ObjectId>>, CheckError> {
        if !self.trees.contains_key(commit) {
            let spec = format!("{commit}^{{commit}}");
            let tree = if reader.succeeds(&["cat-file", "-e", &spec])? {
                Some(
                    reader
                        .tree(commit)?
                        .into_iter()
                        .map(|(path, entry)| (path, entry.id))
                        .collect(),
                )
            } else {
                None
            };
            self.trees.insert(commit.clone(), tree);
        }
        Ok(self.trees.get(commit).and_then(Option::as_ref))
    }
}

/// The names of a list's items among `fields`, such as `changed.0` for `changed`.
pub(crate) fn items<'a>(
    fields: &'a BTreeMap<String, Field>,
    base: &'a str,
) -> impl Iterator<Item = &'a String> {
    fields
        .keys()
        .filter(move |name| name.split_once('.').is_some_and(|(b, _)| b == base))
}

pub(crate) fn disclosed<'e>(entry: &'e Entry, name: &str) -> Option<&'e Value> {
    entry.value(name)
}

/// The observation a merged entry gives, when it is a disclosed passing green,
/// refactor, or verify run that held still under `commands`.
fn observation(chain: &ChainId, entry: &Entry, commands: &Sha256Digest) -> Option<Observation> {
    let kind = disclosed(entry, "kind")?.as_str()?;
    let under = disclosed(entry, "commands")?.as_str()?;
    if under != commands.as_str() {
        return None;
    }
    let fields = entry.fields();
    let names = |base| items(fields, base);
    // A hidden `changed` item still shows that something changed during the run.
    if names("changed").next().is_some() {
        return None;
    }
    let passed = |value: &Value| {
        serde_json::from_value::<GateReceipt>(value.clone())
            .is_ok_and(|receipt| receipt.status == GateStatus::Pass)
    };
    let ok = match kind {
        "tdd_step" => {
            matches!(disclosed(entry, "step")?.as_str()?, "green" | "refactor")
                && passed(disclosed(entry, "receipt")?)
        }
        "verify_gate" => {
            let receipts: Vec<&String> = names("receipts").collect();
            !receipts.is_empty()
                && receipts
                    .iter()
                    .all(|name| disclosed(entry, name).is_some_and(passed))
        }
        _ => false,
    };
    if !ok {
        return None;
    }
    let mut tested = BTreeMap::new();
    let mut complete = true;
    for name in names("tested_end") {
        match fields.get(name) {
            Some(Field::Disclosed { value, .. }) => {
                let file: TestedFile = serde_json::from_value(value.clone()).ok()?;
                tested.insert(file.path, file.blob);
            }
            _ => complete = false,
        }
    }
    let head = match disclosed(entry, "head") {
        Some(Value::Null) => None,
        Some(value) => Some(ObjectId::parse(value.as_str()?)?),
        None => {
            complete = false;
            None
        }
    };
    Some(Observation {
        chain: chain.clone(),
        seq: entry.seq(),
        tested,
        complete,
        head,
    })
}

#[cfg(test)]
#[path = "final_code_tests.rs"]
mod tests;
