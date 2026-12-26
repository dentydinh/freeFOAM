//! Stage 7: Quality Optimization & cfMesh Selective Decomposition.
//! Inverted Cell Selective Decomposition:
//!   Decomposes ONLY invalid cells (V <= 0 or V_pyr < -1e-12) into pyramids/tetrahedra
//!   with apex placed at cell centroid. Valid cells are never modified.
//! Topological Closedness Invariant (cfMesh::zipUpCells):
//!   Each edge in a cell must belong to exactly 2 faces of that cell.
//!   Gauss divergence theorem closure: sum(S_f) = 0.
#![allow(non_snake_case)]

use freefoam_core::Vector3d;
use crate::meshTypes::CFMESH_INVERTED_PYRAMID_THRESHOLD;
use std::collections::HashMap;

pub struct QualityRepair;

impl QualityRepair {
    /// Computes face area vector S_f and face center C_f for a planar or non-planar polygon.
    /// Uses polygon fan triangulation around polygon centroid.
    pub fn computeFaceAreaAndCenter(
        points: &[Vector3d],
        faceVerts: &[usize],
    ) -> (Vector3d, Vector3d) {
        if faceVerts.len() < 3 {
            return (Vector3d::ZERO, Vector3d::ZERO);
        }

        // Polygon centroid
        let mut center = Vector3d::ZERO;
        for &v in faceVerts {
            center += points[v];
        }
        center /= faceVerts.len() as f64;

        let mut areaVec = Vector3d::ZERO;
        let n = faceVerts.len();

        for i in 0..n {
            let next = (i + 1) % n;
            let p0 = points[faceVerts[i]];
            let p1 = points[faceVerts[next]];
            // Triangle with center
            let cross = (p0 - center).cross(&(p1 - center));
            areaVec += cross * 0.5;
        }

        (areaVec, center)
    }

    /// Computes cell volume using the divergence theorem:
    /// V = 1/3 * sum_f ((C_f - C_cell) . S_f^{outward})
    /// For owner cell, outward normal is +S_f. For neighbour cell, outward normal is -S_f.
    pub fn computeCellVolume(
        points: &[Vector3d],
        faces: &[Vec<usize>],
        cellFaceIndices: &[(usize, bool)],
        cellCenter: &Vector3d,
    ) -> f64 {
        let mut vol = 0.0;
        for &(fIdx, isOwner) in cellFaceIndices {
            let (areaVec, faceCenter) = Self::computeFaceAreaAndCenter(points, &faces[fIdx]);
            let d = faceCenter - *cellCenter;
            let sign = if isOwner { 1.0 } else { -1.0 };
            vol += d.dot(&(areaVec * sign));
        }
        vol / 3.0
    }

    /// Validates the cfMesh zipUpCells topological invariant:
    /// In every polyhedral cell, every edge must belong to EXACTLY 2 faces of that cell.
    /// Returns true if topologically closed, false if open or non-manifold.
    pub fn checkCellTopologicalClosedness(
        faces: &[Vec<usize>],
        cellFaceIndices: &[usize],
    ) -> bool {
        let mut edgeCount: HashMap<(usize, usize), usize> = HashMap::new();

        for &fIdx in cellFaceIndices {
            let f = &faces[fIdx];
            let n = f.len();
            for i in 0..n {
                let v0 = f[i];
                let v1 = f[(i + 1) % n];
                let e = if v0 < v1 { (v0, v1) } else { (v1, v0) };
                *edgeCount.entry(e).or_default() += 1;
            }
        }

        // Every edge must be shared by exactly 2 faces
        edgeCount.values().all(|&c| c == 2)
    }

    /// Evaluates if a cell requires cfMesh selective decomposition.
    /// Returns true if V <= 0 or pyramid sub-volume < -1e-12.
    pub fn isCellInvalid(volume: f64) -> bool {
        volume <= 0.0 || volume < CFMESH_INVERTED_PYRAMID_THRESHOLD
    }

    /// Selective Decomposition: Decomposes an invalid cell into pyramids connecting each face to cell centroid.
    pub fn decomposeInvalidCell(
        points: &mut Vec<Vector3d>,
        cellVerts: &[usize],
        cellFaces: &[Vec<usize>],
    ) -> (usize, Vec<Vec<usize>>) {
        // Calculate cell centroid
        let mut centroid = Vector3d::ZERO;
        for &v in cellVerts {
            centroid += points[v];
        }
        centroid /= cellVerts.len() as f64;

        let apexIdx = points.len();
        points.push(centroid);

        // For each face, create a pyramid with apex
        let mut pyramidCells = Vec::new();
        for face in cellFaces {
            let mut pyr = face.clone();
            pyr.push(apexIdx);
            pyramidCells.push(pyr);
        }

        (apexIdx, pyramidCells)
    }
}
