//! The icon the user chose for an app, shown by PeriHub only. Each app has a folder with its icon.

use std::fs;
use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::config::config_dir;
use crate::error::{Error, Result};

/// The page sends every picture in this size, the biggest an .ico file has.
const SIZE: u32 = 256;

const ICON: &str = "icon.ico";

fn root() -> PathBuf {
    config_dir().join("icons")
}

/// The app's folder. Its name comes from the page, so it can only be the name of one folder.
fn folder(app: &str) -> Option<PathBuf> {
    let name = app.trim().to_lowercase();
    let safe = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':', '\0']);
    safe.then(|| root().join(name))
}

/// The icon chosen for this app.
pub fn of(app: &str) -> Option<PathBuf> {
    Some(folder(app)?.join(ICON)).filter(|icon| icon.is_file())
}

/// The apps with an icon of their own, in lowercase.
pub fn apps() -> Vec<String> {
    let folders = fs::read_dir(root()).into_iter().flatten().flatten();
    folders.filter(|e| e.path().join(ICON).is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

/// Gives an app this picture, a PNG of 256 by 256 in base64, or its own icon back.
pub fn set(app: &str, picture: Option<&str>) -> Result<()> {
    let folder = folder(app).ok_or_else(|| Error::Invalid(format!("not the name of an app: {app}")))?;
    let Some(png) = picture else {
        if folder.exists() {
            fs::remove_dir_all(folder)?;
        }
        return Ok(());
    };
    let png = STANDARD.decode(png).map_err(|e| Error::Invalid(format!("not a picture: {e}")))?;
    let side = |at: usize| png.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || side(16) != Some(SIZE) || side(20) != Some(SIZE) {
        return Err(Error::Invalid("the picture is not a PNG of 256 by 256".into()));
    }
    fs::create_dir_all(&folder)?;
    // A side of 0 stands for 256.
    fs::write(folder.join(ICON), crate::app_icons::ico(&[0, 0, 0, 0, 1, 0, 32, 0], &png))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(side: u32, last: u8) -> Vec<u8> {
        let side = side.to_be_bytes();
        [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &side, &side, &[last]].concat()
    }

    fn text(side: u32, last: u8) -> String {
        STANDARD.encode(png(side, last))
    }

    #[test]
    fn keeps_one_icon_for_each_app_and_forgets_it() {
        assert!(set("Game.exe", Some(&text(256, 1))).is_ok());
        let icon = || std::fs::read(of("GAME.exe").unwrap()).unwrap();
        let first = icon();
        set("game.exe", Some(&text(256, 2))).unwrap();
        assert_ne!(icon(), first);
        assert_eq!(apps(), ["game.exe"]);
        assert!(crate::app_icons::app_icons(&["Game.exe".into()])["Game.exe"].starts_with("data:image/x-icon"));
        set("game.exe", None).unwrap();
        assert_eq!(of("game.exe"), None);
        assert!(apps().is_empty());
        // Neither another kind of picture nor a name that leaves the folder.
        assert!(set("game.exe", Some(&text(64, 1))).is_err());
        assert!(set("game.exe", Some("TVo=")).is_err());
        for name in ["", "..", "../x", r"..\x", "C:x"] {
            assert!(set(name, None).is_err(), "{name}");
        }
    }
}
