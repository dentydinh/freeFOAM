param(
    [string]$VtkSource = (Join-Path $PSScriptRoot "..\..\sdk\VTK-9.4.2"),
    [string]$BuildDir = (Join-Path $PSScriptRoot "..\..\sdk\VTK-9.4.2-minimal-build"),
    [string]$InstallDir = (Join-Path $PSScriptRoot "..\..\sdk\VTK-9.4.2-minimal"),
    [switch]$SkipFluentCff,
    [switch]$SkipCgns,
    [int]$Jobs = [Environment]::ProcessorCount
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path (Join-Path $VtkSource "CMakeLists.txt"))) {
    throw "VTK source not found at: $VtkSource"
}

$fluentCff = if ($SkipFluentCff) { "NO" } else { "YES" }
$cgns = if ($SkipCgns) { "NO" } else { "YES" }

$cmakeArgs = @(
    "-S", $VtkSource,
    "-B", $BuildDir,
    "-DCMAKE_BUILD_TYPE=Release",
    "-DCMAKE_INSTALL_PREFIX=$InstallDir",
    "-DBUILD_SHARED_LIBS=OFF",
    "-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreadedDLL",
    "-DVTK_BUILD_TESTING=OFF",
    "-DVTK_BUILD_EXAMPLES=OFF",
    "-DVTK_WRAP_PYTHON=OFF",
    "-DVTK_WRAP_JAVA=OFF",
    "-DVTK_LEGACY_REMOVE=ON",
    "-DVTK_USE_MPI=OFF",
    "-DVTK_SMP_IMPLEMENTATION_TYPE=STDThread",
    "-DVTK_GROUP_ENABLE_StandAlone=DONT_WANT",
    "-DVTK_GROUP_ENABLE_Rendering=DONT_WANT",
    "-DVTK_GROUP_ENABLE_Views=NO",
    "-DVTK_GROUP_ENABLE_Imaging=DONT_WANT",
    "-DVTK_GROUP_ENABLE_Web=NO",
    "-DVTK_GROUP_ENABLE_Qt=NO",
    "-DVTK_MODULE_ENABLE_VTK_RenderingOpenGL2=NO",
    "-DVTK_MODULE_ENABLE_VTK_RenderingUI=NO",
    "-DVTK_MODULE_ENABLE_VTK_RenderingContextOpenGL2=NO",
    "-DVTK_MODULE_ENABLE_VTK_InteractionStyle=NO",
    "-DVTK_MODULE_ENABLE_VTK_InteractionWidgets=NO",
    "-DVTK_MODULE_DEFAULT_ENABLE=DONT_WANT",
    "-DVTK_MODULE_ENABLE_VTK_CommonCore=YES",
    "-DVTK_MODULE_ENABLE_VTK_CommonDataModel=YES",
    "-DVTK_MODULE_ENABLE_VTK_CommonExecutionModel=YES",
    "-DVTK_MODULE_ENABLE_VTK_FiltersCore=YES",
    "-DVTK_MODULE_ENABLE_VTK_FiltersGeneral=YES",
    "-DVTK_MODULE_ENABLE_VTK_FiltersGeometry=YES",
    "-DVTK_MODULE_ENABLE_VTK_FiltersExtraction=YES",
    "-DVTK_MODULE_ENABLE_VTK_FiltersVerdict=YES",
    "-DVTK_MODULE_ENABLE_VTK_FiltersModeling=YES",
    "-DVTK_MODULE_ENABLE_VTK_IOGeometry=YES",
    "-DVTK_MODULE_ENABLE_VTK_IOParallel=YES",
    "-DVTK_MODULE_ENABLE_VTK_IOLegacy=YES",
    "-DVTK_MODULE_ENABLE_VTK_IOXML=YES",
    "-DVTK_MODULE_ENABLE_VTK_IOFLUENTCFF=$fluentCff",
    "-DVTK_MODULE_ENABLE_VTK_IOCGNSReader=$cgns"
)

$hasNinja = $null -ne (Get-Command ninja -ErrorAction SilentlyContinue)
if ($hasNinja) {
    $cmakeArgs = @("-G", "Ninja") + $cmakeArgs
} else {
    $vtkSrcNative = [System.IO.Path]::GetFullPath($VtkSource).TrimEnd('\')
    $cmakeArgs += "-DCMAKE_CXX_FLAGS_RELEASE=/MD /O2 /Ob2 /DNDEBUG /MP /d1trimfile:$vtkSrcNative"
    $cmakeArgs += "-DCMAKE_C_FLAGS_RELEASE=/MD /O2 /Ob2 /DNDEBUG /MP /d1trimfile:$vtkSrcNative"
}

Write-Host "Configuring VTK Minimal Static Data-Only ($Jobs CPU threads)..."
& cmake @cmakeArgs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Building VTK Minimal with $Jobs parallel jobs..."
if ($hasNinja) {
    & cmake --build $BuildDir --parallel $Jobs
} else {
    & cmake --build $BuildDir --config Release --parallel $Jobs -- /m:$Jobs
}
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Installing VTK Minimal to $InstallDir..."
& cmake --install $BuildDir --config Release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "Done. Pass -DVTK_DIR=$InstallDir\lib\cmake\vtk-9.4 to freeFOAM-engine."
