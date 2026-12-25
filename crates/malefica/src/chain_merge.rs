//! Merging evidence slices of one chain by `seq` (the evidence-slices decision):
//! copies of one entry must agree, a disclosed field wins over a hidden one, and
//! neighbouring entries must chain. [`crate::slice`] reads the slices this merges.

use std::collections::BTreeMap;

use crate::record_entry::{ChainId, ObjectId};
use crate::record_hash::{ChainError, Entry};
use crate::slice::{Slice, SliceError};

/// One chain's entries, merged from every slice of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedChain {
    /// The repository's root commit, as the chain's slices name it.
    pub root: Option<ObjectId>,
    /// The entries present, by `seq`. Gaps are allowed, because a branch's slices
    /// need not hold the entries other branches made.
    pub entries: BTreeMap<u64, Entry>,
}

/// Merges slices by chain and `seq` (the evidence-slices decision): copies of one entry
/// must agree, a disclosed field wins over a hidden one, and neighbouring entries must
/// chain.
///
/// # Errors
///
/// Returns [`SliceError`] when slices of one chain name different root commits, or
/// copies of an entry or neighbouring entries disagree.
pub fn merge<'a>(
    slices: impl IntoIterator<Item = &'a Slice>,
) -> Result<BTreeMap<ChainId, MergedChain>, SliceError> {
    let mut chains: BTreeMap<ChainId, MergedChain> = BTreeMap::new();
    let mut names: BTreeMap<ChainId, String> = BTreeMap::new();
    for slice in slices {
        let header = &slice.header;
        let name = slice.file_name();
        let chain = chains
            .entry(header.chain.clone())
            .or_insert_with(|| MergedChain {
                root: header.root.clone(),
                entries: BTreeMap::new(),
            });
        names
            .entry(header.chain.clone())
            .or_insert_with(|| name.clone());
        if chain.root != header.root {
            let describe = |root: &Option<ObjectId>| {
                root.as_ref()
                    .map_or_else(|| "none".to_string(), |root| root.as_str().to_string())
            };
            return Err(SliceError::Root {
                chain: header.chain.clone(),
                first: describe(&chain.root),
                second: describe(&header.root),
            });
        }
        for entry in &slice.entries {
            match chain.entries.get_mut(&entry.seq()) {
                Some(held) => held
                    .disclose_from(entry)
                    .map_err(|source| SliceError::Chain {
                        name: name.clone(),
                        source,
                    })?,
                None => {
                    chain.entries.insert(entry.seq(), entry.clone());
                }
            }
        }
    }
    for (id, chain) in &chains {
        for (seq, entry) in &chain.entries {
            let Some(before) = seq
                .checked_sub(1)
                .and_then(|before| chain.entries.get(&before))
            else {
                continue;
            };
            if entry.prev() != Some(before.hash()) {
                return Err(SliceError::Chain {
                    name: names.get(id).cloned().unwrap_or_default(),
                    source: ChainError::Prev { seq: *seq },
                });
            }
        }
    }
    Ok(chains)
}

#[cfg(test)]
#[path = "chain_merge_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "chain_merge_prop_tests.rs"]
mod prop_tests;
