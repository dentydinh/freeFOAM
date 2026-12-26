$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$flatc = Join-Path $root "vendor\flatbuffers\bin\flatc.exe"
if (-not (Test-Path $flatc)) {
    throw "Missing flatc.exe at $flatc"
}

$cadFbs = Join-Path $root "src\protocol\cadRpc.fbs"
$assetsFbs = Join-Path $root "src\protocol\assetsCatalog.fbs"
$engineFbs = Join-Path $root "src\protocol\engineRpc.fbs"
$computeFbs = Join-Path $root "src\protocol\computeRpc.fbs"
$engineCoreDir = Join-Path $root "src\engine\core"
$protoWireDir = Join-Path $root "src\studio\protocol\wire"
$pyOut = Join-Path $root "scratch\fbgen"

New-Item -ItemType Directory -Force -Path $pyOut, $engineCoreDir, $protoWireDir | Out-Null

& $flatc --cpp --scoped-enums --gen-object-api -o $engineCoreDir $cadFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Move-Item -Force (Join-Path $engineCoreDir "cadRpc_generated.h") (Join-Path $engineCoreDir "cadRpcGenerated.h")

& $flatc --cpp --scoped-enums --gen-object-api -o $engineCoreDir $engineFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Move-Item -Force (Join-Path $engineCoreDir "engineRpc_generated.h") (Join-Path $engineCoreDir "engineRpcGenerated.h")

& $flatc --cpp --scoped-enums --gen-object-api -o $engineCoreDir $computeFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Move-Item -Force (Join-Path $engineCoreDir "computeRpc_generated.h") (Join-Path $engineCoreDir "computeRpcGenerated.h")

& $flatc --rust -o $protoWireDir $cadFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Move-Item -Force (Join-Path $protoWireDir "cadRpc_generated.rs") (Join-Path $protoWireDir "cadRpcGenerated.rs")

& $flatc --rust -o $protoWireDir $assetsFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Move-Item -Force (Join-Path $protoWireDir "assetsCatalog_generated.rs") (Join-Path $protoWireDir "assetsCatalogGenerated.rs")

& $flatc --rust -o $protoWireDir $engineFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Move-Item -Force (Join-Path $protoWireDir "engineRpc_generated.rs") (Join-Path $protoWireDir "engineRpcGenerated.rs")

& $flatc --rust -o $protoWireDir $computeFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Move-Item -Force (Join-Path $protoWireDir "computeRpc_generated.rs") (Join-Path $protoWireDir "computeRpcGenerated.rs")

& $flatc --python -o $pyOut $cadFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& $flatc --python -o $pyOut $assetsFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& $flatc --python -o $pyOut $engineFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
& $flatc --python -o $pyOut $computeFbs
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "FlatBuffers codegen complete."
