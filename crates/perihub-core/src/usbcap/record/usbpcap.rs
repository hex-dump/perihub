//! The parts of the Windows recorder that do not need Windows: what is downloaded, the PowerShell
//! steps, and how USBPcapCMD's and their answers are read. The steps are the ones checked by hand
//! in a Windows 11 virtual machine with a G502 HERO (see docs/captures.md).
//!
//! USBPcap (driver GPL-2.0, USBPcapCMD BSD-2-Clause, by Tomasz Moń) is not part of PeriHub: it is
//! downloaded from its own GitHub release when a recording starts, checked against the hash below,
//! and removed when it ends.

#![cfg_attr(not(windows), allow(dead_code))]

use crate::usbcap::Other;

pub const VERSION: &str = "1.5.4.0";
pub const SETUP_URL: &str = "https://github.com/desowin/usbpcap/releases/download/1.5.4.0/USBPcapSetup-1.5.4.0.exe";
pub const SETUP_FILE: &str = "USBPcapSetup-1.5.4.0.exe";
pub const SETUP_SHA256: &str = "87a7edf9bbbcf07b5f4373d9a192a6770d2ff3add7aa1e276e82e38582ccb622";

/// Restarts the USB host controllers (PCI devices of the USB class): a filter driver is loaded or
/// unloaded without restarting Windows. Their devices disconnect for a couple of seconds.
const RESTART_CONTROLLERS: &str = r#"Get-PnpDevice -PresentOnly -Class USB | Where-Object { $_.InstanceId -like 'PCI\*' } | ForEach-Object { pnputil /restart-device "$($_.InstanceId)" | Out-Null }"#;

/// Installs USBPcap from the checked installer at `{setup}`. The installer's /S only copies the
/// files: the INF's DefaultInstall section registers the filter (rundll32 is waited for), then the
/// controllers restart and the driver runs. Prints `service=Running` when it does.
const INSTALL: &str = r#"$ErrorActionPreference = 'Stop'
$dir = Join-Path $env:ProgramFiles 'USBPcap'
$p = Start-Process -FilePath '{setup}' -ArgumentList '/S' -Wait -PassThru
if ($p.ExitCode -ne 0) { throw "the USBPcap installer ended with code $($p.ExitCode)" }
$inf = Join-Path $dir 'USBPcap.inf'
if (-not (Test-Path -LiteralPath $inf)) { throw 'USBPcap.inf is not in Program Files after the install' }
$r = Start-Process rundll32.exe -ArgumentList @('setupapi.dll,InstallHinfSection', 'DefaultInstall.NTamd64', '128', $inf) -Wait -PassThru
{restart}
$t = 0
while ((Get-Service USBPcap -ErrorAction SilentlyContinue).Status -ne 'Running' -and $t -lt 20) { Start-Sleep 1; $t++ }
'service=' + (Get-Service USBPcap -ErrorAction SilentlyContinue).Status
"#;

/// Removes everything of USBPcap. Its uninstaller removes only the files, not the driver, so this
/// is done by hand: USBPcap out of the USB class's UpperFilters (the other filters stay), the
/// controllers restarted so that it unloads, its service deleted, then its driver file, folder and
/// Apps entry. Prints what is still there, as `name=True` or `name=False`.
const REMOVE: &str = r#"$key = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{36FC9E60-C465-11CF-8056-444553540000}'
Get-Process USBPcapCMD -ErrorAction SilentlyContinue | Stop-Process -Force
$f = @(@((Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue).UpperFilters) | Where-Object { $_ -and $_ -ne 'USBPcap' })
if ($f.Count -gt 0) { Set-ItemProperty -LiteralPath $key -Name UpperFilters -Type MultiString -Value $f } else { Remove-ItemProperty -LiteralPath $key -Name UpperFilters -ErrorAction SilentlyContinue }
{restart}
Start-Sleep 3
sc.exe delete USBPcap | Out-Null
Remove-Item (Join-Path $env:SystemRoot 'System32\drivers\USBPcap.sys') -Force -ErrorAction SilentlyContinue
Remove-Item (Join-Path $env:ProgramFiles 'USBPcap') -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\USBPcap' -Recurse -Force -ErrorAction SilentlyContinue
'filter=' + (@((Get-ItemProperty -LiteralPath $key -ErrorAction SilentlyContinue).UpperFilters) -contains 'USBPcap')
'service=' + (Test-Path 'HKLM:\SYSTEM\CurrentControlSet\Services\USBPcap')
'driver=' + (Test-Path (Join-Path $env:SystemRoot 'System32\drivers\USBPcap.sys'))
'folder=' + (Test-Path (Join-Path $env:ProgramFiles 'USBPcap'))
'uninstall=' + (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\USBPcap')
'usb=' + ($null -eq (Get-PnpDevice -PresentOnly -Class USB | Where-Object Status -ne 'OK'))
"#;

pub fn install_script(setup: &str) -> String {
    INSTALL.replace("{setup}", &setup.replace('\'', "''")).replace("{restart}", RESTART_CONTROLLERS)
}

pub fn remove_script() -> String {
    REMOVE.replace("{restart}", RESTART_CONTROLLERS)
}

/// The driver runs after the install script.
pub fn installed(output: &str) -> Result<(), String> {
    match output.lines().rev().find_map(|l| l.trim().strip_prefix("service=")) {
        Some("Running") => Ok(()),
        Some(state) => Err(format!(
            "the USBPcap driver did not start (service: {}): restarting Windows may be needed",
            if state.is_empty() { "missing" } else { state }
        )),
        None => Err(format!("the install did not finish: {}", output.trim())),
    }
}

/// What the removal script printed, in words, and whether nothing of USBPcap is left.
pub fn removal_report(output: &str) -> (bool, String) {
    let value = |name: &str| {
        output.lines().find_map(|l| l.trim().strip_prefix(&format!("{name}="))).map(|v| v.eq_ignore_ascii_case("true"))
    };
    let parts = [
        ("filter", "its entry among the USB filters"),
        ("service", "its driver service"),
        ("driver", "USBPcap.sys"),
        ("folder", "its folder in Program Files"),
        ("uninstall", "its entry in Apps"),
    ];
    let left: Vec<&str> =
        parts.iter().filter(|(name, _)| value(name) != Some(false)).map(|(_, label)| *label).collect();
    let usb_note = if value("usb") == Some(false) {
        " Device Manager shows a USB device with a problem: unplug it and plug it in again."
    } else {
        ""
    };
    if left.is_empty() {
        (true, format!("USBPcap was removed: nothing of it is left.{usb_note}"))
    } else {
        (
            false,
            format!(
                "USBPcap was not removed completely, still there: {}. Restart Windows, then open Send a report again: PeriHub offers to finish the removal.{usb_note}",
                left.join(", ")
            ),
        )
    }
}

/// The root hubs USBPcapCMD lists (`--extcap-interfaces`): `\\.\USBPcapN` with N, which is also
/// the bus number in its packets.
pub fn hubs(output: &str) -> Vec<(String, u16)> {
    let mut found = Vec::new();
    let mut rest = output;
    while let Some(at) = rest.find(r"\\.\USBPcap") {
        rest = &rest[at + r"\\.\USBPcap".len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digits.parse::<u16>() {
            let name = format!(r"\\.\USBPcap{n}");
            if !found.iter().any(|(d, _)| *d == name) {
                found.push((name, n));
            }
        }
    }
    found
}

/// What one hub's `--extcap-config` says of the device: whether a line of its device list names
/// it (by its product name, or "VID_xxxx&PID_xxxx"), and the device addresses on those lines.
pub fn device_on_hub(config: &str, product: Option<&str>, vendor_id: u16, product_id: u16) -> (bool, Vec<u16>) {
    let ids = format!("vid_{vendor_id:04x}&pid_{product_id:04x}");
    let product = product.map(str::to_lowercase).filter(|p| p.trim().len() >= 3);
    let mut named = false;
    let mut addresses = Vec::new();
    for line in config.lines().filter(|l| l.starts_with("value ")) {
        let lower = line.to_lowercase();
        let display = field(&lower, "display").unwrap_or_default();
        if !(display.contains(&ids) || lower.contains(&ids) || product.as_deref().is_some_and(|p| display.contains(p)))
        {
            continue;
        }
        named = true;
        if let Some(address) = field(&lower, "value").and_then(|v| v.parse::<u16>().ok()) {
            addresses.push(address);
        }
    }
    (named, addresses)
}

/// `{name=value}` in an extcap line.
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let start = line.find(&format!("{{{name}="))? + name.len() + 2;
    let end = line[start..].find('}')? + start;
    Some(&line[start..end])
}

/// USBPcapCMD offers to put the descriptors of the devices already connected at the start of the
/// capture, which tell which device is which.
pub fn injects_descriptors(config: &str) -> bool {
    config.contains("--inject-descriptors")
}

/// PowerShell's -EncodedCommand: the script in UTF-16LE, in base64 (no quoting to get wrong).
pub fn encoded_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64(&bytes)
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(ALPHABET[(n >> (18 - 6 * k)) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The text of what PowerShell wrote to stderr. With -EncodedCommand it comes as CLIXML
/// (`#< CLIXML` and `<S S="Error">…_x000D__x000A_</S>` parts), which nobody can read: this gives the error
/// lines, without PowerShell's "At line:… char:…" position lines. Plain text is returned as it is.
pub fn powershell_error_text(stderr: &str) -> String {
    let stderr = stderr.trim();
    if !stderr.starts_with("#< CLIXML") {
        return stderr.to_string();
    }
    let mut text = String::new();
    let mut rest = stderr;
    while let Some(at) = rest.find("<S S=\"Error\">") {
        rest = &rest[at + "<S S=\"Error\">".len()..];
        let end = rest.find("</S>").unwrap_or(rest.len());
        text.push_str(&rest[..end]);
        rest = &rest[end..];
    }
    let text = text
        .replace("_x000D__x000A_", "\n")
        .replace("_x000A_", "\n")
        .replace("_x000D_", "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .take_while(|l| !l.starts_with("At line:") && !l.starts_with('+'))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Why a PowerShell step failed, never empty: what it printed, what it said on stderr, and its exit code.
pub fn powershell_failure(stdout: &str, stderr: &str, code: Option<i32>) -> String {
    let said = [stdout.trim().to_string(), powershell_error_text(stderr)]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let code = code.map_or("no exit code".to_string(), |c| format!("exit code {c}"));
    if said.is_empty() { format!("PowerShell failed without a message ({code})") } else { format!("{said} ({code})") }
}

/// Runs `command` and waits at most `limit` for it: a program that waits for an answer nobody sees (a
/// window behind others) must not hold the recording for ever. On the limit the program is killed (what
/// it started stays) and the error says so.
pub fn run_limited(
    command: &mut std::process::Command,
    limit: std::time::Duration,
) -> Result<std::process::Output, String> {
    use std::io::Read;
    use std::process::Stdio;
    use std::sync::mpsc;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start the program: {e}"))?;
    let read = |mut pipe: Option<Box<dyn Read + Send>>| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(pipe) = pipe.as_mut() {
                let _ = pipe.read_to_end(&mut bytes);
            }
            let _ = tx.send(bytes);
        });
        rx
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let deadline = std::time::Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "it did not finish in {} seconds (a Windows window may be waiting for an answer behind other windows)",
                    limit.as_secs()
                ));
            }
            Err(e) => return Err(format!("cannot wait for the program: {e}")),
        }
    };
    // What the program started and left running may hold the pipes: not waited for.
    let grace = std::time::Duration::from_secs(2);
    Ok(std::process::Output {
        status,
        stdout: out.recv_timeout(grace).unwrap_or_default(),
        stderr: err.recv_timeout(grace).unwrap_or_default(),
    })
}

/// How to go on after a failure of the Windows recorder: the error and one next step for the user,
/// chosen by what went wrong. Installing USBPcap by hand always works as a way round: PeriHub uses a
/// USBPcap that is already there.
pub fn with_next_step(error: &str) -> String {
    const BY_HAND: &str = "Or install USBPcap yourself (desowin.org/usbpcap, or the USBPcap option of Wireshark's installer), restart Windows and record again: PeriHub then uses it and leaves it installed.";
    let lower = error.to_lowercase();
    let step: String = if lower.contains("administrator rights were not given") {
        "Press Yes in the Windows window that asks for permission (it may be behind this window or in the taskbar), then record again.".into()
    } else if lower.contains("as administrator") || lower.contains("did not start the recorder") {
        format!(
            "This account may not be allowed to run programs as administrator, or a security program blocked PeriHub: sign in with an administrator account. {BY_HAND}"
        )
    } else if lower.contains("not the expected file") {
        format!("Nothing was run. A security program or a proxy may have changed the download. {BY_HAND}")
    } else if lower.contains("download") || lower.contains("curl") {
        format!(
            "Check the internet connection (a VPN, a proxy or an antivirus can block it) and record again. {BY_HAND}"
        )
    } else if lower.contains("is missing") {
        "Remove USBPcap in Settings, Apps (if it is listed), restart Windows and record again: PeriHub installs it again for the recording.".into()
    } else if lower.contains("did not start (service") || lower.contains("no usb root hub") {
        "Restart Windows, then record again.".into()
    } else if lower.contains("ended before it started") {
        format!(
            "The administrator window may have been closed, or a security program stopped it. Record again. {BY_HAND}"
        )
    } else if lower.contains("stopped during the recording") {
        "Plug the device in again and record again.".into()
    } else if lower.contains("did not finish in") {
        format!(
            "Look in the taskbar for a Windows window that waits for an answer, and answer it, then record again. {BY_HAND}"
        )
    } else {
        format!("PeriHub's log has the details (Settings, Open log folder). {BY_HAND}")
    };
    format!("{}. {step}", error.trim().trim_end_matches('.'))
}

/// Another device, as the helper tells the app (after `O `): `bus address vid:pid` (`-` when its
/// ids are not known), then `second=packets` pairs separated by commas.
pub fn other_line(other: &Other) -> String {
    let ids = other.ids.map_or_else(|| "-".to_string(), |(vendor, product)| format!("{vendor:04x}:{product:04x}"));
    let seconds: Vec<String> = other.seconds.iter().map(|(second, n)| format!("{second}={n}")).collect();
    format!("{} {} {ids} {}", other.bus, other.address, seconds.join(","))
}

/// The other device in a line made by [`other_line`].
pub fn parse_other(line: &str) -> Option<Other> {
    let mut parts = line.split(' ');
    let (bus, address, ids) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?);
    let ids = match ids.split_once(':') {
        Some((vendor, product)) => {
            Some((u16::from_str_radix(vendor, 16).ok()?, u16::from_str_radix(product, 16).ok()?))
        }
        None if ids == "-" => None,
        None => return None,
    };
    let mut seconds = std::collections::BTreeMap::new();
    for pair in parts.next().unwrap_or_default().split(',').filter(|p| !p.is_empty()) {
        let (second, n) = pair.split_once('=')?;
        seconds.insert(second.parse().ok()?, n.parse().ok()?);
    }
    Some(Other { bus, address, ids, seconds })
}

/// The product name, in hex, for the helper's command line (no spaces or quotes to escape).
pub fn hex_text(text: &str) -> String {
    text.bytes().map(|b| format!("{b:02x}")).collect()
}

pub fn text_from_hex(hex: &str) -> Option<String> {
    let bytes: Option<Vec<u8>> =
        (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(2 * i..2 * i + 2)?, 16).ok()).collect();
    String::from_utf8(bytes?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_is_the_standard_one() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        // "ls" in UTF-16LE, as PowerShell's help gives for -EncodedCommand.
        assert_eq!(encoded_command("ls"), "bABzAA==");
    }

    #[test]
    fn the_scripts_are_the_checked_steps() {
        let install = install_script(r"C:\Windows\Temp\perihub-usbpcap-1\USBPcapSetup-1.5.4.0.exe");
        assert!(install.contains(
            r"-FilePath 'C:\Windows\Temp\perihub-usbpcap-1\USBPcapSetup-1.5.4.0.exe' -ArgumentList '/S' -Wait"
        ));
        assert!(install.contains("'DefaultInstall.NTamd64', '128', $inf) -Wait"));
        assert!(install.contains("pnputil /restart-device"));
        let remove = remove_script();
        // The other filters stay; the driver unloads before its service is deleted.
        assert!(remove.contains("Where-Object { $_ -and $_ -ne 'USBPcap' }"));
        assert!(remove.find("pnputil").unwrap() < remove.find("sc.exe delete USBPcap").unwrap());
        assert!(!remove.contains("{restart}") && !install.contains("{restart}"));
    }

    #[test]
    fn the_install_is_over_when_the_driver_runs() {
        assert!(installed("service=Running\r\n").is_ok());
        assert!(installed("service=Stopped").unwrap_err().contains("did not start (service: Stopped)"));
        assert!(installed("service=").unwrap_err().contains("service: missing"));
        assert!(installed("boom").unwrap_err().contains("did not finish: boom"));
    }

    #[test]
    fn the_removal_says_what_is_left() {
        let clean = "filter=False\nservice=False\ndriver=False\nfolder=False\nuninstall=False\nusb=True\n";
        assert_eq!(removal_report(clean), (true, "USBPcap was removed: nothing of it is left.".to_string()));
        let (done, text) =
            removal_report(&clean.replace("service=False", "service=True").replace("usb=True", "usb=False"));
        assert!(!done);
        assert!(text.contains("still there: its driver service."), "{text}");
        assert!(text.contains("Device Manager"));
        // A script that printed nothing removed nothing as far as PeriHub knows.
        assert!(!removal_report("").0);
    }

    #[test]
    fn hubs_and_devices_are_read_from_usbpcapcmd() {
        let interfaces = "extcap {version=1.5.4.0}{help=https://desowin.org/usbpcap/}\ninterface {value=\\\\.\\USBPcap1}{display=USBPcap1}\ninterface {value=\\\\.\\USBPcap3}{display=USBPcap3}\n";
        assert_eq!(hubs(interfaces), [(r"\\.\USBPcap1".to_string(), 1), (r"\\.\USBPcap3".to_string(), 3)]);
        let config = "arg {number=4}{call=--inject-descriptors}{display=Inject already connected devices descriptors into capture data}\n\
                      value {arg=99}{value=1}{display=[1] Generic USB Hub}{enabled=true}\n\
                      value {arg=99}{value=2}{display=[2] G502 HERO Gaming Mouse}{enabled=true}{parent=1}\n";
        assert!(injects_descriptors(config));
        assert_eq!(device_on_hub(config, Some("G502 HERO Gaming Mouse"), 0x046d, 0xc08b), (true, vec![2]));
        assert_eq!(device_on_hub(config, Some("Other"), 0x046d, 0xc08b), (false, vec![]));
        let by_id = "value {arg=99}{value=5}{display=USB\\VID_046D&PID_C08B}\n";
        assert_eq!(device_on_hub(by_id, None, 0x046d, 0xc08b), (true, vec![5]));
    }

    #[test]
    fn powershell_errors_are_readable() {
        let clixml = "#< CLIXML\r\n<Objs Version=\"1.1.0.1\" xmlns=\"http://schemas.microsoft.com/powershell/2004/04\"><S S=\"Error\">the USBPcap installer ended with code 1_x000D__x000A_</S><S S=\"Error\">At line:4 char:35_x000D__x000A_</S><S S=\"Error\">+ if ($p.ExitCode -ne 0) { throw &quot;x&quot; }_x000D__x000A_</S></Objs>";
        assert_eq!(powershell_error_text(clixml), "the USBPcap installer ended with code 1");
        assert_eq!(powershell_error_text(" plain text \n"), "plain text");
        assert_eq!(powershell_error_text(""), "");
    }

    #[test]
    fn a_failed_powershell_step_is_never_silent() {
        assert_eq!(powershell_failure("", "", Some(1)), "PowerShell failed without a message (exit code 1)");
        assert_eq!(powershell_failure("", "", None), "PowerShell failed without a message (no exit code)");
        assert_eq!(powershell_failure("out", "boom", Some(2)), "out boom (exit code 2)");
    }

    #[test]
    fn every_failure_says_what_to_do_next() {
        for error in [
            "administrator rights were not given: nothing was installed or recorded",
            "cannot start the recorder as administrator (error 5)",
            "Windows did not start the recorder",
            "the download of USBPcap failed: could not resolve host",
            "cannot run curl to download USBPcap: not found",
            "the USBPcap installer is not the expected file (SHA-256 00): it was not run",
            "the USBPcap driver did not start (service: Stopped): restarting Windows may be needed",
            "USBPcap shows no USB root hub",
            r"USBPcap is registered on this computer but C:\Program Files\USBPcap\USBPcapCMD.exe is missing",
            "the recorder ended before it started",
            "USBPcapCMD stopped during the recording",
            "the install did not finish: it did not finish in 300 seconds",
            "something nobody foresaw",
        ] {
            let text = with_next_step(error);
            assert!(text.starts_with(error.trim_end_matches('.')), "{text}");
            assert!(text.len() > error.len() + 20, "{text}");
            assert!(!text.contains(".."), "{text}");
        }
        assert!(with_next_step("the download of USBPcap failed: x").contains("desowin.org/usbpcap"));
        assert!(with_next_step("USBPcap shows no USB root hub").contains("Restart Windows"));
        assert!(with_next_step("a.").starts_with("a. "));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_that_does_not_end_is_stopped() {
        use std::process::Command;
        use std::time::Duration;
        let done =
            run_limited(Command::new("sh").args(["-c", "echo out; echo err >&2; exit 3"]), Duration::from_secs(10))
                .unwrap();
        assert_eq!(done.status.code(), Some(3));
        assert_eq!(String::from_utf8_lossy(&done.stdout).trim(), "out");
        assert_eq!(String::from_utf8_lossy(&done.stderr).trim(), "err");
        let error = run_limited(Command::new("sh").args(["-c", "sleep 30"]), Duration::from_millis(300)).unwrap_err();
        assert!(error.contains("did not finish in 0 seconds"), "{error}");
        assert!(run_limited(&mut Command::new("/no/such/program"), Duration::from_secs(1)).is_err());
    }

    #[test]
    fn other_devices_travel_as_lines() {
        let other = Other {
            bus: 2,
            address: 7,
            ids: Some((0x046D, 0xC52B)),
            seconds: [(1_795_125_655, 12), (1_795_125_656, 3)].into(),
        };
        let line = other_line(&other);
        assert_eq!(line, "2 7 046d:c52b 1795125655=12,1795125656=3");
        assert_eq!(parse_other(&line), Some(other));
        let unknown = Other { bus: 1, address: 9, ..Default::default() };
        assert_eq!(other_line(&unknown), "1 9 - ");
        assert_eq!(parse_other(&other_line(&unknown)), Some(unknown));
        assert_eq!(parse_other("1 9 zz:00 "), None);
        assert_eq!(parse_other("1 9 - 5=x"), None);
        assert_eq!(parse_other("1"), None);
    }

    #[test]
    fn the_name_travels_in_hex() {
        assert_eq!(
            text_from_hex(&hex_text("G502 HERO \"Gaming\" Mouse")).as_deref(),
            Some("G502 HERO \"Gaming\" Mouse")
        );
        assert_eq!(text_from_hex("4"), Some(String::new()));
        assert_eq!(text_from_hex("zz"), None);
    }
}
