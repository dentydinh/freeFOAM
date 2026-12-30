# freeFOAM Studio

Direct 3D CAD and OpenFOAM CFD workstation built with Rust (`eframe` / `egui 0.38` / `wgpu 30`) and a native C++20 engine (`NVIDIA SMLib v1.0.2`, `OCCT 7.8.1`, `VTK 9.4.2`, `WSL2 OpenFOAM v2412`).

> **Download**: [v0.1.1 Windows x64 Release](https://github.com/dentydinh/freeFOAM/releases/tag/v0.1.1) · **Benchmark**: [ISO 5167 Venturi Tube Walkthrough](examples/venturiTube/README.md) · **Roadmap**: [ROADMAP.md](ROADMAP.md)

## Showcase (CAD → Mesh → Solve → Post)

| 3D B-Rep CAD & Named Patch Assignment | `cfMesh` Crinkle Mesh Slice & `checkMesh OK` |
| :---: | :---: |
| ![Named Patch Dialog](docs/images/examples/venturiTube/03_named_patches_3d.png) | ![cfMesh Crinkle Slice and checkMesh OK](docs/images/examples/venturiTube/04_cfmesh_throat_layers.png) |

| Live `simpleFoam` Residuals Monitor | ParaView 6.2.0 Velocity Contour (`|U|`) |
| :---: | :---: |
| ![Solver Residuals Monitor](docs/images/examples/venturiTube/05_simplefoam_residuals.png) | ![ParaView Velocity Slice](docs/images/examples/venturiTube/06_paraview_velocity_slice.png) |

See [examples/venturiTube/README.md](examples/venturiTube/README.md) for the full 9-step CAD-to-CFD case (`135,784` cells, `0.00013%` mass balance, `~89%` diffuser recovery, 3D streamlines, and Bernoulli validation).

## Quick Start (Windows x64)

1. Download and extract `freeFOAM-Studio-v0.1.1-win64.zip` from [GitHub Releases](https://github.com/dentydinh/freeFOAM/releases/tag/v0.1.1).
2. Ensure **Visual C++ Redistributable (2022, x64)** and **WSL2 + OpenFOAM v2412** are installed.
3. Run `freeFOAM-Studio-v0.1.1-win64\studio\freeFOAMStudio.exe` (spawns `engine\freeFOAMEngine.exe` automatically).

## Architecture

- **`src/studio/`**: Modular Rust desktop host (`freeFOAMStudio.exe`, `freeFOAMUiKit.dll`, `freeFOAMGpu.dll`, `freeFOAMProtocol.dll`) with `wgpu 30` reversed-Z viewport, GPU picking, floating HUDs, and embedded WSL2 terminal.
- **`src/engine/`**: Native C++20 daemon (`freeFOAMEngine.exe`) integrating SMLib v1.0.2 B-Rep CAD (`freeFOAMCad.dll`), OCCT 7.8.1 import (`freeFOAMOcct.dll`), static VTK 9.4.2 mesh/slicing (`freeFOAMVtk.dll`), and WSL2 OpenFOAM bridge (`freeFOAMCompute.dll`).
- **`src/protocol/` & `assets/`**: 100% Google FlatBuffers binary RPC (`.fbs`/`.ffb`/`.ffproj`), explicit OpenFOAM v2412 dictionary emitters, and UI guide assets.

## Build from Source

Requires Rust (Edition 2024), CMake 3.24+, MSVC 2022, and SDK paths (`SMLIB_ROOT`, `OCCT_ROOT`, `VTK_DIR`):

```powershell
scripts/buildAll.ps1 -Jobs 8
python scripts/audit_ui_gate.py
```

## Community & License

- [GitHub Discussions](https://github.com/dentydinh/freeFOAM/discussions) · [Issues](https://github.com/dentydinh/freeFOAM/issues/new/choose) · [Contributing](CONTRIBUTING.md)
- Licensed under **GNU GPL-3.0** ([LICENSE](LICENSE) · [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)).
