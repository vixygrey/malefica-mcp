//! Replays every fuzz seed and regression input with the stable compiler, checking
//! the same properties as the fuzz targets in `fuzz/fuzz_targets/`, so a failure the
//! fuzzer once found stays fixed without nightly (decided on #106). Change these
//! checks and the targets together.
// Test code, where AGENTS.md allows `unwrap()`. Clippy reads `allow-unwrap-in-tests`
// only inside `cfg(test)`, and an integration test's helpers are outside `#[test]`.
#![cfg(test)]

use std::fs;
use std::path::{Path, PathBuf};

use malefica::slice::{merge, parse};

#[path = "../../../fuzz/fuzz_targets/name.rs"]
mod name;
use name::name_of;

/// Every input file for `target`: its seeds, then its regressions.
fn inputs(target: &str) -> Vec<PathBuf> {
    let fuzz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fuzz");
    let mut files = Vec::new();
    for dir in ["seeds", "regressions"] {
        let mut found: Vec<PathBuf> = fs::read_dir(fuzz.join(dir).join(target))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.file_name().is_some_and(|name| name != ".gitkeep"))
            .collect();
        found.sort();
        files.extend(found);
    }
    files
}

/// `slice_parse`: reading never panics, and a slice that reads writes back to the
/// same bytes and merges on its own.
fn check_parse(data: &[u8]) -> bool {
    let name = name_of(data);
    let Ok(slice) = parse(&name, data) else {
        return false;
    };
    assert_eq!(slice.to_bytes().unwrap(), data);
    assert_eq!(slice.file_name(), name);
    merge([&slice]).unwrap();
    true
}

/// `slice_merge`: merging two slices never panics, and does not depend on order.
fn check_merge(data: &[u8]) -> bool {
    let Some(split) = data.windows(2).position(|pair| pair == b"\n\n") else {
        return false;
    };
    let (first, second) = (&data[..=split], &data[split + 2..]);
    let (Ok(a), Ok(b)) = (
        parse(&name_of(first), first),
        parse(&name_of(second), second),
    ) else {
        return false;
    };
    let forward = merge([&a, &b]);
    let backward = merge([&b, &a]);
    assert_eq!(forward.is_ok(), backward.is_ok());
    if let (Ok(forward), Ok(backward)) = (forward, backward) {
        assert_eq!(forward, backward);
    }
    true
}

#[test]
fn every_slice_parse_input_keeps_its_properties() {
    let files = inputs("slice_parse");
    assert!(!files.is_empty());
    for file in files {
        let read = check_parse(&fs::read(&file).unwrap());
        // A seed is a valid slice, so the fuzzer starts from inputs that reach the
        // entry lines; a regression may be any bytes.
        if file.components().any(|part| part.as_os_str() == "seeds") {
            assert!(read, "{} is a seed but does not read", file.display());
        }
    }
}

#[test]
fn every_slice_merge_input_keeps_its_properties() {
    let files = inputs("slice_merge");
    assert!(!files.is_empty());
    for file in files {
        let merged = check_merge(&fs::read(&file).unwrap());
        if file.components().any(|part| part.as_os_str() == "seeds") {
            assert!(
                merged,
                "{} is a seed but does not hold two slices",
                file.display()
            );
        }
    }
}
