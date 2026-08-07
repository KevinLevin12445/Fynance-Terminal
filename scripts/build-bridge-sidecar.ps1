#!/usr/bin/env pwsh
<#
.SYNOPSIS
  Compila bridge/mt5/server.py como binario standalone (PyInstaller) y lo
  copia a apps/desktop/src-tauri/binaries/ con el sufijo de target-triple
  que Tauri espera para sidecars.

.USAGE
  .\scripts\build-bridge-sidecar.ps1
  Despues: cd apps\desktop && npm run tauri build   (o tauri:dev)
#>

$ErrorActionPreference = "Stop"

$ROOT       = Split-Path $PSScriptRoot -Parent
$BRIDGE_DIR = Join-Path $ROOT "bridge\mt5"
$BIN_DIR    = Join-Path $ROOT "apps\desktop\src-tauri\binaries"

Write-Host "  Compilando MT5 bridge con PyInstaller..." -ForegroundColor Cyan

Push-Location $BRIDGE_DIR
try {
    python -m pip install --quiet pyinstaller
    python -m PyInstaller --onefile --name ak-mt5-bridge `
        --collect-all MetaTrader5 `
        --hidden-import=uvicorn.lifespan.on `
        --hidden-import=uvicorn.lifespan.off `
        --hidden-import=uvicorn.protocols.http.auto `
        --hidden-import=uvicorn.protocols.websockets.auto `
        --hidden-import=uvicorn.protocols.http.h11_impl `
        --hidden-import=uvicorn.loops.auto `
        server.py
}
finally {
    Pop-Location
}

# Target triple del host actual (ej: x86_64-pc-windows-msvc)
$triple = (rustc -vV | Select-String "^host:" ).ToString().Split(" ")[1].Trim()

New-Item -ItemType Directory -Force -Path $BIN_DIR | Out-Null
$dest = Join-Path $BIN_DIR "ak-mt5-bridge-$triple.exe"
Copy-Item (Join-Path $BRIDGE_DIR "dist\ak-mt5-bridge.exe") $dest -Force

Write-Host "  Sidecar listo: $dest" -ForegroundColor Green
