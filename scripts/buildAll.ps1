param(
    [switch]$Fast,
    [switch]$Offline,
    [int]$Jobs = [Environment]::ProcessorCount
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$rustProfileDir = if ($Fast) { "releaseFast" } else { "release" }

Push-Location $root
try {
    $cargoArgs = @("build")
    if ($Fast) {
        $cargoArgs += @("--profile", "releaseFast")
    } else {
        $cargoArgs += "--release"
    }
    if ($Offline) {
        $cargoArgs += "--offline"
    }
    $cargoArgs += @("-j", "$Jobs")
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

$engineSrc = Join-Path $root "src\engine"
$engineBuild = Join-Path $root "build\engine"

Push-Location $engineSrc
try {
    cmake --preset win-x64-release
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    cmake --build --preset win-x64-release --parallel $Jobs -- /m:$Jobs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}

$distStudio = Join-Path $root "dist\studio"
$distEngine = Join-Path $root "dist\engine"
$distEngineThirdParty = Join-Path $distEngine "thirdParty"

Add-Type -AssemblyName Microsoft.VisualBasic
if (Test-Path $distStudio) {
    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($distStudio, 'OnlyErrorDialogs', 'SendToRecycleBin')
}
if (Test-Path $distEngine) {
    [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($distEngine, 'OnlyErrorDialogs', 'SendToRecycleBin')
}
New-Item -ItemType Directory -Force -Path $distStudio | Out-Null
New-Item -ItemType Directory -Force -Path $distEngineThirdParty | Out-Null

$expectedStudioBins = @(
    "freeFOAMStudio.exe",
    "freeFOAMProtocol.dll",
    "freeFOAMUiKit.dll",
    "freeFOAMGpu.dll"
)
foreach ($bin in $expectedStudioBins) {
    $srcPath = Join-Path $root "target\$rustProfileDir\$bin"
    if (-not (Test-Path $srcPath)) {
        throw "Missing studio artifact: $srcPath"
    }
    Copy-Item -Path $srcPath -Destination (Join-Path $distStudio $bin) -Force
}
$rustLibDir = (& rustc --print target-libdir).Trim()
$stdDlls = @(Get-ChildItem -Path $rustLibDir -Filter "std-*.dll" -File)
if ($stdDlls.Count -eq 0) {
    throw "Missing Rust std-*.dll in $rustLibDir"
}
foreach ($dll in $stdDlls) {
    Copy-Item -Path $dll.FullName -Destination (Join-Path $distStudio $dll.Name) -Force
}

$engineRelease = Join-Path $engineBuild "Release"
$expectedEngineBins = @(
    "freeFOAMEngine.exe",
    "freeFOAMEngineHost.dll",
    "freeFOAMCore.dll",
    "freeFOAMOcct.dll",
    "freeFOAMCad.dll",
    "freeFOAMVtk.dll",
    "freeFOAMCompute.dll"
)
foreach ($bin in $expectedEngineBins) {
    $srcPath = Join-Path $engineRelease $bin
    if (-not (Test-Path $srcPath)) {
        throw "Missing engine artifact: $srcPath"
    }
    Copy-Item -Path $srcPath -Destination (Join-Path $distEngine $bin) -Force
}

$srcThirdParty = Join-Path $engineRelease "thirdParty"
if (-not (Test-Path $srcThirdParty)) {
    throw "Missing engine thirdParty directory: $srcThirdParty"
}
Copy-Item -Path (Join-Path $srcThirdParty "*") -Destination $distEngineThirdParty -Recurse -Force

$vtkDlls = @(Get-ChildItem -Path $distEngine -Recurse -Filter "vtk*.dll" -File)
$VTK_DLL_COUNT = $vtkDlls.Count
Write-Host "VTK_DLL_COUNT=$VTK_DLL_COUNT"
if ($VTK_DLL_COUNT -ne 0) {
    throw "Expected VTK_DLL_COUNT == 0, found $VTK_DLL_COUNT VTK DLLs in $distEngine"
}

$engineExes = @(Get-ChildItem -Path $distEngine -Filter "*.exe" -File)
if ($engineExes.Count -ne 1 -or $engineExes[0].Name -ne "freeFOAMEngine.exe") {
    throw "Expected only freeFOAMEngine.exe in $distEngine, found: $($engineExes.Name -join ', ')"
}

$rootExtraDlls = @(Get-ChildItem -Path $distEngine -Filter "*.dll" -File | Where-Object { $_.Name -notlike "freeFOAM*.dll" })
if ($rootExtraDlls.Count -ne 0) {
    throw "Found non-freeFOAM DLLs outside thirdParty/: $($rootExtraDlls.Name -join ', ')"
}

$junkFiles = @(Get-ChildItem -Path (Join-Path $root "dist") -Recurse -File | Where-Object { $_.Extension -in @(".pdb", ".lib", ".exp") })
if ($junkFiles.Count -ne 0) {
    throw "Found disallowed build metadata in dist/: $($junkFiles.Name -join ', ')"
}

$distTemplates = Join-Path $root "dist\assets\templates"
$srcTemplates = Join-Path $root "assets\templates"
if (Test-Path $srcTemplates) {
    New-Item -ItemType Directory -Force -Path $distTemplates | Out-Null
    Copy-Item -Path (Join-Path $srcTemplates "*") -Destination $distTemplates -Recurse -Force
}
$distGuides = Join-Path $root "dist\assets\i18n\guide\en_US"
$srcGuides = Join-Path $root "assets\i18n\guide\en_US"
if (Test-Path $srcGuides) {
    New-Item -ItemType Directory -Force -Path $distGuides | Out-Null
    Copy-Item -Path (Join-Path $srcGuides "*") -Destination $distGuides -Recurse -Force
}
$srcHeader = Join-Path $root "assets\headerFreeFOAM"
if (Test-Path $srcHeader) {
    $distAssetsRoot = Join-Path $root "dist\assets"
    New-Item -ItemType Directory -Force -Path $distAssetsRoot | Out-Null
    Copy-Item -Path $srcHeader -Destination (Join-Path $distAssetsRoot "headerFreeFOAM") -Force
}

Write-Host "Staged Studio -> $distStudio, Engine -> $distEngine, and Assets -> dist\assets (6 C++ DLLs, thirdParty isolated)"
