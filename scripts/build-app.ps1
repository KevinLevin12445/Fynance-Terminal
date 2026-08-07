# AK-TERMINAL — Packaging script to clean and compile full desktop application for Windows PC.

$ErrorActionPreference = "Stop"
$ROOT    = Split-Path $PSScriptRoot -Parent
$DESKTOP = Join-Path $ROOT "apps\desktop"

Write-Host ""
Write-Host "==================================================" -ForegroundColor Green
Write-Host "  AK-TERMINAL - Clean and Build Desktop PC App   " -ForegroundColor Green
Write-Host "==================================================" -ForegroundColor Green
Write-Host ""

# 0. Clean Previous Build Artifacts
Write-Host "[0/3] Cleaning previous build outputs..." -ForegroundColor Yellow
$dist = Join-Path $DESKTOP "dist"
$bundle = Join-Path $ROOT "target\release\bundle"
$exe = Join-Path $ROOT "target\release\ak-terminal.exe"

if (Test-Path $dist) { Remove-Item -Recurse -Force $dist -EA SilentlyContinue }
if (Test-Path $bundle) { Remove-Item -Recurse -Force $bundle -EA SilentlyContinue }
if (Test-Path $exe) { Remove-Item -Force $exe -EA SilentlyContinue }

# 1. Build Sidecar
$bridgeScript = Join-Path $PSScriptRoot "build-bridge-sidecar.ps1"
if (Get-Command python -ErrorAction SilentlyContinue) {
    Write-Host "[1/3] Compiling MT5 Bridge Sidecar..." -ForegroundColor Cyan
    & $bridgeScript
}

# 2. Build Frontend
Write-Host "[2/3] Building React Frontend..." -ForegroundColor Cyan
Set-Location $DESKTOP
npm run build
Set-Location $ROOT

# 3. Build Tauri App
Write-Host "[3/3] Compiling Native Tauri Desktop App (.exe / installer)..." -ForegroundColor Cyan
Set-Location $DESKTOP
npm run tauri -- build
Set-Location $ROOT

Write-Host ""
Write-Host "Clean build complete! Executables and installers are ready:" -ForegroundColor Green
Write-Host "  target\release\bundle\nsis\AK-TERMINAL_0.1.0_x64-setup.exe" -ForegroundColor White
Write-Host "  target\release\ak-terminal.exe" -ForegroundColor White
Write-Host ""
