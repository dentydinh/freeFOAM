# freeFOAM Studio

Direct 3D CAD and OpenFOAM CFD workstation built with a modular Rust desktop host (`eframe` / `egui 0.38` / `wgpu 30`) and a native C++20 geometry/compute daemon backed by NVIDIA SMLib v1.0.2, OpenCASCADE 7.8.1, VTK 9.4.2, and WSL2 OpenFOAM v2412.

> **Download**: Pre-built Windows x64 binaries are available on [GitHub Releases](https://github.com/dentydinh/freeFOAM/releases/tag/v0.1.1). See [ROADMAP.md](ROADMAP.md) for completed milestones and upcoming features.

## Screenshots

| 2D Sketching, OSNAP & Live Dimensions | 3D Geometry Tools & Floating HUDs |
| :---: | :---: |
| ![2D Sketching and OSNAP](docs/images/cad-sketch-osnap.png) | ![3D Pull Workspace](docs/images/cad-pull-workspace.png) |

| `snappyHexMesh` Refinements & Gap Control | Light Theme & Case Browser Flyout |
| :---: | :---: |
| ![snappyHexMesh Setup](docs/images/meshing-snappy-setup.png) | ![Light Theme Workspace](docs/images/workspace-light-case-browser.png) |

## End-to-End Validation Case

- **[ISO 5167 Venturi Tube Benchmark (`examples/venturiTube/`)](examples/venturiTube/README.md)** — Full workflow built natively in freeFOAM Studio v0.1.1 (SMLib 2D Sketch → 3D Revolve → `cfMesh` `135,784` cells + 3 wall layers, `Mesh OK.` → OpenFOAM v2412 `simpleFoam` `kOmegaSST`, `0.00013%` mass error, `~89%` diffuser pressure recovery → ParaView 6.2.0 renders & Bernoulli centerline validation).

## Architecture

- `src/studio/client` (`freeFOAMStudio.exe`): Full-bleed 3D viewport host with floating translucent tool palettes, 2D sketching, direct B-Rep Pull/Move gizmos, CAD history, OpenFOAM setup dialogs, and embedded WSL2 terminal.
- `src/studio/uikit` (`freeFOAMUiKit.dll`): Reusable design-system widgets, tokens, typography, and `DialogShell`.
- `src/studio/gpu` (`freeFOAMGpu.dll`): `wgpu 30` reversed-Z surface/edge/mesh renderer, section clipping, and `R32Uint` GPU picking.
- `src/studio/protocol` (`freeFOAMProtocol.dll`): Shared FlatBuffers binary RPC schemas, case dictionary formatters, and project persistence types.
- `src/engine`: Native C++20 daemon (`freeFOAMEngine.exe`) with NVIDIA SMLib v1.0.2 B-Rep CAD ops (`freeFOAMCad.dll`), dynamically linked OCCT 7.8.1 STEP/IGES import (`freeFOAMOcct.dll`), static VTK 9.4.2 mesh/post-processing (`freeFOAMVtk.dll`), and WSL2 compute bridge (`freeFOAMCompute.dll`).
- `src/protocol`: Google FlatBuffers schemas (`.fbs`) defining wire contracts between Studio and Engine.
- `assets`: Templates, UI guides, and resource files.

## Quick Start (Windows x64)

1. Download `freeFOAM-Studio-v0.1.1-win64.zip` from [GitHub Releases](https://github.com/dentydinh/freeFOAM/releases/tag/v0.1.1) and extract it to a writable directory.
2. Install prerequisites:
   - Microsoft Visual C++ Redistributable (2022, x64)
   - WSL2 with OpenFOAM v2412 (for meshing and solver execution)
3. Launch `freeFOAM-Studio-v0.1.1-win64\studio\freeFOAMStudio.exe` (automatically spawns `engine\freeFOAMEngine.exe`).

## Build from Source

### Prerequisites
- Rust toolchain (Edition 2024 support)
- CMake 3.24+ and MSVC 2022 Build Tools
- Third-party SDK paths:
  - `-DSMLIB_ROOT=<path-to-NVIDIA-SMLib-v1.0.2>`
  - `-DOCCT_ROOT=<path-to-OpenCASCADE-7.8.1>`
  - `-DVTK_DIR=<path-to-VTK-9.4.2-cmake-dir>`

### Build & Stage
```powershell
scripts/buildAll.ps1 -Jobs 8
```
Use `-Offline` when building with a vendored/cached Cargo registry, or `-Fast` for the `releaseFast` Rust profile.

### Verification
```powershell
cargo check --workspace -j 8
python scripts/audit_ui_gate.py
```

## Known Limitations (v0.1.1)

- Windows 10/11 + WSL2 is the primary target platform in v0.1.1.
- Full-solid `OffsetAll` and `ShellBody` operations may fail on complex imported raw NURBS IGES shells due to native kernel constraints.

## Community & Contributing

- **Discussions (Q&A, ideas, design feedback — no fork required)**: [GitHub Discussions](https://github.com/dentydinh/freeFOAM/discussions)
- **Bug Reports & Feature Requests**: [GitHub Issues](https://github.com/dentydinh/freeFOAM/issues/new/choose)
- **Pull Requests**: target `main` using short-lived topic branches and follow [CONTRIBUTING.md](CONTRIBUTING.md).

## License

Licensed under the **GNU General Public License v3.0 (GPL-3.0)**. See [LICENSE](LICENSE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
