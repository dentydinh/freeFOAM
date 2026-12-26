use crate::wire::binCodec;
use crate::rpc::{
    HistoryOp, NamedPatchGroup, PatchInfo, PhysicsSetupState, SectionPlaneSpec,
};
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;
use xxhash_rust::xxh3::xxh3_64;

pub const FFPR_MAGIC: [u8; 4] = *b"FFPR";
pub const FFPR_VERSION: u32 = 2;
pub const FFPR_HEADER_SIZE: usize = 32;

pub mod ffprFlags {
    pub const ZSTD_BODY: u32 = 1 << 0;
    pub const ENCRYPTED: u32 = 1 << 1;
}

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("project file too short: expected at least {expected} bytes, got {actual}")]
    Truncated { expected: usize, actual: usize },
    #[error("invalid FFPR magic header")]
    InvalidMagic,
    #[error("unsupported FFPR version: {0}")]
    UnsupportedVersion(u32),
    #[error("encrypted FFPR projects require a decryption key")]
    UnsupportedEncryption,
    #[error("project checksum mismatch (expected {expected:#018x}, got {actual:#018x})")]
    ChecksumMismatch { expected: u64, actual: u64 },
    #[error("zstd codec error: {0}")]
    Compression(String),
    #[error("serialization error: {0}")]
    Serialization(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectSolverConfig {
    pub solver: String,
    pub materialName: String,
    pub turbulence: String,
    pub inletVelocity: f64,
    pub charLength: f64,
    pub turbIntensity: f64,
    pub targetYPlus: f64,
    pub prismLayers: usize,
    pub growthRatio: f64,
    pub endTime: f64,
    pub deltaT: f64,
    pub writeInterval: f64,
    pub nProcs: usize,
}

impl Default for ProjectSolverConfig {
    fn default() -> Self {
        Self {
            solver: "simpleFoam".into(),
            materialName: "Air".into(),
            turbulence: "kOmegaSST".into(),
            inletVelocity: 12.0,
            charLength: 0.4,
            turbIntensity: 0.05,
            targetYPlus: 1.0,
            prismLayers: 8,
            growthRatio: 1.2,
            endTime: 1000.0,
            deltaT: 1.0,
            writeInterval: 100.0,
            nProcs: 8,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct ProjectCameraState {
    pub target: [f32; 3],
    pub distance: f32,
    pub yaw: f32,
    pub pitch: f32,
    pub orthographic: bool,
    pub displayMode: u32,
}

impl Default for ProjectCameraState {
    fn default() -> Self {
        Self {
            target: [0.0, 0.0, 0.0],
            distance: 5.5,
            yaw: 0.78,
            pitch: 0.45,
            orthographic: false,
            displayMode: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BodyRecord {
    pub bodyId: u32,
    pub name: String,
    pub sourcePath: Option<String>,
    pub sourceHash: Option<String>,
    pub chainHash: String,
    pub faceIdOffset: u32,
    pub faceCount: u32,
    pub triCount: usize,
    pub visible: bool,
    pub suppressed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectMetadata {
    pub projectName: String,
    pub sourceCadPath: Option<String>,
    pub sourceHash: Option<String>,
    pub chainHash: Option<String>,
    pub bodies: Vec<BodyRecord>,
    pub patches: Vec<PatchInfo>,
    pub history: Vec<HistoryOp>,
    pub rollbackIndex: usize,
    pub solver: ProjectSolverConfig,
    pub camera: ProjectCameraState,
    pub section: SectionPlaneSpec,
    pub showGrid: bool,
    pub showOriginTriad: bool,
    pub namedGroups: Vec<NamedPatchGroup>,
    pub physicsSetup: PhysicsSetupState,
}

impl ProjectMetadata {
    pub fn encode(&self) -> Result<Vec<u8>, ProjectError> {
        let raw = binCodec::toBytes(self)
            .map_err(|e| ProjectError::Serialization(e.to_string()))?;
        let checksum = xxh3_64(&raw);
        let compressed = zstd::bulk::compress(&raw, 3)
            .map_err(|e| ProjectError::Compression(e.to_string()))?;

        let mut out = Vec::with_capacity(FFPR_HEADER_SIZE + compressed.len());
        out.extend_from_slice(&FFPR_MAGIC);
        out.extend_from_slice(&FFPR_VERSION.to_le_bytes());
        out.extend_from_slice(&ffprFlags::ZSTD_BODY.to_le_bytes());
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(&0u64.to_le_bytes());
        debug_assert_eq!(out.len(), FFPR_HEADER_SIZE);
        out.extend_from_slice(&compressed);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, ProjectError> {
        if bytes.len() < FFPR_HEADER_SIZE {
            return Err(ProjectError::Truncated {
                expected: FFPR_HEADER_SIZE,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != FFPR_MAGIC {
            return Err(ProjectError::InvalidMagic);
        }
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        if version != FFPR_VERSION {
            return Err(ProjectError::UnsupportedVersion(version));
        }
        let flags = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        if (flags & ffprFlags::ENCRYPTED) != 0 {
            return Err(ProjectError::UnsupportedEncryption);
        }
        let rawLen = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let expectedHash = u64::from_le_bytes(bytes[16..24].try_into().unwrap());

        let body = &bytes[FFPR_HEADER_SIZE..];
        let raw = if (flags & ffprFlags::ZSTD_BODY) != 0 {
            zstd::bulk::decompress(body, rawLen.max(64 * 1024))
                .map_err(|e| ProjectError::Compression(e.to_string()))?
        } else {
            body.to_vec()
        };

        let actualHash = xxh3_64(&raw);
        if actualHash != expectedHash {
            return Err(ProjectError::ChecksumMismatch {
                expected: expectedHash,
                actual: actualHash,
            });
        }

        binCodec::fromBytes(&raw)
            .map_err(|e| ProjectError::Serialization(e.to_string()))
    }

    pub fn saveToFile(&self, path: &Path) -> Result<usize, ProjectError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let encoded = self.encode()?;
        let tmp = path.with_extension("ffproj.tmp");
        std::fs::write(&tmp, &encoded)?;
        if path.exists() {
            let _ = std::fs::remove_file(path);
        }
        std::fs::rename(&tmp, path)?;
        Ok(encoded.len())
    }

    pub fn loadFromFile(path: &Path) -> Result<Self, ProjectError> {
        let bytes = std::fs::read(path)?;
        Self::decode(&bytes)
    }
}
