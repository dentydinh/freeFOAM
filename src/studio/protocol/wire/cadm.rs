use thiserror::Error;
use xxhash_rust::xxh3::xxh3_64;

pub const CADM_MAGIC: [u8; 4] = *b"CADM";
pub const CADM_VERSION: u32 = 1;
pub const CADM_HEADER_SIZE: usize = 56;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CadmFlags(pub u32);

impl CadmFlags {
    pub const NORMALS: u32 = 1 << 0;
    pub const FACE_IDS: u32 = 1 << 1;
    pub const EDGES: u32 = 1 << 2;
    pub const SCALARS: u32 = 1 << 3;
    pub const IS_LOD_PROXY: u32 = 1 << 4;
    pub const ZSTD_BODY: u32 = 1 << 5;
    pub const FACE_TAGS: u32 = 1 << 6;
    pub const EDGE_IDS: u32 = 1 << 7;

    #[inline]
    pub fn contains(self, bit: u32) -> bool {
        (self.0 & bit) != 0
    }

    #[inline]
    pub fn set(&mut self, bit: u32) {
        self.0 |= bit;
    }
}

#[derive(Debug, Error)]
pub enum CadmError {
    #[error("packet too short: expected at least {expected} bytes, got {actual}")]
    Truncated { expected: usize, actual: usize },
    #[error("invalid CADM magic bytes")]
    InvalidMagic,
    #[error("unsupported CADM version: {0}")]
    UnsupportedVersion(u32),
    #[error("inconsistent vertex/index array lengths: {0}")]
    InvalidLayout(&'static str),
    #[error("zstd codec error: {0}")]
    Compression(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CadmHeader {
    pub version: u32,
    pub flags: CadmFlags,
    pub chunkId: u32,
    pub numVerts: u32,
    pub numTris: u32,
    pub numEdges: u32,
    pub numFaces: u32,
    pub bboxMin: [f32; 3],
    pub bboxMax: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct CadmChunk {
    pub chunkId: u32,
    pub isLodProxy: bool,
    pub numFaces: u32,
    pub bboxMin: [f32; 3],
    pub bboxMax: [f32; 3],
    pub positions: Vec<f32>,
    pub normals: Option<Vec<f32>>,
    pub indices: Vec<u32>,
    pub triFaceIds: Option<Vec<u32>>,
    pub edgeIndices: Option<Vec<u32>>,
    pub scalars: Option<Vec<f32>>,
    pub faceTags: Vec<u64>,
    pub edgeIds: Vec<u32>,
}

impl CadmChunk {
    pub fn numVerts(&self) -> usize {
        self.positions.len() / 3
    }

    pub fn numTris(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn numEdges(&self) -> usize {
        self.edgeIndices.as_ref().map_or(0, |e| e.len() / 2)
    }

    pub fn contentHash(&self) -> Result<u64, CadmError> {
        let raw = self.encode(false)?;
        Ok(xxh3_64(&raw))
    }

    pub fn encode(&self, compressZstd: bool) -> Result<Vec<u8>, CadmError> {
        if self.positions.len() % 3 != 0 {
            return Err(CadmError::InvalidLayout("positions must be a multiple of 3"));
        }
        if self.indices.len() % 3 != 0 {
            return Err(CadmError::InvalidLayout("indices must be a multiple of 3"));
        }
        let numVerts = self.numVerts();
        let numTris = self.numTris();

        if let Some(ref n) = self.normals
            && n.len() != numVerts * 3
        {
            return Err(CadmError::InvalidLayout("normals length mismatch"));
        }
        if let Some(ref fids) = self.triFaceIds
            && fids.len() != numTris
        {
            return Err(CadmError::InvalidLayout("triFaceIds length mismatch"));
        }
        if let Some(ref edges) = self.edgeIndices
            && edges.len() % 2 != 0
        {
            return Err(CadmError::InvalidLayout("edgeIndices must be a multiple of 2"));
        }
        if let Some(ref sc) = self.scalars
            && sc.len() != numVerts
        {
            return Err(CadmError::InvalidLayout("scalars length mismatch"));
        }
        let hasFaceTags = !self.faceTags.is_empty();
        if hasFaceTags && self.faceTags.len() != self.numFaces as usize {
            return Err(CadmError::InvalidLayout("faceTags length mismatch"));
        }
        let numEdges = self.numEdges();
        let hasEdgeIds = !self.edgeIds.is_empty() && numEdges > 0;
        if hasEdgeIds && self.edgeIds.len() != numEdges {
            return Err(CadmError::InvalidLayout("edgeIds length mismatch"));
        }

        let mut flags = CadmFlags::default();
        if self.normals.is_some() {
            flags.set(CadmFlags::NORMALS);
        }
        if self.triFaceIds.is_some() {
            flags.set(CadmFlags::FACE_IDS);
        }
        if self.edgeIndices.is_some() {
            flags.set(CadmFlags::EDGES);
        }
        if self.scalars.is_some() {
            flags.set(CadmFlags::SCALARS);
        }
        if self.isLodProxy {
            flags.set(CadmFlags::IS_LOD_PROXY);
        }
        if compressZstd {
            flags.set(CadmFlags::ZSTD_BODY);
        }
        if hasFaceTags {
            flags.set(CadmFlags::FACE_TAGS);
        }
        if hasEdgeIds {
            flags.set(CadmFlags::EDGE_IDS);
        }

        let bodyCap = self.positions.len() * 4
            + self.normals.as_ref().map_or(0, |v| v.len() * 4)
            + self.indices.len() * 4
            + self.triFaceIds.as_ref().map_or(0, |v| v.len() * 4)
            + self.edgeIndices.as_ref().map_or(0, |v| v.len() * 4)
            + self.scalars.as_ref().map_or(0, |v| v.len() * 4)
            + if hasFaceTags { self.faceTags.len() * 8 } else { 0 }
            + if hasEdgeIds { self.edgeIds.len() * 4 } else { 0 };

        let mut body = Vec::with_capacity(bodyCap);
        writeF32Slice(&mut body, &self.positions);
        if let Some(ref n) = self.normals {
            writeF32Slice(&mut body, n);
        }
        writeU32Slice(&mut body, &self.indices);
        if let Some(ref fids) = self.triFaceIds {
            writeU32Slice(&mut body, fids);
        }
        if let Some(ref edges) = self.edgeIndices {
            writeU32Slice(&mut body, edges);
        }
        if let Some(ref sc) = self.scalars {
            writeF32Slice(&mut body, sc);
        }
        if hasFaceTags {
            writeU64Slice(&mut body, &self.faceTags);
        }
        if hasEdgeIds {
            writeU32Slice(&mut body, &self.edgeIds);
        }

        let payload = if compressZstd {
            zstd::bulk::compress(&body, 3).map_err(|e| CadmError::Compression(e.to_string()))?
        } else {
            body
        };

        let mut out = Vec::with_capacity(CADM_HEADER_SIZE + payload.len());
        out.extend_from_slice(&CADM_MAGIC);
        out.extend_from_slice(&CADM_VERSION.to_le_bytes());
        out.extend_from_slice(&flags.0.to_le_bytes());
        out.extend_from_slice(&self.chunkId.to_le_bytes());
        out.extend_from_slice(&(numVerts as u32).to_le_bytes());
        out.extend_from_slice(&(numTris as u32).to_le_bytes());
        out.extend_from_slice(&(numEdges as u32).to_le_bytes());
        out.extend_from_slice(&self.numFaces.to_le_bytes());
        writeF32Slice(&mut out, &self.bboxMin);
        writeF32Slice(&mut out, &self.bboxMax);
        debug_assert_eq!(out.len(), CADM_HEADER_SIZE);
        out.extend_from_slice(&payload);
        Ok(out)
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, CadmError> {
        if bytes.len() < CADM_HEADER_SIZE {
            return Err(CadmError::Truncated {
                expected: CADM_HEADER_SIZE,
                actual: bytes.len(),
            });
        }
        if bytes[0..4] != CADM_MAGIC {
            return Err(CadmError::InvalidMagic);
        }

        let version = readU32Le(bytes, 4);
        if version != CADM_VERSION {
            return Err(CadmError::UnsupportedVersion(version));
        }

        let flags = CadmFlags(readU32Le(bytes, 8));
        let chunkId = readU32Le(bytes, 12);
        let numVerts = readU32Le(bytes, 16) as usize;
        let numTris = readU32Le(bytes, 20) as usize;
        let numEdges = readU32Le(bytes, 24) as usize;
        let numFaces = readU32Le(bytes, 28);
        let bboxMin = [
            readF32Le(bytes, 32),
            readF32Le(bytes, 36),
            readF32Le(bytes, 40),
        ];
        let bboxMax = [
            readF32Le(bytes, 44),
            readF32Le(bytes, 48),
            readF32Le(bytes, 52),
        ];

        let expectedBody = numVerts * 3 * 4
            + if flags.contains(CadmFlags::NORMALS) {
                numVerts * 3 * 4
            } else {
                0
            }
            + numTris * 3 * 4
            + if flags.contains(CadmFlags::FACE_IDS) {
                numTris * 4
            } else {
                0
            }
            + if flags.contains(CadmFlags::EDGES) {
                numEdges * 2 * 4
            } else {
                0
            }
            + if flags.contains(CadmFlags::SCALARS) {
                numVerts * 4
            } else {
                0
            }
            + if flags.contains(CadmFlags::FACE_TAGS) {
                numFaces as usize * 8
            } else {
                0
            }
            + if flags.contains(CadmFlags::EDGE_IDS) {
                numEdges * 4
            } else {
                0
            };

        let rawSlice = &bytes[CADM_HEADER_SIZE..];
        let decompressed;
        let body: &[u8] = if flags.contains(CadmFlags::ZSTD_BODY) {
            decompressed = zstd::bulk::decompress(rawSlice, expectedBody.max(64))
                .map_err(|e| CadmError::Compression(e.to_string()))?;
            &decompressed
        } else {
            rawSlice
        };

        if body.len() < expectedBody {
            return Err(CadmError::Truncated {
                expected: expectedBody,
                actual: body.len(),
            });
        }

        let mut cursor = 0usize;
        let positions = readF32Vec(body, &mut cursor, numVerts * 3);
        let normals = if flags.contains(CadmFlags::NORMALS) {
            Some(readF32Vec(body, &mut cursor, numVerts * 3))
        } else {
            None
        };
        let indices = readU32Vec(body, &mut cursor, numTris * 3);
        let triFaceIds = if flags.contains(CadmFlags::FACE_IDS) {
            Some(readU32Vec(body, &mut cursor, numTris))
        } else {
            None
        };
        let edgeIndices = if flags.contains(CadmFlags::EDGES) {
            Some(readU32Vec(body, &mut cursor, numEdges * 2))
        } else {
            None
        };
        let scalars = if flags.contains(CadmFlags::SCALARS) {
            Some(readF32Vec(body, &mut cursor, numVerts))
        } else {
            None
        };
        let faceTags = if flags.contains(CadmFlags::FACE_TAGS) {
            readU64Vec(body, &mut cursor, numFaces as usize)
        } else {
            Vec::new()
        };
        let edgeIds = if flags.contains(CadmFlags::EDGE_IDS) {
            readU32Vec(body, &mut cursor, numEdges)
        } else {
            Vec::new()
        };

        Ok(Self {
            chunkId,
            isLodProxy: flags.contains(CadmFlags::IS_LOD_PROXY),
            numFaces,
            bboxMin,
            bboxMax,
            positions,
            normals,
            indices,
            triFaceIds,
            edgeIndices,
            scalars,
            faceTags,
            edgeIds,
        })
    }
}

fn writeF32Slice(dst: &mut Vec<u8>, src: &[f32]) {
    for &v in src {
        dst.extend_from_slice(&v.to_le_bytes());
    }
}

fn writeU32Slice(dst: &mut Vec<u8>, src: &[u32]) {
    for &v in src {
        dst.extend_from_slice(&v.to_le_bytes());
    }
}

fn writeU64Slice(dst: &mut Vec<u8>, src: &[u64]) {
    for &v in src {
        dst.extend_from_slice(&v.to_le_bytes());
    }
}

fn readU32Le(src: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(src[offset..offset + 4].try_into().expect("4 bytes"))
}

fn readU64Le(src: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(src[offset..offset + 8].try_into().expect("8 bytes"))
}

fn readF32Le(src: &[u8], offset: usize) -> f32 {
    f32::from_le_bytes(src[offset..offset + 4].try_into().expect("4 bytes"))
}

fn readF32Vec(src: &[u8], cursor: &mut usize, count: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(readF32Le(src, *cursor));
        *cursor += 4;
    }
    out
}

fn readU32Vec(src: &[u8], cursor: &mut usize, count: usize) -> Vec<u32> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(readU32Le(src, *cursor));
        *cursor += 4;
    }
    out
}

fn readU64Vec(src: &[u8], cursor: &mut usize, count: usize) -> Vec<u64> {
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(readU64Le(src, *cursor));
        *cursor += 8;
    }
    out
}

#[derive(Debug, Clone)]
pub struct SkinPatchStats {
    pub patchIndex: usize,
    pub faceId: u32,
    pub name: String,
    pub patchType: String,
    pub polyFaces: usize,
    pub triCount: usize,
    pub areaM2: f64,
}

#[derive(Debug, Clone)]
pub struct SkinMeshBuffers {
    pub positions: Vec<f32>,
    pub normals: Vec<f32>,
    pub indices: Vec<u32>,
    pub vertFaceIds: Vec<u32>,
    pub edgePositions: Vec<[f32; 3]>,
    pub edgeFaceIds: Vec<u32>,
    pub bboxMin: [f32; 3],
    pub bboxMax: [f32; 3],
    pub skinPolyFaces: usize,
    pub exposedCutFaces: usize,
    pub keptCells: usize,
    pub patchStats: Vec<SkinPatchStats>,
}

impl SkinMeshBuffers {
    pub fn numTris(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn numEdges(&self) -> usize {
        self.edgePositions.len() / 2
    }
}

#[derive(Debug, Default, Clone)]
pub struct GeometryAssociativityTable {
    meshToCadFace: std::collections::HashMap<u32, u32>,
    cadToMeshFaces: std::collections::HashMap<u32, Vec<u32>>,
}

impl GeometryAssociativityTable {
    pub fn clear(&mut self) {
        self.meshToCadFace.clear();
        self.cadToMeshFaces.clear();
    }

    pub fn bindFace(&mut self, meshFaceId: u32, cadFaceId: u32) {
        self.meshToCadFace.insert(meshFaceId, cadFaceId);
        self.cadToMeshFaces.entry(cadFaceId).or_default().push(meshFaceId);
    }

    pub fn cadFaceForMesh(&self, meshFaceId: u32) -> Option<u32> {
        self.meshToCadFace.get(&meshFaceId).copied()
    }
}
