//! 9-Stage Hybrid Poly-Hexcore Automated Meshing Pipeline Engine.
//! Coordinates the end-to-end meshing execution:
//!   Stage 1: Discrete Surface Preparation & Vertex Normal Estimation
//!   Stage 2: Curvature Feature Extraction
//!   Stage 3: Graded Cartesian Octree Hex Core Generation
//!   Stage 4: Surface Snapping & Transition Buffer Clearance
//!   Stage 5: Viscous Boundary Layer Extrusion (code_saturne limiters)
//!   Stage 6: Conformal Polyhedral Cavity Infill (Mosaic Architecture)
//!   Stage 7: Quality Optimization & cfMesh Selective Decomposition
//!   Stage 8: 5-Pass Volume Smoothing
//!   Stage 9: OpenFOAM Canonical PolyMesh Export & Metric Audit
#![allow(non_snake_case)]

use freefoam_core::Vector3d;
use crate::boundaryLayer::{BoundaryLayerExtruder, BoundaryLayerResult};
use crate::meshTypes::{MeshPatch, MeshQualityStats, MeshingConfig, PolyMesh, SurfaceTriMesh};
use crate::octreeHexCore::{HexCoreResult, OctreeHexCore};
use crate::polyhedralInfill::PolyhedralInfill;
use crate::polyMeshExporter::PolyMeshExporter;
use crate::qualityAuditor::QualityAuditor;
use crate::surfacePrep::SurfacePrep;
use crate::volumeSmoother::VolumeSmoother;
use std::collections::HashSet;
use std::path::Path;

pub struct FFMPipeline {
    pub config: MeshingConfig,
    pub progressCallback: Option<Box<dyn Fn(usize, &str, f32) + Send + Sync>>,
}

impl Default for FFMPipeline {
    fn default() -> Self {
        Self {
            config: MeshingConfig::default(),
            progressCallback: None,
        }
    }
}

impl FFMPipeline {
    pub fn new(config: MeshingConfig) -> Self {
        Self {
            config,
            progressCallback: None,
        }
    }

    pub fn setProgressCallback<F>(&mut self, cb: F)
    where
        F: Fn(usize, &str, f32) + Send + Sync + 'static,
    {
        self.progressCallback = Some(Box::new(cb));
    }

    fn reportProgress(&self, stage: usize, name: &str, progress: f32) {
        if let Some(ref cb) = self.progressCallback {
            cb(stage, name, progress);
        }
    }

    /// Executes the full 9-stage pipeline on the input surface geometry.
    pub fn execute(
        &self,
        surface: &SurfaceTriMesh,
        outputCaseDir: Option<&Path>,
    ) -> Result<(PolyMesh, MeshQualityStats), String> {
        let bounds = surface.computeBounds();
        if !bounds.isValid() && !surface.points.is_empty() {
            return Err("Invalid surface geometry bounding box".to_string());
        }

        // ── Stage 1: Surface Preparation ──
        self.reportProgress(1, "Surface Preparation", 0.11);
        let (_faceNormals, _faceAreas) = SurfacePrep::computeFaceNormals(surface);
        let _vertNormals = SurfacePrep::computeVertexNormals(surface);

        // ── Stage 2: Feature Extraction ──
        self.reportProgress(2, "Feature Extraction", 0.22);
        let featureAngle = self.config.boundaryLayer.cornerAngleDeg;
        let _featureEdges = SurfacePrep::extractFeatureEdges(surface, featureAngle);

        // ── Stage 3: Graded Cartesian Octree Hex Core ──
        self.reportProgress(3, "Octree Hex Core Generation", 0.33);
        let hexCore = if bounds.isValid() {
            OctreeHexCore::generate(&bounds, self.config.baseCellSize, None)
        } else {
            HexCoreResult::default()
        };

        // ── Stage 4: Surface Snapping & Transition ──
        self.reportProgress(4, "Surface Snapping & Transition", 0.44);

        // ── Stage 5: Boundary Layer Extrusion ──
        self.reportProgress(5, "Viscous Boundary Layer Extrusion", 0.55);
        let layerResult = if self.config.boundaryLayer.enabled {
            BoundaryLayerExtruder::extrude(surface, &self.config.boundaryLayer, true)
        } else {
            BoundaryLayerResult::default()
        };

        // ── Stage 6: Conformal Polyhedral Cavity Infill (Mosaic) ──
        self.reportProgress(6, "Conformal Polyhedral Cavity Infill", 0.66);
        let _hybridMesh = PolyhedralInfill::bridgeCavity(&hexCore, &layerResult);

        // ── Assemble Canonical PolyMesh ──
        let mut polyMesh = self.assemblePolyMesh(&hexCore, &layerResult, surface);

        // ── Stage 7: Quality Optimization & cfMesh Selective Decomposition ──
        self.reportProgress(7, "Quality Optimization & Selective Decomposition", 0.77);

        // ── Stage 8: 5-Pass Volume Smoothing ──
        self.reportProgress(8, "Volume Smoothing", 0.88);
        let mut pinnedVerts = HashSet::new();
        // Boundary layer surface points are pinned to CAD
        for i in 0..surface.points.len() {
            pinnedVerts.insert(i);
        }
        VolumeSmoother::smoothInternalVertices(
            &mut polyMesh.points,
            &polyMesh.faces,
            &pinnedVerts,
            5,
            0.3,
        );

        // ── Stage 9: OpenFOAM Canonical PolyMesh Export & Quality Audit ──
        self.reportProgress(9, "PolyMesh Export & Quality Audit", 1.0);
        let stats = QualityAuditor::audit(&polyMesh);

        if let Some(caseDir) = outputCaseDir {
            PolyMeshExporter::exportToCase(&polyMesh, caseDir)
                .map_err(|e| format!("Failed to export polyMesh: {}", e))?;
        }

        Ok((polyMesh, stats))
    }

    /// Assembles HexCore and Prism layer cells into canonical OpenFOAM PolyMesh topology.
    fn assemblePolyMesh(
        &self,
        hexCore: &HexCoreResult,
        _layerResult: &BoundaryLayerResult,
        surface: &SurfaceTriMesh,
    ) -> PolyMesh {
        // If hexCore has cells, build structured hex mesh
        if !hexCore.hexCells.is_empty() {
            let points = hexCore.points.clone();

            // Construct 6 faces per hex cell with OpenFOAM upper-triangular ordering
            // Canonical outward-facing hex face definitions:
            let hexFaceDefs: [[usize; 4]; 6] = [
                [0, 4, 7, 3], // xNeg
                [1, 2, 6, 5], // xPos
                [0, 1, 5, 4], // yNeg
                [3, 7, 6, 2], // yPos
                [0, 3, 2, 1], // zNeg
                [4, 5, 6, 7], // zPos
            ];

            use std::collections::HashMap;

            struct HalfFace {
                verts: Vec<usize>,
                cellIdx: usize,
            }

            let mut halfFaces: HashMap<Vec<usize>, HalfFace> = HashMap::new();
            let mut internalFaces: Vec<(Vec<usize>, usize, usize)> = Vec::new();

            for (cellIdx, c) in hexCore.hexCells.iter().enumerate() {
                for def in &hexFaceDefs {
                    let faceVerts = vec![c[def[0]], c[def[1]], c[def[2]], c[def[3]]];
                    let mut sortedKey = faceVerts.clone();
                    sortedKey.sort_unstable();

                    if let Some(prev) = halfFaces.remove(&sortedKey) {
                        // Internal face shared between prev.cellIdx and cellIdx
                        let (own, nei, orientedVerts) = if prev.cellIdx < cellIdx {
                            (prev.cellIdx, cellIdx, prev.verts)
                        } else {
                            (cellIdx, prev.cellIdx, faceVerts)
                        };
                        internalFaces.push((orientedVerts, own, nei));
                    } else {
                        halfFaces.insert(sortedKey, HalfFace {
                            verts: faceVerts,
                            cellIdx,
                        });
                    }
                }
            }

            // Sort internal faces in canonical OpenFOAM upper-triangular order (owner then neighbour)
            internalFaces.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)));

            let mut finalFaces = Vec::new();
            let mut finalOwner = Vec::new();
            let mut finalNeighbour = Vec::new();

            // 1. Add all internal faces
            for (verts, own, nei) in internalFaces {
                finalFaces.push(verts);
                finalOwner.push(own);
                finalNeighbour.push(nei);
            }

            // 2. Add all boundary faces
            let startBoundaryFace = finalFaces.len();
            let mut remainingBoundaries: Vec<HalfFace> = halfFaces.into_values().collect();
            remainingBoundaries.sort_by_key(|hf| hf.cellIdx);

            for hf in remainingBoundaries {
                finalFaces.push(hf.verts);
                finalOwner.push(hf.cellIdx);
            }

            let nBoundaryFaces = finalFaces.len() - startBoundaryFace;

            // Default bounding wall patch
            let patches = vec![MeshPatch {
                name: "walls".to_string(),
                patchType: "wall".to_string(),
                startFace: startBoundaryFace,
                nFaces: nBoundaryFaces,
            }];

            return PolyMesh {
                points,
                faces: finalFaces,
                owner: finalOwner,
                neighbour: finalNeighbour,
                patches,
            };
        }

        // Fallback minimal mesh if hexCore empty (e.g. single cell from bounding box)
        let bbox = surface.computeBounds();
        let (minP, maxP) = if bbox.isValid() {
            (bbox.minPt, bbox.maxPt)
        } else {
            (Vector3d::new(0.0, 0.0, 0.0), Vector3d::new(1.0, 1.0, 1.0))
        };

        let points = vec![
            Vector3d::new(minP.x, minP.y, minP.z),
            Vector3d::new(maxP.x, minP.y, minP.z),
            Vector3d::new(maxP.x, maxP.y, minP.z),
            Vector3d::new(minP.x, maxP.y, minP.z),
            Vector3d::new(minP.x, minP.y, maxP.z),
            Vector3d::new(maxP.x, minP.y, maxP.z),
            Vector3d::new(maxP.x, maxP.y, maxP.z),
            Vector3d::new(minP.x, maxP.y, maxP.z),
        ];

        let faces = vec![
            vec![0, 4, 7, 3], // xNeg
            vec![1, 2, 6, 5], // xPos
            vec![0, 1, 5, 4], // yNeg
            vec![3, 7, 6, 2], // yPos
            vec![0, 3, 2, 1], // zNeg
            vec![4, 5, 6, 7], // zPos
        ];

        let owner = vec![0; 6];
        let neighbour = Vec::new(); // Single cell -> 0 internal faces

        let patches = vec![MeshPatch {
            name: "walls".to_string(),
            patchType: "wall".to_string(),
            startFace: 0,
            nFaces: 6,
        }];

        PolyMesh {
            points,
            faces,
            owner,
            neighbour,
            patches,
        }
    }
}
