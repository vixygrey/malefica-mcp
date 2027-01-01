//! Hashing for the evidence record: salted field digests, entry hashes, and chains.
//!
//! The evidence-record decision hashes every field on its own, so an evidence slice can
//! hide a field and still verify (the evidence-slices decision). The exact encoding is
//! in `docs/formats/record-v1.md`:
//!
//! - A field's digest is the SHA-256 of the canonical JSON (RFC 8785) of
//!   `[salt, name, value]`.
//! - An entry's hash is the SHA-256 of the canonical JSON of
//!   `{"digests": {name: digest, ...}, "prev": prev, "seq": seq}`.
//! - A record line is the canonical JSON of the entry, and nothing else, so each entry
//!   has exactly one byte form and no two parsers can read one line differently.
//!
//! Canonical JSON writes every number as an IEEE 754 double, so two integers above
//! 2^53 can share one encoding, and so can two different decimals. Field values are
//! therefore limited to integers in the safe range, and floating-point numbers are
//! refused.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;
use thiserror::Error;

use crate::digest::{hex, sha256};
use crate::refusal_code::RefusalCode;

/// The largest integer every canonical JSON implementation reads back exactly.
pub const MAX_SAFE_INTEGER: u64 = (1 << 53) - 1;

/// The number of bytes in a salt.
const SALT_BYTES: usize = 16;

/// The number of hexadecimal characters in a SHA-256 digest.
const DIGEST_HEX_LEN: usize = 64;

/// A record value, a field, or an entry that breaks the record's encoding rules.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EncodingError {
    /// A field name outside the record's naming rule.
    #[error(
        "field name `{name}` is not allowed; a field name is lowercase ASCII letters, digits, and `_`, starting with a letter, optionally followed by `.` and a list position such as `.0`"
    )]
    FieldName { name: String },
    /// A number canonical JSON cannot keep exact.
    #[error(
        "field `{name}` holds the number {number}, which canonical JSON cannot keep exact; record values use integers from -{MAX_SAFE_INTEGER} to {MAX_SAFE_INTEGER} only"
    )]
    Number { name: String, number: String },
    /// A sequence number above the safe range.
    #[error(
        "sequence number {seq} is above {MAX_SAFE_INTEGER}, which canonical JSON cannot keep exact; the record cannot grow past it"
    )]
    Seq { seq: u64 },
    /// A salt that is not 32 lowercase hexadecimal characters.
    #[error("field `{name}` has the salt `{salt}`; a salt is 32 lowercase hexadecimal characters")]
    Salt { name: String, salt: String },
    /// A digest or hash that is not 64 lowercase hexadecimal characters.
    #[error(
        "`{value}` is not a SHA-256 digest; digests and hashes are 64 lowercase hexadecimal characters"
    )]
    Digest { value: String },
    /// The canonical JSON encoder failed.
    #[error("cannot encode the entry as canonical JSON: {detail}; report this as a Malefica bug")]
    Canonical { detail: String },
}

impl EncodingError {
    /// The code a reader refuses with for this error, or `None` when the encoder
    /// itself failed, which is a bug and not a refusal.
    pub const fn refusal_code(&self) -> Option<RefusalCode> {
        match self {
            Self::FieldName { .. } => Some(RefusalCode::FieldName),
            Self::Number { .. } | Self::Seq { .. } => Some(RefusalCode::NumberUnsafe),
            Self::Salt { .. } => Some(RefusalCode::Salt),
            Self::Digest { .. } => Some(RefusalCode::Digest),
            Self::Canonical { .. } => None,
        }
    }
}

/// A record line that cannot be read as an entry.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum LineError {
    /// The line is not JSON in the entry's shape.
    #[error(
        "the line is not a record entry ({detail}); the record was edited outside Malefica, so keep it for review"
    )]
    Malformed { detail: String },
    /// The line is an entry, but not in its one canonical form.
    #[error(
        "the line is not in canonical form, so it was not written by Malefica; keep the record for review"
    )]
    NotCanonical,
    /// The line breaks an encoding rule.
    #[error(transparent)]
    Encoding(#[from] EncodingError),
}

impl LineError {
    /// The code a reader refuses the line with, as [`EncodingError::refusal_code`]
    /// gives it for an encoding rule.
    pub const fn refusal_code(&self) -> Option<RefusalCode> {
        match self {
            Self::Malformed { .. } => Some(RefusalCode::LineMalformed),
            Self::NotCanonical => Some(RefusalCode::LineNotCanonical),
            Self::Encoding(error) => error.refusal_code(),
        }
    }
}

/// A chain that does not verify.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ChainError {
    /// An entry's `seq` is not the one after the entry before it.
    #[error(
        "the entry at position {position} has seq {found}, but {expected} comes next; entries were removed, reordered, or inserted, so keep the record for review"
    )]
    Seq {
        position: usize,
        expected: u64,
        found: u64,
    },
    /// An entry's `prev` is not the hash of the entry before it.
    #[error(
        "entry {seq} does not point to the entry before it; an entry before it was changed or removed, so keep the record for review"
    )]
    Prev { seq: u64 },
    /// An entry's `hash` does not match its fields.
    #[error(
        "entry {seq} does not match its hash; it was changed after Malefica wrote it, so keep the record for review"
    )]
    Hash { seq: u64 },
    /// Two copies of an entry, such as one in each of two slices, disagree.
    #[error(
        "two copies of entry {seq} disagree, so one of them was changed after Malefica wrote it; keep both for review"
    )]
    Conflict { seq: u64 },
    /// An entry breaks an encoding rule.
    #[error("entry {seq} breaks the record format: {source}")]
    Encoding {
        seq: u64,
        #[source]
        source: EncodingError,
    },
}

impl ChainError {
    /// The code a reader refuses the chain with, or `None` for copies of an entry
    /// that disagree, which only a merge of several slices shows.
    pub const fn refusal_code(&self) -> Option<RefusalCode> {
        match self {
            Self::Seq { .. } => Some(RefusalCode::ChainSeq),
            Self::Prev { .. } => Some(RefusalCode::ChainPrev),
            Self::Hash { .. } => Some(RefusalCode::ChainHash),
            Self::Conflict { .. } => None,
            Self::Encoding { source, .. } => source.refusal_code(),
        }
    }
}

/// A failure to draw random bytes from the operating system.
#[derive(Debug, Error)]
#[error(
    "cannot read random bytes from the operating system: {detail}; Malefica needs them for salts and IDs, so check the system's random source"
)]
pub struct RandomError {
    detail: String,
}

/// Fills `bytes` from the operating system's random source.
///
/// # Errors
///
/// Returns [`RandomError`] when the random source fails.
pub fn fill_random(bytes: &mut [u8]) -> Result<(), RandomError> {
    getrandom::fill(bytes).map_err(|error| RandomError {
        detail: error.to_string(),
    })
}

/// 128 random bits that stop anyone confirming a guess about a hidden field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Salt([u8; SALT_BYTES]);

impl Salt {
    /// A fresh salt from the operating system's random source.
    ///
    /// # Errors
    ///
    /// Returns [`RandomError`] when the random source fails.
    pub fn random() -> Result<Self, RandomError> {
        let mut bytes = [0; SALT_BYTES];
        fill_random(&mut bytes)?;
        Ok(Self(bytes))
    }

    /// A salt with the given bytes.
    pub const fn from_bytes(bytes: [u8; SALT_BYTES]) -> Self {
        Self(bytes)
    }

    fn to_hex(self) -> String {
        hex(&self.0)
    }

    fn from_hex(name: &str, text: &str) -> Result<Self, EncodingError> {
        let invalid = || EncodingError::Salt {
            name: name.to_string(),
            salt: text.to_string(),
        };
        let (pairs, rest) = text.as_bytes().as_chunks::<2>();
        if pairs.len() != SALT_BYTES || !rest.is_empty() {
            return Err(invalid());
        }
        let mut salt = [0; SALT_BYTES];
        for (slot, [high, low]) in salt.iter_mut().zip(pairs) {
            *slot = (hex_value(*high).ok_or_else(invalid)? << 4)
                | hex_value(*low).ok_or_else(invalid)?;
        }
        Ok(Self(salt))
    }
}

impl fmt::Debug for Salt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Salt({})", self.to_hex())
    }
}

/// A SHA-256 digest, held as 64 lowercase hexadecimal characters.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256Digest(String);

impl Sha256Digest {
    /// Checks and wraps a digest written as hexadecimal.
    ///
    /// # Errors
    ///
    /// Returns [`EncodingError::Digest`] unless `text` is 64 lowercase hexadecimal
    /// characters.
    pub fn parse(text: &str) -> Result<Self, EncodingError> {
        if text.len() == DIGEST_HEX_LEN && text.bytes().all(|byte| hex_value(byte).is_some()) {
            Ok(Self(text.to_string()))
        } else {
            Err(EncodingError::Digest {
                value: text.to_string(),
            })
        }
    }

    /// The digest as 64 lowercase hexadecimal characters.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The SHA-256 of `bytes`.
    pub(crate) fn of(bytes: &[u8]) -> Self {
        Self(sha256(bytes))
    }
}

impl fmt::Debug for Sha256Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Sha256Digest({})", self.0)
    }
}

impl Serialize for Sha256Digest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Sha256Digest {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

impl fmt::Display for Sha256Digest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A field as an entry holds it: its value and salt, or only its digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    /// The value and the salt it was hashed with.
    Disclosed { value: Value, salt: Salt },
    /// Only the digest, so the value stays private and the entry still verifies.
    Hidden { digest: Sha256Digest },
}

/// The position of an entry in its chain: its `seq` and its `hash`. Tool results
/// carry it beside their receipt, so an agent can cite an entry it cannot alter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub seq: u64,
    pub hash: Sha256Digest,
}

/// One record entry: its place in the chain, its hash, and its fields by name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    seq: u64,
    prev: Option<Sha256Digest>,
    hash: Sha256Digest,
    fields: BTreeMap<String, Field>,
}

/// Where a chain is expected to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainStart {
    /// At `seq` 0 with no `prev`: a whole record.
    Genesis,
    /// At any entry: part of a record, such as an evidence slice.
    Anywhere,
}

impl Entry {
    /// Builds and hashes the entry at `seq` after `prev`, with a fresh salt from
    /// `salt` for each field.
    ///
    /// # Errors
    ///
    /// Returns [`EncodingError`] when a name, a value, or `seq` breaks the encoding
    /// rules, and passes on the error `salt` returns.
    pub fn seal<E>(
        seq: u64,
        prev: Option<Sha256Digest>,
        values: BTreeMap<String, Value>,
        mut salt: impl FnMut() -> Result<Salt, E>,
    ) -> Result<Self, SealError<E>> {
        let mut fields = BTreeMap::new();
        for (name, value) in values {
            let salt = salt().map_err(SealError::Salt)?;
            fields.insert(name, Field::Disclosed { value, salt });
        }
        let hash = entry_hash(seq, prev.as_ref(), &fields)?;
        Ok(Self {
            seq,
            prev,
            hash,
            fields,
        })
    }

    /// The entry's sequence number.
    pub const fn seq(&self) -> u64 {
        self.seq
    }

    /// The hash of the entry before this one, or `None` for the first entry.
    pub const fn prev(&self) -> Option<&Sha256Digest> {
        self.prev.as_ref()
    }

    /// The entry's hash.
    pub const fn hash(&self) -> &Sha256Digest {
        &self.hash
    }

    /// The entry's `seq` and `hash`.
    pub fn link(&self) -> Link {
        Link {
            seq: self.seq,
            hash: self.hash.clone(),
        }
    }

    /// The entry's fields by name.
    pub const fn fields(&self) -> &BTreeMap<String, Field> {
        &self.fields
    }

    /// The value of a disclosed field, or `None` when it is hidden or absent.
    pub fn value(&self, name: &str) -> Option<&Value> {
        match self.fields.get(name) {
            Some(Field::Disclosed { value, .. }) => Some(value),
            _ => None,
        }
    }

    /// Replaces a disclosed field with its digest. The entry's hash is unchanged, so
    /// the entry still verifies. A field that is absent or already hidden is left
    /// as it is.
    ///
    /// # Errors
    ///
    /// Returns [`EncodingError`] when the field breaks the encoding rules.
    pub fn hide(&mut self, name: &str) -> Result<(), EncodingError> {
        if let Some(field) = self.fields.get_mut(name)
            && let Field::Disclosed { value, salt } = field
        {
            let digest = field_digest(*salt, name, value)?;
            *field = Field::Hidden { digest };
        }
        Ok(())
    }

    /// Takes every field `other` discloses and this copy hides, when both are copies of
    /// one entry: the same `seq`, `prev`, `hash`, and field names, with each disclosed
    /// value matching the other copy's digest. Two slices that disclose different
    /// parts of one entry merge this way (the evidence-slices decision).
    ///
    /// # Errors
    ///
    /// Returns [`ChainError::Conflict`] when the copies differ, leaving this copy
    /// unchanged, and [`ChainError::Encoding`] when a field breaks the encoding rules.
    pub fn disclose_from(&mut self, other: &Self) -> Result<(), ChainError> {
        let conflict = || ChainError::Conflict { seq: self.seq };
        if self.seq != other.seq
            || self.prev != other.prev
            || self.hash != other.hash
            || !self.fields.keys().eq(other.fields.keys())
        {
            return Err(conflict());
        }
        let encoding = |source| ChainError::Encoding {
            seq: self.seq,
            source,
        };
        let mut taken = Vec::new();
        for (name, field) in &self.fields {
            let theirs = &other.fields[name];
            let digest = |field: &Field| match field {
                Field::Disclosed { value, salt } => field_digest(*salt, name, value),
                Field::Hidden { digest } => Ok(digest.clone()),
            };
            if digest(field).map_err(encoding)? != digest(theirs).map_err(encoding)? {
                return Err(conflict());
            }
            if matches!(field, Field::Hidden { .. }) && matches!(theirs, Field::Disclosed { .. }) {
                taken.push((name.clone(), theirs.clone()));
            }
        }
        self.fields.extend(taken);
        Ok(())
    }

    /// Recomputes the entry's hash from its fields and compares it with `hash`.
    ///
    /// # Errors
    ///
    /// Returns [`ChainError::Hash`] when they differ, and [`ChainError::Encoding`]
    /// when a field breaks the encoding rules.
    pub fn verify(&self) -> Result<(), ChainError> {
        let computed =
            entry_hash(self.seq, self.prev.as_ref(), &self.fields).map_err(|source| {
                ChainError::Encoding {
                    seq: self.seq,
                    source,
                }
            })?;
        if computed == self.hash {
            Ok(())
        } else {
            Err(ChainError::Hash { seq: self.seq })
        }
    }

    /// The entry as one record line: its canonical JSON, without a newline.
    ///
    /// # Errors
    ///
    /// Returns [`EncodingError::Canonical`] when the encoder fails.
    pub fn to_line(&self) -> Result<String, EncodingError> {
        canonical(&LineEntry::from(self))
    }

    /// Reads an entry from one record line, which must be its canonical JSON.
    ///
    /// The entry's hash is not checked here; [`Entry::verify`] and [`verify_chain`]
    /// check it.
    ///
    /// # Errors
    ///
    /// Returns [`LineError`] when the line is not an entry, is not canonical, or
    /// breaks an encoding rule.
    pub fn from_line(line: &str) -> Result<Self, LineError> {
        let parsed: LineEntry =
            serde_json::from_str(line).map_err(|error| LineError::Malformed {
                detail: error.to_string(),
            })?;
        let entry = Self::try_from(parsed)?;
        if entry.to_line()? == line {
            Ok(entry)
        } else {
            Err(LineError::NotCanonical)
        }
    }
}

/// A failure to seal an entry.
#[derive(Debug, Error)]
pub enum SealError<E> {
    /// The salt source failed.
    #[error(transparent)]
    Salt(E),
    /// A field, a value, or the sequence number breaks the encoding rules.
    #[error(transparent)]
    Encoding(#[from] EncodingError),
}

/// The digest of one field: the SHA-256 of the canonical JSON of `[salt, name, value]`.
///
/// # Errors
///
/// Returns [`EncodingError`] when the name or the value breaks the encoding rules.
pub fn field_digest(salt: Salt, name: &str, value: &Value) -> Result<Sha256Digest, EncodingError> {
    check_name(name)?;
    check_value(name, value)?;
    let encoded = canonical(&(salt.to_hex(), name, value))?;
    Ok(Sha256Digest::of(encoded.as_bytes()))
}

/// Checks that `entries` form one unbroken chain, each matching its hash, and
/// returns the last entry's link, or `None` when there are no entries.
///
/// # Errors
///
/// Returns the first [`ChainError`] found, in chain order.
pub fn verify_chain<'a>(
    entries: impl IntoIterator<Item = &'a Entry>,
    start: ChainStart,
) -> Result<Option<Link>, ChainError> {
    let mut last: Option<Link> = None;
    for (position, entry) in entries.into_iter().enumerate() {
        let expected = match (&last, start) {
            (Some(link), _) => Some(link.seq + 1),
            (None, ChainStart::Genesis) => Some(0),
            (None, ChainStart::Anywhere) => None,
        };
        if let Some(expected) = expected
            && entry.seq != expected
        {
            return Err(ChainError::Seq {
                position,
                expected,
                found: entry.seq,
            });
        }
        let prev_matches = match (&last, start) {
            (Some(link), _) => entry.prev.as_ref() == Some(&link.hash),
            (None, ChainStart::Genesis) => entry.prev.is_none(),
            // A part of a record starts wherever it starts. Only seq 0 has no prev.
            (None, ChainStart::Anywhere) => entry.prev.is_none() == (entry.seq == 0),
        };
        if !prev_matches {
            return Err(ChainError::Prev { seq: entry.seq });
        }
        entry.verify()?;
        last = Some(entry.link());
    }
    Ok(last)
}

/// The hash of an entry: the SHA-256 of the canonical JSON of its field digests, its
/// `prev`, and its `seq`.
fn entry_hash(
    seq: u64,
    prev: Option<&Sha256Digest>,
    fields: &BTreeMap<String, Field>,
) -> Result<Sha256Digest, EncodingError> {
    if seq > MAX_SAFE_INTEGER {
        return Err(EncodingError::Seq { seq });
    }
    let mut digests = BTreeMap::new();
    for (name, field) in fields {
        let digest = match field {
            Field::Disclosed { value, salt } => field_digest(*salt, name, value)?,
            Field::Hidden { digest } => {
                check_name(name)?;
                digest.clone()
            }
        };
        digests.insert(name.as_str(), digest.0);
    }
    let preimage = HashInput {
        digests,
        prev: prev.map(Sha256Digest::as_str),
        seq,
    };
    Ok(Sha256Digest::of(canonical(&preimage)?.as_bytes()))
}

/// What an entry's hash covers, in the field names the format document gives.
#[derive(Serialize)]
struct HashInput<'a> {
    digests: BTreeMap<&'a str, String>,
    prev: Option<&'a str>,
    seq: u64,
}

/// Checks a field name: `[a-z][a-z0-9_]*`, optionally followed by `.` and a list
/// position without leading zeros.
fn check_name(name: &str) -> Result<(), EncodingError> {
    let (base, position) = match name.split_once('.') {
        Some((base, position)) => (base, Some(position)),
        None => (name, None),
    };
    let base_ok = base.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && base
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    let position_ok = position.is_none_or(|position| {
        !position.is_empty()
            && position.bytes().all(|byte| byte.is_ascii_digit())
            && (position == "0" || !position.starts_with('0'))
    });
    if base_ok && position_ok {
        Ok(())
    } else {
        Err(EncodingError::FieldName {
            name: name.to_string(),
        })
    }
}

/// Checks that every number in `value` is an integer in the safe range.
fn check_value(name: &str, value: &Value) -> Result<(), EncodingError> {
    match value {
        Value::Null | Value::Bool(_) | Value::String(_) => Ok(()),
        Value::Number(number) => {
            let safe = number
                .as_u64()
                .map(|unsigned| unsigned <= MAX_SAFE_INTEGER)
                .or_else(|| {
                    number
                        .as_i64()
                        .map(|signed| signed.unsigned_abs() <= MAX_SAFE_INTEGER)
                })
                .unwrap_or(false);
            if safe {
                Ok(())
            } else {
                Err(EncodingError::Number {
                    name: name.to_string(),
                    number: number.to_string(),
                })
            }
        }
        Value::Array(items) => items.iter().try_for_each(|item| check_value(name, item)),
        Value::Object(members) => members
            .values()
            .try_for_each(|member| check_value(name, member)),
    }
}

fn canonical(value: &impl Serialize) -> Result<String, EncodingError> {
    serde_json_canonicalizer::to_string(value).map_err(|error| EncodingError::Canonical {
        detail: error.to_string(),
    })
}

/// The value of one lowercase hexadecimal digit.
fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// An entry as a record line spells it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LineEntry {
    fields: BTreeMap<String, LineField>,
    hash: String,
    prev: Option<String>,
    seq: u64,
}

/// A field as a record line spells it: `{"salt", "value"}` or `{"digest"}`.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum LineField {
    Disclosed(LineDisclosed),
    Hidden(LineHidden),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LineDisclosed {
    salt: String,
    value: Value,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LineHidden {
    digest: String,
}

impl From<&Entry> for LineEntry {
    fn from(entry: &Entry) -> Self {
        Self {
            fields: entry
                .fields
                .iter()
                .map(|(name, field)| {
                    let field = match field {
                        Field::Disclosed { value, salt } => LineField::Disclosed(LineDisclosed {
                            salt: salt.to_hex(),
                            value: value.clone(),
                        }),
                        Field::Hidden { digest } => LineField::Hidden(LineHidden {
                            digest: digest.0.clone(),
                        }),
                    };
                    (name.clone(), field)
                })
                .collect(),
            hash: entry.hash.0.clone(),
            prev: entry.prev.as_ref().map(|prev| prev.0.clone()),
            seq: entry.seq,
        }
    }
}

impl TryFrom<LineEntry> for Entry {
    type Error = EncodingError;

    fn try_from(line: LineEntry) -> Result<Self, Self::Error> {
        if line.seq > MAX_SAFE_INTEGER {
            return Err(EncodingError::Seq { seq: line.seq });
        }
        let mut fields = BTreeMap::new();
        for (name, field) in line.fields {
            check_name(&name)?;
            let field = match field {
                LineField::Disclosed(disclosed) => {
                    check_value(&name, &disclosed.value)?;
                    Field::Disclosed {
                        salt: Salt::from_hex(&name, &disclosed.salt)?,
                        value: disclosed.value,
                    }
                }
                LineField::Hidden(hidden) => Field::Hidden {
                    digest: Sha256Digest::parse(&hidden.digest)?,
                },
            };
            fields.insert(name, field);
        }
        Ok(Self {
            seq: line.seq,
            prev: line.prev.as_deref().map(Sha256Digest::parse).transpose()?,
            hash: Sha256Digest::parse(&line.hash)?,
            fields,
        })
    }
}

#[cfg(test)]
#[path = "record_hash_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "record_hash_prop_tests.rs"]
mod prop_tests;
