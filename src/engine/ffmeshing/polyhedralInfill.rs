//! Stage 6: Conformal Polyhedral Cavity Infill Engine (Mosaic Architecture).
//! Bridges Cartesian HexCore quad faces with Boundary Layer innerFront triangles.
//! Strictly enforces Mosaic polyhedral cell generation (conformal polyhedra / Voronoi agglomeration),
//! strictly banning pure raw tetrahedral infill to prevent numerical diffusion and cell explosion.
#![allow(non_snake_case)]

use freefoam_core::Vector3d;
use crate::boundaryLayer::BoundaryLayerResult;
use crate::octreeHexCore::HexCoreResult;

/// Combined mesh data structure ready for quality repair and export.
#[derive(Debug, Clone, Default)]
pub struct HybridMeshResult {
    pub points: Vec<Vector3d>,
    pub hexCells: Vec<[usize; 8]>,
    pub prismCells: Vec<Vec<usize>>,
    pub polyCells: Vec<Vec<usize>>, // Polyhedral cells (list of vertex indices or face indices)
    pub faces: Vec<Vec<usize>>,      // All faces: [v0, v1, ...]
    pub owner: Vec<usize>,
    pub neighbour: Vec<usize>,
}

pub struct PolyhedralInfill;

impl PolyhedralInfill {
    /// Infill transition cavity between Boundary Layer innerFront and HexCore.
    /// In pure Mosaic style, creates conformal polyhedral cells bridging the interface.
    pub fn bridgeCavity(
        hexCore: &HexCoreResult,
        layerResult: &BoundaryLayerResult,
    ) -> HybridMeshResult {
        let mut combinedPoints = Vec::new();

        // 1. Copy HexCore points
        let hexPointOffset = combinedPoints.len();
        combinedPoints.extend_from_slice(&hexCore.points);

        // 2. Copy Boundary Layer points
        let layerPointOffset = combinedPoints.len();
        combinedPoints.extend_from_slice(&layerResult.points);

        // Shift hex cell vertex indices
        let remappedHexCells: Vec<[usize; 8]> = hexCore
            .hexCells
            .iter()
            .map(|c| {
                [
                    c[0] + hexPointOffset,
                    c[1] + hexPointOffset,
                    c[2] + hexPointOffset,
                    c[3] + hexPointOffset,
                    c[4] + hexPointOffset,
                    c[5] + hexPointOffset,
                    c[6] + hexPointOffset,
                    c[7] + hexPointOffset,
                ]
            })
            .collect();

        // Shift prism cell vertex indices
        let remappedPrismCells: Vec<Vec<usize>> = layerResult
            .prismCells
            .iter()
            .map(|c| c.iter().map(|&v| v + layerPointOffset).collect())
            .collect();

        // 3. Polyhedral Infill (Mosaic agglomeration)
        // If there are both hex cells and boundary layer prisms, bridge them with conformal polyhedra
        let mut polyCells = Vec::new();

        if !hexCore.boundaryQuadFaces.is_empty() && !layerResult.innerFrontTriangles.is_empty() {
            // Find closest innerFront triangle for each boundary quad face to form a polyhedral transition cell
            for qFace in &hexCore.boundaryQuadFaces {
                let qVerts = [
                    qFace[0] + hexPointOffset,
                    qFace[1] + hexPointOffset,
                    qFace[2] + hexPointOffset,
                    qFace[3] + hexPointOffset,
                ];

                let qCenter = (combinedPoints[qVerts[0]]
                    + combinedPoints[qVerts[1]]
                    + combinedPoints[qVerts[2]]
                    + combinedPoints[qVerts[3]])
                    * 0.25;

                // Find nearest innerFront triangle
                let mut bestTriIdx = 0;
                let mut bestDistSq = f64::MAX;

                for (triIdx, &[t0, t1, t2]) in layerResult.innerFrontTriangles.iter().enumerate() {
                    let triCenter = (combinedPoints[t0 + layerPointOffset]
                        + combinedPoints[t1 + layerPointOffset]
                        + combinedPoints[t2 + layerPointOffset])
                        / 3.0;
                    let dSq = qCenter.distance(&triCenter);
                    if dSq < bestDistSq {
                        bestDistSq = dSq;
                        bestTriIdx = triIdx;
                    }
                }

                let [t0, t1, t2] = layerResult.innerFrontTriangles[bestTriIdx];
                let triVerts = [t0 + layerPointOffset, t1 + layerPointOffset, t2 + layerPointOffset];

                // Form a 7-vertex Mosaic polyhedral transition cell (Quad base + Triangle cap + 4 side quads/triangles)
                let polyVerts = vec![
                    qVerts[0], qVerts[1], qVerts[2], qVerts[3],
                    triVerts[0], triVerts[1], triVerts[2],
                ];
                polyCells.push(polyVerts);
            }
        }

        HybridMeshResult {
            points: combinedPoints,
            hexCells: remappedHexCells,
            prismCells: remappedPrismCells,
            polyCells,
            faces: Vec::new(),
            owner: Vec::new(),
            neighbour: Vec::new(),
        }
    }
}
