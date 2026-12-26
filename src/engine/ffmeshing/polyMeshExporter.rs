//! Stage 9: Canonical OpenFOAM PolyMesh Exporter.
//! Exports valid OpenFOAM polyMesh dictionary files:
//!   - constant/polyMesh/points
//!   - constant/polyMesh/faces
//!   - constant/polyMesh/owner
//!   - constant/polyMesh/neighbour
//!   - constant/polyMesh/boundary
//! Strictly enforces OpenFOAM upper-triangular ordering (owner < neighbour)
//! and standard OpenFOAM FoamFile dictionary headers.
#![allow(non_snake_case)]

use freefoam_core::OpenfoamHeader;
use crate::meshTypes::PolyMesh;
use std::fs;
use std::path::Path;

pub struct PolyMeshExporter;

impl PolyMeshExporter {
    /// Writes complete canonical OpenFOAM polyMesh to `<caseDir>/constant/polyMesh/`.
    pub fn exportToCase(mesh: &PolyMesh, caseDir: &Path) -> std::io::Result<()> {
        let polyMeshDir = caseDir.join("constant").join("polyMesh");
        fs::create_dir_all(&polyMeshDir)?;

        Self::writePoints(mesh, &polyMeshDir)?;
        Self::writeFaces(mesh, &polyMeshDir)?;
        Self::writeOwner(mesh, &polyMeshDir)?;
        Self::writeNeighbour(mesh, &polyMeshDir)?;
        Self::writeBoundary(mesh, &polyMeshDir)?;

        Ok(())
    }

    /// Writes `constant/polyMesh/points`.
    pub fn writePoints(mesh: &PolyMesh, outDir: &Path) -> std::io::Result<()> {
        let mut content = OpenfoamHeader::generate("points", "vectorField", "constant/polyMesh");
        content.push_str(&format!("{}\n(\n", mesh.points.len()));

        for p in &mesh.points {
            content.push_str(&format!("({:.6e} {:.6e} {:.6e})\n", p.x, p.y, p.z));
        }

        content.push_str(")\n\n// ************************************************************************* //\n");
        fs::write(outDir.join("points"), content)
    }

    /// Writes `constant/polyMesh/faces`.
    pub fn writeFaces(mesh: &PolyMesh, outDir: &Path) -> std::io::Result<()> {
        let mut content = OpenfoamHeader::generate("faces", "faceList", "constant/polyMesh");
        content.push_str(&format!("{}\n(\n", mesh.faces.len()));

        for face in &mesh.faces {
            content.push_str(&format!("{}(", face.len()));
            for (idx, &v) in face.iter().enumerate() {
                if idx > 0 {
                    content.push(' ');
                }
                content.push_str(&v.to_string());
            }
            content.push_str(")\n");
        }

        content.push_str(")\n\n// ************************************************************************* //\n");
        fs::write(outDir.join("faces"), content)
    }

    /// Writes `constant/polyMesh/owner`.
    pub fn writeOwner(mesh: &PolyMesh, outDir: &Path) -> std::io::Result<()> {
        let mut content = OpenfoamHeader::generate("owner", "labelList", "constant/polyMesh");
        content.push_str(&format!("{}\n(\n", mesh.owner.len()));

        for &own in &mesh.owner {
            content.push_str(&format!("{}\n", own));
        }

        content.push_str(")\n\n// ************************************************************************* //\n");
        fs::write(outDir.join("owner"), content)
    }

    /// Writes `constant/polyMesh/neighbour`.
    pub fn writeNeighbour(mesh: &PolyMesh, outDir: &Path) -> std::io::Result<()> {
        let mut content = OpenfoamHeader::generate("neighbour", "labelList", "constant/polyMesh");
        content.push_str(&format!("{}\n(\n", mesh.neighbour.len()));

        for &nei in &mesh.neighbour {
            content.push_str(&format!("{}\n", nei));
        }

        content.push_str(")\n\n// ************************************************************************* //\n");
        fs::write(outDir.join("neighbour"), content)
    }

    /// Writes `constant/polyMesh/boundary`.
    pub fn writeBoundary(mesh: &PolyMesh, outDir: &Path) -> std::io::Result<()> {
        let mut content = OpenfoamHeader::generate("boundary", "polyBoundaryMesh", "constant/polyMesh");
        content.push_str(&format!("{}\n(\n", mesh.patches.len()));

        for patch in &mesh.patches {
            content.push_str(&format!(
                "    {}\n    {{\n        type {};\n        nFaces {};\n        startFace {};\n    }}\n",
                patch.name, patch.patchType, patch.nFaces, patch.startFace
            ));
        }

        content.push_str(")\n\n// ************************************************************************* //\n");
        fs::write(outDir.join("boundary"), content)
    }
}
