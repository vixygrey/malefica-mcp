//! The command-line tools that checks and CI run, pinned in `xtask/tools.toml`.
//!
//! That file is the only place a tool version is written. This module reads it,
//! installs the pinned versions, and reports which version is installed.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{XtaskError, pattern, read};

/// One tool pinned to an exact version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub version: String,
}

/// Where the pins live, relative to the repository root.
pub fn pins_path(root: &Path) -> PathBuf {
    root.join("xtask").join("tools.toml")
}

/// Reads the pins from `xtask/tools.toml`.
pub fn pins(root: &Path) -> Result<Vec<Tool>, XtaskError> {
    let path = pins_path(root);
    parse_pins(&read(&path)?, &path)
}

/// Parses the text of `tools.toml`. Names must be crate names and versions
/// must be exact, so a pin can never be a range or a flag.
pub fn parse_pins(text: &str, path: &Path) -> Result<Vec<Tool>, XtaskError> {
    let invalid = |reason: String| XtaskError::ToolPins {
        path: path.to_path_buf(),
        reason,
    };
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| invalid(error.to_string()))?;
    let tools = table
        .get("tools")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| invalid("there is no [tools] table".to_string()))?;
    let name_pattern = pattern(r"^[a-z][a-z0-9_-]*$")?;
    let version_pattern = pattern(r"^\d+\.\d+\.\d+$")?;
    let mut pins = Vec::new();
    for (name, value) in tools {
        let version = value
            .as_str()
            .ok_or_else(|| invalid(format!("the version of `{name}` is not a string")))?;
        if !name_pattern.is_match(name) {
            return Err(invalid(format!("`{name}` is not a crate name")));
        }
        if !version_pattern.is_match(version) {
            return Err(invalid(format!(
                "`{name}` is pinned to `{version}`, which is not an exact version like 1.2.3"
            )));
        }
        pins.push(Tool {
            name: name.clone(),
            version: version.to_string(),
        });
    }
    Ok(pins)
}

/// The version in the output of `<tool> --version`, which every pinned tool
/// prints as `<name> <version>`.
pub fn parse_version_output(name: &str, output: &str) -> Option<String> {
    let mut words = output.split_whitespace();
    (words.next()? == name).then(|| words.next().map(str::to_string))?
}

/// The installed version of `name`, or `None` if it is missing or prints
/// something unexpected.
///
/// Tools named `cargo-<sub>` are Cargo subcommands and are run as
/// `cargo <sub> --version`, which prints `cargo-<sub> <version>`.
pub fn installed_version(name: &str) -> Option<String> {
    let mut command = match name.strip_prefix("cargo-") {
        Some(subcommand) => {
            let mut command = Command::new("cargo");
            command.arg(subcommand);
            command
        }
        None => Command::new(name),
    };
    let output = command.arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_version_output(name, &String::from_utf8_lossy(&output.stdout))
}

/// Fails unless `name` is installed at the version `tools.toml` pins, so a check
/// never runs with a different tool than CI does.
pub fn require(root: &Path, name: &str) -> Result<(), XtaskError> {
    let pinned = pins(root)?
        .into_iter()
        .find(|tool| tool.name == name)
        .ok_or_else(|| XtaskError::ToolPins {
            path: pins_path(root),
            reason: format!("`{name}` is not pinned"),
        })?
        .version;
    match installed_version(name) {
        Some(installed) if installed == pinned => Ok(()),
        Some(installed) => Err(XtaskError::ToolVersion {
            tool: name.to_string(),
            installed,
            pinned,
        }),
        None => Err(XtaskError::ToolMissing {
            tool: name.to_string(),
            pinned,
        }),
    }
}

/// Installs the pinned tools named in `only`, or every pinned tool when `only`
/// is empty, that are missing or at a different version.
pub fn install(root: &Path, only: &[&str]) -> Result<(), XtaskError> {
    let pins = pins(root)?;
    if let Some(unknown) = only
        .iter()
        .find(|name| !pins.iter().any(|tool| tool.name == **name))
    {
        return Err(XtaskError::ToolPins {
            path: pins_path(root),
            reason: format!("`{unknown}` is not pinned"),
        });
    }
    for tool in pins {
        if !only.is_empty() && !only.contains(&tool.name.as_str()) {
            continue;
        }
        if installed_version(&tool.name).as_deref() == Some(tool.version.as_str()) {
            println!("{} {} is already installed", tool.name, tool.version);
            continue;
        }
        println!("installing {} {}", tool.name, tool.version);
        // `--force` replaces a binary at another version, including one that
        // was not installed by `cargo install`.
        let command = format!(
            "cargo install --locked --force --version {} {}",
            tool.version, tool.name
        );
        let status = Command::new("cargo")
            .args([
                "install",
                "--locked",
                "--force",
                "--version",
                &tool.version,
                &tool.name,
            ])
            .status()
            .map_err(|source| XtaskError::Spawn {
                command: command.clone(),
                source,
            })?;
        if !status.success() {
            return Err(XtaskError::CommandFailed {
                command,
                status: status.to_string(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Vec<Tool>, XtaskError> {
        parse_pins(text, Path::new("tools.toml"))
    }

    #[test]
    fn exact_pins_are_read_in_order() {
        let tools = parse("[tools]\nalpha = \"1.2.3\"\nbeta-tool = \"0.10.0\"\n").unwrap();
        assert_eq!(
            tools,
            [
                Tool {
                    name: "alpha".into(),
                    version: "1.2.3".into()
                },
                Tool {
                    name: "beta-tool".into(),
                    version: "0.10.0".into()
                },
            ]
        );
    }

    #[test]
    fn ranges_and_prereleases_are_rejected() {
        for version in ["^1.2.3", "1.2", "1.2.3-rc.1", "latest", ""] {
            let error = parse(&format!("[tools]\nalpha = \"{version}\"\n")).unwrap_err();
            assert!(matches!(error, XtaskError::ToolPins { .. }), "{version}");
        }
    }

    #[test]
    fn malformed_files_are_rejected() {
        for text in [
            "",
            "[tools]\nalpha = 1\n",
            "[tools]\n\"--git\" = \"1.2.3\"\n",
            "[tools\n",
        ] {
            let error = parse(text).unwrap_err();
            assert!(matches!(error, XtaskError::ToolPins { .. }), "{text:?}");
        }
    }

    #[test]
    fn version_output_names_the_tool_then_the_version() {
        assert_eq!(
            parse_version_output("rumdl", "rumdl 0.3.11\n").as_deref(),
            Some("0.3.11")
        );
        assert_eq!(parse_version_output("rumdl", "other 0.3.11"), None);
        assert_eq!(parse_version_output("rumdl", "rumdl"), None);
        assert_eq!(parse_version_output("rumdl", ""), None);
    }

    #[test]
    fn a_missing_tool_has_no_version() {
        assert_eq!(installed_version("malefica-no-such-tool"), None);
    }

    #[test]
    fn installing_an_unpinned_tool_is_an_error() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let error = install(root, &["malefica-no-such-tool"]).unwrap_err();
        assert!(matches!(error, XtaskError::ToolPins { .. }));
    }

    #[test]
    fn the_repository_pins_are_valid() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let names: Vec<String> = pins(root).unwrap().into_iter().map(|t| t.name).collect();
        assert!(names.contains(&"rumdl".to_string()), "{names:?}");
    }
}
