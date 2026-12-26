$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$engineDist = Join-Path $root "dist\engine\freeFOAMEngine.exe"
$engineBuild = Join-Path $root "build\engine\Release\freeFOAMEngine.exe"
$engineExe = if (Test-Path $engineDist) { $engineDist } else { $engineBuild }

$clientDist = Join-Path $root "dist\studio\freeFOAMStudio.exe"
$clientTarget = Join-Path $root "target\release\freeFOAMStudio.exe"
$clientExe = if (Test-Path $clientDist) { $clientDist } else { $clientTarget }

$procs = @()
try {
    if (Test-Path $engineExe) {
        $procs += Start-Process -FilePath $engineExe -ArgumentList "--host 127.0.0.1 --port 12346" -WorkingDirectory (Split-Path $engineExe) -WindowStyle Hidden -PassThru
    }
    Start-Sleep -Milliseconds 300
    if (Test-Path $clientExe) {
        Start-Process -FilePath $clientExe -WorkingDirectory $root -Wait
    }
} finally {
    foreach ($p in $procs) {
        if ($p -and !$p.HasExited) {
            Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        }
    }
}
