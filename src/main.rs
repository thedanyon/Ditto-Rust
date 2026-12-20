#![windows_subsystem = "windows"]

mod clipboard;
mod config;
mod db;

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, GetStockObject, SetBkColor, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_GUI_FONT, DEFAULT_PITCH,
    FF_DONTCARE, FW_NORMAL, HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS,
};
use windows_sys::Win32::System::DataExchange::{
    AddClipboardFormatListener, RemoveClipboardFormatListener,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemServices::{SS_ENDELLIPSIS, SS_LEFT};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, RegisterHotKey, SetFocus, UnregisterHotKey, MOD_NOREPEAT, VK_BACK, VK_CONTROL,
    VK_DELETE, VK_DOWN, VK_ESCAPE, VK_F3, VK_RETURN, VK_SHIFT, VK_UP,
};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconFromResourceEx, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
    DestroyIcon, DestroyMenu, DispatchMessageW, FindWindowW, GetClientRect, GetCursorPos,
    GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW, KillTimer,
    LoadCursorW, LoadIconW, MessageBoxW, MoveWindow, PostMessageW, PostQuitMessage, RegisterClassW,
    SendMessageW, SetForegroundWindow, SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, TrackPopupMenu,
    TranslateMessage, EN_CHANGE, ES_AUTOHSCROLL, HICON, HMENU, HWND_TOPMOST, IDC_ARROW,
    IDI_APPLICATION, LBN_DBLCLK, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LB_ADDSTRING, LB_GETCOUNT,
    LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL, MB_ICONINFORMATION, MB_OK, MF_CHECKED,
    MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOSIZE, SW_HIDE, SW_SHOW, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, WA_INACTIVE,
    WM_ACTIVATE, WM_APP, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_CREATE,
    WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DESTROY, WM_HOTKEY, WM_KEYDOWN,
    WM_LBUTTONUP, WM_RBUTTONUP, WM_SETFONT, WM_SIZE, WM_TIMER, WNDCLASSW, WS_BORDER, WS_CHILD,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME, WS_VISIBLE, WS_VSCROLL,
};

use config::{is_startup_enabled, set_startup_enabled, AppConfig, ThemeKind};
use db::{ClipEntry, DittoDb};

const CLASS_NAME: &str = "DittoRsMainWindowClass";
const HOTKEY_TOGGLE_ID: i32 = 1;
const TIMER_CLIPBOARD_CAPTURE: usize = 1;
const TRAY_ICON_ID: u32 = 1001;
const WM_TRAYICON: u32 = WM_APP + 1;
const WM_SHOW_EXISTING: u32 = WM_APP + 2;

const ID_EDIT: usize = 101;
const ID_LIST: usize = 102;
const ID_STATUS: usize = 103;

// Tray menu command IDs
const CMD_TRAY_OPEN: usize = 2001;
const CMD_TRAY_PAUSE: usize = 2002;
const CMD_TRAY_STARTUP: usize = 2003;
const CMD_TRAY_OPEN_DB: usize = 2004;
const CMD_TRAY_COMPACT: usize = 2005;
const CMD_TRAY_STATS: usize = 2006;
const CMD_TRAY_EXIT: usize = 2007;
const CMD_THEME_NEON: usize = 2010;
const CMD_THEME_DARK: usize = 2011;
const CMD_THEME_NORD: usize = 2012;
const CMD_THEME_LIGHT: usize = 2013;

// Clip context menu command IDs
const CMD_CLIP_PASTE: usize = 3001;
const CMD_CLIP_PASTE_PLAIN: usize = 3002;
const CMD_CLIP_COPY_ONLY: usize = 3003;
const CMD_CLIP_STICKY: usize = 3004;
const CMD_CLIP_LOCK: usize = 3005;
const CMD_CLIP_PREVIEW: usize = 3006;
const CMD_CLIP_NEW_GROUP: usize = 3007;
const CMD_CLIP_DELETE: usize = 3008;
const CMD_CLIP_MOVE_TOP: usize = 3010;
const CMD_CLIP_MOVE_GROUP_BASE: usize = 4000;

static EMBEDDED_ICO: &[u8] = include_bytes!("../res/Ditto.ico");

struct AppState {
    cfg: AppConfig,
    db: Option<DittoDb>,
    main_hwnd: HWND,
    edit_hwnd: HWND,
    list_hwnd: HWND,
    status_hwnd: HWND,
    prev_hwnd: HWND,
    tray_icon: HICON,
    ui_font: HFONT,
    bg_brush: HBRUSH,
    edit_brush: HBRUSH,
    visible: bool,
    paused: bool,
    in_context_menu: bool,
    suppress_clipboard_until: Option<Instant>,
    current_group_id: i64,
    items: Vec<ClipEntry>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            cfg: AppConfig::default(),
            db: None,
            main_hwnd: ptr::null_mut(),
            edit_hwnd: ptr::null_mut(),
            list_hwnd: ptr::null_mut(),
            status_hwnd: ptr::null_mut(),
            prev_hwnd: ptr::null_mut(),
            tray_icon: ptr::null_mut(),
            ui_font: ptr::null_mut(),
            bg_brush: ptr::null_mut(),
            edit_brush: ptr::null_mut(),
            visible: false,
            paused: false,
            in_context_menu: false,
            suppress_clipboard_until: None,
            current_group_id: -1,
            items: Vec::new(),
        }
    }
}

thread_local! {
    static STATE: RefCell<AppState> = RefCell::new(AppState::default());
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn key_down(vk: u16) -> bool {
    (GetKeyState(vk as i32) & (0x8000u16 as i16)) != 0
}

unsafe fn load_embedded_icon() -> HICON {
    // Parse standard ICO header (6 bytes) + first ICONDIRENTRY (16 bytes)
    if EMBEDDED_ICO.len() > 22 {
        let count = u16::from_le_bytes([EMBEDDED_ICO[4], EMBEDDED_ICO[5]]) as usize;
        let mut best_offset = 0usize;
        let mut best_size = 0usize;
        let mut best_score = 0u32;

        for i in 0..count {
            let base = 6 + i * 16;
            if base + 16 > EMBEDDED_ICO.len() {
                break;
            }
            let w = if EMBEDDED_ICO[base] == 0 {
                256u32
            } else {
                EMBEDDED_ICO[base] as u32
            };
            let size = u32::from_le_bytes([
                EMBEDDED_ICO[base + 8],
                EMBEDDED_ICO[base + 9],
                EMBEDDED_ICO[base + 10],
                EMBEDDED_ICO[base + 11],
            ]) as usize;
            let offset = u32::from_le_bytes([
                EMBEDDED_ICO[base + 12],
                EMBEDDED_ICO[base + 13],
                EMBEDDED_ICO[base + 14],
                EMBEDDED_ICO[base + 15],
            ]) as usize;

            if offset + size <= EMBEDDED_ICO.len() {
                // Prefer 32x32 or 16x16 icons for crisp tray display
                let score = if w == 32 {
                    100
                } else if w == 16 {
                    90
                } else {
                    w
                };
                if score > best_score {
                    best_score = score;
                    best_offset = offset;
                    best_size = size;
                }
            }
        }

        if best_size > 0 {
            let hicon = CreateIconFromResourceEx(
                EMBEDDED_ICO[best_offset..].as_ptr(),
                best_size as u32,
                1,
                0x0003_0000,
                32,
                32,
                0,
            );
            if !hicon.is_null() {
                return hicon;
            }
        }
    }
    LoadIconW(ptr::null_mut(), IDI_APPLICATION)
}

unsafe fn create_ui_font() -> HFONT {
    let face = to_wide("Segoe UI");
    let font = CreateFontW(
        -15,
        0,
        0,
        0,
        FW_NORMAL as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        (DEFAULT_PITCH | FF_DONTCARE) as u32,
        face.as_ptr(),
    );
    if font.is_null() {
        GetStockObject(DEFAULT_GUI_FONT) as HFONT
    } else {
        font
    }
}

unsafe fn rebuild_theme_brushes() {
    STATE.with(|s| {
        let mut st = s.borrow_mut();
        if !st.bg_brush.is_null() {
            DeleteObject(st.bg_brush as *mut c_void);
        }
        if !st.edit_brush.is_null() {
            DeleteObject(st.edit_brush as *mut c_void);
        }
        let colors = st.cfg.theme.colors();
        st.bg_brush = CreateSolidBrush(colors.bg);
        st.edit_brush = CreateSolidBrush(colors.edit_bg);
    });
}

unsafe fn update_tray_icon(hwnd: HWND, add: bool) {
    let (icon, paused) = STATE.with(|s| {
        let st = s.borrow();
        (st.tray_icon, st.paused)
    });

    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAYICON;
    nid.hIcon = icon;

    let tip = if paused {
        "Ditto-RS (Paused - Click to Open)"
    } else {
        "Ditto-RS (Ctrl+~ to Open)"
    };
    let wide = to_wide(tip);
    let max_len = nid.szTip.len().min(wide.len());
    nid.szTip[..max_len].copy_from_slice(&wide[..max_len]);

    Shell_NotifyIconW(if add { NIM_ADD } else { NIM_MODIFY }, &nid);
}

unsafe fn remove_tray_icon(hwnd: HWND) {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    Shell_NotifyIconW(NIM_DELETE, &nid);
}

unsafe fn get_edit_text(edit: HWND) -> String {
    let len = GetWindowTextLengthW(edit);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) as usize;
    String::from_utf16_lossy(&buf[..copied])
}

unsafe fn layout_children(hwnd: HWND) {
    let mut rc = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(120);
    let h = (rc.bottom - rc.top).max(120);

    let (edit, list, status) = STATE.with(|s| {
        let st = s.borrow();
        (st.edit_hwnd, st.list_hwnd, st.status_hwnd)
    });

    let pad = 8;
    let edit_h = 28;
    let status_h = 22;
    let list_y = pad + edit_h + 6;
    let list_h = (h - list_y - status_h - pad).max(40);

    if !edit.is_null() {
        MoveWindow(edit, pad, pad, w - pad * 2, edit_h, 1);
    }
    if !list.is_null() {
        MoveWindow(list, pad, list_y, w - pad * 2, list_h, 1);
    }
    if !status.is_null() {
        MoveWindow(status, pad, h - status_h - 4, w - pad * 2, status_h, 1);
    }
}

unsafe fn refresh_list() {
    let (edit, list, status) = STATE.with(|s| {
        let st = s.borrow();
        (st.edit_hwnd, st.list_hwnd, st.status_hwnd)
    });
    if list.is_null() {
        return;
    }

    let query = get_edit_text(edit);
    let (rows, status_text): (Vec<Vec<u16>>, String) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let page_size = st.cfg.page_size;
        let group_id = st.current_group_id;
        let paused = st.paused;

        let (entries, group_label) = match st.db.as_ref() {
            Some(db) => {
                let list = db.query_clips(&query, group_id, page_size).unwrap_or_default();
                let gname = if group_id >= 0 {
                    format!("Group: {} (Bksp=Up)", db.get_group_name(group_id))
                } else {
                    "All Clips".to_string()
                };
                (list, gname)
            }
            None => (Vec::new(), "DB Error".to_string()),
        };

        let mut display = Vec::with_capacity(entries.len());
        for (idx, item) in entries.iter().enumerate() {
            let mut prefix = String::new();
            if idx < 10 && query.trim().is_empty() && !item.is_group {
                let slot = if idx == 9 { 0 } else { idx + 1 };
                prefix.push_str(&format!("[{}] ", slot));
            }
            if item.is_group {
                prefix.push_str("📁 ");
            } else {
                if item.is_sticky() {
                    prefix.push_str("★ ");
                }
                if item.dont_auto_delete {
                    prefix.push_str("🔒 ");
                }
                if item.has_image && !item.text.starts_with("[Image") {
                    prefix.push_str("[IMG] ");
                } else if item.has_files && !item.text.starts_with('[') {
                    prefix.push_str("[FILE] ");
                }
            }

            let one_line: String = item
                .text
                .replace('\r', "")
                .replace('\n', " ↵ ")
                .replace('\t', "  ")
                .chars()
                .take(140)
                .collect();
            display.push(to_wide(&format!("{}{}", prefix, one_line)));
        }

        let count = entries.len();
        st.items = entries;

        let state_badge = if paused { " [PAUSED]" } else { "" };
        let status_line = format!(
            "{}{} | {} shown | Enter:Paste  Shift+Enter:Plain  Ctrl+S:Pin  F3:View",
            group_label, state_badge, count
        );
        (display, status_line)
    });

    SendMessageW(list, LB_RESETCONTENT, 0, 0);
    for row in &rows {
        SendMessageW(list, LB_ADDSTRING, 0, row.as_ptr() as LPARAM);
    }
    if !rows.is_empty() {
        SendMessageW(list, LB_SETCURSEL, 0, 0);
    }
    if !status.is_null() {
        let w = to_wide(&status_text);
        SetWindowTextW(status, w.as_ptr());
    }
}

unsafe fn hide_popup() {
    let hwnd = STATE.with(|s| {
        let mut st = s.borrow_mut();
        st.visible = false;
        st.main_hwnd
    });
    if !hwnd.is_null() {
        ShowWindow(hwnd, SW_HIDE);
    }
}

unsafe fn show_popup() {
    let fg = GetForegroundWindow();
    let (hwnd, edit, w, h) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        if fg != st.main_hwnd {
            st.prev_hwnd = fg;
        }
        st.visible = true;
        (
            st.main_hwnd,
            st.edit_hwnd,
            st.cfg.window_width,
            st.cfg.window_height,
        )
    });

    let mut pt = POINT { x: 120, y: 120 };
    GetCursorPos(&mut pt);
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let x = pt.x.clamp(0, (sw - w).max(0));
    let y = pt.y.clamp(0, (sh - h).max(0));

    let empty = to_wide("");
    SetWindowTextW(edit, empty.as_ptr());
    refresh_list();

    SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    SetFocus(edit);
}

unsafe fn toggle_popup() {
    let visible = STATE.with(|s| s.borrow().visible);
    if visible {
        hide_popup();
    } else {
        show_popup();
    }
}

unsafe fn selected_entry() -> Option<ClipEntry> {
    let list_hwnd = STATE.with(|s| s.borrow().list_hwnd);
    let sel = SendMessageW(list_hwnd, LB_GETCURSEL, 0, 0);
    if sel < 0 {
        return None;
    }
    STATE.with(|s| s.borrow().items.get(sel as usize).cloned())
}

unsafe fn activate_item(entry: ClipEntry, plain_text_only: bool, auto_paste: bool) {
    if entry.is_group {
        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.current_group_id = entry.id;
        });
        let edit = STATE.with(|s| s.borrow().edit_hwnd);
        let empty = to_wide("");
        SetWindowTextW(edit, empty.as_ptr());
        refresh_list();
        return;
    }

    let (main_hwnd, prev_hwnd, formats, full_text) = STATE.with(|s| {
        let mut st = s.borrow_mut();
        let move_to_top = st.cfg.move_to_top_on_paste;
        let (fmts, text) = if let Some(ref db) = st.db {
            let f = db.get_clip_formats(entry.id).unwrap_or_default();
            let t = db.get_full_text(entry.id);
            db.touch_pasted(entry.id, move_to_top);
            (f, t)
        } else {
            (Vec::new(), entry.text.clone())
        };
        // Ignore our own clipboard write for 450ms so we don't re-trigger capture
        st.suppress_clipboard_until = Some(Instant::now() + Duration::from_millis(450));
        (st.main_hwnd, st.prev_hwnd, fmts, text)
    });

    hide_popup();

    let fallback = if full_text.is_empty() {
        Some(entry.text.as_str())
    } else {
        Some(full_text.as_str())
    };
    clipboard::restore_clipboard(main_hwnd, &formats, fallback, plain_text_only);

    if auto_paste && !prev_hwnd.is_null() {
        SetForegroundWindow(prev_hwnd);
        thread::sleep(Duration::from_millis(55));
        clipboard::send_ctrl_v();
    }
}

unsafe fn activate_selected(plain_text_only: bool, auto_paste: bool) {
    if let Some(entry) = selected_entry() {
        activate_item(entry, plain_text_only, auto_paste);
    } else {
        hide_popup();
    }
}

unsafe fn quick_paste_slot(slot_index: usize) {
    let entry = STATE.with(|s| s.borrow().items.get(slot_index).cloned());
    if let Some(item) = entry {
        activate_item(item, false, true);
    }
}

unsafe fn toggle_selected_sticky() {
    let Some(entry) = selected_entry() else { return };
    if entry.is_group {
        return;
    }
    STATE.with(|s| {
        if let Some(ref db) = s.borrow().db {
            let _ = db.toggle_sticky(entry.id);
        }
    });
    refresh_list();
}

unsafe fn toggle_selected_lock() {
    let Some(entry) = selected_entry() else { return };
    if entry.is_group {
        return;
    }
    STATE.with(|s| {
        if let Some(ref db) = s.borrow().db {
            let _ = db.toggle_never_auto_delete(entry.id);
        }
    });
    refresh_list();
}

unsafe fn delete_selected() {
    let Some(entry) = selected_entry() else { return };
    STATE.with(|s| {
        if let Some(ref mut db) = s.borrow_mut().db {
            let _ = db.delete_clip(entry.id);
        }
    });
    refresh_list();
}

unsafe fn preview_selected() {
    let Some(entry) = selected_entry() else { return };
    let (hwnd, full_text, fmt_summary) = STATE.with(|s| {
        let st = s.borrow();
        let (text, fmts) = if let Some(ref db) = st.db {
            let t = db.get_full_text(entry.id);
            let f = db.get_clip_formats(entry.id).unwrap_or_default();
            let names: Vec<String> = f
                .iter()
                .map(|x| format!("{} ({} B)", x.format_name, x.data.len()))
                .collect();
            (t, names.join(", "))
        } else {
            (entry.text.clone(), String::new())
        };
        (st.main_hwnd, text, fmts)
    });

    STATE.with(|s| s.borrow_mut().in_context_menu = true);
    let clipped: String = full_text.chars().take(2500).collect();
    let msg = format!(
        "Clip ID: {}\nFormats: {}\n\n{}",
        entry.id,
        if fmt_summary.is_empty() {
            "None".to_string()
        } else {
            fmt_summary
        },
        clipped
    );
    let w_msg = to_wide(&msg);
    let w_title = to_wide("Ditto-RS Clip Preview");
    MessageBoxW(hwnd, w_msg.as_ptr(), w_title.as_ptr(), MB_OK | MB_ICONINFORMATION);
    STATE.with(|s| s.borrow_mut().in_context_menu = false);
}

unsafe fn create_group_from_search() {
    let edit = STATE.with(|s| s.borrow().edit_hwnd);
    let typed = get_edit_text(edit);
    let name = if typed.trim().is_empty() {
        "New Group".to_string()
    } else {
        typed.trim().to_string()
    };
    STATE.with(|s| {
        if let Some(ref db) = s.borrow().db {
            let _ = db.create_group(&name);
        }
    });
    let empty = to_wide("");
    SetWindowTextW(edit, empty.as_ptr());
    refresh_list();
}

unsafe fn show_clip_context_menu(hwnd: HWND) {
    let Some(entry) = selected_entry() else { return };
    let groups = STATE.with(|s| {
        s.borrow()
            .db
            .as_ref()
            .map(|db| db.list_groups())
            .unwrap_or_default()
    });

    let menu: HMENU = CreatePopupMenu();
    let add = |m: HMENU, flags: u32, id: usize, label: &str| {
        let w = to_wide(label);
        AppendMenuW(m, flags, id, w.as_ptr());
    };

    if entry.is_group {
        add(menu, MF_STRING, CMD_CLIP_PASTE, "Open Group\tEnter");
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(menu, MF_STRING, CMD_CLIP_DELETE, "Delete Group (keeps clips)\tDel");
    } else {
        add(menu, MF_STRING, CMD_CLIP_PASTE, "Paste Full Format\tEnter");
        add(menu, MF_STRING, CMD_CLIP_PASTE_PLAIN, "Paste Plain Text Only\tShift+Enter");
        add(menu, MF_STRING, CMD_CLIP_COPY_ONLY, "Copy to Clipboard Only");
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(
            menu,
            MF_STRING | if entry.is_sticky() { MF_CHECKED } else { MF_UNCHECKED },
            CMD_CLIP_STICKY,
            "Pin / Sticky to Top\tCtrl+S",
        );
        add(
            menu,
            MF_STRING | if entry.dont_auto_delete { MF_CHECKED } else { MF_UNCHECKED },
            CMD_CLIP_LOCK,
            "Never Auto-Delete (Lock)\tCtrl+L",
        );
        add(menu, MF_STRING, CMD_CLIP_PREVIEW, "Preview Full Clip\tF3");
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(menu, MF_STRING, CMD_CLIP_MOVE_TOP, "Move to Top Level");
        for (i, g) in groups.iter().take(20).enumerate() {
            add(
                menu,
                MF_STRING,
                CMD_CLIP_MOVE_GROUP_BASE + i,
                &format!("Move to Group: {}", g.name),
            );
        }
        add(
            menu,
            MF_STRING,
            CMD_CLIP_NEW_GROUP,
            "Create New Group (uses search box text)\tCtrl+N",
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
        add(menu, MF_STRING, CMD_CLIP_DELETE, "Delete Clip\tDel");
    }

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    STATE.with(|s| s.borrow_mut().in_context_menu = true);
    let cmd = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_RETURNCMD,
        pt.x,
        pt.y,
        0,
        hwnd,
        ptr::null(),
    ) as usize;
    DestroyMenu(menu);
    STATE.with(|s| s.borrow_mut().in_context_menu = false);

    match cmd {
        CMD_CLIP_PASTE => activate_item(entry, false, true),
        CMD_CLIP_PASTE_PLAIN => activate_item(entry, true, true),
        CMD_CLIP_COPY_ONLY => activate_item(entry, false, false),
        CMD_CLIP_STICKY => toggle_selected_sticky(),
        CMD_CLIP_LOCK => toggle_selected_lock(),
        CMD_CLIP_PREVIEW => preview_selected(),
        CMD_CLIP_NEW_GROUP => create_group_from_search(),
        CMD_CLIP_DELETE => delete_selected(),
        CMD_CLIP_MOVE_TOP => {
            STATE.with(|s| {
                if let Some(ref db) = s.borrow().db {
                    let _ = db.move_to_group(entry.id, -1);
                }
            });
            refresh_list();
        }
        c if c >= CMD_CLIP_MOVE_GROUP_BASE => {
            if let Some(g) = groups.get(c - CMD_CLIP_MOVE_GROUP_BASE) {
                STATE.with(|s| {
                    if let Some(ref db) = s.borrow().db {
                        let _ = db.move_to_group(entry.id, g.id);
                    }
                });
                refresh_list();
            }
        }
        _ => {}
    }
}

unsafe fn show_tray_menu(hwnd: HWND) {
    let (paused, theme) = STATE.with(|s| {
        let st = s.borrow();
        (st.paused, st.cfg.theme)
    });
    let startup = is_startup_enabled();

    let menu: HMENU = CreatePopupMenu();
    let add = |m: HMENU, flags: u32, id: usize, label: &str| {
        let w = to_wide(label);
        AppendMenuW(m, flags, id, w.as_ptr());
    };

    add(menu, MF_STRING, CMD_TRAY_OPEN, "Open Ditto-RS\tCtrl+~");
    add(
        menu,
        MF_STRING | if paused { MF_CHECKED } else { MF_UNCHECKED },
        CMD_TRAY_PAUSE,
        "Disconnect / Pause Clipboard",
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
    add(
        menu,
        MF_STRING | if theme == ThemeKind::NeonPurple { MF_CHECKED } else { MF_UNCHECKED },
        CMD_THEME_NEON,
        "Theme: Neon Purple",
    );
    add(
        menu,
        MF_STRING | if theme == ThemeKind::DarkerDitto { MF_CHECKED } else { MF_UNCHECKED },
        CMD_THEME_DARK,
        "Theme: Darker Ditto",
    );
    add(
        menu,
        MF_STRING | if theme == ThemeKind::Nord { MF_CHECKED } else { MF_UNCHECKED },
        CMD_THEME_NORD,
        "Theme: Nord",
    );
    add(
        menu,
        MF_STRING | if theme == ThemeKind::Classic { MF_CHECKED } else { MF_UNCHECKED },
        CMD_THEME_LIGHT,
        "Theme: Classic Light",
    );
    AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
    add(
        menu,
        MF_STRING | if startup { MF_CHECKED } else { MF_UNCHECKED },
        CMD_TRAY_STARTUP,
        "Start with Windows",
    );
    add(menu, MF_STRING, CMD_TRAY_OPEN_DB, "Open Database Folder");
    add(menu, MF_STRING, CMD_TRAY_COMPACT, "Compact && Vacuum Database");
    add(menu, MF_STRING, CMD_TRAY_STATS, "Database Info && Stats");
    AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null());
    add(menu, MF_STRING, CMD_TRAY_EXIT, "Exit Ditto-RS");

    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD,
        pt.x,
        pt.y,
        0,
        hwnd,
        ptr::null(),
    ) as usize;
    DestroyMenu(menu);

    match cmd {
        CMD_TRAY_OPEN => show_popup(),
        CMD_TRAY_PAUSE => {
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.paused = !st.paused;
            });
            update_tray_icon(hwnd, false);
            refresh_list();
        }
        CMD_THEME_NEON | CMD_THEME_DARK | CMD_THEME_NORD | CMD_THEME_LIGHT => {
            let new_theme = match cmd {
                CMD_THEME_DARK => ThemeKind::DarkerDitto,
                CMD_THEME_NORD => ThemeKind::Nord,
                CMD_THEME_LIGHT => ThemeKind::Classic,
                _ => ThemeKind::NeonPurple,
            };
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.cfg.theme = new_theme;
                st.cfg.save();
            });
            rebuild_theme_brushes();
            refresh_list();
        }
        CMD_TRAY_STARTUP => {
            set_startup_enabled(!startup);
        }
        CMD_TRAY_OPEN_DB => {
            let folder = STATE.with(|s| {
                s.borrow()
                    .db
                    .as_ref()
                    .and_then(|db| db.path().parent().map(|p| p.display().to_string()))
                    .unwrap_or_default()
            });
            if !folder.is_empty() {
                let op = to_wide("open");
                let path_w = to_wide(&folder);
                ShellExecuteW(
                    ptr::null_mut(),
                    op.as_ptr(),
                    path_w.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    SW_SHOW,
                );
            }
        }
        CMD_TRAY_COMPACT => {
            let ok = STATE.with(|s| {
                s.borrow()
                    .db
                    .as_ref()
                    .map(|db| db.compact().is_ok())
                    .unwrap_or(false)
            });
            let msg = if ok {
                "Database compacted and vacuumed cleanly."
            } else {
                "Could not compact database (another process may be holding a lock)."
            };
            let w_msg = to_wide(msg);
            let w_title = to_wide("Ditto-RS");
            MessageBoxW(hwnd, w_msg.as_ptr(), w_title.as_ptr(), MB_OK | MB_ICONINFORMATION);
        }
        CMD_TRAY_STATS => {
            let info = STATE.with(|s| {
                let st = s.borrow();
                if let Some(ref db) = st.db {
                    let st_db = db.stats();
                    format!(
                        "Ditto-RS v1.0.0 (Native Win32 + SQLite WAL)\n\n\
                         Database: {}\n\
                         Total Clips: {}\n\
                         Pinned / Sticky: {}\n\
                         Groups: {}\n\
                         Database Size: {:.2} MB\n\n\
                         Hotkey: {}+{}",
                        db.path().display(),
                        st_db.total_clips,
                        st_db.sticky_clips,
                        st_db.groups,
                        st_db.db_size_bytes as f64 / (1024.0 * 1024.0),
                        st.cfg.hotkey_mods,
                        st.cfg.hotkey_key
                    )
                } else {
                    "Database not loaded.".to_string()
                }
            });
            let w_msg = to_wide(&info);
            let w_title = to_wide("Ditto-RS Stats");
            MessageBoxW(hwnd, w_msg.as_ptr(), w_title.as_ptr(), MB_OK | MB_ICONINFORMATION);
        }
        CMD_TRAY_EXIT => {
            PostMessageW(hwnd, WM_DESTROY, 0, 0);
        }
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CREATE => {
            let hinst = GetModuleHandleW(ptr::null());
            let font = create_ui_font();
            let icon = load_embedded_icon();

            let edit_cls = to_wide("EDIT");
            let list_cls = to_wide("LISTBOX");
            let static_cls = to_wide("STATIC");
            let empty = to_wide("");

            let edit = CreateWindowExW(
                0,
                edit_cls.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_BORDER | (ES_AUTOHSCROLL as u32),
                8,
                8,
                400,
                28,
                hwnd,
                ID_EDIT as *mut c_void,
                hinst,
                ptr::null(),
            );

            let list = CreateWindowExW(
                0,
                list_cls.as_ptr(),
                empty.as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_VSCROLL
                    | (LBS_NOTIFY as u32)
                    | (LBS_NOINTEGRALHEIGHT as u32),
                8,
                42,
                400,
                320,
                hwnd,
                ID_LIST as *mut c_void,
                hinst,
                ptr::null(),
            );

            let status = CreateWindowExW(
                0,
                static_cls.as_ptr(),
                empty.as_ptr(),
                WS_CHILD | WS_VISIBLE | (SS_LEFT as u32) | (SS_ENDELLIPSIS as u32),
                8,
                370,
                400,
                22,
                hwnd,
                ID_STATUS as *mut c_void,
                hinst,
                ptr::null(),
            );

            SendMessageW(edit, WM_SETFONT, font as WPARAM, 1);
            SendMessageW(list, WM_SETFONT, font as WPARAM, 1);
            SendMessageW(status, WM_SETFONT, font as WPARAM, 1);

            let (mods, vk) = STATE.with(|s| {
                let mut st = s.borrow_mut();
                st.main_hwnd = hwnd;
                st.edit_hwnd = edit;
                st.list_hwnd = list;
                st.status_hwnd = status;
                st.ui_font = font;
                st.tray_icon = icon;
                st.cfg.parse_hotkey()
            });

            layout_children(hwnd);
            AddClipboardFormatListener(hwnd);
            RegisterHotKey(hwnd, HOTKEY_TOGGLE_ID, mods | MOD_NOREPEAT, vk);
            update_tray_icon(hwnd, true);
            0
        }
        WM_SIZE => {
            layout_children(hwnd);
            0
        }
        WM_CLIPBOARDUPDATE => {
            // Debounce clipboard reads by 150ms so Windows Explorer finishes writing/releasing the clipboard
            SetTimer(hwnd, TIMER_CLIPBOARD_CAPTURE, 150, None);
            0
        }
        WM_TIMER if wparam == TIMER_CLIPBOARD_CAPTURE => {
            KillTimer(hwnd, TIMER_CLIPBOARD_CAPTURE);
            let (should_capture, max_bytes, max_clips) = STATE.with(|s| {
                let st = s.borrow();
                if st.paused {
                    return (false, 0, 0);
                }
                if let Some(until) = st.suppress_clipboard_until {
                    if Instant::now() < until {
                        return (false, 0, 0);
                    }
                }
                (true, st.cfg.max_clip_size_bytes, st.cfg.max_clips)
            });

            if should_capture {
                if let Some(captured) = clipboard::capture_clipboard(hwnd, max_bytes) {
                    let was_visible = STATE.with(|s| {
                        let mut st = s.borrow_mut();
                        if let Some(ref mut db) = st.db {
                            let _ = db.add_clip(
                                &captured.summary,
                                captured.crc,
                                &captured.formats,
                                max_clips,
                            );
                        }
                        st.visible
                    });
                    if was_visible {
                        refresh_list();
                    }
                }
            }
            0
        }
        WM_HOTKEY if wparam as i32 == HOTKEY_TOGGLE_ID => {
            toggle_popup();
            0
        }
        WM_SHOW_EXISTING => {
            show_popup();
            0
        }
        WM_TRAYICON => {
            let event = (lparam & 0xFFFF) as u32;
            if event == WM_LBUTTONUP {
                toggle_popup();
            } else if event == WM_RBUTTONUP {
                show_tray_menu(hwnd);
            }
            0
        }
        WM_CONTEXTMENU => {
            let visible = STATE.with(|s| s.borrow().visible);
            if visible {
                show_clip_context_menu(hwnd);
            }
            0
        }
        WM_COMMAND => {
            let id = (wparam & 0xFFFF) as usize;
            let code = ((wparam >> 16) & 0xFFFF) as u32;
            if id == ID_EDIT && code == EN_CHANGE {
                refresh_list();
            } else if id == ID_LIST && code == LBN_DBLCLK {
                activate_selected(key_down(VK_SHIFT), true);
            }
            0
        }
        WM_ACTIVATE => {
            let inactive = (wparam & 0xFFFF) as u32 == WA_INACTIVE;
            let in_menu = STATE.with(|s| s.borrow().in_context_menu);
            if inactive && !in_menu {
                hide_popup();
            }
            0
        }
        WM_CTLCOLOREDIT => {
            let hdc = wparam as HDC;
            let (fg, bg, brush) = STATE.with(|s| {
                let st = s.borrow();
                let c = st.cfg.theme.colors();
                (c.fg, c.edit_bg, st.edit_brush)
            });
            SetTextColor(hdc, fg);
            SetBkColor(hdc, bg);
            brush as LRESULT
        }
        WM_CTLCOLORLISTBOX => {
            let hdc = wparam as HDC;
            let (fg, bg, brush) = STATE.with(|s| {
                let st = s.borrow();
                let c = st.cfg.theme.colors();
                (c.fg, c.bg, st.bg_brush)
            });
            SetTextColor(hdc, fg);
            SetBkColor(hdc, bg);
            brush as LRESULT
        }
        WM_CTLCOLORSTATIC => {
            let hdc = wparam as HDC;
            let (fg, bg, brush) = STATE.with(|s| {
                let st = s.borrow();
                let c = st.cfg.theme.colors();
                (c.status_fg, c.bg, st.bg_brush)
            });
            SetTextColor(hdc, fg);
            SetBkColor(hdc, bg);
            brush as LRESULT
        }
        WM_CLOSE => {
            hide_popup();
            0
        }
        WM_DESTROY => {
            RemoveClipboardFormatListener(hwnd);
            UnregisterHotKey(hwnd, HOTKEY_TOGGLE_ID);
            remove_tray_icon(hwnd);
            STATE.with(|s| {
                let mut st = s.borrow_mut();
                if !st.tray_icon.is_null() {
                    DestroyIcon(st.tray_icon);
                    st.tray_icon = ptr::null_mut();
                }
                if !st.ui_font.is_null() {
                    DeleteObject(st.ui_font as *mut c_void);
                    st.ui_font = ptr::null_mut();
                }
                if !st.bg_brush.is_null() {
                    DeleteObject(st.bg_brush as *mut c_void);
                    st.bg_brush = ptr::null_mut();
                }
                if !st.edit_brush.is_null() {
                    DeleteObject(st.edit_brush as *mut c_void);
                    st.edit_brush = ptr::null_mut();
                }
            });
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    unsafe {
        // Enable crisp Per-Monitor V2 DPI scaling without needing an external rc.exe tool
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        // Single-instance check: if already running, pop open the existing window
        let mutex_name = to_wide("Local\\DittoRsSingleInstanceMutex");
        let mutex = CreateMutexW(ptr::null(), 1, mutex_name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let cls = to_wide(CLASS_NAME);
            let existing = FindWindowW(cls.as_ptr(), ptr::null());
            if !existing.is_null() {
                PostMessageW(existing, WM_SHOW_EXISTING, 0, 0);
            }
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
            return;
        }

        let cfg = AppConfig::load();
        let db_path = cfg.resolve_db_path();
        let db = DittoDb::open(&db_path).ok();
        let win_w = cfg.window_width;
        let win_h = cfg.window_height;

        STATE.with(|s| {
            let mut st = s.borrow_mut();
            st.cfg = cfg;
            st.db = db;
        });
        rebuild_theme_brushes();

        let hinst = GetModuleHandleW(ptr::null());
        let class_name = to_wide(CLASS_NAME);
        let bg_brush = STATE.with(|s| s.borrow().bg_brush);

        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: ptr::null_mut(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: bg_brush,
            lpszMenuName: ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let title = to_wide("Ditto-RS");
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_BORDER | WS_THICKFRAME,
            120,
            120,
            win_w,
            win_h,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null(),
        );

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            let visible = STATE.with(|s| s.borrow().visible);
            if visible && msg.message == WM_KEYDOWN {
                let vk = msg.wParam as u16;
                let ctrl = key_down(VK_CONTROL);
                let shift = key_down(VK_SHIFT);

                if vk == VK_ESCAPE {
                    hide_popup();
                    continue;
                } else if vk == VK_RETURN {
                    activate_selected(shift, true);
                    continue;
                } else if vk == VK_F3 {
                    preview_selected();
                    continue;
                } else if vk == VK_DELETE && !ctrl {
                    let edit = STATE.with(|s| s.borrow().edit_hwnd);
                    // If search box is empty, Delete removes the selected clip
                    if get_edit_text(edit).is_empty() || msg.hwnd != edit {
                        delete_selected();
                        continue;
                    }
                } else if vk == VK_BACK {
                    let (edit, in_group) = STATE.with(|s| {
                        let st = s.borrow();
                        (st.edit_hwnd, st.current_group_id >= 0)
                    });
                    if in_group && get_edit_text(edit).is_empty() {
                        STATE.with(|s| s.borrow_mut().current_group_id = -1);
                        refresh_list();
                        continue;
                    }
                } else if ctrl && vk == b'S' as u16 {
                    toggle_selected_sticky();
                    continue;
                } else if ctrl && vk == b'L' as u16 {
                    toggle_selected_lock();
                    continue;
                } else if ctrl && vk == b'N' as u16 {
                    create_group_from_search();
                    continue;
                } else if ctrl && vk == b'G' as u16 {
                    STATE.with(|s| s.borrow_mut().current_group_id = -1);
                    refresh_list();
                    continue;
                } else if ctrl && (b'0' as u16..=b'9' as u16).contains(&vk) {
                    let slot = if vk == b'0' as u16 {
                        9
                    } else {
                        (vk - b'1' as u16) as usize
                    };
                    quick_paste_slot(slot);
                    continue;
                } else if vk == VK_DOWN || vk == VK_UP {
                    let list = STATE.with(|s| s.borrow().list_hwnd);
                    let count = SendMessageW(list, LB_GETCOUNT, 0, 0);
                    if count > 0 {
                        let cur = SendMessageW(list, LB_GETCURSEL, 0, 0);
                        let next = if vk == VK_DOWN {
                            (cur + 1).min(count - 1)
                        } else {
                            (cur - 1).max(0)
                        };
                        SendMessageW(list, LB_SETCURSEL, next as WPARAM, 0);
                    }
                    continue;
                }
            }

            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}
