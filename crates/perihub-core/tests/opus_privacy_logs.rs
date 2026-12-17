//! What PeriHub writes to its log file goes to a public issue when a user attaches it. No message may
//! carry what identifies a unit or a person: a serial number, a device path (on Windows a Bluetooth
//! path holds the device's address), a user's folder, a token. This reads the source of every
//! `log::…!` call of the app and of the core (outside the tests) and fails on one that names such a
//! thing. The few that do today are listed below with why, so that a new one is a failure and a fixed
//! one has to be taken off the list.

use std::fs;
use std::path::{Path, PathBuf};

/// Words that, in the arguments of a log call, bring personal data into the line.
const WORDS: &[(&str, &str)] = &[
    ("serial", "a serial number"),
    (".path()", "a device path"),
    ("to_string_lossy", "a path"),
    (".display()", "a path (a folder of the user's)"),
    ("hid_path", "a device path"),
    ("token", "a token"),
    ("bearer", "a token"),
    ("secret", "a secret"),
    ("password", "a password"),
    ("hostname", "the host name"),
    ("username", "the user name"),
    ("home_dir", "the user's folder"),
    ("current_dir", "a folder"),
    ("current_exe", "the program's path"),
    ("env::var", "an environment variable"),
];

/// Whole structures printed with `{:?}`: they hold the serial number and the path.
const DEBUG_OF: &[&str] = &["info", "device", "dev", "entry", "report", "request", "target", "paths", "hid"];

/// What is still logged that way, to be fixed in files that are not this audit's to change: the file, a
/// piece of the call, and why. See the report of the audit for the exact patch of each.
const PENDING: &[(&str, &str, &str)] = &[
    (
        "crates/perihub-core/src/manager.rs",
        "key.to_string_lossy()",
        "the HID path of a Logitech device that went away: on Windows a Bluetooth LE path ends with the device's address",
    ),
    (
        "crates/perihub-core/src/focus/kwin.rs",
        "dir.display()",
        "the folder of the KWin script is under /run/user/<uid>",
    ),
    (
        "app/src-tauri/src/save_test.rs",
        "path.display()",
        "the file of the unfinished save tests is under the user's folder (a user name on Windows)",
    ),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if name != "tests" && name != "target" {
                sources(&path, found);
            }
        } else if name.ends_with(".rs") && name != "tests.rs" {
            found.push(path);
        }
    }
}

/// The `log::…!(…)` calls of a source file before its test module, as (line, text on one line).
fn log_calls(source: &str) -> Vec<(usize, String)> {
    let code = match source.find("#[cfg(test)]\nmod ") {
        Some(at) => &source[..at],
        None => source,
    };
    let bytes = code.as_bytes();
    let mut calls = Vec::new();
    for level in ["info", "warn", "error", "debug", "trace"] {
        let start = format!("log::{level}!(");
        let mut from = 0;
        while let Some(at) = code[from..].find(&start) {
            let begin = from + at;
            let mut i = begin + start.len();
            let mut depth = 1;
            while i < bytes.len() && depth > 0 {
                match bytes[i] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    b'"' => {
                        i += 1;
                        while i < bytes.len() && bytes[i] != b'"' {
                            if bytes[i] == b'\\' {
                                i += 1;
                            }
                            i += 1;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            let text = code[begin..i.min(code.len())].split_whitespace().collect::<Vec<_>>().join(" ");
            calls.push((code[..begin].matches('\n').count() + 1, text));
            from = begin + start.len();
        }
    }
    calls
}

/// What a call brings in, if it brings something personal.
fn names(call: &str) -> Option<&'static str> {
    let lower = call.to_ascii_lowercase();
    if let Some((_, what)) = WORDS.iter().find(|(word, _)| lower.contains(word)) {
        return Some(what);
    }
    DEBUG_OF.iter().any(|name| lower.contains(&format!("{{{name}:?}}"))).then_some("a whole structure of a device")
}

fn hits() -> Vec<(String, usize, String, &'static str)> {
    let root = root();
    let mut files = Vec::new();
    for dir in ["crates/perihub-core/src", "crates/perihub-cli/src", "app/src-tauri/src"] {
        sources(&root.join(dir), &mut files);
    }
    assert!(files.len() > 40, "the sources were not found under {}", root.display());
    let mut found = Vec::new();
    for file in files {
        let relative = file.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        for (line, call) in log_calls(&fs::read_to_string(&file).unwrap()) {
            if let Some(what) = names(&call) {
                found.push((relative.clone(), line, call, what));
            }
        }
    }
    found
}

#[test]
fn no_log_line_names_a_serial_number_a_path_or_a_token() {
    let found = hits();
    let new: Vec<String> = found
        .iter()
        .filter(|(file, _, call, _)| !PENDING.iter().any(|(f, piece, _)| file == f && call.contains(piece)))
        .map(|(file, line, call, what)| format!("{file}:{line} brings in {what}: {call}"))
        .collect();
    assert!(new.is_empty(), "a log line may carry personal data:\n{}", new.join("\n"));
}

#[test]
fn what_is_still_pending_is_still_there() {
    // A line that was fixed has to leave the list: it must not hide the next one.
    let found = hits();
    for (file, piece, why) in PENDING {
        assert!(
            found.iter().any(|(f, _, call, _)| f == file && call.contains(piece)),
            "{file} no longer logs {piece}: take it off PENDING ({why})"
        );
    }
}

#[test]
fn the_reader_finds_the_calls_and_the_words() {
    let source = "fn a() {\n    log::info!(\"gone ({})\", key.to_string_lossy());\n    log::warn!(\"a (b) {e}\");\n}\n#[cfg(test)]\nmod tests {\n    fn t() { log::warn!(\"{}\", serial); }\n}\n";
    let calls = log_calls(source);
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert_eq!(calls[0].0, 2);
    assert_eq!(names(&calls[0].1), Some("a path"));
    assert_eq!(names(&calls[1].1), None);
    assert_eq!(names("log::info!(\"{info:?}\")"), Some("a whole structure of a device"));
    assert_eq!(names("log::info!(\"{} {}\", info.brand, info.model)"), None);
}
