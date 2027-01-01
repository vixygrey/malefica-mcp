use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde_json::Value;

use super::RefusalCode;
use crate::record_entry::{Body, ChainId, Context, EntryError, Stamp, to_fields};
use crate::record_hash::{ChainError, EncodingError, Entry, LineError, Salt};
use crate::record_store::{RecordError, parse_record};
use crate::slice::{MAX_FILE_BYTES, MAX_LINE_BYTES, SliceError, parse};

const RECORD_PAGE: &str = include_str!("../../../docs/formats/record-v1.md");
const SLICE_PAGE: &str = include_str!("../../../docs/formats/slice-v1.md");

/// The codes in the first column of a page's "Refusal codes" table, in order.
pub(crate) fn listed_codes(page: &str) -> Vec<String> {
    let section = page
        .split("\n## Refusal codes\n")
        .nth(1)
        .and_then(|rest| rest.split("\n## ").next())
        .expect("the page has a Refusal codes section");
    section
        .lines()
        .filter_map(|line| line.strip_prefix("| `"))
        .filter_map(|line| line.split_once('`'))
        .map(|(code, _)| code.to_string())
        .collect()
}

#[test]
fn every_code_is_spelled_once() {
    let spelled: BTreeSet<&str> = RefusalCode::ALL.iter().map(|code| code.as_str()).collect();
    assert_eq!(spelled.len(), RefusalCode::ALL.len());
    for code in RefusalCode::ALL {
        assert_eq!(code.to_string(), code.as_str());
        assert!(
            code.as_str()
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte == b'_'),
            "{code}"
        );
    }
}

#[test]
fn the_format_pages_list_each_code_once_and_only_known_codes() {
    let known: BTreeSet<&str> = RefusalCode::ALL.iter().map(|code| code.as_str()).collect();
    let mut listed_anywhere: BTreeSet<String> = BTreeSet::new();
    for (page, text) in [("record-v1", RECORD_PAGE), ("slice-v1", SLICE_PAGE)] {
        let codes = listed_codes(text);
        assert!(!codes.is_empty(), "{page} lists no codes");
        let unique: BTreeSet<&str> = codes.iter().map(String::as_str).collect();
        assert_eq!(unique.len(), codes.len(), "{page} lists a code twice");
        for code in &unique {
            assert!(
                known.contains(code),
                "{page} lists `{code}`, which Malefica does not give"
            );
        }
        listed_anywhere.extend(unique.into_iter().map(str::to_string));
    }
    let unlisted: Vec<_> = known
        .iter()
        .filter(|code| !listed_anywhere.contains(**code))
        .collect();
    assert!(unlisted.is_empty(), "no page lists {unlisted:?}");
}

/// Fixed salts, so each test's lines are the same every run.
fn salts() -> impl FnMut() -> Result<Salt, std::convert::Infallible> {
    let mut next = 0u8;
    move || {
        next = next.wrapping_add(1);
        Ok(Salt::from_bytes([next; 16]))
    }
}

fn opened_fields() -> BTreeMap<String, Value> {
    let body = Body::Opened {
        chain: ChainId::parse(CHAIN).unwrap(),
        runtime: "0.1.0".to_string(),
        root: None,
    };
    let stamp = Stamp {
        date: "2027-01-15".to_string(),
        time: "12:00:00Z".to_string(),
    };
    let context = Context {
        config: None,
        commands: None,
        base: None,
        session: None,
        client: Some("example-client".to_string()),
    };
    to_fields(&stamp, &context, &body).unwrap()
}

const CHAIN: &str = "11111111111111111111111111111111";

fn opened() -> Entry {
    Entry::seal(0, None, opened_fields(), salts()).unwrap()
}

fn record(entries: &[Entry]) -> Vec<u8> {
    entries
        .iter()
        .map(|entry| entry.to_line().unwrap() + "\n")
        .collect::<String>()
        .into_bytes()
}

fn record_code(bytes: &[u8]) -> Option<RefusalCode> {
    parse_record(bytes).unwrap_err().refusal_code()
}

/// The first line of `bytes` with `from` replaced by `to`, once.
fn edited(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1).into_bytes()
}

#[test]
fn each_record_refusal_without_a_vector_gives_its_code() {
    let first = opened();
    let bytes = record(std::slice::from_ref(&first));
    parse_record(&bytes).unwrap();
    let cases = [
        (b"\xff\n".to_vec(), RefusalCode::LineMalformed),
        (b"[]\n".to_vec(), RefusalCode::LineMalformed),
        (
            edited(&bytes, "\"client\":", "\"Client\":"),
            RefusalCode::FieldName,
        ),
        (
            edited(&bytes, "\"salt\":\"0101", "\"salt\":\"zz01"),
            RefusalCode::Salt,
        ),
        (
            edited(&bytes, "\"hash\":\"", "\"hash\":\"X"),
            RefusalCode::Digest,
        ),
        (
            edited(&bytes, "example-client", "another-client"),
            RefusalCode::ChainHash,
        ),
    ];
    for (bytes, code) in cases {
        assert_eq!(
            record_code(&bytes),
            Some(code),
            "{}",
            String::from_utf8_lossy(&bytes)
        );
    }
    let skipped = Entry::seal(2, Some(first.hash().clone()), opened_fields(), salts()).unwrap();
    assert_eq!(
        record_code(&record(&[first.clone(), skipped])),
        Some(RefusalCode::ChainSeq)
    );
    let linked = Entry::seal(0, Some(first.hash().clone()), opened_fields(), salts()).unwrap();
    assert_eq!(
        record_code(&record(&[linked])),
        Some(RefusalCode::ChainPrev)
    );
    let mut trusted = opened_fields();
    trusted.retain(|name, _| !["chain", "runtime", "root"].contains(&name.as_str()));
    trusted.insert("kind".to_string(), Value::from("trusted"));
    trusted.insert("granted".to_string(), Value::from("d".repeat(64)));
    trusted.insert("source".to_string(), Value::from("trust"));
    let trusted = Entry::seal(0, None, trusted, salts()).unwrap();
    assert_eq!(
        record_code(&record(&[trusted])),
        Some(RefusalCode::NotOpened)
    );
}

#[test]
fn each_slice_refusal_without_a_vector_gives_its_code() {
    let name = format!("{CHAIN}-0-0.jsonl");
    let header = format!(
        "{{\"chain\":\"{CHAIN}\",\"config\":null,\"from\":0,\"root\":null,\"to\":0,\"v\":1}}\n"
    );
    let line = opened().to_line().unwrap() + "\n";
    let slice = format!("{header}{line}").into_bytes();
    parse(&name, &slice).unwrap();
    let long = format!("{header}{}\n", "x".repeat(MAX_LINE_BYTES)).into_bytes();
    let cases = [
        (vec![b'\n'; MAX_FILE_BYTES + 1], RefusalCode::FileTooLarge),
        (long, RefusalCode::LineTooLong),
        (b"\xff\n".to_vec(), RefusalCode::HeaderMalformed),
        (
            [header.as_bytes(), b"\xff\n"].concat(),
            RefusalCode::LineMalformed,
        ),
        (
            edited(&slice, "\"client\":", "\"Client\":"),
            RefusalCode::FieldName,
        ),
        (
            edited(&slice, "\"salt\":\"0101", "\"salt\":\"zz01"),
            RefusalCode::Salt,
        ),
        (
            edited(&slice, "\"hash\":\"", "\"hash\":\"X"),
            RefusalCode::Digest,
        ),
        (
            edited(&slice, "\"value\":1}", "\"value\":1.5}"),
            RefusalCode::NumberUnsafe,
        ),
    ];
    for (bytes, code) in cases {
        let refused = parse(&name, &bytes).unwrap_err();
        assert_eq!(refused.refusal_code(), Some(code), "{refused}");
    }
}

#[test]
fn errors_that_refuse_no_one_file_give_no_code() {
    let canonical = || EncodingError::Canonical {
        detail: "the encoder failed".to_string(),
    };
    assert_eq!(canonical().refusal_code(), None);
    assert_eq!(LineError::Encoding(canonical()).refusal_code(), None);
    assert_eq!(ChainError::Conflict { seq: 1 }.refusal_code(), None);
    assert_eq!(
        ChainError::Encoding {
            seq: 1,
            source: canonical()
        }
        .refusal_code(),
        None
    );
    let encode = EntryError::Encode {
        detail: "an entry part is not an object".to_string(),
    };
    assert_eq!(encode.refusal_code(), None);
    for error in [
        RecordError::Entry(EntryError::Encode {
            detail: String::new(),
        }),
        RecordError::Encoding(canonical()),
        RecordError::OpenedByCaller,
        RecordError::Io {
            operation: "read",
            source: std::io::Error::other("the disk is gone"),
        },
        RecordError::HeadFile {
            path: PathBuf::from("heads/x.json"),
            detail: "it is not in canonical form".to_string(),
        },
    ] {
        assert_eq!(error.refusal_code(), None, "{error}");
    }
    let chain = ChainId::parse(CHAIN).unwrap();
    for error in [
        SliceError::Root {
            chain: chain.clone(),
            first: "a".to_string(),
            second: "b".to_string(),
        },
        SliceError::EntryTooLarge { seq: 1, bytes: 1 },
        SliceError::RecordBehind {
            chain,
            to: 2,
            last: 1,
        },
        SliceError::NotOpened,
        SliceError::Git {
            args: "ls-tree".to_string(),
            detail: "it failed".to_string(),
        },
        SliceError::Encoding(canonical()),
    ] {
        assert_eq!(error.refusal_code(), None, "{error}");
    }
}
