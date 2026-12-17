//! The command line in read-only mode, as a program: a command that changes a device is refused before any device is
//! opened, with the settings of PeriHub read from a folder of this test only (never the user's own, never a device).
//! Only commands that are refused are run here: the others would open the devices of whoever runs the tests.
#![cfg(target_os = "linux")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder that stands for `~/.config`, with PeriHub's `config.json` in it.
fn config_home(name: &str, config_json: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("perihub-cli-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("perihub")).unwrap();
    std::fs::write(home.join("perihub").join("config.json"), config_json).unwrap();
    home
}

fn cli(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_perihub-cli"))
        .args(args)
        .env("XDG_CONFIG_HOME", home)
        .env("HOME", home)
        .output()
        .expect("the command line tool did not start")
}

/// Every command of the usage that changes a device.
const CHANGES: &[&[&str]] = &[
    &["keyboard", "brightness", "8"],
    &["keyboard", "light", "{}", "5"],
    &["keyboard", "remap", "0", "04", "{}"],
    &["keyboard", "reset-keymap"],
    &["keyboard", "restore", "1700000000-backup"],
    &["mouse", "preview-dpi", "800"],
    &["mouse", "preview-led", "0", "{}"],
    &["mouse", "profile", "2"],
    &["mouse", "dpi-level", "1"],
    &["mouse", "save-profile", "1", "{}"],
    &["mouse", "factory", "1"],
    &["mouse", "restore", "1700000000-backup"],
];

fn assert_all_refused(home: &Path) {
    for args in CHANGES {
        let output = cli(home, args);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(stderr.contains("error: Read-only mode is on"), "{args:?}: {stderr}");
        assert!(output.stdout.is_empty(), "{args:?}: nothing is printed for a command that was refused");
    }
}

#[test]
fn a_command_that_changes_a_device_is_refused_when_the_settings_say_read_only() {
    let home = config_home("on", r#"{"read_only": true}"#);
    assert_all_refused(&home);
    std::fs::remove_dir_all(home).unwrap();
}

/// Settings that cannot be read start PeriHub in read-only mode, to be safe: the command line too.
#[test]
fn a_command_that_changes_a_device_is_refused_when_the_settings_cannot_be_read() {
    let home = config_home("damaged", "{ this is not json");
    assert_all_refused(&home);
    let output = cli(&home, &["mouse", "profile", "2"]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("could not read its settings file"), "the damaged settings were not mentioned: {stderr}");
    std::fs::remove_dir_all(home).unwrap();
}
