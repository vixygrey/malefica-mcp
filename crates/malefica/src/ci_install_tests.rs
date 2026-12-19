//! Tests for `ci install`: pinning a release, filling in the templates, and writing
//! them without overwriting anything.

use std::cell::RefCell;

use super::*;

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

/// A release's `SHA256SUMS`, as `sha256sum` writes it for every archive.
fn sums(version: &str) -> String {
    format!(
        "{OTHER}  malefica-{version}-aarch64-apple-darwin.tar.gz\n{SHA}  malefica-{version}-x86_64-unknown-linux-musl.tar.gz\n{OTHER}  malefica-{version}-aarch64-unknown-linux-musl.tar.gz\n"
    )
}

fn release() -> Pin {
    Pin {
        version: "1.2.3".to_string(),
        sha256: SHA.to_string(),
    }
}

#[test]
fn a_release_is_pinned_by_its_linux_x64_archive() {
    let asked = RefCell::new(Vec::new());
    let pin = pin("1.2.3", |url| {
        asked.borrow_mut().push(url.to_string());
        Ok(sums("1.2.3"))
    })
    .unwrap();
    assert_eq!(pin, release());
    assert_eq!(
        asked.into_inner(),
        ["https://github.com/vixygrey/malefica-mcp/releases/download/v1.2.3/SHA256SUMS"]
    );
}

#[test]
fn binary_mode_lines_and_pre_releases_are_read() {
    let text = format!("{SHA} *malefica-0.1.0-rc.1-x86_64-unknown-linux-musl.tar.gz\r\n");
    let pin = pin("0.1.0-rc.1", |_| Ok(text.clone())).unwrap();
    assert_eq!(pin.sha256, SHA);
}

#[test]
fn a_development_build_is_refused_before_anything_is_fetched() {
    let error = pin(DEVELOPMENT_VERSION, |_| panic!("nothing is fetched")).unwrap_err();
    assert!(
        matches!(error, InstallError::DevelopmentBuild { .. }),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .ends_with("install a released Malefica, then run its `malefica ci install`"),
        "{error}"
    );
}

#[test]
fn a_version_that_cannot_be_pinned_is_refused() {
    for version in [
        "",
        "1.2",
        "1.2.3.4",
        "1..3",
        "v1.2.3",
        "1.2.3-",
        "1.2.3-rc 1",
        "1.2.3-$x",
        "1.2.3+b",
    ] {
        let error = pin(version, |_| panic!("nothing is fetched")).unwrap_err();
        assert!(
            matches!(error, InstallError::UnusableVersion { .. }),
            "{version:?}: {error}"
        );
    }
}

#[test]
fn checksums_that_cannot_be_read_are_an_error() {
    let error = pin("1.2.3", |_| Err("connection refused".to_string())).unwrap_err();
    assert!(matches!(error, InstallError::Checksums { .. }), "{error}");
    let text = error.to_string();
    assert!(
        text.contains("/v1.2.3/SHA256SUMS: connection refused"),
        "{text}"
    );
    assert!(text.ends_with("run `malefica ci install` again"), "{text}");
}

#[test]
fn checksums_without_exactly_one_sha256_for_the_archive_are_refused() {
    let archive = "malefica-1.2.3-x86_64-unknown-linux-musl.tar.gz";
    for text in [
        String::new(),
        format!("{OTHER}  malefica-1.2.3-aarch64-apple-darwin.tar.gz\n"),
        format!("{SHA}  {archive}\n{OTHER}  {archive}\n"),
        format!("{}  {archive}\n", SHA.to_uppercase()),
        format!("{}  {archive}\n", &SHA[1..]),
        format!("{SHA}\t{archive}\n"),
        format!("{SHA} {archive}\n"),
        format!("{SHA}  {archive}.sig\n"),
    ] {
        let error = pin("1.2.3", |_| Ok(text.clone())).unwrap_err();
        assert!(
            matches!(&error, InstallError::NoChecksum { archive: named, .. } if named == archive),
            "{text:?}: {error}"
        );
    }
}

#[test]
fn the_workflows_hold_the_release_and_no_placeholder() {
    for workflow in workflows(&release()) {
        assert!(
            !workflow.contents.contains("@MALEFICA_"),
            "{}",
            workflow.path
        );
        assert!(
            workflow
                .contents
                .contains("MALEFICA_VERSION: \"1.2.3\"\n  MALEFICA_SHA256: \""),
            "{}",
            workflow.path
        );
        assert!(workflow.contents.contains(SHA), "{}", workflow.path);
        assert!(
            workflow.contents.starts_with("# Malefica's ")
                && workflow
                    .contents
                    .contains("written by `malefica ci install` 1.2.3."),
            "{}",
            workflow.path
        );
    }
}

#[test]
fn the_evidence_workflow_is_as_written() {
    let [evidence, _] = workflows(&release());
    assert_eq!(evidence.path, ".github/workflows/malefica-evidence.yml");
    insta::assert_snapshot!("malefica-evidence.yml", evidence.contents);
}

#[test]
fn the_test_workflow_is_as_written() {
    let [_, test] = workflows(&release());
    assert_eq!(test.path, ".github/workflows/malefica-test.yml");
    insta::assert_snapshot!("malefica-test.yml", test.contents);
}

#[test]
fn the_evidence_workflow_holds_the_decided_safeguards() {
    let [evidence, _] = workflows(&release());
    let text = evidence.contents;
    // `pull_request_target` is its only trigger (the pull-request-check decision).
    assert!(text.contains("\non:\n  pull_request_target:\n\npermissions: {}\n"));
    // The base commit is checked out, with no credentials stored (#109, decision 3).
    assert!(text.contains(
        "ref: ${{ github.sha }}\n          fetch-depth: 0\n          persist-credentials: false\n"
    ));
    assert!(!text.contains("persist-credentials: true"));
    // The head is fetched as objects only, and never checked out.
    assert!(text.contains("git fetch --no-tags --no-write-fetch-head origin \"$HEAD_SHA\""));
    assert_eq!(text.matches("actions/checkout@").count(), 1);
    // The token reaches only the fetch step.
    assert_eq!(text.matches("github.token").count(), 1);
    // The release is checked before it runs.
    assert!(text.contains("sha256sum --check --strict"));
    // The required check keeps its name (#109, decision 2).
    assert!(text.contains("    name: malefica evidence\n    needs: [check]\n    if: always()\n"));
}

#[test]
fn installing_writes_both_workflows() {
    let dir = tempfile::tempdir().unwrap();
    let installed = install(dir.path(), &release()).unwrap();
    assert_eq!(installed.written, [EVIDENCE_WORKFLOW, TEST_WORKFLOW]);
    assert!(installed.kept.is_empty());
    for workflow in workflows(&release()) {
        assert_eq!(
            fs::read_to_string(dir.path().join(workflow.path)).unwrap(),
            workflow.contents
        );
    }
    let report = installed.report();
    assert_eq!(
        report[0],
        "Wrote .github/workflows/malefica-evidence.yml, pinned to Malefica 1.2.3."
    );
    assert!(report.iter().any(|line| line.contains("is yours to edit")));
    assert!(
        report
            .last()
            .unwrap()
            .starts_with("Commit the workflows and merge them")
    );
}

#[test]
fn an_existing_workflow_is_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let evidence = dir.path().join(EVIDENCE_WORKFLOW);
    fs::create_dir_all(evidence.parent().unwrap()).unwrap();
    fs::write(&evidence, "mine\n").unwrap();
    let installed = install(dir.path(), &release()).unwrap();
    assert_eq!(installed.written, [TEST_WORKFLOW]);
    assert_eq!(installed.kept, [EVIDENCE_WORKFLOW]);
    assert_eq!(fs::read_to_string(&evidence).unwrap(), "mine\n");
    let report = installed.report();
    assert!(
        report.iter().any(|line| line.starts_with(
            "Left .github/workflows/malefica-evidence.yml as it is: it already exists"
        )),
        "{report:?}"
    );

    let again = install(dir.path(), &release()).unwrap();
    assert!(again.written.is_empty());
    assert_eq!(again.kept, [EVIDENCE_WORKFLOW, TEST_WORKFLOW]);
    // With nothing written, there is nothing to commit or edit.
    assert!(
        again.report().iter().all(|line| line.starts_with("Left ")),
        "{:?}",
        again.report()
    );
}

#[cfg(unix)]
#[test]
fn nothing_is_written_through_a_symbolic_link() {
    use std::os::unix::fs::symlink;

    let outside = tempfile::tempdir().unwrap();
    // A linked `.github` is refused.
    let dir = tempfile::tempdir().unwrap();
    symlink(outside.path(), dir.path().join(".github")).unwrap();
    let error = install(dir.path(), &release()).unwrap_err();
    assert!(
        matches!(error, InstallError::NotADirectory { .. }),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .contains("is a symbolic link or not a directory"),
        "{error}"
    );

    // A linked workflow file is left alone, and its target is not written.
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
    let target = outside.path().join("evidence.yml");
    symlink(&target, dir.path().join(EVIDENCE_WORKFLOW)).unwrap();
    let installed = install(dir.path(), &release()).unwrap();
    assert_eq!(installed.kept, [EVIDENCE_WORKFLOW]);
    assert!(!target.exists());
}

#[test]
fn a_file_where_a_directory_belongs_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join(".github"), "not a directory\n").unwrap();
    let error = install(dir.path(), &release()).unwrap_err();
    assert!(
        matches!(error, InstallError::NotADirectory { .. }),
        "{error}"
    );
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_written_is_an_error() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let workflows = dir.path().join(".github/workflows");
    fs::create_dir_all(&workflows).unwrap();
    fs::set_permissions(&workflows, fs::Permissions::from_mode(0o500)).unwrap();
    let result = install(dir.path(), &release());
    fs::set_permissions(&workflows, fs::Permissions::from_mode(0o700)).unwrap();
    let error = result.unwrap_err();
    assert!(matches!(error, InstallError::Write { .. }), "{error}");
    assert!(
        error
            .to_string()
            .contains("check that the repository is writable"),
        "{error}"
    );
}

fn owners(names: &[&str]) -> Owners {
    Owners::parse(
        &names
            .iter()
            .map(|name| name.to_string())
            .collect::<Vec<_>>(),
    )
    .unwrap()
}

const COMMENT: &str = "# Malefica's settings and pull request workflows, added by `malefica ci install --codeowners`.\n";

#[test]
fn owners_are_users_teams_or_email_addresses() {
    for owner in [
        "@vixygrey",
        "@org/team-name",
        "@org/a_b.c",
        "dev+ci@example.com",
    ] {
        assert!(Owners::parse(&[owner.to_string()]).is_ok(), "{owner}");
    }
    for owner in [
        "", "@", "vixygrey", "@-x", "@a b", "@org/", "@/team", "@a/b/c", "@a\n* @b", "a@b",
        "a@.com", "a@com.", "@a@b", "#x", "@a#b",
    ] {
        let error = Owners::parse(&[owner.to_string()]).unwrap_err();
        assert!(
            matches!(error, InstallError::UnusableOwner { .. }),
            "{owner:?}: {error}"
        );
    }
    let error = Owners::parse(&[]).unwrap_err();
    assert!(matches!(error, InstallError::NoOwners), "{error}");
}

#[test]
fn without_a_codeowners_file_one_is_created_under_github() {
    let dir = tempfile::tempdir().unwrap();
    let result = add_codeowners(dir.path(), &owners(&["@alice", "@org/core"])).unwrap();
    assert_eq!(result.file, ".github/CODEOWNERS");
    assert!(result.created);
    assert_eq!(
        result.added,
        [
            "/.malefica/config/ @alice @org/core",
            "/.github/workflows/ @alice @org/core"
        ]
    );
    assert_eq!(
        fs::read_to_string(dir.path().join(".github/CODEOWNERS")).unwrap(),
        format!(
            "{COMMENT}/.malefica/config/ @alice @org/core\n/.github/workflows/ @alice @org/core\n"
        )
    );
    let report = result.report();
    assert_eq!(report[0], "Created .github/CODEOWNERS.");
    assert_eq!(
        report[1],
        "Added `/.malefica/config/ @alice @org/core` to .github/CODEOWNERS."
    );
    assert!(
        report
            .last()
            .unwrap()
            .starts_with("GitHub reads CODEOWNERS from the base branch")
    );
}

#[test]
fn the_file_github_reads_first_is_the_one_edited() {
    for (present, expected) in [
        (
            &[".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"][..],
            ".github/CODEOWNERS",
        ),
        (&["CODEOWNERS", "docs/CODEOWNERS"][..], "CODEOWNERS"),
        (&["docs/CODEOWNERS"][..], "docs/CODEOWNERS"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        for path in present {
            let path = dir.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "* @everyone\n").unwrap();
        }
        let result = add_codeowners(dir.path(), &owners(&["@alice"])).unwrap();
        assert_eq!(result.file, expected);
        assert!(!result.created);
        for path in present.iter().filter(|path| **path != expected) {
            assert_eq!(
                fs::read_to_string(dir.path().join(path)).unwrap(),
                "* @everyone\n",
                "{path}"
            );
        }
    }
}

#[test]
fn existing_lines_are_kept_byte_for_byte_and_entries_appended() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("CODEOWNERS");
    let before = "# Owners\r\n*       @everyone\r\n/src/ @alice # trailing\r\n\r\n/docs/  @bob";
    fs::write(&file, before).unwrap();
    let result = add_codeowners(dir.path(), &owners(&["@carol"])).unwrap();
    assert_eq!(result.added.len(), 2);
    let after = fs::read_to_string(&file).unwrap();
    assert!(after.starts_with(before), "{after:?}");
    assert_eq!(
        &after[before.len()..],
        format!("\n\n{COMMENT}/.malefica/config/ @carol\n/.github/workflows/ @carol\n")
    );
}

#[test]
fn a_path_that_already_has_an_entry_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(".github/CODEOWNERS");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let before = "/.github/workflows/   @ops\n# /.malefica/config/ @commented-out\n";
    fs::write(&file, before).unwrap();
    let result = add_codeowners(dir.path(), &owners(&["@alice"])).unwrap();
    assert_eq!(result.added, ["/.malefica/config/ @alice"]);
    assert_eq!(result.present, ["/.github/workflows/"]);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        format!("{before}\n{COMMENT}/.malefica/config/ @alice\n")
    );
    assert!(
        result
            .report()
            .iter()
            .any(|line| line.starts_with("Left the entry for `/.github/workflows/`")),
        "{:?}",
        result.report()
    );

    // Run again: both paths have entries, and nothing is written.
    let again = add_codeowners(dir.path(), &owners(&["@alice"])).unwrap();
    assert!(again.added.is_empty());
    assert_eq!(again.present.len(), 2);
    let written = fs::read_to_string(&file).unwrap();
    assert_eq!(written.matches(COMMENT.trim_end()).count(), 1);
    assert!(
        again.report().iter().all(|line| line.starts_with("Left ")),
        "{:?}",
        again.report()
    );
}

#[cfg(unix)]
#[test]
fn a_linked_or_irregular_codeowners_is_refused() {
    use std::os::unix::fs::symlink;

    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("owners");
    fs::write(&target, "* @x\n").unwrap();
    let dir = tempfile::tempdir().unwrap();
    symlink(&target, dir.path().join("CODEOWNERS")).unwrap();
    let error = add_codeowners(dir.path(), &owners(&["@alice"])).unwrap_err();
    assert!(matches!(error, InstallError::NotAFile { .. }), "{error}");
    assert!(
        error
            .to_string()
            .contains("is a symbolic link or not a regular file"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), "* @x\n");

    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".github/CODEOWNERS")).unwrap();
    let error = add_codeowners(dir.path(), &owners(&["@alice"])).unwrap_err();
    assert!(matches!(error, InstallError::NotAFile { .. }), "{error}");
}

#[cfg(unix)]
#[test]
fn a_codeowners_that_cannot_be_read_or_written_is_an_error() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("CODEOWNERS");
    fs::write(&file, "* @x\n").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    let result = add_codeowners(dir.path(), &owners(&["@alice"]));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(
        matches!(result, Err(InstallError::Write { .. })),
        "{result:?}"
    );

    fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
    let result = add_codeowners(dir.path(), &owners(&["@alice"]));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(
        matches!(result, Err(InstallError::Write { .. })),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), "* @x\n");
}

#[test]
fn the_setup_steps_name_the_required_check_and_the_token_advice() {
    let steps = setup_steps().join("\n");
    assert!(steps.contains("Require the `malefica evidence` status check to pass before merging."));
    assert!(steps.contains("Require a pull request before merging."));
    assert!(steps.contains("Block force pushes, and block deletion."));
    assert!(steps.contains("Malefica changes no repository setting itself"));
    assert!(steps.contains("no Administration and no Actions write permission"));
    assert!(steps.contains("(the branch-protection decision, proposed)"));
}

#[cfg(unix)]
#[test]
fn a_directory_that_cannot_be_created_or_read_is_an_error() {
    use std::os::unix::fs::PermissionsExt;

    let restore =
        |path: &Path| fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    // `.github` cannot be created in a repository that is not writable.
    let dir = tempfile::tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let workflows = install(dir.path(), &release());
    let owners_result = add_codeowners(dir.path(), &owners(&["@alice"]));
    restore(dir.path());
    assert!(
        matches!(workflows, Err(InstallError::Write { .. })),
        "{workflows:?}"
    );
    assert!(
        matches!(owners_result, Err(InstallError::Write { .. })),
        "{owners_result:?}"
    );

    // `.github/workflows` cannot be looked at inside a `.github` that cannot be searched.
    let dir = tempfile::tempdir().unwrap();
    let github = dir.path().join(".github");
    fs::create_dir(&github).unwrap();
    fs::set_permissions(&github, fs::Permissions::from_mode(0o000)).unwrap();
    let result = install(dir.path(), &release());
    restore(&github);
    let error = result.unwrap_err();
    assert!(matches!(error, InstallError::Write { .. }), "{error}");
    assert!(error.to_string().contains(".github/workflows"), "{error}");
}
