# Build the DataNest frontend (used by Tauri beforeBuildCommand on Windows).
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..\ui")
if (-not (Test-Path node_modules)) {
    npm install
}
npm run build
