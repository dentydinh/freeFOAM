# ISO 5167 Venturi Tube — End-to-End CAD-to-CFD Benchmark

Complete reproducible validation case created **100% inside freeFOAM Studio v0.1.1** (NVIDIA SMLib v1.0.2 2D Sketch + 3D Revolve → `cfMesh` + `improveMeshQuality` → OpenFOAM v2412 `simpleFoam` / `kOmegaSST` → ParaView 6.2.0 post-processing).

---

## 1. Geometry & Physics Specification

| Parameter | Value |
| :--- | :--- |
| **Standard Reference** | ISO 5167 Classic Venturi ($\beta = d/D = 0.50$) |
| **Inlet / Outlet Diameter ($D$)** | `100 mm` (`R = 0.050 m`), inlet `L1 = 150 mm`, outlet `L5 = 155 mm` |
| **Throat Diameter ($d$)** | `50 mm` (`r = 0.025 m`), throat `L3 = 50 mm` (`x ∈ [0.285, 0.335] m`) |
| **Convergent / Diffuser Angles** | Convergent `21°` (`L2 = 135 mm`) · Diffuser `7°` (`L4 = 410 mm`) |
| **Total Length / Volume / Area** | `L = 900 mm` · `V = 4.990632e-3 m³` · `A = 0.248516 m²` (`0` open edges, watertight solid) |
| **Fluid & Flow Regime** | Water (`ν = 1.004e-6 m²/s`), `U_in = 1.0 m/s`, `Re_D ≈ 1.0 × 10⁵` |
| **Solver & Turbulence** | OpenFOAM v2412 `simpleFoam` (`SIMPLE consistent`), `kOmegaSST` (`I = 5%`, `l = 0.007 m`, `k₀ = 0.00375`, `ω₀ = 15.97 s⁻¹`) |

---

## 2. Step-by-Step Workflow in freeFOAM Studio

### Step 1 — 2D Venturi Half-Profile Sketch (`freeFOAM Studio` + SMLib v1.0.2)
8 closed `SketchAddCurve` line segments on the `Oxy` plane defining the exact half-section `(0,0) → (0.900,0) → (0.900,0.050) → (0.745,0.050) → (0.335,0.025) → (0.285,0.025) → (0.150,0.050) → (0,0.050) → (0,0)`.

![Step 1: 2D Sketch Profile in freeFOAM Studio](../../docs/images/examples/venturiTube/01_studio_sketch_2d.png)

### Step 2 — 3D B-Rep Revolve (`360°` around X-axis)
`SketchRevolve` (`SmApiCreateRotationalSweep`) produces a watertight `7`-face analytic solid (`0` open edges, exact analytical volume match to 7 significant digits).

![Step 2: 3D Revolved B-Rep Solid in freeFOAM Studio](../../docs/images/examples/venturiTube/02_studio_cad_revolve.png)

### Step 3 — Named Boundary Patches & Watertight STL Export (`freeFOAM Studio`)
Faces tagged via the **Named Patch** dialog (`inlet`: `x = 0`, `outlet`: `x = 0.90 m`, `wall`: 5 revolved wall surfaces) and exported to `constant/triSurface/venturiTube.stl`.

![Step 3: Named Patch Dialog in freeFOAM Studio](../../docs/images/examples/venturiTube/03_named_patches_3d.png)

### Step 4 — `cfMesh` Crinkle Mesh Slice & `checkMesh -allGeometry -allTopology` (`freeFOAM Studio`)
Generated with `maxCellSize = 8 mm`, `boundaryCellSize = 4 mm` (exact `2¹` octree ratio), `keepCellsIntersectingBoundary = 0`, and `3` prism boundary layers (`thicknessRatio = 1.2`, `maxFirstLayerThickness = 1 mm`) on `wall`.

| Mesh Metric | Result |
| :--- | :--- |
| **Total Cells / Points / Faces** | `135,784` cells · `147,736` points · `419,164` faces |
| **Boundary Faces (`inlet` / `outlet` / `wall`)** | `856` / `856` / `18,472` |
| **Max Non-Orthogonality (Max / Avg)** | `36.98°` / `6.48°` |
| **Max Aspect Ratio / Max Skewness** | `5.884` / `1.767` |
| **`checkMesh -allGeometry -allTopology`** | **`Mesh OK.` (`0` failed checks)** |

![Step 4: Crinkle Mesh Slice and checkMesh OK in freeFOAM Studio](../../docs/images/examples/venturiTube/04_cfmesh_throat_layers.png)

### Step 5 — OpenFOAM v2412 `simpleFoam` Residuals Monitor (`freeFOAM Studio`)

![Step 5: Solver Residuals Monitor in freeFOAM Studio](../../docs/images/examples/venturiTube/05_simplefoam_residuals.png)

---

## 3. ParaView 6.2.0 Post-Processing & Quantitative Validation

### Velocity Magnitude `|U|` (`Z = 0` Mid-Plane)
Smooth acceleration from `1.0 m/s` at inlet to `4.05 m/s` centerline (`4.22 m/s` peak near throat entrance) followed by clean deceleration and boundary layer growth along the `7°` diffuser.

![Velocity Magnitude Slice in ParaView 6.2.0](../../docs/images/examples/venturiTube/06_paraview_velocity_slice.png)

### Kinematic Pressure `p/ρ` (`Z = 0` Mid-Plane)
Textbook Venturi low-pressure trough at the throat (`min(p) = -8.38 m²/s²`, centerline `-6.66 m²/s²`) with `~89%` diffuser pressure recovery (`p_inlet = +1.063 m²/s²`, `p_outlet = 0`).

![Kinematic Pressure Slice in ParaView 6.2.0](../../docs/images/examples/venturiTube/07_paraview_pressure_slice.png)

### 3D Flow Streamlines

![3D Streamlines in ParaView 6.2.0](../../docs/images/examples/venturiTube/08_paraview_streamlines_3d.png)

### Centerline Profile vs. Ideal 1D Bernoulli Theory

| Verification Metric | OpenFOAM v2412 (`simpleFoam`) | Analytical / Theory | Agreement |
| :--- | :--- | :--- | :--- |
| **Inlet Flow Rate `Q_in`** | `-7.84525 × 10⁻³ m³/s` | `-7.85398 × 10⁻³ m³/s` | `0.11%` (faceted circle) |
| **Mass Balance `|Q_in + Q_out| / |Q_in|`** | `0.00013%` (`Q_out = +7.84526 × 10⁻³`) | `0%` | Exact conservation |
| **Centerline Throat Velocity `U_x,max`** | `4.053 m/s` | `4.000 m/s` (1D plug) | `+1.3%` (BL displacement $\delta^*$) |
| **Centerline Throat `Δ(p/ρ)`** | `7.722 m²/s²` | `7.500 m²/s²` (inviscid) | $C_d \approx 0.985$ (ISO 5167 range) |
| **Diffuser Pressure Recovery** | `~89%` (`loss = 1.063 m²/s²`) | `85–90%` (`7°` cone) | Textbook match |

![Centerline Validation Chart](../../docs/images/examples/venturiTube/09_centerline_validation.png)

---

## 4. Reproduce Locally

From WSL2 / Linux with OpenFOAM v2412 sourced:
```bash
cd examples/venturiTube
chmod +x Allrun
./Allrun
```
Or open `examples/venturiTube` directly inside **freeFOAM Studio** (`File -> Open Case Folder`).
