//! Relative links between Markdown files: the target must exist, and a `#fragment` must
//! name a heading in the target. External links are not checked, so the check never
//! depends on the network.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::error::{XtaskError, pattern, read};
use crate::finding::{Check, Finding};

/// Directories that never hold documentation.
const SKIPPED_DIRS: &[&str] = &[".git", "target", "node_modules"];

/// Checks every Markdown file under `root`.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let mut files = Vec::new();
    collect_markdown(root, &mut files)?;
    files.sort();
    let mut findings = Vec::new();
    for file in &files {
        let text = read(file)?;
        for link in links_in(&text)? {
            check_link(root, file, &link, &mut findings)?;
        }
    }
    Ok(findings)
}

fn collect_markdown(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), XtaskError> {
    let entries = std::fs::read_dir(dir).map_err(|source| XtaskError::Read {
        path: dir.to_path_buf(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| XtaskError::Read {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if !SKIPPED_DIRS.iter().any(|skip| name == *skip) {
                collect_markdown(&path, files)?;
            }
        } else if path.extension().is_some_and(|ext| ext == "md") {
            files.push(path);
        }
    }
    Ok(())
}

/// A link found in a document, with its 1-based line number.
#[derive(Debug, PartialEq, Eq)]
pub struct Link {
    pub target: String,
    pub line: usize,
}

/// Inline links outside code blocks and code spans.
pub fn links_in(text: &str) -> Result<Vec<Link>, XtaskError> {
    let link = pattern(r#"\]\(([^)\s]+)(?:\s+"[^"]*")?\)"#)?;
    let code_span = pattern(r"`[^`]*`")?;
    let mut links = Vec::new();
    let mut fence: Option<&str> = None;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m));
        match (fence, marker) {
            (None, Some(m)) => {
                fence = Some(m);
                continue;
            }
            (Some(open), Some(m)) if open == m => {
                fence = None;
                continue;
            }
            (Some(_), _) => continue,
            (None, None) => {}
        }
        let without_code = code_span.replace_all(line, "");
        for caps in link.captures_iter(&without_code) {
            links.push(Link {
                target: caps[1].to_string(),
                line: index + 1,
            });
        }
    }
    Ok(links)
}

fn check_link(
    root: &Path,
    file: &Path,
    link: &Link,
    findings: &mut Vec<Finding>,
) -> Result<(), XtaskError> {
    let target = link.target.as_str();
    if target.contains("://") || target.starts_with("mailto:") {
        return Ok(());
    }
    let location = format!(
        "{}:{}",
        file.strip_prefix(root).unwrap_or(file).display(),
        link.line
    );
    let (path_part, fragment) = match target.split_once('#') {
        Some((path, fragment)) => (path, Some(fragment)),
        None => (target, None),
    };
    let resolved = if path_part.is_empty() {
        file.to_path_buf()
    } else {
        file.parent().unwrap_or(root).join(path_part)
    };
    if !resolved.exists() {
        findings.push(Finding::new(
            Check::Links,
            location,
            format!("link to `{target}`, which does not exist"),
            "fix the path, or remove the link",
        ));
        return Ok(());
    }
    if let Some(fragment) = fragment {
        let is_markdown = resolved.extension().is_some_and(|ext| ext == "md");
        if is_markdown && !heading_anchors(&read(&resolved)?)?.contains(fragment) {
            findings.push(Finding::new(
                Check::Links,
                location,
                format!(
                    "link to `{target}`, but no heading in that file has the anchor `#{fragment}`"
                ),
                "link to an existing heading's anchor, or update the heading",
            ));
        }
    }
    Ok(())
}

/// The anchors GitHub generates for a document's headings.
pub fn heading_anchors(text: &str) -> Result<BTreeSet<String>, XtaskError> {
    let heading = pattern(r"^#{1,6}\s+(.*?)\s*#*\s*$")?;
    let link = pattern(r"\[([^\]]*)\]\([^)]*\)")?;
    let mut anchors = BTreeSet::new();
    let mut fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let Some(caps) = heading.captures(line) else {
            continue;
        };
        let text = link.replace_all(&caps[1], "$1");
        let base = slug(&text);
        let mut candidate = base.clone();
        let mut suffix = 1;
        while anchors.contains(&candidate) {
            candidate = format!("{base}-{suffix}");
            suffix += 1;
        }
        anchors.insert(candidate);
    }
    Ok(anchors)
}

/// GitHub's heading slug: lowercase, keep letters, digits, `-`, and `_`, turn spaces into `-`.
fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_in_code_are_ignored() {
        let text = "[a](one.md) `[b](two.md)`\n```\n[c](three.md)\n```\n[d](four.md#x \"title\")\n";
        let targets: Vec<String> = links_in(text)
            .unwrap()
            .into_iter()
            .map(|l| l.target)
            .collect();
        assert_eq!(targets, ["one.md", "four.md#x"]);
    }

    #[test]
    fn anchors_follow_github_rules() {
        let text = "# The Model Register\n## 7. The model register\n## `hexward scry` (M4)\n## Dup\n## Dup\n## See [ADR-0001](x.md)\n";
        let anchors = heading_anchors(text).unwrap();
        for expected in [
            "the-model-register",
            "7-the-model-register",
            "hexward-scry-m4",
            "dup",
            "dup-1",
            "see-adr-0001",
        ] {
            assert!(
                anchors.contains(expected),
                "missing {expected} in {anchors:?}"
            );
        }
    }

    #[test]
    fn broken_links_and_anchors_are_reported() {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path();
        std::fs::write(dir.join("a.md"), "# Title\n[ok](b.md#heading) [bad](missing.md) [anchor](b.md#nope) [web](https://example.com) [self](#title)\n").unwrap();
        std::fs::write(dir.join("b.md"), "## Heading\n").unwrap();
        let findings = check(dir).unwrap();
        let problems: Vec<&str> = findings.iter().map(|f| f.problem.as_str()).collect();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("missing.md"));
        assert!(problems[1].contains("#nope"));
    }
}
