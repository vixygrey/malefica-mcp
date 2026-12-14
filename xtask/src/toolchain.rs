//! `rust-toolchain.toml` pins the Rust release Malefica builds with, and Dependabot
//! moves it to each new stable release. `rust-version` in `Cargo.toml` is the oldest
//! Rust Malefica supports, raised only when the code needs a newer release.
//!
//! The two are separate, so this check does not require them to match. It fails when
//! the pin is not an exact release, when `rust-version` is not set, or when
//! `rust-version` is newer than the pinned release, which could not build the code.
use std::path::Path;

use crate::error::{XtaskError, pattern, read};
use crate::finding::{Check, Finding};

/// Checks the pinned channel and the supported `rust-version` against each other.
pub fn check(root: &Path) -> Result<Vec<Finding>, XtaskError> {
    let channel = value(
        &read(&root.join("rust-toolchain.toml"))?,
        &["toolchain", "channel"],
    );
    let oldest = value(
        &read(&root.join("Cargo.toml"))?,
        &["workspace", "package", "rust-version"],
    );
    compare(channel.as_deref(), oldest.as_deref())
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

fn compare(channel: Option<&str>, oldest: Option<&str>) -> Result<Vec<Finding>, XtaskError> {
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
    let Some(oldest) = oldest else {
        return finding(
            "Cargo.toml",
            "`workspace.package.rust-version` is not set".to_string(),
            "set it to the oldest Rust release Malefica supports, such as \"1.100\"",
        );
    };
    let exact = pattern(r"^(\d+)\.(\d+)\.\d+$")?;
    let Some(pinned) = exact.captures(channel) else {
        return finding(
            "rust-toolchain.toml",
            format!("the channel `{channel}` is not an exact release"),
            "pin the toolchain to an exact release such as \"1.100.1\"",
        );
    };
    let version = pattern(r"^(\d+)\.(\d+)(?:\.\d+)?$")?;
    let Some(supported) = version.captures(oldest) else {
        return finding(
            "Cargo.toml",
            format!("`rust-version` is `{oldest}`, which is not a release number"),
            "set it to a release such as \"1.100\"",
        );
    };
    let parse = |caps: &regex::Captures<'_>| -> Option<(u64, u64)> {
        Some((caps[1].parse().ok()?, caps[2].parse().ok()?))
    };
    let (Some(pinned), Some(supported)) = (parse(&pinned), parse(&supported)) else {
        return finding(
            "Cargo.toml",
            format!("`rust-version` `{oldest}` or the channel `{channel}` is out of range"),
            "use release numbers such as \"1.100\" and \"1.100.1\"",
        );
    };
    if supported > pinned {
        return finding(
            "Cargo.toml",
            format!(
                "`rust-version` is `{oldest}`, newer than the pinned toolchain `{channel}`, \
                 which therefore cannot build the code"
            ),
            "raise the pin in rust-toolchain.toml, or lower `rust-version` to a release the code builds with",
        );
    }
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problems(channel: Option<&str>, oldest: Option<&str>) -> Vec<String> {
        compare(channel, oldest)
            .unwrap()
            .into_iter()
            .map(|f| f.problem)
            .collect()
    }

    #[test]
    fn a_pin_at_or_above_the_oldest_supported_release_passes() {
        for (channel, oldest) in [
            ("1.100.1", "1.100"),
            ("1.101.0", "1.100"),
            ("1.110.2", "1.85"),
            ("2.0.0", "1.100"),
            ("1.100.1", "1.100.0"),
        ] {
            assert!(
                problems(Some(channel), Some(oldest)).is_empty(),
                "{channel} {oldest}"
            );
        }
    }

    #[test]
    fn an_oldest_release_newer_than_the_pin_is_reported() {
        for (channel, oldest) in [
            ("1.100.1", "1.101"),
            ("1.99.0", "1.100"),
            ("1.100.1", "2.0"),
        ] {
            let found = problems(Some(channel), Some(oldest));
            assert_eq!(found.len(), 1, "{channel} {oldest}");
            assert!(found[0].contains("cannot build"), "{}", found[0]);
        }
    }

    #[test]
    fn an_oldest_release_that_is_not_a_number_is_reported() {
        for oldest in [
            "stable",
            "1",
            "1.x",
            "1.100.1.1",
            "99999999999999999999999.1",
        ] {
            assert_eq!(problems(Some("1.100.1"), Some(oldest)).len(), 1, "{oldest}");
        }
        assert_eq!(
            problems(Some("99999999999999999999999.0.1"), Some("1.100")).len(),
            1
        );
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
    fn the_repository_pin_can_build_its_oldest_supported_release() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        assert!(check(root).unwrap().is_empty());
    }
}
