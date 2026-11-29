//! The exe installs itself: run from anywhere else (Downloads, desktop), it offers to install or
//! update the copy in `%LOCALAPPDATA%\Programs\Buds Control`, with a Start-menu shortcut and an
//! entry in Settings -> Apps. Run from there, it just starts. `--uninstall` removes it again.

use std::path::{Path, PathBuf};
use std::process::Command;

use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
use windows_sys::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, REG_SZ};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDCANCEL, IDNO, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_YESNO, MB_YESNOCANCEL,
};

const APP: &str = "Buds Control";
/// The Settings > Apps entry; a test install (BUDS_INSTALL_DIR set) uses its own entry.
fn uninstall_key() -> &'static str {
    if std::env::var_os("BUDS_INSTALL_DIR").is_some() {
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\BudsControlTest"
    } else {
        "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\BudsControl"
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Where the app lives once installed. `BUDS_INSTALL_DIR` overrides it (used for testing).
pub fn install_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("BUDS_INSTALL_DIR") {
        return PathBuf::from(d);
    }
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Programs").join(APP)
}

pub fn installed_exe() -> PathBuf {
    install_dir().join(format!("{APP}.exe"))
}

fn start_menu_shortcut() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("Microsoft\\Windows\\Start Menu\\Programs").join(format!("{APP}.lnk"))
}

fn same_file(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase();
    norm(a) == norm(b)
}

/// True when this process is the installed copy.
pub fn running_installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| same_file(&exe, &installed_exe()))
}

/// The file version embedded in an exe (see build.rs), e.g. "1.3.0".
pub fn file_version(exe: &Path) -> Option<String> {
    let path = wide(&exe.to_string_lossy());
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr() as *mut _) == 0 {
            return None;
        }
        let mut info: *mut VS_FIXEDFILEINFO = std::ptr::null_mut();
        let mut len = 0u32;
        if VerQueryValueW(data.as_ptr() as *const _, wide("\\").as_ptr(), &mut info as *mut _ as *mut _, &mut len) == 0
            || info.is_null()
        {
            return None;
        }
        let (ms, ls) = ((*info).dwFileVersionMS, (*info).dwFileVersionLS);
        Some(format!("{}.{}.{}", ms >> 16, ms & 0xFFFF, ls >> 16))
    }
}

fn ask(text: &str, flags: u32) -> i32 {
    let (t, m) = (wide(APP), wide(text));
    unsafe { MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), flags) }
}

pub enum Startup {
    /// Keep going and run this copy.
    Run,
    /// Something else was started (or nothing should run); exit now.
    Exit,
}

/// Decide what to do when the exe starts outside its install folder.
pub fn on_startup() -> Startup {
    if running_installed() || std::env::args().any(|a| a == "--portable") {
        return Startup::Run;
    }
    // `--install`: install or update without asking (for scripts).
    if std::env::args().any(|a| a == "--install") {
        return match install() {
            Ok(exe) => {
                let _ = Command::new(exe).arg("--tray").spawn();
                Startup::Exit
            }
            Err(e) => {
                eprintln!("install failed: {e}");
                Startup::Exit
            }
        };
    }
    let this = crate::updater::CURRENT;
    let target = installed_exe();
    let installed = target.exists().then(|| file_version(&target)).flatten();
    match installed {
        // The installed copy is the same or newer: open that one instead.
        Some(v) if !crate::updater::is_newer(this, &v) => {
            let _ = Command::new(&target).spawn();
            Startup::Exit
        }
        _ => {
            let text = match &installed {
                Some(v) => format!(
                    "Buds Control {v} is installed on this PC.\n\nUpdate it to {this}?\n\nYes: update and start it.\nNo: just run this copy, without installing."
                ),
                None => format!(
                    "Install Buds Control {this} on this PC?\n\nYes: install it (Start menu, and Settings > Apps to uninstall) and start it.\nNo: just run it from here, without installing."
                ),
            };
            match ask(&text, MB_YESNOCANCEL | MB_ICONQUESTION) {
                IDYES => match install() {
                    Ok(exe) => {
                        let _ = Command::new(exe).spawn();
                        Startup::Exit
                    }
                    Err(e) => {
                        ask(&format!("Couldn't install Buds Control: {e}\n\nIt will run from here instead."), MB_ICONINFORMATION);
                        Startup::Run
                    }
                },
                IDNO => Startup::Run,
                IDCANCEL | _ => Startup::Exit,
            }
        }
    }
}

/// Copy this exe into the install folder (closing a running copy first), add the shortcut and
/// the Settings > Apps entry. Returns the installed exe.
pub fn install() -> Result<PathBuf, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = install_dir();
    let target = installed_exe();
    std::fs::create_dir_all(&dir).map_err(|e| format!("couldn't create {}: {e}", dir.display()))?;
    crate::tray::close_running_instance();
    // The old exe can stay locked for a moment after its process exits.
    let mut last = String::new();
    for _ in 0..20 {
        match std::fs::copy(&me, &target) {
            Ok(_) => {
                last.clear();
                break;
            }
            Err(e) => {
                last = e.to_string();
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    if !last.is_empty() {
        return Err(format!("couldn't copy the app: {last}"));
    }
    let _ = std::fs::remove_file(target.with_extension("exe.old"));
    if let Err(e) = create_shortcut(&target, &start_menu_shortcut()) {
        eprintln!("shortcut: {e}");
    }
    register_uninstall(&target);
    Ok(target)
}

fn create_shortcut(target: &Path, lnk: &Path) -> windows::core::Result<()> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.SetPath(&HSTRING::from(target.as_os_str()))?;
        if let Some(dir) = target.parent() {
            link.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
        }
        link.SetDescription(&HSTRING::from("Control realme earbuds"))?;
        link.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_os_str()), true)
    }
}

fn set_str(name: &str, value: &str) {
    let (k, n, v) = (wide(uninstall_key()), wide(name), wide(value));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, v.as_ptr() as _, (v.len() * 2) as u32);
    }
}

fn set_dword(name: &str, value: u32) {
    let (k, n) = (wide(uninstall_key()), wide(name));
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_DWORD, &value as *const u32 as _, 4);
    }
}

/// The entry in Settings > Apps (per user, no admin rights needed).
fn register_uninstall(exe: &Path) {
    let exe_s = exe.display().to_string();
    set_str("DisplayName", APP);
    set_str("DisplayVersion", crate::updater::CURRENT);
    set_str("Publisher", "aadhi220");
    set_str("DisplayIcon", &exe_s);
    set_str("InstallLocation", &install_dir().display().to_string());
    set_str("UninstallString", &format!("\"{exe_s}\" --uninstall"));
    set_str("URLInfoAbout", &format!("https://github.com/{}", crate::updater::REPO));
    set_dword("NoModify", 1);
    set_dword("NoRepair", 1);
    let kb = std::fs::metadata(exe).map_or(0, |m| (m.len() / 1024) as u32);
    set_dword("EstimatedSize", kb);
}

/// Keep the version shown in Settings > Apps current after an in-app update.
pub fn refresh_registration() {
    if running_installed() {
        if let Ok(exe) = std::env::current_exe() {
            register_uninstall(&exe);
        }
    }
}

/// `--uninstall`: remove the app, its shortcut, the Settings > Apps entry and "start with Windows".
/// Settings and battery history in %APPDATA%\BudsControl are kept.
pub fn uninstall() {
    // `--yes`: don't ask (for scripts).
    let quiet = std::env::args().any(|a| a == "--yes");
    if !quiet
        && ask("Uninstall Buds Control from this PC?\n\nYour settings and battery history are kept.", MB_YESNO | MB_ICONQUESTION)
            != IDYES
    {
        return;
    }
    crate::tray::close_running_instance();
    crate::tray::set_autostart(false);
    let _ = std::fs::remove_file(start_menu_shortcut());
    let k = wide(uninstall_key());
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, k.as_ptr());
    }
    // This exe is running, so the folder is removed by a short-lived helper once we've exited.
    let dir = install_dir();
    if dir.exists() {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = Command::new("cmd")
            .args(["/c", "ping", "127.0.0.1", "-n", "3", ">nul", "&", "rmdir", "/s", "/q"])
            .arg(&dir)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    if !quiet {
        ask("Buds Control was removed.", MB_ICONINFORMATION);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_versions() {
        assert!(installed_exe().ends_with("Buds Control.exe"));
        assert!(same_file(Path::new("C:\\Windows\\System32\\..\\notepad.exe"), Path::new("c:\\windows\\NOTEPAD.EXE")));
        // the test binary has no version resource; Windows' own exes do
        assert!(file_version(Path::new("C:\\Windows\\explorer.exe")).is_some());
    }
}
