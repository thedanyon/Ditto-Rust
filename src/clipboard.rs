use std::ptr;
use std::thread;
use std::time::Duration;

use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardFormatNameW, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_V,
};

use crate::db::{decode_utf16_bytes, ClipFormatBlob};

pub const CF_TEXT: u32 = 1;
pub const CF_DIB: u32 = 8;
pub const CF_UNICODETEXT: u32 = 13;
pub const CF_HDROP: u32 = 15;
pub const CF_DIBV5: u32 = 17;

pub struct CapturedClip {
    pub summary: String,
    pub crc: u32,
    pub formats: Vec<ClipFormatBlob>,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Maps Win32 clipboard format ID to Ditto's exact `strClipBoardFormat` naming.
pub unsafe fn format_id_to_name(fmt: u32) -> Option<String> {
    match fmt {
        CF_TEXT => Some("CF_TEXT".to_string()),
        CF_DIB => Some("CF_DIB".to_string()),
        CF_UNICODETEXT => Some("CF_UNICODETEXT".to_string()),
        CF_HDROP => Some("CF_HDROP".to_string()),
        CF_DIBV5 => Some("CF_DIBV5".to_string()),
        _ => {
            let mut buf = [0u16; 256];
            let len = GetClipboardFormatNameW(fmt, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 {
                Some(String::from_utf16_lossy(&buf[..len as usize]))
            } else {
                None
            }
        }
    }
}

/// Maps Ditto's `strClipBoardFormat` back to Win32 clipboard format ID.
pub unsafe fn format_name_to_id(name: &str) -> u32 {
    match name {
        "CF_TEXT" => CF_TEXT,
        "CF_DIB" => CF_DIB,
        "CF_UNICODETEXT" => CF_UNICODETEXT,
        "CF_HDROP" => CF_HDROP,
        "CF_DIBV5" => CF_DIBV5,
        other => {
            let wide = to_wide(other);
            RegisterClipboardFormatW(wide.as_ptr())
        }
    }
}

fn is_supported_format(name: &str) -> bool {
    matches!(
        name,
        "CF_UNICODETEXT"
            | "CF_TEXT"
            | "CF_DIB"
            | "CF_DIBV5"
            | "CF_HDROP"
            | "HTML Format"
            | "Rich Text Format"
            | "PNG"
    )
}

fn extract_hdrop_summary(bytes: &[u8]) -> Option<String> {
    // DROPFILES header is 20 bytes: DWORD pFiles, POINT pt, BOOL fNC, BOOL fWide
    if bytes.len() < 24 {
        return None;
    }
    let offset = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let is_wide = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) != 0;
    if offset >= bytes.len() {
        return None;
    }
    let payload = &bytes[offset..];
    let mut paths = Vec::new();
    if is_wide {
        let mut cur = Vec::new();
        for ch in payload.chunks_exact(2) {
            let v = u16::from_le_bytes([ch[0], ch[1]]);
            if v == 0 {
                if cur.is_empty() {
                    break;
                }
                paths.push(String::from_utf16_lossy(&cur));
                cur.clear();
            } else {
                cur.push(v);
            }
        }
    } else {
        for part in payload.split(|&b| b == 0) {
            if part.is_empty() {
                break;
            }
            paths.push(String::from_utf8_lossy(part).into_owned());
        }
    }
    if paths.is_empty() {
        None
    } else if paths.len() == 1 {
        Some(format!("[File] {}", paths[0]))
    } else {
        Some(format!("[{} Files] {}", paths.len(), paths[0]))
    }
}

/// Captures all supported formats currently on the Windows clipboard.
pub unsafe fn capture_clipboard(hwnd: HWND, max_total_bytes: usize) -> Option<CapturedClip> {
    let mut opened = false;
    for _ in 0..6 {
        if OpenClipboard(hwnd) != 0 {
            opened = true;
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    if !opened {
        return None;
    }

    let mut formats = Vec::new();
    let mut total_bytes = 0usize;
    let mut fmt = 0u32;

    loop {
        fmt = EnumClipboardFormats(fmt);
        if fmt == 0 {
            break;
        }
        let Some(name) = format_id_to_name(fmt) else {
            continue;
        };
        if !is_supported_format(&name) {
            continue;
        }

        let handle = GetClipboardData(fmt) as HGLOBAL;
        if handle.is_null() {
            continue;
        }
        let size = GlobalSize(handle);
        if size == 0 || total_bytes.saturating_add(size) > max_total_bytes {
            continue;
        }
        let ptr = GlobalLock(handle) as *const u8;
        if !ptr.is_null() {
            let slice = std::slice::from_raw_parts(ptr, size);
            formats.push(ClipFormatBlob {
                format_name: name,
                data: slice.to_vec(),
            });
            total_bytes += size;
            GlobalUnlock(handle);
        }
    }

    CloseClipboard();

    if formats.is_empty() {
        return None;
    }

    // Build human-readable summary & stable CRC32 matching Ditto conventions
    let mut summary = String::new();
    let mut hasher = crc32fast::Hasher::new();

    for f in &formats {
        if f.format_name == "CF_UNICODETEXT" {
            if let Some(t) = decode_utf16_bytes(&f.data) {
                if !t.trim().is_empty() {
                    summary = t.chars().take(500).collect();
                }
            }
        }
    }
    if summary.is_empty() {
        for f in &formats {
            if f.format_name == "CF_TEXT" {
                let end = f.data.iter().position(|&b| b == 0).unwrap_or(f.data.len());
                let t = String::from_utf8_lossy(&f.data[..end]).into_owned();
                if !t.trim().is_empty() {
                    summary = t.chars().take(500).collect();
                    break;
                }
            }
        }
    }
    if summary.is_empty() {
        for f in &formats {
            if f.format_name == "CF_HDROP" {
                if let Some(s) = extract_hdrop_summary(&f.data) {
                    summary = s;
                    break;
                }
            }
        }
    }
    if summary.is_empty() {
        for f in &formats {
            if matches!(f.format_name.as_str(), "CF_DIB" | "CF_DIBV5" | "PNG") {
                summary = format!("[Image: {} ({} KB)]", f.format_name, (f.data.len() / 1024).max(1));
                break;
            }
        }
    }
    if summary.is_empty() {
        return None;
    }

    // Hash primary payload for fast deduplication
    let primary = formats
        .iter()
        .find(|f| f.format_name == "CF_UNICODETEXT")
        .or_else(|| formats.iter().find(|f| f.format_name == "CF_HDROP"))
        .or_else(|| formats.iter().find(|f| matches!(f.format_name.as_str(), "PNG" | "CF_DIB" | "CF_DIBV5")))
        .unwrap_or(&formats[0]);
    hasher.update(primary.format_name.as_bytes());
    hasher.update(&primary.data);
    let crc = hasher.finalize();

    Some(CapturedClip {
        summary,
        crc,
        formats,
    })
}

/// Restores all saved formats (or plain text only) back onto the Windows clipboard.
pub unsafe fn restore_clipboard(
    hwnd: HWND,
    formats: &[ClipFormatBlob],
    plain_text_fallback: Option<&str>,
    plain_text_only: bool,
) -> bool {
    let mut opened = false;
    for _ in 0..6 {
        if OpenClipboard(hwnd) != 0 {
            opened = true;
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    if !opened {
        return false;
    }

    EmptyClipboard();
    let mut wrote_any = false;

    if plain_text_only {
        if let Some(text) = plain_text_fallback {
            let wide = to_wide(text);
            let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
            wrote_any = write_format_raw(CF_UNICODETEXT, bytes);
        }
    } else {
        for f in formats {
            let fmt_id = format_name_to_id(&f.format_name);
            if fmt_id != 0 && !f.data.is_empty() {
                if write_format_raw(fmt_id, &f.data) {
                    wrote_any = true;
                }
            }
        }
        if !wrote_any {
            if let Some(text) = plain_text_fallback {
                let wide = to_wide(text);
                let bytes = std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2);
                wrote_any = write_format_raw(CF_UNICODETEXT, bytes);
            }
        }
    }

    CloseClipboard();
    wrote_any
}

unsafe fn write_format_raw(fmt_id: u32, data: &[u8]) -> bool {
    let hmem = GlobalAlloc(GMEM_MOVEABLE, data.len());
    if hmem.is_null() {
        return false;
    }
    let dst = GlobalLock(hmem) as *mut u8;
    if dst.is_null() {
        GlobalFree(hmem);
        return false;
    }
    ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
    GlobalUnlock(hmem);

    if SetClipboardData(fmt_id, hmem).is_null() {
        GlobalFree(hmem);
        return false;
    }
    true
}

/// Sends Ctrl+V to the currently focused application.
pub unsafe fn send_ctrl_v() {
    let make_key = |vk: u16, flags: u32| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    let inputs = [
        make_key(VK_CONTROL, 0),
        make_key(VK_V, 0),
        make_key(VK_V, KEYEVENTF_KEYUP),
        make_key(VK_CONTROL, KEYEVENTF_KEYUP),
    ];
    SendInput(
        inputs.len() as u32,
        inputs.as_ptr(),
        std::mem::size_of::<INPUT>() as i32,
    );
}
