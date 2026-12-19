//! Reading the record for an agent: entries filtered by kind, grouping key, and `seq`
//! range, a page at a time (the verification-and-provenance-layer decision, decided on
//! #13).
//!
//! A key filter matches the entries that carry a grouping key: TDD steps and tasks. The
//! record holds no source, command output, or command lines (the evidence-record
//! decision), so every entry can be shown as it is.

use thiserror::Error;

use crate::record_entry::{Body, RecordEntry};

/// The page size when the call names none.
pub const DEFAULT_LIMIT: usize = 50;

/// The largest page.
pub const MAX_LIMIT: usize = 200;

/// The entry kinds a filter may name.
pub const KINDS: &[&str] = &[
    "opened",
    "tdd_step",
    "verify_gate",
    "refused",
    "task",
    "bug",
    "trusted",
    "detected",
];

/// What to read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub kind: Option<String>,
    pub key: Option<String>,
    pub from_seq: Option<u64>,
    pub to_seq: Option<u64>,
    pub limit: Option<usize>,
}

/// One page of entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page<'a> {
    /// The matching entries, oldest first.
    pub entries: Vec<&'a RecordEntry>,
    /// The `from_seq` that reads the next page, when there is one.
    pub next_seq: Option<u64>,
}

/// A query Malefica will not run.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum QueryError {
    #[error("`kind` is `{kind}`, which is not an entry kind; use one of {}", KINDS.join(", "))]
    Kind { kind: String },
    #[error("`limit` must be 1 to {MAX_LIMIT}; ask for fewer entries and page with `from_seq`")]
    Limit,
    #[error("`from_seq` is after `to_seq`; give a range whose start is not after its end")]
    Range,
}

/// The page of `entries` that `query` asks for.
///
/// # Errors
///
/// Returns [`QueryError`] for an unknown kind, a limit out of range, or a range whose
/// start is after its end.
pub fn page<'a>(entries: &'a [RecordEntry], query: &Query) -> Result<Page<'a>, QueryError> {
    if let Some(kind) = &query.kind
        && !KINDS.contains(&kind.as_str())
    {
        return Err(QueryError::Kind { kind: kind.clone() });
    }
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if limit == 0 || limit > MAX_LIMIT {
        return Err(QueryError::Limit);
    }
    if let (Some(from), Some(to)) = (query.from_seq, query.to_seq)
        && from > to
    {
        return Err(QueryError::Range);
    }
    let mut matching = entries.iter().filter(|entry| {
        query.from_seq.is_none_or(|from| entry.seq >= from)
            && query.to_seq.is_none_or(|to| entry.seq <= to)
            && query
                .kind
                .as_deref()
                .is_none_or(|kind| entry.body.kind() == kind)
            && query
                .key
                .as_deref()
                .is_none_or(|key| key_of(&entry.body) == Some(key))
    });
    let page: Vec<&RecordEntry> = matching.by_ref().take(limit).collect();
    let next_seq = matching.next().map(|entry| entry.seq);
    Ok(Page {
        entries: page,
        next_seq,
    })
}

/// The grouping key an entry carries, if its kind has one.
fn key_of(body: &Body) -> Option<&str> {
    match body {
        Body::TddStep { key, .. } | Body::Task { key, .. } => Some(key),
        _ => None,
    }
}

#[cfg(test)]
#[path = "record_view_tests.rs"]
mod tests;
