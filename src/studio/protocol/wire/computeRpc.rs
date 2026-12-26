use crate::catalog::validation::{ValidationIssue, ValidationSeverity};
use crate::rpc::{
    ActiveProcessDto, ActiveProcessRankDto, OpenFoamCapabilities, OpenFoamFlavor, OpenFoamInstall, ResidualEntryDto, TelemetrySample,
};
use crate::wire::{optStr, readStrVec};
use crate::wire::computeDto::RemoteCaseSummary;
use crate::wire::computeRpcGenerated::ff::compute as fb;
use crate::project::caseArchive::RemoteCaseEntry;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeRpcKindSpec {
    Health,
    WslDistros,
    WslSolvers,
    JobRun,
    JobStop,
    CaseCreate,
    CaseList,
    CaseTutorials,
    CaseTree,
    CaseReadFile,
    CaseWriteFile,
    CaseSnapshot,
    CasePatch,
    CaseMesher,
    CaseValidate,
    ListActiveProcesses,
    KillProcessGroup,
    WatchCaseResiduals,
    CaseMonitors,
    CaseFileOp,
}

#[derive(Debug, Clone, Default)]
pub struct CaseDictEditDto {
    pub relPath: String,
    pub keyPath: Vec<String>,
    pub value: String,
    pub isRegexOverride: bool,
    pub patchName: String,
    pub bcType: String,
    pub extraParams: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct CasePatchFieldBcDto {
    pub patchName: String,
    pub bcType: String,
    pub matchedKey: String,
    pub isNonUniform: bool,
    pub nonUniformCount: u64,
    pub params: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct CaseFieldEntryDto {
    pub name: String,
    pub fieldClass: String,
    pub dimensions: String,
    pub internalFieldRaw: String,
    pub isNonUniform: bool,
    pub nonUniformCount: u64,
    pub patchBcs: Vec<CasePatchFieldBcDto>,
}

#[derive(Debug, Clone, Default)]
pub struct CaseMeshPatchDto {
    pub name: String,
    pub patchType: String,
    pub nFaces: u64,
}

#[derive(Debug, Clone, Default)]
pub struct CaseSnapshotDto {
    pub solverId: String,
    pub turbulenceId: String,
    pub materialId: String,
    pub operatingTempK: f64,
    pub hasOperatingTemp: bool,
    pub gravity: [f64; 3],
    pub hasGravity: bool,
    pub nProcs: u32,
    pub endTime: f64,
    pub deltaT: f64,
    pub writeInterval: f64,
    pub startFrom: String,
    pub startTime: f64,
    pub stopAt: String,
    pub writeControl: String,
    pub writeFormat: String,
    pub writePrecision: u32,
    pub writeCompression: bool,
    pub timeFormat: String,
    pub hasPolymesh: bool,
    pub decomposed: bool,
    pub processorCount: u32,
    pub nCells: u64,
    pub nFaces: u64,
    pub nInternalFaces: u64,
    pub nPoints: u64,
    pub patches: Vec<CaseMeshPatchDto>,
    pub fields: Vec<CaseFieldEntryDto>,
    pub systemEntries: Vec<(String, String)>,
    pub constantEntries: Vec<(String, String)>,
    pub notes: Vec<String>,
    pub dictsHash: u64,
    pub polyMeshHash: u64,
    pub stlFiles: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct CaseMonitorSeriesDto {
    pub name: String,
    pub times: Vec<f64>,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct CaseMonitorEntryDto {
    pub name: String,
    pub series: Vec<CaseMonitorSeriesDto>,
}

#[derive(Debug, Clone, Default)]
pub struct CaseCreateSpecDto {
    pub caseName: String,
    pub parentDir: String,
    pub mode: String,
    pub tutorialRelPath: String,
    pub solverId: String,
    pub turbulenceId: String,
    pub materialId: String,
    pub nProcs: u32,
    pub decomposeMethod: String,
    pub decomposeDivisions: [u32; 3],
    pub endTime: f64,
    pub deltaT: f64,
    pub writeInterval: f64,
    pub operatingTempK: f64,
    pub gravity: [f64; 3],
}

#[derive(Debug, Clone, Default)]
pub struct CaseMesherSpecDto {
    pub mesherKind: String,
    pub bboxMin: [f64; 3],
    pub bboxMax: [f64; 3],
    pub cellSize: f64,
    pub nProcs: u32,
    pub decomposeMethod: String,
    pub decomposeDivisions: [u32; 3],
    pub stlNames: Vec<String>,
    pub locationInMesh: [f64; 3],
    pub nSurfaceLayers: u32,
    pub extraEntries: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct ComputeRpcRequestSpec {
    pub kind: ComputeRpcKindSpec,
    pub distro: String,
    pub sshTarget: String,
    pub bashrc: String,
    pub command: String,
    pub caseDir: String,
    pub useWsl: Option<bool>,
    pub root: String,
    pub relPath: String,
    pub destRelPath: String,
    pub fileOpKind: String,
    pub content: String,
    pub payloadBytes: Vec<u8>,
    pub edits: Vec<CaseDictEditDto>,
    pub createSpec: Option<CaseCreateSpecDto>,
    pub mesherSpec: Option<CaseMesherSpecDto>,
    pub targetPgid: u32,
    pub forceKill: bool,
    pub anchorToEnd: bool,
}

impl Default for ComputeRpcKindSpec {
    fn default() -> Self {
        Self::Health
    }
}

#[derive(Debug, Clone)]
pub struct ComputeRpcReply {
    pub ok: bool,
    pub httpStatus: u16,
    pub errorMsg: String,
    pub wslAvailable: bool,
    pub activePtys: u64,
    pub jobRunning: bool,
    pub jobPid: u32,
    pub jobStopped: bool,
    pub caseDir: String,
    pub root: String,
    pub relPath: String,
    pub content: String,
    pub material: String,
    pub nu: f64,
    pub bytesWritten: u64,
    pub filesUnpacked: u64,
    pub lfOnly: bool,
    pub distros: Vec<String>,
    pub solvers: Vec<String>,
    pub filesWritten: Vec<String>,
    pub tutorials: Vec<String>,
    pub payloadBytes: Vec<u8>,
    pub installs: Vec<OpenFoamInstall>,
    pub capabilities: OpenFoamCapabilities,
    pub cases: Vec<RemoteCaseSummary>,
    pub treeEntries: Vec<RemoteCaseEntry>,
    pub snapshot: Option<CaseSnapshotDto>,
    pub validatedRaw: String,
    pub processes: Vec<ActiveProcessDto>,
    pub totalHostRamMb: f64,
    pub totalWslRamMb: f64,
    pub totalWslCpuPct: f64,
    pub issues: Vec<ValidationIssue>,
    pub monitors: Vec<CaseMonitorEntryDto>,
}

impl Default for ComputeRpcReply {
    fn default() -> Self {
        Self {
            ok: true,
            httpStatus: 200,
            errorMsg: String::new(),
            wslAvailable: false,
            activePtys: 0,
            jobRunning: false,
            jobPid: 0,
            jobStopped: false,
            caseDir: String::new(),
            root: String::new(),
            relPath: String::new(),
            content: String::new(),
            material: String::new(),
            nu: 0.0,
            bytesWritten: 0,
            filesUnpacked: 0,
            lfOnly: false,
            distros: Vec::new(),
            solvers: Vec::new(),
            filesWritten: Vec::new(),
            tutorials: Vec::new(),
            payloadBytes: Vec::new(),
            installs: Vec::new(),
            capabilities: OpenFoamCapabilities::default(),
            cases: Vec::new(),
            treeEntries: Vec::new(),
            snapshot: None,
            validatedRaw: String::new(),
            processes: Vec::new(),
            totalHostRamMb: 0.0,
            totalWslRamMb: 0.0,
            totalWslCpuPct: 0.0,
            issues: Vec::new(),
            monitors: Vec::new(),
        }
    }
}

impl ComputeRpcReply {
    pub fn err(status: u16, msg: impl Into<String>) -> Self {
        Self {
            ok: false,
            httpStatus: status,
            errorMsg: msg.into(),
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone)]
pub enum PtyClientFrame {
    Input(String),
    Line(String),
    Resize { cols: u16, rows: u16 },
    CtrlC,
}

#[derive(Debug, Clone)]
pub enum PtyServerFrame {
    Data(Vec<u8>),
    Ready { distro: String },
    Exit { message: String },
}

#[derive(Debug, Clone)]
pub enum TelemetryFrame {
    Started { command: String, pid: u32 },
    Log { line: String },
    Sample(TelemetrySample),
    Finished { exitCode: i32, cancelled: bool },
    CheckMesh {
        ok: bool,
        failedChecks: u32,
        maxNonOrtho: f64,
        maxSkewness: f64,
        maxAspectRatio: f64,
    },
}

fn kindToFb(kind: ComputeRpcKindSpec) -> fb::ComputeRpcKind {
    match kind {
        ComputeRpcKindSpec::Health => fb::ComputeRpcKind::Health,
        ComputeRpcKindSpec::WslDistros => fb::ComputeRpcKind::WslDistros,
        ComputeRpcKindSpec::WslSolvers => fb::ComputeRpcKind::WslSolvers,
        ComputeRpcKindSpec::JobRun => fb::ComputeRpcKind::JobRun,
        ComputeRpcKindSpec::JobStop => fb::ComputeRpcKind::JobStop,
        ComputeRpcKindSpec::CaseCreate => fb::ComputeRpcKind::CaseCreate,
        ComputeRpcKindSpec::CaseList => fb::ComputeRpcKind::CaseList,
        ComputeRpcKindSpec::CaseTutorials => fb::ComputeRpcKind::CaseTutorials,
        ComputeRpcKindSpec::CaseTree => fb::ComputeRpcKind::CaseTree,
        ComputeRpcKindSpec::CaseReadFile => fb::ComputeRpcKind::CaseReadFile,
        ComputeRpcKindSpec::CaseWriteFile => fb::ComputeRpcKind::CaseWriteFile,
        ComputeRpcKindSpec::CaseSnapshot => fb::ComputeRpcKind::CaseSnapshot,
        ComputeRpcKindSpec::CasePatch => fb::ComputeRpcKind::CasePatch,
        ComputeRpcKindSpec::CaseMesher => fb::ComputeRpcKind::CaseMesher,
        ComputeRpcKindSpec::CaseValidate => fb::ComputeRpcKind::CaseValidate,
        ComputeRpcKindSpec::ListActiveProcesses => fb::ComputeRpcKind::ListActiveProcesses,
        ComputeRpcKindSpec::KillProcessGroup => fb::ComputeRpcKind::KillProcessGroup,
        ComputeRpcKindSpec::WatchCaseResiduals => fb::ComputeRpcKind::WatchCaseResiduals,
        ComputeRpcKindSpec::CaseMonitors => fb::ComputeRpcKind::CaseMonitors,
        ComputeRpcKindSpec::CaseFileOp => fb::ComputeRpcKind::CaseFileOp,
    }
}

fn strVecFb<'a>(
    fbb: &mut flatbuffers::FlatBufferBuilder<'a>,
    items: &[String],
) -> Option<flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>>> {
    if items.is_empty() {
        return None;
    }
    let offs: Vec<_> = items.iter().map(|s| fbb.create_string(s)).collect();
    Some(fbb.create_vector(&offs))
}

fn kvVecFb<'a>(
    fbb: &mut flatbuffers::FlatBufferBuilder<'a>,
    items: &[(String, String)],
) -> Option<flatbuffers::WIPOffset<flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<fb::KeyValueFb<'a>>>>> {
    if items.is_empty() {
        return None;
    }
    let offs: Vec<_> = items
        .iter()
        .map(|(k, v)| {
            let ko = fbb.create_string(k);
            let vo = fbb.create_string(v);
            fb::KeyValueFb::create(fbb, &fb::KeyValueFbArgs { key: Some(ko), value: Some(vo) })
        })
        .collect();
    Some(fbb.create_vector(&offs))
}

pub fn encodeComputeRpcRequest(req: &ComputeRpcRequestSpec) -> Vec<u8> {
    let mut fbb = flatbuffers::FlatBufferBuilder::with_capacity(512 + req.payloadBytes.len());
    let distro = optStr(&mut fbb, &req.distro);
    let sshTarget = optStr(&mut fbb, &req.sshTarget);
    let bashrc = optStr(&mut fbb, &req.bashrc);
    let command = optStr(&mut fbb, &req.command);
    let caseDir = optStr(&mut fbb, &req.caseDir);
    let root = optStr(&mut fbb, &req.root);
    let relPath = optStr(&mut fbb, &req.relPath);
    let destRelPath = optStr(&mut fbb, &req.destRelPath);
    let fileOpKind = optStr(&mut fbb, &req.fileOpKind);
    let content = optStr(&mut fbb, &req.content);
    let payloadBytes = if req.payloadBytes.is_empty() {
        None
    } else {
        Some(fbb.create_vector(&req.payloadBytes))
    };

    let edits = if req.edits.is_empty() {
        None
    } else {
        let offs: Vec<_> = req
            .edits
            .iter()
            .map(|e| {
                let rp = optStr(&mut fbb, &e.relPath);
                let kp = strVecFb(&mut fbb, &e.keyPath);
                let val = optStr(&mut fbb, &e.value);
                let pn = optStr(&mut fbb, &e.patchName);
                let bt = optStr(&mut fbb, &e.bcType);
                let ep = kvVecFb(&mut fbb, &e.extraParams);
                fb::CaseDictEditFb::create(
                    &mut fbb,
                    &fb::CaseDictEditFbArgs {
                        relPath: rp,
                        keyPath: kp,
                        value: val,
                        isRegexOverride: e.isRegexOverride,
                        patchName: pn,
                        bcType: bt,
                        extraParams: ep,
                    },
                )
            })
            .collect();
        Some(fbb.create_vector(&offs))
    };

    let createSpec = req.createSpec.as_ref().map(|cs| {
        let caseName = optStr(&mut fbb, &cs.caseName);
        let parentDir = optStr(&mut fbb, &cs.parentDir);
        let mode = optStr(&mut fbb, &cs.mode);
        let tutorialRelPath = optStr(&mut fbb, &cs.tutorialRelPath);
        let solverId = optStr(&mut fbb, &cs.solverId);
        let turbulenceId = optStr(&mut fbb, &cs.turbulenceId);
        let materialId = optStr(&mut fbb, &cs.materialId);
        let decomposeMethod = optStr(&mut fbb, &cs.decomposeMethod);
        let decomposeDivisions = Some(fbb.create_vector(&cs.decomposeDivisions));
        let gravity = Some(fbb.create_vector(&cs.gravity));
        fb::CaseCreateSpecFb::create(
            &mut fbb,
            &fb::CaseCreateSpecFbArgs {
                caseName,
                parentDir,
                mode,
                tutorialRelPath,
                solverId,
                turbulenceId,
                materialId,
                nProcs: cs.nProcs,
                decomposeMethod,
                decomposeDivisions,
                endTime: cs.endTime,
                deltaT: cs.deltaT,
                writeInterval: cs.writeInterval,
                operatingTempK: cs.operatingTempK,
                gravity,
                patchSpecs: None,
            },
        )
    });

    let mesherSpec = req.mesherSpec.as_ref().map(|ms| {
        let mesherKind = optStr(&mut fbb, &ms.mesherKind);
        let bboxMin = Some(fbb.create_vector(&ms.bboxMin));
        let bboxMax = Some(fbb.create_vector(&ms.bboxMax));
        let decomposeMethod = optStr(&mut fbb, &ms.decomposeMethod);
        let decomposeDivisions = Some(fbb.create_vector(&ms.decomposeDivisions));
        let stlNames = strVecFb(&mut fbb, &ms.stlNames);
        let locationInMesh = Some(fbb.create_vector(&ms.locationInMesh));
        let extraEntries = kvVecFb(&mut fbb, &ms.extraEntries);
        fb::CaseMesherSpecFb::create(
            &mut fbb,
            &fb::CaseMesherSpecFbArgs {
                mesherKind,
                bboxMin,
                bboxMax,
                cellSize: ms.cellSize,
                nProcs: ms.nProcs,
                decomposeMethod,
                decomposeDivisions,
                stlNames,
                locationInMesh,
                nSurfaceLayers: ms.nSurfaceLayers,
                extraEntries,
            },
        )
    });

    let off = fb::ComputeRpcRequest::create(
        &mut fbb,
        &fb::ComputeRpcRequestArgs {
            kind: kindToFb(req.kind),
            distro,
            sshTarget,
            bashrc,
            command,
            caseDir,
            useWsl: req.useWsl.unwrap_or(false),
            hasUseWsl: req.useWsl.is_some(),
            root,
            relPath,
            destRelPath,
            fileOpKind,
            content,
            payloadBytes,
            edits,
            createSpec,
            mesherSpec,
            targetPgid: req.targetPgid,
            forceKill: req.forceKill,
            anchorToEnd: req.anchorToEnd,
        },
    );
    fbb.finish(off, None);
    fbb.finished_data().to_vec()
}

fn readKvVec(v: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::KeyValueFb<'_>>>>) -> Vec<(String, String)> {
    v.map(|it| {
        it.iter()
            .map(|e| (e.key().unwrap_or_default().to_string(), e.value().unwrap_or_default().to_string()))
            .collect()
    })
    .unwrap_or_default()
}

pub fn decodeComputeRpcResponse(bytes: &[u8]) -> Result<ComputeRpcReply, String> {
    let root = flatbuffers::root::<fb::ComputeRpcResponse>(bytes)
        .map_err(|e| format!("Invalid ComputeRpcResponse FlatBuffer: {e}"))?;

    let installs = root
        .installs()
        .map(|it| {
            it.iter()
                .map(|i| OpenFoamInstall {
                    id: i.id().unwrap_or_default().to_string(),
                    label: i.label().unwrap_or_default().to_string(),
                    bashrc: i.bashrc().unwrap_or_default().to_string(),
                    flavor: if i.flavor().unwrap_or_default() == "openfoam.org" {
                        OpenFoamFlavor::OpenFoamOrg
                    } else {
                        OpenFoamFlavor::OpenFoamCom
                    },
                })
                .collect()
        })
        .unwrap_or_default();

    let capabilities = root
        .capabilities()
        .map(|c| {
            let ldu = readStrVec(c.lduSolvers());
            let prec = readStrVec(c.preconditioners());
            let sm = readStrVec(c.smoothers());
            OpenFoamCapabilities {
                symSolvers: ldu.clone(),
                asymSolvers: ldu,
                symPreconditioners: prec.clone(),
                asymPreconditioners: prec,
                symSmoothers: sm.clone(),
                asymSmoothers: sm,
                ddtClasses: readStrVec(c.ddtSchemes()),
                gradClasses: readStrVec(c.gradSchemes()),
                snGradClasses: readStrVec(c.snGradSchemes()),
                wallDistMethods: readStrVec(c.wallDistMethods()),
                decomposeMethods: readStrVec(c.decompMethods()),
            }
        })
        .unwrap_or_default();

    let cases = root
        .cases()
        .map(|it| {
            it.iter()
                .map(|c| RemoteCaseSummary {
                    name: c.name().unwrap_or_default().to_string(),
                    path: c.path().unwrap_or_default().to_string(),
                    hasControlDict: c.hasControlDict(),
                    hasPolyMesh: c.hasPolyMesh(),
                })
                .collect()
        })
        .unwrap_or_default();

    let treeEntries = root
        .treeEntries()
        .map(|it| {
            it.iter()
                .map(|e| RemoteCaseEntry {
                    relPath: e.relPath().unwrap_or_default().to_string(),
                    isDir: e.isDir(),
                    bytes: e.sizeBytes(),
                })
                .collect()
        })
        .unwrap_or_default();

    let snapshot = root.snapshot().map(|sn| {
        let g = sn.gravity().map(|v| v.iter().collect::<Vec<f64>>()).unwrap_or_default();
        let hasGravity = g.len() >= 3;
        let gravity = if hasGravity { [g[0], g[1], g[2]] } else { [0.0, 0.0, 0.0] };
        let patches = sn
            .patches()
            .map(|it| {
                it.iter()
                    .map(|p| CaseMeshPatchDto {
                        name: p.name().unwrap_or_default().to_string(),
                        patchType: p.patchType().unwrap_or_default().to_string(),
                        nFaces: p.nFaces(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let fields = sn
            .fields()
            .map(|it| {
                it.iter()
                    .map(|f| CaseFieldEntryDto {
                        name: f.name().unwrap_or_default().to_string(),
                        fieldClass: f.fieldClass().unwrap_or_default().to_string(),
                        dimensions: f.dimensions().unwrap_or_default().to_string(),
                        internalFieldRaw: f.internalFieldRaw().unwrap_or_default().to_string(),
                        isNonUniform: f.isNonUniform(),
                        nonUniformCount: f.nonUniformCount(),
                        patchBcs: f
                            .patchBcs()
                            .map(|pbcIt| {
                                pbcIt
                                    .iter()
                                    .map(|pb| CasePatchFieldBcDto {
                                        patchName: pb.patchName().unwrap_or_default().to_string(),
                                        bcType: pb.bcType().unwrap_or_default().to_string(),
                                        matchedKey: pb.matchedKey().unwrap_or_default().to_string(),
                                        isNonUniform: pb.isNonUniform(),
                                        nonUniformCount: pb.nonUniformCount(),
                                        params: readKvVec(pb.params()),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();

        CaseSnapshotDto {
            solverId: sn.solverId().unwrap_or_default().to_string(),
            turbulenceId: sn.turbulenceId().unwrap_or_default().to_string(),
            materialId: sn.materialId().unwrap_or_default().to_string(),
            operatingTempK: sn.operatingTempK(),
            hasOperatingTemp: sn.hasOperatingTemp(),
            gravity,
            hasGravity,
            nProcs: sn.nProcs(),
            endTime: sn.endTime(),
            deltaT: sn.deltaT(),
            writeInterval: sn.writeInterval(),
            startFrom: sn.startFrom().unwrap_or_default().to_string(),
            startTime: sn.startTime(),
            stopAt: sn.stopAt().unwrap_or_default().to_string(),
            writeControl: sn.writeControl().unwrap_or_default().to_string(),
            writeFormat: sn.writeFormat().unwrap_or_default().to_string(),
            writePrecision: sn.writePrecision(),
            writeCompression: sn.writeCompression(),
            timeFormat: sn.timeFormat().unwrap_or_default().to_string(),
            hasPolymesh: sn.hasPolymesh(),
            decomposed: sn.decomposed(),
            processorCount: sn.processorCount(),
            nCells: sn.nCells(),
            nFaces: sn.nFaces(),
            nInternalFaces: sn.nInternalFaces(),
            nPoints: sn.nPoints(),
            patches,
            fields,
            systemEntries: readKvVec(sn.systemEntries()),
            constantEntries: readKvVec(sn.constantEntries()),
            notes: readStrVec(sn.notes()),
            dictsHash: sn.dictsHash(),
            polyMeshHash: sn.polyMeshHash(),
            stlFiles: readStrVec(sn.stlFiles()),
        }
    });

    Ok(ComputeRpcReply {
        ok: root.ok(),
        httpStatus: root.httpStatus(),
        errorMsg: root.errorMsg().unwrap_or_default().to_string(),
        wslAvailable: root.wslAvailable(),
        activePtys: root.activePtys(),
        jobRunning: root.jobRunning(),
        jobPid: root.jobPid(),
        jobStopped: root.jobStopped(),
        caseDir: root.caseDir().unwrap_or_default().to_string(),
        root: root.root().unwrap_or_default().to_string(),
        relPath: root.relPath().unwrap_or_default().to_string(),
        content: root.content().unwrap_or_default().to_string(),
        material: root.material().unwrap_or_default().to_string(),
        nu: root.nu(),
        bytesWritten: root.bytesWritten(),
        filesUnpacked: root.filesUnpacked(),
        lfOnly: root.lfOnly(),
        distros: readStrVec(root.distros()),
        solvers: readStrVec(root.solvers()),
        filesWritten: readStrVec(root.filesWritten()),
        tutorials: readStrVec(root.tutorials()),
        payloadBytes: root.payloadBytes().map(|v| v.bytes().to_vec()).unwrap_or_default(),
        installs,
        capabilities,
        cases,
        treeEntries,
        snapshot,
        validatedRaw: root.validatedRaw().unwrap_or_default().to_string(),
        processes: root
            .processes()
            .map(|v| {
                v.iter()
                    .map(|p| ActiveProcessDto {
                        pid: p.pid(),
                        pgid: p.pgid(),
                        source: p.source().unwrap_or_default().to_string(),
                        name: p.name().unwrap_or_default().to_string(),
                        command: p.command().unwrap_or_default().to_string(),
                        cpuPct: p.cpuPct(),
                        ramMb: p.ramMb(),
                        elapsed: p.elapsed().unwrap_or_default().to_string(),
                        ranks: p.ranks(),
                        childRanks: p
                            .childRanks()
                            .map(|cv| {
                                cv.iter()
                                    .map(|rk| ActiveProcessRankDto {
                                        pid: rk.pid(),
                                        rankIdx: rk.rankIdx(),
                                        cpuPct: rk.cpuPct(),
                                        ramMb: rk.ramMb(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
        totalHostRamMb: root.totalHostRamMb(),
        totalWslRamMb: root.totalWslRamMb(),
        totalWslCpuPct: root.totalWslCpuPct(),
        issues: root
            .issues()
            .map(|v| {
                v.iter()
                    .map(|it| {
                        let sev = match it.severity().unwrap_or_default() {
                            "error" => ValidationSeverity::Error,
                            "warning" => ValidationSeverity::Warning,
                            _ => ValidationSeverity::Info,
                        };
                        let title = it.title().unwrap_or_default();
                        let detail = it.detail().unwrap_or_default();
                        let msg = if detail.is_empty() {
                            title.to_string()
                        } else if title.is_empty() {
                            detail.to_string()
                        } else {
                            format!("{title}: {detail}")
                        };
                        ValidationIssue {
                            severity: sev,
                            code: it.code().unwrap_or_default().to_string(),
                            message: msg,
                            patchName: None,
                            targetGroupId: None,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default(),
        monitors: root
            .monitors()
            .map(|v| {
                v.iter()
                    .map(|m| CaseMonitorEntryDto {
                        name: m.name().unwrap_or_default().to_string(),
                        series: m
                            .series()
                            .map(|sv| {
                                sv.iter()
                                    .map(|s| CaseMonitorSeriesDto {
                                        name: s.name().unwrap_or_default().to_string(),
                                        times: s.times().map(|t| t.iter().collect()).unwrap_or_default(),
                                        values: s.values().map(|val| val.iter().collect()).unwrap_or_default(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default(),
    })
}

pub fn encodePtyClientFrame(frame: &PtyClientFrame) -> Vec<u8> {
    let mut fbb = flatbuffers::FlatBufferBuilder::with_capacity(128);
    let (kind, data, command, cols, rows) = match frame {
        PtyClientFrame::Input(s) => (fb::PtyClientKind::Input, optStr(&mut fbb, s), None, 120, 32),
        PtyClientFrame::Line(c) => (fb::PtyClientKind::Line, None, optStr(&mut fbb, c), 120, 32),
        PtyClientFrame::Resize { cols, rows } => (fb::PtyClientKind::Resize, None, None, *cols, *rows),
        PtyClientFrame::CtrlC => (fb::PtyClientKind::CtrlC, None, None, 120, 32),
    };
    let off = fb::PtyClientWireFb::create(
        &mut fbb,
        &fb::PtyClientWireFbArgs { kind, data, command, cols, rows },
    );
    fbb.finish(off, None);
    fbb.finished_data().to_vec()
}

pub fn decodePtyServerFrame(bytes: &[u8]) -> Result<PtyServerFrame, String> {
    let root = flatbuffers::root::<fb::PtyServerWireFb>(bytes)
        .map_err(|e| format!("Invalid PtyServerWireFb: {e}"))?;
    match root.kind() {
        fb::PtyServerKind::Data => Ok(PtyServerFrame::Data(
            root.bytes().map(|v| v.bytes().to_vec()).unwrap_or_default(),
        )),
        fb::PtyServerKind::Ready => Ok(PtyServerFrame::Ready {
            distro: root.distro().unwrap_or_default().to_string(),
        }),
        _ => Ok(PtyServerFrame::Exit {
            message: root.message().unwrap_or_default().to_string(),
        }),
    }
}

pub fn decodeTelemetryFrame(bytes: &[u8]) -> Result<TelemetryFrame, String> {
    let root = flatbuffers::root::<fb::TelemetryWireFb>(bytes)
        .map_err(|e| format!("Invalid TelemetryWireFb: {e}"))?;
    match root.kind() {
        fb::TelemetryKind::Started => Ok(TelemetryFrame::Started {
            command: root.command().unwrap_or_default().to_string(),
            pid: root.pid(),
        }),
        fb::TelemetryKind::Log => Ok(TelemetryFrame::Log {
            line: root.line().unwrap_or_default().to_string(),
        }),
        fb::TelemetryKind::Sample => Ok(TelemetryFrame::Sample(TelemetrySample {
            iteration: root.iteration(),
            p: root.p(),
            ux: root.ux(),
            uy: root.uy(),
            uz: root.uz(),
            k: root.k(),
            omega: root.omega(),
            energy: root.energy(),
            residuals: root
                .residuals()
                .map(|v| {
                    v.iter()
                        .map(|r| ResidualEntryDto {
                            field: r.field().unwrap_or_default().to_string(),
                            initial: r.initial(),
                            finalVal: r.finalVal(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })),
        fb::TelemetryKind::CheckMesh => Ok(TelemetryFrame::CheckMesh {
            ok: root.checkOk(),
            failedChecks: root.checkFailed(),
            maxNonOrtho: root.maxNonOrtho(),
            maxSkewness: root.maxSkewness(),
            maxAspectRatio: root.maxAspectRatio(),
        }),
        _ => Ok(TelemetryFrame::Finished {
            exitCode: root.exitCode(),
            cancelled: root.cancelled(),
        }),
    }
}
