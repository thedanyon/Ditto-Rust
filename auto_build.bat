@echo off
setlocal enabledelayedexpansion
cd /d "%~dp0"
title Ditto-RS Setup Builder
color 0D

echo ============================================================
echo              DITTO-RS WINDOWS SETUP BUILDER
echo ============================================================
echo.

:: 1. Ensure Rust / Cargo is installed
where cargo >nul 2>&1
if %errorlevel% neq 0 (
    echo [!] Rust/Cargo not found. Attempting automatic installation...
    where winget >nul 2>&1
    if %errorlevel% equ 0 (
        winget install --id Rustlang.Rustup -e --source winget --accept-package-agreements --accept-source-agreements
    ) else (
        echo [*] Downloading rustup-init.exe...
        powershell -NoProfile -Command "Invoke-WebRequest -Uri 'https://win.rustup.rs/x86_64' -OutFile '%TEMP%\rustup-init.exe'"
        "%TEMP%\rustup-init.exe" -y --default-toolchain stable
    )
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
)

where cargo >nul 2>&1
if %errorlevel% neq 0 (
    echo [ERROR] Cargo still not found in PATH. Restart your terminal and re-run auto_build.bat.
    pause
    exit /b 1
)

:: 2. Make sure Rust toolchain is up-to-date (rusqlite 0.44 requires Rust 1.89+)
where rustup >nul 2>&1
if %errorlevel% equ 0 (
    echo [*] Checking Rust toolchain...
    rustup update stable
)

:: 3. Build optimized LTO release binary
echo.
echo [*] Building DittoRS.exe (Release + Fat LTO + Stripped)...
cargo build --release
if %errorlevel% neq 0 (
    echo.
    echo [ERROR] Build failed. Check the compiler output above.
    echo Tip: If using MSVC toolchain, ensure "Desktop development with C++" Build Tools are installed,
    echo      or run: rustup default stable-x86_64-pc-windows-gnu
    pause
    exit /b 1
)

:: 4. Locate or install Inno Setup 6 (ISCC.exe) to create DittoRS-Setup.exe
echo.
echo [*] Locating Inno Setup Compiler (ISCC.exe)...
set "ISCC="
for /f "delims=" %%I in ('where ISCC 2^>nul') do if not defined ISCC set "ISCC=%%I"
if not defined ISCC if exist "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" set "ISCC=C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
if not defined ISCC if exist "C:\Program Files\Inno Setup 6\ISCC.exe" set "ISCC=C:\Program Files\Inno Setup 6\ISCC.exe"

if not defined ISCC (
    echo [!] Inno Setup 6 not found. Installing automatically via winget...
    where winget >nul 2>&1
    if %errorlevel% equ 0 (
        winget install --id JRSoftware.InnoSetup -e --source winget --accept-package-agreements --accept-source-agreements
        if exist "%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe" set "ISCC=%LOCALAPPDATA%\Programs\Inno Setup 6\ISCC.exe"
        if not defined ISCC if exist "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" set "ISCC=C:\Program Files (x86)\Inno Setup 6\ISCC.exe"
        if not defined ISCC if exist "C:\Program Files\Inno Setup 6\ISCC.exe" set "ISCC=C:\Program Files\Inno Setup 6\ISCC.exe"
    )
)

if not defined ISCC (
    echo [ERROR] Could not find Inno Setup 6 (ISCC.exe).
    echo Install it from https://jrsoftware.org/isdl.php and re-run auto_build.bat.
    pause
    exit /b 1
)

:: 5. Compile Windows Setup installer (with auto-startup enabled by default)
echo.
echo [*] Building Windows Installer (dist\DittoRS-Setup.exe)...
if not exist "dist" mkdir "dist"
"%ISCC%" "installer.iss"
if %errorlevel% neq 0 (
    echo.
    echo [ERROR] Installer compilation failed.
    pause
    exit /b 1
)

echo.
echo ============================================================
echo [OK] Build complete!
echo  Setup Installer : dist\DittoRS-Setup.exe
echo  Auto-Startup    : Enabled by default during setup
echo ============================================================
echo.
set /p runsetup=Run DittoRS-Setup.exe now to install Ditto-RS? [Y/N]: 
if /I "%runsetup%"=="Y" (
    start "" "dist\DittoRS-Setup.exe"
)
pause
