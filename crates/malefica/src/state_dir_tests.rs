//! Tests for finding and writing the user state directory.
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;

use tempfile::tempdir;

use super::*;

fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let map: HashMap<String, OsString> = pairs
        .iter()
        .map(|(name, value)| ((*name).to_string(), OsString::from(value)))
        .collect();
    move |name| map.get(name).cloned()
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn macos_uses_application_support_and_ignores_xdg() {
    let found = StateDir::locate_for(
        Platform::MacOs,
        env(&[("HOME", "/Users/a"), ("XDG_STATE_HOME", "/elsewhere")]),
    )
    .unwrap();
    assert_eq!(
        found.path(),
        Path::new("/Users/a/Library/Application Support/malefica")
    );
}

#[test]
fn xdg_prefers_an_absolute_state_home() {
    let found = StateDir::locate_for(
        Platform::Xdg,
        env(&[("HOME", "/home/a"), ("XDG_STATE_HOME", "/state")]),
    )
    .unwrap();
    assert_eq!(found.path(), Path::new("/state/malefica"));
}

#[test]
fn xdg_falls_back_to_local_state_when_state_home_is_unset_or_relative() {
    for pairs in [
        &[("HOME", "/home/a")][..],
        &[("HOME", "/home/a"), ("XDG_STATE_HOME", "relative/state")][..],
        &[("HOME", "/home/a"), ("XDG_STATE_HOME", "")][..],
    ] {
        let found = StateDir::locate_for(Platform::Xdg, env(pairs)).unwrap();
        assert_eq!(found.path(), Path::new("/home/a/.local/state/malefica"));
    }
}

#[test]
fn a_missing_or_relative_home_is_an_error() {
    for platform in [Platform::MacOs, Platform::Xdg] {
        for pairs in [&[][..], &[("HOME", "home/a")][..]] {
            assert!(matches!(
                StateDir::locate_for(platform, env(pairs)),
                Err(StateDirError::NoHome)
            ));
        }
    }
    assert!(StateDir::locate_for(Platform::Xdg, env(&[("XDG_STATE_HOME", "/state")])).is_ok());
}

#[test]
fn the_current_platform_is_located_from_the_process_environment() {
    let expected = if cfg!(target_os = "macos") {
        Platform::MacOs
    } else {
        Platform::Xdg
    };
    assert_eq!(Platform::current(), expected);
    if std::env::var_os("HOME").is_some_and(|home| Path::new(&home).is_absolute()) {
        assert!(StateDir::locate().unwrap().path().ends_with(APP_DIR));
    }
}

#[test]
fn files_are_written_atomically_and_privately() {
    let home = tempdir().unwrap();
    let state = StateDir::at(home.path().join("malefica"));
    let relative = Path::new("heads/chain.json");
    assert_eq!(state.read(relative).unwrap(), None);
    state.write_atomic(relative, b"first").unwrap();
    state.write_atomic(relative, b"second").unwrap();
    assert_eq!(state.read(relative).unwrap(), Some(b"second".to_vec()));
    let heads = home.path().join("malefica/heads");
    assert_eq!(mode(&heads), 0o700);
    assert_eq!(mode(&home.path().join("malefica")), 0o700);
    assert_eq!(mode(&heads.join("chain.json")), 0o600);
    let names: Vec<_> = fs::read_dir(&heads)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, [OsString::from("chain.json")]);
}

#[test]
fn paths_outside_the_state_directory_are_refused() {
    let home = tempdir().unwrap();
    let state = StateDir::at(home.path().join("malefica"));
    for relative in ["", "../escape", "/etc/passwd", "a/../b", "./a"] {
        let relative = Path::new(relative);
        assert!(matches!(
            state.write_atomic(relative, b"x"),
            Err(StateDirError::InvalidPath { .. })
        ));
        assert!(matches!(
            state.read(relative),
            Err(StateDirError::InvalidPath { .. })
        ));
    }
    assert!(!home.path().join("escape").exists());
}

#[test]
fn a_failed_replacement_leaves_no_temporary_file() {
    let home = tempdir().unwrap();
    let state = StateDir::at(home.path().join("malefica"));
    let target = home.path().join("malefica/heads/chain.json");
    fs::create_dir_all(target.join("inner")).unwrap();
    assert!(matches!(
        state.write_atomic(Path::new("heads/chain.json"), b"x"),
        Err(StateDirError::Io {
            operation: "replace",
            ..
        })
    ));
    let names: Vec<_> = fs::read_dir(home.path().join("malefica/heads"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, [OsString::from("chain.json")]);
}

#[test]
fn unreadable_and_unwritable_places_are_io_errors() {
    let home = tempdir().unwrap();
    fs::write(home.path().join("file"), "x").unwrap();
    let state = StateDir::at(home.path().join("file"));
    assert!(matches!(
        state.write_atomic(Path::new("heads/chain.json"), b"x"),
        Err(StateDirError::Io {
            operation: "create",
            ..
        })
    ));
    assert!(matches!(
        state.read(Path::new("heads")),
        Err(StateDirError::Io {
            operation: "read",
            ..
        })
    ));
}

#[test]
fn every_error_says_what_to_do() {
    for error in [
        StateDirError::NoHome,
        StateDirError::InvalidPath {
            path: PathBuf::from("x"),
        },
        StateDirError::Io {
            operation: "read",
            path: PathBuf::from("x"),
            source: io::Error::other("denied"),
        },
    ] {
        assert!(error.to_string().contains("; "), "{error}");
    }
}
