use crate::engineRpcGenerated::ff::engine as fb;
use crate::rpc::{EngineMeshStats, EngineQualityStats, MeshPatchStats};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineRpcKindSpec {
    Health,
    Config,
    MeshLoad,
    MeshSlice,
    MeshCrinkleSlice,
    MeshQuality,
    ClearCache,
    MeshUnload,
}

#[derive(Debug, Clone, Copy)]
pub struct SectionPlaneRpcSpec {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
    pub flip: bool,
}

#[derive(Debug, Clone)]
pub struct EngineRpcRequestSpec {
    pub kind: EngineRpcKindSpec,
    pub threads: i32,
    pub idleUnloadMin: i32,
    pub path: String,
    pub caseType: String,
    pub origin: Option<[f64; 3]>,
    pub normal: Option<[f64; 3]>,
    pub sliceGen: u64,
    pub lod: bool,
    pub flip: bool,
    pub scalar: String,
    pub metric: String,
    pub threshold: f64,
    pub action: String,
    pub planes: Vec<SectionPlaneRpcSpec>,
}

impl Default for EngineRpcRequestSpec {
    fn default() -> Self {
        Self {
            kind: EngineRpcKindSpec::Health,
            threads: -1,
            idleUnloadMin: -1,
            path: String::new(),
            caseType: String::new(),
            origin: None,
            normal: None,
            sliceGen: 0,
            lod: false,
            flip: false,
            scalar: String::new(),
            metric: String::new(),
            threshold: 0.0,
            action: String::new(),
            planes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct EngineRpcReply {
    pub ok: bool,
    pub httpStatus: u16,
    pub errorMsg: String,
    pub savedPath: String,
    pub skippedStale: bool,
    pub sliceGen: u64,
    pub sliceLod: bool,
    pub smpThreads: usize,
    pub maxThreads: usize,
    pub idleUnloadMin: i32,
    pub vtkEnabled: bool,
    pub vtkParallel: bool,
    pub hasGeometry: bool,
    pub hasMesh: bool,
    pub meshCells: u64,
    pub numFaces: u32,
    pub numTris: u32,
    pub numEdges: u32,
    pub source: String,
    pub sourceHash: String,
    pub chainHash: String,
    pub meshStats: EngineMeshStats,
    pub qualityStats: EngineQualityStats,
    pub cadmBytes: Vec<u8>,
}

fn toFbKind(k: EngineRpcKindSpec) -> fb::EngineRpcKind {
    match k {
        EngineRpcKindSpec::Health => fb::EngineRpcKind::Health,
        EngineRpcKindSpec::Config => fb::EngineRpcKind::Config,
        EngineRpcKindSpec::MeshLoad => fb::EngineRpcKind::MeshLoad,
        EngineRpcKindSpec::MeshSlice => fb::EngineRpcKind::MeshSlice,
        EngineRpcKindSpec::MeshCrinkleSlice => fb::EngineRpcKind::MeshCrinkleSlice,
        EngineRpcKindSpec::MeshQuality => fb::EngineRpcKind::MeshQuality,
        EngineRpcKindSpec::ClearCache => fb::EngineRpcKind::ClearCache,
        EngineRpcKindSpec::MeshUnload => fb::EngineRpcKind::MeshUnload,
    }
}

pub fn encodeEngineRpcRequest(req: &EngineRpcRequestSpec) -> Vec<u8> {
    let mut fbb = flatbuffers::FlatBufferBuilder::with_capacity(256);
    let path = (!req.path.is_empty()).then(|| fbb.create_string(&req.path));
    let caseType = (!req.caseType.is_empty()).then(|| fbb.create_string(&req.caseType));
    let scalar = (!req.scalar.is_empty()).then(|| fbb.create_string(&req.scalar));
    let metric = (!req.metric.is_empty()).then(|| fbb.create_string(&req.metric));
    let action = (!req.action.is_empty()).then(|| fbb.create_string(&req.action));
    let origin = req.origin.map(|v| fb::Vec3d::new(v[0], v[1], v[2]));
    let normal = req.normal.map(|v| fb::Vec3d::new(v[0], v[1], v[2]));
    let planes = (!req.planes.is_empty()).then(|| {
        let items: Vec<_> = req
            .planes
            .iter()
            .map(|p| {
                let po = fb::Vec3d::new(p.origin[0], p.origin[1], p.origin[2]);
                let pn = fb::Vec3d::new(p.normal[0], p.normal[1], p.normal[2]);
                fb::SectionPlaneFb::create(
                    &mut fbb,
                    &fb::SectionPlaneFbArgs {
                        origin: Some(&po),
                        normal: Some(&pn),
                        flip: p.flip,
                    },
                )
            })
            .collect();
        fbb.create_vector(&items)
    });
    let root = fb::EngineRpcRequest::create(
        &mut fbb,
        &fb::EngineRpcRequestArgs {
            kind: toFbKind(req.kind),
            threads: req.threads,
            idleUnloadMin: req.idleUnloadMin,
            path,
            caseType,
            origin: origin.as_ref(),
            normal: normal.as_ref(),
            sliceGen: req.sliceGen,
            lod: req.lod,
            flip: req.flip,
            scalar,
            metric,
            threshold: req.threshold,
            action,
            planes,
        },
    );
    fbb.finish(root, None);
    fbb.finished_data().to_vec()
}

pub fn decodeEngineRpcResponse(bytes: &[u8]) -> Result<EngineRpcReply, String> {
    let resp = fb::root_as_engine_rpc_response(bytes)
        .map_err(|e| format!("Invalid EngineRpcResponse: {e}"))?;
    let mut meshStats = EngineMeshStats::default();
    if let Some(ms) = resp.meshStats() {
        meshStats.loaded = ms.loaded();
        meshStats.decomposed = ms.decomposed();
        meshStats.processorCount = ms.processorCount();
        meshStats.numCells = ms.numCells();
        meshStats.numPoints = ms.numPoints();
        meshStats.numFaces = ms.numFaces();
        meshStats.format = ms.format().unwrap_or_default().to_string();
        if let Some(ps) = ms.patches() {
            meshStats.patches = ps.iter().map(str::to_string).collect();
        }
        if let Some(pds) = ms.patchDetails() {
            meshStats.patchDetails = pds
                .iter()
                .map(|p| MeshPatchStats {
                    name: p.name().unwrap_or_default().to_string(),
                    patchType: p.patchType().unwrap_or_default().to_string(),
                    nFaces: p.nFaces(),
                    areaM2: p.areaM2(),
                })
                .collect();
        }
    }
    let mut qualityStats = EngineQualityStats::default();
    if let Some(qs) = resp.qualityStats() {
        qualityStats.metric = qs.metric().unwrap_or_default().to_string();
        qualityStats.min = qs.minVal();
        qualityStats.max = qs.maxVal();
        qualityStats.avg = qs.avgVal();
        qualityStats.badCells = qs.badCells();
        qualityStats.totalCells = qs.totalCells();
        if let Some(h) = qs.histogram() {
            qualityStats.histogram = h.iter().collect();
        }
    }
    Ok(EngineRpcReply {
        ok: resp.ok(),
        httpStatus: resp.httpStatus(),
        errorMsg: resp.errorMsg().unwrap_or_default().to_string(),
        savedPath: resp.savedPath().unwrap_or_default().to_string(),
        skippedStale: resp.skippedStale(),
        sliceGen: resp.sliceGen(),
        sliceLod: resp.sliceLod(),
        smpThreads: resp.smpThreads().max(0) as usize,
        maxThreads: resp.maxThreads().max(0) as usize,
        idleUnloadMin: resp.idleUnloadMin(),
        vtkEnabled: resp.vtkEnabled(),
        vtkParallel: resp.vtkParallel(),
        hasGeometry: resp.hasGeometry(),
        hasMesh: resp.hasMesh(),
        meshCells: resp.meshCells(),
        numFaces: resp.numFaces(),
        numTris: resp.numTris(),
        numEdges: resp.numEdges(),
        source: resp.source().unwrap_or_default().to_string(),
        sourceHash: resp.sourceHash().unwrap_or_default().to_string(),
        chainHash: resp.chainHash().unwrap_or_default().to_string(),
        meshStats,
        qualityStats,
        cadmBytes: resp.cadmBytes().map(|b| b.bytes().to_vec()).unwrap_or_default(),
    })
}
