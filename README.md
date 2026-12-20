# Ditto-RS

Ultra-fast, lightweight native Win32 Rust rewrite of **Ditto Clipboard Manager** that reads and writes **Ditto's exact `Ditto.db` SQLite database** so you keep **100% of your existing clipboard history** (text, images, HTML, RTF, copied files, sticky/pinned clips, and groups).

## Why Ditto-RS?
- **~2–3 MB RAM idle, 0% CPU idle** — pure native Win32 (`windows-sys`), zero Electron/WebView/MFC bloat, event-driven (`AddClipboardFormatListener`).
- **100% `Ditto.db` History Compatibility** — auto-detects your existing `Ditto.db` (`%APPDATA%\Ditto\Ditto.db`, `%LOCALAPPDATA%\Ditto_WindowsApp\Ditto.db`, or `%LOCALAPPDATA%\Ditto_ChocolateyApp\Ditto.db`) and uses SQLite WAL mode with indexed paging.
- **Native Windows Setup Installer (`DittoRS-Setup.exe`)** — installs Ditto-RS with **Start with Windows enabled by default**, Start Menu shortcuts, clean Add/Remove Programs uninstaller, and per-user settings stored in `%APPDATA%\DittoRS\ditto-rs.ini`.
- **Full Everyday Ditto Feature Set**:
  - Multi-format capture & restore: `CF_UNICODETEXT`, `CF_TEXT`, `HTML Format`, `Rich Text Format`, `CF_DIB`, `CF_DIBV5`, `PNG`, `CF_HDROP` (files)
  - CRC32 deduplication (bumping duplicate clips to top)
  - Sticky / Pinned clips (`★`), Never Auto-Delete lock (`🔒`), and Groups / Folders (`📁`)
  - Full-format paste (`Enter`) vs Plain-text paste (`Shift + Enter`)
  - Quick-paste slots (`Ctrl + 1`..`9`, `Ctrl + 0`)
  - Full-clip preview (`F3`), Right-click clip context menu, and System Tray menu
  - Pause/Disconnect clipboard capture (for passwords)
  - Built-in Themes (`NeonPurple`, `DarkerDitto`, `Nord`, `Classic`)
  - Start with Windows toggle & Database Compact/Vacuum

## Keyboard Shortcuts
| Shortcut | Action |
| :--- | :--- |
| `Ctrl + ~` | Open / close popup at cursor (customizable in `%APPDATA%\DittoRS\ditto-rs.ini`) |
| Type anywhere | Instant search across your entire `Ditto.db` history |
| `Enter` / Double-click | Paste full format (or open selected Group) |
| `Shift + Enter` | Paste **Plain Text Only** |
| `Ctrl + 1`..`9`, `Ctrl + 0` | Quick-paste top 10 clips |
| `Ctrl + S` | Toggle Pin / Sticky to top |
| `Ctrl + L` | Toggle Never Auto-Delete (Lock) |
| `Ctrl + N` | Create new Group (named from search box) |
| `Backspace` / `Ctrl + G` | Return from Group to top-level list |
| `F3` | Preview full clip text & saved formats |
| `Del` | Delete selected clip (when search box is empty) |
| `Right-click` | Clip context menu (move to group, copy-only, pin, lock, delete) |
| `Esc` | Close popup |

## Building the Windows Setup Installer
### Local 1-Click Build (Windows)
Double-click **`auto_build.bat`** — it checks/installs Rust and Inno Setup 6 if missing, compiles the fat-LTO stripped release binary, and generates **`dist\DittoRS-Setup.exe`** (with Windows Auto-Startup enabled by default).

Or via PowerShell:
```powershell
.\build.ps1 -RunSetup
# Or build + silently install with Windows Startup enabled:
.\build.ps1 -SilentInstall
```

### GitHub Actions Auto-Build
Push this repo to GitHub — `.github/workflows/build.yml` automatically compiles **Windows x64** and **Windows ARM64** Setup installers (`DittoRS-x64-Setup.exe`, `DittoRS-arm64-Setup.exe`) on every push/PR/manual dispatch, and publishes GitHub Releases automatically when pushing a `v*` tag (e.g., `git tag v1.0.0 && git push --tags`).

## Keeping Your Existing Ditto History
Close original Ditto before installing/launching Ditto-RS (so both don't fight over `Ctrl + ~`). Ditto-RS automatically opens your existing `Ditto.db` in place—nothing is deleted or converted.

## Inspired from
https://github.com/sabrogden/Ditto
