# Build DataNest for Windows: frontend + Tauri installer + portable folder.
# Prerequisites: Rust (rustup, target x86_64-pc-windows-msvc), Node.js 20+,
# Microsoft Visual Studio C++ Build Tools, WebView2 (preinstalled on Windows 11).
$ErrorActionPreference = "Stop"
$Root = Join-Path $PSScriptRoot ".."
Set-Location $Root

Write-Host "== Installing frontend dependencies =="
Set-Location (Join-Path $Root "ui")
if (-not (Test-Path node_modules)) { npm install }
npm run build
Set-Location $Root

Write-Host "== Building Rust workspace =="
cargo build --release --workspace
cargo test --workspace

Write-Host "== Building Tauri installer =="
if (-not (Get-Command cargo-tauri -ErrorAction SilentlyContinue)) {
    cargo install tauri-cli --version "^2"
}
cargo tauri build

$Bundle = Join-Path $Root "src-tauri\target\release\bundle"
Write-Host "Installer bundle: $Bundle"

# Portable release: the exe plus a clean portable data folder marker.
$Portable = Join-Path $Root "artifacts\DataNest-Portable"
New-Item -ItemType Directory -Force -Path $Portable | Out-Null
Copy-Item (Join-Path $Root "src-tauri\target\release\datanest.exe") $Portable -Force
Copy-Item (Join-Path $Root "docs\USER_GUIDE.md") $Portable -Force -ErrorAction SilentlyContinue
Write-Host "Portable release: $Portable"
Write-Host "Done."
