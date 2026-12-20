//! The host adapters: the files that make a host run `malefica check-edit` before each
//! file-edit tool call, and their installer (the host-adapters decision, decided on #14,
//! #172, and #173).
//!
//! The files live in `crates/malefica/adapters/` and are embedded here, so the shipped
//! binary and the tests use the same bytes. Claude Code, Codex, and Antigravity keep
//! hooks in a settings file other tools share, so an install adds Malefica's entry
//! after any already there and changes no other entry, as the hook coexistence rules
//! Malefica shares with Hexward require. Every other adapter is a file of its own.
//!
//! An install plans every target before it writes any, so a target it cannot use leaves
//! every file as it was. It never replaces a file it does not own, and it writes only
//! through [`RepositoryFs::write_adapter`], which refuses any other path.

use std::path::Path;

use serde_json::Value;
use thiserror::Error;

use crate::edit_payload::Host;
use crate::fs_boundary::{FsError, RepositoryFs};

/// The text every adapter runs, which marks an installed Malefica hook entry.
const CHECK_EDIT: &str = "malefica check-edit";

/// One host's adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Adapter {
    /// The host it is for.
    pub host: Host,
    /// Where it goes, relative to the repository root.
    pub target: &'static str,
    /// The file, or for a shared settings file, the settings holding Malefica's entry.
    pub contents: &'static str,
}

/// The adapter for `host`.
pub const fn adapter(host: Host) -> Adapter {
    let (target, contents) = match host {
        Host::ClaudeCode => (
            ".claude/settings.json",
            include_str!("../adapters/claude-code.settings.json"),
        ),
        Host::Codex => (
            ".codex/hooks.json",
            include_str!("../adapters/codex.hooks.json"),
        ),
        Host::Copilot => (
            ".github/hooks/malefica-check-edit.json",
            include_str!("../adapters/copilot.hooks.json"),
        ),
        Host::Pi => (
            ".pi/extensions/malefica-check-edit.ts",
            include_str!("../adapters/pi.ts"),
        ),
        Host::OhMyPi => (
            ".omp/hooks/pre/malefica-check-edit.ts",
            include_str!("../adapters/oh-my-pi.ts"),
        ),
        Host::OpenCode => (
            ".opencode/plugins/malefica-check-edit.ts",
            include_str!("../adapters/opencode.ts"),
        ),
        Host::Antigravity => (
            ".agents/hooks.json",
            include_str!("../adapters/antigravity.hooks.json"),
        ),
    };
    Adapter {
        host,
        target,
        contents,
    }
}

/// Whether `path` is where an adapter goes, the only files outside `.malefica/` an
/// install writes.
pub fn is_target(path: &Path) -> bool {
    Host::ALL
        .iter()
        .any(|host| Path::new(adapter(*host).target) == path)
}

/// How Malefica's hook joins a settings file other tools share.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shared {
    /// As an entry in the file's `hooks.PreToolUse` list.
    PreToolUse,
    /// As a hook under Malefica's own name, in a file that maps hook names to hooks.
    Named,
}

/// How the host's adapter shares its file, or `None` when the file is its own.
const fn shared(host: Host) -> Option<Shared> {
    match host {
        Host::ClaudeCode | Host::Codex => Some(Shared::PreToolUse),
        Host::Antigravity => Some(Shared::Named),
        Host::Copilot | Host::Pi | Host::OhMyPi | Host::OpenCode => None,
    }
}

/// What installing one adapter does to its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// The target is not there, and is created.
    Create,
    /// The target is a shared settings file that gains Malefica's hook entry.
    Merge,
    /// The target already has the adapter, so nothing changes.
    Unchanged,
    /// The target cannot take the adapter, for `reason`, so nothing is installed.
    Conflict { reason: String },
}

/// The planned install of one adapter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    /// The host.
    pub host: Host,
    /// The target, relative to the repository root.
    pub target: &'static str,
    /// What the install does.
    pub action: Action,
    /// The target's bytes when it was planned, or `None` when it was not there.
    preimage: Option<Vec<u8>>,
    /// The bytes to write, for a create or a merge.
    contents: Option<Vec<u8>>,
}

/// An install Malefica could not plan or finish.
#[derive(Debug, Error)]
pub enum AdapterError {
    #[error("cannot read {path}: {source}; fix the file, then run the install again")]
    Read {
        path: &'static str,
        #[source]
        source: FsError,
    },
    #[error(
        "{path} changed while the install was planned, so it was not written; run the install again"
    )]
    Changed { path: &'static str },
    #[error("cannot write {path}: {source}; fix the problem, then run the install again")]
    Write {
        path: &'static str,
        #[source]
        source: FsError,
    },
}

/// Plans installing the adapters for `hosts`, writing nothing. A host named twice is
/// planned once.
///
/// # Errors
///
/// Returns [`AdapterError::Read`] when a target is there but cannot be read.
pub fn plan(fs: &RepositoryFs, hosts: &[Host]) -> Result<Vec<Plan>, AdapterError> {
    let mut plans: Vec<Plan> = Vec::new();
    for &host in hosts {
        if plans.iter().any(|plan| plan.host == host) {
            continue;
        }
        let adapter = adapter(host);
        let preimage = match fs.read(Path::new(adapter.target)) {
            Ok(bytes) => Some(bytes),
            Err(FsError::NotFound { .. }) => None,
            Err(source) => {
                return Err(AdapterError::Read {
                    path: adapter.target,
                    source,
                });
            }
        };
        let (action, contents) = match &preimage {
            None => (Action::Create, Some(adapter.contents.as_bytes().to_vec())),
            Some(bytes) if bytes == adapter.contents.as_bytes() => (Action::Unchanged, None),
            Some(bytes) if let Some(how) = shared(host) => {
                match merged(how, host, bytes, adapter.contents) {
                    Ok(Some(text)) => (Action::Merge, Some(text.into_bytes())),
                    Ok(None) => (Action::Unchanged, None),
                    Err(reason) => (Action::Conflict { reason }, None),
                }
            }
            Some(_) => (
                Action::Conflict {
                    reason: format!(
                        "it exists with other content; compare it with `malefica adapters print {}`, and remove it to install Malefica's",
                        host.name()
                    ),
                },
                None,
            ),
        };
        plans.push(Plan {
            host,
            target: adapter.target,
            action,
            preimage,
            contents,
        });
    }
    Ok(plans)
}

/// Whether any plan is a conflict, so the install must write nothing.
pub fn has_conflict(plans: &[Plan]) -> bool {
    plans
        .iter()
        .any(|plan| matches!(plan.action, Action::Conflict { .. }))
}

/// Writes the planned creates and merges. Each target is read again first, and one
/// that changed since it was planned stops the install there.
///
/// # Errors
///
/// Returns [`AdapterError`] when a target changed or cannot be read or written.
pub fn apply(fs: &RepositoryFs, plans: &[Plan]) -> Result<(), AdapterError> {
    for plan in plans {
        let Some(contents) = &plan.contents else {
            continue;
        };
        let path = Path::new(plan.target);
        let current = match fs.read(path) {
            Ok(bytes) => Some(bytes),
            Err(FsError::NotFound { .. }) => None,
            Err(source) => {
                return Err(AdapterError::Read {
                    path: plan.target,
                    source,
                });
            }
        };
        if current != plan.preimage {
            return Err(AdapterError::Changed { path: plan.target });
        }
        fs.write_adapter(path, contents, plan.preimage.is_some())
            .map_err(|source| AdapterError::Write {
                path: plan.target,
                source,
            })?;
    }
    Ok(())
}

/// What a person reads about `plans`: one line for each, and what each host needs
/// before it runs the adapter.
pub fn report(plans: &[Plan]) -> Vec<String> {
    let conflict = has_conflict(plans);
    let mut lines = Vec::new();
    for plan in plans {
        let host = plan.host.name();
        let target = plan.target;
        lines.push(match &plan.action {
            Action::Conflict { reason } => {
                format!("Adapter for {host}: not installed, because {target}: {reason}.")
            }
            _ if conflict => format!(
                "Adapter for {host}: not installed, because another adapter could not be; nothing was written."
            ),
            Action::Create => format!("Adapter for {host}: wrote {target}."),
            Action::Merge => format!(
                "Adapter for {host}: added Malefica's hook entry to {target}, after the entries already there."
            ),
            Action::Unchanged => format!("Adapter for {host}: already in {target}."),
        });
        if !conflict && let Some(note) = before_it_runs(plan.host) {
            lines.push(format!("  {note}"));
        }
    }
    lines
}

/// What a host needs before it runs a project's adapter, when it needs anything.
const fn before_it_runs(host: Host) -> Option<&'static str> {
    match host {
        Host::Codex => Some(
            "Codex runs a project's hooks only in a trusted project, and only after you review and trust them: open /hooks in Codex.",
        ),
        Host::Pi => Some("Pi loads a project's extensions only once you trust the project."),
        Host::OpenCode => Some("OpenCode loads it the next time it starts or reloads its plugins."),
        Host::Antigravity => Some(
            "Antigravity runs a workspace's hooks only once every folder in the project is trusted: trust them when Antigravity asks, or in Settings > Projects in the Antigravity App.",
        ),
        Host::ClaudeCode | Host::Copilot | Host::OhMyPi => None,
    }
}

/// `existing` with the host's adapter merged in, `None` when it already runs the edit
/// check, or why it cannot be merged.
///
/// The entry is inserted into the file's text, so every other byte stays as it was:
/// key order, formatting, and other tools' entries. The result must read back as the
/// existing settings with exactly that entry added, or nothing is written.
fn merged(
    how: Shared,
    host: Host,
    existing: &[u8],
    adapter: &str,
) -> Result<Option<String>, String> {
    let text = std::str::from_utf8(existing)
        .map_err(|_| "it is not UTF-8 text, so it was not changed".to_string())?;
    let settings: Value = serde_json::from_str(text)
        .map_err(|error| format!("it is not valid JSON ({error}), so it was not changed"))?;
    match how {
        Shared::PreToolUse => merged_pre_tool_use(text, &settings, adapter),
        Shared::Named => merged_named(host, text, &settings, adapter),
    }
}

/// The text that says the merged result did not read back as expected.
const NOT_MERGED: &str = "Malefica could not add its entry without changing something else, so it was not changed; add the entry `malefica adapters print` shows by hand";

/// `text` with the adapter's `hooks.PreToolUse` entry added after the entries already
/// there, for Claude Code and Codex.
fn merged_pre_tool_use(
    text: &str,
    settings: &Value,
    adapter: &str,
) -> Result<Option<String>, String> {
    let entry: Value = serde_json::from_str::<Value>(adapter)
        .map_err(|error| format!("Malefica's own adapter is not JSON ({error}); report this"))?
        .pointer("/hooks/PreToolUse/0")
        .cloned()
        .ok_or("Malefica's own adapter has no PreToolUse entry; report this")?;
    let root = settings
        .as_object()
        .ok_or("it is not a JSON object, so it was not changed")?;
    let pre_tool_use = match root.get("hooks") {
        None => None,
        Some(Value::Object(hooks)) => match hooks.get("PreToolUse") {
            None => None,
            Some(Value::Array(entries)) => Some(entries),
            Some(_) => {
                return Err(
                    "its `hooks.PreToolUse` is not a list, so it was not changed".to_string(),
                );
            }
        },
        Some(_) => return Err("its `hooks` is not an object, so it was not changed".to_string()),
    };
    if pre_tool_use.is_some_and(|entries| entries.iter().any(runs_check_edit)) {
        return Ok(None);
    }
    let merged = insert_entry(text, adapter)?;
    let mut expected = settings.clone();
    let slot = expected
        .as_object_mut()
        .and_then(|root| {
            root.entry("hooks")
                .or_insert_with(|| Value::Object(serde_json::Map::new()))
                .as_object_mut()
        })
        .and_then(|hooks| {
            hooks
                .entry("PreToolUse")
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
        });
    if let Some(entries) = slot {
        entries.push(entry);
    }
    let reread: Result<Value, _> = serde_json::from_str(&merged);
    if reread.ok().as_ref() != Some(&expected) {
        return Err(NOT_MERGED.to_string());
    }
    Ok(Some(merged))
}

/// `text`, a file that maps hook names to hooks, with the adapter's one hook added
/// after the hooks already there, under its own name, for Antigravity.
///
/// A file where a hook already runs the edit check is left as it is. A file that uses
/// Malefica's name for other content, or uses it twice, is not changed.
fn merged_named(
    host: Host,
    text: &str,
    settings: &Value,
    adapter: &str,
) -> Result<Option<String>, String> {
    let own = || "Malefica's own adapter could not be read for merging; report this".to_string();
    let adapter_root = skip_space(adapter, 0);
    let [(name, start, end)] =
        <[_; 1]>::try_from(members(adapter, adapter_root)).map_err(|_| own())?;
    let hook: Value = serde_json::from_str(&adapter[start..end]).map_err(|_| own())?;
    let hooks = settings
        .as_object()
        .ok_or("it is not a JSON object, so it was not changed")?;
    let root = skip_space(text, 0);
    if let Some((start, end)) = sole_member(text, root, &name)? {
        let theirs: Value = serde_json::from_str(&text[start..end])
            .map_err(|_| format!("its `{name}` hook could not be read, so it was not changed"))?;
        if theirs == hook {
            return Ok(None);
        }
        return Err(format!(
            "it has a hook named `{name}` that is not Malefica's, so it was not changed; compare it with `malefica adapters print {}`, and remove it to install Malefica's",
            host.name()
        ));
    }
    if hooks.values().any(runs_check_edit) {
        return Ok(None);
    }
    let piece = Piece {
        text: &adapter[start..end],
        indent: line_indent(adapter, start),
    };
    let merged = add_member(text, root, &name, &piece);
    let mut expected = settings.clone();
    if let Some(map) = expected.as_object_mut() {
        map.insert(name, hook);
    }
    let reread: Result<Value, _> = serde_json::from_str(&merged);
    if reread.ok().as_ref() != Some(&expected) {
        return Err(NOT_MERGED.to_string());
    }
    Ok(Some(merged))
}

/// A JSON value's text in an adapter file, and the indentation of the line it starts
/// on, which its later lines are written relative to.
struct Piece<'a> {
    text: &'a str,
    indent: &'a str,
}

/// The value of `key` in the object starting at `open` in `text`, as a [`Piece`], and
/// where it starts.
fn piece<'a>(text: &'a str, open: usize, key: &str) -> Option<(Piece<'a>, usize)> {
    members(text, open)
        .into_iter()
        .find(|(name, _, _)| name == key)
        .map(|(_, start, end)| {
            (
                Piece {
                    text: &text[start..end],
                    indent: line_indent(text, start),
                },
                start,
            )
        })
}

/// `text`, valid JSON whose root is an object, with the adapter's `hooks.PreToolUse`
/// entry added at the end of `hooks.PreToolUse`, creating either when it is missing,
/// in the adapter file's own words. Only the inserted text is new; everything around
/// it is kept byte for byte.
fn insert_entry(text: &str, adapter: &str) -> Result<String, String> {
    let own = || "Malefica's own adapter could not be read for merging; report this".to_string();
    let (hooks_piece, hooks_at) =
        piece(adapter, skip_space(adapter, 0), "hooks").ok_or_else(own)?;
    let (list_piece, list_at) = piece(adapter, hooks_at, "PreToolUse").ok_or_else(own)?;
    let entry_at = skip_space(adapter, list_at + 1);
    let entry_piece = Piece {
        text: &adapter[entry_at..skip_value(adapter, entry_at)],
        indent: line_indent(adapter, entry_at),
    };
    let root = skip_space(text, 0);
    let Some((hooks_start, _)) = sole_member(text, root, "hooks")? else {
        return Ok(add_member(text, root, "hooks", &hooks_piece));
    };
    let Some((list_start, list_end)) = sole_member(text, hooks_start, "PreToolUse")? else {
        return Ok(add_member(text, hooks_start, "PreToolUse", &list_piece));
    };
    if text.as_bytes().get(list_start) != Some(&b'[') {
        return Err("its `hooks.PreToolUse` is not a list, so it was not changed".to_string());
    }
    Ok(add_item(text, list_start, list_end, &entry_piece))
}

/// The start and end of the value of `key` in the object starting at `open`, `None`
/// when the object has no such key, or an error when it has the key twice, because
/// then which one a host reads is not certain.
fn sole_member(text: &str, open: usize, key: &str) -> Result<Option<(usize, usize)>, String> {
    let mut found = None;
    for (name, start, end) in members(text, open) {
        if name == key {
            if found.is_some() {
                return Err(format!(
                    "it has `{key}` more than once, so it was not changed"
                ));
            }
            found = Some((start, end));
        }
    }
    Ok(found)
}

/// The members of the object starting at `open`: each key, decoded, with the start
/// and end of its value. `text` is valid JSON, so the scan needs no error handling.
fn members(text: &str, open: usize) -> Vec<(String, usize, usize)> {
    let bytes = text.as_bytes();
    let mut members = Vec::new();
    let mut at = skip_space(text, open + 1);
    while bytes.get(at) == Some(&b'"') {
        let key_end = skip_value(text, at);
        let name: String = serde_json::from_str(&text[at..key_end]).unwrap_or_default();
        let value_start = skip_space(text, skip_space(text, key_end) + 1);
        let value_end = skip_value(text, value_start);
        members.push((name, value_start, value_end));
        at = skip_space(text, value_end);
        if bytes.get(at) == Some(&b',') {
            at = skip_space(text, at + 1);
        }
    }
    members
}

/// The index after the JSON value starting at `at`.
fn skip_value(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    match bytes.get(at) {
        Some(b'"') => {
            let mut i = at + 1;
            while let Some(&byte) = bytes.get(i) {
                match byte {
                    b'\\' => i += 2,
                    b'"' => return i + 1,
                    _ => i += 1,
                }
            }
            i
        }
        Some(b'{' | b'[') => {
            let mut depth = 0_usize;
            let mut i = at;
            while let Some(&byte) = bytes.get(i) {
                match byte {
                    b'"' => {
                        i = skip_value(text, i);
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return i + 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            i
        }
        _ => {
            let rest = &bytes[at..];
            at + rest
                .iter()
                .position(|byte| matches!(byte, b',' | b'}' | b']') || byte.is_ascii_whitespace())
                .unwrap_or(rest.len())
        }
    }
}

/// The index of the first byte at or after `at` that is not JSON whitespace.
fn skip_space(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let mut i = at;
    while bytes
        .get(i)
        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
    {
        i += 1;
    }
    i
}

/// The leading spaces and tabs of the line holding `at`.
fn line_indent(text: &str, at: usize) -> &str {
    let line_start = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let line = &text[line_start..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// `piece`'s text with its later lines moved from its own indentation to `indent`.
fn indented(piece: &Piece<'_>, indent: &str) -> String {
    piece
        .text
        .replace(&format!("\n{}", piece.indent), &format!("\n{indent}"))
}

/// The indentation for a new member or item of the object or list from `open` to
/// `close`: the first one's when it starts a line of its own, else two spaces more than
/// the closing bracket's line.
fn inner_indent(text: &str, open: usize, close: usize) -> String {
    let first = skip_space(text, open + 1);
    if first < close && text[open + 1..first].contains('\n') {
        line_indent(text, first).to_string()
    } else {
        format!("{}  ", line_indent(text, close))
    }
}

/// `text` with `"key": value` added as the last member of the object starting at
/// `open`.
fn add_member(text: &str, open: usize, key: &str, value: &Piece<'_>) -> String {
    let close = skip_value(text, open) - 1;
    let inner = inner_indent(text, open, close);
    let member = format!(
        "{}: {}",
        Value::String(key.to_string()),
        indented(value, &inner)
    );
    insert_last(text, open, close, &member, &inner, line_indent(text, close))
}

/// `text` with `item` added as the last item of the list from `open` to `end`.
fn add_item(text: &str, open: usize, end: usize, item: &Piece<'_>) -> String {
    let close = end - 1;
    let inner = inner_indent(text, open, close);
    let piece = indented(item, &inner);
    insert_last(text, open, close, &piece, &inner, line_indent(text, close))
}

/// `text` with `piece` added after the last member or item of the object or list that
/// opens at `open` and closes at `close`.
fn insert_last(
    text: &str,
    open: usize,
    close: usize,
    piece: &str,
    inner: &str,
    outer: &str,
) -> String {
    let body_end = text[..close]
        .trim_end_matches([' ', '\t', '\n', '\r'])
        .len();
    if body_end == open + 1 {
        // Empty: the piece goes on its own line between the brackets.
        format!(
            "{}\n{inner}{piece}\n{outer}{}",
            &text[..=open],
            &text[close..]
        )
    } else {
        format!(
            "{},\n{inner}{piece}{}",
            &text[..body_end],
            &text[body_end..]
        )
    }
}

/// Whether any string in `value` runs the edit check.
fn runs_check_edit(value: &Value) -> bool {
    match value {
        Value::String(text) => text.contains(CHECK_EDIT),
        Value::Array(items) => items.iter().any(runs_check_edit),
        Value::Object(map) => map.values().any(runs_check_edit),
        _ => false,
    }
}

#[cfg(test)]
#[path = "adapters_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "adapters_prop_tests.rs"]
mod prop_tests;
