//! The real machine, on Windows: `%LOCALAPPDATA%` through the known-folder
//! API, the current user's registry, and the process list.
//
// The process snapshot is Win32 FFI. Scoped to this module so the rest of the
// crate stays under the crate-wide `unsafe_code = "warn"` lint, and every
// block here says why it is sound.
#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE, TRUE,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use winreg::enums::{RegType, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
use winreg::{RegKey, RegValue};

use crate::machine::{Machine, Paths, StudioInstall, BETA_VALUE, STUDIO_EXE, STUDIO_KEY};
use crate::Error;

/// Where Roblox's installer records the current Studio build.
const STUDIO_ENVIRONMENT: &str = r"Software\ROBLOX Corporation\Environments\roblox-studio";

#[derive(Debug)]
pub struct WindowsMachine {
    paths: Paths,
}

impl WindowsMachine {
    pub fn new() -> Result<Self, Error> {
        // `dirs` resolves FOLDERID_LocalAppData through SHGetKnownFolderPath,
        // not the LOCALAPPDATA variable, which any parent process can change.
        let local = dirs::data_local_dir()
            .ok_or_else(|| Error::System("Windows did not give the LocalAppData folder".into()))?;
        Ok(Self {
            paths: Paths::under(&local),
        })
    }
}

fn registry_error(what: &str, e: std::io::Error) -> Error {
    Error::System(format!("{what}: {e}"))
}

impl Machine for WindowsMachine {
    fn paths(&self) -> &Paths {
        &self.paths
    }

    fn studio(&self) -> Result<Option<StudioInstall>, Error> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = match hkcu.open_subkey_with_flags(STUDIO_ENVIRONMENT, KEY_READ) {
            Ok(key) => key,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(registry_error(&format!("HKCU\\{STUDIO_ENVIRONMENT}"), e)),
        };
        let version: Result<String, _> = key.get_value("version");
        let exe: Result<String, _> = key.get_value("clientExe");
        match (version, exe) {
            (Ok(version), Ok(exe)) if !version.is_empty() && !exe.is_empty() => {
                Ok(Some(StudioInstall {
                    version,
                    exe: PathBuf::from(exe),
                }))
            }
            _ => Ok(None),
        }
    }

    fn studio_running(&self) -> Result<bool, Error> {
        // The exe the installer records, when it can be read: a failure to
        // read it leaves the fixed names, never "not running".
        let recorded = self.studio().ok().flatten().map(|s| s.exe);
        process_running(&studio_processes(recorded.as_deref()))
    }

    fn read_betas(&self) -> Result<Option<Vec<u8>>, Error> {
        let what = format!("HKCU\\{STUDIO_KEY}\\{BETA_VALUE}");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = match hkcu.open_subkey_with_flags(STUDIO_KEY, KEY_READ) {
            Ok(key) => key,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(registry_error(&what, e)),
        };
        match key.get_raw_value(BETA_VALUE) {
            Ok(value) if value.vtype == RegType::REG_BINARY => Ok(Some(value.bytes.into_owned())),
            Ok(value) => Err(Error::System(format!(
                "{what} is a {:?}, not the REG_BINARY Studio writes",
                value.vtype
            ))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(registry_error(&what, e)),
        }
    }

    fn write_betas(&self, raw: &[u8]) -> Result<(), Error> {
        let what = format!("HKCU\\{STUDIO_KEY}\\{BETA_VALUE}");
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(STUDIO_KEY, KEY_SET_VALUE)
            .map_err(|e| registry_error(&what, e))?;
        key.set_raw_value(
            BETA_VALUE,
            &RegValue {
                bytes: raw.into(),
                vtype: RegType::REG_BINARY,
            },
        )
        .map_err(|e| registry_error(&what, e))
    }
}

/// A handle closed on every path out.
struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned open by Windows, is owned by this
        // guard alone, and is closed here once.
        unsafe { CloseHandle(self.0) };
    }
}

/// The processes that mean a Studio runs or is about to: Studio itself, and
/// its installer, which updates Studio and then starts it.
const STUDIO_PROCESSES: &[&str] = &[STUDIO_EXE, "RobloxStudioInstaller.exe"];

/// [`STUDIO_PROCESSES`], plus the file name of the exe the installer records
/// for the current build when it is another one.
fn studio_processes(recorded: Option<&Path>) -> Vec<String> {
    let mut names: Vec<String> = STUDIO_PROCESSES.iter().map(|n| n.to_string()).collect();
    if let Some(name) = recorded.and_then(Path::file_name).and_then(|n| n.to_str()) {
        if !names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            names.push(name.to_string());
        }
    }
    names
}

/// Whether a process with one of these executable names runs, with threads (a
/// process with none has exited and waits for its last handle to close). A
/// process list Windows could not walk to its end is an error: "no Studio
/// found" must mean none runs, never that the list was cut short.
fn process_running(names: &[String]) -> Result<bool, Error> {
    // SAFETY: plain values in, a handle or INVALID_HANDLE_VALUE out; it reads
    // no memory of ours.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(listing_failed(std::io::Error::last_os_error()));
    }
    let snapshot = Handle(snapshot);
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        cntUsage: 0,
        th32ProcessID: 0,
        th32DefaultHeapID: 0,
        th32ModuleID: 0,
        cntThreads: 0,
        th32ParentProcessID: 0,
        pcPriClassBase: 0,
        dwFlags: 0,
        szExeFile: [0; 260],
    };
    // SAFETY: `snapshot` is a live process snapshot until its guard closes
    // it, and `entry` is a writable PROCESSENTRY32W whose `dwSize` is set, as
    // the call requires.
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) } == TRUE;
    while more {
        let len = entry
            .szExeFile
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
        if entry.cntThreads > 0 && names.iter().any(|n| name.eq_ignore_ascii_case(n)) {
            return Ok(true);
        }
        // SAFETY: as for Process32FirstW above.
        more = unsafe { Process32NextW(snapshot.0, &mut entry) } == TRUE;
    }
    enumeration_end(std::io::Error::last_os_error())?;
    Ok(false)
}

/// Process32FirstW and Process32NextW answer FALSE both at the end of the list
/// and on a failure; only ERROR_NO_MORE_FILES is the end.
fn enumeration_end(last: std::io::Error) -> Result<(), Error> {
    if last.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
        Ok(())
    } else {
        Err(listing_failed(last))
    }
}

fn listing_failed(error: std::io::Error) -> Error {
    Error::System(format!(
        "could not list the running processes, so whether Studio runs is unknown: {error}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_end_of_the_list_ends_an_enumeration_cleanly() {
        let end = std::io::Error::from_raw_os_error(ERROR_NO_MORE_FILES as i32);
        assert!(enumeration_end(end).is_ok());
        // ERROR_ACCESS_DENIED, ERROR_BAD_LENGTH: a cut-short list, not "no Studio".
        for code in [5, 24] {
            assert!(enumeration_end(std::io::Error::from_raw_os_error(code)).is_err());
        }
    }

    #[test]
    fn the_process_list_can_be_walked_here() {
        // Reads the process list only; whatever runs, the walk must end cleanly.
        let names = ["no-such-process-rbx-flags.exe".to_string()];
        assert!(process_running(&names).is_ok_and(|r| !r));
    }

    #[test]
    fn studio_its_installer_and_the_recorded_exe_count_as_studio() {
        let fixed = studio_processes(None);
        assert_eq!(fixed, ["RobloxStudioBeta.exe", "RobloxStudioInstaller.exe"]);
        let same = studio_processes(Some(Path::new(
            "C:/dev/scratch/Versions/version-0123456789abcdef/robloxstudiobeta.exe",
        )));
        assert_eq!(same, fixed);
        let other = studio_processes(Some(Path::new(
            "C:/dev/scratch/Versions/version-0123456789abcdef/RobloxStudio.exe",
        )));
        assert_eq!(other.last().unwrap(), "RobloxStudio.exe");
        assert_eq!(other.len(), 3);
    }
}
