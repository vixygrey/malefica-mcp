//! Evidence slices: redacted parts of the record that travel with commits (the
//! evidence-slices decision, the slice-disclosure decision, decided on #106).
//! `docs/formats/slice-v1.md` specifies them.
//!
//! A slice is `.malefica/evidence/<chain>-<from>-<to>.jsonl`: a header line, then one
//! line per entry from `<from>` to `<to>`, in the record's own line format. An entry
//! that bears on a published path is disclosed, with every value that names an
//! unpublished path hidden; every other entry is a stub, with every field hidden.
//! Hiding a field leaves its digest, so a slice verifies as a chain.
//!
//! Slices from a pull request are hostile input, so [`parse`] is strict and bounded,
//! and [`merge`] checks that slices of one chain agree wherever they overlap.

use std::collections::{BTreeMap, BTreeSet};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::record_entry::{
    Body, ChainId, Check, DetectedCommand, GateReceipt, MarkerCount, ObjectId, RecordEntry,
    RedSelector, TestedFile, TrustSource,
};
use crate::record_hash::{
    ChainError, ChainStart, EncodingError, Entry, Field, Sha256Digest, verify_chain,
};
use crate::refusal_code::RefusalCode;
use crate::rules_config::{Evidence, Share};
use crate::tdd::TddStep;
use crate::test_integrity::TestFileEvidence;

/// Where slices live, relative to the repository root.
pub const EVIDENCE_DIR: &str = ".malefica/evidence";

/// The only slice format version this Malefica writes and reads.
pub const SLICE_VERSION: u64 = 1;

/// The longest line of a slice, in bytes, its newline included.
pub const MAX_LINE_BYTES: usize = 8 << 20;

/// The largest slice file, in bytes.
pub const MAX_FILE_BYTES: usize = 32 << 20;

/// The most entries one slice holds.
pub const MAX_ENTRIES: usize = 10_000;

/// A slice's first line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Header {
    /// The record's chain ID.
    pub chain: ChainId,
    /// The settings digest of the base the writer read, or `None` when that commit
    /// had no settings.
    pub config: Option<Sha256Digest>,
    /// The first entry's `seq`.
    pub from: u64,
    /// The repository's root commit, as the record's `opened` entry names it.
    pub root: Option<ObjectId>,
    /// The last entry's `seq`.
    pub to: u64,
    /// The slice format version.
    pub v: u64,
}

/// A parsed or written slice: its header and its entries, in `seq` order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slice {
    pub(crate) header: Header,
    pub(crate) entries: Vec<Entry>,
}

impl Slice {
    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The slice's file name in [`EVIDENCE_DIR`].
    pub fn file_name(&self) -> String {
        file_name(&self.header.chain, self.header.from, self.header.to)
    }

    /// The slice's bytes: each line's canonical JSON and a newline.
    ///
    /// # Errors
    ///
    /// Returns [`SliceError::Encoding`] when the encoder fails.
    pub fn to_bytes(&self) -> Result<Vec<u8>, SliceError> {
        let mut bytes = canonical_line(&self.header)?.into_bytes();
        for entry in &self.entries {
            bytes.extend(entry.to_line()?.into_bytes());
            bytes.push(b'\n');
        }
        Ok(bytes)
    }
}

/// The file name of the slice of `chain` from `from` to `to`.
pub fn file_name(chain: &ChainId, from: u64, to: u64) -> String {
    format!("{chain}-{from}-{to}.jsonl")
}

/// The chain and range a slice's file name gives, or `None` when it is not a slice's
/// name: 32 lowercase hexadecimal characters, then two decimal numbers without
/// leading zeros, the first not after the second.
pub fn parse_file_name(name: &str) -> Option<(ChainId, u64, u64)> {
    let stem = name.strip_suffix(".jsonl")?;
    let mut parts = stem.splitn(3, '-');
    let chain = ChainId::parse(parts.next()?)?;
    let from = decimal(parts.next()?)?;
    let to = decimal(parts.next()?)?;
    (from <= to).then_some((chain, from, to))
}

fn decimal(text: &str) -> Option<u64> {
    let canonical = !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && (text == "0" || !text.starts_with('0'));
    canonical.then(|| text.parse().ok()).flatten()
}

/// A slice Malefica will not write or read.
#[derive(Debug, Error)]
pub enum SliceError {
    #[error(
        "`{name}` is not a slice's file name, which is `<chain>-<from>-<to>.jsonl`; remove it from {EVIDENCE_DIR}/, which only Malefica writes"
    )]
    Name { name: String },
    #[error(
        "slice {name} is {bytes} bytes, more than the {MAX_FILE_BYTES} a slice may hold; it was not written by Malefica, so remove it"
    )]
    TooLarge { name: String, bytes: usize },
    #[error(
        "slice {name} line {line} is not acceptable: {reason}; slices are written only by Malefica, so remove this one, then rerun the verify gate and commit to write a new slice"
    )]
    Line {
        name: String,
        line: usize,
        code: RefusalCode,
        reason: String,
    },
    #[error(
        "slice {name} does not verify: {source}; it was changed after Malefica wrote it, so remove it, then rerun the verify gate and commit to write a new slice"
    )]
    Chain {
        name: String,
        #[source]
        source: ChainError,
    },
    #[error(
        "slices of chain {chain} name different root commits, {first} and {second}; one of them comes from another repository, so remove it"
    )]
    Root {
        chain: ChainId,
        first: String,
        second: String,
    },
    #[error(
        "record entry {seq} is {bytes} bytes as a slice line, more than the {MAX_LINE_BYTES} allowed, so no slice can hold it; its run saw too many changed files to share, so commit in smaller parts and rerun the verify gate"
    )]
    EntryTooLarge { seq: u64, bytes: usize },
    #[error(
        "the committed slices of chain {chain} reach entry {to}, but this worktree's record ends at entry {last}; the record was cut or replaced since those slices were written, so run `malefica record verify`"
    )]
    RecordBehind { chain: ChainId, to: u64, last: u64 },
    #[error(
        "the record has no `opened` entry first, so it cannot be sliced; run `malefica record verify`"
    )]
    NotOpened,
    #[error("`git {args}` failed: {detail}; check that git works in this repository")]
    Git { args: String, detail: String },
    #[error("{0}")]
    Encoding(#[from] EncodingError),
}

impl SliceError {
    /// The code a reader refuses the slice with, as the "Refusal codes" table of
    /// `docs/formats/slice-v1.md` lists it, or `None` when the error is not a refusal
    /// of one slice: slices that disagree in a merge, or a failure to write one.
    pub const fn refusal_code(&self) -> Option<RefusalCode> {
        match self {
            Self::Name { .. } => Some(RefusalCode::Name),
            Self::TooLarge { .. } => Some(RefusalCode::FileTooLarge),
            Self::Line { code, .. } => Some(*code),
            Self::Chain { source, .. } => source.refusal_code(),
            Self::Root { .. }
            | Self::EntryTooLarge { .. }
            | Self::RecordBehind { .. }
            | Self::NotOpened
            | Self::Git { .. }
            | Self::Encoding(_) => None,
        }
    }
}

/// Why a slice reader refused one line: the code, and the reason in words.
#[derive(Debug)]
struct LineRefusal {
    code: RefusalCode,
    reason: String,
}

impl LineRefusal {
    fn new(code: RefusalCode, reason: impl Into<String>) -> Self {
        Self {
            code,
            reason: reason.into(),
        }
    }

    /// The same refusal, its reason naming the field it is about.
    fn of_field(self, name: &str) -> Self {
        Self {
            code: self.code,
            reason: format!("`{name}` {}", self.reason),
        }
    }
}

fn canonical_line(value: &impl Serialize) -> Result<String, SliceError> {
    let mut line =
        serde_json_canonicalizer::to_string(value).map_err(|error| EncodingError::Canonical {
            detail: error.to_string(),
        })?;
    line.push('\n');
    Ok(line)
}

// The disclosure rules are in `crate::disclosure` (the slice-disclosure decision).
pub use crate::chain_merge::{MergedChain, merge};
use crate::disclosure::{disclose, disclosed_seqs, stub};
pub use crate::disclosure::{history_heads, published_paths};

// ---------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------

/// The `seq` the next slice of `chain` starts at: one more than the highest `<to>`
/// among `names`, the file names in the committed tree's [`EVIDENCE_DIR`], or 0.
pub fn next_from<'a>(chain: &ChainId, names: impl IntoIterator<Item = &'a str>) -> u64 {
    names
        .into_iter()
        .filter_map(parse_file_name)
        .filter(|(name_chain, _, _)| name_chain == chain)
        .map(|(_, _, to)| to.saturating_add(1))
        .max()
        .unwrap_or(0)
}

/// What a slice is cut under.
#[derive(Debug, Clone, Copy)]
pub struct Cut<'a> {
    /// The first `seq` to slice, from [`next_from`].
    pub from: u64,
    /// The settings digest of the base the writer read.
    pub config: Option<&'a Sha256Digest>,
    /// The paths the slice may disclose evidence about, from [`published_paths`].
    pub published: &'a BTreeSet<String>,
    /// The runs' `head` commits that are in the history the slice is committed on,
    /// from [`history_heads`] (the slice-disclosure decision).
    pub history: &'a BTreeSet<ObjectId>,
    /// The `[evidence]` settings from the base's `rules.toml`.
    pub evidence: &'a Evidence,
}

/// Cuts slices of `record`, every entry as stored with its typed form, from
/// `cut.from` to its last entry. A range over the limits is split into consecutive
/// slices. There are none when `evidence.share` is `none` or no entry is new.
///
/// # Errors
///
/// Returns [`SliceError`] when the record has no `opened` entry, ends before
/// `cut.from`, or holds an entry too large for any slice.
pub fn cut(record: &[(Entry, RecordEntry)], cut: &Cut<'_>) -> Result<Vec<Slice>, SliceError> {
    cut_within(record, cut, &LIMITS)
}

/// The limits a slice is cut and read within.
#[derive(Debug, Clone, Copy)]
struct Limits {
    line_bytes: usize,
    file_bytes: usize,
    entries: usize,
}

const LIMITS: Limits = Limits {
    line_bytes: MAX_LINE_BYTES,
    file_bytes: MAX_FILE_BYTES,
    entries: MAX_ENTRIES,
};

fn cut_within(
    record: &[(Entry, RecordEntry)],
    cut: &Cut<'_>,
    limits: &Limits,
) -> Result<Vec<Slice>, SliceError> {
    if cut.evidence.share == Share::None {
        return Ok(Vec::new());
    }
    let Some((_, first)) = record.first() else {
        return Ok(Vec::new());
    };
    let Body::Opened { chain, root, .. } = &first.body else {
        return Err(SliceError::NotOpened);
    };
    let last = first.seq + record.len() as u64 - 1;
    if cut.from > last.saturating_add(1) {
        return Err(SliceError::RecordBehind {
            chain: chain.clone(),
            to: cut.from - 1,
            last,
        });
    }
    let Ok(start) = usize::try_from(cut.from) else {
        return Ok(Vec::new());
    };
    let range = record.get(start..).unwrap_or_default();
    if range.is_empty() {
        return Ok(Vec::new());
    }
    let disclosed = disclosed_seqs(range, cut.published, cut.history);
    let mut slices = Vec::new();
    let mut entries: Vec<Entry> = Vec::new();
    let mut bytes = 0;
    // A header with the widest numbers a slice could hold bounds every header's size.
    let header = canonical_line(&Header {
        chain: chain.clone(),
        config: cut.config.cloned(),
        from: u64::MAX,
        root: root.clone(),
        to: u64::MAX,
        v: SLICE_VERSION,
    })?
    .len();
    for (stored, typed) in range {
        let entry = if disclosed.contains(&typed.seq) {
            disclose(stored, typed, cut)?
        } else {
            stub(stored)?
        };
        let line = entry.to_line()?.len() + 1;
        if line > limits.line_bytes {
            return Err(SliceError::EntryTooLarge {
                seq: typed.seq,
                bytes: line,
            });
        }
        if !entries.is_empty()
            && (entries.len() == limits.entries || header + bytes + line > limits.file_bytes)
        {
            slices.push(finish(
                chain,
                root,
                cut.config,
                std::mem::take(&mut entries),
            ));
            bytes = 0;
        }
        bytes += line;
        entries.push(entry);
    }
    if !entries.is_empty() {
        slices.push(finish(chain, root, cut.config, entries));
    }
    Ok(slices)
}

fn finish(
    chain: &ChainId,
    root: &Option<ObjectId>,
    config: Option<&Sha256Digest>,
    entries: Vec<Entry>,
) -> Slice {
    let from = entries.first().map_or(0, Entry::seq);
    let to = entries.last().map_or(from, Entry::seq);
    Slice {
        header: Header {
            chain: chain.clone(),
            config: config.cloned(),
            from,
            root: root.clone(),
            to,
            v: SLICE_VERSION,
        },
        entries,
    }
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// Reads the slice named `name` from its bytes, strictly: within the limits, every
/// line canonical, the header matching the name, one entry per `seq` with no gaps,
/// the entries forming a chain, and every disclosed entry a known kind with known
/// fields and plain paths (the evidence-slices decision, the git-only decision).
///
/// # Errors
///
/// Returns [`SliceError`] naming the slice, the line, and the first rule it breaks.
pub fn parse(name: &str, bytes: &[u8]) -> Result<Slice, SliceError> {
    let Some((chain, from, to)) = parse_file_name(name) else {
        return Err(SliceError::Name {
            name: name.to_string(),
        });
    };
    if bytes.len() > MAX_FILE_BYTES {
        return Err(SliceError::TooLarge {
            name: name.to_string(),
            bytes: bytes.len(),
        });
    }
    let line_error = |line: usize, refusal: LineRefusal| SliceError::Line {
        name: name.to_string(),
        line,
        code: refusal.code,
        reason: refusal.reason,
    };
    let Some(body) = bytes.strip_suffix(b"\n") else {
        return Err(line_error(
            1,
            LineRefusal::new(
                RefusalCode::NoNewline,
                "the file does not end with a newline",
            ),
        ));
    };
    let count = to - from + 1;
    if count > MAX_ENTRIES as u64 {
        return Err(line_error(
            1,
            LineRefusal::new(
                RefusalCode::TooManyEntries,
                format!("it names {count} entries, more than the {MAX_ENTRIES} a slice may hold"),
            ),
        ));
    }
    let mut lines = body.split(|byte| *byte == b'\n');
    let header_line = lines.next().unwrap_or_default();
    let header = parse_header(header_line, |refusal| line_error(1, refusal))?;
    if header.chain != chain || header.from != from || header.to != to {
        return Err(line_error(
            1,
            LineRefusal::new(
                RefusalCode::HeaderMismatch,
                "the header names another chain or range than the file name",
            ),
        ));
    }
    let mut entries = Vec::new();
    for (index, line) in lines.enumerate() {
        let number = index + 2;
        if line.len() + 1 > MAX_LINE_BYTES {
            return Err(line_error(
                number,
                LineRefusal::new(
                    RefusalCode::LineTooLong,
                    format!("it is more than the {MAX_LINE_BYTES} bytes a line may hold"),
                ),
            ));
        }
        let expected = from + index as u64;
        if expected > to {
            return Err(line_error(
                number,
                LineRefusal::new(
                    RefusalCode::EntryCount,
                    format!("the slice holds more lines than its range {from} to {to}"),
                ),
            ));
        }
        let text = std::str::from_utf8(line).map_err(|_| {
            line_error(
                number,
                LineRefusal::new(RefusalCode::LineMalformed, "it is not UTF-8"),
            )
        })?;
        let entry = Entry::from_line(text).map_err(|error| match error.refusal_code() {
            Some(code) => line_error(number, LineRefusal::new(code, error.to_string())),
            // Only a failing encoder gives no code: a bug, not a refusal of the line.
            None => SliceError::Encoding(EncodingError::Canonical {
                detail: error.to_string(),
            }),
        })?;
        if entry.seq() != expected {
            return Err(line_error(
                number,
                LineRefusal::new(
                    RefusalCode::EntrySeq,
                    format!(
                        "it holds entry {}, but entry {expected} comes next",
                        entry.seq()
                    ),
                ),
            ));
        }
        check_entry(&entry).map_err(|refusal| line_error(number, refusal))?;
        entries.push(entry);
    }
    if (entries.len() as u64) != count {
        return Err(line_error(
            entries.len() + 2,
            LineRefusal::new(
                RefusalCode::EntryCount,
                format!(
                    "the slice holds {} entries, but its range {from} to {to} has {count}",
                    entries.len()
                ),
            ),
        ));
    }
    verify_chain(&entries, ChainStart::Anywhere).map_err(|source| SliceError::Chain {
        name: name.to_string(),
        source,
    })?;
    Ok(Slice { header, entries })
}

fn parse_header(
    line: &[u8],
    refused: impl Fn(LineRefusal) -> SliceError,
) -> Result<Header, SliceError> {
    let malformed =
        |reason: String| refused(LineRefusal::new(RefusalCode::HeaderMalformed, reason));
    let text = std::str::from_utf8(line).map_err(|_| malformed("it is not UTF-8".to_string()))?;
    let header: Header = serde_json::from_str(text)
        .map_err(|error| malformed(format!("it is not a slice header ({error})")))?;
    if header.v != SLICE_VERSION {
        return Err(refused(LineRefusal::new(
            RefusalCode::HeaderVersion,
            format!(
                "it is slice format version {}, but this Malefica reads only version {SLICE_VERSION}",
                header.v
            ),
        )));
    }
    let canonical = canonical_line(&header)?;
    if canonical.trim_end_matches('\n') != text {
        return Err(refused(LineRefusal::new(
            RefusalCode::HeaderNotCanonical,
            "the header is not in canonical form",
        )));
    }
    Ok(header)
}

/// The fields every entry has, with their checks.
const SHARED: &[(&str, Shape)] = &[
    ("v", Shape::Version),
    ("kind", Shape::Kind),
    ("date", Shape::Text),
    ("time", Shape::Text),
    ("config", Shape::OptionalDigest),
    ("commands", Shape::OptionalDigest),
    ("base", Shape::OptionalObject),
    ("session", Shape::OptionalText),
    ("client", Shape::OptionalText),
];

/// What a field's value must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Version,
    Kind,
    Text,
    OptionalText,
    Seq,
    Digest,
    OptionalDigest,
    OptionalObject,
    Chain,
    Step,
    Check,
    Source,
    Receipt,
    Tested,
    Marker,
    Path,
    Pattern,
    Selector,
    TestFile,
    Detected,
}

/// A kind's own fields: the name, whether it is a list, and its shape.
fn kind_fields(kind: &str) -> Option<&'static [(&'static str, bool, Shape)]> {
    Some(match kind {
        "opened" => &[
            ("chain", false, Shape::Chain),
            ("runtime", false, Shape::Text),
            ("root", false, Shape::OptionalObject),
        ],
        "tdd_step" => &[
            ("step", false, Shape::Step),
            ("key", false, Shape::Text),
            ("files", true, Shape::Pattern),
            ("receipt", false, Shape::Receipt),
            ("test_file", false, Shape::TestFile),
            ("selector", false, Shape::Selector),
            ("markers", true, Shape::Marker),
            ("head", false, Shape::OptionalObject),
            ("tested_start", true, Shape::Tested),
            ("tested_end", true, Shape::Tested),
            ("changed", true, Shape::Path),
        ],
        "verify_gate" => &[
            ("receipts", true, Shape::Receipt),
            ("head", false, Shape::OptionalObject),
            ("tested_start", true, Shape::Tested),
            ("tested_end", true, Shape::Tested),
            ("changed", true, Shape::Path),
        ],
        "refused" => &[
            ("check", false, Shape::Check),
            ("paths", true, Shape::Path),
            ("reason", false, Shape::Text),
        ],
        "task" => &[
            ("name", false, Shape::Text),
            ("key", false, Shape::Text),
            ("tracker", false, Shape::OptionalText),
            ("requirements", true, Shape::Text),
        ],
        "bug" => &[
            ("bug", false, Shape::Text),
            ("link", false, Shape::OptionalText),
            ("red", false, Shape::Seq),
        ],
        "trusted" => &[
            ("granted", false, Shape::Digest),
            ("source", false, Shape::Source),
        ],
        "detected" => &[
            ("verify", true, Shape::Detected),
            ("test", false, Shape::OptionalDigest),
        ],
        _ => return None,
    })
}

/// Checks one entry of a slice: a stub, with every field hidden, or a disclosed
/// entry of a known kind, with exactly that kind's fields and every disclosed value in
/// its shape.
fn check_entry(entry: &Entry) -> Result<(), LineRefusal> {
    let kind_refused = |reason: String| LineRefusal::new(RefusalCode::EntryKind, reason);
    let fields = entry.fields();
    if fields
        .values()
        .all(|field| matches!(field, Field::Hidden { .. }))
    {
        return Ok(());
    }
    let kind = match entry.value("kind") {
        Some(Value::String(kind)) => kind.as_str(),
        Some(_) => return Err(kind_refused("its `kind` is not a string".to_string())),
        None => {
            return Err(kind_refused(
                "it discloses fields but hides its `kind`, which a disclosed entry always shows"
                    .to_string(),
            ));
        }
    };
    if entry.value("v").is_none() {
        return Err(kind_refused(
            "it discloses fields but hides its `v`, which a disclosed entry always shows"
                .to_string(),
        ));
    }
    let Some(own) = kind_fields(kind) else {
        return Err(kind_refused(format!(
            "its kind `{}` is not one this Malefica knows",
            kind.escape_debug()
        )));
    };
    let mut positions: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (name, field) in fields {
        let (base, position) = match name.split_once('.') {
            Some((base, position)) => (base, Some(position)),
            None => (name.as_str(), None),
        };
        let (list, shape) =
            if let Some((_, shape)) = SHARED.iter().find(|(shared, _)| *shared == base) {
                (false, *shape)
            } else if let Some((_, list, shape)) = own.iter().find(|(own, _, _)| *own == base) {
                (*list, *shape)
            } else {
                return Err(LineRefusal::new(
                    RefusalCode::EntryFields,
                    format!("it has the field `{name}`, which a `{kind}` entry does not have"),
                ));
            };
        match (list, position) {
            (true, Some(position)) => {
                positions
                    .entry(base)
                    .or_default()
                    .push(position.parse().map_err(|_| {
                        LineRefusal::new(
                            RefusalCode::ListBroken,
                            format!("`{name}` is not a list item"),
                        )
                    })?)
            }
            (false, None) => {}
            _ => {
                return Err(LineRefusal::new(
                    RefusalCode::ListBroken,
                    format!("the field `{name}` is not written as a `{kind}` entry writes it"),
                ));
            }
        }
        if let Field::Disclosed { value, .. } = field {
            check_shape(shape, value).map_err(|refusal| refusal.of_field(name))?;
        }
    }
    let mut required: Vec<&str> = SHARED.iter().map(|(name, _)| *name).collect();
    required.extend(
        own.iter()
            .filter(|(_, list, _)| !list)
            .map(|(name, _, _)| *name),
    );
    if let Some(missing) = required.iter().find(|name| !fields.contains_key(**name)) {
        return Err(LineRefusal::new(
            RefusalCode::EntryFields,
            format!("it lacks the field `{missing}`, which every `{kind}` entry has"),
        ));
    }
    for (base, mut items) in positions {
        items.sort_unstable();
        if !items.iter().copied().eq(0..items.len()) {
            return Err(LineRefusal::new(
                RefusalCode::ListBroken,
                format!("the list `{base}` has gaps"),
            ));
        }
    }
    Ok(())
}

fn typed<T: DeserializeOwned>(value: &Value) -> Result<T, LineRefusal> {
    serde_json::from_value(value.clone()).map_err(|error| {
        LineRefusal::new(
            RefusalCode::ValueShape,
            format!("is not in its shape ({error})"),
        )
    })
}

fn check_shape(shape: Shape, value: &Value) -> Result<(), LineRefusal> {
    match shape {
        Shape::Version => match value.as_u64() {
            Some(1) => Ok(()),
            _ => Err(LineRefusal::new(
                RefusalCode::EntryVersion,
                "is not entry schema version 1",
            )),
        },
        Shape::Kind | Shape::Text => typed::<String>(value).map(drop),
        Shape::OptionalText => typed::<Option<String>>(value).map(drop),
        Shape::Seq => typed::<u64>(value).map(drop),
        Shape::Digest => typed::<Sha256Digest>(value).map(drop),
        Shape::OptionalDigest => typed::<Option<Sha256Digest>>(value).map(drop),
        Shape::OptionalObject => typed::<Option<ObjectId>>(value).map(drop),
        Shape::Chain => typed::<ChainId>(value).map(drop),
        Shape::Step => typed::<TddStep>(value).map(drop),
        Shape::Check => typed::<Check>(value).map(drop),
        Shape::Source => typed::<TrustSource>(value).map(drop),
        Shape::Receipt => typed::<GateReceipt>(value).map(drop),
        Shape::Detected => typed::<DetectedCommand>(value).map(drop),
        Shape::Tested => plain_path(&typed::<TestedFile>(value)?.path),
        Shape::Marker => plain_path(&typed::<MarkerCount>(value)?.path),
        Shape::Path => plain_path(&typed::<String>(value)?),
        Shape::Pattern => {
            let pattern = typed::<String>(value)?;
            // Wildcards stand for path characters, so the rest must be a plain path.
            plain_path(&pattern.replace(['*', '?'], "x"))
        }
        Shape::Selector => match typed::<Option<RedSelector>>(value)? {
            Some(selector) => plain_path(&selector.file),
            None => Ok(()),
        },
        Shape::TestFile => match typed::<Option<TestFileEvidence>>(value)? {
            Some(evidence) => plain_path(&evidence.path),
            None => Ok(()),
        },
    }
}

/// Checks that `path` is repository-relative and normalized, with nothing under `.git`
/// or `.jj` (the evidence-slices decision, the git-only decision).
fn plain_path(path: &str) -> Result<(), LineRefusal> {
    let refused = |reason: String| LineRefusal::new(RefusalCode::Path, reason);
    let escaped = path.escape_debug();
    if path.is_empty() || path.starts_with('/') {
        return Err(refused(format!(
            "names `{escaped}`, which is not a repository-relative path"
        )));
    }
    if path.chars().any(char::is_control) {
        return Err(refused(format!(
            "names `{escaped}`, which holds a control character"
        )));
    }
    for segment in path.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return Err(refused(format!(
                "names `{escaped}`, which is not a normalized path"
            )));
        }
        if segment.eq_ignore_ascii_case(".git") || segment.eq_ignore_ascii_case(".jj") {
            return Err(refused(format!(
                "names `{escaped}`, which is under version control state"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "slice_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "slice_prop_tests.rs"]
pub(crate) mod prop_tests;
