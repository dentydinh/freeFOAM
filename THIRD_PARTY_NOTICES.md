# Third-Party Notices

**freeFOAM Studio** is licensed under the **GNU General Public License v3.0 (GPL-3.0)**. It incorporates or dynamically links against the following third-party software components, which remain under their respective upstream licenses:

| Component | Version | License | Linkage / Usage |
|---|---|---|---|
| NVIDIA SMLib / USD BRep | 1.0.2 | Apache-2.0 | B-Rep CAD kernel in `freeFOAMEngine` |
| OpenUSD | 25.11 | TOST-1.0 | USD B-Rep import/export bridge |
| Intel oneTBB | 2021+ | Apache-2.0 | Parallel runtime dependency |
| OpenCASCADE Technology (OCCT) | 7.8.1 | LGPL-2.1 with OCCT Exception | Dynamically linked STEP/IGES import bridge (`freeFOAMOcct.dll`) |
| Visualization Toolkit (VTK) | 9.4.2 | BSD-3-Clause | Static data-only mesh/post-processing library in `freeFOAMVtk.dll` |
| Eigen3 | 3.4 | MPL-2.0 | Header-only linear algebra |
| Google FlatBuffers | 25.12.19 | Apache-2.0 | Binary RPC, asset, and project serialization |
| Rust Studio crates (`eframe`, `egui`, `wgpu`, `tokio`, `alacritty_terminal`) | workspace versions | MIT / Apache-2.0 | Desktop UI host, GPU renderer, async runtime, and embedded terminal |

See the respective upstream license files distributed with each SDK/crate for full terms and copyright notices.
OpenCASCADE Technology is dynamically linked via `freeFOAMOcct.dll` in compliance with the LGPL-2.1 with OCCT Exception.
