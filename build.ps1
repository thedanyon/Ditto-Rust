param(
    [switch]$RunSetup,
    [switch]$SilentInstall
)

$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot

Write-Host "==> Checking Rust toolchain..." -ForegroundColor Cyan
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "Cargo is not installed. Run auto_build.bat or install rustup from https://rustup.rs"
}

Write-Host "==> Running tests..." -ForegroundColor Cyan
cargo test

Write-Host "==> Building release binary (LTO + stripped)..." -ForegroundColor Cyan
cargo build --release

Write-Host "==> Locating Inno Setup Compiler (ISCC.exe)..." -ForegroundColor Cyan
$iscc = (Get-Command ISCC -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source)
$candidates = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
)
foreach ($c in $candidates) {
    if (-not $iscc -and (Test-Path $c)) { $iscc = $c }
}
if (-not $iscc) {
    Write-Host "==> Installing Inno Setup 6 via winget..." -ForegroundColor Yellow
    winget install --id JRSoftware.InnoSetup -e --source winget --accept-package-agreements --accept-source-agreements
    foreach ($c in $candidates) {
        if (-not $iscc -and (Test-Path $c)) { $iscc = $c }
    }
}
if (-not $iscc) {
    throw "Inno Setup 6 (ISCC.exe) not found. Install from https://jrsoftware.org/isdl.php"
}

New-Item -ItemType Directory -Force -Path (Join-Path $PSScriptRoot "dist") | Out-Null
Write-Host "==> Compiling Windows Installer (dist\DittoRS-Setup.exe)..." -ForegroundColor Cyan
& $iscc (Join-Path $PSScriptRoot "installer.iss")

$setupPath = Join-Path $PSScriptRoot "dist\DittoRS-Setup.exe"
$sizeKB = [math]::Round((Get-Item $setupPath).Length / 1KB, 1)
Write-Host "==> Built Setup Installer: $setupPath ($sizeKB KB)" -ForegroundColor Green

if ($SilentInstall) {
    Write-Host "==> Running silent install (with Windows Startup enabled)..." -ForegroundColor Yellow
    Start-Process $setupPath -ArgumentList "/VERYSILENT /NORESTART /TASKS=startup" -Wait
} elseif ($RunSetup) {
    Start-Process $setupPath
}
