//! Reads every test vector manifest in `docs/formats/vectors/` and checks that
//! Malefica's readers give each vector its expected result (Muniment's
//! formats-and-vectors): a valid vector reads back to its own bytes with the entry
//! hashes its manifest gives, and a refused vector is refused with its reason code,
//! which its format page lists.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::record_hash::Entry;
use crate::record_store::parse_record;
use crate::refusal_code::RefusalCode;
use crate::refusal_code::tests::listed_codes;
use crate::slice::parse;

/// The formats whose vectors these tests read, with each format's page.
const FORMATS: [(&str, &str); 2] = [
    (
        "record-v1",
        include_str!("../../../docs/formats/record-v1.md"),
    ),
    (
        "slice-v1",
        include_str!("../../../docs/formats/slice-v1.md"),
    ),
];

#[derive(Debug, Deserialize)]
struct Manifest {
    format: String,
    vectors: Vec<Vector>,
}

#[derive(Debug, Deserialize)]
struct Vector {
    name: String,
    file: String,
    #[serde(flatten)]
    expected: Expected,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "expected", rename_all = "lowercase")]
enum Expected {
    Valid { hashes: BTreeMap<String, String> },
    Refused { reason: String },
}

fn vectors_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/formats/vectors")
}

fn manifest(format: &str) -> Manifest {
    let path = vectors_dir().join(format).join("manifest.json");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    let manifest: Manifest =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    assert_eq!(manifest.format, format, "{path:?} names another format");
    assert!(!manifest.vectors.is_empty(), "{path:?} lists no vectors");
    manifest
}

fn bytes_of(format: &str, vector: &Vector) -> Vec<u8> {
    let path = vectors_dir().join(format).join(&vector.file);
    fs::read(&path).unwrap_or_else(|error| panic!("{}: {path:?}: {error}", vector.name))
}

/// Each entry's `seq`, as the manifests write it, and its hash.
fn hashes<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> BTreeMap<String, String> {
    entries
        .into_iter()
        .map(|entry| (entry.seq().to_string(), entry.hash().as_str().to_string()))
        .collect()
}

/// The record lines of `entries`, each with its newline.
fn lines<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> Vec<u8> {
    entries
        .into_iter()
        .map(|entry| entry.to_line().expect("a read entry encodes") + "\n")
        .collect::<String>()
        .into_bytes()
}

/// Checks a refused vector's code against the reason its manifest gives.
fn assert_refused(name: &str, reason: &str, code: Option<RefusalCode>, error: &str) {
    assert_eq!(
        code.map(RefusalCode::as_str),
        Some(reason),
        "{name}: refused as {error}"
    );
}

#[test]
fn the_record_v1_vectors_give_their_expected_results() {
    for vector in &manifest("record-v1").vectors {
        let bytes = bytes_of("record-v1", vector);
        match (&vector.expected, parse_record(&bytes)) {
            (Expected::Valid { hashes: expected }, Ok(read)) => {
                let entries = || read.iter().map(|(entry, _)| entry);
                assert_eq!(&hashes(entries()), expected, "{}", vector.name);
                assert_eq!(
                    lines(entries()),
                    bytes,
                    "{} reads back to other bytes",
                    vector.name
                );
            }
            (Expected::Valid { .. }, Err(error)) => panic!("{}: refused as {error}", vector.name),
            (Expected::Refused { reason }, Err(error)) => {
                assert_refused(
                    &vector.name,
                    reason,
                    error.refusal_code(),
                    &error.to_string(),
                );
            }
            (Expected::Refused { .. }, Ok(_)) => panic!("{}: read, not refused", vector.name),
        }
    }
}

#[test]
fn the_slice_v1_vectors_give_their_expected_results() {
    for vector in &manifest("slice-v1").vectors {
        let bytes = bytes_of("slice-v1", vector);
        // A slice is read under its file's name, which says its chain and range.
        let name = Path::new(&vector.file)
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a vector file has a UTF-8 name");
        match (&vector.expected, parse(name, &bytes)) {
            (Expected::Valid { hashes: expected }, Ok(slice)) => {
                assert_eq!(&hashes(slice.entries()), expected, "{}", vector.name);
                assert_eq!(slice.file_name(), name, "{}", vector.name);
                assert_eq!(
                    slice.to_bytes().expect("a read slice encodes"),
                    bytes,
                    "{} reads back to other bytes",
                    vector.name
                );
            }
            (Expected::Valid { .. }, Err(error)) => panic!("{}: refused as {error}", vector.name),
            (Expected::Refused { reason }, Err(error)) => {
                assert_refused(
                    &vector.name,
                    reason,
                    error.refusal_code(),
                    &error.to_string(),
                );
            }
            (Expected::Refused { .. }, Ok(_)) => panic!("{}: read, not refused", vector.name),
        }
    }
}

/// Every file below `root`, other than its manifest, relative to it with `/`.
fn vector_files(root: &Path) -> BTreeSet<String> {
    let mut files = BTreeSet::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).expect("the directory reads") {
            let path = entry.expect("the directory reads").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            let relative = path.strip_prefix(root).expect("below the root");
            let relative = relative.to_str().expect("a UTF-8 path").replace('\\', "/");
            if relative != "manifest.json" {
                files.insert(relative);
            }
        }
    }
    files
}

#[test]
fn each_manifest_names_every_vector_once_and_only_codes_its_page_lists() {
    let directories: BTreeSet<String> = fs::read_dir(vectors_dir())
        .expect("docs/formats/vectors reads")
        .map(|entry| {
            let entry = entry.expect("the directory reads");
            entry.file_name().into_string().expect("a UTF-8 name")
        })
        .filter(|name| !name.starts_with('.'))
        .collect();
    let tested: BTreeSet<String> = FORMATS
        .iter()
        .map(|(format, _)| (*format).to_string())
        .collect();
    assert_eq!(
        directories, tested,
        "each vector directory needs a test here"
    );
    for (format, page) in FORMATS {
        let listed: BTreeSet<String> = listed_codes(page).into_iter().collect();
        let mut names = BTreeSet::new();
        let mut files = BTreeSet::new();
        for vector in manifest(format).vectors {
            assert!(
                names.insert(vector.name.clone()),
                "{format}: {} twice",
                vector.name
            );
            assert!(
                files.insert(vector.file.clone()),
                "{format}: {} twice",
                vector.file
            );
            if let Expected::Refused { reason } = &vector.expected {
                assert!(
                    listed.contains(reason),
                    "{format}: {} gives {reason}, which {format}.md does not list",
                    vector.name
                );
            }
        }
        assert_eq!(
            vector_files(&vectors_dir().join(format)),
            files,
            "{format}: each file is one vector"
        );
    }
}
