//! Everything this crate reads or writes outside the project, behind one
//! trait, so the planning code is tested on temp folders and an in-memory
//! registry and never on the real ones.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;

/// The executable of Roblox Studio, in a version folder and in the process
/// list.
pub const STUDIO_EXE: &str = "RobloxStudioBeta.exe";

/// The registry key holding Studio's settings, and the beta value in it.
pub const STUDIO_KEY: &str = r"Software\Roblox\RobloxStudio";
pub const BETA_VALUE: &str = "BetaFeatureInformation";

/// The folders this crate works in, all under `%LOCALAPPDATA%`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// `Roblox\ClientSettings\ClientAppSettings.json`: the flags file Studio
    /// reads at start, the one rbx-flags writes.
    pub settings_file: PathBuf,
    /// `Roblox\Versions`: one folder per installed Studio or Player build.
    pub versions_dir: PathBuf,
    /// `rbx-flags`: the ledger, the backups and the name cache.
    pub state_dir: PathBuf,
}

impl Paths {
    pub fn under(local_app_data: &Path) -> Self {
        let roblox = local_app_data.join("Roblox");
        Self {
            settings_file: roblox.join("ClientSettings").join("ClientAppSettings.json"),
            versions_dir: roblox.join("Versions"),
            state_dir: local_app_data.join("rbx-flags"),
        }
    }

    pub fn ledger(&self) -> PathBuf {
        self.state_dir.join("state.toml")
    }

    pub fn backups(&self) -> PathBuf {
        self.state_dir.join("backups")
    }

    pub fn names_cache(&self) -> PathBuf {
        self.state_dir.join("names")
    }
}

/// The installed Studio, as Roblox's installer records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StudioInstall {
    /// `version-<hash>`.
    pub version: String,
    /// The full path of `RobloxStudioBeta.exe`.
    pub exe: PathBuf,
}

/// The machine's state that rbx-flags reads and writes.
pub trait Machine {
    fn paths(&self) -> &Paths;

    /// The installed Studio, `None` when none is recorded.
    fn studio(&self) -> Result<Option<StudioInstall>, Error>;

    /// Whether any Roblox Studio process runs. It looks; it never stops one.
    fn studio_running(&self) -> Result<bool, Error>;

    /// The raw `BetaFeatureInformation` value, `None` when Studio has not
    /// written it yet.
    fn read_betas(&self) -> Result<Option<Vec<u8>>, Error>;

    /// Writes the raw `BetaFeatureInformation` value.
    fn write_betas(&self, raw: &[u8]) -> Result<(), Error>;
}

/// Every `ClientAppSettings.json` left in a Studio version folder: a folder of
/// `versions_dir` holding `RobloxStudioBeta.exe` and
/// `ClientSettings\ClientAppSettings.json`. The Player's version folders are
/// not Studio's and are never listed.
pub fn legacy_files(versions_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(versions_dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|dir| dir.join(STUDIO_EXE).is_file())
        .map(|dir| dir.join("ClientSettings").join("ClientAppSettings.json"))
        .filter(|file| file.is_file())
        .collect();
    found.sort();
    found
}

/// A `.reg` file that sets one `REG_BINARY` value under
/// `HKEY_CURRENT_USER\<key>`, as `reg import` reads it: UTF-16LE with a BOM,
/// the root spelt out in full (`[HKCU\...]` imports nothing and still reports
/// success), the hex cut into lines as regedit cuts them.
pub fn reg_file(key: &str, name: &str, bytes: &[u8]) -> Vec<u8> {
    let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let rows: Vec<String> = hex.chunks(25).map(|row| row.join(",")).collect();
    let text = format!(
        "Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\{key}]\r\n\"{name}\"=hex:{}\r\n\r\n",
        rows.join(",\\\r\n  ")
    );
    let mut out = vec![0xFF, 0xFE];
    for unit in text.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

/// The machine this process runs on.
#[cfg(windows)]
pub fn this_machine() -> Result<Box<dyn Machine>, Error> {
    Ok(Box::new(crate::windows::WindowsMachine::new()?))
}

/// The machine this process runs on: none outside Windows yet.
#[cfg(not(windows))]
pub fn this_machine() -> Result<Box<dyn Machine>, Error> {
    Err(Error::Unsupported)
}

#[cfg(test)]
pub(crate) mod fake {
    use std::cell::{Cell, RefCell};

    use super::*;

    /// A machine on a temp folder, with an in-memory registry.
    #[derive(Debug)]
    pub struct FakeMachine {
        pub paths: Paths,
        // Kept so the folder lives as long as the machine.
        pub _root: tempfile::TempDir,
        pub studio: Option<StudioInstall>,
        pub running: Cell<bool>,
        pub betas: RefCell<Option<Vec<u8>>>,
        pub writes: Cell<u32>,
        /// Makes the next beta write fail, as a denied registry write would.
        pub refuse_beta_write: Cell<bool>,
        /// Makes the next beta write land something else, as another writer
        /// at the same time would.
        pub garble_beta_write: Cell<bool>,
    }

    impl FakeMachine {
        pub fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            Self {
                paths: Paths::under(root.path()),
                _root: root,
                studio: None,
                running: Cell::new(false),
                betas: RefCell::new(None),
                writes: Cell::new(0),
                refuse_beta_write: Cell::new(false),
                garble_beta_write: Cell::new(false),
            }
        }
    }

    impl Machine for FakeMachine {
        fn paths(&self) -> &Paths {
            &self.paths
        }
        fn studio(&self) -> Result<Option<StudioInstall>, Error> {
            Ok(self.studio.clone())
        }
        fn studio_running(&self) -> Result<bool, Error> {
            Ok(self.running.get())
        }
        fn read_betas(&self) -> Result<Option<Vec<u8>>, Error> {
            Ok(self.betas.borrow().clone())
        }
        fn write_betas(&self, raw: &[u8]) -> Result<(), Error> {
            if self.refuse_beta_write.take() {
                return Err(Error::System("access denied (a test)".into()));
            }
            self.writes.set(self.writes.get() + 1);
            let mut raw = raw.to_vec();
            if self.garble_beta_write.take() {
                raw.push(0);
            }
            *self.betas.borrow_mut() = Some(raw);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_sit_under_local_app_data() {
        let paths = Paths::under(Path::new("C:/dev/scratch/Local"));
        assert_eq!(
            paths.settings_file,
            Path::new("C:/dev/scratch/Local/Roblox/ClientSettings/ClientAppSettings.json")
        );
        assert_eq!(
            paths.ledger(),
            Path::new("C:/dev/scratch/Local/rbx-flags/state.toml")
        );
    }

    #[test]
    fn only_studio_version_folders_are_searched_for_a_legacy_file() {
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str, exe: &str, with_file: bool| {
            let folder = dir.path().join(name);
            fs::create_dir_all(folder.join("ClientSettings")).unwrap();
            fs::write(folder.join(exe), b"").unwrap();
            if with_file {
                fs::write(folder.join("ClientSettings/ClientAppSettings.json"), b"{}").unwrap();
            }
        };
        make("version-aaaa", STUDIO_EXE, true);
        make("version-bbbb", "RobloxPlayerBeta.exe", true);
        make("version-cccc", STUDIO_EXE, false);
        let found = legacy_files(dir.path());
        assert_eq!(
            found,
            vec![dir
                .path()
                .join("version-aaaa/ClientSettings/ClientAppSettings.json")]
        );
        assert!(legacy_files(&dir.path().join("missing")).is_empty());
    }

    #[test]
    fn a_reg_file_is_utf16_with_the_full_root_and_cut_hex() {
        let bytes: Vec<u8> = (0..30).collect();
        let raw = reg_file(STUDIO_KEY, BETA_VALUE, &bytes);
        assert_eq!(&raw[..2], &[0xFF, 0xFE]);
        let units: Vec<u16> = raw[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        assert!(text.starts_with("Windows Registry Editor Version 5.00\r\n"));
        assert!(text.contains("[HKEY_CURRENT_USER\\Software\\Roblox\\RobloxStudio]"));
        assert!(text.contains(
            "\"BetaFeatureInformation\"=hex:00,01,02,03,04,05,06,07,08,09,0a,0b,0c,0d,0e,0f,10,11,12,13,14,15,16,17,18,\\\r\n  19,1a,1b,1c,1d\r\n"
        ));
    }
}
