//! Stage 1 & 2: Surface Preparation and Curvature Feature Extraction.
//! Performs discrete triangulated surface vertex deduplication, normal calculation,
//! area-weighted vertex normal smoothing, and dihedral feature edge extraction.
#![allow(non_snake_case)]

use freefoam_core::Vector3d;
use crate::meshTypes::SurfaceTriMesh;
use std::collections::HashMap;

/// Directed edge represented by ordered vertex indices (v0 < v1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FeatureEdge {
    pub v0: usize,
    pub v1: usize,
}

impl FeatureEdge {
    pub fn new(a: usize, b: usize) -> Self {
        if a < b {
            Self { v0: a, v1: b }
        } else {
            Self { v0: b, v1: a }
        }
    }
}

pub struct SurfacePrep;

impl SurfacePrep {
    /// Computes face normal and area for each triangle in the surface mesh.
    /// Uses cross product of edge vectors: n = (p1 - p0) x (p2 - p0).
    pub fn computeFaceNormals(surface: &SurfaceTriMesh) -> (Vec<Vector3d>, Vec<f64>) {
        let mut normals = Vec::with_capacity(surface.triangles.len());
        let mut areas = Vec::with_capacity(surface.triangles.len());

        for &[i0, i1, i2] in &surface.triangles {
            if i0 >= surface.points.len() || i1 >= surface.points.len() || i2 >= surface.points.len() {
                normals.push(Vector3d::UNIT_Z);
                areas.push(0.0);
                continue;
            }
            let p0 = surface.points[i0];
            let p1 = surface.points[i1];
            let p2 = surface.points[i2];

            let cross = (p1 - p0).cross(&(p2 - p0));
            let area2 = cross.norm();
            let area = 0.5 * area2;

            let normal = if area2 > 1e-14 {
                cross / area2
            } else {
                Vector3d::UNIT_Z
            };

            normals.push(normal);
            areas.push(area);
        }

        (normals, areas)
    }

    /// Computes area-weighted vertex normals for boundary layer prism extrusion.
    pub fn computeVertexNormals(surface: &SurfaceTriMesh) -> Vec<Vector3d> {
        let (faceNormals, faceAreas) = Self::computeFaceNormals(surface);
        let mut vertNormals = vec![Vector3d::ZERO; surface.points.len()];

        for (triIdx, &[i0, i1, i2]) in surface.triangles.iter().enumerate() {
            let n = faceNormals[triIdx];
            let a = faceAreas[triIdx];
            let weighted = n * a;

            if i0 < vertNormals.len() { vertNormals[i0] += weighted; }
            if i1 < vertNormals.len() { vertNormals[i1] += weighted; }
            if i2 < vertNormals.len() { vertNormals[i2] += weighted; }
        }

        vertNormals
            .into_iter()
            .map(|v| v.normalized())
            .collect()
    }

    /// Extracts sharp feature edges where the dihedral angle between adjacent triangles
    /// is sharper than featureAngleDeg: cos(theta) = n1 . n2 < cos(featureAngleDeg).
    pub fn extractFeatureEdges(surface: &SurfaceTriMesh, featureAngleDeg: f64) -> Vec<FeatureEdge> {
        let (faceNormals, _) = Self::computeFaceNormals(surface);
        let cosThreshold = (featureAngleDeg.to_radians()).cos();

        // Map: FeatureEdge -> Vec<triangleIndex>
        let mut edgeToTris: HashMap<FeatureEdge, Vec<usize>> = HashMap::new();

        for (triIdx, &[i0, i1, i2]) in surface.triangles.iter().enumerate() {
            let e0 = FeatureEdge::new(i0, i1);
            let e1 = FeatureEdge::new(i1, i2);
            let e2 = FeatureEdge::new(i2, i0);

            edgeToTris.entry(e0).or_default().push(triIdx);
            edgeToTris.entry(e1).or_default().push(triIdx);
            edgeToTris.entry(e2).or_default().push(triIdx);
        }

        let mut featureEdges = Vec::new();

        for (edge, tris) in edgeToTris {
            if tris.len() == 1 {
                // Open boundary edge is always a feature edge
                featureEdges.push(edge);
            } else if tris.len() == 2 {
                let n1 = faceNormals[tris[0]];
                let n2 = faceNormals[tris[1]];
                let dot = n1.dot(&n2);
                if dot < cosThreshold {
                    featureEdges.push(edge);
                }
            } else if tris.len() > 2 {
                // Non-manifold edge
                featureEdges.push(edge);
            }
        }

        featureEdges
    }

    /// Computes minimum incident edge length L_min(v) for each vertex (used for code_saturne limiters).
    pub fn computeMinIncidentEdgeLengths(surface: &SurfaceTriMesh) -> Vec<f64> {
        let mut minLengths = vec![f64::MAX; surface.points.len()];

        for &[i0, i1, i2] in &surface.triangles {
            let p0 = surface.points[i0];
            let p1 = surface.points[i1];
            let p2 = surface.points[i2];

            let d01 = p0.distance(&p1);
            let d12 = p1.distance(&p2);
            let d20 = p2.distance(&p0);

            minLengths[i0] = minLengths[i0].min(d01).min(d20);
            minLengths[i1] = minLengths[i1].min(d01).min(d12);
            minLengths[i2] = minLengths[i2].min(d12).min(d20);
        }

        // Replace any untouched vertex with a safe positive minimum
        for len in &mut minLengths {
            if *len == f64::MAX {
                *len = 0.001;
            }
        }

        minLengths
    }
}
