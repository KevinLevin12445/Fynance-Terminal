# AK-TERMINAL — Windows dev setup WITHOUT Docker
# Run from repo root: .\scripts\setup-windows.ps1

$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot

Write-Host "AK-TERMINAL Windows setup (no Docker required for desktop dev)" -ForegroundColor Green

# --- Rust ---
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "Rust not found. Install from https://rustup.rs" -ForegroundColor Red
    exit 1
}
Write-Host "[1/4] Building Rust workspace (first run may take 15-30 min)..." -ForegroundColor Cyan
Push-Location $Root
cargo build --workspace
Pop-Location

# --- Python analytics (optional) ---
Write-Host "[2/4] Python analytics (optional)..." -ForegroundColor Cyan
$PyDir = Join-Path $Root "analytics\python"
if (Get-Command python -ErrorAction SilentlyContinue) {
    Push-Location $PyDir
    if (-not (Test-Path ".venv")) { python -m venv .venv }
    & ".\.venv\Scripts\pip.exe" install -r requirements.txt -q
    Pop-Location
    Write-Host "  Python analytics ready. Start with:" -ForegroundColor DarkGray
    Write-Host "  cd analytics\python; .\.venv\Scripts\Activate.ps1; python -m ak_analytics.server" -ForegroundColor DarkGray
} else {
    Write-Host "  Python not found — skip analytics server (Rust fallback works)" -ForegroundColor Yellow
}

# --- Frontend ---
Write-Host "[3/4] Installing Node dependencies..." -ForegroundColor Cyan
$Desktop = Join-Path $Root "apps\desktop"
if (Get-Command npm -ErrorAction SilentlyContinue) {
    Push-Location $Desktop
    npm install
    Pop-Location
} else {
    Write-Host "  npm not found. Install Node.js LTS from https://nodejs.org" -ForegroundColor Yellow
}

# --- Database note ---
Write-Host "[4/4] Database" -ForegroundColor Cyan
Write-Host "  Docker not required. Desktop app runs without PostgreSQL." -ForegroundColor DarkGray
Write-Host "  For full DB later, choose one:" -ForegroundColor DarkGray
Write-Host "    A) Install Docker Desktop: https://www.docker.com/products/docker-desktop/" -ForegroundColor DarkGray
Write-Host "    B) Install PostgreSQL 16 for Windows: https://www.postgresql.org/download/windows/" -ForegroundColor DarkGray
Write-Host "       Then set: `$env:DATABASE_URL='postgres://ak_terminal:ak_terminal_dev@localhost:5432/ak_terminal'" -ForegroundColor DarkGray

Write-Host ""
Write-Host "Launch desktop:" -ForegroundColor Green
Write-Host "  cd apps\desktop" -ForegroundColor White
Write-Host "  npm run tauri dev" -ForegroundColor White
