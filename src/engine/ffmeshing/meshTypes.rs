//! Core Types and Data Structures for fFMeshing.
//! Strictly conforms to OpenFOAM polyMesh standards and aerodynamic meshing formulations.
#![allow(non_snake_case)]

use freefoam_core::Vector3d;
use serde::{Deserialize, Serialize};

// ── Physical & Meshing Analytical Constants (Poly-Hexcore / Hybrid Meshing) ──
/// code_saturne corner deflation cap: h_v <= alpha * L_min(v)
pub const CODE_SATURNE_CORNER_DEFLATION_ALPHA: f64 = 0.25;

/// Cartesian HexCore diagonal clearance multiplier: Delta_gap >= alpha_clear * s_core
pub const HEXCORE_DIAGONAL_CLEARANCE_RATIO: f64 = 1.25;

/// Sharp ridge dihedral cosine threshold: cos(theta) = n1 . n2 < 0.85
pub const SHARP_CORNER_NORMAL_THRESHOLD: f64 = 0.85;

/// code_saturne minimum deflation factor floor: max(0.10, (1 + cos(theta)) / 2)
pub const SHARP_CORNER_DEFLATION_FLOOR: f64 = 0.10;

/// cfMesh selective pyramid decomposition volume threshold: V_pyr < -1e-12
pub const CFMESH_INVERTED_PYRAMID_THRESHOLD: f64 = -1e-12;

/// 3D Axis-Aligned Bounding Box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BBox3d {
    pub minPt: Vector3d,
    pub maxPt: Vector3d,
}

impl Default for BBox3d {
    fn default() -> Self {
        Self {
            minPt: Vector3d::new(f64::MAX, f64::MAX, f64::MAX),
            maxPt: Vector3d::new(f64::MIN, f64::MIN, f64::MIN),
        }
    }
}

impl BBox3d {
    pub fn new(minPt: Vector3d, maxPt: Vector3d) -> Self {
        Self { minPt, maxPt }
    }

    pub fn expandPoint(&mut self, p: &Vector3d) {
        self.minPt = self.minPt.cwise_min(p);
        self.maxPt = self.maxPt.cwise_max(p);
    }

    pub fn expandBox(&mut self, b: &BBox3d) {
        self.expandPoint(&b.minPt);
        self.expandPoint(&b.maxPt);
    }

    pub fn center(&self) -> Vector3d {
        (self.minPt + self.maxPt) * 0.5
    }

    pub fn size(&self) -> Vector3d {
        self.maxPt - self.minPt
    }

    pub fn maxExtent(&self) -> f64 {
        let s = self.size();
        s.x.max(s.y).max(s.z)
    }

    pub fn contains(&self, p: &Vector3d) -> bool {
        p.x >= self.minPt.x && p.x <= self.maxPt.x &&
        p.y >= self.minPt.y && p.y <= self.maxPt.y &&
        p.z >= self.minPt.z && p.z <= self.maxPt.z
    }

    pub fn intersects(&self, o: &BBox3d) -> bool {
        !(self.maxPt.x < o.minPt.x || self.minPt.x > o.maxPt.x ||
          self.maxPt.y < o.minPt.y || self.minPt.y > o.maxPt.y ||
          self.maxPt.z < o.minPt.z || self.minPt.z > o.maxPt.z)
    }

    pub fn isValid(&self) -> bool {
        self.maxPt.x >= self.minPt.x &&
        self.maxPt.y >= self.minPt.y &&
        self.maxPt.z >= self.minPt.z
    }
}

/// Discrete Triangulated Surface Mesh Input (STL, OBJ, or CAD facetization).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SurfaceTriMesh {
    pub points: Vec<Vector3d>,
    pub triangles: Vec<[usize; 3]>,
    pub regions: Vec<usize>,
    pub regionNames: Vec<String>,
    pub patchTypes: Vec<String>,
}

impl SurfaceTriMesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn triangleCount(&self) -> usize {
        self.triangles.len()
    }

    pub fn computeBounds(&self) -> BBox3d {
        let mut b = BBox3d::default();
        for p in &self.points {
            b.expandPoint(p);
        }
        b
    }
}

/// Boundary Patch Information in OpenFOAM polyMesh.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshPatch {
    pub name: String,
    pub patchType: String,
    pub startFace: usize,
    pub nFaces: usize,
}

/// Canonical OpenFOAM PolyMesh Representation.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PolyMesh {
    pub points: Vec<Vector3d>,
    pub faces: Vec<Vec<usize>>,
    pub owner: Vec<usize>,
    pub neighbour: Vec<usize>,
    pub patches: Vec<MeshPatch>,
}

impl PolyMesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cellCount(&self) -> usize {
        let maxOwner = self.owner.iter().copied().max().unwrap_or(0);
        let maxNeighbour = self.neighbour.iter().copied().max().unwrap_or(0);
        if self.owner.is_empty() {
            0
        } else {
            maxOwner.max(maxNeighbour) + 1
        }
    }

    pub fn internalFaceCount(&self) -> usize {
        self.neighbour.len()
    }

    pub fn totalFaceCount(&self) -> usize {
        self.faces.len()
    }

    pub fn pointCount(&self) -> usize {
        self.points.len()
    }
}

/// Cell topology classification in Hybrid Poly-Hexcore meshing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CellType {
    Hexahedron,
    Prism,
    Polyhedron,
    Pyramid,
    Unknown,
}

/// Boundary Layer Viscous Prism Configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoundaryLayerConfig {
    pub enabled: bool,
    pub numLayers: usize,
    pub firstLayerHeight: f64,
    pub expansionRatio: f64,
    pub cornerDeflation: bool,
    pub cornerAngleDeg: f64,
    pub targetPatches: Vec<String>,
}

impl Default for BoundaryLayerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            numLayers: 3,
            firstLayerHeight: 0.001,
            expansionRatio: 1.2,
            cornerDeflation: true,
            cornerAngleDeg: 45.0,
            targetPatches: Vec::new(),
        }
    }
}

/// Comprehensive Mesh Quality Audit Statistics (OpenFOAM checkMesh parity).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MeshQualityStats {
    pub nPoints: usize,
    pub nFaces: usize,
    pub nInternalFaces: usize,
    pub nCells: usize,
    pub nHexCells: usize,
    pub nPolyCells: usize,
    pub nPrismCells: usize,
    pub nPyramidCells: usize,
    pub minVolume: f64,
    pub maxVolume: f64,
    pub maxNonOrthogonalityDeg: f64,
    pub maxAspectRatio: f64,
    pub maxSkewness: f64,
    pub illegalCellCount: usize,
}

/// Overall Meshing Pipeline Configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshingConfig {
    pub baseCellSize: f64,
    pub maxRefinementLevel: usize,
    pub numThreads: usize,
    pub boundaryLayer: BoundaryLayerConfig,
    pub transitionAlpha: f64,
}

impl Default for MeshingConfig {
    fn default() -> Self {
        Self {
            baseCellSize: 0.01,
            maxRefinementLevel: 3,
            numThreads: std::thread::available_parallelism()
                .map(|p| p.get())
                .unwrap_or(1),
            boundaryLayer: BoundaryLayerConfig::default(),
            transitionAlpha: HEXCORE_DIAGONAL_CLEARANCE_RATIO,
        }
    }
}
