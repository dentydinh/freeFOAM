use crate::cadRpcGenerated::ff::cad as fb;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CadRpcKindSpec {
    Op,
    LiveOp,
    LoadCache,
    Probe,
    Import,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LivePhaseSpec {
    None,
    Update,
    Commit,
    Abort,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CadOpCodeSpec {
    None,
    DeleteBody,
    RenameBody,
    CreatePrimitive,
    CreateEnclosure,
    ProjectImprint,
    MirrorBody,
    PatternBody,
    LoftProfiles,
    MoveTransform,
    PullModify,
    FillRemove,
    RemoveFacesHeal,
    UnifyNormals,
    CombineBoolean,
    SplitBody,
    SplitFaceByPlane,
    ShellBody,
    ExtractFluidVolume,
    ShareTopology,
    HealGeometry,
    CheckGeometry,
    QueryHandleFrame,
    InterferenceCheck,
    ExactMeasure,
    ExportCad,
    SketchOffset2D,
    SketchFillet2D,
    SketchTrim2D,
    SketchSectionFromBrep,
    SketchBoolean2D,
    SketchAddCurve,
    SketchClearCurves,
    SketchSolidify,
    SketchRevolve,
    SketchPipeSweep,
    StlCheck,
    StlAutoFix,
    StlSplitShells,
    StlDecimate,
    StlSmooth,
}

impl CadOpCodeSpec {
    pub fn fromName(name: &str) -> Self {
        match name {
            "DeleteBody" => Self::DeleteBody,
            "RenameBody" => Self::RenameBody,
            "CreatePrimitive" => Self::CreatePrimitive,
            "CreateEnclosure" => Self::CreateEnclosure,
            "ProjectImprint" => Self::ProjectImprint,
            "MirrorBody" => Self::MirrorBody,
            "PatternBody" => Self::PatternBody,
            "LoftProfiles" => Self::LoftProfiles,
            "MoveTransform" => Self::MoveTransform,
            "PullModify" => Self::PullModify,
            "FillRemove" => Self::FillRemove,
            "RemoveFacesHeal" => Self::RemoveFacesHeal,
            "UnifyNormals" => Self::UnifyNormals,
            "CombineBoolean" => Self::CombineBoolean,
            "SplitBody" => Self::SplitBody,
            "SplitFaceByPlane" => Self::SplitFaceByPlane,
            "ShellBody" => Self::ShellBody,
            "ExtractFluidVolume" => Self::ExtractFluidVolume,
            "ShareTopology" => Self::ShareTopology,
            "HealGeometry" => Self::HealGeometry,
            "CheckGeometry" => Self::CheckGeometry,
            "QueryHandleFrame" => Self::QueryHandleFrame,
            "InterferenceCheck" => Self::InterferenceCheck,
            "ExactMeasure" => Self::ExactMeasure,
            "ExportCad" => Self::ExportCad,
            "SketchOffset2D" => Self::SketchOffset2D,
            "SketchFillet2D" => Self::SketchFillet2D,
            "SketchTrim2D" => Self::SketchTrim2D,
            "SketchSectionFromBrep" => Self::SketchSectionFromBrep,
            "SketchBoolean2D" => Self::SketchBoolean2D,
            "SketchAddCurve" => Self::SketchAddCurve,
            "SketchClearCurves" => Self::SketchClearCurves,
            "SketchSolidify" => Self::SketchSolidify,
            "SketchRevolve" => Self::SketchRevolve,
            "SketchPipeSweep" => Self::SketchPipeSweep,
            "StlCheck" => Self::StlCheck,
            "StlAutoFix" => Self::StlAutoFix,
            "StlSplitShells" => Self::StlSplitShells,
            "StlDecimate" => Self::StlDecimate,
            "StlSmooth" => Self::StlSmooth,
            _ => Self::None,
        }
    }

    pub fn asStr(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::DeleteBody => "DeleteBody",
            Self::RenameBody => "RenameBody",
            Self::CreatePrimitive => "CreatePrimitive",
            Self::CreateEnclosure => "CreateEnclosure",
            Self::ProjectImprint => "ProjectImprint",
            Self::MirrorBody => "MirrorBody",
            Self::PatternBody => "PatternBody",
            Self::LoftProfiles => "LoftProfiles",
            Self::MoveTransform => "MoveTransform",
            Self::PullModify => "PullModify",
            Self::FillRemove => "FillRemove",
            Self::RemoveFacesHeal => "RemoveFacesHeal",
            Self::UnifyNormals => "UnifyNormals",
            Self::CombineBoolean => "CombineBoolean",
            Self::SplitBody => "SplitBody",
            Self::SplitFaceByPlane => "SplitFaceByPlane",
            Self::ShellBody => "ShellBody",
            Self::ExtractFluidVolume => "ExtractFluidVolume",
            Self::ShareTopology => "ShareTopology",
            Self::HealGeometry => "HealGeometry",
            Self::CheckGeometry => "CheckGeometry",
            Self::QueryHandleFrame => "QueryHandleFrame",
            Self::InterferenceCheck => "InterferenceCheck",
            Self::ExactMeasure => "ExactMeasure",
            Self::ExportCad => "ExportCad",
            Self::SketchOffset2D => "SketchOffset2D",
            Self::SketchFillet2D => "SketchFillet2D",
            Self::SketchTrim2D => "SketchTrim2D",
            Self::SketchSectionFromBrep => "SketchSectionFromBrep",
            Self::SketchBoolean2D => "SketchBoolean2D",
            Self::SketchAddCurve => "SketchAddCurve",
            Self::SketchClearCurves => "SketchClearCurves",
            Self::SketchSolidify => "SketchSolidify",
            Self::SketchRevolve => "SketchRevolve",
            Self::SketchPipeSweep => "SketchPipeSweep",
            Self::StlCheck => "StlCheck",
            Self::StlAutoFix => "StlAutoFix",
            Self::StlSplitShells => "StlSplitShells",
            Self::StlDecimate => "StlDecimate",
            Self::StlSmooth => "StlSmooth",
        }
    }

    fn toFb(self) -> fb::CadOpCode {
        match self {
            Self::None => fb::CadOpCode::None,
            Self::DeleteBody => fb::CadOpCode::DeleteBody,
            Self::RenameBody => fb::CadOpCode::RenameBody,
            Self::CreatePrimitive => fb::CadOpCode::CreatePrimitive,
            Self::CreateEnclosure => fb::CadOpCode::CreateEnclosure,
            Self::ProjectImprint => fb::CadOpCode::ProjectImprint,
            Self::MirrorBody => fb::CadOpCode::MirrorBody,
            Self::PatternBody => fb::CadOpCode::PatternBody,
            Self::LoftProfiles => fb::CadOpCode::LoftProfiles,
            Self::MoveTransform => fb::CadOpCode::MoveTransform,
            Self::PullModify => fb::CadOpCode::PullModify,
            Self::FillRemove => fb::CadOpCode::FillRemove,
            Self::RemoveFacesHeal => fb::CadOpCode::RemoveFacesHeal,
            Self::UnifyNormals => fb::CadOpCode::UnifyNormals,
            Self::CombineBoolean => fb::CadOpCode::CombineBoolean,
            Self::SplitBody => fb::CadOpCode::SplitBody,
            Self::SplitFaceByPlane => fb::CadOpCode::SplitFaceByPlane,
            Self::ShellBody => fb::CadOpCode::ShellBody,
            Self::ExtractFluidVolume => fb::CadOpCode::ExtractFluidVolume,
            Self::ShareTopology => fb::CadOpCode::ShareTopology,
            Self::HealGeometry => fb::CadOpCode::HealGeometry,
            Self::CheckGeometry => fb::CadOpCode::CheckGeometry,
            Self::QueryHandleFrame => fb::CadOpCode::QueryHandleFrame,
            Self::InterferenceCheck => fb::CadOpCode::InterferenceCheck,
            Self::ExactMeasure => fb::CadOpCode::ExactMeasure,
            Self::ExportCad => fb::CadOpCode::ExportCad,
            Self::SketchOffset2D => fb::CadOpCode::SketchOffset2D,
            Self::SketchFillet2D => fb::CadOpCode::SketchFillet2D,
            Self::SketchTrim2D => fb::CadOpCode::SketchTrim2D,
            Self::SketchSectionFromBrep => fb::CadOpCode::SketchSectionFromBrep,
            Self::SketchBoolean2D => fb::CadOpCode::SketchBoolean2D,
            Self::SketchAddCurve => fb::CadOpCode::SketchAddCurve,
            Self::SketchClearCurves => fb::CadOpCode::SketchClearCurves,
            Self::SketchSolidify => fb::CadOpCode::SketchSolidify,
            Self::SketchRevolve => fb::CadOpCode::SketchRevolve,
            Self::SketchPipeSweep => fb::CadOpCode::SketchPipeSweep,
            Self::StlCheck => fb::CadOpCode::StlCheck,
            Self::StlAutoFix => fb::CadOpCode::StlAutoFix,
            Self::StlSplitShells => fb::CadOpCode::StlSplitShells,
            Self::StlDecimate => fb::CadOpCode::StlDecimate,
            Self::StlSmooth => fb::CadOpCode::StlSmooth,
        }
    }
}

impl LivePhaseSpec {
    pub fn fromName(phase: &str) -> Self {
        match phase {
            "update" => Self::Update,
            "commit" => Self::Commit,
            "abort" => Self::Abort,
            _ => Self::None,
        }
    }

    pub fn asStr(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Update => "update",
            Self::Commit => "commit",
            Self::Abort => "abort",
        }
    }

    fn toFb(self) -> fb::LivePhase {
        match self {
            Self::None => fb::LivePhase::None,
            Self::Update => fb::LivePhase::Update,
            Self::Commit => fb::LivePhase::Commit,
            Self::Abort => fb::LivePhase::Abort,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SketchEntityInput {
    pub kind: String,
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub cx: f64,
    pub cy: f64,
    pub width: f64,
    pub height: f64,
    pub radius: f64,
    pub radius1: f64,
    pub radius2: f64,
    pub startDeg: f64,
    pub endDeg: f64,
    pub sides: u32,
    pub degree: u32,
    pub targetRatio: f64,
    pub iterations: u32,
    pub closed: bool,
    pub points: Vec<[f64; 2]>,
}

impl Default for SketchEntityInput {
    fn default() -> Self {
        Self {
            kind: String::new(),
            x0: 0.0,
            y0: 0.0,
            x1: 0.1,
            y1: 0.0,
            cx: 0.0,
            cy: 0.0,
            width: 0.2,
            height: 0.2,
            radius: 0.1,
            radius1: 0.15,
            radius2: 0.1,
            startDeg: 0.0,
            endDeg: 180.0,
            sides: 6,
            degree: 3,
            targetRatio: 0.5,
            iterations: 10,
            closed: true,
            points: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CadImportOptsSpec {
    pub unitMode: String,
    pub scale: f64,
    pub tessAngleDeg: f64,
    pub featureAngleDeg: f64,
    pub keepStlSolids: bool,
    pub originMode: String,
    pub importMode: String,
    pub clearCache: bool,
}

impl Default for CadImportOptsSpec {
    fn default() -> Self {
        Self {
            unitMode: "auto".into(),
            scale: 1.0,
            tessAngleDeg: 15.0,
            featureAngleDeg: 35.0,
            keepStlSolids: true,
            originMode: "keep".into(),
            importMode: "overwrite".into(),
            clearCache: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CadOpParamsSpec {
    pub bodyId: u32,
    pub targetBodyId: u32,
    pub toolBodyId: u32,
    pub hostBodyId: u32,
    pub bodyA: u32,
    pub bodyB: u32,
    pub faceId: u32,
    pub groupId: u32,
    pub faceIds: Vec<u32>,
    pub openFaceIds: Vec<u32>,
    pub capFaceIds: Vec<u32>,
    pub edgeIds: Vec<u32>,

    pub origin: Option<[f64; 3]>,
    pub normal: Option<[f64; 3]>,
    pub xAxis: Option<[f64; 3]>,
    pub direction: Option<[f64; 3]>,
    pub translate: Option<[f64; 3]>,
    pub axisOrigin: Option<[f64; 3]>,
    pub axisDir: Option<[f64; 3]>,
    pub dims: Option<[f64; 3]>,
    pub padding: Vec<f64>,
    pub centerOffset: Option<[f64; 3]>,
    pub axisVec: Option<[f64; 3]>,
    pub scaleVec: Option<[f64; 3]>,
    pub point: Option<[f64; 3]>,
    pub pickPoint: Option<[f64; 3]>,
    pub edgeMidpoint: Option<[f64; 3]>,
    pub edgeMidpoints: Vec<[f64; 3]>,
    pub points: Vec<[f64; 3]>,

    pub distanceM: Option<f64>,
    pub angleDeg: Option<f64>,
    pub totalAngleDeg: f64,
    pub radiusM: Option<f64>,
    pub radius: Option<f64>,
    pub radius1: f64,
    pub radius2: f64,
    pub radiusStartM: f64,
    pub radiusEndM: f64,
    pub pipeRadiusM: f64,
    pub pitchM: f64,
    pub offsetM: f64,
    pub thicknessM: f64,
    pub toleranceM: f64,
    pub scale: f64,
    pub sizeRatio: f64,
    pub heightM: f64,
    pub taperDeg: f64,
    pub draftDeg: f64,
    pub count: u32,
    pub sides: u32,
    pub degree: u32,
    pub targetRatio: f64,
    pub iterations: u32,

    pub kind: String,
    pub mode: String,
    pub extrudeType: String,
    pub extractMode: String,
    pub primitive: String,
    pub shape: String,
    pub axis: String,
    pub name: String,
    pub role: String,
    pub path: String,
    pub label: String,
    pub stlSigHex: String,

    pub clampLimit: bool,
    pub bothSides: bool,
    pub keepBoth: bool,
    pub keepOriginal: bool,
    pub keepTool: bool,
    pub keepTargetBody: bool,
    pub keepLongest: bool,
    pub subtractModel: bool,
    pub allBodies: bool,
    pub addAsNewBody: bool,
    pub copy: bool,
    pub intoSolid: bool,
    pub extendedOffset: bool,
    pub checkSelfInt: bool,
    pub roundCorners: bool,
    pub expandTangentChain: bool,
    pub fromSessionCurves: bool,
    pub buildFace: bool,
    pub closed: bool,

    pub entities: Vec<SketchEntityInput>,
    pub profileA: Vec<SketchEntityInput>,
    pub profileB: Vec<SketchEntityInput>,
}

impl Default for CadOpParamsSpec {
    fn default() -> Self {
        Self {
            bodyId: 0,
            targetBodyId: 0,
            toolBodyId: 0,
            hostBodyId: 0,
            bodyA: 0,
            bodyB: 0,
            faceId: 0,
            groupId: 1,
            faceIds: Vec::new(),
            openFaceIds: Vec::new(),
            capFaceIds: Vec::new(),
            edgeIds: Vec::new(),
            origin: None,
            normal: None,
            xAxis: None,
            direction: None,
            translate: None,
            axisOrigin: None,
            axisDir: None,
            dims: None,
            padding: Vec::new(),
            centerOffset: None,
            axisVec: None,
            scaleVec: None,
            point: None,
            pickPoint: None,
            edgeMidpoint: None,
            edgeMidpoints: Vec::new(),
            points: Vec::new(),
            distanceM: None,
            angleDeg: None,
            totalAngleDeg: 360.0,
            radiusM: None,
            radius: None,
            radius1: 0.0,
            radius2: 0.0,
            radiusStartM: 0.1,
            radiusEndM: 0.05,
            pipeRadiusM: 0.02,
            pitchM: 0.2,
            offsetM: 0.0,
            thicknessM: -0.005,
            toleranceM: 1e-4,
            scale: 1.0,
            sizeRatio: 1.5,
            heightM: 0.2,
            taperDeg: 0.0,
            draftDeg: 5.0,
            count: 3,
            sides: 6,
            degree: 1,
            targetRatio: 0.5,
            iterations: 3,
            kind: String::new(),
            mode: String::new(),
            extrudeType: String::new(),
            extractMode: String::new(),
            primitive: String::new(),
            shape: String::new(),
            axis: String::new(),
            name: String::new(),
            role: String::new(),
            path: String::new(),
            label: String::new(),
            stlSigHex: String::new(),
            clampLimit: true,
            bothSides: false,
            keepBoth: false,
            keepOriginal: true,
            keepTool: false,
            keepTargetBody: false,
            keepLongest: false,
            subtractModel: true,
            allBodies: false,
            addAsNewBody: true,
            copy: false,
            intoSolid: true,
            extendedOffset: true,
            checkSelfInt: true,
            roundCorners: true,
            expandTangentChain: false,
            fromSessionCurves: false,
            buildFace: false,
            closed: false,
            entities: Vec::new(),
            profileA: Vec::new(),
            profileB: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CadRpcRequestSpec {
    pub kind: CadRpcKindSpec,
    pub opCode: CadOpCodeSpec,
    pub livePhase: LivePhaseSpec,
    pub cacheDir: String,
    pub chainHash: String,
    pub paths: Vec<String>,
    pub importOpts: Option<CadImportOptsSpec>,
    pub params: Option<CadOpParamsSpec>,
}

#[derive(Debug, Clone)]
pub struct CadBodyMeta {
    pub bodyId: u32,
    pub name: String,
    pub role: String,
    pub isSolid: bool,
    pub faceCount: u32,
    pub edgeCount: u32,
    pub openEdgeCount: u32,
    pub volumeM3: f64,
    pub areaM2: f64,
    pub firstFaceId: u32,
    pub lastFaceId: u32,
}

#[derive(Debug, Clone)]
pub struct CadCurveMeta {
    pub curveId: u32,
    pub groupId: u32,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct CadHandleFrame {
    pub isEdge: bool,
    pub anchor: [f64; 3],
    pub normal: [f64; 3],
    pub bisector: [f64; 3],
    pub isConcave: bool,
    pub outerAngleDeg: f64,
    pub surfaceKind: String,
    pub radiusM: f64,
    pub tangentChainEdgeIds: Vec<u32>,
    pub tangentChainMidpoints: Vec<[f64; 3]>,
}

#[derive(Debug, Clone)]
pub struct CadInterferencePair {
    pub bodyA: u32,
    pub bodyB: u32,
    pub relationship: i32,
    pub distanceM: f64,
    pub overlapVolumeM3: f64,
}

#[derive(Debug, Clone)]
pub struct CadProbeMeta {
    pub format: String,
    pub isStl: bool,
    pub fileCount: usize,
    pub fileSizeBytes: u64,
    pub isAscii: bool,
    pub isMultiSolid: bool,
    pub watertight: bool,
    pub triCount: u32,
    pub vertexCount: u32,
    pub openEdges: u32,
    pub nonManifoldEdges: u32,
    pub connectedShells: u32,
    pub hasBbox: bool,
    pub bboxMin: [f32; 3],
    pub bboxMax: [f32; 3],
    pub detectedUnit: String,
    pub suggestedUnit: String,
    pub suggestedScale: f64,
    pub solidNames: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CadRpcMeta {
    pub note: String,
    pub isSolid: bool,
    pub faceCount: usize,
    pub edgeCount: usize,
    pub openEdgeCount: usize,
    pub solidCount: usize,
    pub voidCount: usize,
    pub volumeM3: f64,
    pub areaM2: f64,
    pub centroid: [f64; 3],
    pub bboxMin: [f64; 3],
    pub bboxMax: [f64; 3],
    pub curveCount: usize,
    pub curvesClosed: bool,
    pub canUndo: bool,
    pub canRedo: bool,
    pub clampedLimit: bool,
    pub clampedValue: Option<f64>,
    pub interfering: bool,
    pub overlapVolumeM3: f64,
    pub interferencePairs: Vec<CadInterferencePair>,
    pub exactDistanceM: Option<f64>,
    pub sectionCurveCount: usize,
    pub offsetCurveCount: usize,
    pub filletCurveCount: usize,
    pub filletedCorners: usize,
    pub boolean2dFaces: usize,
    pub createdSurfaceBodyId: Option<u32>,
    pub polylines2d: Vec<Vec<[f64; 2]>>,
    pub intersectionPoints2d: Vec<[f64; 2]>,
    pub topoAdded: u32,
    pub topoRemoved: u32,
    pub topoChanged: u32,
    pub stlOpenEdges: u32,
    pub stlNonManifoldEdges: u32,
    pub stlShellCount: u32,
    pub stlTriCount: u32,
    pub bodies: Vec<CadBodyMeta>,
    pub curves: Vec<CadCurveMeta>,
    pub handleFrame: Option<CadHandleFrame>,
}

#[derive(Debug, Clone)]
pub struct CadRpcReply {
    pub ok: bool,
    pub httpStatus: u16,
    pub errorMsg: String,
    pub chainHash: String,
    pub sourceHash: String,
    pub stlInfo: String,
    pub patchNames: Vec<String>,
    pub meta: CadRpcMeta,
    pub probe: Option<CadProbeMeta>,
    pub cadmBytes: Vec<u8>,
}

fn buildSketchEntities<'a>(
    fbb: &mut flatbuffers::FlatBufferBuilder<'a>,
    list: &[SketchEntityInput],
) -> Option<flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::SketchEntitySpec<'a>>>>> {
    if list.is_empty() {
        return None;
    }
    let mut offsets = Vec::with_capacity(list.len());
    for e in list {
        let kind = fbb.create_string(&e.kind);
        let pts = if e.points.is_empty() {
            None
        } else {
            let v: Vec<fb::Vec2d> = e.points.iter().map(|p| fb::Vec2d::new(p[0], p[1])).collect();
            Some(fbb.create_vector(&v))
        };
        let off = fb::SketchEntitySpec::create(
            fbb,
            &fb::SketchEntitySpecArgs {
                kind: Some(kind),
                x0: e.x0,
                y0: e.y0,
                x1: e.x1,
                y1: e.y1,
                cx: e.cx,
                cy: e.cy,
                width: e.width,
                height: e.height,
                radius: e.radius,
                radius1: e.radius1,
                radius2: e.radius2,
                startDeg: e.startDeg,
                endDeg: e.endDeg,
                sides: e.sides,
                degree: e.degree,
                closed: e.closed,
                points: pts,
            },
        );
        offsets.push(off);
    }
    Some(fbb.create_vector(&offsets))
}

fn optVec3(v: Option<[f64; 3]>) -> (Option<fb::Vec3d>, bool) {
    match v {
        Some(a) => (Some(fb::Vec3d::new(a[0], a[1], a[2])), true),
        None => (None, false),
    }
}

fn optStr<'a>(fbb: &mut flatbuffers::FlatBufferBuilder<'a>, s: &str) -> Option<flatbuffers::WIPOffset<&'a str>> {
    if s.is_empty() {
        None
    } else {
        Some(fbb.create_string(s))
    }
}

pub fn encodeCadRpcRequest(req: &CadRpcRequestSpec) -> Vec<u8> {
    let mut fbb = flatbuffers::FlatBufferBuilder::with_capacity(512);
    let cacheDir = optStr(&mut fbb, &req.cacheDir);
    let chainHash = optStr(&mut fbb, &req.chainHash);
    let paths = if req.paths.is_empty() {
        None
    } else {
        let strs: Vec<_> = req.paths.iter().map(|s| fbb.create_string(s)).collect();
        Some(fbb.create_vector(&strs))
    };
    let importOpts = req.importOpts.as_ref().map(|o| {
        let unitMode = optStr(&mut fbb, &o.unitMode);
        let originMode = optStr(&mut fbb, &o.originMode);
        let importMode = optStr(&mut fbb, &o.importMode);
        fb::ImportOpts::create(
            &mut fbb,
            &fb::ImportOptsArgs {
                unitMode,
                scale: o.scale,
                tessAngleDeg: o.tessAngleDeg,
                featureAngleDeg: o.featureAngleDeg,
                keepStlSolids: o.keepStlSolids,
                originMode,
                importMode,
                clearCache: o.clearCache,
            },
        )
    });
    let params = req.params.as_ref().map(|p| {
        let faceIds = (!p.faceIds.is_empty()).then(|| fbb.create_vector(&p.faceIds));
        let openFaceIds = (!p.openFaceIds.is_empty()).then(|| fbb.create_vector(&p.openFaceIds));
        let capFaceIds = (!p.capFaceIds.is_empty()).then(|| fbb.create_vector(&p.capFaceIds));
        let edgeIds = (!p.edgeIds.is_empty()).then(|| fbb.create_vector(&p.edgeIds));
        let edgeMidpoints = if p.edgeMidpoints.is_empty() {
            None
        } else {
            let v: Vec<fb::Vec3d> = p.edgeMidpoints.iter().map(|a| fb::Vec3d::new(a[0], a[1], a[2])).collect();
            Some(fbb.create_vector(&v))
        };
        let points = if p.points.is_empty() {
            None
        } else {
            let v: Vec<fb::Vec3d> = p.points.iter().map(|a| fb::Vec3d::new(a[0], a[1], a[2])).collect();
            Some(fbb.create_vector(&v))
        };
        let kind = optStr(&mut fbb, &p.kind);
        let mode = optStr(&mut fbb, &p.mode);
        let extrudeType = optStr(&mut fbb, &p.extrudeType);
        let extractMode = optStr(&mut fbb, &p.extractMode);
        let primitive = optStr(&mut fbb, &p.primitive);
        let shape = optStr(&mut fbb, &p.shape);
        let axis = optStr(&mut fbb, &p.axis);
        let name = optStr(&mut fbb, &p.name);
        let role = optStr(&mut fbb, &p.role);
        let path = optStr(&mut fbb, &p.path);
        let label = optStr(&mut fbb, &p.label);
        let stlSigHex = optStr(&mut fbb, &p.stlSigHex);
        let entities = buildSketchEntities(&mut fbb, &p.entities);
        let profileA = buildSketchEntities(&mut fbb, &p.profileA);
        let profileB = buildSketchEntities(&mut fbb, &p.profileB);
        let (origin, hasOrigin) = optVec3(p.origin);
        let (normal, hasNormal) = optVec3(p.normal);
        let (xAxis, hasXAxis) = optVec3(p.xAxis);
        let (direction, hasDirection) = optVec3(p.direction);
        let (translate, hasTranslate) = optVec3(p.translate);
        let (axisOrigin, hasAxisOrigin) = optVec3(p.axisOrigin);
        let (axisDir, hasAxisDir) = optVec3(p.axisDir);
        let (dims, hasDims) = optVec3(p.dims);
        let padding = (!p.padding.is_empty()).then(|| fbb.create_vector(&p.padding));
        let (centerOffset, hasCenterOffset) = optVec3(p.centerOffset);
        let (axisVec, hasAxisVec) = optVec3(p.axisVec);
        let (scaleVec, hasScaleVec) = optVec3(p.scaleVec);
        let (point, hasPoint) = optVec3(p.point);
        let (pickPoint, hasPickPoint) = optVec3(p.pickPoint);
        let (edgeMidpoint, hasEdgeMidpoint) = optVec3(p.edgeMidpoint);

        fb::CadOpParams::create(
            &mut fbb,
            &fb::CadOpParamsArgs {
                bodyId: p.bodyId,
                targetBodyId: p.targetBodyId,
                toolBodyId: p.toolBodyId,
                hostBodyId: p.hostBodyId,
                bodyA: p.bodyA,
                bodyB: p.bodyB,
                faceId: p.faceId,
                groupId: p.groupId,
                faceIds,
                openFaceIds,
                capFaceIds,
                edgeIds,
                origin: origin.as_ref(),
                hasOrigin,
                normal: normal.as_ref(),
                hasNormal,
                xAxis: xAxis.as_ref(),
                hasXAxis,
                direction: direction.as_ref(),
                hasDirection,
                translate: translate.as_ref(),
                hasTranslate,
                axisOrigin: axisOrigin.as_ref(),
                hasAxisOrigin,
                axisDir: axisDir.as_ref(),
                hasAxisDir,
                dims: dims.as_ref(),
                hasDims,
                padding,
                centerOffset: centerOffset.as_ref(),
                hasCenterOffset,
                axisVec: axisVec.as_ref(),
                hasAxisVec,
                scaleVec: scaleVec.as_ref(),
                hasScaleVec,
                point: point.as_ref(),
                hasPoint,
                pickPoint: pickPoint.as_ref(),
                hasPickPoint,
                edgeMidpoint: edgeMidpoint.as_ref(),
                hasEdgeMidpoint,
                edgeMidpoints,
                points,
                distanceM: p.distanceM.unwrap_or(0.0),
                hasDistanceM: p.distanceM.is_some(),
                angleDeg: p.angleDeg.unwrap_or(0.0),
                hasAngleDeg: p.angleDeg.is_some(),
                totalAngleDeg: p.totalAngleDeg,
                radiusM: p.radiusM.unwrap_or(0.0),
                hasRadiusM: p.radiusM.is_some(),
                radius: p.radius.unwrap_or(0.0),
                hasRadius: p.radius.is_some(),
                radius1: p.radius1,
                radius2: p.radius2,
                radiusStartM: p.radiusStartM,
                radiusEndM: p.radiusEndM,
                pipeRadiusM: p.pipeRadiusM,
                pitchM: p.pitchM,
                offsetM: p.offsetM,
                thicknessM: p.thicknessM,
                toleranceM: p.toleranceM,
                scale: p.scale,
                sizeRatio: p.sizeRatio,
                heightM: p.heightM,
                taperDeg: p.taperDeg,
                draftDeg: p.draftDeg,
                count: p.count,
                sides: p.sides,
                degree: p.degree,
            targetRatio: p.targetRatio,
            iterations: p.iterations,
                kind,
                mode,
                extrudeType,
                extractMode,
                primitive,
                shape,
                axis,
                name,
                role,
                path,
                label,
            stlSigHex,
                clampLimit: p.clampLimit,
                bothSides: p.bothSides,
                keepBoth: p.keepBoth,
                keepOriginal: p.keepOriginal,
                keepTool: p.keepTool,
                keepTargetBody: p.keepTargetBody,
                keepLongest: p.keepLongest,
                subtractModel: p.subtractModel,
                allBodies: p.allBodies,
                addAsNewBody: p.addAsNewBody,
                copy: p.copy,
                intoSolid: p.intoSolid,
                extendedOffset: p.extendedOffset,
                checkSelfInt: p.checkSelfInt,
                roundCorners: p.roundCorners,
                expandTangentChain: p.expandTangentChain,
                fromSessionCurves: p.fromSessionCurves,
                buildFace: p.buildFace,
                closed: p.closed,
                entities,
                profileA,
                profileB,
            },
        )
    });

    let kind = match req.kind {
        CadRpcKindSpec::Op => fb::CadRpcKind::Op,
        CadRpcKindSpec::LiveOp => fb::CadRpcKind::LiveOp,
        CadRpcKindSpec::LoadCache => fb::CadRpcKind::LoadCache,
        CadRpcKindSpec::Probe => fb::CadRpcKind::Probe,
        CadRpcKindSpec::Import => fb::CadRpcKind::Import,
    };

    let root = fb::CadRpcRequest::create(
        &mut fbb,
        &fb::CadRpcRequestArgs {
            kind,
            opCode: req.opCode.toFb(),
            livePhase: req.livePhase.toFb(),
            cacheDir,
            chainHash,
            paths,
            importOpts,
            params,
        },
    );
    fbb.finish(root, None);
    fbb.finished_data().to_vec()
}

fn readVec3(v: Option<&fb::Vec3d>) -> [f64; 3] {
    v.map(|p| [p.x(), p.y(), p.z()]).unwrap_or([0.0; 3])
}

pub fn decodeCadRpcResponse(bytes: &[u8]) -> Result<CadRpcReply, String> {
    let resp = flatbuffers::root::<fb::CadRpcResponse>(bytes)
        .map_err(|e| format!("FlatBuffers CadRpcResponse verify error: {e}"))?;

    let bodies = resp
        .bodies()
        .map(|vec| {
            vec.iter()
                .map(|b| CadBodyMeta {
                    bodyId: b.bodyId(),
                    name: b.name().unwrap_or_default().to_string(),
                    role: b.role().unwrap_or("solid").to_string(),
                    isSolid: b.isSolid(),
                    faceCount: b.faceCount(),
                    edgeCount: b.edgeCount(),
                    openEdgeCount: b.openEdgeCount(),
                    volumeM3: b.volumeM3(),
                    areaM2: b.areaM2(),
                    firstFaceId: b.firstFaceId(),
                    lastFaceId: b.lastFaceId(),
                })
                .collect()
        })
        .unwrap_or_default();

    let curves = resp
        .curves()
        .map(|vec| {
            vec.iter()
                .map(|c| CadCurveMeta {
                    curveId: c.curveId(),
                    groupId: c.groupId(),
                    label: c.label().unwrap_or_default().to_string(),
                })
                .collect()
        })
        .unwrap_or_default();

    let handleFrame = resp.handleFrame().map(|hf| CadHandleFrame {
        isEdge: hf.isEdge(),
        anchor: readVec3(hf.anchor()),
        normal: readVec3(hf.normal()),
        bisector: readVec3(hf.bisector()),
        isConcave: hf.isConcave(),
        outerAngleDeg: hf.outerAngleDeg(),
        surfaceKind: hf.surfaceKind().unwrap_or("plane").to_string(),
        radiusM: hf.radiusM(),
        tangentChainEdgeIds: hf
            .tangentChainEdgeIds()
            .map(|v| v.iter().collect())
            .unwrap_or_default(),
        tangentChainMidpoints: hf
            .tangentChainMidpoints()
            .map(|v| v.iter().map(|p| [p.x(), p.y(), p.z()]).collect())
            .unwrap_or_default(),
    });

    let interferencePairs = resp
        .interferencePairs()
        .map(|vec| {
            vec.iter()
                .map(|p| CadInterferencePair {
                    bodyA: p.bodyA(),
                    bodyB: p.bodyB(),
                    relationship: p.relationship(),
                    distanceM: p.distanceM(),
                    overlapVolumeM3: p.overlapVolumeM3(),
                })
                .collect()
        })
        .unwrap_or_default();

    let polylines2d = resp
        .polylines2d()
        .map(|vec| {
            vec.iter()
                .map(|pl| {
                    pl.points()
                        .map(|pts| pts.iter().map(|p| [p.x(), p.y()]).collect())
                        .unwrap_or_default()
                })
                .collect()
        })
        .unwrap_or_default();

    let intersectionPoints2d = resp
        .intersectionPoints2d()
        .map(|vec| vec.iter().map(|p| [p.x(), p.y()]).collect())
        .unwrap_or_default();

    let probe = resp.probe().map(|pr| {
        let bmin = readVec3(pr.bboxMin());
        let bmax = readVec3(pr.bboxMax());
        CadProbeMeta {
            format: pr.format().unwrap_or_default().to_string(),
            isStl: pr.isStl(),
            fileCount: pr.fileCount() as usize,
            fileSizeBytes: pr.fileSizeBytes(),
            isAscii: pr.isAscii(),
            isMultiSolid: pr.isMultiSolid(),
            watertight: pr.watertight(),
            triCount: pr.triCount(),
            vertexCount: pr.vertexCount(),
            openEdges: pr.openEdges(),
            nonManifoldEdges: pr.nonManifoldEdges(),
            connectedShells: pr.connectedShells(),
            hasBbox: pr.hasBbox(),
            bboxMin: [bmin[0] as f32, bmin[1] as f32, bmin[2] as f32],
            bboxMax: [bmax[0] as f32, bmax[1] as f32, bmax[2] as f32],
            detectedUnit: pr.detectedUnit().unwrap_or_default().to_string(),
            suggestedUnit: pr.suggestedUnit().unwrap_or_default().to_string(),
            suggestedScale: pr.suggestedScale(),
            solidNames: pr
                .solidNames()
                .map(|v| v.iter().map(str::to_string).collect())
                .unwrap_or_default(),
        }
    });

    let patchNames = resp
        .patchNames()
        .map(|v| v.iter().map(str::to_string).collect())
        .unwrap_or_default();

    let cadmBytes = resp
        .cadmBytes()
        .map(|v| v.bytes().to_vec())
        .unwrap_or_default();

    let createdSurf = resp.createdSurfaceBodyId();

    Ok(CadRpcReply {
        ok: resp.ok(),
        httpStatus: resp.httpStatus(),
        errorMsg: resp.errorMsg().unwrap_or_default().to_string(),
        chainHash: resp.chainHash().unwrap_or_default().to_string(),
        sourceHash: resp.sourceHash().unwrap_or_default().to_string(),
        stlInfo: resp.stlInfo().unwrap_or_default().to_string(),
        patchNames,
        meta: CadRpcMeta {
            note: resp.note().unwrap_or_default().to_string(),
            isSolid: resp.isSolid(),
            faceCount: resp.faceCount() as usize,
            edgeCount: resp.edgeCount() as usize,
            openEdgeCount: resp.openEdgeCount() as usize,
            solidCount: resp.solidCount() as usize,
            voidCount: resp.voidCount() as usize,
            volumeM3: resp.volumeM3(),
            areaM2: resp.areaM2(),
            centroid: readVec3(resp.centroid()),
            bboxMin: readVec3(resp.bboxMin()),
            bboxMax: readVec3(resp.bboxMax()),
            curveCount: resp.curveCount() as usize,
            curvesClosed: resp.curvesClosed(),
            canUndo: resp.canUndo(),
            canRedo: resp.canRedo(),
            clampedLimit: resp.clampedLimit(),
            clampedValue: resp.hasClampedValue().then(|| resp.clampedValue()),
            interfering: resp.interfering(),
            overlapVolumeM3: resp.overlapVolumeM3(),
            interferencePairs,
            exactDistanceM: resp.hasExactDistance().then(|| resp.exactDistanceM()),
            sectionCurveCount: resp.sectionCurveCount() as usize,
            offsetCurveCount: resp.offsetCurveCount() as usize,
            filletCurveCount: resp.filletCurveCount() as usize,
            filletedCorners: resp.filletedCorners() as usize,
            boolean2dFaces: resp.boolean2dFaces() as usize,
            createdSurfaceBodyId: (createdSurf != 0).then_some(createdSurf),
            stlOpenEdges: resp.stlOpenEdges(),
            stlNonManifoldEdges: resp.stlNonManifoldEdges(),
            stlShellCount: resp.stlShellCount(),
            stlTriCount: resp.stlTriCount(),
            polylines2d,
            intersectionPoints2d,
            topoAdded: resp.topoAdded(),
            topoRemoved: resp.topoRemoved(),
            topoChanged: resp.topoChanged(),
            bodies,
            curves,
            handleFrame,
        },
        probe,
        cadmBytes,
    })
}
