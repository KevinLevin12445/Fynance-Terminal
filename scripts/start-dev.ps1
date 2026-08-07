#!/usr/bin/env pwsh
<#
.SYNOPSIS
  AK-TERMINAL - Startup Manager v2.3
  Servicios: PostgreSQL + MT5 Bridge + Analytics + Tauri

.USAGE
  .\scripts\start-dev.ps1                # inicia todo
  .\scripts\start-dev.ps1 -BridgeOnly   # solo Python, sin Tauri
  .\scripts\start-dev.ps1 -Clean        # mata puertos ocupados primero
#>

param(
  [switch]$Clean,
  [switch]$BridgeOnly
)

$ErrorActionPreference = "Continue"

# NODE_ENV=production makes npm silently omit ALL devDependencies on install,
# removing @tauri-apps/cli, vite, vitest, etc.  Force development mode.
if ($env:NODE_ENV -eq "production") {
  Write-Host "  [WARN] NODE_ENV=production -> overriding to development" -ForegroundColor Yellow
}
$env:NODE_ENV = "development"

$ROOT          = Split-Path $PSScriptRoot -Parent
$DESKTOP       = Join-Path $ROOT "apps\desktop"
$BRIDGE_PY     = Join-Path $ROOT "bridge\mt5\server.py"
$BRIDGE_DIR    = Join-Path $ROOT "bridge\mt5"
$ANALYTICS_DIR = Join-Path $ROOT "analytics\python"
$VENV_PY       = Join-Path $ANALYTICS_DIR ".venv\Scripts\python.exe"

$PORT_BRIDGE    = 8228
$PORT_ANALYTICS = 8765
$PORT_VITE      = 1420

# ---- Helpers ----------------------------------------------------------------

function Write-Header { param([string]$T)
  Write-Host ""
  Write-Host "  $T" -ForegroundColor Cyan
  Write-Host "  $('=' * $T.Length)" -ForegroundColor DarkGray
}

function Write-Status { param([string]$Msg, [string]$State, [string]$Col = "Gray")
  Write-Host "  [$(Get-Date -F 'HH:mm:ss')] " -ForegroundColor DarkGray -NoNewline
  Write-Host "[$State]" -ForegroundColor $Col -NoNewline
  Write-Host " $Msg"
}

function Kill-Port { param([int]$Port)
  $pids = Get-NetTCPConnection -LocalPort $Port -State Listen -EA SilentlyContinue |
          Select-Object -ExpandProperty OwningProcess -Unique
  foreach ($p in $pids) {
    Stop-Process -Id $p -Force -EA SilentlyContinue
    Write-Status "Killed PID $p on port $Port" "KILL" "Yellow"
  }
  Start-Sleep -Milliseconds 400
}

function Port-Free { param([int]$Port)
  $null -eq (Get-NetTCPConnection -LocalPort $Port -State Listen -EA SilentlyContinue)
}

function Find-Python {
  if (Test-Path $VENV_PY) { return $VENV_PY }
  foreach ($c in @("python","python3","py")) {
    if (Get-Command $c -EA SilentlyContinue) { return $c }
  }
  return $null
}

function Wait-Http { param([string]$Url, [int]$Secs = 30)
  $deadline = (Get-Date).AddSeconds($Secs)
  while ((Get-Date) -lt $deadline) {
    try {
      $r = Invoke-WebRequest $Url -TimeoutSec 2 -UseBasicParsing -EA Stop
      if ($r -and $r.StatusCode -lt 500) { return $true }
    } catch { }
    Start-Sleep -Seconds 2
  }
  return $false
}

# ---- Banner -----------------------------------------------------------------

Clear-Host
Write-Host ""
Write-Host "  +==================================================+" -ForegroundColor Green
Write-Host "  |  AK-TERMINAL  -  Startup Manager  v2.3          |" -ForegroundColor Green
Write-Host "  |  PostgreSQL + MT5 Bridge + Analytics + Tauri     |" -ForegroundColor DarkGreen
Write-Host "  +==================================================+" -ForegroundColor Green

# ---- Dependency check -------------------------------------------------------

Write-Header "DEPENDENCY CHECK"

$python = Find-Python
if ($python) {
  $ver = (& $python --version 2>&1)
  Write-Status "Python: $ver  ($python)" "OK" "Green"
} else {
  Write-Status "Python not found - install Python 3.11+" "FAIL" "Red"
  exit 1
}

if (Test-Path $BRIDGE_PY) {
  Write-Status "MT5 Bridge: $BRIDGE_PY" "OK" "Green"
} else {
  Write-Status "MT5 Bridge not found at $BRIDGE_PY" "FAIL" "Red"
  exit 1
}

if (Test-Path $ANALYTICS_DIR) {
  Write-Status "Analytics: $ANALYTICS_DIR" "OK" "Green"
} else {
  Write-Status "Analytics dir not found at $ANALYTICS_DIR" "WARN" "Yellow"
}

if (-not $BridgeOnly) {
  if (Get-Command "npm" -EA SilentlyContinue) {
    Write-Status "npm $(npm --version 2>&1)" "OK" "Green"
  } else {
    Write-Status "npm not found" "FAIL" "Red"; exit 1
  }
  if (Get-Command "cargo" -EA SilentlyContinue) {
    Write-Status "cargo $(cargo --version 2>&1)" "OK" "Green"
  } else {
    Write-Status "cargo not found - install from rustup.rs" "FAIL" "Red"; exit 1
  }
}

# ---- Clean ports ------------------------------------------------------------

if ($Clean) {
  Write-Header "CLEANING PORTS"
  foreach ($p in @($PORT_BRIDGE, $PORT_ANALYTICS, $PORT_VITE)) {
    if (-not (Port-Free $p)) { Kill-Port $p }
  }
  Write-Status "All ports cleared" "OK" "Green"
} else {
  if (-not (Port-Free $PORT_VITE)) {
    Write-Status "Port $PORT_VITE busy - clearing" "WARN" "Yellow"
    Kill-Port $PORT_VITE
  }
}

# ---- Port status ------------------------------------------------------------

Write-Header "PORT STATUS"
foreach ($item in @(
  @{Name="MT5 Bridge";    Port=$PORT_BRIDGE},
  @{Name="Analytics";     Port=$PORT_ANALYTICS},
  @{Name="Vite Frontend"; Port=$PORT_VITE}
)) {
  if (Port-Free $item.Port) {
    Write-Status "$($item.Name) port $($item.Port)" "FREE" "Green"
  } else {
    Write-Status "$($item.Name) port $($item.Port) busy" "BUSY" "Yellow"
  }
}

# ---- PostgreSQL -------------------------------------------------------------

Write-Header "POSTGRESQL  (port 5432)"

$dockerOk = $null -ne (Get-Command "docker" -EA SilentlyContinue)
if ($dockerOk) {
  $pgRunning = (docker ps --filter "name=ak-terminal-postgres" --filter "status=running" -q 2>$null)
  if ($pgRunning) {
    Write-Status "PostgreSQL already running (Docker)" "REUSE" "Green"
  } else {
    Write-Status "Starting PostgreSQL container..." "WAIT" "Yellow"
    docker compose -f "$ROOT\docker-compose.yml" up -d postgres 2>&1 | Out-Null
    $pgReady = $false
    for ($i = 0; $i -lt 15; $i++) {
      Start-Sleep -Seconds 2
      $h = (docker inspect --format "{{.State.Health.Status}}" ak-terminal-postgres 2>$null)
      if ($h -eq "healthy") { $pgReady = $true; break }
    }
    if ($pgReady) {
      Write-Status "PostgreSQL ONLINE" "OK" "Green"
    } else {
      Write-Status "PostgreSQL not healthy after 30s - check: docker ps" "WARN" "Yellow"
    }
  }
} else {
  $pgPort = Get-NetTCPConnection -LocalPort 5432 -State Listen -EA SilentlyContinue
  if ($pgPort) {
    Write-Status "Local PostgreSQL on port 5432 detected" "INFO" "Cyan"
    Write-Status "Make sure user ak_terminal / db ak_terminal exist" "HINT" "DarkGray"
  } else {
    Write-Status "No Docker and no PostgreSQL on 5432 - running without persistence" "WARN" "Yellow"
  }
}

# ---- MT5 Bridge -------------------------------------------------------------

Write-Header "MT5 BRIDGE  (port $PORT_BRIDGE)"

$bridgeJob = $null
if (-not (Port-Free $PORT_BRIDGE)) {
  Write-Status "MT5 Bridge already running on $PORT_BRIDGE" "REUSE" "Green"
} else {
  $bridgeJob = Start-Job -Name "MT5Bridge" -ScriptBlock {
    param($py, $script, $dir, $port)
    Set-Location $dir
    $env:MT5_BRIDGE_PORT = $port
    & $py $script 2>&1
  } -ArgumentList $python, $BRIDGE_PY, $BRIDGE_DIR, $PORT_BRIDGE

  Write-Status "MT5 Bridge starting (job $($bridgeJob.Id))..." "WAIT" "Yellow"
  $up = Wait-Http "http://127.0.0.1:$PORT_BRIDGE/health" 20

  if ($up) {
    $connected = $false
    $account   = ""
    try {
      $hResp = Invoke-WebRequest "http://127.0.0.1:$PORT_BRIDGE/health" -UseBasicParsing -EA Stop
      $hJson = $hResp.Content | ConvertFrom-Json -EA SilentlyContinue
      $connected = $hJson -and $hJson.mt5_connected
      $account   = if ($hJson -and $hJson.account) { " (account $($hJson.account))" } else { "" }
    } catch { }
    if ($connected) {
      Write-Status "MT5 Bridge ONLINE - MT5 connected$account" "OK" "Green"
    } else {
      Write-Status "MT5 Bridge ONLINE - MT5 not connected yet" "WARN" "Yellow"
      Write-Status "Open MetaTrader 5 and log in - bridge will reconnect" "INFO" "Cyan"
    }
  } else {
    Write-Status "MT5 Bridge did not respond in 20s" "WARN" "Yellow"
    $out = Receive-Job -Job $bridgeJob -EA SilentlyContinue
    if ($out) { Write-Host ($out | Select-Object -Last 5 | Out-String) -ForegroundColor DarkGray }
  }
}

# ---- Analytics Server -------------------------------------------------------

Write-Header "ANALYTICS SERVER  (port $PORT_ANALYTICS)"

$analyticsJob = $null
if (Test-Path $ANALYTICS_DIR) {
  if (-not (Port-Free $PORT_ANALYTICS)) {
    Write-Status "Analytics already running on $PORT_ANALYTICS" "REUSE" "Green"
  } else {
    $analyticsJob = Start-Job -Name "Analytics" -ScriptBlock {
      param($py, $dir)
      Set-Location $dir
      $env:PYTHONPATH = $dir
      & $py -m ak_analytics.server 2>&1
    } -ArgumentList $python, $ANALYTICS_DIR

    Write-Status "Analytics starting (job $($analyticsJob.Id))..." "WAIT" "Yellow"
    $up = Wait-Http "http://127.0.0.1:$PORT_ANALYTICS/health" 20
    if ($up) {
      Write-Status "Analytics Server ONLINE" "OK" "Green"
    } else {
      Write-Status "Analytics Server did not respond - dependencies may be missing" "WARN" "Yellow"
      Write-Status "Run: cd analytics\python && pip install -e ." "HINT" "DarkGray"
      $out = Receive-Job -Job $analyticsJob -EA SilentlyContinue
      if ($out) { Write-Host ($out | Select-Object -Last 5 | Out-String) -ForegroundColor DarkGray }
    }
  }
} else {
  Write-Status "Analytics dir not found - skipping" "SKIP" "DarkGray"
}

# ---- Tauri App --------------------------------------------------------------

if (-not $BridgeOnly) {
  Write-Header "AK-TERMINAL APP"
  Write-Host ""

  $tauriBin = Join-Path $DESKTOP "node_modules\.bin\tauri.cmd"
  if (-not (Test-Path $tauriBin)) {
    Write-Status "devDependencies missing - installing now..." "WAIT" "Yellow"
    Push-Location $DESKTOP
    npm install --include=dev 2>&1 | Out-Null
    Pop-Location
    if (Test-Path $tauriBin) {
      Write-Status "devDependencies installed" "OK" "Green"
    } else {
      Write-Status "tauri CLI still missing after install - check npm logs" "FAIL" "Red"
      exit 1
    }
  }

  Write-Host "  Running: npm run tauri:dev  (NODE_ENV=development)" -ForegroundColor DarkGray
  if (Test-Path (Join-Path $DESKTOP "src-tauri\target")) {
    Write-Host "  Incremental build (~15-30s)" -ForegroundColor DarkGray
  } else {
    Write-Host "  First build: 3-5 minutes (compiling Rust crates)" -ForegroundColor Yellow
  }
  Write-Host ""
  Set-Location $DESKTOP
  npm run tauri:dev

} else {

  Write-Header "BRIDGES READY"
  Write-Host "  MT5 Bridge  ->  http://127.0.0.1:$PORT_BRIDGE" -ForegroundColor Green
  Write-Host "  Analytics   ->  http://127.0.0.1:$PORT_ANALYTICS" -ForegroundColor Green
  Write-Host ""
  Write-Host "  Run 'npm run tauri:dev' in apps/desktop when ready." -ForegroundColor DarkGray
  Write-Host "  Press Ctrl+C to stop bridges." -ForegroundColor DarkGray
  Write-Host ""
  try {
    while ($true) { Start-Sleep -Seconds 10 }
  } finally {
    foreach ($j in @($bridgeJob, $analyticsJob) | Where-Object { $_ }) {
      Stop-Job  $j -EA SilentlyContinue
      Remove-Job $j -Force -EA SilentlyContinue
    }
    Write-Status "All services stopped" "DONE" "Yellow"
  }

}
