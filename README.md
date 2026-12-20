# Ditto-RS

**Ditto-RS** is a fast, lightweight, native Rust rewrite of the classic Windows clipboard manager, built directly on the Win32 API and SQLite.

## Credits & Inspiration

Ditto-RS is heavily inspired by and pays full credit to the original **[Ditto](https://github.com/sabrogden/Ditto)** created by **Scott Brogden (`sabrogden`)** and its contributors. Ditto has been the gold standard for Windows clipboard management for years, and Ditto-RS exists to carry that familiar workflow forward with a modern, ultra-fast Rust backend.

---

## Why Ditto-RS is Faster

Ditto-RS is engineered from the ground up for minimal overhead and instant responsiveness:

* **Native Rust + Direct Win32 API:** No Electron, no .NET runtime, no WebView2, and no heavy UI frameworks. Every window, tray icon, and hotkey talks straight to Windows (`windows-sys`).
* **Zero-Cost Abstractions & Fat LTO:** Compiled in release mode with Fat Link-Time Optimization (`lto = true`), single codegen unit, and stripped binaries—producing a tiny, tightly optimized native executable.
* **Instant Popup & Search:** Opening the clipboard history and filtering clips feels instantaneous, with zero UI lag even as your clipboard history grows.
* **Ultra-Low Memory Footprint:** Runs quietly in the system tray using only a few megabytes of RAM, leaving system resources free for your actual work.
* **Smart Clipboard Debouncing:** Uses a lightweight debounce timer on clipboard updates so it captures your clips cleanly without locking or slowing down Windows Explorer during file copies or renames.
* **Fast Embedded SQLite Storage:** Stores clipboard history reliably in a local SQLite database (`rusqlite`) with quick lookups and minimal disk I/O.

---

## Key Features

* **Windows Setup Installer (`DittoRS-Setup.exe`):** Clean installation with automatic Windows startup enabled by default and a standard Windows uninstaller.
* **Customizable Global Hotkey:** Open your clipboard history anywhere at your cursor (defaults to `Ctrl + ~`, configurable in `%APPDATA%\DittoRS\ditto-rs.ini`).
* **System Tray Integration:** Quietly runs in the background with quick access to settings and startup toggles.
* **Persistent History:** Automatically saves copied text and clips across reboots.

---

## Building from Source

### Prerequisites

* [Rust toolchain](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`)
* [Inno Setup 6](https://jrsoftware.org/isdl.php) (for building `DittoRS-Setup.exe`)

### Build Steps

1. Compile the release binary:

   ```bat
   cargo build --release
   ```

2. Build the Windows Setup installer:

   ```bat
   "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" installer.iss
   ```

   *(Or run `auto_build.bat` to automate the build.)*

3. Run `dist\DittoRS-Setup.exe` to install Ditto-RS with Windows startup enabled.

---

## Configuration

Settings are stored in `%APPDATA%\DittoRS\ditto-rs.ini`. For example, to change the global hotkey to `Ctrl + Shift + V`:

```ini
hotkey_mods=CTRL+SHIFT
hotkey_key=V
```

Restart Ditto-RS from the system tray after editing the file to apply changes.
