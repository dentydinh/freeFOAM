

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;


#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PatchRole {
    Wall,
    Inlet,
    Outlet,
    Symmetry,
    Interface,
    FluidBody,
    SolidBody,
    RefinementZone,
}

impl PatchRole {
    pub const ALL: [Self; 8] = [
        Self::Wall,
        Self::Inlet,
        Self::Outlet,
        Self::Symmetry,
        Self::Interface,
        Self::FluidBody,
        Self::SolidBody,
        Self::RefinementZone,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Wall => "Wall",
            Self::Inlet => "Velocity / Pressure Inlet",
            Self::Outlet => "Pressure Outlet",
            Self::Symmetry => "Symmetry",
            Self::Interface => "AMI / Interface",
            Self::FluidBody => "Fluid Domain",
            Self::SolidBody => "Solid / Obstacle",
            Self::RefinementZone => "Refinement Zone (BoI)",
        }
    }

    pub fn defaultRgba(self) -> [u8; 4] {
        match self {
            Self::Wall => [146, 160, 178, 255],
            Self::Inlet => [56, 152, 236, 255],
            Self::Outlet => [232, 92, 74, 255],
            Self::Symmetry => [164, 126, 214, 255],
            Self::Interface => [230, 179, 54, 255],
            Self::FluidBody => [78, 174, 186, 255],
            Self::SolidBody => [212, 148, 76, 255],
            Self::RefinementZone => [94, 198, 134, 255],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum InletMode {
    #[default]
    VelocityNormal,
    VelocityVector,
    PressureInlet,
}

impl InletMode {
    pub const ALL: [Self; 3] = [
        Self::VelocityNormal,
        Self::VelocityVector,
        Self::PressureInlet,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::VelocityNormal => "Velocity (Normal)",
            Self::VelocityVector => "Velocity (Vector)",
            Self::PressureInlet => "Total Pressure",
        }
    }

    pub fn shortLabel(self) -> &'static str {
        match self {
            Self::VelocityNormal => "Normal",
            Self::VelocityVector => "Vec",
            Self::PressureInlet => "P-In",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::VelocityNormal => Self::VelocityVector,
            Self::VelocityVector => Self::PressureInlet,
            Self::PressureInlet => Self::VelocityNormal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WallMode {
    #[default]
    NoSlip,
    Slip,
}

impl WallMode {
    pub const ALL: [Self; 2] = [Self::NoSlip, Self::Slip];

    pub fn label(self) -> &'static str {
        match self {
            Self::NoSlip => "No-Slip",
            Self::Slip => "Slip",
        }
    }

}

fn defaultBcSpeed() -> f64 {
    10.0
}

fn defaultBcVec() -> [f64; 3] {
    [10.0, 0.0, 0.0]
}

fn defaultBcTemp() -> f64 {
    300.0
}

fn defaultBcTi() -> f64 {
    0.05
}

fn defaultBcDh() -> f64 {
    0.4
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchBc {
    #[serde(default)]
    pub inletMode: InletMode,
    #[serde(default = "defaultBcSpeed")]
    pub speed: f64,
    #[serde(default = "defaultBcVec")]
    pub velocityVec: [f64; 3],
    #[serde(default)]
    pub pressure: f64,
    #[serde(default = "defaultBcTemp")]
    pub temperature: f64,
    #[serde(default = "defaultBcTi")]
    pub turbIntensity: f64,
    #[serde(default = "defaultBcDh")]
    pub hydraulicDiameter: f64,
    #[serde(default)]
    pub wallMode: WallMode,
}

impl Default for PatchBc {
    fn default() -> Self {
        Self {
            inletMode: InletMode::VelocityNormal,
            speed: defaultBcSpeed(),
            velocityVec: defaultBcVec(),
            pressure: 0.0,
            temperature: defaultBcTemp(),
            turbIntensity: defaultBcTi(),
            hydraulicDiameter: defaultBcDh(),
            wallMode: WallMode::NoSlip,
        }
    }
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatchInfo {

    pub faceId: u32,

    #[serde(default)]
    pub bodyId: u32,
    pub name: String,
    pub role: PatchRole,
    pub color: [u8; 4],

    pub visible: bool,

    #[serde(default)]
    pub suppressed: bool,


    #[serde(default)]
    pub isNamedPatch: bool,
    pub triCount: usize,
    pub areaM2: f64,
    #[serde(default)]
    pub bc: PatchBc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryOp {
    pub id: u32,
    pub opKind: String,
    pub label: String,
    pub summary: String,
    pub suppressed: bool,
    pub chainHash: String,
    pub snapshotName: String,
    pub paramsFbs: Vec<u8>,
    pub parentGroupId: Option<u32>,
    pub isGroup: bool,
    pub expanded: bool,
}


#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SectionPlaneSpec {
    pub enabled: bool,
    pub normal: [f32; 3],
    pub offset: f32,
    pub flip: bool,
}

impl Default for SectionPlaneSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            normal: [0.0, 0.0, 1.0],
            offset: 0.0,
            flip: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CadCommand {
    ImportFile { path: String },
    CreateEnclosure { padding: [f64; 6], shape: String },
    BooleanSubtract { targetBody: String, toolBodies: Vec<String> },
    ExtractFluidVolume { seedPoint: [f64; 3], capFaces: Vec<u32> },
    SplitFaceByPlane { faceId: u32, origin: [f64; 3], normal: [f64; 3] },
    HealGeometry { tolerance: f64 },
    RequestCrinkleSlice { plane: SectionPlaneSpec },
    RequestMeshQuality { metric: String },
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ComputeCommand {
    OpenPty { cwd: String, cols: u16, rows: u16 },
    StartJob { solver: String, caseDir: String, nProcs: usize },
    StopJob { jobId: String },
    GenerateMesh { caseDir: String, baseSize: f64, threads: usize },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResidualEntryDto {
    pub field: String,
    pub initial: f64,
    pub finalVal: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActiveProcessRankDto {
    pub pid: u32,
    pub rankIdx: u32,
    pub cpuPct: f64,
    pub ramMb: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActiveProcessDto {
    pub pid: u32,
    pub pgid: u32,
    pub source: String,
    pub name: String,
    pub command: String,
    pub cpuPct: f64,
    pub ramMb: f64,
    pub elapsed: String,
    pub ranks: u32,
    pub childRanks: Vec<ActiveProcessRankDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TelemetrySample {
    pub iteration: f64,
    pub p: f64,
    pub ux: f64,
    pub uy: f64,
    pub uz: f64,
    pub k: f64,
    pub omega: f64,
    pub energy: f64,
    pub residuals: Vec<ResidualEntryDto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ConnectionMode {
    #[default]
    Local,
    RemoteSsh,
    RemoteLan,
}

impl ConnectionMode {
    pub const ALL: [Self; 3] = [Self::Local, Self::RemoteSsh, Self::RemoteLan];

    pub fn label(self) -> &'static str {
        match self {
            Self::Local => "Local (127.0.0.1)",
            Self::RemoteSsh => "Remote SSH (user@IP)",
            Self::RemoteLan => "Remote LAN (IP)",
        }
    }

    pub fn isRemote(self) -> bool {
        !matches!(self, Self::Local)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MeshPatchStats {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub patchType: String,
    #[serde(default)]
    pub nFaces: u64,
    #[serde(default)]
    pub areaM2: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EngineMeshStats {
    #[serde(default)]
    pub loaded: bool,
    #[serde(default)]
    pub decomposed: bool,
    #[serde(default)]
    pub processorCount: i32,
    #[serde(default)]
    pub numCells: u64,
    #[serde(default)]
    pub numPoints: u64,
    #[serde(default)]
    pub numFaces: u64,
    #[serde(default)]
    pub format: String,
    #[serde(default)]
    pub patches: Vec<String>,
    #[serde(default)]
    pub patchDetails: Vec<MeshPatchStats>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EngineQualityStats {
    #[serde(default)]
    pub metric: String,
    #[serde(default)]
    pub min: f64,
    #[serde(default)]
    pub max: f64,
    #[serde(default)]
    pub avg: f64,
    #[serde(default)]
    pub badCells: u64,
    #[serde(default)]
    pub totalCells: u64,
    #[serde(default)]
    pub histogram: Vec<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerStatus {
    pub cadServerUrl: String,
    pub cadConnected: bool,
    pub computeServerUrl: String,
    pub computeConnected: bool,
    pub activeEtag: Option<String>,
    #[serde(default)]
    pub vtkEnabled: bool,
    #[serde(default)]
    pub vtkParallel: bool,
    #[serde(default)]
    pub smpThreads: usize,
    #[serde(default)]
    pub maxThreads: usize,
    #[serde(default)]
    pub hasEngineMesh: bool,
    #[serde(default)]
    pub engineMeshCells: u64,
}

impl Default for ServerStatus {
    fn default() -> Self {
        Self {
            cadServerUrl: "http://127.0.0.1:12346".into(),
            cadConnected: false,
            computeServerUrl: "http://127.0.0.1:12345".into(),
            computeConnected: false,
            activeEtag: None,
            vtkEnabled: false,
            vtkParallel: false,
            smpThreads: 0,
            maxThreads: 0,
            hasEngineMesh: false,
            engineMeshCells: 0,
        }
    }
}

fn defaultTrueRpc() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BcParamValue {
    Bool(bool),
    Scalar(f64),
    Vector3([f64; 3]),
    Text(String),
}

impl BcParamValue {
    pub fn asF64(&self) -> Option<f64> {
        match self {
            Self::Scalar(v) => Some(*v),
            _ => None,
        }
    }

    pub fn asVec3(&self) -> Option<[f64; 3]> {
        match self {
            Self::Vector3(v) => Some(*v),
            _ => None,
        }
    }

    pub fn asStr(&self) -> Option<&str> {
        match self {
            Self::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn asBool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldBcConfig {
    pub bcType: String,
    #[serde(default)]
    pub params: BTreeMap<String, BcParamValue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FaceSignature {
    pub areaM2: f64,
    pub centroid: [f32; 3],
    pub normal: [f32; 3],
    pub persistentTag: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NamedPatchGroup {
    pub id: u32,
    pub name: String,
    pub roleId: String,
    pub faceIds: Vec<u32>,
    #[serde(default)]
    pub faceSignatures: Vec<FaceSignature>,
    pub color: [u8; 4],
    #[serde(default = "defaultTrueRpc")]
    pub visible: bool,
    #[serde(default)]
    pub suppressed: bool,
    #[serde(default)]
    pub fieldBcs: BTreeMap<String, FieldBcConfig>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpenFoamFlavor {
    #[default]
    OpenFoamCom,
    OpenFoamOrg,
}

impl OpenFoamFlavor {
    pub fn label(self) -> &'static str {
        match self {
            Self::OpenFoamCom => "OpenFOAM.com (v20xx-v24xx)",
            Self::OpenFoamOrg => "OpenFOAM.org (OF10+)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenFoamInstall {
    pub id: String,
    pub label: String,
    pub flavor: OpenFoamFlavor,
    #[serde(default)]
    pub bashrc: String,
}

impl OpenFoamInstall {
    pub fn standardCatalog() -> Vec<Self> {
        vec![
            Self {
                id: "openfoam2412".into(),
                label: "OpenFOAM v2412 (.com)".into(),
                flavor: OpenFoamFlavor::OpenFoamCom,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam2406".into(),
                label: "OpenFOAM v2406 (.com)".into(),
                flavor: OpenFoamFlavor::OpenFoamCom,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam2312".into(),
                label: "OpenFOAM v2312 (.com)".into(),
                flavor: OpenFoamFlavor::OpenFoamCom,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam2306".into(),
                label: "OpenFOAM v2306 (.com)".into(),
                flavor: OpenFoamFlavor::OpenFoamCom,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam2212".into(),
                label: "OpenFOAM v2212 (.com)".into(),
                flavor: OpenFoamFlavor::OpenFoamCom,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam12".into(),
                label: "OpenFOAM 12 (.org)".into(),
                flavor: OpenFoamFlavor::OpenFoamOrg,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam11".into(),
                label: "OpenFOAM 11 (.org)".into(),
                flavor: OpenFoamFlavor::OpenFoamOrg,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam10".into(),
                label: "OpenFOAM 10 (.org)".into(),
                flavor: OpenFoamFlavor::OpenFoamOrg,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam9".into(),
                label: "OpenFOAM 9 (.org)".into(),
                flavor: OpenFoamFlavor::OpenFoamOrg,
                bashrc: String::new(),
            },
            Self {
                id: "openfoam8".into(),
                label: "OpenFOAM 8 (.org)".into(),
                flavor: OpenFoamFlavor::OpenFoamOrg,
                bashrc: String::new(),
            },
        ]
    }


}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenFoamCapabilities {
    #[serde(default)]
    pub symSolvers: Vec<String>,
    #[serde(default)]
    pub asymSolvers: Vec<String>,
    #[serde(default)]
    pub symPreconditioners: Vec<String>,
    #[serde(default)]
    pub asymPreconditioners: Vec<String>,
    #[serde(default)]
    pub symSmoothers: Vec<String>,
    #[serde(default)]
    pub asymSmoothers: Vec<String>,
    #[serde(default)]
    pub ddtClasses: Vec<String>,
    #[serde(default)]
    pub gradClasses: Vec<String>,
    #[serde(default)]
    pub snGradClasses: Vec<String>,
    #[serde(default)]
    pub wallDistMethods: Vec<String>,
    #[serde(default)]
    pub decomposeMethods: Vec<String>,
}

impl OpenFoamCapabilities {
    pub fn isEmpty(&self) -> bool {
        self.symSolvers.is_empty()
            && self.asymSolvers.is_empty()
            && self.symPreconditioners.is_empty()
            && self.asymPreconditioners.is_empty()
            && self.symSmoothers.is_empty()
            && self.asymSmoothers.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FvOptionSpec {
    pub id: String,
    pub kind: String,
    #[serde(default = "defaultTrueRpc")]
    pub active: bool,
    #[serde(default)]
    pub params: BTreeMap<String, BcParamValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FunctionObjectSpec {
    pub id: String,
    pub kind: String,
    #[serde(default = "defaultTrueRpc")]
    pub active: bool,
    #[serde(default)]
    pub params: BTreeMap<String, BcParamValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FvSchemesConfig {
    pub ddtDefault: String,
    pub gradDefault: String,
    #[serde(default)]
    pub gradOverrides: BTreeMap<String, String>,
    pub divDefault: String,
    #[serde(default)]
    pub divSchemes: BTreeMap<String, String>,
    pub laplacianDefault: String,
    pub interpolationDefault: String,
    pub snGradDefault: String,
}

impl Default for FvSchemesConfig {
    fn default() -> Self {
        let mut divSchemes = BTreeMap::new();
        divSchemes.insert("div(phi,U)".into(), "bounded Gauss linearUpwind grad(U)".into());
        divSchemes.insert("div(phi,k)".into(), "bounded Gauss limitedLinear 1".into());
        divSchemes.insert("div(phi,omega)".into(), "bounded Gauss limitedLinear 1".into());
        divSchemes.insert("div(phi,epsilon)".into(), "bounded Gauss limitedLinear 1".into());
        divSchemes.insert("div(phi,nuTilda)".into(), "bounded Gauss limitedLinear 1".into());
        divSchemes.insert("div(phi,T)".into(), "bounded Gauss limitedLinear 1".into());
        divSchemes.insert("div(phi,h)".into(), "bounded Gauss limitedLinear 1".into());
        divSchemes.insert("div(phi,e)".into(), "bounded Gauss limitedLinear 1".into());
        divSchemes.insert("div(phi,K)".into(), "bounded Gauss upwind".into());
        divSchemes.insert("div(phi,alpha)".into(), "Gauss vanLeer".into());
        divSchemes.insert("div(phirb,alpha)".into(), "Gauss linear".into());
        Self {
            ddtDefault: "steadyState".into(),
            gradDefault: "cellLimited Gauss linear 1".into(),
            gradOverrides: BTreeMap::new(),
            divDefault: "none".into(),
            divSchemes,
            laplacianDefault: "Gauss linear limited corrected 0.5".into(),
            interpolationDefault: "linear".into(),
            snGradDefault: "limited 0.5".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinearSolverConfig {
    pub solver: String,
    #[serde(default)]
    pub smoother: String,
    #[serde(default)]
    pub preconditioner: String,
    pub tolerance: f64,
    pub relTol: f64,
    #[serde(default)]
    pub minIter: u32,
    #[serde(default = "defaultMaxIter")]
    pub maxIter: u32,
    #[serde(default)]
    pub nPreSweeps: u32,
    #[serde(default = "defaultTwoU32Val")]
    pub nPostSweeps: u32,
    #[serde(default = "defaultTenU32Val")]
    pub nCellsInCoarsestLevel: u32,
    #[serde(default = "defaultTrueVal")]
    pub cacheAgglomeration: bool,
}

fn defaultMaxIter() -> u32 {
    1000
}

fn defaultTenU32Val() -> u32 {
    10
}

impl LinearSolverConfig {
    pub fn defaultPressure() -> Self {
        Self {
            solver: "GAMG".into(),
            smoother: "GaussSeidel".into(),
            preconditioner: "DIC".into(),
            tolerance: 1e-6,
            relTol: 0.01,
            minIter: 0,
            maxIter: 1000,
            nPreSweeps: 0,
            nPostSweeps: 2,
            nCellsInCoarsestLevel: 10,
            cacheAgglomeration: true,
        }
    }

    pub fn defaultTransport() -> Self {
        Self {
            solver: "smoothSolver".into(),
            smoother: "symGaussSeidel".into(),
            preconditioner: "DILU".into(),
            tolerance: 1e-6,
            relTol: 0.1,
            minIter: 0,
            maxIter: 1000,
            nPreSweeps: 0,
            nPostSweeps: 2,
            nCellsInCoarsestLevel: 10,
            cacheAgglomeration: true,
        }
    }

    pub fn defaultPhi() -> Self {
        Self {
            solver: "GAMG".into(),
            smoother: "DIC".into(),
            preconditioner: "DIC".into(),
            tolerance: 1e-6,
            relTol: 0.01,
            minIter: 0,
            maxIter: 1000,
            nPreSweeps: 0,
            nPostSweeps: 2,
            nCellsInCoarsestLevel: 10,
            cacheAgglomeration: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FvSolutionConfig {
    #[serde(default)]
    pub solvers: BTreeMap<String, LinearSolverConfig>,
    pub consistent: bool,
    pub nOuterCorrectors: u32,
    pub nCorrectors: u32,
    pub momentumPredictor: bool,
    pub turbOnFinalIterOnly: bool,
    pub correctPhi: bool,
    pub pRefCell: u32,
    pub pRefValue: f64,
    pub forcePRef: bool,
    pub nAlphaCorr: u32,
    pub nAlphaSubCycles: u32,
    pub cAlpha: f64,
    pub mulesCorr: bool,
    pub nLimiterIter: u32,
}

impl Default for FvSolutionConfig {
    fn default() -> Self {
        let mut solvers = BTreeMap::new();
        solvers.insert("p".into(), LinearSolverConfig::defaultPressure());
        solvers.insert("p_rgh".into(), LinearSolverConfig::defaultPressure());
        for fid in ["U", "k", "omega", "epsilon", "nuTilda", "T", "h", "e", "alpha.water"] {
            solvers.insert(fid.into(), LinearSolverConfig::defaultTransport());
        }
        solvers.insert("Phi".into(), LinearSolverConfig::defaultPhi());
        Self {
            solvers,
            consistent: true,
            nOuterCorrectors: 1,
            nCorrectors: 2,
            momentumPredictor: true,
            turbOnFinalIterOnly: true,
            correctPhi: false,
            pRefCell: 0,
            pRefValue: 0.0,
            forcePRef: false,
            nAlphaCorr: 2,
            nAlphaSubCycles: 1,
            cAlpha: 1.0,
            mulesCorr: true,
            nLimiterIter: 5,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControlDictConfig {
    pub startFrom: String,
    pub startTime: f64,
    pub stopAt: String,
    pub writeControl: String,
    pub writeFormat: String,
    pub writePrecision: u32,
    pub writeCompression: bool,
    pub timeFormat: String,
    pub timePrecision: u32,
    pub runTimeModifiable: bool,
    pub adjustTimeStep: bool,
    pub maxCo: f64,
    pub maxAlphaCo: f64,
    pub maxDeltaT: f64,
}

impl Default for ControlDictConfig {
    fn default() -> Self {
        Self {
            startFrom: "startTime".into(),
            startTime: 0.0,
            stopAt: "endTime".into(),
            writeControl: "timeStep".into(),
            writeFormat: "ascii".into(),
            writePrecision: 6,
            writeCompression: false,
            timeFormat: "general".into(),
            timePrecision: 6,
            runTimeModifiable: true,
            adjustTimeStep: false,
            maxCo: 0.8,
            maxAlphaCo: 0.5,
            maxDeltaT: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhysicsSetupState {
    pub solverId: String,
    pub turbulenceId: String,
    pub materialId: String,
    pub rheologyId: String,
    pub wallDistMethod: String,
    pub ofFlavor: OpenFoamFlavor,
    #[serde(default)]
    pub ofVersion: String,
    pub operatingPressurePa: f64,
    pub gravity: [f64; 3],
    #[serde(default)]
    pub initialFields: BTreeMap<String, BcParamValue>,
    #[serde(default)]
    pub relaxationFields: BTreeMap<String, f64>,
    #[serde(default)]
    pub relaxationEquations: BTreeMap<String, f64>,
    #[serde(default)]
    pub residualTargets: BTreeMap<String, f64>,
    pub nNonOrthoCorrectors: usize,
    #[serde(default)]
    pub fvOptions: Vec<FvOptionSpec>,
    #[serde(default)]
    pub functionObjects: Vec<FunctionObjectSpec>,
    pub endTime: f64,
    pub deltaT: f64,
    pub writeInterval: f64,
    pub purgeWrite: usize,
    pub nProcs: usize,
    #[serde(default)]
    pub decomposeMethod: DecomposeMethod,
    #[serde(default)]
    pub decomposeDivisions: Option<[u32; 3]>,
    #[serde(default)]
    pub pressureDisplayInPa: bool,
    #[serde(default = "defaultOperatingTempK")]
    pub operatingTempK: f64,
    #[serde(default)]
    pub initMethod: InitMethod,
    #[serde(default = "defaultTrueVal")]
    pub potentialInitUBCs: bool,
    #[serde(default = "defaultTrueVal")]
    pub potentialWritePhi: bool,
    #[serde(default)]
    pub potentialWriteP: bool,
    #[serde(default = "defaultTwoU32Val")]
    pub potentialNonOrthoCorrectors: u32,
    #[serde(default)]
    pub setFieldRegions: Vec<SetFieldRegionConfig>,
    #[serde(default = "defaultSecondaryMaterialId")]
    pub secondaryMaterialId: String,
    #[serde(default = "defaultSurfaceTension")]
    pub surfaceTensionNPerM: f64,
    pub fvSchemes: FvSchemesConfig,
    pub fvSolution: FvSolutionConfig,
    pub controlDict: ControlDictConfig,
}

fn defaultSecondaryMaterialId() -> String {
    "air".into()
}

fn defaultSurfaceTension() -> f64 {
    0.07
}

fn defaultOperatingTempK() -> f64 {
    293.15
}

fn defaultTrueVal() -> bool {
    true
}

fn defaultTwoU32Val() -> u32 {
    2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InitMethod {
    #[default]
    Standard,
    PotentialFlow,
}

impl InitMethod {
    pub const ALL: [Self; 2] = [Self::Standard, Self::PotentialFlow];

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::PotentialFlow => "Potential",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SetFieldShape {
    #[default]
    Box,
    Sphere,
}

impl SetFieldShape {
    pub const ALL: [Self; 2] = [Self::Box, Self::Sphere];

    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Sphere => "Sphere",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetFieldRegionConfig {
    pub name: String,
    #[serde(default)]
    pub shape: SetFieldShape,
    pub fieldName: String,
    pub value: BcParamValue,
    pub minPt: [f64; 3],
    pub maxPt: [f64; 3],
    pub radius: f64,
}

impl Default for SetFieldRegionConfig {
    fn default() -> Self {
        Self {
            name: "region1".into(),
            shape: SetFieldShape::Box,
            fieldName: "alpha.water".into(),
            value: BcParamValue::Scalar(1.0),
            minPt: [0.0, 0.0, 0.0],
            maxPt: [1.0, 1.0, 0.5],
            radius: 0.25,
        }
    }
}

impl PhysicsSetupState {
    pub fn syncForTimeMode(&mut self, isTransient: bool) {
        if isTransient {
            if self.fvSchemes.ddtDefault == "steadyState" {
                self.fvSchemes.ddtDefault = "Euler".into();
            }
            if self.controlDict.writeControl == "timeStep" {
                self.controlDict.writeControl = "runTime".into();
            }
        } else {
            self.fvSchemes.ddtDefault = "steadyState".into();
            if matches!(
                self.controlDict.writeControl.as_str(),
                "runTime" | "adjustableRunTime"
            ) {
                self.controlDict.writeControl = "timeStep".into();
            }
            self.controlDict.adjustTimeStep = false;
        }
    }
}

impl Default for PhysicsSetupState {
    fn default() -> Self {
        let mut relaxationFields = BTreeMap::new();
        relaxationFields.insert("p".into(), 0.3);
        relaxationFields.insert("p_rgh".into(), 0.3);
        relaxationFields.insert("rho".into(), 0.8);

        let mut relaxationEquations = BTreeMap::new();
        for fid in ["U", "k", "omega", "epsilon", "nuTilda", "T", "h", "e"] {
            relaxationEquations.insert(fid.into(), 0.7);
        }

        let mut residualTargets = BTreeMap::new();
        for fid in ["p", "p_rgh", "U", "k", "omega", "epsilon", "T"] {
            residualTargets.insert(fid.into(), 1e-4);
        }

        Self {
            solverId: "simpleFoam".into(),
            turbulenceId: "kOmegaSST".into(),
            materialId: "air".into(),
            rheologyId: "Newtonian".into(),
            wallDistMethod: "meshWave".into(),
            ofFlavor: OpenFoamFlavor::OpenFoamCom,
            ofVersion: String::new(),
            operatingPressurePa: 101325.0,
            gravity: [0.0, 0.0, -9.81],
            initialFields: BTreeMap::new(),
            relaxationFields,
            relaxationEquations,
            residualTargets,
            nNonOrthoCorrectors: 1,
            fvOptions: Vec::new(),
            functionObjects: Vec::new(),
            endTime: 1000.0,
            deltaT: 1.0,
            writeInterval: 100.0,
            purgeWrite: 3,
            nProcs: 8,
            decomposeMethod: DecomposeMethod::Scotch,
            decomposeDivisions: None,
            pressureDisplayInPa: false,
            operatingTempK: 293.15,
            initMethod: InitMethod::Standard,
            potentialInitUBCs: true,
            potentialWritePhi: true,
            potentialWriteP: false,
            potentialNonOrthoCorrectors: 2,
            setFieldRegions: Vec::new(),
            secondaryMaterialId: "air".into(),
            surfaceTensionNPerM: 0.07,
            fvSchemes: FvSchemesConfig::default(),
            fvSolution: FvSolutionConfig::default(),
            controlDict: ControlDictConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MesherKind {
    #[default]
    None,
    SnappyHexMesh,
    CfMesh,
    BlockMesh,
    FfMeshing,
}

impl MesherKind {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::SnappyHexMesh,
        Self::CfMesh,
        Self::BlockMesh,
        Self::FfMeshing,
    ];

    pub const SELECTABLE: [Self; 3] = [Self::None, Self::SnappyHexMesh, Self::CfMesh];

    pub fn canonical(self) -> Self {
        match self {
            Self::BlockMesh | Self::FfMeshing => Self::SnappyHexMesh,
            other => other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Select Mesher...",
            Self::SnappyHexMesh => "snappyHexMesh",
            Self::CfMesh => "cfMesh",
            Self::BlockMesh => "blockMesh",
            Self::FfMeshing => "fFMeshing",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadedMeshKind {
    #[default]
    None,
    BlockMesh,
    SnappyHexMesh,
    CfMesh,
}

impl LoadedMeshKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::BlockMesh => "blockMesh",
            Self::SnappyHexMesh => "snappyHexMesh",
            Self::CfMesh => "cfMesh",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlowDomainMode {
    #[default]
    Unselected,
    Internal,
    External,
}

impl FlowDomainMode {
    pub const SELECTABLE: [Self; 2] = [Self::Internal, Self::External];

    pub fn label(self) -> &'static str {
        match self {
            Self::Unselected => "Select flow domain...",
            Self::Internal => "Internal Flow (Tight + 1.5 cells)",
            Self::External => "External Flow (Wind Tunnel)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RefinementShape {
    #[default]
    Box,
    Cylinder,
    Sphere,
}

impl RefinementShape {
    pub const ALL: [Self; 3] = [Self::Box, Self::Cylinder, Self::Sphere];

    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Cylinder => "Cylinder",
            Self::Sphere => "Sphere",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VolumeZoneRole {
    #[default]
    RefinementOnly,
    CellZone,
    FaceZone,
}

impl VolumeZoneRole {
    pub const ALL: [Self; 3] = [Self::RefinementOnly, Self::CellZone, Self::FaceZone];

    pub fn label(self) -> &'static str {
        match self {
            Self::RefinementOnly => "Refinement Only",
            Self::CellZone => "Cell Zone (MRF / Porous)",
            Self::FaceZone => "Face Zone (AMI / Baffle)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SurfaceZoneRole {
    #[default]
    Patch,
    Wall,
    Symmetry,
    Baffle,
    Internal,
    CyclicAmi,
}

impl SurfaceZoneRole {
    pub const ALL: [Self; 6] = [
        Self::Patch,
        Self::Wall,
        Self::Symmetry,
        Self::Baffle,
        Self::Internal,
        Self::CyclicAmi,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Patch => "patch",
            Self::Wall => "wall",
            Self::Symmetry => "symmetry",
            Self::Baffle => "baffle",
            Self::Internal => "faceZone",
            Self::CyclicAmi => "cyclicAMI",
        }
    }

    pub fn polyPatchType(self) -> &'static str {
        match self {
            Self::Patch => "patch",
            Self::Wall => "wall",
            Self::Symmetry => "symmetry",
            Self::Baffle => "wall",
            Self::Internal => "patch",
            Self::CyclicAmi => "cyclicAMI",
        }
    }

    pub fn dictRole(self) -> &'static str {
        match self {
            Self::Baffle => "baffle",
            Self::Internal => "faceZone",
            Self::CyclicAmi => "cyclicAmi",
            Self::Patch | Self::Wall | Self::Symmetry => "boundary",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GapMode {
    #[default]
    Off,
    Inside,
    Outside,
    Mixed,
}

impl GapMode {
    pub const ALL: [Self; 4] = [Self::Off, Self::Inside, Self::Outside, Self::Mixed];

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Inside => "Inside Gaps",
            Self::Outside => "Outside Gaps",
            Self::Mixed => "Mixed (Both Sides)",
        }
    }

    pub fn dictValue(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Inside => "inside",
            Self::Outside => "outside",
            Self::Mixed => "mixed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Extrude2DMode {
    #[default]
    None,
    Planar2D,
    WedgeAxisymmetric,
}

impl Extrude2DMode {
    pub const ALL: [Self; 3] = [Self::None, Self::Planar2D, Self::WedgeAxisymmetric];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None (3D Mesh)",
            Self::Planar2D => "2D Planar (empty)",
            Self::WedgeAxisymmetric => "Axisymmetric (wedge)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerThicknessModel {
    #[default]
    FinalAndExpansion,
    FirstAndExpansion,
}

impl LayerThicknessModel {
    pub const ALL: [Self; 2] = [Self::FinalAndExpansion, Self::FirstAndExpansion];

    pub fn label(self) -> &'static str {
        match self {
            Self::FinalAndExpansion => "Final + Expansion",
            Self::FirstAndExpansion => "First (y+) + Expansion",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionSeedConfig {
    pub name: String,
    #[serde(default)]
    pub point: [f64; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DecomposeMethod {
    #[default]
    Scotch,
    Hierarchical,
    Simple,
}

impl DecomposeMethod {
    pub const ALL: [Self; 3] = [Self::Scotch, Self::Hierarchical, Self::Simple];

    pub fn label(self) -> &'static str {
        match self {
            Self::Scotch => "scotch",
            Self::Hierarchical => "hierarchical",
            Self::Simple => "simple",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CfMeshWorkflow {
    #[default]
    CartesianMesh,
    PolyMesh,
    TetMesh,
    Cartesian2DMesh,
}

impl CfMeshWorkflow {
    pub const ALL: [Self; 4] = [
        Self::CartesianMesh,
        Self::PolyMesh,
        Self::TetMesh,
        Self::Cartesian2DMesh,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CartesianMesh => "cartesianMesh",
            Self::PolyMesh => "pMesh",
            Self::TetMesh => "tetMesh",
            Self::Cartesian2DMesh => "cartesian2DMesh",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CfDomainMode {
    #[default]
    Unselected,
    InternalWatertight,
    ExternalBoundingBox,
}

impl CfDomainMode {
    pub const SELECTABLE: [Self; 2] = [Self::InternalWatertight, Self::ExternalBoundingBox];

    pub fn label(self) -> &'static str {
        match self {
            Self::Unselected => "Select domain mode...",
            Self::InternalWatertight => "Internal Watertight CAD",
            Self::ExternalBoundingBox => "External Flow (Bounding Box)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CfStopAfterStage {
    #[default]
    None,
    TemplateGeneration,
    SurfaceTopology,
    SurfaceProjection,
    PatchAssignment,
    EdgeExtraction,
    BoundaryLayerGeneration,
    MeshOptimisation,
}

impl CfStopAfterStage {
    pub const ALL: [Self; 8] = [
        Self::None,
        Self::TemplateGeneration,
        Self::SurfaceTopology,
        Self::SurfaceProjection,
        Self::PatchAssignment,
        Self::EdgeExtraction,
        Self::BoundaryLayerGeneration,
        Self::MeshOptimisation,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "Full Mesh (Run All)",
            Self::TemplateGeneration => "templateGeneration",
            Self::SurfaceTopology => "surfaceTopology",
            Self::SurfaceProjection => "surfaceProjection",
            Self::PatchAssignment => "patchAssignment",
            Self::EdgeExtraction => "edgeExtraction",
            Self::BoundaryLayerGeneration => "boundaryLayerGeneration",
            Self::MeshOptimisation => "meshOptimisation",
        }
    }

    pub fn dictValue(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            other => Some(other.label()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CfObjectKind {
    #[default]
    Box,
    Plane,
    Sphere,
    Cone,
    HollowCone,
    Line,
}

impl CfObjectKind {
    pub const ALL: [Self; 6] = [
        Self::Box,
        Self::Plane,
        Self::Sphere,
        Self::Cone,
        Self::HollowCone,
        Self::Line,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Plane => "Plane (Aniso)",
            Self::Sphere => "Sphere",
            Self::Cone => "Cone",
            Self::HollowCone => "Hollow Cone",
            Self::Line => "Line",
        }
    }

    pub fn supportsAnisotropic(self) -> bool {
        matches!(self, Self::Box | Self::Plane)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CfPatchCellRetention {
    #[default]
    Auto,
    Keep,
    Remove,
}

impl CfPatchCellRetention {
    pub const ALL: [Self; 3] = [Self::Auto, Self::Keep, Self::Remove];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Keep => "Keep Cells",
            Self::Remove => "Remove Cells",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CfFileRefinementKind {
    #[default]
    SurfaceMesh,
    EdgeMesh,
}

impl CfFileRefinementKind {
    pub const ALL: [Self; 2] = [Self::SurfaceMesh, Self::EdgeMesh];

    pub fn label(self) -> &'static str {
        match self {
            Self::SurfaceMesh => "Surface (.stl)",
            Self::EdgeMesh => "Edge (.eMesh)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CfFileRefinementConfig {
    pub name: String,
    #[serde(default)]
    pub kind: CfFileRefinementKind,
    #[serde(default)]
    pub filePath: String,
    #[serde(default = "defaultCfObjCellSize")]
    pub cellSizeM: f64,
    #[serde(default)]
    pub refinementThicknessM: f64,
}

fn defaultPatchMinLevel() -> u32 {
    1
}

fn defaultPatchMaxLevel() -> u32 {
    2
}

fn defaultCfPatchCellSize() -> f64 {
    0.0
}

fn defaultCfObjCellSize() -> f64 {
    0.005
}

fn defaultNLayers() -> u32 {
    3
}

fn defaultBoxMode() -> String {
    "inside".to_string()
}

fn defaultBoxLevel() -> u32 {
    2
}

fn defaultBoxMin() -> [f64; 3] {
    [-0.5, -0.5, -0.5]
}

fn defaultBoxMax() -> [f64; 3] {
    [0.5, 0.5, 0.5]
}

fn defaultCfObjRadius() -> f64 {
    0.1
}

fn defaultCfObjLength() -> [f64; 3] {
    [0.2, 0.2, 0.2]
}

fn defaultCfAnisoScale() -> [f64; 3] {
    [4.0, 1.0, 1.0]
}

fn defaultTunnelMargins() -> [f64; 4] {
    [2.0, 4.0, 2.0, 0.0]
}

fn defaultBgBoundsMin() -> [f64; 3] {
    [-0.5, -0.5, -0.5]
}

fn defaultBgBoundsMax() -> [f64; 3] {
    [0.5, 0.5, 0.5]
}

fn defaultBgCells() -> [u32; 3] {
    [20, 20, 20]
}

fn defaultBgGrading() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}

fn defaultBgFaceNames() -> [String; 6] {
    [
        "xMin".to_string(),
        "xMax".to_string(),
        "yMin".to_string(),
        "yMax".to_string(),
        "zMin".to_string(),
        "zMax".to_string(),
    ]
}

fn defaultBgFaceTypes() -> [String; 6] {
    std::array::from_fn(|_| "patch".to_string())
}

fn defaultMaxLocalCells() -> usize {
    2_000_000
}

fn defaultMaxGlobalCells() -> usize {
    4_000_000
}

fn defaultMinRefinementCells() -> usize {
    10
}

fn defaultNCellsBetweenLevels() -> u32 {
    2
}

fn defaultResolveFeatureAngle() -> f64 {
    30.0
}

fn defaultNSmoothPatch() -> u32 {
    3
}

fn defaultSnapTolerance() -> f64 {
    2.0
}

fn defaultNSolveIter() -> u32 {
    30
}

fn defaultNRelaxIter() -> u32 {
    5
}

fn defaultNFeatureSnapIter() -> u32 {
    10
}

fn defaultFinalLayerThickness() -> f64 {
    0.3
}

fn defaultMinThickness() -> f64 {
    0.1
}

fn defaultLayerFeatureAngle() -> f64 {
    130.0
}

fn defaultSlipFeatureAngle() -> f64 {
    30.0
}

fn defaultMaxNonOrtho() -> f64 {
    65.0
}

fn defaultRelaxedMaxNonOrtho() -> f64 {
    75.0
}

fn defaultMaxBoundarySkewness() -> f64 {
    20.0
}

fn defaultMaxInternalSkewness() -> f64 {
    4.0
}

fn defaultMaxConcave() -> f64 {
    80.0
}

fn defaultMinVol() -> f64 {
    1e-13
}

fn defaultMinDeterminant() -> f64 {
    0.001
}

fn defaultMinFaceWeight() -> f64 {
    0.05
}

fn defaultNumProcessors() -> u32 {
    4
}

fn defaultCfBoundaryCellSize() -> f64 {
    0.01
}

fn defaultCfMinCellSize() -> f64 {
    0.002
}

fn defaultCfBoundaryName() -> String {
    "fixedWalls".to_string()
}

fn defaultCfBoundaryType() -> String {
    "wall".to_string()
}

fn defaultRefRadius() -> f64 {
    0.1
}

fn defaultRefDistance() -> f64 {
    0.05
}

fn defaultMaxLoadUnbalance() -> f64 {
    0.10
}

fn defaultNLayerIter() -> u32 {
    50
}

fn defaultNRelaxedIter() -> u32 {
    20
}

fn defaultNSmoothSurfaceNormals() -> u32 {
    1
}

fn defaultNSmoothNormals() -> u32 {
    3
}

fn defaultNSmoothThickness() -> u32 {
    10
}

fn defaultMaxFaceThicknessRatio() -> f64 {
    0.5
}

fn defaultMaxThicknessToMedialRatio() -> f64 {
    0.3
}

fn defaultMinMedialAxisAngle() -> f64 {
    90.0
}

fn defaultSnappyIncludedAngle() -> f64 {
    150.0
}

fn defaultGapCells() -> u32 {
    4
}

fn defaultGapMaxLevel() -> u32 {
    4
}

fn defaultExtrudeSourcePatch() -> String {
    "zMin".into()
}

fn defaultExtrudeExposedPatch() -> String {
    "zMax".into()
}

fn defaultExtrudeThickness() -> f64 {
    0.01
}

fn defaultExtrudeWedgeAngle() -> f64 {
    5.0
}

fn defaultExtrudeAxisDir() -> [f64; 3] {
    [1.0, 0.0, 0.0]
}

fn defaultCfInnerRadius() -> f64 {
    0.05
}

fn defaultCfMaxCellSize() -> f64 {
    0.05
}

fn defaultCfFeatureAngle() -> f64 {
    30.0
}

fn defaultCfThicknessRatio() -> f64 {
    1.2
}

fn defaultCfFirstLayerHeight() -> f64 {
    0.001
}

fn defaultCfOptSmoothNormals() -> u32 {
    3
}

fn defaultCfOptMaxIterations() -> u32 {
    5
}

fn defaultCfOptFeatureSizeFactor() -> f64 {
    0.4
}

fn defaultCfOptRelThicknessTol() -> f64 {
    0.1
}

fn defaultCfBoundingBoxOffsets() -> [f64; 6] {
    [1.0, 2.0, 1.0, 1.0, 1.0, 1.0]
}

fn defaultCfPlaneNormal() -> [f64; 3] {
    [0.0, 0.0, 1.0]
}

fn defaultCfPlaneScale() -> f64 {
    0.5
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PatchRefinementConfig {
    pub patchName: String,
    #[serde(default = "defaultPatchMinLevel")]
    pub minLevel: u32,
    #[serde(default = "defaultPatchMaxLevel")]
    pub maxLevel: u32,
    #[serde(default = "defaultCfPatchCellSize")]
    pub cfCellSizeM: f64,
    #[serde(default)]
    pub layersEnabled: bool,
    #[serde(default = "defaultNLayers")]
    pub nLayers: u32,
    #[serde(default)]
    pub surfaceRole: SurfaceZoneRole,
    #[serde(default)]
    pub amiNeighbourPatch: String,
    #[serde(default)]
    pub cfRefinementThicknessM: f64,
    #[serde(default)]
    pub cfLayerRatioOverride: f64,
    #[serde(default)]
    pub cfFirstLayerOverrideM: f64,
    #[serde(default)]
    pub cfPatchCellRetention: CfPatchCellRetention,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefinementBoxConfig {
    pub name: String,
    #[serde(default)]
    pub shape: RefinementShape,
    #[serde(default = "defaultBoxMode")]
    pub mode: String,
    #[serde(default = "defaultBoxLevel")]
    pub level: u32,
    #[serde(default = "defaultBoxMin")]
    pub minPt: [f64; 3],
    #[serde(default = "defaultBoxMax")]
    pub maxPt: [f64; 3],
    #[serde(default = "defaultRefRadius")]
    pub radius: f64,
    #[serde(default = "defaultRefDistance")]
    pub distanceM: f64,
    #[serde(default)]
    pub zoneRole: VolumeZoneRole,
    #[serde(default = "defaultTrueRpc")]
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CfObjectRefinementConfig {
    pub name: String,
    #[serde(default)]
    pub kind: CfObjectKind,
    #[serde(default = "defaultCfObjCellSize")]
    pub cellSizeM: f64,
    #[serde(default)]
    pub p0: [f64; 3],
    #[serde(default)]
    pub p1: [f64; 3],
    #[serde(default = "defaultCfObjRadius")]
    pub radius0: f64,
    #[serde(default = "defaultCfObjRadius")]
    pub radius1: f64,
    #[serde(default = "defaultCfInnerRadius")]
    pub radius0Inner: f64,
    #[serde(default = "defaultCfInnerRadius")]
    pub radius1Inner: f64,
    #[serde(default = "defaultCfObjLength")]
    pub length: [f64; 3],
    #[serde(default)]
    pub anisotropic: bool,
    #[serde(default = "defaultCfAnisoScale")]
    pub scale: [f64; 3],
    #[serde(default)]
    pub refinementThicknessM: f64,
    #[serde(default = "defaultCfPlaneNormal")]
    pub planeNormal: [f64; 3],
    #[serde(default = "defaultCfPlaneScale")]
    pub planeScalingFactor: f64,
    #[serde(default)]
    pub zoneRole: VolumeZoneRole,
    #[serde(default = "defaultTrueRpc")]
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshSetupConfig {
    pub mesher: MesherKind,
    pub baseCellSizeM: f64,
    pub minRefinementLevel: u32,
    pub maxRefinementLevel: u32,
    pub nSurfaceLayers: u32,
    pub expansionRatio: f64,
    pub firstLayerThicknessM: f64,
    pub featureAngleDeg: f64,
    #[serde(default)]
    pub flowDomainMode: FlowDomainMode,
    #[serde(default = "defaultTunnelMargins")]
    pub tunnelMargins: [f64; 4],
    #[serde(default = "defaultBgBoundsMin")]
    pub bgBoundsMin: [f64; 3],
    #[serde(default = "defaultBgBoundsMax")]
    pub bgBoundsMax: [f64; 3],
    #[serde(default = "defaultBgCells")]
    pub bgCells: [u32; 3],
    #[serde(default = "defaultBgGrading")]
    pub bgGrading: [f64; 3],
    #[serde(default = "defaultBgFaceNames")]
    pub bgFaceNames: [String; 6],
    #[serde(default = "defaultBgFaceTypes")]
    pub bgFaceTypes: [String; 6],
    #[serde(default = "defaultTrueRpc")]
    pub doCastellated: bool,
    #[serde(default = "defaultTrueRpc")]
    pub doSnap: bool,
    #[serde(default = "defaultTrueRpc")]
    pub doLayers: bool,
    #[serde(default = "defaultTrueRpc")]
    pub extractFeatures: bool,
    #[serde(default)]
    pub locationInMesh: [f64; 3],
    #[serde(default = "defaultMaxLocalCells")]
    pub maxLocalCells: usize,
    #[serde(default = "defaultMaxGlobalCells")]
    pub maxGlobalCells: usize,
    #[serde(default = "defaultMinRefinementCells")]
    pub minRefinementCells: usize,
    #[serde(default = "defaultNCellsBetweenLevels")]
    pub nCellsBetweenLevels: u32,
    #[serde(default = "defaultResolveFeatureAngle")]
    pub resolveFeatureAngleDeg: f64,
    #[serde(default = "defaultNSmoothPatch")]
    pub nSmoothPatch: u32,
    #[serde(default = "defaultSnapTolerance")]
    pub snapTolerance: f64,
    #[serde(default = "defaultNSolveIter")]
    pub nSolveIter: u32,
    #[serde(default = "defaultNRelaxIter")]
    pub nRelaxIter: u32,
    #[serde(default = "defaultNFeatureSnapIter")]
    pub nFeatureSnapIter: u32,
    #[serde(default)]
    pub implicitFeatureSnap: bool,
    #[serde(default = "defaultFinalLayerThickness")]
    pub finalLayerThickness: f64,
    #[serde(default = "defaultMinThickness")]
    pub minThickness: f64,
    #[serde(default = "defaultLayerFeatureAngle")]
    pub layerFeatureAngleDeg: f64,
    #[serde(default = "defaultSlipFeatureAngle")]
    pub slipFeatureAngleDeg: f64,
    #[serde(default = "defaultMaxNonOrtho")]
    pub maxNonOrtho: f64,
    #[serde(default = "defaultRelaxedMaxNonOrtho")]
    pub relaxedMaxNonOrtho: f64,
    #[serde(default = "defaultMaxBoundarySkewness")]
    pub maxBoundarySkewness: f64,
    #[serde(default = "defaultMaxInternalSkewness")]
    pub maxInternalSkewness: f64,
    #[serde(default = "defaultMaxConcave")]
    pub maxConcave: f64,
    #[serde(default = "defaultMinVol")]
    pub minVol: f64,
    #[serde(default = "defaultMinDeterminant")]
    pub minDeterminant: f64,
    #[serde(default = "defaultMinFaceWeight")]
    pub minFaceWeight: f64,
    #[serde(default)]
    pub parallelEnabled: bool,
    #[serde(default = "defaultNumProcessors")]
    pub numProcessors: u32,
    #[serde(default)]
    pub decompMethod: DecomposeMethod,
    #[serde(default)]
    pub patchRefinements: Vec<PatchRefinementConfig>,
    #[serde(default)]
    pub refinementBoxes: Vec<RefinementBoxConfig>,
    #[serde(default)]
    pub cfWorkflow: CfMeshWorkflow,
    #[serde(default = "defaultCfBoundaryCellSize")]
    pub cfBoundaryCellSizeM: f64,
    #[serde(default = "defaultCfMinCellSize")]
    pub cfMinCellSizeM: f64,
    #[serde(default = "defaultTrueRpc")]
    pub cfExtractFeatures: bool,
    #[serde(default)]
    pub cfImproveQuality: bool,
    #[serde(default = "defaultMaxNonOrtho")]
    pub cfMaxNonOrtho: f64,
    #[serde(default = "defaultMaxInternalSkewness")]
    pub cfMaxSkewness: f64,
    #[serde(default = "defaultTrueRpc")]
    pub cfRenameBoundary: bool,
    #[serde(default = "defaultCfBoundaryName")]
    pub cfDefaultBoundaryName: String,
    #[serde(default = "defaultCfBoundaryType")]
    pub cfDefaultBoundaryType: String,
    #[serde(default)]
    pub cfObjects: Vec<CfObjectRefinementConfig>,
    #[serde(default)]
    pub showBaseGrid: bool,
    #[serde(default)]
    pub showRegionPoint: bool,
    #[serde(default)]
    pub baseGridConfigured: bool,
    #[serde(default)]
    pub extraRegions: Vec<RegionSeedConfig>,
    #[serde(default = "defaultTrueRpc")]
    pub relativeSizes: bool,
    #[serde(default)]
    pub layerThicknessModel: LayerThicknessModel,
    #[serde(default = "defaultTrueRpc")]
    pub explicitFeatureSnap: bool,
    #[serde(default)]
    pub multiRegionFeatureSnap: bool,
    pub featureEdgeLevel: u32,
    pub avoidDiagonal: bool,
    pub strictRegionSnap: bool,
    pub relaxedBoundarySkewness: f64,
    #[serde(default = "defaultTrueRpc")]
    pub allowFreeStandingZoneFaces: bool,
    #[serde(default = "defaultMaxLoadUnbalance")]
    pub maxLoadUnbalance: f64,
    #[serde(default)]
    pub nGrow: u32,
    #[serde(default)]
    pub nBufferCellsNoExtrude: u32,
    #[serde(default = "defaultNLayerIter")]
    pub nLayerIter: u32,
    #[serde(default = "defaultNRelaxedIter")]
    pub nRelaxedIter: u32,
    #[serde(default = "defaultMaxFaceThicknessRatio")]
    pub maxFaceThicknessRatio: f64,
    #[serde(default = "defaultMaxThicknessToMedialRatio")]
    pub maxThicknessToMedialRatio: f64,
    #[serde(default = "defaultMinMedialAxisAngle")]
    pub minMedialAxisAngle: f64,
    #[serde(default = "defaultNSmoothSurfaceNormals")]
    pub nSmoothSurfaceNormals: u32,
    #[serde(default = "defaultNSmoothNormals")]
    pub nSmoothNormals: u32,
    #[serde(default = "defaultNSmoothThickness")]
    pub nSmoothThickness: u32,
    #[serde(default = "defaultSnappyIncludedAngle")]
    pub snappyIncludedAngleDeg: f64,
    #[serde(default = "defaultTrueRpc")]
    pub autoSplitRegions: bool,
    #[serde(default)]
    pub gapMode: GapMode,
    #[serde(default = "defaultGapCells")]
    pub gapCells: u32,
    #[serde(default = "defaultGapMaxLevel")]
    pub gapMaxLevel: u32,
    #[serde(default)]
    pub extrude2DMode: Extrude2DMode,
    #[serde(default = "defaultExtrudeSourcePatch")]
    pub extrudeSourcePatch: String,
    #[serde(default = "defaultExtrudeExposedPatch")]
    pub extrudeExposedPatch: String,
    #[serde(default = "defaultExtrudeThickness")]
    pub extrudeThicknessM: f64,
    #[serde(default = "defaultExtrudeWedgeAngle")]
    pub extrudeWedgeAngleDeg: f64,
    #[serde(default)]
    pub extrudeAxisPt: [f64; 3],
    #[serde(default = "defaultExtrudeAxisDir")]
    pub extrudeAxisDir: [f64; 3],
    #[serde(default)]
    pub cfConfigured: bool,
    #[serde(default)]
    pub cfDomainMode: CfDomainMode,
    #[serde(default = "defaultCfBoundingBoxOffsets")]
    pub cfBoundingBoxOffsets: [f64; 6],
    #[serde(default = "defaultCfMaxCellSize")]
    pub cfMaxCellSizeM: f64,
    #[serde(default = "defaultCfFeatureAngle")]
    pub cfFeatureAngleDeg: f64,
    #[serde(default = "defaultTrueRpc")]
    pub cfDoLayers: bool,
    #[serde(default = "defaultNLayers")]
    pub cfNLayers: u32,
    #[serde(default = "defaultCfThicknessRatio")]
    pub cfThicknessRatio: f64,
    #[serde(default = "defaultCfFirstLayerHeight")]
    pub cfFirstLayerThicknessM: f64,
    #[serde(default = "defaultTrueRpc")]
    pub cfAllowDiscontinuity: bool,
    #[serde(default = "defaultTrueRpc")]
    pub cfOptimiseLayer: bool,
    #[serde(default = "defaultTrueRpc")]
    pub cfUntangleLayers: bool,
    #[serde(default = "defaultCfOptSmoothNormals")]
    pub cfOptSmoothNormals: u32,
    #[serde(default = "defaultCfOptMaxIterations")]
    pub cfOptMaxIterations: u32,
    #[serde(default = "defaultCfOptFeatureSizeFactor")]
    pub cfOptFeatureSizeFactor: f64,
    #[serde(default = "defaultTrueRpc")]
    pub cfOptRecalcNormals: bool,
    #[serde(default = "defaultCfOptRelThicknessTol")]
    pub cfOptRelThicknessTol: f64,
    #[serde(default)]
    pub cfKeepCellsIntersectingBoundary: bool,
    #[serde(default)]
    pub cfCheckForGluedMesh: bool,
    #[serde(default)]
    pub cfStopAfter: CfStopAfterStage,
    #[serde(default)]
    pub cfBoundaryRefinementThicknessM: f64,
    #[serde(default)]
    pub cfFileRefinements: Vec<CfFileRefinementConfig>,
}

impl Default for MeshSetupConfig {
    fn default() -> Self {
        Self {
            mesher: MesherKind::None,
            baseCellSizeM: 0.05,
            minRefinementLevel: 1,
            maxRefinementLevel: 2,
            nSurfaceLayers: 3,
            expansionRatio: 1.2,
            firstLayerThicknessM: 0.001,
            featureAngleDeg: 30.0,
            flowDomainMode: FlowDomainMode::default(),
            tunnelMargins: defaultTunnelMargins(),
            bgBoundsMin: defaultBgBoundsMin(),
            bgBoundsMax: defaultBgBoundsMax(),
            bgCells: defaultBgCells(),
            bgGrading: defaultBgGrading(),
            bgFaceNames: defaultBgFaceNames(),
            bgFaceTypes: defaultBgFaceTypes(),
            doCastellated: defaultTrueRpc(),
            doSnap: defaultTrueRpc(),
            doLayers: defaultTrueRpc(),
            extractFeatures: defaultTrueRpc(),
            locationInMesh: [0.0, 0.0, 0.0],
            maxLocalCells: defaultMaxLocalCells(),
            maxGlobalCells: defaultMaxGlobalCells(),
            minRefinementCells: defaultMinRefinementCells(),
            nCellsBetweenLevels: defaultNCellsBetweenLevels(),
            resolveFeatureAngleDeg: defaultResolveFeatureAngle(),
            nSmoothPatch: defaultNSmoothPatch(),
            snapTolerance: defaultSnapTolerance(),
            nSolveIter: defaultNSolveIter(),
            nRelaxIter: defaultNRelaxIter(),
            nFeatureSnapIter: defaultNFeatureSnapIter(),
            implicitFeatureSnap: false,
            finalLayerThickness: defaultFinalLayerThickness(),
            minThickness: defaultMinThickness(),
            layerFeatureAngleDeg: defaultLayerFeatureAngle(),
            slipFeatureAngleDeg: defaultSlipFeatureAngle(),
            maxNonOrtho: defaultMaxNonOrtho(),
            relaxedMaxNonOrtho: defaultRelaxedMaxNonOrtho(),
            maxBoundarySkewness: defaultMaxBoundarySkewness(),
            maxInternalSkewness: defaultMaxInternalSkewness(),
            maxConcave: defaultMaxConcave(),
            minVol: defaultMinVol(),
            minDeterminant: defaultMinDeterminant(),
            minFaceWeight: defaultMinFaceWeight(),
            parallelEnabled: false,
            numProcessors: defaultNumProcessors(),
            decompMethod: DecomposeMethod::default(),
            patchRefinements: Vec::new(),
            refinementBoxes: Vec::new(),
            cfWorkflow: CfMeshWorkflow::default(),
            cfBoundaryCellSizeM: defaultCfBoundaryCellSize(),
            cfMinCellSizeM: defaultCfMinCellSize(),
            cfExtractFeatures: defaultTrueRpc(),
            cfImproveQuality: false,
            cfMaxNonOrtho: defaultMaxNonOrtho(),
            cfMaxSkewness: defaultMaxInternalSkewness(),
            cfRenameBoundary: defaultTrueRpc(),
            cfDefaultBoundaryName: defaultCfBoundaryName(),
            cfDefaultBoundaryType: defaultCfBoundaryType(),
            cfObjects: Vec::new(),
            showBaseGrid: false,
            showRegionPoint: false,
            baseGridConfigured: false,
            extraRegions: Vec::new(),
            relativeSizes: true,
            layerThicknessModel: LayerThicknessModel::FinalAndExpansion,
            explicitFeatureSnap: true,
            multiRegionFeatureSnap: true,
            featureEdgeLevel: 0,
            avoidDiagonal: true,
            strictRegionSnap: true,
            relaxedBoundarySkewness: 8.0,
            allowFreeStandingZoneFaces: true,
            maxLoadUnbalance: defaultMaxLoadUnbalance(),
            nGrow: 0,
            nBufferCellsNoExtrude: 0,
            nLayerIter: defaultNLayerIter(),
            nRelaxedIter: defaultNRelaxedIter(),
            maxFaceThicknessRatio: defaultMaxFaceThicknessRatio(),
            maxThicknessToMedialRatio: defaultMaxThicknessToMedialRatio(),
            minMedialAxisAngle: defaultMinMedialAxisAngle(),
            nSmoothSurfaceNormals: defaultNSmoothSurfaceNormals(),
            nSmoothNormals: defaultNSmoothNormals(),
            nSmoothThickness: defaultNSmoothThickness(),
            snappyIncludedAngleDeg: defaultSnappyIncludedAngle(),
            autoSplitRegions: true,
            gapMode: GapMode::Off,
            gapCells: defaultGapCells(),
            gapMaxLevel: defaultGapMaxLevel(),
            extrude2DMode: Extrude2DMode::None,
            extrudeSourcePatch: defaultExtrudeSourcePatch(),
            extrudeExposedPatch: defaultExtrudeExposedPatch(),
            extrudeThicknessM: defaultExtrudeThickness(),
            extrudeWedgeAngleDeg: defaultExtrudeWedgeAngle(),
            extrudeAxisPt: [0.0, 0.0, 0.0],
            extrudeAxisDir: defaultExtrudeAxisDir(),
            cfConfigured: false,
            cfDomainMode: CfDomainMode::Unselected,
            cfBoundingBoxOffsets: defaultCfBoundingBoxOffsets(),
            cfMaxCellSizeM: defaultCfMaxCellSize(),
            cfFeatureAngleDeg: defaultCfFeatureAngle(),
            cfDoLayers: true,
            cfNLayers: defaultNLayers(),
            cfThicknessRatio: defaultCfThicknessRatio(),
            cfFirstLayerThicknessM: defaultCfFirstLayerHeight(),
            cfAllowDiscontinuity: true,
            cfOptimiseLayer: true,
            cfUntangleLayers: true,
            cfOptSmoothNormals: defaultCfOptSmoothNormals(),
            cfOptMaxIterations: defaultCfOptMaxIterations(),
            cfOptFeatureSizeFactor: defaultCfOptFeatureSizeFactor(),
            cfOptRecalcNormals: true,
            cfOptRelThicknessTol: defaultCfOptRelThicknessTol(),
            cfKeepCellsIntersectingBoundary: false,
            cfCheckForGluedMesh: false,
            cfStopAfter: CfStopAfterStage::None,
            cfBoundaryRefinementThicknessM: 0.0,
            cfFileRefinements: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshPatchRecord {
    pub id: u32,
    #[serde(default)]
    pub faceId: Option<u32>,
    pub name: String,
    #[serde(default)]
    pub patchType: String,
    pub roleId: String,
    #[serde(default)]
    pub nMeshFaces: u64,
    #[serde(default)]
    pub areaM2: Option<f64>,
    pub color: [u8; 4],
    #[serde(default = "defaultTrueRpc")]
    pub visible: bool,
    #[serde(default)]
    pub suppressed: bool,
    #[serde(default)]
    pub fieldBcs: BTreeMap<String, FieldBcConfig>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshObjectState {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub nCells: u64,
    #[serde(default)]
    pub nFaces: u64,
    #[serde(default)]
    pub nInternalFaces: u64,
    #[serde(default)]
    pub nPoints: u64,
    #[serde(default)]
    pub hasPolymesh: bool,
    #[serde(default)]
    pub skinLoaded: bool,
    #[serde(default)]
    pub visible: bool,
    #[serde(default)]
    pub decomposed: bool,
    #[serde(default)]
    pub processorCount: usize,
    #[serde(default)]
    pub loadedKind: LoadedMeshKind,
    #[serde(default)]
    pub checkSummary: Option<String>,
    #[serde(default)]
    pub checkOk: Option<bool>,
    #[serde(default)]
    pub patches: Vec<MeshPatchRecord>,
}
