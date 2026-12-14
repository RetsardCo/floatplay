use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT,
    POINT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmFlush,
    DwmSetWindowAttribute,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
#[cfg(debug_assertions)]
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
#[cfg(not(debug_assertions))]
use windows_sys::Win32::System::Threading::CreateMutexW;
#[cfg(debug_assertions)]
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentProcess};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CREATESTRUCTW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, FindWindowW, GWL_EXSTYLE, GWLP_USERDATA, GetCursorPos,
    GetSystemMetrics, GetWindowLongPtrW, HICON, ICON_BIG, ICON_SMALL, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTCOLOR, LR_SHARED, LWA_ALPHA, LoadIconW, LoadImageW, MF_CHECKED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, PostMessageW, RegisterClassExW, RegisterWindowMessageW, SM_CXICON,
    SM_CXSMICON, SM_CYICON, SM_CYSMICON, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, UnregisterClassW,
    WM_CLOSE, WM_ENDSESSION, WM_HOTKEY, WM_LBUTTONUP, WM_NCCREATE, WM_NULL, WM_QUERYENDSESSION,
    WM_RBUTTONUP, WM_SETICON, WM_USER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};
use winit::event_loop::EventLoopProxy;

use super::AppEvent;

const HELPER_CLASS: &str = "FloatPlayHelperWnd";
const MUTEX_NAME: &str = "Local\\FloatPlay_SingleInstance";
const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE_NAME: &str = "FloatPlay";

const WM_APP_TRAY: u32 = WM_USER + 1;
const WM_APP_SHOW: u32 = WM_USER + 2;
const HOTKEY_ID: i32 = 1;
const HOTKEY_GHOST_ID: i32 = 2;

const CMD_SHOW_HIDE: u32 = 1001;
const CMD_GAME_RUNNER: u32 = 1002;
const CMD_GAME_PUZZLE: u32 = 1003;
const CMD_GAME_MERGE: u32 = 1004;
const CMD_TOGGLE_PIN: u32 = 1005;
const CMD_TOGGLE_AUTOSTART: u32 = 1006;
const CMD_QUIT: u32 = 1007;
const CMD_TOGGLE_GHOST: u32 = 1008;
const CMD_GAME_CHESS: u32 = 1009;
const CMD_OPACITY_100: u32 = 1010;
const CMD_OPACITY_75: u32 = 1011;
const CMD_OPACITY_50: u32 = 1012;
const CMD_OPACITY_30: u32 = 1013;
const CMD_CHOOSE_PUZZLE_IMAGE: u32 = 1014;

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    /// Claims a process-wide named mutex. If another instance exists, signals it to show and returns `None`.
    pub fn acquire() -> Option<Self> {
        let name = wide_null(MUTEX_NAME);
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Some(Self { handle: null_mut() });
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            let class = wide_null(HELPER_CLASS);
            let existing = unsafe { FindWindowW(class.as_ptr(), null()) };
            if !existing.is_null() {
                unsafe {
                    PostMessageW(existing, WM_APP_SHOW, 0, 0);
                }
            }
            unsafe {
                CloseHandle(handle);
            }
            return None;
        }
        Some(Self { handle })
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                CloseHandle(self.handle);
            }
        }
    }
}

/// Shared lock-free state read when constructing the tray popup menu.
pub struct TrayMenuState {
    pub visible: AtomicBool,
    pub pinned: AtomicBool,
    pub ghost_mode: AtomicBool,
    pub opacity_pct: AtomicU8,
    pub active_game: AtomicU8,
}

impl Default for TrayMenuState {
    fn default() -> Self {
        Self {
            visible: AtomicBool::new(true),
            pinned: AtomicBool::new(true),
            ghost_mode: AtomicBool::new(false),
            opacity_pct: AtomicU8::new(100),
            active_game: AtomicU8::new(0),
        }
    }
}

struct HelperState {
    proxy: EventLoopProxy<AppEvent>,
    menu_state: Arc<TrayMenuState>,
    taskbar_created_msg: u32,
    hicon: HICON,
    owns_icon: bool,
}

pub struct WinPlatform {
    hwnd: HWND,
    hinstance: HINSTANCE,
    hotkey_registered: bool,
    ghost_hotkey_registered: bool,
    state_ptr: *mut HelperState,
}

impl WinPlatform {
    pub fn new(
        proxy: EventLoopProxy<AppEvent>,
        menu_state: Arc<TrayMenuState>,
    ) -> Result<Self, String> {
        let hinstance = unsafe { GetModuleHandleW(null()) } as HINSTANCE;
        let class_name = wide_null(HELPER_CLASS);
        let taskbar_msg_name = wide_null("TaskbarCreated");
        let taskbar_created_msg = unsafe { RegisterWindowMessageW(taskbar_msg_name.as_ptr()) };

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(helper_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: null_mut(),
        };

        let atom = unsafe { RegisterClassExW(&wc) };
        if atom == 0 {
            return Err("RegisterClassExW failed for FloatPlayHelperWnd".into());
        }

        // Load embedded resource icon #1 sized for current DPI tray metric, fallback to generic app icon.
        let tray_w = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        let tray_h = unsafe { GetSystemMetrics(SM_CYSMICON) }.max(16);
        let loaded_icon = unsafe {
            LoadImageW(
                hinstance,
                std::ptr::without_provenance::<u16>(1),
                IMAGE_ICON,
                tray_w,
                tray_h,
                LR_DEFAULTCOLOR,
            )
        };
        let (hicon, owns_icon) = if !loaded_icon.is_null() {
            (loaded_icon as HICON, true)
        } else {
            (unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }, false)
        };

        let state = Box::new(HelperState {
            proxy,
            menu_state,
            taskbar_created_msg,
            hicon,
            owns_icon,
        });
        let state_ptr = Box::into_raw(state);

        let title = wide_null("FloatPlayHelper");
        // Invisible top-level window (NOT HWND_MESSAGE) so FindWindowW and TaskbarCreated both work.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name.as_ptr(),
                title.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                hinstance,
                state_ptr as *const c_void,
            )
        };
        if hwnd.is_null() {
            unsafe {
                let boxed = Box::from_raw(state_ptr);
                if boxed.owns_icon && !boxed.hicon.is_null() {
                    DestroyIcon(boxed.hicon);
                }
                UnregisterClassW(class_name.as_ptr(), hinstance);
            }
            return Err("CreateWindowExW failed for FloatPlayHelperWnd".into());
        }

        add_tray_icon(hwnd, hicon);

        let hotkey_ok = unsafe {
            RegisterHotKey(
                hwnd,
                HOTKEY_ID,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                b'G' as u32,
            ) != 0
        };
        if !hotkey_ok {
            eprintln!("Warning: RegisterHotKey Ctrl+Alt+G failed (may be in use by another app)");
        }
        let ghost_hotkey_ok = unsafe {
            RegisterHotKey(
                hwnd,
                HOTKEY_GHOST_ID,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                b'T' as u32,
            ) != 0
        };
        if !ghost_hotkey_ok {
            eprintln!("Warning: RegisterHotKey Ctrl+Alt+T failed (may be in use by another app)");
        }

        Ok(Self {
            hwnd,
            hinstance,
            hotkey_registered: hotkey_ok,
            ghost_hotkey_registered: ghost_hotkey_ok,
            state_ptr,
        })
    }
}

impl Drop for WinPlatform {
    fn drop(&mut self) {
        if self.hotkey_registered {
            unsafe {
                UnregisterHotKey(self.hwnd, HOTKEY_ID);
            }
        }
        if self.ghost_hotkey_registered {
            unsafe {
                UnregisterHotKey(self.hwnd, HOTKEY_GHOST_ID);
            }
        }
        remove_tray_icon(self.hwnd);
        if !self.hwnd.is_null() {
            unsafe {
                DestroyWindow(self.hwnd);
            }
        }
        if !self.state_ptr.is_null() {
            unsafe {
                let boxed = Box::from_raw(self.state_ptr);
                if boxed.owns_icon && !boxed.hicon.is_null() {
                    DestroyIcon(boxed.hicon);
                }
            }
            self.state_ptr = null_mut();
        }
        let class_name = wide_null(HELPER_CLASS);
        unsafe {
            UnregisterClassW(class_name.as_ptr(), self.hinstance);
        }
    }
}

fn make_notify_icon_data(hwnd: HWND, hicon: HICON) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_APP_TRAY;
    nid.hIcon = hicon;
    let tip = "FloatPlay (Show: Ctrl+Alt+G | Ghost: Ctrl+Alt+T)";
    for (dst, src) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
        *dst = src;
    }
    nid
}

fn add_tray_icon(hwnd: HWND, hicon: HICON) {
    let nid = make_notify_icon_data(hwnd, hicon);
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = unsafe { zeroed() };
    nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

fn show_tray_menu(hwnd: HWND, state: &HelperState) {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }

    let visible = state.menu_state.visible.load(Ordering::Relaxed);
    let pinned = state.menu_state.pinned.load(Ordering::Relaxed);
    let ghost = state.menu_state.ghost_mode.load(Ordering::Relaxed);
    let opacity_pct = state.menu_state.opacity_pct.load(Ordering::Relaxed);
    let game = state.menu_state.active_game.load(Ordering::Relaxed);
    let autostart = is_autostart_enabled();

    let append_str = |target_menu, id: u32, text: &str, checked: bool| {
        let w = wide_null(text);
        let flags = MF_STRING | if checked { MF_CHECKED } else { 0 };
        unsafe {
            AppendMenuW(target_menu, flags, id as usize, w.as_ptr());
        }
    };
    let append_sep = || unsafe {
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
    };

    append_str(
        menu,
        CMD_SHOW_HIDE,
        if visible {
            "Hide FloatPlay"
        } else {
            "Show FloatPlay"
        },
        false,
    );
    append_sep();
    append_str(menu, CMD_GAME_RUNNER, "Runner", game == 0);
    append_str(menu, CMD_GAME_PUZZLE, "Sliding Puzzle", game == 1);
    append_str(menu, CMD_GAME_MERGE, "2048 Merge", game == 2);
    append_str(menu, CMD_GAME_CHESS, "Chess", game == 3);
    append_sep();
    append_str(
        menu,
        CMD_CHOOSE_PUZZLE_IMAGE,
        "Choose Puzzle Image...",
        false,
    );
    append_sep();
    append_str(menu, CMD_TOGGLE_PIN, "Always on top", pinned);
    append_str(
        menu,
        CMD_TOGGLE_GHOST,
        "Ghost Mode (Click-through)\tCtrl+Alt+T",
        ghost,
    );

    let opacity_menu = unsafe { CreatePopupMenu() };
    if !opacity_menu.is_null() {
        append_str(
            opacity_menu,
            CMD_OPACITY_100,
            "100% (Solid)",
            opacity_pct == 100,
        );
        append_str(opacity_menu, CMD_OPACITY_75, "75%", opacity_pct == 75);
        append_str(opacity_menu, CMD_OPACITY_50, "50%", opacity_pct == 50);
        append_str(opacity_menu, CMD_OPACITY_30, "30%", opacity_pct == 30);
        let label = wide_null("Opacity");
        unsafe {
            AppendMenuW(menu, MF_POPUP, opacity_menu as usize, label.as_ptr());
        }
    }

    append_str(menu, CMD_TOGGLE_AUTOSTART, "Start with Windows", autostart);
    append_sep();
    append_str(menu, CMD_QUIT, "Quit", false);

    let mut pt = POINT { x: 0, y: 0 };
    unsafe {
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            hwnd,
            null(),
        );
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);

        let ev = match cmd as u32 {
            CMD_SHOW_HIDE => Some(AppEvent::ToggleVisible),
            CMD_GAME_RUNNER => Some(AppEvent::SelectGame(0)),
            CMD_GAME_PUZZLE => Some(AppEvent::SelectGame(1)),
            CMD_GAME_MERGE => Some(AppEvent::SelectGame(2)),
            CMD_GAME_CHESS => Some(AppEvent::SelectGame(3)),
            CMD_CHOOSE_PUZZLE_IMAGE => Some(AppEvent::ChoosePuzzleImage),
            CMD_TOGGLE_PIN => Some(AppEvent::TogglePin),
            CMD_TOGGLE_GHOST => Some(AppEvent::ToggleGhostMode),
            CMD_OPACITY_100 => Some(AppEvent::SetOpacity(100)),
            CMD_OPACITY_75 => Some(AppEvent::SetOpacity(75)),
            CMD_OPACITY_50 => Some(AppEvent::SetOpacity(50)),
            CMD_OPACITY_30 => Some(AppEvent::SetOpacity(30)),
            CMD_TOGGLE_AUTOSTART => Some(AppEvent::ToggleAutostart),
            CMD_QUIT => Some(AppEvent::SaveAndQuit),
            _ => None,
        };
        if let Some(ev) = ev {
            let _ = state.proxy.send_event(ev);
        }
    }
}

unsafe extern "system" fn helper_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = unsafe { &*(lparam as *const CREATESTRUCTW) };
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const HelperState;
    if !ptr.is_null() {
        let state = unsafe { &*ptr };
        if msg == state.taskbar_created_msg && state.taskbar_created_msg != 0 {
            add_tray_icon(hwnd, state.hicon);
            return 0;
        }
        match msg {
            WM_APP_TRAY => {
                let mouse_msg = (lparam as usize & 0xFFFF) as u32;
                if mouse_msg == WM_LBUTTONUP {
                    let _ = state.proxy.send_event(AppEvent::ToggleVisible);
                } else if mouse_msg == WM_RBUTTONUP {
                    show_tray_menu(hwnd, state);
                }
                return 0;
            }
            WM_APP_SHOW => {
                let _ = state.proxy.send_event(AppEvent::ShowWindow);
                return 0;
            }
            WM_HOTKEY if wparam as i32 == HOTKEY_ID => {
                let _ = state.proxy.send_event(AppEvent::ToggleVisible);
                return 0;
            }
            WM_HOTKEY if wparam as i32 == HOTKEY_GHOST_ID => {
                let _ = state.proxy.send_event(AppEvent::ToggleGhostMode);
                return 0;
            }
            WM_CLOSE => {
                let _ = state.proxy.send_event(AppEvent::SaveAndQuit);
                return 0;
            }
            WM_QUERYENDSESSION => {
                return 1;
            }
            WM_ENDSESSION if wparam != 0 => {
                let _ = state.proxy.send_event(AppEvent::SaveAndQuit);
                return 0;
            }
            _ => {}
        }
    }

    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Applies Windows 11 rounded corners, FloatPlay midnight border color, and embedded app icons.
pub fn apply_window_style(hwnd_raw: isize) {
    let hwnd = hwnd_raw as HWND;
    let pref = DWMWCP_ROUND;
    let border_bgr: u32 = 0x0052_3B33; // COLORREF BGR for #333B52
    unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            &pref as *const i32 as *const c_void,
            size_of::<i32>() as u32,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            &border_bgr as *const u32 as *const c_void,
            size_of::<u32>() as u32,
        );

        let hinstance = GetModuleHandleW(null()) as HINSTANCE;
        let sm_w = GetSystemMetrics(SM_CXSMICON).max(16);
        let sm_h = GetSystemMetrics(SM_CYSMICON).max(16);
        let lg_w = GetSystemMetrics(SM_CXICON).max(32);
        let lg_h = GetSystemMetrics(SM_CYICON).max(32);

        for (icon_slot, cx, cy) in [(ICON_SMALL, sm_w, sm_h), (ICON_BIG, lg_w, lg_h)] {
            let icon_handle = LoadImageW(
                hinstance,
                std::ptr::without_provenance::<u16>(1),
                IMAGE_ICON,
                cx,
                cy,
                LR_DEFAULTCOLOR | LR_SHARED,
            );
            if !icon_handle.is_null() {
                SendMessageW(hwnd, WM_SETICON, icon_slot as WPARAM, icon_handle as LPARAM);
            }
        }
    }
}

/// Computes effective opacity percentage. Ghost Mode automatically dims solid (100%) windows to 45%.
pub fn effective_opacity_pct(opacity_pct: u8, ghost_mode: bool) -> u8 {
    if ghost_mode && opacity_pct >= 100 {
        45
    } else {
        opacity_pct.clamp(20, 100)
    }
}

/// Applies Win32 layered transparency (`WS_EX_LAYERED` + `LWA_ALPHA`) and optional click-through (`WS_EX_TRANSPARENT`).
pub fn apply_transparency(hwnd_raw: isize, opacity_pct: u8, ghost_mode: bool) {
    let hwnd = hwnd_raw as HWND;
    let eff = effective_opacity_pct(opacity_pct, ghost_mode);
    let layered_bit = WS_EX_LAYERED as isize;
    let trans_bit = WS_EX_TRANSPARENT as isize;

    unsafe {
        let cur_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new_ex = if !ghost_mode && eff >= 100 {
            cur_ex & !(layered_bit | trans_bit)
        } else {
            let with_layered = cur_ex | layered_bit;
            if ghost_mode {
                with_layered | trans_bit
            } else {
                with_layered & !trans_bit
            }
        };

        if new_ex != cur_ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new_ex);
        }

        if ghost_mode || eff < 100 {
            let alpha = ((u16::from(eff) * 255) / 100).min(255) as u8;
            SetLayeredWindowAttributes(hwnd, 0, alpha, LWA_ALPHA);
        }

        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED | SWP_NOACTIVATE,
        );
    }
}

/// Syncs with the Windows Desktop Window Manager compositor. Returns `true` if DwmFlush succeeded.
pub fn dwm_flush() -> bool {
    unsafe { DwmFlush() == 0 }
}

/// Returns current private memory usage in bytes (equivalent to Task Manager Private Bytes).
#[cfg(debug_assertions)]
pub fn private_memory_bytes() -> u64 {
    let mut pmc: PROCESS_MEMORY_COUNTERS_EX = unsafe { zeroed() };
    pmc.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
            pmc.cb,
        )
    };
    if ok != 0 { pmc.PrivateUsage as u64 } else { 0 }
}

fn autostart_command_for(exe: &std::path::Path) -> String {
    format!("\"{}\" --hidden", exe.display())
}

fn read_autostart_value() -> Option<String> {
    let subkey = wide_null(RUN_SUBKEY);
    let value_name = wide_null(RUN_VALUE_NAME);
    let mut hkey: HKEY = null_mut();
    let res = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
    if res != 0 {
        return None;
    }

    let mut reg_type: u32 = 0;
    let mut cb_data: u32 = 0;
    let query = unsafe {
        RegQueryValueExW(
            hkey,
            value_name.as_ptr(),
            null(),
            &mut reg_type,
            null_mut(),
            &mut cb_data,
        )
    };
    let value = if query == 0 && reg_type == REG_SZ && cb_data > 2 && cb_data <= 65_536 {
        let mut buf = vec![0u16; (cb_data as usize).div_ceil(2)];
        let mut read_bytes = (buf.len() * size_of::<u16>()) as u32;
        let rc2 = unsafe {
            RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                null(),
                &mut reg_type,
                buf.as_mut_ptr() as *mut u8,
                &mut read_bytes,
            )
        };
        if rc2 == 0 && reg_type == REG_SZ {
            let wchar_len = (read_bytes as usize / size_of::<u16>()).min(buf.len());
            let slice = &buf[..wchar_len];
            let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
            String::from_utf16(&slice[..end])
                .ok()
                .filter(|s| !s.is_empty())
        } else {
            None
        }
    } else {
        None
    };

    unsafe {
        RegCloseKey(hkey);
    }
    value
}

pub fn is_autostart_enabled() -> bool {
    read_autostart_value().is_some()
}

pub fn ensure_autostart_enabled() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let expected = autostart_command_for(&exe);
    if read_autostart_value().as_deref() == Some(expected.as_str()) {
        return Ok(());
    }
    set_autostart(true)
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let subkey = wide_null(RUN_SUBKEY);
    let value_name = wide_null(RUN_VALUE_NAME);
    let mut hkey: HKEY = null_mut();
    let res = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if res != 0 {
        return Err(format!("RegOpenKeyExW failed: {res}"));
    }

    let result = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd = autostart_command_for(&exe);
        let wide = wide_null(&cmd);
        let bytes_len = (wide.len() * size_of::<u16>()) as u32;
        let rc = unsafe {
            RegSetValueExW(
                hkey,
                value_name.as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr() as *const u8,
                bytes_len,
            )
        };
        if rc == 0 {
            Ok(())
        } else {
            Err(format!("RegSetValueExW failed: {rc}"))
        }
    } else {
        let rc = unsafe { RegDeleteValueW(hkey, value_name.as_ptr()) };
        // ERROR_FILE_NOT_FOUND (2) means already removed.
        if rc == 0 || rc == 2 {
            Ok(())
        } else {
            Err(format!("RegDeleteValueW failed: {rc}"))
        }
    };

    unsafe {
        RegCloseKey(hkey);
    }
    result
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{autostart_command_for, effective_opacity_pct};

    #[test]
    fn effective_opacity_respects_ghost_and_clamping() {
        assert_eq!(effective_opacity_pct(100, false), 100);
        assert_eq!(effective_opacity_pct(100, true), 45);
        assert_eq!(effective_opacity_pct(75, false), 75);
        assert_eq!(effective_opacity_pct(30, true), 30);
        assert_eq!(effective_opacity_pct(5, false), 20);
    }

    #[test]
    fn autostart_command_quotes_exe_path_and_passes_hidden() {
        assert_eq!(
            autostart_command_for(Path::new(r"C:\My Apps\floatplay.exe")),
            "\"C:\\My Apps\\floatplay.exe\" --hidden"
        );
    }
}
