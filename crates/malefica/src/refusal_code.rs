//! The stable code for each way a reader refuses a record or a slice.
//!
//! Muniment's formats-and-vectors gives every refused test vector a reason code its
//! format page lists, and a listed code never changes. The "Refusal codes" tables in
//! `docs/formats/record-v1.md` and `docs/formats/slice-v1.md` list these codes, and
//! the vectors in `docs/formats/vectors/` use them, so another implementation can
//! check that it refuses the same files for the same reasons.

use std::fmt;

/// Why a reader refused a record or a slice, as the format pages name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RefusalCode {
    /// A line is not JSON in an entry's shape.
    LineMalformed,
    /// A line is an entry, but not in its one canonical form.
    LineNotCanonical,
    /// A number is not an integer canonical JSON keeps exact.
    NumberUnsafe,
    /// A field name breaks the naming rule.
    FieldName,
    /// A salt is not 32 lowercase hexadecimal characters.
    Salt,
    /// A digest or hash is not 64 lowercase hexadecimal characters.
    Digest,
    /// An entry's `seq` is not the one after the entry before it.
    ChainSeq,
    /// An entry's `prev` is not the hash of the entry before it.
    ChainPrev,
    /// An entry's `hash` does not match its fields, `prev`, and `seq`.
    ChainHash,
    /// The local record holds a hidden field.
    FieldHidden,
    /// An entry's schema version is missing or is not 1.
    EntryVersion,
    /// A list's positions do not run from 0 without gaps, or a list is written as one
    /// field.
    ListBroken,
    /// An entry's fields do not form its kind.
    EntryShape,
    /// The record's first entry is not `opened`.
    NotOpened,
    /// The file name is not a slice's name.
    Name,
    /// The file is over the size limit.
    FileTooLarge,
    /// The file does not end with a newline.
    NoNewline,
    /// The slice names more entries than a slice may hold.
    TooManyEntries,
    /// A line is over the line limit.
    LineTooLong,
    /// The header is not a slice header.
    HeaderMalformed,
    /// The header names a slice format version other than 1.
    HeaderVersion,
    /// The header is not in canonical form.
    HeaderNotCanonical,
    /// The header names another chain or range than the file name.
    HeaderMismatch,
    /// The slice holds more or fewer entries than its range.
    EntryCount,
    /// An entry line holds another `seq` than the one that comes next.
    EntrySeq,
    /// A disclosed entry hides its `kind` or `v`, or its kind is not a known kind.
    EntryKind,
    /// A disclosed entry lacks a field its kind has, or has one its kind lacks.
    EntryFields,
    /// A disclosed value is not in its field's shape.
    ValueShape,
    /// A disclosed path is not repository-relative and normalized, or is under `.git`
    /// or `.jj`.
    Path,
}

impl RefusalCode {
    /// Every code, in the order the enum lists them.
    pub const ALL: [Self; 29] = [
        Self::LineMalformed,
        Self::LineNotCanonical,
        Self::NumberUnsafe,
        Self::FieldName,
        Self::Salt,
        Self::Digest,
        Self::ChainSeq,
        Self::ChainPrev,
        Self::ChainHash,
        Self::FieldHidden,
        Self::EntryVersion,
        Self::ListBroken,
        Self::EntryShape,
        Self::NotOpened,
        Self::Name,
        Self::FileTooLarge,
        Self::NoNewline,
        Self::TooManyEntries,
        Self::LineTooLong,
        Self::HeaderMalformed,
        Self::HeaderVersion,
        Self::HeaderNotCanonical,
        Self::HeaderMismatch,
        Self::EntryCount,
        Self::EntrySeq,
        Self::EntryKind,
        Self::EntryFields,
        Self::ValueShape,
        Self::Path,
    ];

    /// The code as the format pages and the vector manifests write it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LineMalformed => "LINE_MALFORMED",
            Self::LineNotCanonical => "LINE_NOT_CANONICAL",
            Self::NumberUnsafe => "NUMBER_UNSAFE",
            Self::FieldName => "FIELD_NAME",
            Self::Salt => "SALT",
            Self::Digest => "DIGEST",
            Self::ChainSeq => "CHAIN_SEQ",
            Self::ChainPrev => "CHAIN_PREV",
            Self::ChainHash => "CHAIN_HASH",
            Self::FieldHidden => "FIELD_HIDDEN",
            Self::EntryVersion => "ENTRY_VERSION",
            Self::ListBroken => "LIST_BROKEN",
            Self::EntryShape => "ENTRY_SHAPE",
            Self::NotOpened => "NOT_OPENED",
            Self::Name => "NAME",
            Self::FileTooLarge => "FILE_TOO_LARGE",
            Self::NoNewline => "NO_NEWLINE",
            Self::TooManyEntries => "TOO_MANY_ENTRIES",
            Self::LineTooLong => "LINE_TOO_LONG",
            Self::HeaderMalformed => "HEADER_MALFORMED",
            Self::HeaderVersion => "HEADER_VERSION",
            Self::HeaderNotCanonical => "HEADER_NOT_CANONICAL",
            Self::HeaderMismatch => "HEADER_MISMATCH",
            Self::EntryCount => "ENTRY_COUNT",
            Self::EntrySeq => "ENTRY_SEQ",
            Self::EntryKind => "ENTRY_KIND",
            Self::EntryFields => "ENTRY_FIELDS",
            Self::ValueShape => "VALUE_SHAPE",
            Self::Path => "PATH",
        }
    }
}

impl fmt::Display for RefusalCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

#[cfg(test)]
#[path = "refusal_code_tests.rs"]
pub(crate) mod tests;
