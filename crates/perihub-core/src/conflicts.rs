//! Other programs that talk to the same devices. Logitech G HUB, for example, puts the mouse
//! under software control when it starts and after every wake-up, so the mouse stops using its
//! onboard profiles. PeriHub does not fight such a program: it tells the user instead.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Conflict {
    LogitechGHub,
    LogitechGamingSoftware,
}

impl Conflict {
    pub fn name(self) -> &'static str {
        match self {
            Self::LogitechGHub => "Logitech G HUB",
            Self::LogitechGamingSoftware => "Logitech Gaming Software",
        }
    }

    /// Executable names, lowercase. Only names seen on a real PC: lghub_agent and
    /// lghub_system_tray in the Windows test of 0.3.0, lghub is G HUB's window. Logitech Gaming
    /// Software runs as LCore.exe ("Logitech Gaming Framework" in Task Manager, issue #21); its
    /// LogiRegistryService.exe is a sound service that keeps running after it is quit, so it is
    /// not listed.
    fn processes(self) -> &'static [&'static str] {
        match self {
            Self::LogitechGHub => &["lghub.exe", "lghub_agent.exe", "lghub_system_tray.exe"],
            Self::LogitechGamingSoftware => &["lcore.exe"],
        }
    }
}

const ALL: &[Conflict] = &[Conflict::LogitechGHub, Conflict::LogitechGamingSoftware];

/// Programs that drive Corsair mice, by executable name (lowercase). Two programs driving the same
/// Corsair mouse can leave it unable to click (OpenRGB issue 4843), so PeriHub's experimental
/// lighting stays off while one of them runs. Names from their build files and packages:
/// openrgb (Arch package), ckb-next and ckb-next-daemon (CMake targets), OpenLinkHub (its systemd
/// unit). iCUE's is its main executable, found running on the Windows PC of issue #501.
const CORSAIR_PROGRAMS: &[(&str, &str)] = &[
    ("openrgb", "OpenRGB"),
    ("openrgb.exe", "OpenRGB"),
    ("ckb-next", "ckb-next"),
    ("ckb-next-daemon", "ckb-next"),
    ("openlinkhub", "OpenLinkHub"),
    ("icue.exe", "Corsair iCUE"),
];

/// PeriHub runs in a Flatpak sandbox, which shows it only its own processes: the programs listed
/// here cannot be seen, and the interface asks the user to quit them instead.
pub fn sandboxed() -> bool {
    std::path::Path::new("/.flatpak-info").exists()
}

/// Programs that drive Corsair mice and are running now, by name, without repeats.
pub fn corsair_programs_running() -> Vec<&'static str> {
    corsair_programs_in(&process_names())
}

fn corsair_programs_in(names: &[String]) -> Vec<&'static str> {
    let mut found: Vec<&'static str> =
        CORSAIR_PROGRAMS.iter().filter(|(exe, _)| names.iter().any(|n| n == exe)).map(|&(_, name)| name).collect();
    found.dedup();
    found
}

/// Programs that set the DPI and other settings of Logitech devices themselves, by process name
/// (lowercase): Solaar (its launcher script is named solaar) and logiops (its daemon is logid).
/// PeriHub does not stop them: it tells the user they may undo what it sets. Logi Options+ is not
/// listed until its process name has been seen on a real PC.
const LOGITECH_SETTINGS_PROGRAMS: &[(&str, &str)] = &[("solaar", "Solaar"), ("logid", "logiops")];

/// Programs that set Logitech devices' settings and are running now, by name, without repeats.
pub fn logitech_programs_running() -> Vec<&'static str> {
    logitech_programs_in(&process_names())
}

fn logitech_programs_in(names: &[String]) -> Vec<&'static str> {
    let mut found: Vec<&'static str> = LOGITECH_SETTINGS_PROGRAMS
        .iter()
        .filter(|(exe, _)| names.iter().any(|n| n == exe))
        .map(|&(_, name)| name)
        .collect();
    found.dedup();
    found
}

/// SteelSeries GG or Engine is installed (its folders exist) or running. Discovery data and installation paths
/// are only inspected.
pub(crate) fn steelseries_gg_present() -> bool {
    steelseries_gg_installed() || steelseries_gg_running()
}

/// GG or Engine is installed: its program or data folder exists (Windows only).
pub(crate) fn steelseries_gg_installed() -> bool {
    if cfg!(windows) {
        use std::path::PathBuf;
        let programs = ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
            .into_iter()
            .filter_map(std::env::var_os)
            .map(PathBuf::from);
        let installed = programs.into_iter().any(|root| {
            root.join("SteelSeries").join("GG").exists()
                || root.join("SteelSeries").join("SteelSeries Engine 3").exists()
        });
        let data =
            std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        // A folder that holds nothing but PeriHub's own discovery file (game lighting's GameSense switch) is not GG's.
        return installed
            || ["SteelSeries Engine 3", "GG"].iter().any(|name| {
                let folder = data.join("SteelSeries").join(name);
                folder.exists() && !crate::game_lighting::discovery::only_ours(&folder)
            });
    }
    false
}

/// GG or Engine is running now.
pub(crate) fn steelseries_gg_running() -> bool {
    steelseries_running_in(&process_names())
}

fn steelseries_running_in(names: &[String]) -> bool {
    names.iter().any(|name| {
        matches!(
            name.as_str(),
            "steelseriesgg.exe"
                | "steelseriesgg.e"
                | "steelseriesggclient.exe"
                | "steelseriesggcl"
                | "steelseriesggupdate.exe"
                | "steelseriesengine3.exe"
                | "steelseriesengi"
                | "steelseriesengine3client.exe"
        )
    })
}

/// Conflicting programs that are running now. They only exist on Windows.
pub fn running() -> Vec<Conflict> {
    running_in(&process_names())
}

/// [`running`] and [`logitech_programs_running`] from one look at the process list, which costs
/// more than matching the names.
pub fn running_and_logitech_programs() -> (Vec<Conflict>, Vec<&'static str>) {
    let names = process_names();
    (running_in(&names), logitech_programs_in(&names))
}

fn running_in(names: &[String]) -> Vec<Conflict> {
    ALL.iter().copied().filter(|c| c.processes().iter().any(|p| names.iter().any(|n| n == p))).collect()
}

/// Lowercase executable names of the running processes.
#[cfg(windows)]
fn process_names() -> Vec<String> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };

    let mut names = Vec::new();
    // SAFETY: plain Win32 calls; the entry carries its size and the snapshot is closed.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return names;
        }
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snapshot, &mut entry);
        while ok != 0 {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            names.push(String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase());
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    names
}

/// Lowercase names of the running processes, from /proc (empty where there is none).
#[cfg(not(windows))]
fn process_names() -> Vec<String> {
    let Ok(dir) = std::fs::read_dir("/proc") else { return Vec::new() };
    dir.flatten()
        .filter(|e| e.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|e| std::fs::read_to_string(e.path().join("comm")).ok())
        .map(|name| name.trim().to_lowercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_that_drive_corsair_mice_are_found_by_name() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(corsair_programs_in(&names(&["zsh", "perihub", "firefox"])).is_empty());
        assert_eq!(corsair_programs_in(&names(&["ckb-next", "ckb-next-daemon"])), ["ckb-next"]);
        assert_eq!(corsair_programs_in(&names(&["openlinkhub", "icue.exe"])), ["OpenLinkHub", "Corsair iCUE"]);
        // Only whole names: a process that merely contains the name does not count.
        assert!(corsair_programs_in(&names(&["openrgb-helper"])).is_empty());
    }

    #[test]
    fn programs_that_set_logitech_settings_are_found_by_name() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(logitech_programs_in(&names(&["zsh", "perihub", "lghub.exe"])).is_empty());
        assert_eq!(logitech_programs_in(&names(&["solaar", "logid"])), ["Solaar", "logiops"]);
        assert!(logitech_programs_in(&names(&["solaar-cli"])).is_empty(), "whole names only");
    }

    #[test]
    fn logitech_programs_are_found_by_their_process() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(running_in(&names(&["explorer.exe", "perihub.exe"])).is_empty());
        assert_eq!(running_in(&names(&["lghub_agent.exe", "lghub.exe"])), [Conflict::LogitechGHub]);
        // The processes of the PC in issue #21, with Logitech Gaming Software open.
        let lgs = names(&["lcore.exe", "logiregistryservice.exe", "logi_lamparray_service.amd64.exe"]);
        assert_eq!(running_in(&lgs), [Conflict::LogitechGamingSoftware]);
        // Its sound service alone, which stays after it is quit.
        assert!(running_in(&names(&["logiregistryservice.exe"])).is_empty());
        assert_eq!(Conflict::LogitechGamingSoftware.name(), "Logitech Gaming Software");
    }

    #[test]
    fn one_look_at_the_processes_gives_both_lists() {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let seen = names(&["lghub.exe", "solaar", "zsh"]);
        assert_eq!((running_in(&seen), logitech_programs_in(&seen)), (vec![Conflict::LogitechGHub], vec!["Solaar"]));
    }

    #[test]
    fn process_names_can_be_read() {
        // This test itself is running.
        if cfg!(target_os = "linux") {
            assert!(!process_names().is_empty());
        }
    }
}
