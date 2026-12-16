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

/// The language toolchains `[toolchains]` may pin.
pub const TOOLCHAINS: &[&str] = &["go", "rust-nightly"];

/// One language toolchain pinned to an exact version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toolchain {
    pub name: String,
    pub version: String,
}

/// Reads the `[toolchains]` pins from `xtask/tools.toml`.
pub fn toolchains(root: &Path) -> Result<Vec<Toolchain>, XtaskError> {
    let path = pins_path(root);
    parse_toolchains(&read(&path)?, &path)
}

/// Parses the `[toolchains]` table of `tools.toml`, which may be absent. Names
/// must be ones Malefica knows how to check, and versions must be exact.
pub fn parse_toolchains(text: &str, path: &Path) -> Result<Vec<Toolchain>, XtaskError> {
    let invalid = |reason: String| XtaskError::ToolPins {
        path: path.to_path_buf(),
        reason,
    };
    let table: toml::Table = text
        .parse()
        .map_err(|error: toml::de::Error| invalid(error.to_string()))?;
    let Some(value) = table.get("toolchains") else {
        return Ok(Vec::new());
    };
    let toolchains = value
        .as_table()
        .ok_or_else(|| invalid("[toolchains] is not a table".to_string()))?;
    let release = pattern(r"^\d+\.\d+\.\d+$")?;
    let date = pattern(r"^\d{4}-\d{2}-\d{2}$")?;
    let mut pins = Vec::new();
    for (name, value) in toolchains {
        if !TOOLCHAINS.contains(&name.as_str()) {
            return Err(invalid(format!(
                "`{name}` is not a toolchain xtask can check; the known ones are {}",
                TOOLCHAINS.join(", ")
            )));
        }
        let version = value
            .as_str()
            .ok_or_else(|| invalid(format!("the version of `{name}` is not a string")))?;
        // A nightly is named by its date; every other toolchain by its release.
        if name == "rust-nightly" {
            if !date.is_match(version) || version.parse::<jiff::civil::Date>().is_err() {
                return Err(invalid(format!(
                    "`{name}` is pinned to `{version}`, which is not a date like 2026-12-08"
                )));
            }
        } else if !release.is_match(version) {
            return Err(invalid(format!(
                "`{name}` is pinned to `{version}`, which is not an exact version like 1.2.3"
            )));
        }
        pins.push(Toolchain {
            name: name.clone(),
            version: version.to_string(),
        });
    }
    Ok(pins)
}

/// The pinned version of the toolchain `name`, for CI to install.
pub fn toolchain_version(root: &Path, name: &str) -> Result<String, XtaskError> {
    toolchains(root)?
        .into_iter()
        .find(|toolchain| toolchain.name == name)
        .map(|toolchain| toolchain.version)
        .ok_or_else(|| XtaskError::ToolPins {
            path: pins_path(root),
            reason: format!("[toolchains] does not pin `{name}`"),
        })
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

/// Where `install` puts the pinned tools, relative to the repository root.
/// They live under `target/` so they never replace a tool the developer
/// installed globally, and `cargo clean` removes them.
pub fn install_root(root: &Path) -> PathBuf {
    root.join("target").join("xtask-tools")
}

/// The Cargo that is running xtask, so every step uses the pinned toolchain.
pub fn cargo() -> Command {
    Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
}

/// A command that runs the copy of `name` that `install` put under
/// `target/xtask-tools`, never one found on `PATH`.
///
/// Tools named `cargo-<sub>` are Cargo subcommands. They are run by path with
/// `<sub>` as the first argument, which is how Cargo itself calls them, so a
/// global copy in `~/.cargo/bin` cannot be picked instead.
/// Tools whose binary is not named after their crate.
const BINARIES: &[(&str, &str)] = &[("jj-cli", "jj")];

/// The binary a pinned crate installs.
pub fn binary(name: &str) -> &str {
    BINARIES
        .iter()
        .find(|(crate_name, _)| *crate_name == name)
        .map_or(name, |(_, binary)| binary)
}

/// Where a pinned tool's binary is installed.
pub fn binary_path(root: &Path, name: &str) -> PathBuf {
    install_root(root).join("bin").join(binary(name))
}

fn command(root: &Path, name: &str) -> Command {
    let mut command = Command::new(binary_path(root, name));
    if let Some(subcommand) = name.strip_prefix("cargo-") {
        command.arg(subcommand);
    }
    command
}

/// The version in the output of `<tool> --version`, which every pinned tool
/// prints as `<name> <version>`.
pub fn parse_version_output(name: &str, output: &str) -> Option<String> {
    let mut words = output.split_whitespace();
    (words.next()? == name).then(|| words.next().map(str::to_string))?
}

/// The installed version of `name`, or `None` if it is missing or prints
/// something unexpected.
fn installed_version(root: &Path, name: &str) -> Option<String> {
    let output = command(root, name).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_version_output(binary(name), &String::from_utf8_lossy(&output.stdout))
}

/// The pin for `name`.
fn pin(root: &Path, name: &str) -> Result<Tool, XtaskError> {
    pins(root)?
        .into_iter()
        .find(|tool| tool.name == name)
        .ok_or_else(|| XtaskError::ToolPins {
            path: pins_path(root),
            reason: format!("`{name}` is not pinned"),
        })
}

/// A command for `name`, after checking that the installed copy is the version
/// `tools.toml` pins, so a check never runs with a different tool than CI does.
pub fn require(root: &Path, name: &str) -> Result<Command, XtaskError> {
    let pinned = pin(root, name)?.version;
    match installed_version(root, name) {
        Some(installed) if installed == pinned => Ok(command(root, name)),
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
/// is empty, that are missing or at a different version. They go under
/// `target/xtask-tools`, and `cargo install` replaces a copy at another version.
pub fn install(root: &Path, only: &[&str]) -> Result<(), XtaskError> {
    let selected = match only {
        [] => pins(root)?,
        names => names
            .iter()
            .map(|name| pin(root, name))
            .collect::<Result<_, _>>()?,
    };
    let install_root = install_root(root);
    for tool in selected {
        if installed_version(root, &tool.name).as_deref() == Some(tool.version.as_str()) {
            println!("{} {} is already installed", tool.name, tool.version);
            continue;
        }
        println!(
            "installing {} {} into target/xtask-tools; this builds it from source",
            tool.name, tool.version
        );
        // `--quiet` drops Cargo's advice to add the install root to PATH,
        // which does not apply: xtask runs these copies by path.
        let mut install = cargo();
        install
            .args(["install", "--quiet", "--locked", "--root"])
            .arg(&install_root)
            .args(["--version", &tool.version, &tool.name]);
        crate::steps::run(
            &format!(
                "cargo install --quiet --locked --root target/xtask-tools --version {} {}",
                tool.version, tool.name
            ),
            &mut install,
        )?;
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
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(installed_version(dir.path(), "rumdl"), None);
    }

    #[test]
    fn a_missing_tool_is_reported_with_its_pin() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("xtask")).unwrap();
        std::fs::write(
            dir.path().join("xtask/tools.toml"),
            "[tools]\nrumdl = \"0.3.11\"\n",
        )
        .unwrap();
        let error = require(dir.path(), "rumdl").unwrap_err();
        assert!(matches!(error, XtaskError::ToolMissing { .. }), "{error}");
        let error = require(dir.path(), "cargo-deny").unwrap_err();
        assert!(matches!(error, XtaskError::ToolPins { .. }), "{error}");
    }

    #[test]
    fn cargo_subcommands_are_run_by_path_with_their_subcommand() {
        let root = Path::new("/repo");
        let deny = command(root, "cargo-deny");
        assert_eq!(
            deny.get_program(),
            Path::new("/repo/target/xtask-tools/bin/cargo-deny")
        );
        assert_eq!(deny.get_args().collect::<Vec<_>>(), ["deny"]);
        let rumdl = command(root, "rumdl");
        assert_eq!(rumdl.get_args().count(), 0);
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

    #[test]
    fn toolchain_pins_are_read_and_checked() {
        let path = Path::new("tools.toml");
        let pins = parse_toolchains("[tools]\n[toolchains]\ngo = \"1.27.5\"\n", path).unwrap();
        assert_eq!(
            pins,
            [Toolchain {
                name: "go".to_string(),
                version: "1.27.5".to_string()
            }]
        );
        assert!(parse_toolchains("[tools]\n", path).unwrap().is_empty());
        for (text, reason) in [
            (
                "[toolchains]\nnode = \"22.0.0\"\n",
                "not a toolchain xtask can check",
            ),
            ("[toolchains]\ngo = \"1.27\"\n", "not an exact version"),
            ("[toolchains]\ngo = 1\n", "is not a string"),
            ("[toolchains]\nrust-nightly = \"1.102.0\"\n", "not a date"),
            (
                "[toolchains]\nrust-nightly = \"2026-02-30\"\n",
                "not a date",
            ),
            ("toolchains = 1\n", "is not a table"),
            ("[toolchains\n", "invalid tool pins"),
        ] {
            let error = parse_toolchains(text, path).unwrap_err().to_string();
            assert!(error.contains(reason), "{text}: {error}");
        }
    }

    #[test]
    fn the_repository_pins_go_and_a_nightly() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let version = toolchain_version(root, "go").unwrap();
        assert!(pattern(r"^\d+\.\d+\.\d+$").unwrap().is_match(&version));
        assert!(toolchain_version(root, "node").is_err());
        let nightly = toolchain_version(root, "rust-nightly").unwrap();
        assert!(nightly.parse::<jiff::civil::Date>().is_ok(), "{nightly}");
    }

    #[test]
    fn a_crate_names_its_binary() {
        assert_eq!(binary("jj-cli"), "jj");
        assert_eq!(binary("rumdl"), "rumdl");
        assert!(binary_path(Path::new("/r"), "jj-cli").ends_with("target/xtask-tools/bin/jj"));
    }
}
