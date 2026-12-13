//! Windows updates without the setup (PLAN.md D-68): Kasnak downloads only its program files,
//! swaps them in while it runs and restarts as the new version. No installer window.
//!
//! `latest.json` lists `windows-x86_64-files` → `Kasnak_<version>_x64-files.zip` (exactly
//! [`FILES`]), signed with the update key (`scripts/updater-feed.mjs`). [`crate::updates`]
//! downloads it through the plugin, which checks the signature, then:
//! 1. [`extract`] unpacks it into `<local app data>/update/` and refuses any other content;
//! 2. [`apply`] swaps the files into the folder of the running exe ([`swap`]: each live file is
//!    renamed to `<file>.old`, which Windows allows for a running exe or a loaded DLL, then the new
//!    one is copied in; any failure puts every file back) and sets `DisplayVersion` of the Uninstall
//!    entry. A folder the user can't write (Program Files) is done by this exe run as administrator
//!    with [`APPLY_ARG`] ([`apply_elevated`], one UAC prompt): that process only swaps and exits;
//! 3. the app starts the new exe with [`AFTER_ARG`]`<pid>` and exits cleanly; the new process waits
//!    for the old one before the single-instance check ([`wait_for_old`]);
//! 4. every start deletes leftover `.old` files and the staging folder ([`cleanup`]).
//!
//! `uninstall.exe` is not in the zip: it stays from the last full install.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The program files of an installed Kasnak: what the setup puts in its folder besides
/// `uninstall.exe`, and the whole files zip. Sorted (compared with the zip's sorted names).
pub const FILES: [&str; 3] = ["kasnak-desktop.exe", "kasnak-mcp.exe", "kasnak_thumbnail.dll"];
/// Key of the files zip in `latest.json` (`windows-x86_64` stays the setup, for 0.7.3 / 0.7.4).
pub const TARGET: &str = "windows-x86_64-files";
/// Folder in the app's local data folder where the files are unpacked.
pub const STAGING: &str = "update";
/// Hidden argument: `<staging> <product name> <version>`; swap the staged files into this exe's
/// folder (run as administrator) and exit. Never shows a window or starts Kasnak.
pub const APPLY_ARG: &str = "--apply-update";
/// Hidden argument of the restarted app, followed by the old process id.
pub const AFTER_ARG: &str = "--after-update=";
/// The elevated swap's error, for the app that started it (in the staging folder).
const ERROR_FILE: &str = "apply-error.txt";
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// Unpack the files zip into `staging` (emptied first). It must hold exactly [`FILES`].
pub fn extract(zip: &[u8], staging: &Path) -> Result<(), String> {
    let bad = |e: &dyn std::fmt::Display| format!("the update package is damaged: {e}");
    let mut archive = zip::ZipArchive::new(io::Cursor::new(zip)).map_err(|e| bad(&e))?;
    let mut names = archive
        .file_names()
        .map(|n| n.map(String::from))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| bad(&e))?;
    names.sort();
    if names != FILES {
        return Err(bad(&format!("unexpected files {names:?}")));
    }
    match fs::remove_dir_all(staging) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(format!("{}: {e}", staging.display())),
        _ => {}
    }
    fs::create_dir_all(staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    for name in FILES {
        let mut entry = archive.by_name(name).map_err(|e| bad(&e))?;
        let path = staging.join(name);
        fs::File::create(&path)
            .and_then(|mut out| io::copy(&mut entry, &mut out))
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Files [`swap`] put in place: (live path, where the old file went; None when there was none).
pub struct Swapped(Vec<(PathBuf, Option<PathBuf>)>);

impl Swapped {
    /// Put the old files back, last first.
    pub fn rollback(self) {
        for (live, old) in self.0.into_iter().rev() {
            let _ = fs::remove_file(&live);
            if let Some(old) = old {
                let _ = fs::rename(old, &live);
            }
        }
    }
}

/// Copy [`FILES`] from `staging` into `install`, all or nothing.
pub fn swap(staging: &Path, install: &Path) -> Result<Swapped, String> {
    remove_old(install);
    let mut done = Vec::new();
    match swap_into(staging, install, &mut done) {
        Ok(()) => Ok(Swapped(done)),
        Err(e) => {
            Swapped(done).rollback();
            Err(e)
        }
    }
}

fn swap_into(
    staging: &Path,
    install: &Path,
    done: &mut Vec<(PathBuf, Option<PathBuf>)>,
) -> Result<(), String> {
    for name in FILES {
        let live = install.join(name);
        let old = if live.exists() {
            let old = free_old_name(&live);
            fs::rename(&live, &old).map_err(|e| format!("{} -> {}: {e}", live.display(), old.display()))?;
            Some(old)
        } else {
            None
        };
        done.push((live.clone(), old));
        let new = staging.join(name);
        fs::copy(&new, &live).map_err(|e| format!("{} -> {}: {e}", new.display(), live.display()))?;
    }
    Ok(())
}

/// `<file>.old`, or `<file>.<n>.old` while an older one can't be deleted (a DLL Explorer holds).
fn free_old_name(live: &Path) -> PathBuf {
    let name = live.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut n = 0;
    loop {
        let old = live.with_file_name(if n == 0 { format!("{name}.old") } else { format!("{name}.{n}.old") });
        if !old.exists() {
            return old;
        }
        n += 1;
    }
}

/// Delete the `.old` files of earlier swaps; files still in use stay for the next time.
fn remove_old(install: &Path) {
    let Ok(entries) = fs::read_dir(install) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".old") && FILES.iter().any(|f| name.starts_with(&format!("{f}."))) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Set `DisplayVersion` of the Uninstall entry whose `InstallLocation` is `install` (HKCU for a
/// just-for-me install, HKLM for everyone): Settings ▸ Apps and the setup's maintenance page read
/// it. No entry (a copy that was never installed): nothing to do.
pub fn set_display_version(product: &str, install: &Path, version: &str) -> Result<(), String> {
    // The setup is a 32-bit program: its HKLM entry is in the 32-bit view (HKCU's is shared).
    const KEY_WOW64_32KEY: u32 = 0x0200;
    let path = format!(r"{UNINSTALL_KEY}\{product}");
    let ours = |location: String| {
        fs::canonicalize(location.trim_matches('"'))
            .ok()
            .is_some_and(|p| Some(p) == fs::canonicalize(install).ok())
    };
    for hive in [windows_registry::CURRENT_USER, windows_registry::LOCAL_MACHINE] {
        let Ok(key) = hive.options().read().write().access(KEY_WOW64_32KEY).open(&path) else { continue };
        if key.get_string("InstallLocation").is_ok_and(ours) {
            return key.set_string("DisplayVersion", version).map_err(|e| format!("{path}: {e}"));
        }
    }
    Ok(())
}

/// Swap the staged files into `install` and record the new version; all or nothing.
pub fn apply(staging: &Path, install: &Path, product: &str, version: &str) -> Result<(), String> {
    let swapped = swap(staging, install)?;
    set_display_version(product, install, version).inspect_err(|_| swapped.rollback())
}

/// Can this process create files in `dir`? (Program Files: not without administrator rights.)
pub fn writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".kasnak-write-test-{}", std::process::id()));
    let ok = fs::File::create(&probe).is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// Unpack the downloaded zip and swap it into the folder of `exe` (the running Kasnak), as
/// administrator when that folder needs it. `hwnd`: the window the UAC prompt belongs to.
pub fn apply_zip(
    zip: &[u8],
    exe: &Path,
    staging: &Path,
    product: &str,
    version: &str,
    hwnd: isize,
) -> Result<(), String> {
    extract(zip, staging)?;
    let install = exe.parent().ok_or("Kasnak's folder is unknown")?;
    if writable(install) {
        apply(staging, install, product, version)
    } else {
        apply_elevated(exe, staging, product, version, hwnd)
    }
}

/// Run `exe` as administrator with [`APPLY_ARG`] (one UAC prompt) and wait for it.
pub fn apply_elevated(
    exe: &Path,
    staging: &Path,
    product: &str,
    version: &str,
    hwnd: isize,
) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_CANCELLED};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
    use windows_sys::Win32::UI::Shell::{
        SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
    let verb = wide("runas".as_ref());
    let file = wide(exe.as_os_str());
    let params = wide(format!("{APPLY_ARG} \"{}\" \"{product}\" \"{version}\"", staging.display()).as_ref());
    let _ = fs::remove_file(staging.join(ERROR_FILE));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        hwnd: hwnd as _,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: params.as_ptr(),
        nShow: 0, // SW_HIDE
        ..Default::default()
    };
    // SAFETY: the strings outlive the call; the process handle is closed below.
    if unsafe { ShellExecuteExW(&mut info) } == 0 || info.hProcess.is_null() {
        let e = io::Error::last_os_error();
        return Err(if e.raw_os_error() == Some(ERROR_CANCELLED as i32) {
            "updating Kasnak needs administrator rights and the Windows prompt was declined: nothing was changed".into()
        } else {
            format!("could not start the update as administrator: {e}")
        });
    }
    let mut code = 1u32;
    // SAFETY: a valid process handle from ShellExecuteExW.
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
    }
    if code == 0 {
        Ok(())
    } else {
        Err(fs::read_to_string(staging.join(ERROR_FILE))
            .unwrap_or_else(|_| format!("the update as administrator failed (exit code {code})")))
    }
}

/// [`APPLY_ARG`] on the command line: swap, leave any error in the staging folder and return the
/// exit code. None: an ordinary start.
pub fn apply_from_args(args: &[OsString]) -> Option<i32> {
    if args.get(1)?.to_str() != Some(APPLY_ARG) {
        return None;
    }
    let [staging, product, version] = &args[2..] else { return Some(2) };
    let staging = Path::new(staging);
    let result = (|| {
        let product = product
            .to_str()
            .filter(|p| !p.is_empty() && !p.contains(['\\', '/']))
            .ok_or("bad product name")?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let install = exe.parent().ok_or("Kasnak's folder is unknown")?;
        apply(staging, install, product, &version.to_string_lossy())
    })();
    Some(match result {
        Ok(()) => 0,
        Err(e) => {
            let _ = fs::write(staging.join(ERROR_FILE), e);
            1
        }
    })
}

/// Started by the update ([`AFTER_ARG`]`<pid>`): wait up to 10 s for the old process to exit, or
/// the single-instance check would hand this start to it.
pub fn wait_for_old(args: &[OsString]) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    let Some(pid) = args.iter().find_map(|a| a.to_str()?.strip_prefix(AFTER_ARG)?.parse::<u32>().ok()) else {
        return;
    };
    // SAFETY: plain Win32 calls; the handle is closed.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            WaitForSingleObject(process, 10_000);
            CloseHandle(process);
        }
    }
}

/// Start the new Kasnak (`exe`, swapped in); it waits until this process has exited.
pub fn restart(exe: &Path) -> io::Result<()> {
    std::process::Command::new(exe).arg(format!("{AFTER_ARG}{}", std::process::id())).spawn().map(drop)
}

/// Every start: delete leftover `.old` files next to the exe and the staging folder (failures
/// are ignored: a file still in use goes next time, or with the next swap).
pub fn cleanup(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(install) = std::env::current_exe().ok().as_deref().and_then(Path::parent) {
        remove_old(install);
    }
    if let Ok(local) = app.path().app_local_data_dir() {
        let _ = fs::remove_dir_all(local.join(STAGING));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A fresh folder with `install/` (the old files) and `staging/` (the new ones).
    fn setup(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("kasnak-file-update-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (install, staging) = (root.join("install"), root.join("staging"));
        fs::create_dir_all(&install).unwrap();
        fs::create_dir_all(&staging).unwrap();
        for f in FILES {
            fs::write(install.join(f), format!("old {f}")).unwrap();
            fs::write(staging.join(f), format!("new {f}")).unwrap();
        }
        fs::write(install.join("uninstall.exe"), "uninstaller").unwrap();
        (root, install, staging)
    }

    fn contents(dir: &Path) -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_file())
            .map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read_to_string(e.path()).unwrap()))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn swap_replaces_every_file_and_keeps_the_old_ones_until_cleanup() {
        let (root, install, staging) = setup("ok");
        swap(&staging, &install).unwrap();
        for f in FILES {
            assert_eq!(fs::read_to_string(install.join(f)).unwrap(), format!("new {f}"));
            assert_eq!(fs::read_to_string(install.join(format!("{f}.old"))).unwrap(), format!("old {f}"));
        }
        assert_eq!(fs::read_to_string(install.join("uninstall.exe")).unwrap(), "uninstaller");
        remove_old(&install);
        assert_eq!(contents(&install).len(), FILES.len() + 1, "only the files and uninstall.exe stay");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_failure_mid_swap_puts_every_file_back() {
        let (root, install, staging) = setup("fail");
        let before = contents(&install);
        fs::remove_file(staging.join(FILES[1])).unwrap(); // the second copy fails
        assert!(swap(&staging, &install).is_err());
        assert_eq!(contents(&install), before, "originals intact, no .old left");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rollback_after_a_complete_swap_restores_the_originals() {
        let (root, install, staging) = setup("rollback");
        let before = contents(&install);
        swap(&staging, &install).unwrap().rollback();
        assert_eq!(contents(&install), before);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn an_old_file_that_cannot_be_deleted_gets_a_numbered_name() {
        let (root, install, staging) = setup("stuck");
        // A directory can't be removed by remove_file: stands in for a DLL still loaded.
        fs::create_dir(install.join(format!("{}.old", FILES[2]))).unwrap();
        fs::write(install.join(format!("{}.old", FILES[0])), "stale").unwrap();
        swap(&staging, &install).unwrap();
        assert_eq!(
            fs::read_to_string(install.join(format!("{}.old", FILES[0]))).unwrap(),
            format!("old {}", FILES[0])
        );
        assert_eq!(
            fs::read_to_string(install.join(format!("{}.1.old", FILES[2]))).unwrap(),
            format!("old {}", FILES[2])
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_missing_live_file_is_added_and_removed_again_on_rollback() {
        let (root, install, staging) = setup("missing");
        fs::remove_file(install.join(FILES[2])).unwrap();
        let before = contents(&install);
        swap(&staging, &install).unwrap().rollback();
        assert_eq!(contents(&install), before);
        let _ = fs::remove_dir_all(root);
    }

    fn zip_of(names: &[&str]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for n in names {
            w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(format!("zip {n}").as_bytes()).unwrap();
        }
        w.finish().unwrap().into_inner()
    }

    #[test]
    fn extract_takes_exactly_the_program_files() {
        let (root, _, staging) = setup("extract");
        fs::write(staging.join("leftover.txt"), "x").unwrap();
        extract(&zip_of(&["kasnak_thumbnail.dll", "kasnak-desktop.exe", "kasnak-mcp.exe"]), &staging)
            .unwrap();
        let expected: Vec<(String, String)> =
            FILES.iter().map(|f| (f.to_string(), format!("zip {f}"))).collect();
        assert_eq!(contents(&staging), expected, "emptied first, then the three files");
        let bad: [&[&str]; 3] = [
            &FILES[..2],
            &[FILES[0], FILES[1], FILES[2], "evil.dll"],
            &["../kasnak-desktop.exe", FILES[1], FILES[2]],
        ];
        for bad in bad {
            assert!(extract(&zip_of(bad), &staging).is_err(), "{bad:?}");
        }
        assert!(extract(b"not a zip", &staging).is_err());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn only_the_apply_argument_takes_the_apply_path() {
        let args = |a: &[&str]| a.iter().map(OsString::from).collect::<Vec<_>>();
        assert_eq!(apply_from_args(&args(&["kasnak-desktop.exe"])), None);
        assert_eq!(apply_from_args(&args(&["kasnak-desktop.exe", "design.kas"])), None);
        assert_eq!(apply_from_args(&args(&["kasnak-desktop.exe", APPLY_ARG, "only-staging"])), Some(2));
    }
}
