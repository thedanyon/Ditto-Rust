use std::env;
use std::fs;
use std::path::PathBuf;
use std::ptr;

use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN, VK_OEM_3, VK_SPACE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeKind {
    NeonPurple,
    DarkerDitto,
    Nord,
    Classic,
}

#[derive(Clone, Copy, Debug)]
pub struct ThemeColors {
    pub bg: u32,       // 0x00BBGGRR
    pub edit_bg: u32,  // 0x00BBGGRR
    pub fg: u32,       // 0x00BBGGRR
    pub status_fg: u32,
}

impl ThemeKind {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "darkerditto" | "dark" => Self::DarkerDitto,
            "nord" => Self::Nord,
            "classic" | "light" => Self::Classic,
            _ => Self::NeonPurple,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::NeonPurple => "NeonPurple",
            Self::DarkerDitto => "DarkerDitto",
            Self::Nord => "Nord",
            Self::Classic => "Classic",
        }
    }

    pub fn colors(&self) -> ThemeColors {
        match self {
            // Color format is 0x00BBGGRR
            Self::NeonPurple => ThemeColors {
                bg: 0x001D_1116,       // Deep obsidian-purple (#16111D)
                edit_bg: 0x002B_1B22,  // Elevated dark purple (#221B2B)
                fg: 0x00F5_EAF0,       // Soft bright text (#F0EAF5)
                status_fg: 0x00F2_75C2, // Neon purple-violet accent (#C275F2)
            },
            Self::DarkerDitto => ThemeColors {
                bg: 0x001E_1E1E,
                edit_bg: 0x002B_2B2B,
                fg: 0x00E8_E8E8,
                status_fg: 0x00AA_AAAA,
            },
            Self::Nord => ThemeColors {
                bg: 0x0040_342E,       // #2E3440
                edit_bg: 0x0052_423B,  // #3B4252
                fg: 0x00F4_EFEC,      // clamped below
                status_fg: 0x00D0_C088, // #88C0D0
            },
            Self::Classic => ThemeColors {
                bg: 0x00FF_FFFF,
                edit_bg: 0x00F5_F5F5,
                fg: 0x001A_1A1A,
                status_fg: 0x0066_6666,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub db_path: String,
    pub theme: ThemeKind,
    pub max_clips: i64,
    pub max_clip_size_bytes: usize,
    pub page_size: i64,
    pub move_to_top_on_paste: bool,
    pub window_width: i32,
    pub window_height: i32,
    pub hotkey_mods: String,
    pub hotkey_key: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            db_path: String::new(),
            theme: ThemeKind::NeonPurple,
            max_clips: 5000,
            max_clip_size_bytes: 16 * 1024 * 1024,
            page_size: 200,
            move_to_top_on_paste: true,
            window_width: 480,
            window_height: 420,
            hotkey_mods: "CTRL".to_string(),
            hotkey_key: "TILDE".to_string(),
        }
    }
}

impl AppConfig {
    pub fn config_path() -> PathBuf {
        // Use local ini only in explicit portable mode
        if let Ok(exe) = env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("portable").exists() {
                    return dir.join("ditto-rs.ini");
                }
            }
        }
        // Standard installed mode: %APPDATA%\DittoRS\ditto-rs.ini
        if let Some(appdata) = env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("DittoRS").join("ditto-rs.ini");
        }
        PathBuf::from("ditto-rs.ini")
    }

    pub fn load() -> Self {
        let mut cfg = Self::default();
        let path = Self::config_path();
        let Ok(content) = fs::read_to_string(&path) else {
            return cfg;
        };

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim().to_ascii_lowercase();
                let val = v.trim();
                match key.as_str() {
                    "db_path" => cfg.db_path = val.to_string(),
                    "theme" => cfg.theme = ThemeKind::from_str(val),
                    "max_clips" => {
                        if let Ok(n) = val.parse::<i64>() {
                            cfg.max_clips = n.clamp(50, 200_000);
                        }
                    }
                    "max_clip_size_mb" => {
                        if let Ok(mb) = val.parse::<usize>() {
                            cfg.max_clip_size_bytes = mb.clamp(1, 128) * 1024 * 1024;
                        }
                    }
                    "page_size" => {
                        if let Ok(n) = val.parse::<i64>() {
                            cfg.page_size = n.clamp(25, 1000);
                        }
                    }
                    "move_to_top_on_paste" => {
                        cfg.move_to_top_on_paste = matches!(
                            val.to_ascii_lowercase().as_str(),
                            "1" | "true" | "yes" | "on"
                        );
                    }
                    "window_width" => {
                        if let Ok(w) = val.parse::<i32>() {
                            cfg.window_width = w.clamp(320, 1400);
                        }
                    }
                    "window_height" => {
                        if let Ok(h) = val.parse::<i32>() {
                            cfg.window_height = h.clamp(240, 1000);
                        }
                    }
                    "hotkey_mods" => cfg.hotkey_mods = val.to_ascii_uppercase(),
                    "hotkey_key" => cfg.hotkey_key = val.to_ascii_uppercase(),
                    _ => {}
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let content = format!(
            "# Ditto-RS Configuration\n\
             db_path={}\n\
             theme={}\n\
             max_clips={}\n\
             max_clip_size_mb={}\n\
             page_size={}\n\
             move_to_top_on_paste={}\n\
             window_width={}\n\
             window_height={}\n\
             hotkey_mods={}\n\
             hotkey_key={}\n",
            self.db_path,
            self.theme.as_str(),
            self.max_clips,
            (self.max_clip_size_bytes / (1024 * 1024)).max(1),
            self.page_size,
            self.move_to_top_on_paste,
            self.window_width,
            self.window_height,
            self.hotkey_mods,
            self.hotkey_key,
        );
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, content);
    }

    pub fn parse_hotkey(&self) -> (u32, u32) {
        let mut mods = 0u32;
        for part in self.hotkey_mods.split(|c| c == '+' || c == ',' || c == ' ') {
            match part.trim().to_ascii_uppercase().as_str() {
                "CTRL" | "CONTROL" => mods |= MOD_CONTROL,
                "ALT" => mods |= MOD_ALT,
                "SHIFT" => mods |= MOD_SHIFT,
                "WIN" | "SUPER" => mods |= MOD_WIN,
                _ => {}
            }
        }
        if mods == 0 {
            mods = MOD_CONTROL;
        }

        let vk: u32 = match self.hotkey_key.trim().to_ascii_uppercase().as_str() {
            "TILDE" | "`" | "~" | "OEM_3" => VK_OEM_3 as u32,
            "SPACE" => VK_SPACE as u32,
            s if s.len() == 1 => {
                let b = s.as_bytes()[0];
                if b.is_ascii_alphanumeric() {
                    b as u32
                } else {
                    VK_OEM_3 as u32
                }
            }
            s if s.starts_with('F') => {
                if let Ok(n) = s[1..].parse::<u32>() {
                    if (1..=12).contains(&n) {
                        0x70 + (n - 1) // VK_F1..VK_F12
                    } else {
                        VK_OEM_3 as u32
                    }
                } else {
                    VK_OEM_3 as u32
                }
            }
            _ => VK_OEM_3 as u32,
        };
        (mods, vk)
    }

    /// Resolve Ditto.db path preserving 100% of existing Ditto history.
    pub fn resolve_db_path(&self) -> PathBuf {
        if !self.db_path.trim().is_empty() {
            return PathBuf::from(self.db_path.trim());
        }

        let exe_dir = env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));

        // 1. Portable mode: Ditto.db or "portable" marker next to executable
        if let Some(ref dir) = exe_dir {
            let portable_db = dir.join("Ditto.db");
            if portable_db.exists() || dir.join("portable").exists() {
                return portable_db;
            }
        }

        // 2. Standard Ditto installer DB (%APPDATA%\Ditto\Ditto.db)
        if let Some(appdata) = env::var_os("APPDATA") {
            let std_db = PathBuf::from(&appdata).join("Ditto").join("Ditto.db");
            if std_db.exists() {
                return std_db;
            }
        }

        // 3. Microsoft Store / WindowsApp Ditto DB
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            let store_db = PathBuf::from(&local)
                .join("Ditto_WindowsApp")
                .join("Ditto.db");
            if store_db.exists() {
                return store_db;
            }
            let choco_db = PathBuf::from(&local)
                .join("Ditto_ChocolateyApp")
                .join("Ditto.db");
            if choco_db.exists() {
                return choco_db;
            }
        }

        // 4. Default new DB path: %APPDATA%\Ditto\Ditto.db (compatible with original Ditto)
        if let Some(appdata) = env::var_os("APPDATA") {
            let dir = PathBuf::from(appdata).join("Ditto");
            let _ = fs::create_dir_all(&dir);
            return dir.join("Ditto.db");
        }

        exe_dir
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Ditto.db")
    }
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "DittoRS";

pub fn is_startup_enabled() -> bool {
    unsafe {
        let subkey = to_wide(RUN_SUBKEY);
        let value = to_wide(RUN_VALUE);
        let mut hkey: HKEY = ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return false;
        }
        let mut size: u32 = 0;
        let res = RegQueryValueExW(
            hkey,
            value.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut size,
        );
        RegCloseKey(hkey);
        res == 0 && size > 0
    }
}

pub fn set_startup_enabled(enable: bool) -> bool {
    unsafe {
        let subkey = to_wide(RUN_SUBKEY);
        let value = to_wide(RUN_VALUE);
        let mut hkey: HKEY = ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        ) != 0
        {
            return false;
        }
        let ok = if enable {
            let exe = env::current_exe()
                .ok()
                .map(|p| format!("\"{}\"", p.display()))
                .unwrap_or_default();
            if exe.is_empty() {
                false
            } else {
                let wide = to_wide(&exe);
                let byte_len = (wide.len() * 2) as u32;
                RegSetValueExW(
                    hkey,
                    value.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr() as *const u8,
                    byte_len,
                ) == 0
            }
        } else {
            RegDeleteValueW(hkey, value.as_ptr()) == 0
        };
        RegCloseKey(hkey);
        ok
    }
}
