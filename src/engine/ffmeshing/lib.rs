//! 9-Stage Hybrid Poly-Hexcore Meshing Engine ported cleanly from `freeFOAMRust`.
#![allow(non_snake_case)]

pub mod boundaryLayer;
pub mod fFMPipeline;
pub mod meshTypes;
pub mod octreeHexCore;
pub mod polyMeshExporter;
pub mod polyhedralInfill;
pub mod qualityAuditor;
pub mod qualityRepair;
pub mod surfacePrep;
pub mod volumeSmoother;

pub use fFMPipeline::FFMPipeline;
pub use meshTypes::{BBox3d, MeshPatch, MeshQualityStats, MeshingConfig, PolyMesh, SurfaceTriMesh};
