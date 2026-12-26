//! Stage 5: Viscous Boundary Layer Extrusion Engine.
//! Generates structured prism (wedge) layers extruded along vertex normals.
//! Strictly enforces code_saturne corner deflation limiters:
//!   h_v <= 0.25 * L_min(v)
//!   and sharp-ridge reduction factor max(0.10, (1 + cos(theta))/2).
#![allow(non_snake_case)]

use freefoam_core::Vector3d;
use crate::meshTypes::{
    BoundaryLayerConfig, SurfaceTriMesh, CODE_SATURNE_CORNER_DEFLATION_ALPHA,
    SHARP_CORNER_DEFLATION_FLOOR, SHARP_CORNER_NORMAL_THRESHOLD,
};
use crate::surfacePrep::SurfacePrep;

/// Structured Boundary Layer Result containing extruded prism geometry and the top innerFront.
#[derive(Debug, Clone, Default)]
pub struct BoundaryLayerResult {
    pub points: Vec<Vector3d>,
    pub prismCells: Vec<Vec<usize>>, // 6-vertex indices per prism cell: [b0, b1, b2, t0, t1, t2]
    pub prismFaces: Vec<Vec<usize>>, // 5 faces per prism: 2 triangles + 3 quads
    pub innerFrontTriangles: Vec<[usize; 3]>, // Top capping triangles connecting to HexCore cavity
    pub totalThickness: f64,
}

pub struct BoundaryLayerExtruder;

impl BoundaryLayerExtruder {
    /// Extrudes structured prism layers outward (or inward along normal) from surface wall triangles.
    pub fn extrude(
        surface: &SurfaceTriMesh,
        config: &BoundaryLayerConfig,
        extrudeInward: bool,
    ) -> BoundaryLayerResult {
        if !config.enabled || config.numLayers == 0 || surface.triangles.is_empty() {
            return BoundaryLayerResult::default();
        }

        let vertNormals = SurfacePrep::computeVertexNormals(surface);
        let minEdgeLens = SurfacePrep::computeMinIncidentEdgeLengths(surface);
        let (faceNormals, _) = SurfacePrep::computeFaceNormals(surface);

        let sign = if extrudeInward { -1.0 } else { 1.0 };
        let numVerts = surface.points.len();
        let numLayers = config.numLayers;

        // Compute layer heights
        let mut nominalHeights = Vec::with_capacity(numLayers);
        let mut currentH = config.firstLayerHeight;
        let mut totalNominal = 0.0;

        for _ in 0..numLayers {
            nominalHeights.push(currentH);
            totalNominal += currentH;
            currentH *= config.expansionRatio;
        }

        // Compute per-vertex deflation factor using code_saturne limiter
        let mut vertScale = vec![1.0; numVerts];

        if config.cornerDeflation {
            // Find sharpest adjacent angle per vertex
            let mut sharpestCos = vec![1.0; numVerts];
            for (triIdx, &[i0, i1, i2]) in surface.triangles.iter().enumerate() {
                let n1 = faceNormals[triIdx];
                for (otherIdx, &[o0, o1, o2]) in surface.triangles.iter().enumerate().skip(triIdx + 1) {
                    let shares = [i0, i1, i2].iter().any(|&v| v == o0 || v == o1 || v == o2);
                    if shares {
                        let dot = n1.dot(&faceNormals[otherIdx]);
                        if dot < sharpestCos[i0] { sharpestCos[i0] = dot; }
                        if dot < sharpestCos[i1] { sharpestCos[i1] = dot; }
                        if dot < sharpestCos[i2] { sharpestCos[i2] = dot; }
                    }
                }
            }

            for v in 0..numVerts {
                // code_saturne limiter: h_total <= alpha * L_min(v)
                let maxAllowedThickness = CODE_SATURNE_CORNER_DEFLATION_ALPHA * minEdgeLens[v];
                let ratio = if totalNominal > 1e-12 {
                    (maxAllowedThickness / totalNominal).min(1.0)
                } else {
                    1.0
                };

                // Ridge deflation factor: max(0.10, (1 + cos(theta))/2)
                let cosAngle = sharpestCos[v];
                let ridgeFactor = if cosAngle < SHARP_CORNER_NORMAL_THRESHOLD {
                    ((1.0 + cosAngle) * 0.5).max(SHARP_CORNER_DEFLATION_FLOOR)
                } else {
                    1.0
                };

                vertScale[v] = ratio * ridgeFactor;
            }
        }

        // Allocate points: (numLayers + 1) * numVerts
        let mut points = Vec::with_capacity((numLayers + 1) * numVerts);
        // Base layer 0 is original surface points
        points.extend_from_slice(&surface.points);

        // Extrude layer points
        let mut accumulatedDist = vec![0.0; numVerts];

        for layerIdx in 0..numLayers {
            let hNominal = nominalHeights[layerIdx];
            for v in 0..numVerts {
                let actualH = hNominal * vertScale[v];
                accumulatedDist[v] += actualH;
                let newPt = surface.points[v] + vertNormals[v] * (sign * accumulatedDist[v]);
                points.push(newPt);
            }
        }

        // Construct prism cells and inner front
        let mut prismCells = Vec::with_capacity(surface.triangles.len() * numLayers);
        let mut innerFrontTriangles = Vec::with_capacity(surface.triangles.len());

        for layerIdx in 0..numLayers {
            let baseOffset = layerIdx * numVerts;
            let topOffset = (layerIdx + 1) * numVerts;

            for &[b0, b1, b2] in &surface.triangles {
                let bottom = [baseOffset + b0, baseOffset + b1, baseOffset + b2];
                let top = [topOffset + b0, topOffset + b1, topOffset + b2];

                // 6-node prism cell: [b0, b1, b2, t0, t1, t2]
                prismCells.push(vec![bottom[0], bottom[1], bottom[2], top[0], top[1], top[2]]);

                if layerIdx == numLayers - 1 {
                    // Topmost layer innerFront triangle
                    innerFrontTriangles.push([top[0], top[1], top[2]]);
                }
            }
        }

        BoundaryLayerResult {
            points,
            prismCells,
            prismFaces: Vec::new(),
            innerFrontTriangles,
            totalThickness: totalNominal,
        }
    }
}
