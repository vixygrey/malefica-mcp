//! Tests for the tested content, with real git: every kind of change, git's filters,
//! links, nested repositories, and the paths git and the record find hard.
use std::os::unix::fs::symlink;

use tempfile::TempDir;

use super::*;
use crate::test_git::{committed_repo, git, git_output, hermetic_git, script_git, write};

fn content(root: &Path) -> Vec<TestedFile> {
    tested_content(root, hermetic_git).unwrap()
}

fn paths(files: &[TestedFile]) -> Vec<&str> {
    files.iter().map(|file| file.path.as_str()).collect()
}

/// The blob ID `git add` stores for `path`, read back from the index.
fn added_blob(root: &Path, path: &str) -> ObjectId {
    git(root, &["add", "--", path]);
    ObjectId::parse(&git_output(root, &["rev-parse", &format!(":{path}")])).unwrap()
}

fn blob_of<'a>(files: &'a [TestedFile], path: &str) -> Option<&'a ObjectId> {
    files
        .iter()
        .find(|file| file.path == path)
        .and_then(|file| file.blob.as_ref())
}

#[test]
fn a_clean_worktree_has_no_tested_content() {
    let repo = committed_repo(&[("src/lib.rs", "fn a() {}\n")]);
    assert_eq!(content(repo.path()), Vec::new());
}

#[test]
fn every_kind_of_change_is_listed_with_the_id_git_would_commit() {
    let repo = committed_repo(&[
        ("src/lib.rs", "fn a() {}\n"),
        ("src/gone.rs", "fn gone() {}\n"),
        ("src/staged.rs", "fn s() {}\n"),
        (".gitignore", "target/\n"),
    ]);
    let root = repo.path();
    write(root, "src/lib.rs", "fn a() { changed() }\n");
    std::fs::remove_file(root.join("src/gone.rs")).unwrap();
    write(root, "src/staged.rs", "fn s() { staged() }\n");
    git(root, &["add", "src/staged.rs"]);
    write(root, "src/new.rs", "fn new() {}\n");
    write(root, "target/debug/out", "ignored\n");
    write(root, ".malefica/runtime/evidence.jsonl", "{}\n");
    let files = content(root);
    assert_eq!(
        paths(&files),
        ["src/gone.rs", "src/lib.rs", "src/new.rs", "src/staged.rs"]
    );
    assert_eq!(blob_of(&files, "src/gone.rs"), None);
    for path in ["src/lib.rs", "src/new.rs", "src/staged.rs"] {
        let expected = added_blob(root, path);
        assert_eq!(blob_of(&files, path), Some(&expected), "{path}");
    }
}

#[test]
fn a_rename_is_a_deletion_and_an_addition() {
    let repo = committed_repo(&[("old.rs", "fn a() {}\n")]);
    git(repo.path(), &["mv", "old.rs", "new.rs"]);
    let files = content(repo.path());
    assert_eq!(paths(&files), ["new.rs", "old.rs"]);
    assert_eq!(blob_of(&files, "old.rs"), None);
    assert!(blob_of(&files, "new.rs").is_some());
}

#[test]
fn line_ending_normalization_gives_the_committed_id() {
    let repo = committed_repo(&[
        (".gitattributes", "* text=auto eol=lf\n"),
        ("a.txt", "one\n"),
    ]);
    let root = repo.path();
    write(root, "a.txt", "one\r\ntwo\r\n");
    let files = content(root);
    let raw = git_output(root, &["hash-object", "--no-filters", "a.txt"]);
    let expected = added_blob(root, "a.txt");
    assert_eq!(blob_of(&files, "a.txt"), Some(&expected));
    assert_ne!(expected.as_str(), raw);
}

#[test]
fn a_clean_filter_gives_the_committed_id() {
    let repo = committed_repo(&[
        (".gitattributes", "*.big filter=shout\n"),
        ("data.big", "BEFORE\n"),
    ]);
    let root = repo.path();
    git(root, &["config", "filter.shout.clean", "tr a-z A-Z"]);
    git(root, &["config", "filter.shout.smudge", "cat"]);
    write(root, "data.big", "pretend lfs payload\n");
    let files = content(root);
    let expected = added_blob(root, "data.big");
    assert_eq!(blob_of(&files, "data.big"), Some(&expected));
}

#[test]
fn a_symbolic_link_gives_the_id_of_its_target_text() {
    let repo = committed_repo(&[("target.txt", "the target's content\n")]);
    let root = repo.path();
    symlink("target.txt", root.join("link")).unwrap();
    symlink("missing.txt", root.join("dangling")).unwrap();
    let files = content(root);
    assert_eq!(paths(&files), ["dangling", "link"]);
    for path in ["dangling", "link"] {
        let expected = added_blob(root, path);
        assert_eq!(blob_of(&files, path), Some(&expected), "{path}");
    }
}

#[test]
fn unusual_paths_are_hashed_exactly() {
    let repo = committed_repo(&[("a.rs", "fn a() {}\n")]);
    let root = repo.path();
    for path in [
        "with space.rs",
        "line\nbreak.rs",
        "caf\u{e9}.rs",
        "-leading-dash.rs",
        "*.rs",
    ] {
        write(root, path, &format!("// {path}\n"));
    }
    let files = content(root);
    assert_eq!(files.len(), 5);
    for file in &files {
        let expected = added_blob(root, &file.path);
        assert_eq!(file.blob.as_ref(), Some(&expected), "{:?}", file.path);
    }
}

#[test]
fn a_repository_without_commits_compares_against_the_empty_tree() {
    let repo = TempDir::new().unwrap();
    let root = repo.path();
    git(root, &["init", "-q", "-b", "main"]);
    write(root, "staged.rs", "fn s() {}\n");
    git(root, &["add", "staged.rs"]);
    write(root, "untracked.rs", "fn u() {}\n");
    let files = content(root);
    assert_eq!(paths(&files), ["staged.rs", "untracked.rs"]);
    for path in ["staged.rs", "untracked.rs"] {
        let expected = added_blob(root, path);
        assert_eq!(blob_of(&files, path), Some(&expected));
    }
}

#[test]
fn a_nested_repository_gives_its_checked_out_commit() {
    let repo = committed_repo(&[("a.rs", "fn a() {}\n")]);
    let root = repo.path();
    let inner = root.join("inner");
    std::fs::create_dir(&inner).unwrap();
    git(&inner, &["init", "-q", "-b", "main"]);
    write(&inner, "x.rs", "fn x() {}\n");
    git(&inner, &["add", "x.rs"]);
    git(&inner, &["commit", "-q", "-m", "inner"]);
    let empty = root.join("empty");
    std::fs::create_dir(&empty).unwrap();
    git(&empty, &["init", "-q", "-b", "main"]);
    write(&empty, "y.rs", "fn y() {}\n");
    let files = content(root);
    // A nested repository with no commit cannot be committed, so it is left out.
    assert_eq!(paths(&files), ["inner"]);
    let commit = git_output(&inner, &["rev-parse", "HEAD"]);
    assert_eq!(
        blob_of(&files, "inner").map(ObjectId::as_str),
        Some(commit.as_str())
    );
}

#[test]
fn a_file_replaced_by_a_directory_is_deleted_and_its_contents_added() {
    let repo = committed_repo(&[("thing", "a file\n")]);
    let root = repo.path();
    std::fs::remove_file(root.join("thing")).unwrap();
    write(root, "thing/inside.rs", "fn i() {}\n");
    let files = content(root);
    assert_eq!(paths(&files), ["thing", "thing/inside.rs"]);
    assert_eq!(blob_of(&files, "thing"), None);
    assert!(blob_of(&files, "thing/inside.rs").is_some());
}

#[test]
fn changed_paths_are_the_paths_whose_ids_differ() {
    let id = |byte: char| ObjectId::parse(&byte.to_string().repeat(40));
    let file = |path: &str, blob: Option<ObjectId>| TestedFile {
        path: path.to_string(),
        blob,
    };
    let start = vec![
        file("same.rs", id('a')),
        file("edited.rs", id('b')),
        file("deleted_during.rs", id('c')),
        file("gone.rs", None),
    ];
    let end = vec![
        file("same.rs", id('a')),
        file("edited.rs", id('d')),
        file("gone.rs", None),
        file("added_during.rs", id('e')),
    ];
    assert_eq!(
        changed_paths(&start, &end),
        ["added_during.rs", "deleted_during.rs", "edited.rs"]
    );
    assert_eq!(changed_paths(&start, &start), Vec::<String>::new());
}

#[test]
fn git_failures_are_errors() {
    let outside = TempDir::new().unwrap();
    let ceiling = outside.path().to_path_buf();
    assert!(matches!(
        tested_content(outside.path(), move || {
            let mut command = hermetic_git();
            command.env("GIT_CEILING_DIRECTORIES", &ceiling);
            command
        }),
        Err(ContentError::Git { .. })
    ));
    assert!(matches!(
        tested_content(outside.path(), || Command::new("malefica-no-such-git")),
        Err(ContentError::Spawn { .. })
    ));
}

#[test]
fn a_git_that_prints_garbage_is_an_error() {
    let repo = committed_repo(&[("a.rs", "fn a() {}\n")]);
    let script = repo.path().join("fake-git");
    std::fs::write(&script, "#!/bin/sh\necho not-an-id\n").unwrap();
    assert!(matches!(
        tested_content(repo.path(), script_git(&script)),
        Err(ContentError::Git { .. })
    ));
}

#[cfg(target_os = "linux")]
#[test]
fn a_path_that_is_not_utf8_is_refused() {
    // macOS file systems refuse names that are not UTF-8, so this runs on Linux only.
    use std::ffi::OsStr;
    let repo = committed_repo(&[("a.rs", "fn a() {}\n")]);
    std::fs::write(repo.path().join(OsStr::from_bytes(b"bad\xff.rs")), "x").unwrap();
    assert!(matches!(
        tested_content(repo.path(), hermetic_git),
        Err(ContentError::NonUtf8Path { .. })
    ));
}

#[test]
fn every_error_says_what_to_do() {
    for error in [
        ContentError::Spawn {
            dir: "d".into(),
            source: io::Error::other("x"),
        },
        ContentError::Git {
            command: "diff".into(),
            dir: "d".into(),
            detail: "x".into(),
        },
        ContentError::NonUtf8Path { path: "x".into() },
        ContentError::Inspect {
            path: "p".into(),
            source: io::Error::other("x"),
        },
    ] {
        assert!(error.to_string().contains("; "), "{error}");
    }
}

#[test]
fn each_git_answer_tested_content_cannot_trust_is_an_error() {
    use crate::test_git::faulty_git;

    let repo = committed_repo(&[("src/a.rs", "fn a() {}\n")]);
    write(repo.path(), "src/a.rs", "fn a() { 1; }\n");
    let dir = TempDir::new().unwrap();
    for (name, prefix, answer, expected) in [
        (
            "count",
            "hash-object --stdin-paths",
            "echo 0123456789abcdef0123456789abcdef01234567; echo 0123456789abcdef0123456789abcdef01234567",
            "printed 2 IDs for 1 paths",
        ),
        (
            "non-utf8",
            "ls-files --others",
            "printf 'src/\\377.rs\\0'",
            "",
        ),
        (
            "failing",
            "diff --name-only",
            "echo broken >&2; exit 128",
            "broken",
        ),
    ] {
        let script = faulty_git(dir.path(), name, prefix, answer);
        let error = tested_content(repo.path(), script_git(&script)).unwrap_err();
        match name {
            "non-utf8" => assert!(matches!(error, ContentError::NonUtf8Path { .. }), "{error}"),
            _ => {
                assert!(matches!(error, ContentError::Git { .. }), "{name}: {error}");
                assert!(error.to_string().contains(expected), "{name}: {error}");
            }
        }
    }
}

#[test]
fn a_git_that_stops_reading_its_input_is_judged_by_its_answer() {
    use crate::test_git::faulty_git;
    let repo = committed_repo(&[("src/a.rs", "fn a() {}\n")]);
    // More path bytes than a pipe holds, so the write is still going on when git
    // closes its input, and fails with a broken pipe every time.
    let long = "x".repeat(200);
    for n in 0..400 {
        write(repo.path(), &format!("new/{long}{n}.rs"), "fn n() {}\n");
    }
    let dir = TempDir::new().unwrap();
    let script = faulty_git(
        dir.path(),
        "closed",
        "hash-object --stdin-paths",
        "exec 0<&-; echo 'fatal: out of memory' >&2; exit 128",
    );
    let error = tested_content(repo.path(), script_git(&script)).unwrap_err();
    assert!(matches!(error, ContentError::Git { .. }), "{error}");
    assert!(
        error.to_string().contains("fatal: out of memory"),
        "{error}"
    );
}
