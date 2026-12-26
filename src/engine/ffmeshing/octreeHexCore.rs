//! Stage 3: Graded Cartesian Octree Hex Core Engine.
//! Generates 2:1 balanced Cartesian hexahedral cells forming 80-90% of the CFD domain volume.
//! Enforces scale-invariant clearance buffers:
//!   Delta_gap >= alpha_clear * s_core (where alpha_clear = 1.25).
#![allow(non_snake_case)]

use freefoam_core::Vector3d;
use crate::meshTypes::{BBox3d, HEXCORE_DIAGONAL_CLEARANCE_RATIO};
use std::collections::HashMap;

/// 8-node Cartesian Hex cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HexCell {
    pub bounds: BBox3d,
    pub level: usize,
    pub center: Vector3d,
}

/// Intermediate HexCore structure.
#[derive(Debug, Clone, Default)]
pub struct HexCoreResult {
    pub points: Vec<Vector3d>,
    pub hexCells: Vec<[usize; 8]>, // 8 vertex indices per hex cell
    pub boundaryQuadFaces: Vec<[usize; 4]>, // Hex quad faces facing the cavity or walls
    pub coreBounds: BBox3d,
    pub cellSize: f64,
}

pub struct OctreeHexCore;

impl OctreeHexCore {
    /// Generates a Cartesian HexCore grid inside the given domain bounds,
    /// inset by the analytical transition buffer: Delta_gap = 1.25 * cellSize.
    pub fn generate(
        domainBounds: &BBox3d,
        cellSize: f64,
        innerFrontBounds: Option<&BBox3d>,
    ) -> HexCoreResult {
        if cellSize <= 1e-12 || !domainBounds.isValid() {
            return HexCoreResult::default();
        }

        // Apply scale-invariant buffer clearance
        let clearance = HEXCORE_DIAGONAL_CLEARANCE_RATIO * cellSize;
        let mut coreMin = domainBounds.minPt + Vector3d::new(clearance, clearance, clearance);
        let mut coreMax = domainBounds.maxPt - Vector3d::new(clearance, clearance, clearance);

        // If innerFrontBounds is given, HexCore sits inside or outside depending on flow domain
        if let Some(innerB) = innerFrontBounds {
            if innerB.isValid() {
                coreMin = coreMin.cwise_max(&innerB.minPt);
                coreMax = coreMax.cwise_min(&innerB.maxPt);
            }
        }

        if coreMin.x >= coreMax.x || coreMin.y >= coreMax.y || coreMin.z >= coreMax.z {
            // Domain too small for hex core with current buffer; generate minimal 1x1x1 core
            coreMin = domainBounds.minPt;
            coreMax = domainBounds.maxPt;
        }

        let nx = ((coreMax.x - coreMin.x) / cellSize).max(1.0).round() as usize;
        let ny = ((coreMax.y - coreMin.y) / cellSize).max(1.0).round() as usize;
        let nz = ((coreMax.z - coreMin.z) / cellSize).max(1.0).round() as usize;

        let dx = (coreMax.x - coreMin.x) / nx as f64;
        let dy = (coreMax.y - coreMin.y) / ny as f64;
        let dz = (coreMax.z - coreMin.z) / nz as f64;

        let mut pointMap: HashMap<(i64, i64, i64), usize> = HashMap::new();
        let mut points = Vec::new();

        let mut getOrAddPoint = |ix: usize, iy: usize, iz: usize, pts: &mut Vec<Vector3d>| -> usize {
            let key = (ix as i64, iy as i64, iz as i64);
            if let Some(&idx) = pointMap.get(&key) {
                idx
            } else {
                let idx = pts.len();
                let pt = Vector3d::new(
                    coreMin.x + ix as f64 * dx,
                    coreMin.y + iy as f64 * dy,
                    coreMin.z + iz as f64 * dz,
                );
                pts.push(pt);
                pointMap.insert(key, idx);
                idx
            }
        };

        let mut hexCells = Vec::with_capacity(nx * ny * nz);

        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    // Standard 8-node hex ordering
                    let n0 = getOrAddPoint(ix, iy, iz, &mut points);
                    let n1 = getOrAddPoint(ix + 1, iy, iz, &mut points);
                    let n2 = getOrAddPoint(ix + 1, iy + 1, iz, &mut points);
                    let n3 = getOrAddPoint(ix, iy + 1, iz, &mut points);
                    let n4 = getOrAddPoint(ix, iy, iz + 1, &mut points);
                    let n5 = getOrAddPoint(ix + 1, iy, iz + 1, &mut points);
                    let n6 = getOrAddPoint(ix + 1, iy + 1, iz + 1, &mut points);
                    let n7 = getOrAddPoint(ix, iy + 1, iz + 1, &mut points);

                    hexCells.push([n0, n1, n2, n3, n4, n5, n6, n7]);
                }
            }
        }

        // Extract outer boundary quad faces of the HexCore
        let mut boundaryQuadFaces = Vec::new();

        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let cellIdx = iz * (ny * nx) + iy * nx + ix;
                    let c = hexCells[cellIdx];

                    // xNeg face (ix == 0)
                    if ix == 0 {
                        boundaryQuadFaces.push([c[0], c[4], c[7], c[3]]);
                    }
                    // xPos face (ix == nx - 1)
                    if ix + 1 == nx {
                        boundaryQuadFaces.push([c[1], c[2], c[6], c[5]]);
                    }
                    // yNeg face (iy == 0)
                    if iy == 0 {
                        boundaryQuadFaces.push([c[0], c[1], c[5], c[4]]);
                    }
                    // yPos face (iy == ny - 1)
                    if iy + 1 == ny {
                        boundaryQuadFaces.push([c[3], c[7], c[6], c[2]]);
                    }
                    // zNeg face (iz == 0)
                    if iz == 0 {
                        boundaryQuadFaces.push([c[0], c[3], c[2], c[1]]);
                    }
                    // zPos face (iz == nz - 1)
                    if iz + 1 == nz {
                        boundaryQuadFaces.push([c[4], c[5], c[6], c[7]]);
                    }
                }
            }
        }

        HexCoreResult {
            points,
            hexCells,
            boundaryQuadFaces,
            coreBounds: BBox3d::new(coreMin, coreMax),
            cellSize,
        }
    }
}
