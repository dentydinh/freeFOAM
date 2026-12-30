use crate::project::project::ProjectError;
use crate::rpc::{HistoryOp, NamedPatchGroup, PatchRefinementConfig};
use crate::wire::binCodec;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use xxhash_rust::xxh3::{Xxh3, xxh3_64};

pub const FFGS_MAGIC: [u8; 4] = *b"FFGS";
pub const FFGS_VERSION: u32 = 1;
pub const FFCI_MAGIC: [u8; 4] = *b"FFCI";
pub const FFCI_VERSION: u32 = 2;
const FRAME_HEADER_SIZE: usize = 24;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeomStateSnapshot {
    pub sourceHash: String,
    pub chainHash: String,
    pub sourceName: String,
    pub namedGroups: Vec<NamedPatchGroup>,
    pub patchRefinements: Vec<PatchRefinementConfig>,
    pub history: Vec<HistoryOp>,
    pub rollbackIndex: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct CaseIntegrityState {
    pub activeSourceHash: String,
    pub activeChainHash: String,
    pub prevSourceHash: String,
    pub prevSourceName: String,
    pub meshSourceHash: String,
    pub meshChainHash: String,
    pub meshHash: u64,
    pub dictsHash: u64,
    pub decompMeshHash: u64,
    pub decompDictsHash: u64,
    pub decompNProcs: usize,
    pub decompMethod: String,
}

fn sanitizeHashStem(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        }
    }
    if out.is_empty() {
        "default".into()
    } else {
        out
    }
}

fn encodeFramed<T: Serialize>(magic: [u8; 4], version: u32, val: &T) -> Result<Vec<u8>, ProjectError> {
    let raw = binCodec::toBytes(val).map_err(|e| ProjectError::Serialization(e.to_string()))?;
    let checksum = xxh3_64(&raw);
    let compressed = zstd::bulk::compress(&raw, 3)
        .map_err(|e| ProjectError::Compression(e.to_string()))?;
    let mut out = Vec::with_capacity(FRAME_HEADER_SIZE + compressed.len());
    out.extend_from_slice(&magic);
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&compressed);
    Ok(out)
}

fn decodeFramed<T: serde::de::DeserializeOwned>(
    magic: [u8; 4],
    version: u32,
    bytes: &[u8],
) -> Result<T, ProjectError> {
    if bytes.len() < FRAME_HEADER_SIZE {
        return Err(ProjectError::Truncated {
            expected: FRAME_HEADER_SIZE,
            actual: bytes.len(),
        });
    }
    if bytes[0..4] != magic {
        return Err(ProjectError::InvalidMagic);
    }
    let ver = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if ver != version {
        return Err(ProjectError::UnsupportedVersion(ver));
    }
    let rawLen = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let expectedHash = u64::from_le_bytes(bytes[16..24].try_into().unwrap());
    let raw = zstd::bulk::decompress(&bytes[FRAME_HEADER_SIZE..], rawLen.max(64 * 1024))
        .map_err(|e| ProjectError::Compression(e.to_string()))?;
    let actualHash = xxh3_64(&raw);
    if actualHash != expectedHash {
        return Err(ProjectError::ChecksumMismatch {
            expected: expectedHash,
            actual: actualHash,
        });
    }
    binCodec::fromBytes(&raw).map_err(|e| ProjectError::Serialization(e.to_string()))
}

fn writeAtomicFile(path: &Path, bytes: &[u8]) -> Result<usize, ProjectError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("ffb.tmp");
    std::fs::write(&tmp, bytes)?;
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
    std::fs::rename(&tmp, path)?;
    Ok(bytes.len())
}

impl GeomStateSnapshot {
    pub fn cachePath(cacheDir: &Path, sourceHash: &str) -> PathBuf {
        cacheDir
            .join("geomState")
            .join(format!("{}.ffb", sanitizeHashStem(sourceHash)))
    }

    pub fn saveToCache(&self, cacheDir: &Path) -> Result<usize, ProjectError> {
        let bytes = encodeFramed(FFGS_MAGIC, FFGS_VERSION, self)?;
        let path = Self::cachePath(cacheDir, &self.sourceHash);
        writeAtomicFile(&path, &bytes)
    }

    pub fn loadFromCache(cacheDir: &Path, sourceHash: &str) -> Result<Self, ProjectError> {
        let path = Self::cachePath(cacheDir, sourceHash);
        let bytes = std::fs::read(path)?;
        decodeFramed(FFGS_MAGIC, FFGS_VERSION, &bytes)
    }
}

impl CaseIntegrityState {
    pub fn cachePath(cacheDir: &Path) -> PathBuf {
        cacheDir.join("caseIntegrity.ffb")
    }

    pub fn saveToCache(&self, cacheDir: &Path) -> Result<usize, ProjectError> {
        let bytes = encodeFramed(FFCI_MAGIC, FFCI_VERSION, self)?;
        writeAtomicFile(&Self::cachePath(cacheDir), &bytes)
    }

    pub fn loadFromCache(cacheDir: &Path) -> Option<Self> {
        let bytes = std::fs::read(Self::cachePath(cacheDir)).ok()?;
        decodeFramed(FFCI_MAGIC, FFCI_VERSION, &bytes).ok()
    }
}

fn feedPartialFileHash(hasher: &mut Xxh3, path: &Path, tag: &[u8]) {
    hasher.update(tag);
    let Ok(mut f) = std::fs::File::open(path) else {
        hasher.update(&0u64.to_le_bytes());
        return;
    };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    hasher.update(&len.to_le_bytes());
    let mut buf = [0u8; 4096];
    if let Ok(n) = f.read(&mut buf) {
        hasher.update(&buf[..n]);
    }
    if len > 4096 {
        let tailOff = len.saturating_sub(4096);
        if f.seek(SeekFrom::Start(tailOff)).is_ok()
            && let Ok(n) = f.read(&mut buf)
        {
            hasher.update(&buf[..n]);
        }
    }
}

pub fn computeFastPolyMeshHash(caseDir: &Path) -> Option<u64> {
    let polyDir = caseDir.join("constant").join("polyMesh");
    let boundaryPath = polyDir.join("boundary");
    let boundaryBytes = std::fs::read(&boundaryPath).ok()?;
    let mut hasher = Xxh3::new();
    hasher.update(b"boundary");
    hasher.update(&(boundaryBytes.len() as u64).to_le_bytes());
    hasher.update(&boundaryBytes);
    feedPartialFileHash(&mut hasher, &polyDir.join("owner"), b"owner");
    feedPartialFileHash(&mut hasher, &polyDir.join("faces"), b"faces");
    feedPartialFileHash(&mut hasher, &polyDir.join("points"), b"points");
    Some(hasher.digest())
}

pub fn xxh3Digest64(bytes: &[u8]) -> u64 {
    xxhash_rust::xxh3::xxh3_64(bytes)
}

pub fn computeCaseDictsHash(caseDir: &Path) -> u64 {
    let mut hasher = Xxh3::new();
    let subDirs = ["0", "constant", "system"];
    for sub in subDirs {
        let dir = caseDir.join(sub);
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut names: Vec<String> = Vec::new();
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            if let Some(n) = p.file_name().and_then(|s| s.to_str())
                && !n.starts_with('.')
                && !n.ends_with(".fftmp")
                && !n.ends_with(".ffok")
            {
                names.push(n.to_string());
            }
        }
        names.sort_unstable();
        for name in names {
            let fp = dir.join(&name);
            let Ok(meta) = std::fs::metadata(&fp) else {
                continue;
            };
            if meta.len() > 4 * 1024 * 1024 {
                feedPartialFileHash(&mut hasher, &fp, format!("{sub}/{name}").as_bytes());
            } else if let Ok(bytes) = std::fs::read(&fp) {
                hasher.update(sub.as_bytes());
                hasher.update(b"/");
                hasher.update(name.as_bytes());
                hasher.update(&(bytes.len() as u64).to_le_bytes());
                hasher.update(&bytes);
            }
        }
    }
    hasher.digest()
}

