//! Tests for skip-marker detection between TDD steps.
//!
//! Most come from TrueNorth's `test_integrity_tests.rs` (vixygrey/truenorth-mcp at
//! 24e28f7). The git tests use real `git` with global and system config disabled. The
//! tests at the end cover the failures TrueNorth hid.

use std::fs;
use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

use super::*;

fn hermetic_git() -> Command {
    let mut command = Command::new("git");
    command
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1");
    command
}

fn git(root: &Path, args: &[&str]) {
    let ok = hermetic_git()
        .args(["-c", "user.email=t@e.st", "-c", "user.name=T"])
        .args(args)
        .current_dir(root)
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}

fn write(root: &Path, relative: &str, body: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn committed_repo(files: &[(&str, &str)]) -> TempDir {
    let repo = TempDir::new().unwrap();
    for (path, body) in files {
        write(repo.path(), path, body);
    }
    git(repo.path(), &["init", "-q", "-b", "main"]);
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "chore: fixture"]);
    repo
}

#[test]
fn each_language_table_counts_its_skip_markers() {
    let cases = [
        (
            "a.rs",
            "#[test]\n#[ignore]\nfn a() {}\n#[ignore = \"slow\"]\nfn b() {}\n",
            2,
        ),
        (
            "a.test.js",
            "it.skip('x', f);\nxit('y', f);\ndescribe.skip('z', f);\n",
            3,
        ),
        (
            "a.spec.ts",
            "test.only('x', f);\nxdescribe('y', f);\nxtest('z', f);\n",
            3,
        ),
        (
            "test_a.py",
            "@pytest.mark.skip\ndef a(): pass\n@pytest.mark.skipif(x)\n@unittest.skip('r')\nself.skipTest('r')\npytest.skip('r')\n",
            5,
        ),
        (
            "a_test.go",
            "t.Skip(\"r\")\nt.Skipf(\"%s\", r)\nb.SkipNow()\n",
            3,
        ),
        ("README.md", "it.skip('x')\n#[ignore]\n", 0),
    ];
    for (path, text, expected) in cases {
        assert_eq!(count_markers(path, text), expected, "{path}");
    }
}

#[test]
fn ordinary_test_code_is_not_a_skip_marker() {
    let cases = [
        (
            "a.rs",
            "#[test]\nfn skip_list_is_sorted() { ignore_case(); }\n",
        ),
        (
            "a.test.js",
            "it('skips nothing', () => skipWhitespace(text));\n",
        ),
        (
            "test_a.py",
            "def test_skip_header():\n    assert skip(rows) == []\n",
        ),
        (
            "a_test.go",
            "func TestSkipList(t *testing.T) { list.Skip(2) }\n",
        ),
    ];
    for (path, text) in cases {
        assert_eq!(count_markers(path, text), 0, "{path}");
    }
}

#[test]
fn a_marker_added_after_red_is_reported_and_existing_ones_are_not() {
    let repo = committed_repo(&[("tests/a.rs", "#[test]\n#[ignore]\nfn old() {}\n")]);
    let root = repo.path();
    write(
        root,
        "tests/a.rs",
        "#[test]\n#[ignore]\nfn old() {}\n#[test]\nfn new() {}\n",
    );
    let red = snapshot(root, &["tests/a.rs".to_string()], hermetic_git).unwrap();
    assert_eq!(red.get("tests/a.rs"), Some(&1));

    assert!(
        added_markers(root, &red, &[], hermetic_git)
            .unwrap()
            .is_empty()
    );

    write(
        root,
        "tests/a.rs",
        "#[test]\n#[ignore]\nfn old() {}\n#[test]\n#[ignore]\nfn new() {}\n",
    );
    let added = added_markers(root, &red, &[], hermetic_git).unwrap();
    assert_eq!(
        added,
        vec![AddedMarkers {
            path: "tests/a.rs".to_string(),
            before: 1,
            after: 2,
        }]
    );
}

#[test]
fn a_file_red_did_not_record_is_compared_with_head_or_zero() {
    let repo = committed_repo(&[("tests/b.test.js", "it.skip('old', f);\n")]);
    let root = repo.path();
    let red = snapshot(root, &[], hermetic_git).unwrap();
    assert!(red.is_empty(), "nothing changed at red");

    write(
        root,
        "tests/b.test.js",
        "it.skip('old', f);\nit('new', f);\n",
    );
    assert!(
        added_markers(root, &red, &[], hermetic_git)
            .unwrap()
            .is_empty(),
        "HEAD already had one marker"
    );

    write(root, "tests/c.test.js", "xit('new file', f);\n");
    let added = added_markers(root, &red, &[], hermetic_git).unwrap();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].path, "tests/c.test.js");
    assert_eq!((added[0].before, added[0].after), (0, 1));
}

#[test]
fn snapshots_cover_changed_files_and_the_extra_paths() {
    let repo = committed_repo(&[("tests/a.rs", "fn a() {}\n"), ("src/lib.rs", "fn b() {}\n")]);
    let root = repo.path();
    write(root, "tests/a.rs", "#[ignore]\nfn a() {}\n");
    let red = snapshot(root, &["src/lib.rs".to_string()], hermetic_git).unwrap();
    assert_eq!(red.get("tests/a.rs"), Some(&1), "a changed file is counted");
    assert_eq!(red.get("src/lib.rs"), Some(&0), "an extra path is counted");
}

#[test]
fn file_evidence_flags_a_changed_or_shrunk_test_file() {
    let unchanged = TestFileEvidence::compare("tests/a.rs", "abc", Some(120), Some(("abc", 120)));
    assert!(!unchanged.changed && !unchanged.shrank && unchanged.exists);
    let grown = TestFileEvidence::compare("tests/a.rs", "abc", Some(120), Some(("def", 140)));
    assert!(grown.changed && !grown.shrank);
    let shrunk = TestFileEvidence::compare("tests/a.rs", "abc", Some(120), Some(("def", 60)));
    assert!(shrunk.changed && shrunk.shrank);
    assert_eq!(
        (shrunk.red_bytes, shrunk.current_bytes),
        (Some(120), Some(60))
    );
    let deleted = TestFileEvidence::compare("tests/a.rs", "abc", Some(120), None);
    assert!(!deleted.exists && deleted.changed);
}

// The cases below are where TrueNorth returned an empty or zero answer instead of an
// error, so a broken repository or an unreadable file made the check see less.

#[test]
fn outside_a_git_repository_is_an_error_not_an_empty_list() {
    let dir = TempDir::new().unwrap();
    write(dir.path(), "tests/a.rs", "fn a() {}\n");
    let error = snapshot(dir.path(), &["tests/a.rs".to_string()], hermetic_git).unwrap_err();
    assert!(matches!(error, IntegrityError::GitFailed { .. }), "{error}");
    assert!(error.to_string().contains("ls-files"), "{error}");
}

#[test]
fn a_missing_git_is_an_error() {
    let repo = committed_repo(&[("tests/a.rs", "fn a() {}\n")]);
    let error = snapshot(repo.path(), &[], || Command::new("malefica-no-such-git")).unwrap_err();
    assert!(matches!(error, IntegrityError::GitSpawn { .. }), "{error}");
    assert!(
        error.to_string().contains("installed and on PATH"),
        "{error}"
    );
}

#[test]
fn a_file_that_is_not_utf8_is_still_counted() {
    let repo = committed_repo(&[("tests/a.rs", "fn a() {}\n")]);
    let root = repo.path();
    fs::write(
        root.join("tests/a.rs"),
        b"// \xff\xfe\n#[ignore]\nfn a() {}\n",
    )
    .unwrap();
    let red = snapshot(root, &[], hermetic_git).unwrap();
    assert_eq!(red.get("tests/a.rs"), Some(&1));
}

#[cfg(unix)]
#[test]
fn an_unreadable_file_is_an_error() {
    use std::os::unix::fs::PermissionsExt;
    let repo = committed_repo(&[("tests/a.rs", "fn a() {}\n")]);
    let root = repo.path();
    write(root, "tests/a.rs", "#[ignore]\nfn a() {}\n");
    let path = root.join("tests/a.rs");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    // Root can read a file with no permissions, so the check only has teeth as a user.
    let readable_anyway = fs::read(&path).is_ok();
    let result = snapshot(root, &[], hermetic_git);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    if !readable_anyway {
        let error = result.unwrap_err();
        assert!(matches!(error, IntegrityError::Read { .. }), "{error}");
    }
}

#[test]
fn a_deleted_file_is_left_out_not_an_error() {
    let repo = committed_repo(&[("tests/a.rs", "#[ignore]\nfn a() {}\n")]);
    let root = repo.path();
    fs::remove_file(root.join("tests/a.rs")).unwrap();
    let red = snapshot(root, &["tests/gone.rs".to_string()], hermetic_git).unwrap();
    assert!(red.is_empty(), "{red:?}");
}

#[test]
fn a_repository_with_no_commits_compares_with_zero() {
    let repo = TempDir::new().unwrap();
    git(repo.path(), &["init", "-q", "-b", "main"]);
    write(repo.path(), "tests/a.rs", "#[ignore]\nfn a() {}\n");
    let added = added_markers(repo.path(), &BTreeMap::new(), &[], hermetic_git).unwrap();
    assert_eq!(added.len(), 1);
    assert_eq!((added[0].before, added[0].after), (0, 1));
}

#[test]
fn a_directory_in_head_is_not_a_file() {
    let repo = committed_repo(&[("tests/a.rs", "fn a() {}\n")]);
    let root = repo.path();
    // `tests` is a tree at HEAD, so it has no marker count there.
    assert_eq!(head_count(root, "tests", &hermetic_git).unwrap(), None);
    assert_eq!(head_count(root, "missing.rs", &hermetic_git).unwrap(), None);
    assert_eq!(
        head_count(root, "tests/a.rs", &hermetic_git).unwrap(),
        Some(0)
    );
}

/// A git that fails only for one subcommand, and runs the real git otherwise.
#[cfg(unix)]
fn git_failing_on(subcommand: &'static str) -> impl Fn() -> Command {
    move || {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg(format!(
                "if [ \"$1\" = {subcommand} ]; then echo 'simulated failure' >&2; exit 3; fi; exec git \"$@\""
            ))
            .arg("git")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        command
    }
}

#[cfg(unix)]
#[test]
fn a_failed_head_lookup_is_an_error_not_zero() {
    let repo = committed_repo(&[("tests/a.rs", "#[ignore]\nfn a() {}\n")]);
    let root = repo.path();
    write(root, "tests/a.rs", "#[ignore]\n#[ignore]\nfn a() {}\n");
    for subcommand in ["ls-tree", "cat-file", "rev-parse"] {
        let error =
            added_markers(root, &BTreeMap::new(), &[], git_failing_on(subcommand)).unwrap_err();
        assert!(
            matches!(error, IntegrityError::GitFailed { .. }),
            "{subcommand}: {error}"
        );
        assert!(error.to_string().contains("simulated failure"), "{error}");
    }
}

#[test]
fn unreadable_ls_tree_output_is_an_error() {
    let root = Path::new("/repo");
    let error = blob_id(root, &["ls-tree"], b"garbage\0").unwrap_err();
    assert!(
        matches!(error, IntegrityError::UnexpectedGitOutput { .. }),
        "{error}"
    );
    let error = blob_id(root, &["ls-tree"], b"100644 blob\tpath\0").unwrap_err();
    assert!(
        matches!(error, IntegrityError::UnexpectedGitOutput { .. }),
        "{error}"
    );
    assert_eq!(blob_id(root, &["ls-tree"], b"").unwrap(), None);
    assert_eq!(
        blob_id(root, &["ls-tree"], b"160000 commit abc123\tvendor/lib\0").unwrap(),
        None
    );
}
