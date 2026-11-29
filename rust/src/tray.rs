//! Notification-area (tray) icon with a menu, battery tooltip and pop-up alerts, plus
//! "start with Windows" and single-instance handling. Plain Win32; runs on the UI thread,
//! whose message loop (driven by the window toolkit) also delivers the tray messages.

use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, FindWindowExW, GetCursorPos,
    GetSystemMetrics, LoadIconW, LoadImageW, PostMessageW, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, TrackPopupMenu, HWND_MESSAGE, IDI_APPLICATION, IMAGE_ICON, MF_CHECKED, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, SM_CXSMICON, SM_CYSMICON, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, WM_APP, WM_LBUTTONUP,
    WM_RBUTTONUP, WNDCLASSW,
};

use crate::protocol::anc;

const CLASS: &str = "BudsControlTray";
const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW: u32 = WM_APP + 2;
/// Sent by the installer / uninstaller: quit so the exe can be replaced or removed.
const WM_QUIT_APP: u32 = WM_APP + 3;

#[derive(Debug, Clone, Copy)]
pub enum TrayEvent {
    Open,
    Anc(u8),
    FindBuds,
    ToggleAutostart,
    Quit,
}

#[derive(Default, Clone, Copy)]
pub struct MenuState {
    pub connected: bool,
    pub anc: Option<u8>,
}

static HANDLER: OnceLock<Box<dyn Fn(TrayEvent) + Send + Sync>> = OnceLock::new();
static MENU: Mutex<MenuState> = Mutex::new(MenuState { connected: false, anc: None });
static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
static ICON_DATA: Mutex<Option<SendableNid>> = Mutex::new(None);

struct SendableNid(NOTIFYICONDATAW);
// The struct only holds plain data and window/icon handles owned by this process.
unsafe impl Send for SendableNid {}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn copy_into(dst: &mut [u16], text: &str) {
    let w: Vec<u16> = text.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

/// If another copy is already running, ask it to show its window and return true.
/// Ask a running copy (another process) to quit, and wait for it; force it after 10 s.
pub fn close_running_instance() {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    const WAIT_TIMEOUT: u32 = 0x102;
    let class = wide(CLASS);
    unsafe {
        let hwnd = FindWindowExW(HWND_MESSAGE, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return;
        }
        let process = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, 0, pid);
        PostMessageW(hwnd, WM_QUIT_APP, 0, 0);
        if !process.is_null() {
            if WaitForSingleObject(process, 10_000) == WAIT_TIMEOUT {
                TerminateProcess(process, 0);
                WaitForSingleObject(process, 3_000);
            }
            CloseHandle(process);
        }
    }
}

pub fn signal_existing_instance() -> bool {
    let class = wide(CLASS);
    unsafe {
        let hwnd = FindWindowExW(HWND_MESSAGE, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
        if hwnd.is_null() {
            return false;
        }
        PostMessageW(hwnd, WM_SHOW, 0, 0);
    }
    true
}

pub struct Tray {
    _private: (),
}

impl Tray {
    pub fn create(handler: impl Fn(TrayEvent) + Send + Sync + 'static) -> Option<Self> {
        let _ = HANDLER.set(Box::new(handler));
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let class = wide(CLASS);
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: hinst,
                lpszClassName: class.as_ptr(),
                // SAFETY: all other fields are valid when zeroed.
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0,
                HWND_MESSAGE, std::ptr::null_mut(), hinst, std::ptr::null(),
            );
            if hwnd.is_null() {
                return None;
            }
            let _ = TASKBAR_CREATED.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));

            // Icon resource 1 is the app icon embedded by build.rs.
            let mut icon = LoadImageW(
                hinst, 1 as _, IMAGE_ICON, GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON), 0,
            );
            if icon.is_null() {
                icon = LoadIconW(std::ptr::null_mut(), IDI_APPLICATION) as _;
            }
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY;
            nid.hIcon = icon as _;
            copy_into(&mut nid.szTip, "Buds Control");
            Shell_NotifyIconW(NIM_ADD, &nid);
            *ICON_DATA.lock().unwrap() = Some(SendableNid(nid));
        }
        Some(Self { _private: () })
    }

    pub fn set_tooltip(&self, text: &str) {
        if let Some(SendableNid(nid)) = ICON_DATA.lock().unwrap().as_mut() {
            copy_into(&mut nid.szTip, text);
            nid.uFlags = NIF_TIP;
            unsafe { Shell_NotifyIconW(NIM_MODIFY, nid) };
        }
    }

    /// A Windows pop-up notification from the tray icon.
    pub fn notify(&self, title: &str, text: &str) {
        if let Some(SendableNid(nid)) = ICON_DATA.lock().unwrap().as_mut() {
            copy_into(&mut nid.szInfoTitle, title);
            copy_into(&mut nid.szInfo, text);
            nid.dwInfoFlags = NIIF_WARNING;
            nid.uFlags = NIF_INFO;
            unsafe { Shell_NotifyIconW(NIM_MODIFY, nid) };
        }
    }

    pub fn set_menu_state(&self, state: MenuState) {
        *MENU.lock().unwrap() = state;
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        if let Some(SendableNid(nid)) = ICON_DATA.lock().unwrap().take() {
            unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
        }
    }
}

fn emit(ev: TrayEvent) {
    if let Some(h) = HANDLER.get() {
        h(ev);
    }
}

fn show_menu(hwnd: HWND) {
    // SAFETY: plain Win32 menu calls on our own window, on the thread that owns it.
    unsafe {
    let state = *MENU.lock().unwrap();
    let menu = CreatePopupMenu();
    let add = |id: usize, text: &str, checked: bool, enabled: bool| {
        let flags = MF_STRING | if checked { MF_CHECKED } else { 0 } | if enabled { 0 } else { MF_GRAYED };
        AppendMenuW(menu, flags, id, wide(text).as_ptr());
    };
    add(1, "Open Buds Control", false, true);
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    add(10, "Noise control off", state.anc == Some(anc::OFF), state.connected);
    add(11, "Transparency", state.anc == Some(anc::TRANSPARENCY), state.connected);
    add(12, "Noise cancelling", state.anc == Some(anc::ON), state.connected);
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    add(20, "Find my buds…", false, state.connected);
    add(30, "Start with Windows", autostart_enabled(), true);
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    add(99, "Quit", false, true);

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd); // so the menu closes when clicking elsewhere
    let cmd = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | 0x0100 /* TPM_RETURNCMD */, pt.x, pt.y, 0, hwnd, std::ptr::null());
    DestroyMenu(menu);
    match cmd {
        1 => emit(TrayEvent::Open),
        10 => emit(TrayEvent::Anc(anc::OFF)),
        11 => emit(TrayEvent::Anc(anc::TRANSPARENCY)),
        12 => emit(TrayEvent::Anc(anc::ON)),
        20 => emit(TrayEvent::FindBuds),
        30 => emit(TrayEvent::ToggleAutostart),
        99 => emit(TrayEvent::Quit),
        _ => {}
    }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: called by Windows with valid arguments for our window.
    unsafe {
    match msg {
        WM_TRAY => match lparam as u32 {
            WM_LBUTTONUP => emit(TrayEvent::Open),
            WM_RBUTTONUP => show_menu(hwnd),
            _ => {}
        },
        WM_SHOW => emit(TrayEvent::Open),
        WM_QUIT_APP => emit(TrayEvent::Quit),
        m if Some(&m) == TASKBAR_CREATED.get() => {
            // Explorer restarted: put the icon back.
            if let Some(SendableNid(nid)) = ICON_DATA.lock().unwrap().as_mut() {
                nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
                Shell_NotifyIconW(NIM_ADD, nid);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wparam, lparam),
    }
    0
    }
}

// ------------------------------------------------------------------ start with Windows

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "Buds Control";

pub fn autostart_enabled() -> bool {
    let (key, val) = (wide(RUN_KEY), wide(RUN_VALUE));
    let mut size = 0u32;
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(),
                     std::ptr::null_mut(), &mut size) == 0
    }
}

/// Start hidden in the tray when Windows starts.
pub fn set_autostart(on: bool) {
    let (key, val) = (wide(RUN_KEY), wide(RUN_VALUE));
    unsafe {
        if on {
            let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
            let cmd = wide(&format!("\"{exe}\" --tray"));
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr(), REG_SZ, cmd.as_ptr() as _,
                            (cmd.len() * 2) as u32);
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), val.as_ptr());
        }
    }
}
