//! Tests for the adapter installer, from TrueNorth's `adapters_tests.rs`
//! (vixygrey/truenorth-mcp at 24e28f7), against real files.

use std::fs;
use std::os::unix::fs::symlink;

use tempfile::TempDir;

use super::*;

fn write(root: &Path, relative: &str, body: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

fn read(root: &Path, relative: &str) -> String {
    fs::read_to_string(root.join(relative)).unwrap()
}

fn install(dir: &TempDir, hosts: &[Host]) -> Vec<Plan> {
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let plans = plan(&fs, hosts).unwrap();
    apply(&fs, &plans).unwrap();
    plans
}

#[test]
fn every_adapter_is_valid_runs_check_edit_for_its_host_and_has_its_own_target() {
    let mut targets = Vec::new();
    for host in Host::ALL {
        let adapter = adapter(host);
        assert!(
            adapter
                .contents
                .contains(&format!("check-edit\", \"--host\", \"{}\"", host.name()))
                || adapter
                    .contents
                    .contains(&format!("{CHECK_EDIT} --host {}", host.name())),
            "{}",
            host.name()
        );
        if adapter.target.ends_with(".json") {
            let value: Value = serde_json::from_str(adapter.contents).unwrap();
            assert!(runs_check_edit(&value), "{}", host.name());
        }
        assert!(is_target(Path::new(adapter.target)));
        targets.push(adapter.target);
    }
    targets.sort_unstable();
    targets.dedup();
    assert_eq!(targets.len(), Host::ALL.len());
    assert!(!is_target(Path::new(".claude/settings.local.json")));
}

#[test]
fn absent_targets_are_created_and_a_second_install_changes_nothing() {
    let dir = TempDir::new().unwrap();
    let plans = install(&dir, &Host::ALL);
    assert_eq!(plans.len(), Host::ALL.len());
    for (plan, host) in plans.iter().zip(Host::ALL) {
        assert_eq!(plan.action, Action::Create, "{}", host.name());
        assert_eq!(read(dir.path(), plan.target), adapter(host).contents);
    }
    let again = install(&dir, &Host::ALL);
    assert!(again.iter().all(|plan| plan.action == Action::Unchanged));
}

#[test]
fn an_existing_claude_settings_file_gains_the_entry_after_its_own_and_keeps_the_rest() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".claude/settings.json",
        r#"{"permissions": {"allow": ["Bash(ls)"]}, "hooks": {"PreToolUse": [{"matcher": "Edit", "hooks": [{"type": "command", "command": "hexward hook pre-edit"}]}], "Stop": []}, "env": {"A": "1"}}"#,
    );
    let plans = install(&dir, &[Host::ClaudeCode]);
    assert_eq!(plans[0].action, Action::Merge);
    let text = read(dir.path(), ".claude/settings.json");
    let settings: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(settings["permissions"]["allow"][0], "Bash(ls)");
    assert!(settings["hooks"]["Stop"].is_array());
    let entries = settings["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(
        entries[0]["hooks"][0]["command"], "hexward hook pre-edit",
        "another tool's entry stays first"
    );
    assert!(runs_check_edit(&entries[1]));
    // Every byte of the file is kept, in order: only the entry is new.
    assert!(
        text.starts_with(r#"{"permissions": {"allow": ["Bash(ls)"]}, "hooks": {"PreToolUse": [{"matcher": "Edit", "hooks": [{"type": "command", "command": "hexward hook pre-edit"}]},"#),
        "{text}"
    );
    assert!(
        text.ends_with(r#"], "Stop": []}, "env": {"A": "1"}}"#),
        "{text}"
    );
    let again = install(&dir, &[Host::ClaudeCode]);
    assert_eq!(again[0].action, Action::Unchanged);
}

#[test]
fn a_formatted_settings_file_keeps_its_formatting_and_the_entry_follows_it() {
    let dir = TempDir::new().unwrap();
    let before = "{\n    \"model\": \"x\",\n    \"hooks\": {\n        \"PreToolUse\": [\n            {\"matcher\": \"Bash\", \"hooks\": []}\n        ]\n    }\n}\n";
    write(dir.path(), ".claude/settings.json", before);
    install(&dir, &[Host::ClaudeCode]);
    let after = read(dir.path(), ".claude/settings.json");
    // The adapter's own text for the entry, moved from its six spaces to the file's
    // twelve.
    let entry = "{\n              \"matcher\": \"Edit|Write|NotebookEdit\",\n              \"hooks\": [\n                {\n                  \"type\": \"command\",\n                  \"command\": \"malefica check-edit --host claude-code\",\n                  \"timeout\": 30\n                }\n              ]\n            }";
    assert_eq!(
        after,
        format!(
            "{{\n    \"model\": \"x\",\n    \"hooks\": {{\n        \"PreToolUse\": [\n            {{\"matcher\": \"Bash\", \"hooks\": []}},\n            {entry}\n        ]\n    }}\n}}\n"
        )
    );
}

#[test]
fn missing_hooks_and_empty_lists_are_filled_in_place() {
    for (before, after) in [
        ("{\"model\": \"x\"}\n", "{\"model\": \"x\",\n  \"hooks\": "),
        ("{}\n", "{\n  \"hooks\": "),
        (
            "{\"hooks\": {\"Stop\": []}}\n",
            "{\"hooks\": {\"Stop\": [],\n  \"PreToolUse\": [",
        ),
        (
            "{\"hooks\": {\"PreToolUse\": []}}\n",
            "{\"hooks\": {\"PreToolUse\": [\n  {",
        ),
    ] {
        let dir = TempDir::new().unwrap();
        write(dir.path(), ".claude/settings.json", before);
        let plans = install(&dir, &[Host::ClaudeCode]);
        assert_eq!(plans[0].action, Action::Merge, "{before}");
        let text = read(dir.path(), ".claude/settings.json");
        assert!(text.starts_with(after), "{before}: {text}");
        let settings: Value = serde_json::from_str(&text).unwrap();
        let entries = settings["hooks"]["PreToolUse"].as_array().unwrap();
        assert!(runs_check_edit(entries.last().unwrap()), "{before}");
    }
}

#[test]
fn strings_with_brackets_quotes_and_escapes_do_not_confuse_the_merge() {
    let dir = TempDir::new().unwrap();
    let before = r#"{"note": "a ] } [ { \" \\", "hooks": {"PreToolUse": [{"matcher": "\"]}", "hooks": []}]}}"#;
    write(dir.path(), ".claude/settings.json", before);
    install(&dir, &[Host::ClaudeCode]);
    let text = read(dir.path(), ".claude/settings.json");
    let settings: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(settings["note"], "a ] } [ { \" \\");
    assert_eq!(settings["hooks"]["PreToolUse"][0]["matcher"], "\"]}");
    assert!(runs_check_edit(&settings["hooks"]["PreToolUse"][1]));
}

#[test]
fn a_key_given_twice_is_a_conflict() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".codex/hooks.json",
        r#"{"hooks": {"PreToolUse": []}, "hooks": {}}"#,
    );
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let plans = plan(&fs, &[Host::Codex]).unwrap();
    let Action::Conflict { reason } = &plans[0].action else {
        panic!("{plans:?}")
    };
    assert!(reason.contains("`hooks` more than once"), "{reason}");
}

#[test]
fn a_codex_hooks_file_without_pre_tool_use_gains_one() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".codex/hooks.json",
        r#"{"hooks": {"Stop": []}}"#,
    );
    let plans = install(&dir, &[Host::Codex]);
    assert_eq!(plans[0].action, Action::Merge);
    let hooks: Value = serde_json::from_str(&read(dir.path(), ".codex/hooks.json")).unwrap();
    assert_eq!(hooks["hooks"]["PreToolUse"][0]["matcher"], "apply_patch");
    let empty = TempDir::new().unwrap();
    write(empty.path(), ".codex/hooks.json", "{}");
    assert_eq!(install(&empty, &[Host::Codex])[0].action, Action::Merge);
}

#[test]
fn a_settings_file_that_cannot_be_merged_is_a_conflict_and_nothing_is_written() {
    for body in [
        "not json",
        "[]",
        r#"{"hooks": []}"#,
        r#"{"hooks": {"PreToolUse": {}}}"#,
    ] {
        let dir = TempDir::new().unwrap();
        write(dir.path(), ".claude/settings.json", body);
        let fs = RepositoryFs::open(dir.path()).unwrap();
        let plans = plan(&fs, &[Host::ClaudeCode, Host::Pi]).unwrap();
        assert!(matches!(plans[0].action, Action::Conflict { .. }), "{body}");
        assert!(has_conflict(&plans));
        let report = report(&plans);
        assert!(
            report[0].starts_with(
                "Adapter for claude-code: not installed, because .claude/settings.json: "
            ),
            "{report:?}"
        );
        assert!(
            report
                .iter()
                .any(|line| line == "Adapter for pi: not installed, because another adapter could not be; nothing was written."),
            "{report:?}"
        );
        assert_eq!(read(dir.path(), ".claude/settings.json"), body);
        assert!(!dir.path().join(".pi").exists());
    }
}

#[test]
fn a_file_of_its_own_with_other_content_is_a_conflict_that_says_what_to_compare() {
    let dir = TempDir::new().unwrap();
    write(
        dir.path(),
        ".pi/extensions/malefica-check-edit.ts",
        "// mine\n",
    );
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let plans = plan(&fs, &[Host::Pi]).unwrap();
    let Action::Conflict { reason } = &plans[0].action else {
        panic!("{plans:?}")
    };
    assert!(reason.contains("`malefica adapters print pi`"), "{reason}");
}

#[test]
fn an_antigravity_hooks_file_gains_malefica_s_hook_after_the_others_and_keeps_the_rest() {
    let dir = TempDir::new().unwrap();
    let before = "{\n  \"my-linter-hook\": {\n    \"PostToolUse\": [{\"matcher\": \"run_command\", \"hooks\": [{\"command\": \"./lint.sh\"}]}]\n  },\n  \"safety-gate\": {\"enabled\": false, \"PreToolUse\": []}\n}\n";
    write(dir.path(), ".agents/hooks.json", before);
    let plans = install(&dir, &[Host::Antigravity]);
    assert_eq!(plans[0].action, Action::Merge);
    let after = read(dir.path(), ".agents/hooks.json");
    // Every byte before the new hook is kept, and so is the end of the file.
    let kept = before.trim_end().trim_end_matches('}').trim_end();
    assert!(
        after.starts_with(&format!(
            "{kept},\n  \"malefica-check-edit\": {{\n    \"PreToolUse\": [\n"
        )),
        "{after}"
    );
    assert!(after.ends_with("    ]\n  }\n}\n"), "{after}");
    let hooks: Value = serde_json::from_str(&after).unwrap();
    assert_eq!(hooks["safety-gate"]["enabled"], false);
    assert_eq!(
        hooks["malefica-check-edit"]["PreToolUse"][0]["matcher"],
        "write_file|edit_file"
    );
    let ours: Value = serde_json::from_str(adapter(Host::Antigravity).contents).unwrap();
    assert_eq!(hooks["malefica-check-edit"], ours["malefica-check-edit"]);
    assert_eq!(
        install(&dir, &[Host::Antigravity])[0].action,
        Action::Unchanged
    );
}

#[test]
fn an_antigravity_hooks_file_that_runs_the_check_or_uses_the_name_is_judged_by_its_content() {
    let ours: Value = serde_json::from_str(adapter(Host::Antigravity).contents).unwrap();
    let compact = ours.to_string();
    let hand_written = r#"{"mine": {"PreToolUse": [{"matcher": "write_file", "hooks": [{"command": "malefica check-edit --host antigravity"}]}]}}"#;
    // Malefica's hook formatted another way, or another hook that runs the check, is
    // already installed.
    for body in [compact.as_str(), hand_written] {
        let dir = TempDir::new().unwrap();
        write(dir.path(), ".agents/hooks.json", body);
        let plans = install(&dir, &[Host::Antigravity]);
        assert_eq!(plans[0].action, Action::Unchanged, "{body}");
        assert_eq!(read(dir.path(), ".agents/hooks.json"), body);
    }
    let changed = r#"{"malefica-check-edit": {"enabled": false, "PreToolUse": []}}"#;
    let twice = format!(
        r#"{{"malefica-check-edit": {}, "malefica-check-edit": {{}}}}"#,
        ours["malefica-check-edit"]
    );
    for (body, expected) in [
        (
            changed,
            "it has a hook named `malefica-check-edit` that is not Malefica's, so it was not changed; compare it with `malefica adapters print antigravity`",
        ),
        (
            twice.as_str(),
            "it has `malefica-check-edit` more than once",
        ),
        ("[]", "it is not a JSON object"),
        ("{\"a\": 1", "it is not valid JSON"),
    ] {
        let dir = TempDir::new().unwrap();
        write(dir.path(), ".agents/hooks.json", body);
        let fs = RepositoryFs::open(dir.path()).unwrap();
        let plans = plan(&fs, &[Host::Antigravity]).unwrap();
        let Action::Conflict { reason } = &plans[0].action else {
            panic!("{body}: {plans:?}")
        };
        assert!(reason.starts_with(expected), "{body}: {reason}");
    }
}

#[test]
fn the_antigravity_report_says_its_workspace_must_be_trusted() {
    let dir = TempDir::new().unwrap();
    let plans = install(&dir, &[Host::Antigravity]);
    assert_eq!(
        report(&plans),
        [
            "Adapter for antigravity: wrote .agents/hooks.json.",
            "  Antigravity runs a workspace's hooks only once every folder in the project is trusted: trust them when Antigravity asks, or in Settings > Projects in the Antigravity App.",
        ]
    );
}

#[test]
fn a_target_changed_after_planning_stops_the_install() {
    let dir = TempDir::new().unwrap();
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let plans = plan(&fs, &[Host::Codex]).unwrap();
    write(dir.path(), ".codex/hooks.json", "{}");
    let error = apply(&fs, &plans).unwrap_err();
    assert!(matches!(error, AdapterError::Changed { .. }), "{error}");
    assert!(error.to_string().contains(".codex/hooks.json"));
    assert_eq!(read(dir.path(), ".codex/hooks.json"), "{}");
}

#[test]
fn a_target_reached_through_a_link_is_never_read_or_written() {
    let dir = TempDir::new().unwrap();
    let elsewhere = TempDir::new().unwrap();
    symlink(elsewhere.path(), dir.path().join(".claude")).unwrap();
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let error = plan(&fs, &[Host::ClaudeCode]).unwrap_err();
    assert!(matches!(error, AdapterError::Read { .. }), "{error}");
    assert!(
        error.to_string().contains("run the install again"),
        "{error}"
    );
    assert_eq!(fs::read_dir(elsewhere.path()).unwrap().count(), 0);
}

#[test]
fn a_repeated_host_is_planned_once_and_the_report_names_what_each_host_needs() {
    let dir = TempDir::new().unwrap();
    let plans = install(&dir, &[Host::Codex, Host::Codex, Host::OhMyPi]);
    assert_eq!(plans.len(), 2);
    let report = report(&plans);
    assert_eq!(
        report,
        [
            "Adapter for codex: wrote .codex/hooks.json.",
            "  Codex runs a project's hooks only in a trusted project, and only after you review and trust them: open /hooks in Codex.",
            "Adapter for oh-my-pi: wrote .omp/hooks/pre/malefica-check-edit.ts.",
        ]
    );
}

#[test]
fn only_adapter_targets_can_be_written_outside_the_workspace() {
    let dir = TempDir::new().unwrap();
    let fs = RepositoryFs::open(dir.path()).unwrap();
    let error = fs
        .write_adapter(Path::new(".claude/settings.local.json"), b"{}", false)
        .unwrap_err();
    assert!(matches!(error, FsError::InvalidPath { .. }), "{error}");
    fs.write_adapter(Path::new(".codex/hooks.json"), b"{}", false)
        .unwrap();
    let again = fs
        .write_adapter(Path::new(".codex/hooks.json"), b"{}", false)
        .unwrap_err();
    assert!(matches!(again, FsError::AlreadyExists { .. }), "{again}");
    fs.write_adapter(Path::new(".codex/hooks.json"), b"[]", true)
        .unwrap();
    assert_eq!(read(dir.path(), ".codex/hooks.json"), "[]");
}

#[test]
fn every_error_says_what_to_do() {
    let errors = [
        AdapterError::Read {
            path: ".codex/hooks.json",
            source: FsError::NotRegular {
                path: ".codex/hooks.json".into(),
            },
        },
        AdapterError::Changed {
            path: ".codex/hooks.json",
        },
        AdapterError::Write {
            path: ".codex/hooks.json",
            source: FsError::NotRegular {
                path: ".codex/hooks.json".into(),
            },
        },
    ];
    for error in errors {
        assert!(
            error.to_string().contains("run the install again"),
            "{error}"
        );
    }
}
