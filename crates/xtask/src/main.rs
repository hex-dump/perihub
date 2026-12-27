//! cargo xtask gen: writes the files generated from the device tables in perihub-core.
//! cargo xtask check: fails if one of them is out of date (also run by cargo test).
//! cargo xtask confirm: a tester confirmed a device or a Logitech memory format (see confirm.rs).
//! cargo xtask carry-confirm: after main was merged into a confirmation branch (tools/refresh-confirm-prs.sh).
//! cargo xtask add-model: adds a read-only (or safe default) model to a regular driver table (see add_model.rs).

mod add_model;
mod appdevices;
mod catalog;
mod confirm;
mod docs;
mod json;
mod metainfo;
mod preview;
mod search_index;
mod select;
mod site;
mod siterow;
mod transcript;
mod udev;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Git may check out text files with CRLF on Windows. Render against LF on every OS.
fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}")).replace("\r\n", "\n")
}

/// Every generated file, with its new content.
fn generated() -> Vec<(&'static str, String)> {
    let devices = catalog::devices();
    vec![
        (udev::PATH, udev::render(&devices)),
        (docs::PATH, docs::render(docs::PATH, &read(docs::PATH), &devices)),
        ("README.md", docs::render("README.md", &read("README.md"), &devices)),
        (site::PATH, site::render(&read(site::PATH), &devices)),
        (metainfo::PATH, metainfo::render(&read(metainfo::PATH), &devices)),
        (json::PATH, json::render(&devices)),
        (search_index::PATH, search_index::render(&devices)),
        (appdevices::PATH, appdevices::render(&devices)),
        (preview::PATH, preview::render()),
    ]
}

/// The files whose content differs from what the tables give. Windows checkouts may have CRLF.
fn stale() -> Vec<&'static str> {
    generated()
        .into_iter()
        .filter(|(path, content)| {
            std::fs::read_to_string(root().join(path)).map(|old| old.replace("\r\n", "\n")).ok().as_deref()
                != Some(content)
        })
        .map(|(path, _)| path)
        .collect()
}

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("gen") => {
            for (path, content) in generated() {
                std::fs::write(root().join(path), content).unwrap_or_else(|e| panic!("{path}: {e}"));
            }
            ExitCode::SUCCESS
        }
        Some("check") => {
            let stale = stale();
            for path in &stale {
                eprintln!("{path} is out of date: run cargo xtask gen");
            }
            if stale.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Some("index") => {
            let content = search_index::render(&catalog::devices());
            match std::env::args().nth(2).as_deref() {
                Some("-") => print!("{content}"),
                Some(out) => {
                    let path = Path::new(out);
                    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
                        std::fs::create_dir_all(parent).unwrap_or_else(|e| panic!("{out}: {e}"));
                    }
                    std::fs::write(path, content).unwrap_or_else(|e| panic!("{out}: {e}"));
                }
                None => {
                    let path = root().join(search_index::PATH);
                    std::fs::write(&path, content).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                }
            }
            ExitCode::SUCCESS
        }
        Some("confirm") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            match confirm::run(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("carry-confirm") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            match confirm::carry(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("add-model") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            match add_model::run(&args) {
                Ok(()) => ExitCode::SUCCESS,
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!(
                "usage: cargo xtask gen | check | index [OUT] | confirm | carry-confirm | add-model (see docs/development.md)"
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn generated_files_are_up_to_date() {
        let stale = super::stale();
        assert!(stale.is_empty(), "out of date, run cargo xtask gen: {stale:?}");
    }
}
