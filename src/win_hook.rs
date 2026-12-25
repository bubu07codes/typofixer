use crate::corrector::{Corrector, IntensityConfig};
use std::cell::RefCell;
use std::mem::size_of;
use std::path::PathBuf;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE,
    VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_INSERT, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT,
    VK_OEM_2, VK_OEM_COMMA, VK_OEM_PERIOD, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_RSHIFT, VK_RWIN,
    VK_SHIFT, VK_SPACE, VK_TAB, VK_UP, VK_LEFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage,
    UnhookWindowsHookEx, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL,
    WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN,
};

struct AppState {
    buffer: String,
    corrector: Corrector,
    enabled: bool,
}

thread_local! {
    static STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

pub fn run() {
    let data_dir = app_data_dir();
    let ignore_path = data_dir.join("ignore.txt");
    if !ignore_path.exists() {
        let _ = std::fs::write(
            &ignore_path,
            "# Add words here (one per line, case-insensitive) that typofixer should never auto-correct.\n",
        );
    }

    let fixes_path = data_dir.join("fixes.txt");
    if !fixes_path.exists() {
        let _ = std::fs::write(
            &fixes_path,
            "# Custom auto-fixes (one per line: typo=replacement)\n\
             # Examples:\n\
             # user=myniceusername\n\
             # ok=okay\n",
        );
    }

    let config_path = data_dir.join("config.txt");
    let config = if config_path.exists() {
        IntensityConfig::from_file(&config_path)
    } else {
        let default_cfg = IntensityConfig::default();
        let _ = default_cfg.save_to_file(&config_path);
        default_cfg
    };

    let corrector = Corrector::with_config(Some(&ignore_path), Some(&fixes_path), config);

    STATE.with(|s| {
        *s.borrow_mut() = Some(AppState {
            buffer: String::with_capacity(64),
            corrector,
            enabled: true,
        });
    });

    let start_minimized = std::env::args().any(|a| a == "--minimized" || a == "--tray");

    unsafe {
        let _tray = crate::tray_ui::init(!start_minimized);
        let kbd_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), HINSTANCE::default(), 0)
            .expect("Failed to install WH_KEYBOARD_LL hook");
        let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), HINSTANCE::default(), 0)
            .expect("Failed to install WH_MOUSE_LL hook");

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnhookWindowsHookEx(kbd_hook);
        let _ = UnhookWindowsHookEx(mouse_hook);
    }
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("typofixer");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn resolve_writable_path(name: &str) -> PathBuf {
    app_data_dir().join(name)
}

pub fn is_enabled() -> bool {
    STATE.with(|s| s.borrow().as_ref().is_some_and(|st| st.enabled))
}

pub fn set_enabled(enabled: bool) {
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.enabled = enabled;
            if !enabled {
                st.buffer.clear();
            }
        }
    });
}

pub fn current_config() -> IntensityConfig {
    STATE.with(|s| {
        s.borrow()
            .as_ref()
            .map(|st| st.corrector.config())
            .unwrap_or_default()
    })
}

pub fn apply_and_save_config(cfg: IntensityConfig) {
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.corrector.set_config(cfg);
        }
    });
    let path = resolve_writable_path("config.txt");
    let _ = cfg.save_to_file(&path);
}

const RUN_KEY_PATH: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("typofixer");

pub fn is_startup_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, 0, KEY_READ, &mut hkey).is_err() {
            return false;
        }
        let exists = RegQueryValueExW(hkey, RUN_VALUE_NAME, None, None, None, None).is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_startup_enabled(enable: bool) {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY_PATH, 0, KEY_WRITE, &mut hkey).is_err() {
            return;
        }
        if enable {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\" --minimized", exe.to_string_lossy());
                let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * std::mem::size_of::<u16>(),
                );
                let _ = RegSetValueExW(hkey, RUN_VALUE_NAME, 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, RUN_VALUE_NAME);
        }
        let _ = RegCloseKey(hkey);
    }
}

pub fn reload_lists() {
    let data_dir = app_data_dir();
    let ignore_path = data_dir.join("ignore.txt");
    let fixes_path = data_dir.join("fixes.txt");
    STATE.with(|s| {
        if let Some(st) = s.borrow_mut().as_mut() {
            st.corrector
                .reload_lists(Some(&ignore_path), Some(&fixes_path));
        }
    });
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN {
            STATE.with(|s| {
                if let Some(state) = s.borrow_mut().as_mut() {
                    state.buffer.clear();
                }
            });
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code < 0 || !is_enabled() {
        return CallNextHookEx(None, code, wparam, lparam);
    }

    let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);

    if (kb.flags.0 & LLKHF_INJECTED.0) != 0 {
        return CallNextHookEx(None, code, wparam, lparam);
    }

    let msg = wparam.0 as u32;
    if msg != WM_KEYDOWN && msg != WM_SYSKEYDOWN {
        return CallNextHookEx(None, code, wparam, lparam);
    }

    let vk = VIRTUAL_KEY(kb.vkCode as u16);

    if matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CAPITAL) {
        return CallNextHookEx(None, code, wparam, lparam);
    }

    let ctrl_down = (GetAsyncKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
    let alt_down = (GetAsyncKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0
        || (kb.flags.0 & LLKHF_ALTDOWN.0) != 0;
    let win_down = (GetAsyncKeyState(VK_LWIN.0 as i32) as u16 & 0x8000) != 0
        || (GetAsyncKeyState(VK_RWIN.0 as i32) as u16 & 0x8000) != 0;

    if ctrl_down || alt_down || win_down {
        clear_buffer();
        return CallNextHookEx(None, code, wparam, lparam);
    }

    if matches!(
        vk,
        VK_LEFT
            | VK_RIGHT
            | VK_UP
            | VK_DOWN
            | VK_HOME
            | VK_END
            | VK_PRIOR
            | VK_NEXT
            | VK_INSERT
            | VK_DELETE
            | VK_TAB
            | VK_RETURN
            | VK_ESCAPE
    ) {
        clear_buffer();
        return CallNextHookEx(None, code, wparam, lparam);
    }

    if vk == VK_BACK {
        STATE.with(|s| {
            if let Some(state) = s.borrow_mut().as_mut() {
                state.buffer.pop();
            }
        });
        return CallNextHookEx(None, code, wparam, lparam);
    }

    let shift_down = (GetAsyncKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
    let caps_on = (GetKeyState(VK_CAPITAL.0 as i32) as u16 & 0x0001) != 0;

    let trigger_char = if vk == VK_SPACE {
        Some(' ')
    } else if vk == VK_OEM_PERIOD && !shift_down {
        Some('.')
    } else if vk == VK_OEM_COMMA && !shift_down {
        Some(',')
    } else if vk == VK_OEM_2 && shift_down {
        Some('?')
    } else if vk.0 == 0x31 && shift_down {
        Some('!')
    } else {
        None
    };

    if let Some(trigger) = trigger_char {
        let replacement = STATE.with(|s| {
            let mut guard = s.borrow_mut();
            let state = guard.as_mut()?;
            if state.buffer.is_empty() {
                return None;
            }
            let word = std::mem::take(&mut state.buffer);
            state.corrector.correct(&word).map(|corrected| {
                let (backspaces, suffix) = minimal_diff(&word, &corrected);
                (word, corrected, backspaces, suffix)
            })
        });

        if let Some((orig, corrected, backspaces, suffix)) = replacement {
            crate::tray_ui::notify_last_fix(&orig, &corrected);
            send_replacement(backspaces, &suffix, trigger);
            return LRESULT(1);
        }

        return CallNextHookEx(None, code, wparam, lparam);
    }

    if (0x41..=0x5A).contains(&vk.0) {
        let base = (vk.0 as u8) - 0x41 + b'a';
        let ch = if shift_down ^ caps_on {
            (base as char).to_ascii_uppercase()
        } else {
            base as char
        };
        push_char(ch);
    } else if (0x30..=0x39).contains(&vk.0) && !shift_down {
        push_char((vk.0 as u8) as char);
    } else if vk == VK_OEM_2 && !shift_down {
        clear_buffer();
    } else {
        push_non_alpha_if_nonempty();
    }

    CallNextHookEx(None, code, wparam, lparam)
}

fn clear_buffer() {
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut() {
            state.buffer.clear();
        }
    });
}

fn push_char(ch: char) {
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut() {
            if state.buffer.len() < 64 {
                state.buffer.push(ch);
            }
        }
    });
}

fn push_non_alpha_if_nonempty() {
    STATE.with(|s| {
        if let Some(state) = s.borrow_mut().as_mut() {
            if !state.buffer.is_empty() && state.buffer.len() < 64 {
                state.buffer.push('_');
            }
        }
    });
}

fn minimal_diff(orig: &str, corrected: &str) -> (usize, String) {
    let common_chars = orig
        .chars()
        .zip(corrected.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let orig_len = orig.chars().count();
    let backspaces = orig_len - common_chars;
    let suffix: String = corrected.chars().skip(common_chars).collect();
    (backspaces, suffix)
}

unsafe fn send_replacement(backspace_count: usize, suffix: &str, trigger: char) {
    let mut inputs: Vec<INPUT> =
        Vec::with_capacity(backspace_count * 2 + (suffix.len() + 1) * 2);

    for _ in 0..backspace_count {
        inputs.push(vk_input(VK_BACK, false));
        inputs.push(vk_input(VK_BACK, true));
    }

    for unit in suffix.encode_utf16() {
        inputs.push(unicode_input(unit, false));
        inputs.push(unicode_input(unit, true));
    }

    for unit in trigger.encode_utf16(&mut [0u16; 2]) {
        inputs.push(unicode_input(*unit, false));
        inputs.push(unicode_input(*unit, true));
    }

    SendInput(&inputs, size_of::<INPUT>() as i32);
}

fn vk_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    Default::default()
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode_input(scan: u16, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: scan,
                dwFlags: if key_up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}
