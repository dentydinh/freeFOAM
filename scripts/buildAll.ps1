param(
    [switch]$Fast,
    [switch]$Offline,
    [int]$Jobs = [Environment]::ProcessorCount
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

$rustProfileDir = if ($Fast) { "releaseFast" } else { "release" }

Push-Location $root
$prevEncodedRustFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
    $cargoHome = $cargoHome.TrimEnd('\')
    $userHome = $env:USERPROFILE.TrimEnd('\')
    $rootNorm = $root.TrimEnd('\')
    $rootPosix = $rootNorm.Replace('\', '/')
    $cargoHomePosix = $cargoHome.Replace('\', '/')
    $userHomePosix = $userHome.Replace('\', '/')
    $rustFlagsList = @(
        "-C", "prefer-dynamic",
        "--remap-path-prefix=$cargoHome=/cargo",
        "--remap-path-prefix=$cargoHomePosix=/cargo",
        "--remap-path-prefix=$rootNorm=/src",
        "--remap-path-prefix=$rootPosix=/src",
        "--remap-path-prefix=$userHome=/home",
        "--remap-path-prefix=$userHomePosix=/home",
        "-C", "link-arg=/PDBALTPATH:%_PDB%"
    )
    $env:CARGO_ENCODED_RUSTFLAGS = ($rustFlagsList -join ([char]0x1F))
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
    if ($null -eq $prevEncodedRustFlags) {
        Remove-Item Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue
    } else {
        $env:CARGO_ENCODED_RUSTFLAGS = $prevEncodedRustFlags
    }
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

$distVtkDll = Join-Path $distEngine "freeFOAMVtk.dll"
$pySanitize = @'
import re, struct, sys

def neutralPrefix(n, sep):
    if n <= 1:
        return sep[:n]
    base = b"third_party"
    if n - 1 == len(base):
        return base + sep
    if n - 1 > len(base):
        extra = n - 1 - len(base)
        if extra >= 4:
            return b"src" + sep + b"_" * (extra - 4) + base + sep
        return base + b"_" * extra + sep
    return b"s" * (n - 1) + sep

dllPath = sys.argv[1]
with open(dllPath, "rb") as f:
    data = bytearray(f.read())
peOff = struct.unpack_from("<I", data, 0x3C)[0]
if data[peOff:peOff + 4] != b"PE\x00\x00":
    raise RuntimeError("Invalid PE signature")
numSections = struct.unpack_from("<H", data, peOff + 6)[0]
optHdrSize = struct.unpack_from("<H", data, peOff + 20)[0]
secTable = peOff + 24 + optHdrSize
rdataRange = None
for i in range(numSections):
    off = secTable + i * 40
    secName = bytes(data[off:off + 8]).rstrip(b"\x00")
    if secName == b".rdata":
        rawSize = struct.unpack_from("<I", data, off + 16)[0]
        rawPtr = struct.unpack_from("<I", data, off + 20)[0]
        rdataRange = (rawPtr, rawPtr + rawSize)
        break
if rdataRange is None:
    raise RuntimeError("Missing .rdata section")
pat = re.compile(rb"[A-Za-z]:[\\/](?:[^\\/\x00\"<>|\r\n]{1,64}[\\/]){1,4}(?=VTK-[0-9.]+(?:[\\/-]))")
start, end = rdataRange
count = 0
def repl(m):
    global count
    count += 1
    raw = m.group(0)
    return neutralPrefix(len(raw), raw[-1:])
sliceBytes = bytes(data[start:end])
newSlice = pat.sub(repl, sliceBytes)
if count > 0:
    data[start:end] = newSlice
    with open(dllPath, "wb") as f:
        f.write(data)
print(f"VTK_RDATA_PATHS_NORMALIZED={count}")
'@
$pySanitize | python - $distVtkDll
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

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
