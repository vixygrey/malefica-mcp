//! The pinned toolchain is also the minimum supported Rust version (MSRV).
//!
//! Dependabot updates `channel` in `rust-toolchain.toml` and cannot update
//! `rust-version` in `Cargo.toml`, so this check fails when the two drift.

use std::path::Path;

use crate::error::{XtaskError, pattern, read};
use crate::finding::{Check, Finding};

/// Checks that `rust-version` is the major and minor version of the pinned channel.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let channel = value(
        &read(&root.join("rust-toolchain.toml"))?,
        &["toolchain", "channel"],
    );
    let msrv = value(
        &read(&root.join("Cargo.toml"))?,
        &["workspace", "package", "rust-version"],
    );
    compare(channel.as_deref(), msrv.as_deref())
}

/// The string at `keys` in a TOML document, or `None` if it is absent.
fn value(text: &str, keys: &[&str]) -> Option<String> {
    let table: toml::Table = text.parse().ok()?;
    let mut current = table.get(*keys.first()?)?;
    for key in &keys[1..] {
        current = current.get(*key)?;
    }
    current.as_str().map(str::to_string)
}

fn compare(channel: Option<&str>, msrv: Option<&str>) -> Result<Vec<Finding>, XtaskError> {
    let finding = |location: &str, problem: String, fix: &str| {
        Ok(vec![Finding::new(Check::Toolchain, location, problem, fix)])
    };
    let Some(channel) = channel else {
        return finding(
            "rust-toolchain.toml",
            "`toolchain.channel` is not set".to_string(),
            "pin the toolchain to an exact release such as \"1.100.1\"",
        );
    };
    let Some(msrv) = msrv else {
        return finding(
            "Cargo.toml",
            "`workspace.package.rust-version` is not set".to_string(),
            "set it to the major and minor version of the pinned toolchain",
        );
    };
    let exact = pattern(r"^(\d+\.\d+)\.\d+$")?;
    let Some(caps) = exact.captures(channel) else {
        return finding(
            "rust-toolchain.toml",
            format!("the channel `{channel}` is not an exact release"),
            "pin the toolchain to an exact release such as \"1.100.1\"",
        );
    };
    if &caps[1] != msrv {
        return finding(
            "Cargo.toml",
            format!(
                "`rust-version` is `{msrv}`, but the pinned toolchain is `{channel}`, \
                 and the toolchain is the MSRV"
            ),
            &format!("set `workspace.package.rust-version` to \"{}\"", &caps[1]),
        );
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(channel: Option<&str>, msrv: Option<&str>) -> Vec<String> {
        compare(channel, msrv)
            .unwrap()
            .into_iter()
            .map(|f| f.problem)
            .collect()
    }

    #[test]
    fn matching_versions_pass() {
        assert!(problems(Some("1.100.1"), Some("1.100")).is_empty());
    }

    #[test]
    fn a_different_minor_version_is_reported() {
        let found = problems(Some("1.101.0"), Some("1.100"));
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("MSRV"));
    }

    #[test]
    fn channels_that_are_not_exact_are_reported() {
        for channel in ["stable", "1.100", "nightly-2026-12-01", "1.100.1-beta"] {
            assert_eq!(problems(Some(channel), Some("1.100")).len(), 1, "{channel}");
        }
    }

    #[test]
    fn missing_values_are_reported() {
        assert_eq!(problems(None, Some("1.100")).len(), 1);
        assert_eq!(problems(Some("1.100.1"), None).len(), 1);
    }

    #[test]
    fn values_are_read_from_nested_tables() {
        let text = "[workspace.package]\nrust-version = \"1.100\"\n";
        assert_eq!(
            value(text, &["workspace", "package", "rust-version"]).as_deref(),
            Some("1.100")
        );
        assert_eq!(value(text, &["workspace", "missing"]), None);
        assert_eq!(value("not toml [", &["a"]), None);
    }

    #[test]
    fn the_repository_toolchain_matches_its_msrv() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert!(check(root).unwrap().is_empty());
    }
}
