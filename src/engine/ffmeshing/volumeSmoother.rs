//! Stage 8: 5-Pass Volume Smoothing & Non-Orthogonality Optimization.
//! Performs constrained Laplacian smoothing on internal mesh vertices while pinning
//! boundary vertices to CAD surface facets.
//! Computes OpenFOAM non-orthogonality angle theta = acos( (S_f . d_PN) / (|S_f| |d_PN|) ).
#![allow(non_snake_case)]

use freefoam_core::Vector3d;
use std::collections::{HashMap, HashSet};

pub struct VolumeSmoother;

impl VolumeSmoother {
    /// Computes non-orthogonality angle in degrees for an internal face between cell P and cell N:
    /// cos(theta) = (S_f . d_PN) / (|S_f| * |d_PN|)
    pub fn computeFaceNonOrthogonality(
        faceNormal: &Vector3d,
        cellCenterOwner: &Vector3d,
        cellCenterNeighbour: &Vector3d,
    ) -> f64 {
        let dPN = *cellCenterNeighbour - *cellCenterOwner;
        let dNorm = dPN.norm();
        let fNorm = faceNormal.norm();

        if dNorm < 1e-14 || fNorm < 1e-14 {
            return 0.0;
        }

        let cosAngle = (faceNormal.dot(&dPN) / (fNorm * dNorm)).abs().clamp(-1.0, 1.0);
        cosAngle.acos().to_degrees()
    }

    /// Performs Laplacian smoothing passes on internal vertices.
    /// Pinned vertices (boundary facets) are never moved.
    pub fn smoothInternalVertices(
        points: &mut [Vector3d],
        faces: &[Vec<usize>],
        pinnedVertices: &HashSet<usize>,
        iterations: usize,
        relaxation: f64,
    ) {
        // Build vertex adjacency graph
        let mut adjacency: HashMap<usize, HashSet<usize>> = HashMap::new();

        for face in faces {
            let n = face.len();
            for i in 0..n {
                let v0 = face[i];
                let v1 = face[(i + 1) % n];
                adjacency.entry(v0).or_default().insert(v1);
                adjacency.entry(v1).or_default().insert(v0);
            }
        }

        for _ in 0..iterations {
            let mut newPositions: HashMap<usize, Vector3d> = HashMap::new();

            for (&v, neighbors) in &adjacency {
                if pinnedVertices.contains(&v) || neighbors.is_empty() {
                    continue;
                }

                let mut avg = Vector3d::ZERO;
                for &nb in neighbors {
                    avg += points[nb];
                }
                avg /= neighbors.len() as f64;

                // Relaxation update: P_new = (1 - omega) * P_old + omega * P_avg
                let updated = points[v] * (1.0 - relaxation) + avg * relaxation;
                newPositions.insert(v, updated);
            }

            for (v, pos) in newPositions {
                points[v] = pos;
            }
        }
    }
}
