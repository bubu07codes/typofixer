use crate::corrector::{Intensity, IntensityConfig};
use crate::win_hook;
use std::cell::Cell;
use std::mem::size_of;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, GetSysColorBrush, COLOR_BTNFACE, DEFAULT_GUI_FONT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, GetCursorPos,
    GetDlgItem, LoadCursorW, LoadIconW, PostQuitMessage, RegisterClassW, SendMessageW,
    SetForegroundWindow, SetWindowTextW, ShowWindow, TrackPopupMenu, BS_AUTOCHECKBOX,
    BS_AUTORADIOBUTTON, BS_DEFPUSHBUTTON, BS_GROUPBOX, BS_PUSHBUTTON, ES_AUTOVSCROLL,
    ES_MULTILINE, ES_WANTRETURN, HMENU, IDC_ARROW, IDI_APPLICATION, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON,
    WINDOW_EX_STYLE, WM_ACTIVATE, WM_APP, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_RBUTTONUP, WM_SETFONT, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD, WS_GROUP,
    WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};

const WM_TRAYICON: u32 = WM_APP + 1;
const TRAY_ICON_ID: u32 = 1;

const ID_CHK_ENABLED: i32 = 101;
const ID_RAD_GENTLE: i32 = 102;
const ID_RAD_BALANCED: i32 = 103;
const ID_RAD_STRONG: i32 = 104;
const ID_RAD_MAX: i32 = 105;
const ID_CHK_3LETTER: i32 = 106;
const ID_CHK_DIST2: i32 = 107;
const ID_BTN_HIDE: i32 = 108;
const ID_BTN_IGNORE: i32 = 109;
const ID_BTN_FIXES: i32 = 110;
const ID_EDIT_PREVIEW: i32 = 111;
const ID_LBL_PREVIEW_STATUS: i32 = 112;
const ID_BTN_CLEAR: i32 = 113;
const ID_CHK_STARTUP: i32 = 114;

const ID_MENU_OPEN: usize = 201;
const ID_MENU_ENABLED: usize = 202;
const ID_MENU_GENTLE: usize = 203;
const ID_MENU_BALANCED: usize = 204;
const ID_MENU_STRONG: usize = 205;
const ID_MENU_MAX: usize = 206;
const ID_MENU_FIXES: usize = 207;
const ID_MENU_IGNORE: usize = 208;
const ID_MENU_FOLDER: usize = 209;
const ID_MENU_EXIT: usize = 210;

const BM_GETCHECK: u32 = 0x00F0;
const BM_SETCHECK: u32 = 0x00F1;

const DEFAULT_PREVIEW_HINT: &str = "Try typing: teh, windwos, imdietly + Space";

thread_local! {
    static MAIN_HWND: Cell<isize> = const { Cell::new(0) };
    static FIX_COUNT: Cell<u32> = const { Cell::new(0) };
}

pub fn notify_last_fix(orig: &str, corrected: &str) {
    let count = FIX_COUNT.with(|c| {
        let next = c.get().saturating_add(1);
        c.set(next);
        next
    });
    MAIN_HWND.with(|cell| {
        let raw = cell.get();
        if raw == 0 {
            return;
        }
        let hwnd = HWND(raw as *mut _);
        unsafe {
            set_label_text(
                hwnd,
                ID_LBL_PREVIEW_STATUS,
                &format!("Last fix: {orig} -> {corrected}  ({count} fixed)"),
            );
        }
    });
}

pub struct TrayHandle {
    hwnd: HWND,
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: TRAY_ICON_ID,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &mut nid);
        }
    }
}

unsafe fn load_app_icon() -> windows::Win32::UI::WindowsAndMessaging::HICON {
    let hinstance = GetModuleHandleW(None).unwrap_or_default();
    LoadIconW(hinstance, PCWSTR(1 as *const u16))
        .or_else(|_| LoadIconW(None, IDI_APPLICATION))
        .unwrap_or_default()
}

pub unsafe fn init(show_on_start: bool) -> TrayHandle {
    let hmodule = GetModuleHandleW(None).unwrap_or_default();
    let hinstance = hmodule.into();
    let class_name = w!("TypofixerSettingsWnd");

    let wc = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinstance,
        hIcon: load_app_icon(),
        hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
        hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
        lpszClassName: class_name,
        ..Default::default()
    };
    RegisterClassW(&wc);

    let hwnd = CreateWindowExW(
        WINDOW_EX_STYLE(0),
        class_name,
        w!("typofixer"),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
        180,
        180,
        640,
        380,
        None,
        None,
        hinstance,
        None,
    )
    .expect("Failed to create settings window");

    MAIN_HWND.with(|cell| cell.set(hwnd.0 as isize));

    create_controls(hwnd, hinstance);
    sync_controls_from_state(hwnd);

    let mut nid = make_nid(hwnd, win_hook::is_enabled());
    let _ = Shell_NotifyIconW(NIM_ADD, &mut nid);

    if show_on_start {
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
    }

    TrayHandle { hwnd }
}

unsafe fn create_controls(parent: HWND, hinstance: windows::Win32::Foundation::HINSTANCE) {
    let font = GetStockObject(DEFAULT_GUI_FONT);

    let make = |class: PCWSTR, text: PCWSTR, style: u32, x: i32, y: i32, w: i32, h: i32, id: i32| {
        let ctrl = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            text,
            windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(
                WS_CHILD.0 | WS_VISIBLE.0 | style,
            ),
            x,
            y,
            w,
            h,
            parent,
            HMENU(id as isize as *mut _),
            hinstance,
            None,
        )
        .unwrap_or_default();
        SendMessageW(ctrl, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        ctrl
    };

    make(
        w!("BUTTON"),
        w!("Settings"),
        BS_GROUPBOX as u32,
        12,
        10,
        280,
        276,
        0,
    );

    make(
        w!("BUTTON"),
        w!("Enable auto-correction"),
        BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0,
        24,
        32,
        250,
        22,
        ID_CHK_ENABLED,
    );

    make(
        w!("STATIC"),
        w!("Correction intensity:"),
        0,
        24,
        62,
        250,
        18,
        0,
    );

    make(
        w!("BUTTON"),
        w!("Gentle (minimal false positives)"),
        BS_AUTORADIOBUTTON as u32 | WS_GROUP.0 | WS_TABSTOP.0,
        34,
        84,
        240,
        20,
        ID_RAD_GENTLE,
    );
    make(
        w!("BUTTON"),
        w!("Balanced (default)"),
        BS_AUTORADIOBUTTON as u32,
        34,
        106,
        240,
        20,
        ID_RAD_BALANCED,
    );
    make(
        w!("BUTTON"),
        w!("Strong (more fixes)"),
        BS_AUTORADIOBUTTON as u32,
        34,
        128,
        240,
        20,
        ID_RAD_STRONG,
    );
    make(
        w!("BUTTON"),
        w!("Max (most aggressive)"),
        BS_AUTORADIOBUTTON as u32,
        34,
        150,
        240,
        20,
        ID_RAD_MAX,
    );

    make(
        w!("BUTTON"),
        w!("Fix 3-letter words (e.g. teh -> the)"),
        BS_AUTOCHECKBOX as u32 | WS_GROUP.0 | WS_TABSTOP.0,
        24,
        182,
        256,
        22,
        ID_CHK_3LETTER,
    );
    make(
        w!("BUTTON"),
        w!("Fix 2-character typos"),
        BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0,
        24,
        206,
        256,
        22,
        ID_CHK_DIST2,
    );
    make(
        w!("BUTTON"),
        w!("Start with Windows (minimized)"),
        BS_AUTOCHECKBOX as u32 | WS_TABSTOP.0,
        24,
        234,
        256,
        22,
        ID_CHK_STARTUP,
    );

    make(
        w!("BUTTON"),
        w!("Minimize to Tray"),
        BS_DEFPUSHBUTTON as u32 | WS_TABSTOP.0,
        12,
        298,
        112,
        28,
        ID_BTN_HIDE,
    );
    make(
        w!("BUTTON"),
        w!("Edit fixes.txt"),
        BS_PUSHBUTTON as u32 | WS_TABSTOP.0,
        130,
        298,
        80,
        28,
        ID_BTN_FIXES,
    );
    make(
        w!("BUTTON"),
        w!("Edit ignore.txt"),
        BS_PUSHBUTTON as u32 | WS_TABSTOP.0,
        214,
        298,
        78,
        28,
        ID_BTN_IGNORE,
    );

    make(
        w!("BUTTON"),
        w!("Live Preview"),
        BS_GROUPBOX as u32,
        304,
        10,
        308,
        276,
        0,
    );
    make(
        w!("STATIC"),
        w!("Type a typo + Space to test:"),
        0,
        318,
        34,
        210,
        18,
        0,
    );
    make(
        w!("BUTTON"),
        w!("Clear"),
        BS_PUSHBUTTON as u32 | WS_TABSTOP.0,
        544,
        30,
        54,
        22,
        ID_BTN_CLEAR,
    );
    make(
        w!("EDIT"),
        w!(""),
        WS_BORDER.0
            | WS_VSCROLL.0
            | WS_TABSTOP.0
            | (ES_MULTILINE as u32)
            | (ES_AUTOVSCROLL as u32)
            | (ES_WANTRETURN as u32),
        318,
        58,
        280,
        186,
        ID_EDIT_PREVIEW,
    );
    make(
        w!("STATIC"),
        w!("Try typing: teh, windwos, imdietly + Space"),
        0,
        318,
        254,
        280,
        22,
        ID_LBL_PREVIEW_STATUS,
    );

    make(
        w!("STATIC"),
        w!("Saved in %APPDATA%\\typofixer"),
        0,
        304,
        304,
        308,
        18,
        0,
    );
}

unsafe fn set_label_text(hwnd: HWND, id: i32, text: &str) {
    if let Ok(ctrl) = GetDlgItem(hwnd, id) {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = SetWindowTextW(ctrl, PCWSTR(wide.as_ptr()));
    }
}

unsafe fn set_checked(hwnd: HWND, id: i32, checked: bool) {
    if let Ok(ctrl) = GetDlgItem(hwnd, id) {
        SendMessageW(ctrl, BM_SETCHECK, WPARAM(usize::from(checked)), LPARAM(0));
    }
}

unsafe fn is_checked(hwnd: HWND, id: i32) -> bool {
    if let Ok(ctrl) = GetDlgItem(hwnd, id) {
        SendMessageW(ctrl, BM_GETCHECK, WPARAM(0), LPARAM(0)).0 == 1
    } else {
        false
    }
}

unsafe fn sync_controls_from_state(hwnd: HWND) {
    let enabled = win_hook::is_enabled();
    let cfg = win_hook::current_config();

    set_checked(hwnd, ID_CHK_ENABLED, enabled);
    set_checked(hwnd, ID_RAD_GENTLE, cfg.intensity == Intensity::Gentle);
    set_checked(hwnd, ID_RAD_BALANCED, cfg.intensity == Intensity::Balanced);
    set_checked(hwnd, ID_RAD_STRONG, cfg.intensity == Intensity::Strong);
    set_checked(hwnd, ID_RAD_MAX, cfg.intensity == Intensity::Max);
    set_checked(hwnd, ID_CHK_3LETTER, cfg.fix_3_letter_words);
    set_checked(hwnd, ID_CHK_DIST2, cfg.fix_distance_2);
    set_checked(hwnd, ID_CHK_STARTUP, win_hook::is_startup_enabled());
}

unsafe fn apply_from_controls(hwnd: HWND) {
    let enabled = is_checked(hwnd, ID_CHK_ENABLED);
    let intensity = if is_checked(hwnd, ID_RAD_GENTLE) {
        Intensity::Gentle
    } else if is_checked(hwnd, ID_RAD_STRONG) {
        Intensity::Strong
    } else if is_checked(hwnd, ID_RAD_MAX) {
        Intensity::Max
    } else {
        Intensity::Balanced
    };

    let cfg = IntensityConfig {
        intensity,
        fix_3_letter_words: is_checked(hwnd, ID_CHK_3LETTER),
        fix_distance_2: is_checked(hwnd, ID_CHK_DIST2),
    };

    win_hook::set_enabled(enabled);
    win_hook::apply_and_save_config(cfg);
    win_hook::set_startup_enabled(is_checked(hwnd, ID_CHK_STARTUP));
    update_tray_tip(hwnd, enabled);
}

unsafe fn update_tray_tip(hwnd: HWND, enabled: bool) {
    let mut nid = make_nid(hwnd, enabled);
    let _ = Shell_NotifyIconW(NIM_MODIFY, &mut nid);
}

unsafe fn make_nid(hwnd: HWND, enabled: bool) -> NOTIFYICONDATAW {
    let tip = if enabled {
        "typofixer (Active)"
    } else {
        "typofixer (Paused)"
    };
    let mut sz_tip = [0u16; 128];
    for (i, unit) in tip.encode_utf16().take(127).enumerate() {
        sz_tip[i] = unit;
    }

    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_ID,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAYICON,
        hIcon: load_app_icon(),
        szTip: sz_tip,
        ..Default::default()
    }
}

unsafe fn show_settings_window(hwnd: HWND) {
    win_hook::reload_lists();
    sync_controls_from_state(hwnd);
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let enabled = win_hook::is_enabled();
    let cfg = win_hook::current_config();

    let flag_if = |cond: bool| if cond { MF_CHECKED } else { MF_UNCHECKED };

    let _ = AppendMenuW(menu, MF_STRING, ID_MENU_OPEN, w!("Open typofixer"));
    let _ = AppendMenuW(menu, MF_STRING | flag_if(enabled), ID_MENU_ENABLED, w!("Enabled"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(
        menu,
        MF_STRING | flag_if(cfg.intensity == Intensity::Gentle),
        ID_MENU_GENTLE,
        w!("Intensity: Gentle"),
    );
    let _ = AppendMenuW(
        menu,
        MF_STRING | flag_if(cfg.intensity == Intensity::Balanced),
        ID_MENU_BALANCED,
        w!("Intensity: Balanced"),
    );
    let _ = AppendMenuW(
        menu,
        MF_STRING | flag_if(cfg.intensity == Intensity::Strong),
        ID_MENU_STRONG,
        w!("Intensity: Strong"),
    );
    let _ = AppendMenuW(
        menu,
        MF_STRING | flag_if(cfg.intensity == Intensity::Max),
        ID_MENU_MAX,
        w!("Intensity: Max"),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, ID_MENU_FIXES, w!("Edit fixes.txt"));
    let _ = AppendMenuW(menu, MF_STRING, ID_MENU_IGNORE, w!("Edit ignore.txt"));
    let _ = AppendMenuW(menu, MF_STRING, ID_MENU_FOLDER, w!("Open Data Folder"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, ID_MENU_EXIT, w!("Exit"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, None);
    let _ = DestroyMenu(menu);
}

unsafe fn open_data_file(hwnd: HWND, name: &str, default_content: &str) {
    let path = win_hook::resolve_writable_path(name);
    if !path.exists() {
        let _ = std::fs::write(&path, default_content);
    }
    let wide: Vec<u16> = path
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    ShellExecuteW(
        hwnd,
        w!("open"),
        PCWSTR(wide.as_ptr()),
        None,
        None,
        SW_SHOWNORMAL,
    );
}

unsafe fn clear_preview(hwnd: HWND) {
    set_label_text(hwnd, ID_EDIT_PREVIEW, "");
    set_label_text(hwnd, ID_LBL_PREVIEW_STATUS, DEFAULT_PREVIEW_HINT);
    if let Ok(edit) = GetDlgItem(hwnd, ID_EDIT_PREVIEW) {
        let _ = SetFocus(edit);
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) != 0 {
                win_hook::reload_lists();
            }
            LRESULT(0)
        }
        WM_TRAYICON => {
            let event = lparam.0 as u32;
            if event == WM_LBUTTONUP || event == WM_LBUTTONDBLCLK {
                show_settings_window(hwnd);
            } else if event == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let id = (wparam.0 & 0xFFFF) as usize;
            match id {
                x if x == ID_CHK_ENABLED as usize
                    || x == ID_RAD_GENTLE as usize
                    || x == ID_RAD_BALANCED as usize
                    || x == ID_RAD_STRONG as usize
                    || x == ID_RAD_MAX as usize
                    || x == ID_CHK_3LETTER as usize
                    || x == ID_CHK_DIST2 as usize
                    || x == ID_CHK_STARTUP as usize =>
                {
                    apply_from_controls(hwnd);
                }
                x if x == ID_BTN_HIDE as usize => {
                    apply_from_controls(hwnd);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                x if x == ID_BTN_CLEAR as usize => {
                    clear_preview(hwnd);
                }
                x if x == ID_BTN_FIXES as usize || x == ID_MENU_FIXES => {
                    open_data_file(
                        hwnd,
                        "fixes.txt",
                        "# Custom auto-fixes (one per line: typo=replacement)\n# Examples:\n# user=myniceusername\n# ok=okay\n",
                    );
                }
                x if x == ID_BTN_IGNORE as usize || x == ID_MENU_IGNORE => {
                    open_data_file(
                        hwnd,
                        "ignore.txt",
                        "# Add words here (one per line, case-insensitive) that typofixer should never auto-correct.\n",
                    );
                }
                ID_MENU_FOLDER => {
                    let dir = win_hook::app_data_dir();
                    let wide: Vec<u16> = dir
                        .to_string_lossy()
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    ShellExecuteW(
                        hwnd,
                        w!("open"),
                        PCWSTR(wide.as_ptr()),
                        None,
                        None,
                        SW_SHOWNORMAL,
                    );
                }
                ID_MENU_OPEN => show_settings_window(hwnd),
                ID_MENU_ENABLED => {
                    let next = !win_hook::is_enabled();
                    win_hook::set_enabled(next);
                    update_tray_tip(hwnd, next);
                    sync_controls_from_state(hwnd);
                }
                ID_MENU_GENTLE | ID_MENU_BALANCED | ID_MENU_STRONG | ID_MENU_MAX => {
                    let mut cfg = win_hook::current_config();
                    cfg.intensity = match id {
                        ID_MENU_GENTLE => Intensity::Gentle,
                        ID_MENU_STRONG => Intensity::Strong,
                        ID_MENU_MAX => Intensity::Max,
                        _ => Intensity::Balanced,
                    };
                    win_hook::apply_and_save_config(cfg);
                    sync_controls_from_state(hwnd);
                }
                ID_MENU_EXIT => {
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            apply_from_controls(hwnd);
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
