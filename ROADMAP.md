# freeFOAM Studio Roadmap

This document tracks the core engineering milestones completed in **v0.1.0** and the planned direction for upcoming public releases.

## v0.1.0 — Foundation Release (Completed)

### Desktop Shell & UI/UX (`src/studio/`)
- Modular Rust workstation (`freeFOAMStudio.exe`, `freeFOAMUiKit.dll`, `freeFOAMGpu.dll`, `freeFOAMProtocol.dll`) built on `eframe` / `egui 0.38` and `wgpu 30`.
- Full-bleed 3D viewport with reversed-Z surface/edge/mesh rendering, `R32Uint` GPU face picking, depth-peel selection, and multi-plane section clipping.
- Unified `freeFOAMUiKit` design system (Dark & Light themes, `DialogShell` floating translucent HUDs, zero layout shift, industry-standard mouse navigation presets).
- Custom `fF` application icon, standalone 5-second frameless boot splash screen with background engine/WSL2 probing, and GNU GPL-3.0 licensing.
- Anchored Case Folder flyout with asynchronous lazy directory scanning, separated **Engine & Command Log** popover (`All / Errors / SMLib / Commands`), and dedicated ANSI WSL2 terminal.

### Native 3D CAD Kernel (`src/engine/cad/`)
- 100% Google FlatBuffers binary RPC (`CADM` v1 zstd-compressed mesh packets + `.ffproj` project persistence).
- Native NVIDIA SMLib v1.0.2 B-Rep modeling: 2D Sketching (`Tab`/`Space`/`Enter` dual-dimension lock, OSNAP, construction geometry, Offset/Fillet/Trim/Boolean 2D, Solidify), Pull (Extrude/Offset/Fillet/Chamfer/Draft), 6-DOF Move/Rotate/Scale, Split Body/Face, Combine Boolean, Shell, Enclosure, Fluid Volume Extraction, Share Topology, Mirror, Pattern, Loft, Revolve, Pipe Sweep, and Project Imprint.
- STEP / IGES / BREP / USD / SMB / STL import and watertight meshing STL export via dynamically linked OCCT 7.8.1 and native SMLib canonicalization.
- Parametric CAD History tree with cache-backed rollback, undo/redo, and hash-gated Named Patch rematching.

### OpenFOAM CFD & Post-Processing (`src/engine/compute/`, `src/engine/vtk/`)
- Zero-guessing explicit OpenFOAM v2412 dictionary generation (`snappyHexMesh`, `cfMesh`, `blockMesh`, `controlDict`, `fvSchemes`, `fvSolution`, `decomposeParDict`, `0/*` boundary fields).
- Static data-only VTK 9.4.2 skin mesh visualization, planar and crinkle section slicing, mesh quality inspection, and live solver residual telemetry.

## v0.1.1 — Patch, Stability & Performance Release (Completed)

- **OpenFOAM v2412 Setup, BCs & Parallel (`#4`, `#7`–`#11`)**: Automatic unused turbulence field archival (`freeFOAM/backup/unusedFields/`), `system/controlDict` residual field sync, physical `0/omega` / `0/epsilon` initialization, `fixedValueTurb`/`compressibleAlphatWallFunction`/`Prt` & `buoyantBoussinesqSimpleFoam` fixes, case-insensitive `laminar` + full `LES` (`delta cubeRootVol`), automatic material/thermo sync on solver switch, `decompDictsHash` invalidation for parallel `decomposePar -force`, and OpenFOAM v2412 `system/setFieldsDict` generation with async `CasePatch` chaining.
- **Meshing & VTK Post-Processing (`#5`, `#6`, `#12`–`#16`)**: Strict `.fms`/`.eMesh` disk mtime/size + shell guards for `cfMesh` and `snappyHexMesh`, `improveMeshQuality` enabled by default, `keepCellsIntersectingBoundary 1` warning, `checkMesh -allGeometry -allTopology` UI surfacing, `2^n` octree ratio validation + 1-click Snap, poly STL `parsePatchSpec` named-patch export, `cfMesh` `scaleX/Y/Z` + `edgeMeshRefinement` + `hollowCone` `topoSetDict`, `extrudeMesh` `sectorCoeffs`/`point`, and real VTK `computeQuality("nonortho")` + Jacobian threshold fix.
- **CAD Engine, Host Stability & Model Load Performance (`#17`–`#22`)**: Fixed `PullModify bothSides` heap use-after-free, UTF-8 Windows Unicode path safety + detached HTTP `try/catch`, single-pass multi-body `.ffproj` reopen, `cadBarrierGen` `liveDragInFlight` deadlock fix, `MeshLoadError` spinner cleanup, and model load speedup (eliminated redundant mass quadrature on import/cache, zero-alloc `strtof` ASCII STL parser, lazy `SmPolyBrep`, STL `.cadm` cache, per-face vertex welding, and zero-Vec-per-edge UI indexing).

## v0.2.0 — Planned Improvements

- **Technical Documentation Portal (`dentydinh.github.io`)**: Publish full FlatBuffers `ff.cad` RPC op reference, engine initialization guides, OpenFOAM dictionary emitter specs, and end-to-end CAD-to-CFD video/screenshot showcase.
- **Embedded PowerShell & Multi-Tab Terminal**: Add optional Windows PowerShell / remote SSH tabs alongside the WSL2 OpenFOAM terminal.
- **Enhanced IGES / NURBS Robustness**: Improve analytic surface recognition (cylinders/cones/spheres) and multi-face repair workflows for complex imported IGES geometries.
- **Interactive Post-Processing**: Add VTK contour field coloring (`p`, `U`, `k`, `omega`, `T`), vector glyphs, and streamlines directly inside the `wgpu` viewport.
- **Native Linux Desktop Support**: Expand build presets and CI packaging for Linux x64 hosts running native OpenFOAM without WSL2.
- **Automated CI & Public Test Suite**: Add GitHub Actions workflows for Rust formatting/check gates and C++ engine build validation.

## Feedback & Proposals

Join [GitHub Discussions](https://github.com/dentydinh/freeFOAM/discussions) or open a [Feature Request](https://github.com/dentydinh/freeFOAM/issues/new?template=feature_request.md) / [Bug Report](https://github.com/dentydinh/freeFOAM/issues/new?template=bug_report.md) to help prioritize upcoming milestones.
