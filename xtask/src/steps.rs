//! Runs one external command as a step, failing with what to do next.

use std::process::Command;

use crate::error::XtaskError;

/// Runs `command`, showing its output, and fails unless it exits with status 0.
/// `label` is how the command is shown to the person reading the failure.
pub fn run(label: &str, command: &mut Command) -> Result<(), XtaskError> {
    let status = command.status().map_err(|source| XtaskError::Spawn {
        command: label.to_string(),
        source,
    })?;
    if status.success() {
        Ok(())
    } else {
        Err(XtaskError::CommandFailed {
            command: label.to_string(),
            status: status.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::cargo;

    #[test]
    fn a_successful_command_passes() {
        run("cargo --version", cargo().arg("--version")).unwrap();
    }

    #[test]
    fn a_failing_command_is_an_error_naming_it() {
        let error = run(
            "cargo malefica-no-such-subcommand",
            cargo().arg("malefica-no-such-subcommand"),
        )
        .unwrap_err();
        assert!(matches!(error, XtaskError::CommandFailed { .. }));
        assert!(
            error
                .to_string()
                .contains("cargo malefica-no-such-subcommand")
        );
    }

    #[test]
    fn a_missing_program_is_an_error_naming_it() {
        let error = run("missing", &mut Command::new("malefica-no-such-program")).unwrap_err();
        assert!(matches!(error, XtaskError::Spawn { .. }));
    }
}
