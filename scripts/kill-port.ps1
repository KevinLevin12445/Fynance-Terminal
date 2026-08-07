param([int]$Port = 1420)
$procs = Get-NetTCPConnection -LocalPort $Port -State Listen -ErrorAction SilentlyContinue |
         Select-Object -ExpandProperty OwningProcess -Unique
if ($procs) {
  foreach ($pid in $procs) {
    Stop-Process -Id $pid -Force -ErrorAction SilentlyContinue
  }
  Write-Host "Cleared port $Port"
} else {
  Write-Host "Port $Port is free"
}
