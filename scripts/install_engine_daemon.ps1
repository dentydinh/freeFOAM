param(
    [string]$EngineExe = "",
    [string]$BindHost = "127.0.0.1",
    [int]$Port = 12346,
    [int]$MaxThreads = 0,
    [int]$IdleUnloadMin = 30,
    [string]$Token = "",
    [switch]$OpenLanFirewall,
    [switch]$Uninstall
)

$ErrorActionPreference = "Stop"
$taskName = "freeFOAMEngineUserDaemon"

if ($Uninstall) {
    Unregister-ScheduledTask -TaskName $taskName -Confirm:$false -ErrorAction SilentlyContinue
    Write-Host "Removed scheduled task: $taskName"
    exit 0
}

if (-not $EngineExe) {
    $root = Split-Path -Parent $PSScriptRoot
    $distEngine = Join-Path $root "dist\engine\freeFOAMEngine.exe"
    $buildEngine = Join-Path $root "build\engine\Release\freeFOAMEngine.exe"
    $EngineExe = if (Test-Path $distEngine) { $distEngine } else { $buildEngine }
}
if (-not (Test-Path $EngineExe)) {
    throw "freeFOAMEngine.exe not found at: $EngineExe"
}

$argList = "--host $BindHost --port $Port --idle-unload-min $IdleUnloadMin"
if ($MaxThreads -gt 0) { $argList += " --max-threads $MaxThreads" }
if ($Token) { $argList += " --token $Token" }

$action = New-ScheduledTaskAction -Execute $EngineExe -Argument $argList -WorkingDirectory (Split-Path $EngineExe)
$trigger = New-ScheduledTaskTrigger -AtLogOn
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -RestartCount 3 -RestartInterval (New-TimeSpan -Minutes 1)

Register-ScheduledTask -TaskName $taskName -Action $action -Trigger $trigger -Settings $settings -Force | Out-Null
Start-ScheduledTask -TaskName $taskName
Write-Host "Registered & started zero-admin user daemon: $taskName ($BindHost`:$Port)"

if ($OpenLanFirewall) {
    New-NetFirewallRule -DisplayName "freeFOAMEngine LAN" -Direction Inbound -Protocol TCP -LocalPort $Port -Action Allow -ErrorAction Stop | Out-Null
    Write-Host "Opened inbound TCP firewall rule on port $Port"
}
