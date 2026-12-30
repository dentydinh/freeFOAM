
mod appCommands;
mod appHashGate;
mod appMesh;
use appMesh::sanitizeSolidName;
mod appNet;
mod appViewport;
mod uiAuditCapture;

use crate::gpu::DisplayMode;
use crate::gpu::camera::{CameraViewHistory, OrbitCamera};
use crate::gpu::viewportRenderer::{
    CaptureBackgroundMode, CaptureRequest, MAX_SECTION_PLANES, PAL_HIDDEN, PAL_HOVERED,
    PAL_SELECTED, PAL_TRANSLUCENT, PAL_VISIBLE, PendingBodyUpload, ViewportGpuResources,
    ViewportPaintCallback, ViewportShared,
};
use crate::net::{ClusterBridge, EndpointConfig, NetCmd, NetEvent};
use crate::selection::{
    BoxSel, BoxSelMode, MeasureResult, NamedPatchManager, OsnapEngine, ProbeHit, SceneTopologyCache,
};
use crate::ui::bcBadges::{BcBadgeItem, showBcBadges};
use crate::cadToolState::{
    ActiveCadTool, CadMassReport, CadToolState, CompassUcs, MoveAxisMode, MoveKind,
    PullKind, SelectionBucket, SketchEntity2D, SketchShapeKind, SplitPlanePreset,
};
use crate::ui::bottomDock::{PlotTab, PlotWindowAction, PlotWindowState, showPlotWindow};
use crate::ui::cadToolHud::{CadHudContext, showCadToolHuds};
use crate::ui::caseBrowser::{CaseBrowserAction, CaseBrowserState, showFloatingCaseBrowser};
use crate::ui::dialogs::{DialogId, DialogManager};
use crate::ui::importDialog::{PreImportAction, PreImportState, showPreImportDialog};
use crate::ui::inspector::{
    InspectorEvents, InspectorState, InspectorTarget, showCalculatorsWindow, showInspector,
};
use crate::ui::bcPopup::{BcPopupState, showBoundaryConditionsPopup};
use crate::ui::materialPopup::{MaterialPopupState, showMaterialSetupPopup};
use freeFOAMProtocol::MaterialThermoConfig;
use crate::ui::meshPopup::{MeshEditorTab, MeshPopupContext, showExtrudeMeshDialog, showMeshEditorDialog};
use crate::ui::newCaseWizard::{
    NewCaseWizardState, WizardCreationMode, showNewCaseWizard,
};
use crate::ui::remoteSyncDialog::{RemoteSyncDialogState, showRemoteSyncDialog};
use crate::ui::screenCapture::{
    CaptureOutputMode, PendingCaptureDelivery, ScreenCaptureState, finalizeCaptureDelivery,
    localTimestampString, sanitizeCaptureFileName, showScreenCaptureDialog,
};
use crate::ui::toolCommands::ToolAction;
use crate::ui::toolPalette::{ToolPaletteContext, ToolPaletteState, showToolPalette};
use crate::ui::graphicsPopup::{GraphicsTab, showGraphicsPopup};
use crate::ui::settings::{
    AppSettings, GpuDiagnosticsSnapshot, GraphicsSettings, LightingMode, MousePreset,
    SettingsCategory, SettingsEvents, showSettingsWindow,
};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::{Tokens, WorkspaceTab};
use crate::ui::titlebar::{TITLEBAR_H, showTitlebar};
use crate::ui::tree::{
    HistoryAction, MeshTreeContext, TreeGroupAction, TreeState, showFloatingTree,
};
use crate::ui::wslConsole::{WslConsoleState, ConsoleLine, showWslConsole};
use crate::ui::uiKit::{self, DropdownWidth, ToolWindowSpec, UiDensity, UiMetrics};
use crate::ui::viewportHud::{
    HudExtras, MeshingGuideOverlay, QuickNamedPatchOutcome, QuickNamedPatchState, SelectMode,
    drawMeshingGuidesOverlay, paintMarqueeBox, showQuickNamedPatchPopup, showViewportHuds,
};
use egui::{Margin, RichText, Sense, Stroke};
use freeFOAMProtocol::{
    CaseDictEditDto, CaseIntegrityState, CaseMesherSpecDto, ColorPaletteRegistry,
    GeometryAssociativityTable, LogDiagnosisEngine, PhysicsSchemaRegistry, SkinMeshBuffers,
    SkinPatchStats, ValidationIssue, ValidationSeverity, validateSetupInMemory,
};
use freeFOAMProtocol::rpc::{
    CfDomainMode, CfObjectKind, CfPatchCellRetention,
    Extrude2DMode, FlowDomainMode, OpenFoamFlavor,
    PatchRefinementConfig, SurfaceZoneRole, VolumeZoneRole,
};
use freeFOAMProtocol::{
    BodyRecord, CadOpCodeSpec, CadOpParamsSpec, CadRpcKindSpec, CadRpcMeta, CadRpcRequestSpec,
    CadmChunk, FieldBcConfig, HistoryOp, LivePhaseSpec, LoadedMeshKind, MeshObjectState,
    MeshPatchRecord, MeshSetupConfig, MesherKind, NamedPatchGroup, PatchBc, PatchInfo, PatchRole,
    PhysicsSetupState, ProjectCameraState, ProjectMetadata, ProjectSolverConfig, SectionPlaneSpec,
    ActiveProcessDto, ServerStatus, SketchEntityInput, TelemetrySample, encodeCadRpcRequest,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SKIN_BODY_ID: u32 = 900_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EngineLogSeverity {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EngineLogFilter {
    All,
    Errors,
    Smlib,
    Commands,
}

#[derive(Debug, Clone)]
pub(super) struct EngineErrorItem {
    pub source: String,
    pub message: String,
    pub timestamp: String,
    pub unread: bool,
    pub severity: EngineLogSeverity,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct CaseDirtyMask {
    pub controlDict: bool,
    pub decomposePar: bool,
    pub fvSchemes: bool,
    pub fvSolution: bool,
    pub turbulence: bool,
    pub gravity: bool,
    pub initialFields: bool,
}

impl CaseDirtyMask {
    pub fn all() -> Self {
        Self {
            controlDict: true,
            decomposePar: true,
            fvSchemes: true,
            fvSolution: true,
            turbulence: true,
            gravity: true,
            initialFields: true,
        }
    }

    pub fn any(self) -> bool {
        self.controlDict
            || self.decomposePar
            || self.fvSchemes
            || self.fvSolution
            || self.turbulence
            || self.gravity
            || self.initialFields
    }

    pub fn merge(&mut self, other: Self) {
        self.controlDict |= other.controlDict;
        self.decomposePar |= other.decomposePar;
        self.fvSchemes |= other.fvSchemes;
        self.fvSolution |= other.fvSolution;
        self.turbulence |= other.turbulence;
        self.gravity |= other.gravity;
        self.initialFields |= other.initialFields;
    }
}

pub struct FreeFoamApp {
    settings: AppSettings,
    bootGraphics: GraphicsSettings,
    gpuDiag: GpuDiagnosticsSnapshot,
    showGraphicsWin: bool,
    graphicsTab: GraphicsTab,
    lastFrameMs: f32,
    showSettingsWin: bool,
    settingsCat: SettingsCategory,
    activeDock: Option<WorkspaceTab>,
    fileMenuOpen: bool,
    appliedStyleKey: Option<(bool, WorkspaceTab, u32)>,
    exitRequested: bool,

    showTree: bool,
    showInspectorWin: bool,
    showCalculatorsWin: bool,
    showPlotWin: bool,
    popupBringToFront: Option<&'static str>,
    showPtyBar: bool,
    showGrid: bool,
    showCaseBrowser: bool,
    showOriginTriad: bool,
    showBcBadges: bool,
    plotTab: PlotTab,
    treeState: TreeState,
    caseBrowser: CaseBrowserState,
    dialogs: DialogManager,
    wslConsole: WslConsoleState,

    projectName: String,
    activeCaseDir: Option<String>,
    sourceCadPath: Option<String>,
    sourceHash: Option<String>,
    chainHash: Option<String>,
    servers: ServerStatus,
    net: ClusterBridge,
    lastEndpoints: EndpointConfig,
    lastEngineCfg: (usize, u32),
    engineMeshLoaded: bool,
    bodies: Vec<BodyRecord>,
    nextBodyId: u32,
    patches: Vec<PatchInfo>,
    skinPatches: Vec<PatchInfo>,
    namedGroups: Vec<NamedPatchGroup>,
    meshObject: Option<MeshObjectState>,
    meshSetup: MeshSetupConfig,
    meshLocCache: Option<([f64; 3], usize, bool)>,
    showMeshSetupWin: bool,
    showExtrudeMeshWin: bool,
    bcPopup: BcPopupState,
    materialPopup: MaterialPopupState,
    materialThermo: MaterialThermoConfig,
    meshEditorTab: MeshEditorTab,
    newCaseWizard: NewCaseWizardState,
    remoteSyncDialog: RemoteSyncDialogState,
    screenCapture: ScreenCaptureState,
    lastViewportPx: [u32; 2],
    caseSyncDirtyAt: Option<Instant>,
    meshSyncDirtyAt: Option<Instant>,
    blockMeshFresh: bool,
    activeJobKind: u8,
    selectedMeshPatch: Option<u32>,
    bcBadgesCache: Vec<BcBadgeItem>,
    history: Vec<HistoryOp>,
    historyCadHidden: bool,
    rollbackIndex: usize,
    nextOpId: u32,
    activeSketchGroupId: Option<u32>,
    pendingReplayQueue: VecDeque<(u32, CadOpCodeSpec, Vec<u8>)>,
    activeReplayTargetOpId: Option<u32>,
    selectedFace: u32,
    selectedFaces: BTreeSet<u32>,
    lastNonEmptySelection: BTreeSet<u32>,
    selectedGroup: Option<u32>,
    hoveredFace: u32,
    hoveredFaces: BTreeSet<u32>,
    selectMode: SelectMode,
    pendingPickOp: u8,
    boxDragStart: Option<egui::Pos2>,
    boxDragCurrent: Option<egui::Pos2>,
    boxDragOp: u8,
    preImport: Option<PreImportState>,
    cadBboxMin: [f32; 3],
    cadBboxMax: [f32; 3],
    meshBboxMin: [f32; 3],
    meshBboxMax: [f32; 3],
    hasMeshBbox: bool,
    lastCursorWorld: Option<[f32; 3]>,
    etagHex: String,

    camera: OrbitCamera,
    cameraHistory: CameraViewHistory,
    activeOrbitPivot: Option<glam::Vec3>,
    displayMode: DisplayMode,
    section: SectionPlaneSpec,
    primarySectionMuted: bool,
    extraSections: Vec<SectionPlaneSpec>,
    sectionHudDrag: egui::Vec2,
    sectionHudBottomY: f32,
    sectionDragging: bool,
    activeSliceGen: u64,
    sliceBusyStarted: Option<Instant>,
    showCad: bool,
    showSkinMesh: bool,
    loadedMeshKind: LoadedMeshKind,
    skinWireframeOnly: bool,
    showCadEdgesOverMesh: bool,
    showOnlyCutLayer: bool,
    translucentFaces: BTreeSet<u32>,
    toolPalette: ToolPaletteState,
    cadTool: CadToolState,
    probeMode: bool,
    probeHit: Option<ProbeHit>,
    measureMode: bool,
    measurePickA: Option<(u32, [f32; 3])>,
    measureResult: Option<MeasureResult>,
    boxZoomMode: bool,
    boxZoomDrag: Option<(egui::Pos2, egui::Pos2)>,
    pickLocationInMeshMode: bool,
    selectedEdgeIdx: Option<usize>,
    selectedVertexIdx: Option<usize>,
    crinkleMode: bool,
    meshLoadPending: bool,
    associativity: GeometryAssociativityTable,
    skinFaceIdOffset: u32,
    crinkleFaceId: u32,
    gpuShared: Arc<Mutex<ViewportShared>>,

    schema: PhysicsSchemaRegistry,
    colorPalettes: ColorPaletteRegistry,
    uiAudit: Option<uiAuditCapture::UiAuditRunner>,
    physicsSetup: PhysicsSetupState,
    topology: SceneTopologyCache,
    inspectorTarget: InspectorTarget,
    inspectorState: InspectorState,
    quickNamedPatch: QuickNamedPatchState,
    angleSelectDeg: f32,
    pickThroughXray: bool,
    depthPeelHits: Vec<u32>,
    depthPeelCursor: usize,
    validationIssues: Vec<ValidationIssue>,
    discoveredSolversRequested: bool,
    discoveredWslDistros: Vec<String>,
    discoveredOfInstalls: Vec<freeFOAMProtocol::OpenFoamInstall>,
    engineValidationIssues: Vec<ValidationIssue>,
    caseMonitors: Vec<freeFOAMProtocol::CaseMonitorEntryDto>,
    lastMonitorsPollAt: Option<Instant>,
    lastFeatureAngleByKey: HashMap<String, f64>,
    caseStlFiles: Vec<String>,
    ofCapabilities: freeFOAMProtocol::OpenFoamCapabilities,
    ofInstallsProbed: bool,
    recentJobLogs: Vec<String>,
    solverCfg: ProjectSolverConfig,
    solverRunning: bool,
    cadBusy: Option<(String, Instant)>,
    liveDragInFlight: bool,
    liveTxnActive: bool,
    pendingLiveOp: Option<(CadOpCodeSpec, CadOpParamsSpec)>,
    pendingLiveCommit: Option<(CadOpCodeSpec, CadOpParamsSpec, String)>,
    lastLiveSentBytes: Vec<u8>,
    pendingCadTab: bool,
    pendingCadShiftTab: bool,
    pendingCadSpace: bool,
    telemetry: Vec<TelemetrySample>,
    resPressureLabel: String,
    resTurbLabel: String,
    resEnergyLabel: String,
    plotState: PlotWindowState,
    activeProcesses: Vec<ActiveProcessDto>,
    totalHostRamMb: f64,
    totalWslRamMb: f64,
    totalWslCpuPct: f64,
    lastProcessPollAt: Option<Instant>,
    watchedResidualCase: String,
    activityLog: Vec<String>,
    engineErrors: VecDeque<EngineErrorItem>,
    engineLogFilter: EngineLogFilter,
    pendingFacePickPoint: Option<(u32, [f64; 3])>,
    errorToastUntil: Option<Instant>,
    splashStartedAt: Option<Instant>,
    renameGroupModal: Option<(u32, String)>,
    renameBodyModal: Option<(u32, String)>,
    mergeGroupsModal: Option<(Vec<u32>, String, String)>,
    pendingMesherSpecAfterStl: Option<(String, freeFOAMProtocol::CaseMesherSpecDto)>,
    pendingMeshJobAfterDicts: Option<(String, String, u8)>,
    pendingSolverJobAfterPatch: Option<String>,
    pendingImportCadPaths: Vec<PathBuf>,
    caseDirtyMask: CaseDirtyMask,
    lastAppliedDictsHash: u64,
    lastEngineDictsHash: u64,
    lastLoadedPolyMeshHash: Option<u64>,
    loadedGpuPolyMeshHash: Option<u64>,
    lastServerPolyMeshHash: u64,
    meshDiskOutdated: bool,
    autoLoadMeshAfterMeshing: bool,
    gracefulStopPending: bool,
    engineBlockMeshSummary: Option<([f64; 3], [f64; 3], [u32; 3], u64)>,
    openInspectors: Vec<InspectorTarget>,
    inspectorBringToFront: Option<InspectorTarget>,
    lastOsClipSeq: u32,
    caseIntegrity: CaseIntegrityState,
    meshStaleVsCad: bool,
    decompStale: bool,
    hasProcessorDirs: bool,
}

impl FreeFoamApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::ui::fonts::install(&cc.egui_ctx);
        let mut gpuDiag = GpuDiagnosticsSnapshot::default();
        if let Some(wgpuState) = cc.wgpu_render_state.as_ref() {
            gpuDiag = GpuDiagnosticsSnapshot::fromRenderState(wgpuState);
            let gpuRes = ViewportGpuResources::new(&wgpuState.device, wgpuState.target_format);
            wgpuState.renderer.write().callback_resources.insert(gpuRes);
        }

        let gpuShared = ViewportShared::new();
        let settings = AppSettings::default();
        let initDarkMode = settings.darkMode;
        let bootGraphics = settings.graphics.clone();
        let mut servers = ServerStatus::default();
        let endpointCfg = buildEndpointConfig(&settings);
        servers.cadServerUrl = endpointCfg.engineUrl.clone();
        servers.computeServerUrl = endpointCfg.computeUrl.clone();
        let net = ClusterBridge::spawn(cc.egui_ctx.clone(), endpointCfg.clone());
        let lastEndpoints = endpointCfg;
        let lastEngineCfg = (settings.engineThreads, settings.idleUnloadMin);
        let _ = crate::ui::uiKit::brandLogoTexture(&cc.egui_ctx);
        Self {
            settings,
            bootGraphics,
            gpuDiag,
            showGraphicsWin: false,
            graphicsTab: GraphicsTab::Rendering,
            lastFrameMs: 16.6,
            showSettingsWin: false,
            settingsCat: SettingsCategory::Appearance,
            activeDock: None,
            fileMenuOpen: false,
            appliedStyleKey: None,
            exitRequested: false,
            showTree: true,
            showInspectorWin: false,
            showCalculatorsWin: false,
            showPlotWin: false,
            popupBringToFront: None,
            showPtyBar: true,
            showGrid: true,
            showCaseBrowser: false,
            showOriginTriad: true,
            showBcBadges: true,
            plotTab: PlotTab::Residuals,
            treeState: TreeState::default(),
            caseBrowser: CaseBrowserState::default(),
            dialogs: DialogManager::default(),
            wslConsole: WslConsoleState::default(),

            projectName: "Untitled".into(),
            activeCaseDir: None,
            sourceCadPath: None,
            sourceHash: None,
            chainHash: None,
            servers,
            net,
            lastEndpoints,
            lastEngineCfg,
            engineMeshLoaded: false,
            bodies: Vec::new(),
            nextBodyId: 1,
            patches: Vec::new(),
            skinPatches: Vec::new(),
            namedGroups: Vec::new(),
            meshObject: None,
            meshSetup: MeshSetupConfig::default(),
            meshLocCache: None,
            showMeshSetupWin: false,
            showExtrudeMeshWin: false,
            bcPopup: BcPopupState::default(),
            materialPopup: MaterialPopupState::default(),
            materialThermo: MaterialThermoConfig::default(),
            meshEditorTab: MeshEditorTab::BaseGrid,
            newCaseWizard: NewCaseWizardState::default(),
            remoteSyncDialog: RemoteSyncDialogState::default(),
            screenCapture: ScreenCaptureState::default(),
            lastViewportPx: [1920, 1080],
            caseSyncDirtyAt: None,
            meshSyncDirtyAt: None,
            blockMeshFresh: false,
            activeJobKind: 0,
            selectedMeshPatch: None,
            bcBadgesCache: Vec::new(),
            history: Vec::new(),
            historyCadHidden: false,
            rollbackIndex: 0,
            nextOpId: 1,
            activeSketchGroupId: None,
            pendingReplayQueue: VecDeque::new(),
            activeReplayTargetOpId: None,
            selectedFace: 0,
            selectedFaces: BTreeSet::new(),
            lastNonEmptySelection: BTreeSet::new(),
            selectedGroup: None,
            hoveredFace: 0,
            hoveredFaces: BTreeSet::new(),
            selectMode: SelectMode::Face,
            pendingPickOp: 0,
            boxDragStart: None,
            boxDragCurrent: None,
            boxDragOp: 0,
            preImport: None,
            cadBboxMin: [-1.0, -1.0, -1.0],
            cadBboxMax: [1.0, 1.0, 1.0],
            meshBboxMin: [-1.0, -1.0, -1.0],
            meshBboxMax: [1.0, 1.0, 1.0],
            hasMeshBbox: false,
            lastCursorWorld: None,
            etagHex: "--------".into(),

            camera: OrbitCamera::default(),
            cameraHistory: CameraViewHistory::default(),
            activeOrbitPivot: None,
            displayMode: DisplayMode::ShadedWithEdges,
            section: SectionPlaneSpec::default(),
            primarySectionMuted: false,
            extraSections: Vec::new(),
            sectionHudDrag: egui::Vec2::ZERO,
            sectionHudBottomY: 0.0,
            sectionDragging: false,
            activeSliceGen: 0,
            sliceBusyStarted: None,
            showCad: true,
            showSkinMesh: true,
            loadedMeshKind: LoadedMeshKind::None,
            skinWireframeOnly: false,
            showCadEdgesOverMesh: false,
            showOnlyCutLayer: false,
            translucentFaces: BTreeSet::new(),
            toolPalette: ToolPaletteState::default(),
            cadTool: CadToolState::default(),
            probeMode: false,
            probeHit: None,
            measureMode: false,
            measurePickA: None,
            measureResult: None,
            boxZoomMode: false,
            boxZoomDrag: None,
            pickLocationInMeshMode: false,
            selectedEdgeIdx: None,
            selectedVertexIdx: None,
            crinkleMode: false,
            meshLoadPending: false,
            associativity: GeometryAssociativityTable::default(),
            skinFaceIdOffset: 0,
            crinkleFaceId: 0,
            gpuShared,

            schema: PhysicsSchemaRegistry::loadWithOverrides(None),
            colorPalettes: ColorPaletteRegistry::loadDefault(),
            uiAudit: uiAuditCapture::UiAuditRunner::fromEnv(initDarkMode),
            physicsSetup: PhysicsSetupState::default(),
            topology: SceneTopologyCache::default(),
            inspectorTarget: InspectorTarget::None,
            inspectorState: InspectorState::default(),
            quickNamedPatch: QuickNamedPatchState::default(),
            angleSelectDeg: 30.0,
            pickThroughXray: true,
            depthPeelHits: Vec::new(),
            depthPeelCursor: 0,
            validationIssues: Vec::new(),
            discoveredSolversRequested: false,
            discoveredWslDistros: Vec::new(),
            discoveredOfInstalls: Vec::new(),
            engineValidationIssues: Vec::new(),
            caseMonitors: Vec::new(),
            lastMonitorsPollAt: None,
            lastFeatureAngleByKey: HashMap::new(),
            caseStlFiles: Vec::new(),
            ofCapabilities: freeFOAMProtocol::OpenFoamCapabilities::default(),
            ofInstallsProbed: false,
            recentJobLogs: Vec::new(),
            solverCfg: ProjectSolverConfig::default(),
            solverRunning: false,
            cadBusy: None,
            liveDragInFlight: false,
            liveTxnActive: false,
            pendingLiveOp: None,
            pendingLiveCommit: None,
            lastLiveSentBytes: Vec::new(),
            pendingCadTab: false,
            pendingCadShiftTab: false,
            pendingCadSpace: false,
            telemetry: Vec::new(),
            resPressureLabel: "p".into(),
            resTurbLabel: "omega".into(),
            resEnergyLabel: "h".into(),
            plotState: PlotWindowState::default(),
            activeProcesses: Vec::new(),
            totalHostRamMb: 0.0,
            totalWslRamMb: 0.0,
            totalWslCpuPct: 0.0,
            lastProcessPollAt: None,
            watchedResidualCase: String::new(),
            activityLog: vec!["[init] freeFOAM Studio initialized (empty workspace).".into()],
            engineErrors: VecDeque::new(),
            engineLogFilter: EngineLogFilter::All,
            pendingFacePickPoint: None,
            errorToastUntil: None,
            splashStartedAt: if std::env::var_os("FREEFOAM_UI_AUDIT_DIR").is_some() {
                None
            } else {
                Some(Instant::now())
            },
            renameGroupModal: None,
            renameBodyModal: None,
            mergeGroupsModal: None,
            pendingMesherSpecAfterStl: None,
            pendingMeshJobAfterDicts: None,
            pendingSolverJobAfterPatch: None,
            pendingImportCadPaths: Vec::new(),
            caseDirtyMask: CaseDirtyMask::default(),
            lastAppliedDictsHash: 0,
            lastEngineDictsHash: 0,
            lastLoadedPolyMeshHash: None,
            loadedGpuPolyMeshHash: None,
            lastServerPolyMeshHash: 0,
            meshDiskOutdated: false,
            autoLoadMeshAfterMeshing: true,
            gracefulStopPending: false,
            engineBlockMeshSummary: None,
            openInspectors: Vec::new(),
            inspectorBringToFront: None,
            lastOsClipSeq: 0,
            caseIntegrity: CaseIntegrityState::default(),
            meshStaleVsCad: false,
            decompStale: false,
            hasProcessorDirs: false,
        }
    }

    fn resetWorkspace(&mut self) {
        self.projectName = "Untitled".into();
        self.sourceCadPath = None;
        self.sourceHash = None;
        self.chainHash = None;
        self.caseIntegrity = CaseIntegrityState::default();
        self.meshStaleVsCad = false;
        self.decompStale = false;
        self.hasProcessorDirs = false;
        self.bodies.clear();
        self.nextBodyId = 1;
        self.patches.clear();
        self.skinPatches.clear();
        self.namedGroups.clear();
        self.meshObject = None;
        self.meshLocCache = None;
        self.blockMeshFresh = false;
        self.activeJobKind = 0;
        self.selectedMeshPatch = None;
        self.bcBadgesCache.clear();
        self.engineMeshLoaded = false;
        self.topology.clear();
        self.history.clear();
        self.historyCadHidden = false;
        self.activeSketchGroupId = None;
        self.pendingReplayQueue.clear();
        self.activeReplayTargetOpId = None;
        self.meshLocCache = None;
        self.blockMeshFresh = false;
        self.activeJobKind = 0;
        self.telemetry.clear();
        self.rollbackIndex = 0;
        self.nextOpId = 1;
        self.selectedFace = 0;
        self.selectedFaces.clear();
        self.lastNonEmptySelection.clear();
        self.selectedGroup = None;
        self.hoveredFace = 0;
        self.hoveredFaces.clear();
        self.inspectorTarget = InspectorTarget::None;
        self.openInspectors.clear();
        self.inspectorBringToFront = None;
        self.meshSetup = Default::default();
        self.meshSyncDirtyAt = None;
        self.pendingMesherSpecAfterStl = None;
        self.pendingMeshJobAfterDicts = None;
        self.pendingSolverJobAfterPatch = None;
        self.pendingImportCadPaths.clear();
        self.materialThermo = MaterialThermoConfig::default();
        self.cadTool = CadToolState::default();
        self.bcPopup = BcPopupState::default();
        self.materialPopup = MaterialPopupState::default();
        self.liveDragInFlight = false;
        self.liveTxnActive = false;
        self.pendingLiveOp = None;
        self.pendingLiveCommit = None;
        self.lastLiveSentBytes.clear();
        self.watchedResidualCase.clear();
        self.renameGroupModal = None;
        self.renameBodyModal = None;
        self.mergeGroupsModal = None;
        self.engineValidationIssues.clear();
        self.caseMonitors.clear();
        self.lastMonitorsPollAt = None;
        self.lastFeatureAngleByKey.clear();
        self.caseStlFiles.clear();
        self.caseDirtyMask = CaseDirtyMask::default();
        self.lastAppliedDictsHash = 0;
        self.lastEngineDictsHash = 0;
        self.lastLoadedPolyMeshHash = None;
        self.loadedGpuPolyMeshHash = None;
        self.lastServerPolyMeshHash = 0;
        self.meshDiskOutdated = false;
        self.gracefulStopPending = false;
        self.engineBlockMeshSummary = None;
        self.quickNamedPatch.open = false;
        self.depthPeelHits.clear();
        self.depthPeelCursor = 0;
        self.validationIssues.clear();
        self.recentJobLogs.clear();
        self.physicsSetup = PhysicsSetupState::default();
        self.solverCfg = ProjectSolverConfig::default();
        self.boxDragStart = None;
        self.boxDragCurrent = None;
        self.preImport = None;
        self.cadBboxMin = [-1.0, -1.0, -1.0];
        self.cadBboxMax = [1.0, 1.0, 1.0];
        self.meshBboxMin = [-1.0, -1.0, -1.0];
        self.meshBboxMax = [1.0, 1.0, 1.0];
        self.hasMeshBbox = false;
        self.lastCursorWorld = None;
        self.caseSyncDirtyAt = None;
        self.treeState = TreeState::default();
        self.etagHex = "--------".into();
        self.solverRunning = false;
        self.cadBusy = None;
        self.section.enabled = false;
        self.showCad = true;
        self.showSkinMesh = true;
        self.loadedMeshKind = LoadedMeshKind::None;
        self.skinWireframeOnly = false;
        self.showCadEdgesOverMesh = false;
        self.showOnlyCutLayer = false;
        self.translucentFaces.clear();
        self.activeOrbitPivot = None;
        self.probeMode = false;
        self.probeHit = None;
        self.measureMode = false;
        self.measurePickA = None;
        self.measureResult = None;
        self.boxZoomMode = false;
        self.boxZoomDrag = None;
        self.pickLocationInMeshMode = false;
        self.selectedEdgeIdx = None;
        self.selectedVertexIdx = None;
        self.meshLoadPending = false;
        self.associativity.clear();
        self.skinFaceIdOffset = 0;
        self.crinkleFaceId = 0;
        self.extraSections.clear();
        self.primarySectionMuted = false;
        self.sliceBusyStarted = None;
        
        self.camera = OrbitCamera::default();
        if let Ok(mut shared) = self.gpuShared.lock() {
            shared.clearScene = true;
            shared.pendingUploads.clear();
            shared.removeBodyIds.clear();
            shared.pendingSkinUpload = None;
            shared.pendingSliceOverlayUpload = None;
        }
        self.net.send(NetCmd::MeshUnload);
        self.net.send(NetCmd::WatchCaseResiduals {
            caseDir: String::new(),
            solverId: String::new(),
            anchorToEnd: false,
        });
    }

    fn activeCacheDir(&self) -> String {
        if let Some(ref caseDir) = self.activeCaseDir {
            Path::new(caseDir)
                .join("freeFOAM")
                .join("cache")
                .display()
                .to_string()
        } else {
            self.settings.cacheDir.clone()
        }
    }

    fn ensureCaseSkeleton(caseDir: &Path) -> std::io::Result<()> {
        for rel in [
            "0",
            "constant",
            "system",
            "freeFOAM/cache/brep",
            "freeFOAM/cache/smb",
            "freeFOAM/cache/cadm",
        ] {
            std::fs::create_dir_all(caseDir.join(rel))?;
        }
        let foamMarker = caseDir.join("case.foam");
        if !foamMarker.exists() {
            std::fs::write(foamMarker, b"")?;
        }
        Ok(())
    }

    fn saveCaseProject(&mut self) -> Result<usize, String> {
        let Some(caseStr) = self.activeCaseDir.clone() else {
            return Err("No active Case directory selected.".into());
        };
        let caseDir = PathBuf::from(&caseStr);
        Self::ensureCaseSkeleton(&caseDir).map_err(|e| e.to_string())?;
        self.syncSolverCfgFromPhysics();

        let meta = ProjectMetadata {
            projectName: self.projectName.clone(),
            sourceCadPath: self.sourceCadPath.clone(),
            sourceHash: self.sourceHash.clone(),
            chainHash: self.chainHash.clone(),
            bodies: self.bodies.clone(),
            patches: self.patches.clone(),
            history: self.history.clone(),
            rollbackIndex: self.rollbackIndex,
            solver: self.solverCfg.clone(),
            camera: ProjectCameraState {
                target: self.camera.target.to_array(),
                distance: self.camera.distance,
                yaw: self.camera.yaw,
                pitch: self.camera.pitch,
                orthographic: self.camera.orthographic,
                displayMode: self.displayMode.asU32(),
            },
            section: self.section,
            showGrid: self.showGrid,
            showOriginTriad: self.showOriginTriad,
            namedGroups: self.namedGroups.clone(),
            physicsSetup: self.physicsSetup.clone(),
        };

        let projPath = caseDir.join("freeFOAM").join("project.ffproj");
        let saved = meta.saveToFile(&projPath).map_err(|e| e.to_string())?;
        self.saveCurrentGeomStateSnapshot();
        self.refreshCaseIntegrity();
        self.saveCaseIntegrityToCache();
        self.dumpSetupTomlMirrors();
        Ok(saved)
    }

    fn roleIdToPatchRole(roleId: &str) -> PatchRole {
        match roleId {
            "inlet" => PatchRole::Inlet,
            "outlet" => PatchRole::Outlet,
            "symmetry" | "empty" | "wedge" => PatchRole::Symmetry,
            "interface" | "cyclicAMI" => PatchRole::Interface,
            "fluidBody" => PatchRole::FluidBody,
            "solidBody" => PatchRole::SolidBody,
            "refinementZone" => PatchRole::RefinementZone,
            _ => PatchRole::Wall,
        }
    }

    fn syncSolverCfgFromPhysics(&mut self) {
        self.solverCfg.solver = self.physicsSetup.solverId.clone();
        self.solverCfg.turbulence = self.physicsSetup.turbulenceId.clone();
        self.solverCfg.materialName = self.physicsSetup.materialId.clone();
        self.solverCfg.endTime = self.physicsSetup.endTime;
        self.solverCfg.deltaT = self.physicsSetup.deltaT;
        self.solverCfg.writeInterval = self.physicsSetup.writeInterval;
        self.solverCfg.nProcs = self.physicsSetup.nProcs;
    }

    fn syncGroupVisualsToPatches(&mut self) {
        let mut faceToGroup: HashMap<u32, usize> = HashMap::new();
        for (idx, g) in self.namedGroups.iter().enumerate() {
            for &fid in &g.faceIds {
                faceToGroup.insert(fid, idx);
            }
        }
        for p in &mut self.patches {
            if let Some(&gidx) = faceToGroup.get(&p.faceId) {
                let g = &self.namedGroups[gidx];
                p.color = g.color;
                if !g.visible {
                    p.visible = false;
                }
                p.suppressed = g.suppressed;
                p.name = g.name.clone();
                p.role = Self::roleIdToPatchRole(&g.roleId);
                p.isNamedPatch = true;
            } else if p.isNamedPatch {
                p.isNamedPatch = false;
                p.color = p.role.defaultRgba();
                p.name = format!("face_{}", p.faceId);
            }
        }
    }

    fn hasSkinMesh(&self) -> bool {
        self.engineMeshLoaded
            || self.meshObject.as_ref().is_some_and(|m| m.skinLoaded)
    }

    fn activeBcGroups(&self) -> Vec<NamedPatchGroup> {
        if let Some(mo) = &self.meshObject
            && !mo.patches.is_empty()
        {
            mo.patches
                .iter()
                .map(|mp| NamedPatchGroup {
                    id: mp.id,
                    name: mp.name.clone(),
                    roleId: mp.roleId.clone(),
                    faceIds: mp.faceId.into_iter().collect(),
                    faceSignatures: Vec::new(),
                    color: mp.color,
                    visible: mp.visible,
                    suppressed: mp.suppressed,
                    fieldBcs: mp.fieldBcs.clone(),
                })
                .collect()
        } else {
            self.namedGroups.clone()
        }
    }

    fn activeUnassignedCount(&self) -> usize {
        if self.meshObject.as_ref().is_some_and(|m| !m.patches.is_empty()) {
            0
        } else {
            NamedPatchManager::unassignedFaces(&self.patches, &self.namedGroups).len()
        }
    }

    fn activeFitBbox(&self) -> ([f32; 3], [f32; 3]) {
        let hasCad = !self.bodies.is_empty();
        if hasCad && self.hasMeshBbox && self.showSkinMesh && !self.skinWireframeOnly {
            let mn = glam::Vec3::from_array(self.cadBboxMin)
                .min(glam::Vec3::from_array(self.meshBboxMin))
                .to_array();
            let mx = glam::Vec3::from_array(self.cadBboxMax)
                .max(glam::Vec3::from_array(self.meshBboxMax))
                .to_array();
            (mn, mx)
        } else if hasCad {
            (self.cadBboxMin, self.cadBboxMax)
        } else if self.hasMeshBbox {
            (self.meshBboxMin, self.meshBboxMax)
        } else {
            (self.cadBboxMin, self.cadBboxMax)
        }
    }

    fn pushCameraHistory(&mut self) {
        self.cameraHistory.push(self.camera.snapshot());
    }

    fn openScreenCaptureDialog(&mut self) {
        self.screenCapture.viewportSizePx = [
            self.lastViewportPx[0].max(320),
            self.lastViewportPx[1].max(240),
        ];
        if self.screenCapture.label.trim().is_empty() {
            self.screenCapture.label = format!("View - {}", self.projectName);
        }
        self.screenCapture.includeGridAndAxes = self.showGrid || self.showOriginTriad;
        self.screenCapture.open = true;
    }

    fn fitSelectedOrAll(&mut self, forceAll: bool) {
        self.pushCameraHistory();
        if !forceAll && !self.selectedFaces.is_empty() {
            let fids: Vec<u32> = self.selectedFaces.iter().copied().collect();
            if let Some(sz) = self.topology.computeFacesSizing(&fids) {
                let mn = [sz.bmin.x as f32, sz.bmin.y as f32, sz.bmin.z as f32];
                let mx = [sz.bmax.x as f32, sz.bmax.y as f32, sz.bmax.z as f32];
                self.camera.fitBbox(mn, mx);
                return;
            }
        }
        let (mn, mx) = self.activeFitBbox();
        self.camera.fitBbox(mn, mx);
    }

    fn lookAtSelectedFace(&mut self) {
        let fid = if self.selectedFace != 0 {
            self.selectedFace
        } else if let Some(&first) = self.selectedFaces.iter().next() {
            first
        } else {
            return;
        };
        let (Some(&c), Some(&n)) = (
            self.topology.faceCentroids.get(&fid),
            self.topology.faceNormals.get(&fid),
        ) else {
            return;
        };
        let span = self
            .topology
            .faceBboxes
            .get(&fid)
            .map(|(mn, mx)| (glam::Vec3::from(*mx) - glam::Vec3::from(*mn)).length())
            .unwrap_or(0.5);
        self.pushCameraHistory();
        self.camera
            .lookAtNormal(glam::Vec3::from(c), glam::Vec3::from(n), span);
    }

    pub(super) fn activeSectionPlanes(&self) -> Vec<SectionPlaneSpec> {
        if !self.section.enabled {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(MAX_SECTION_PLANES);
        if !self.primarySectionMuted {
            out.push(self.section);
        }
        for p in &self.extraSections {
            if p.enabled && out.len() < MAX_SECTION_PLANES {
                out.push(*p);
            }
        }
        out
    }

    pub(super) fn packSectionUniforms(&self) -> ([[f32; 4]; MAX_SECTION_PLANES], u32) {
        let mut arr = [[0.0_f32; 4]; MAX_SECTION_PLANES];
        let active = self.activeSectionPlanes();
        let mut count = 0usize;
        for p in active.into_iter().take(MAX_SECTION_PLANES) {
            let n = glam::Vec3::from(p.normal).normalize_or_zero();
            if n.length_squared() < 1e-6 {
                continue;
            }
            let s = if p.flip { -1.0_f32 } else { 1.0_f32 };
            arr[count] = [n.x * s, n.y * s, n.z * s, p.offset * s];
            count += 1;
        }
        if self.cadTool.activeTool == ActiveCadTool::Sketch2D
            && self.cadTool.sketchOpts.sliceModel
            && count < MAX_SECTION_PLANES
        {
            let ucs = &self.cadTool.compass;
            let n = glam::Vec3::new(ucs.zAxis[0] as f32, ucs.zAxis[1] as f32, ucs.zAxis[2] as f32)
                .normalize_or_zero();
            if n.length_squared() > 0.5 {
                let o = glam::Vec3::new(
                    ucs.origin[0] as f32,
                    ucs.origin[1] as f32,
                    ucs.origin[2] as f32,
                );
                arr[count] = [n.x, n.y, n.z, o.dot(n)];
                count += 1;
            }
        }
        (arr, count as u32)
    }

    fn alignSectionToSelectedFace(&mut self, planeIdx: usize) {
        let fid = if self.selectedFace != 0 {
            self.selectedFace
        } else if let Some(&first) = self.selectedFaces.iter().next() {
            first
        } else {
            return;
        };
        let (Some(&c), Some(&n)) = (
            self.topology.faceCentroids.get(&fid),
            self.topology.faceNormals.get(&fid),
        ) else {
            return;
        };
        let nv = glam::Vec3::from(n).normalize_or_zero();
        if nv.length_squared() > 0.5 {
            self.section.enabled = true;
            let target = if planeIdx == 0 {
                Some(&mut self.section)
            } else {
                self.extraSections.get_mut(planeIdx - 1)
            };
            if let Some(p) = target {
                p.normal = nv.to_array();
                p.offset = glam::Vec3::from(c).dot(nv);
            }
            self.recomputeSectionSlice();
        }
    }

    fn allowedPickFaces(&self) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        let includeCad = self.showCad && self.selectMode != SelectMode::MeshPatch;
        let includeSkin = self.showSkinMesh
            && !(self.loadedMeshKind == LoadedMeshKind::BlockMesh && self.showCad)
            && !self.skinWireframeOnly;
        if includeCad {
            for p in &self.patches {
                if p.visible && !p.suppressed {
                    out.insert(p.faceId);
                }
            }
        }
        if includeSkin {
            for p in &self.skinPatches {
                if p.visible && !p.suppressed {
                    out.insert(p.faceId);
                }
            }
        }
        out
    }

    fn expandFacesBySelectMode(&self, rawHits: &[u32]) -> Vec<u32> {
        match self.selectMode {
            SelectMode::Face | SelectMode::Edge | SelectMode::Vertex | SelectMode::MeshPatch => {
                rawHits.to_vec()
            }
            SelectMode::NamedPatch => {
                let mut out = BTreeSet::new();
                for &fid in rawHits {
                    if let Some(gid) = NamedPatchManager::groupForFace(&self.namedGroups, fid)
                        && let Some(g) = self.namedGroups.iter().find(|g| g.id == gid)
                    {
                        for &gfid in &g.faceIds {
                            out.insert(gfid);
                        }
                    } else {
                        out.insert(fid);
                    }
                }
                out.into_iter().collect()
            }
            SelectMode::Body => {
                let mut bodyIds = BTreeSet::new();
                let mut unmapped = BTreeSet::new();
                for &fid in rawHits {
                    if let Some(bid) = self
                        .patches
                        .iter()
                        .chain(self.skinPatches.iter())
                        .find(|p| p.faceId == fid)
                        .map(|p| p.bodyId)
                        .or_else(|| self.topology.faceBody.get(&fid).copied())
                    {
                        bodyIds.insert(bid);
                    } else {
                        unmapped.insert(fid);
                    }
                }
                let mut out = unmapped;
                for p in self.patches.iter().chain(self.skinPatches.iter()) {
                    if p.visible && !p.suppressed && bodyIds.contains(&p.bodyId) {
                        out.insert(p.faceId);
                    }
                }
                out.into_iter().collect()
            }
        }
    }

    fn refreshValidationAndBadges(&mut self) {
        let bcGroups = self.activeBcGroups();
        let unassigned = self.activeUnassignedCount();
        let (fitMin, fitMax) = self.activeFitBbox();
        let bboxSpan = (!self.bodies.is_empty() || self.hasSkinMesh()).then_some([
            fitMax[0] - fitMin[0],
            fitMax[1] - fitMin[1],
            fitMax[2] - fitMin[2],
        ]);
        let _ = bboxSpan;
        self.validationIssues = validateSetupInMemory(&self.physicsSetup, &bcGroups, unassigned);
        for engIss in &self.engineValidationIssues {
            if !self.validationIssues.iter().any(|v| v.code == engIss.code && v.message == engIss.message) {
                self.validationIssues.push(engIss.clone());
            }
        }

        let pField = self
            .schema
            .solver(&self.physicsSetup.solverId)
            .map(|s| s.pressureField.as_str())
            .unwrap_or("p");

        let mut badges = Vec::new();
        let hasSkinPatchFaces = self.showSkinMesh
            && !self.skinWireframeOnly
            && self
                .meshObject
                .as_ref()
                .is_some_and(|mo| mo.patches.iter().any(|mp| mp.faceId.is_some()));

        if hasSkinPatchFaces && let Some(mo) = &self.meshObject {
            for mp in &mo.patches {
                if !mp.visible || mp.suppressed {
                    continue;
                }
                let Some(fid) = mp.faceId else {
                    continue;
                };
                if !self.topology.faceCentroids.contains_key(&fid) {
                    continue;
                }
                let Some((centroid, outwardNormal, topoArea)) =
                    self.topology.groupCentroidAndOutwardNormal(&[fid])
                else {
                    continue;
                };
                let area = mp.areaM2.filter(|&a| a > 0.0).unwrap_or(topoArea);
                let roleLabel = self
                    .schema
                    .role(&mp.roleId)
                    .map(|r| r.label.clone())
                    .unwrap_or_else(|| mp.roleId.clone());
                let flowDirWorld =
                    computeFlowDir(&mp.roleId, &mp.fieldBcs, outwardNormal);
                let summary = buildBcSummary(
                    &roleLabel,
                    &mp.fieldBcs,
                    area,
                    pField,
                );
                badges.push(BcBadgeItem {
                    id: mp.id,
                    isMeshPatch: true,
                    name: mp.name.clone(),
                    roleId: mp.roleId.clone(),
                    roleLabel: roleLabel,
                    color: crate::ui::theme::rgbBytes(mp.color),
                    anchorWorld: glam::Vec3::from_array(centroid),
                    outwardNormal: glam::Vec3::from_array(outwardNormal).normalize_or_zero(),
                    flowDirWorld: flowDirWorld,
                    selected: self.selectedMeshPatch == Some(mp.id)
                        || self.selectedFaces.contains(&fid),
                    summary,
                });
            }
        }
        if !self.namedGroups.is_empty() && self.showCad && !self.historyCadHidden {
            let hiddenBodies: BTreeSet<u32> = self
                .bodies
                .iter()
                .filter(|b| !b.visible || b.suppressed)
                .map(|b| b.bodyId)
                .collect();
            for g in &self.namedGroups {
                if !g.visible || g.suppressed {
                    continue;
                }
                let activeFids: Vec<u32> = g
                    .faceIds
                    .iter()
                    .copied()
                    .filter(|fid| {
                        self.patches
                            .iter()
                            .find(|p| p.faceId == *fid)
                            .is_none_or(|p| !hiddenBodies.contains(&p.bodyId))
                    })
                    .collect();
                if activeFids.is_empty() {
                    continue;
                }
                let Some((centroid, outwardNormal, area)) =
                    self.topology.groupCentroidAndOutwardNormal(&activeFids)
                else {
                    continue;
                };
                let roleLabel = self
                    .schema
                    .role(&g.roleId)
                    .map(|r| r.label.clone())
                    .unwrap_or_else(|| g.roleId.clone());
                let flowDirWorld =
                    computeFlowDir(&g.roleId, &g.fieldBcs, outwardNormal);
                let summary = buildBcSummary(
                    &roleLabel,
                    &g.fieldBcs,
                    area,
                    pField,
                );
                badges.push(BcBadgeItem {
                    id: g.id,
                    isMeshPatch: false,
                    name: g.name.clone(),
                    roleId: g.roleId.clone(),
                    roleLabel: roleLabel,
                    color: crate::ui::theme::rgbBytes(g.color),
                    anchorWorld: glam::Vec3::from_array(centroid),
                    outwardNormal: glam::Vec3::from_array(outwardNormal).normalize_or_zero(),
                    flowDirWorld: flowDirWorld,
                    selected: self.selectedGroup == Some(g.id),
                    summary,
                });
            }
        }

        self.bcBadgesCache = badges;
    }

    fn syncInspectorTargetFromSelection(&mut self) {
        if let Some(mpId) = self.selectedMeshPatch {
            self.inspectorTarget = InspectorTarget::MeshPatch(mpId);
        } else if let Some(gid) = self.selectedGroup {
            self.inspectorTarget = InspectorTarget::NamedGroup(gid);
        } else if self.selectedFaces.len() > 1 {
            self.inspectorTarget = InspectorTarget::MultiFaceSelection;
        } else if self.selectedFaces.len() == 1 {
            let fid = *self.selectedFaces.iter().next().unwrap();
            if let Some(gid) = NamedPatchManager::groupForFace(&self.namedGroups, fid) {
                self.selectedGroup = Some(gid);
                self.inspectorTarget = InspectorTarget::NamedGroup(gid);
            } else if let Some(mpId) = self
                .meshObject
                .as_ref()
                .and_then(|mo| mo.patches.iter().find(|mp| mp.faceId == Some(fid)))
                .map(|mp| mp.id)
            {
                self.selectedMeshPatch = Some(mpId);
                self.inspectorTarget = InspectorTarget::MeshPatch(mpId);
            } else {
                self.inspectorTarget = InspectorTarget::SingleFace(fid);
            }
        } else if !matches!(
            self.inspectorTarget,
            InspectorTarget::SolverSchemes
                | InspectorTarget::SolverSolution
                | InspectorTarget::SolverResidual
                | InspectorTarget::RunControl
                | InspectorTarget::RunParallel
                | InspectorTarget::ReconstructPar
                | InspectorTarget::FunctionObjects
                | InspectorTarget::InitialConditions
                | InspectorTarget::MaterialEditor
                | InspectorTarget::ValidationReport
        ) {
            self.inspectorTarget = InspectorTarget::None;
        }
    }

    fn selectGroup(&mut self, gid: u32) {
        if let Some(g) = self.namedGroups.iter().find(|g| g.id == gid) {
            self.selectedMeshPatch = None;
            self.treeState.selectedMeshPatches.clear();
            self.treeState.meshPatchAnchor = None;
            self.selectedGroup = Some(gid);
            self.treeState.selectedGroups.clear();
            self.treeState.selectedGroups.insert(gid);
            self.treeState.groupAnchor = Some(gid);
            self.selectedFaces = g.faceIds.iter().copied().collect();
            self.selectedFace = g.faceIds.first().copied().unwrap_or(0);
            self.inspectorTarget = InspectorTarget::NamedGroup(gid);
        }
    }

    fn applyGroupTreeClick(&mut self, gid: u32, ctrl: bool, shift: bool) {
        self.selectedMeshPatch = None;
        self.treeState.selectedMeshPatches.clear();
        self.treeState.meshPatchAnchor = None;
        if shift {
            let anchorId = self.treeState.groupAnchor.or(self.selectedGroup).unwrap_or(gid);
            let posA = self.namedGroups.iter().position(|g| g.id == anchorId);
            let posB = self.namedGroups.iter().position(|g| g.id == gid);
            if let (Some(ia), Some(ib)) = (posA, posB) {
                if !ctrl {
                    self.treeState.selectedGroups.clear();
                }
                let (lo, hi) = if ia <= ib { (ia, ib) } else { (ib, ia) };
                for g in &self.namedGroups[lo..=hi] {
                    self.treeState.selectedGroups.insert(g.id);
                }
            } else {
                if !ctrl {
                    self.treeState.selectedGroups.clear();
                }
                self.treeState.selectedGroups.insert(gid);
            }
            if self.treeState.groupAnchor.is_none() {
                self.treeState.groupAnchor = Some(anchorId);
            }
            self.selectedGroup = Some(gid);
        } else if ctrl {
            if !self.treeState.selectedGroups.remove(&gid) {
                self.treeState.selectedGroups.insert(gid);
            }
            self.treeState.groupAnchor = Some(gid);
            self.selectedGroup = self.treeState.selectedGroups.iter().next_back().copied();
        } else {
            self.treeState.selectedGroups.clear();
            self.treeState.selectedGroups.insert(gid);
            self.treeState.groupAnchor = Some(gid);
            self.selectedGroup = Some(gid);
        }
        self.selectedFaces.clear();
        for g in &self.namedGroups {
            if self.treeState.selectedGroups.contains(&g.id) {
                for &fid in &g.faceIds {
                    self.selectedFaces.insert(fid);
                }
            }
        }
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        if let Some(primaryGid) = self.selectedGroup {
            self.inspectorTarget = InspectorTarget::NamedGroup(primaryGid);
        } else {
            self.syncInspectorTargetFromSelection();
        }
    }

    fn applyMeshPatchTreeClick(&mut self, mpId: u32, ctrl: bool, shift: bool) {
        self.selectedGroup = None;
        self.treeState.selectedGroups.clear();
        self.treeState.groupAnchor = None;
        let Some(ref mo) = self.meshObject else {
            return;
        };
        if shift {
            let anchorId = self.treeState.meshPatchAnchor.or(self.selectedMeshPatch).unwrap_or(mpId);
            let posA = mo.patches.iter().position(|p| p.id == anchorId);
            let posB = mo.patches.iter().position(|p| p.id == mpId);
            if let (Some(ia), Some(ib)) = (posA, posB) {
                if !ctrl {
                    self.treeState.selectedMeshPatches.clear();
                }
                let (lo, hi) = if ia <= ib { (ia, ib) } else { (ib, ia) };
                for p in &mo.patches[lo..=hi] {
                    self.treeState.selectedMeshPatches.insert(p.id);
                }
            } else {
                if !ctrl {
                    self.treeState.selectedMeshPatches.clear();
                }
                self.treeState.selectedMeshPatches.insert(mpId);
            }
            if self.treeState.meshPatchAnchor.is_none() {
                self.treeState.meshPatchAnchor = Some(anchorId);
            }
            self.selectedMeshPatch = Some(mpId);
        } else if ctrl {
            if !self.treeState.selectedMeshPatches.remove(&mpId) {
                self.treeState.selectedMeshPatches.insert(mpId);
            }
            self.treeState.meshPatchAnchor = Some(mpId);
            self.selectedMeshPatch = self.treeState.selectedMeshPatches.iter().next_back().copied();
        } else {
            self.treeState.selectedMeshPatches.clear();
            self.treeState.selectedMeshPatches.insert(mpId);
            self.treeState.meshPatchAnchor = Some(mpId);
            self.selectedMeshPatch = Some(mpId);
        }
        self.selectedFaces.clear();
        for p in &mo.patches {
            if self.treeState.selectedMeshPatches.contains(&p.id)
                && let Some(fid) = p.faceId
            {
                self.selectedFaces.insert(fid);
            }
        }
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        if let Some(primaryMp) = self.selectedMeshPatch {
            self.inspectorTarget = InspectorTarget::MeshPatch(primaryMp);
        } else {
            self.syncInspectorTargetFromSelection();
        }
    }

    fn deleteNamedGroupsClean(&mut self, gids: &[u32]) {
        let mut freedFaces: BTreeSet<u32> = BTreeSet::new();
        for &gid in gids {
            if let Some(g) = self.namedGroups.iter().find(|g| g.id == gid) {
                for &fid in &g.faceIds {
                    freedFaces.insert(fid);
                }
            }
            NamedPatchManager::deleteGroup(&mut self.namedGroups, gid);
            self.treeState.selectedGroups.remove(&gid);
            if self.selectedGroup == Some(gid) {
                self.selectedGroup = None;
            }
            if self.treeState.groupAnchor == Some(gid) {
                self.treeState.groupAnchor = None;
            }
        }
        for p in &mut self.patches {
            if freedFaces.contains(&p.faceId) {
                p.visible = true;
            }
        }
        self.syncMeshPatchesFromCad();
        self.syncInspectorTargetFromSelection();
        self.refreshValidationAndBadges();
    }

    fn openQuickNamedPatch(&mut self) {
        self.quickNamedPatch.open = true;
        self.quickNamedPatch.focusRequested = true;
        self.quickNamedPatch.roleLockedByUser = false;
        self.quickNamedPatch.name.clear();
        self.quickNamedPatch.roleId = "wall".into();
    }

    fn applyAngleSelect(&mut self) {
        if self.selectedFaces.is_empty() {
            return;
        }
        let allowed = self.allowedPickFaces();
        self.selectedFaces =
            self.topology
                .selectByAngle(&self.selectedFaces, self.angleSelectDeg, true, &allowed);
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        self.syncInspectorTargetFromSelection();
    }

    fn applyGrowSelection(&mut self) {
        if self.selectedFaces.is_empty() {
            return;
        }
        let allowed = self.allowedPickFaces();
        self.selectedFaces = self.topology.growSelection(&self.selectedFaces, &allowed);
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        self.syncInspectorTargetFromSelection();
    }

    fn applyShrinkSelection(&mut self) {
        if self.selectedFaces.is_empty() {
            return;
        }
        self.selectedFaces = self.topology.shrinkSelection(&self.selectedFaces);
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        self.syncInspectorTargetFromSelection();
    }

    fn applySelectUnassigned(&mut self) {
        self.selectedFaces = NamedPatchManager::unassignedFaces(&self.patches, &self.namedGroups);
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        self.syncInspectorTargetFromSelection();
    }

    fn dispatchCadOp(&mut self, opCode: CadOpCodeSpec, params: CadOpParamsSpec, summary: String, recordHistory: bool) {
        if self.liveTxnActive {
            self.abortLiveCadOp();
            self.liveDragInFlight = false;
            self.pendingLiveOp = None;
            self.pendingLiveCommit = None;
        }
        let opName = opCode.asStr();
        let cacheDir = self.activeCacheDir();
        let storedBytes = encodeCadRpcRequest(&CadRpcRequestSpec {
            kind: CadRpcKindSpec::Op,
            opCode,
            livePhase: LivePhaseSpec::None,
            cacheDir: String::new(),
            chainHash: String::new(),
            paths: Vec::new(),
            importOpts: None,
            params: Some(params.clone()),
        });
        let reqBytes = encodeCadRpcRequest(&CadRpcRequestSpec {
            kind: CadRpcKindSpec::Op,
            opCode,
            livePhase: LivePhaseSpec::None,
            cacheDir,
            chainHash: String::new(),
            paths: Vec::new(),
            importOpts: None,
            params: Some(params),
        });
        if recordHistory {
            self.history.truncate(self.rollbackIndex);
            let id = self.nextOpId;
            self.nextOpId += 1;
            self.history.push(HistoryOp {
                id,
                opKind: opName.into(),
                label: opName.into(),
                summary: summary.clone(),
                suppressed: false,
                chainHash: String::new(),
                snapshotName: String::new(),
                paramsFbs: storedBytes,
                parentGroupId: None,
                isGroup: false,
                expanded: true,
            });
            self.rollbackIndex = self.history.len();
            if opCode == CadOpCodeSpec::SketchSolidify {
                self.activeSketchGroupId = None;
            }
        }
        self.cadBusy = Some((
            format!("Running '{opName}' on NVIDIA SMLib kernel..."),
            Instant::now(),
        ));
        let msg = format!(
            "Command: {opName} ({summary}) -> freeFOAMEngine ({})",
            self.servers.cadServerUrl
        );
        self.pushConsoleLine(msg.clone());
        self.log(msg);
        self.net.send(NetCmd::CadOperationRaw { opCode, reqBytes });
    }

    pub(super) fn syncBodiesFromCadMeta(&mut self, meta: &freeFOAMProtocol::CadRpcMeta) {
        if meta.bodies.is_empty() {
            return;
        }
        let prevBodies = std::mem::take(&mut self.bodies);
        let fallbackSrcPath = self.sourceCadPath.clone();
        let fallbackSrcHash = self.sourceHash.clone();
        let fallbackChainHash = self.chainHash.clone().unwrap_or_default();
        let mut nextMaxBid = 0u32;
        let mut rebuilt = Vec::with_capacity(meta.bodies.len());
        for bm in &meta.bodies {
            let prev = prevBodies
                .iter()
                .find(|b| b.bodyId == bm.bodyId)
                .or_else(|| prevBodies.iter().find(|b| !bm.name.is_empty() && b.name == bm.name))
                .or_else(|| (prevBodies.len() == 1).then_some(&prevBodies[0]));
            let faceIdOffset = bm.firstFaceId.saturating_sub(1);
            let faceCount = if bm.lastFaceId >= bm.firstFaceId && bm.firstFaceId > 0 {
                bm.lastFaceId - bm.firstFaceId + 1
            } else {
                bm.faceCount
            };
            nextMaxBid = nextMaxBid.max(bm.bodyId);
            rebuilt.push(BodyRecord {
                bodyId: bm.bodyId,
                name: if bm.name.is_empty() {
                    format!("Body_{}", bm.bodyId)
                } else {
                    bm.name.clone()
                },
                sourcePath: prev.and_then(|b| b.sourcePath.clone()).or_else(|| fallbackSrcPath.clone()),
                sourceHash: prev.and_then(|b| b.sourceHash.clone()).or_else(|| fallbackSrcHash.clone()),
                chainHash: if !fallbackChainHash.is_empty() {
                    fallbackChainHash.clone()
                } else {
                    prev.map(|b| b.chainHash.clone()).unwrap_or_default()
                },
                faceIdOffset,
                faceCount,
                triCount: prev.map_or(0, |b| b.triCount),
                visible: prev.map_or(true, |b| b.visible),
                suppressed: prev.map_or(false, |b| b.suppressed),
            });
        }
        self.bodies = rebuilt;
        self.nextBodyId = nextMaxBid.saturating_add(1).max(1);
        for p in &mut self.patches {
            if let Some(bm) = meta
                .bodies
                .iter()
                .find(|b| p.faceId >= b.firstFaceId && p.faceId <= b.lastFaceId)
            {
                p.bodyId = bm.bodyId;
                self.topology.faceBody.insert(p.faceId, bm.bodyId);
            }
        }
    }

    pub(super) fn activeTargetBodySummary(&self) -> Option<&crate::cadToolState::CadBodySummary> {
        let rep = self.cadTool.massReport.as_ref()?;
        if self.selectedFace != 0 {
            if let Some(b) = rep
                .bodies
                .iter()
                .find(|b| self.selectedFace >= b.firstFaceId && self.selectedFace <= b.lastFaceId)
            {
                return Some(b);
            }
        }
        rep.bodies.iter().find(|b| b.role == "surface").or_else(|| rep.bodies.first())
    }

    pub(super) fn isTargetBodySurface(&self) -> bool {
        if let Some(b) = self.activeTargetBodySummary() {
            return b.role == "surface";
        }
        if self.selectedFace != 0
            && let Some(p) = self.patches.iter().find(|p| p.faceId == self.selectedFace)
            && let Some(b) = self.bodies.iter().find(|b| b.bodyId == p.bodyId)
        {
            return b.name.starts_with("Surface")
                || b.name.starts_with("SketchSolidify")
                || b.faceCount == 1;
        }
        false
    }

    pub(super) fn queryKernelHandleFrame(&mut self, expandTangentChain: bool, pickPoint: Option<[f64; 3]>) {
        if self.bodies.is_empty() {
            self.cadTool.gizmo.kernelFrameValid = false;
            return;
        }
        let params = if self.cadTool.activeTool == ActiveCadTool::Pull
            && let Some(&firstIdx) = self.cadTool.selectedEdgeIndices.iter().next()
            && let Some(seg) = self.topology.edgeSegments.get(firstIdx)
        {
            let mid = [
                0.5 * (seg.a[0] + seg.b[0]) as f64,
                0.5 * (seg.a[1] + seg.b[1]) as f64,
                0.5 * (seg.a[2] + seg.b[2]) as f64,
            ];
            CadOpParamsSpec {
                edgeIds: if seg.edgeId != 0 { vec![seg.edgeId] } else { Vec::new() },
                edgeMidpoint: Some(mid),
                expandTangentChain,
                ..Default::default()
            }
        } else if self.selectedFace != 0 {
            CadOpParamsSpec {
                faceId: self.selectedFace,
                pickPoint,
                ..Default::default()
            }
        } else {
            self.cadTool.gizmo.kernelFrameValid = false;
            return;
        };
        self.net.send(NetCmd::CadOperation {
            opCode: CadOpCodeSpec::QueryHandleFrame,
            params,
            cacheDir: self.activeCacheDir(),
        });
    }

    pub(super) fn beginLiveDragBaseSnapshot(&mut self) {
        let isSurface = self.isTargetBodySurface();
        let bodyId = self.activeTargetBodySummary().map(|b| b.bodyId).unwrap_or(0);
        let (bmin, bmax) = self.activeFitBbox();
        let (anchor, normF32, isEdge) = crate::ui::cadToolHud::resolvePullAnchorAndNormal(
            &self.cadTool,
            self.selectedFace,
            &self.topology,
            bmin,
            bmax,
        );
        let effAnchor = if self.cadTool.activeTool == ActiveCadTool::Move
            && let Some(ma) = self.cadTool.moveAnchorWorld
        {
            ma
        } else {
            anchor
        };
        self.cadTool.gizmo.liveBaseCaptured = true;
        self.cadTool.gizmo.liveBaseIsSurface = isSurface;
        self.cadTool.gizmo.liveBaseIsEdge = isEdge;
        self.cadTool.gizmo.liveBaseBodyId = bodyId;
        self.cadTool.gizmo.liveBaseFaceId = self.selectedFace;
        self.cadTool.gizmo.liveBaseNormal = [normF32[0] as f64, normF32[1] as f64, normF32[2] as f64];
        self.cadTool.gizmo.liveBaseAnchorWorld = effAnchor;
        self.cadTool.gizmo.maxClampedVal = None;
    }

    pub(super) fn buildLiveOrCommitCadOp(&self, useFrozenBase: bool) -> Option<(CadOpCodeSpec, CadOpParamsSpec, String)> {
        match self.cadTool.activeTool {
            ActiveCadTool::Pull => {
                let p = &self.cadTool.pullOpts;
                if p.distanceM.abs() < 1e-5 {
                    return None;
                }
                let ucs = &self.cadTool.compass;
                let (isSurface, bodyId, faceId, faceNormal) = if useFrozenBase && self.cadTool.gizmo.liveBaseCaptured {
                    (
                        self.cadTool.gizmo.liveBaseIsSurface,
                        self.cadTool.gizmo.liveBaseBodyId,
                        self.cadTool.gizmo.liveBaseFaceId,
                        self.cadTool.gizmo.liveBaseNormal,
                    )
                } else {
                    let targetInfo = self.activeTargetBodySummary().map(|b| b.bodyId).unwrap_or(0);
                    let fnm = self
                        .topology
                        .faceNormals
                        .get(&self.selectedFace)
                        .copied()
                        .map(|n| [n[0] as f64, n[1] as f64, n[2] as f64])
                        .unwrap_or(ucs.zAxis);
                    (self.isTargetBodySurface(), targetInfo, self.selectedFace, fnm)
                };
                let (params, sum) = if isSurface && self.cadTool.selectedEdgeIndices.is_empty() {
                    (
                        CadOpParamsSpec {
                            bodyId,
                            mode: "extrudeSurface".into(),
                            distanceM: Some(p.distanceM),
                            bothSides: p.bothSides,
                            extrudeType: p.extrudeType.rpcKey().into(),
                            normal: Some(faceNormal),
                            ..Default::default()
                        },
                        format!("pull surface {:.3} m ({})", p.distanceM, p.extrudeType.label()),
                    )
                } else {
                    let mut edgeIds: Vec<u32> = Vec::new();
                    let mut edgeMids: Vec<[f64; 3]> = Vec::new();
                    for &idx in &self.cadTool.selectedEdgeIndices {
                        if let Some(seg) = self.topology.edgeSegments.get(idx) {
                            if seg.edgeId != 0 {
                                if !edgeIds.contains(&seg.edgeId) {
                                    edgeIds.push(seg.edgeId);
                                }
                            } else {
                                edgeMids.push([
                                    0.5 * (seg.a[0] + seg.b[0]) as f64,
                                    0.5 * (seg.a[1] + seg.b[1]) as f64,
                                    0.5 * (seg.a[2] + seg.b[2]) as f64,
                                ]);
                            }
                        }
                    }
                    let hasEdges = !edgeIds.is_empty() || !edgeMids.is_empty();
                    let mode = match p.kind {
                        PullKind::Fillet => if hasEdges { "filletEdge" } else { "fillet" },
                        PullKind::Chamfer => if hasEdges { "chamferEdge" } else { "chamfer" },
                        _ => if faceId != 0 { "pullFace" } else { "offsetAll" },
                    };
                    (
                        CadOpParamsSpec {
                            bodyId,
                            faceId,
                            mode: mode.into(),
                            distanceM: Some(p.distanceM),
                            bothSides: p.bothSides,
                            extrudeType: p.extrudeType.rpcKey().into(),
                            normal: Some(faceNormal),
                            extendedOffset: p.extendedOffset,
                            checkSelfInt: p.checkSelfInt,
                            edgeIds,
                            edgeMidpoints: edgeMids,
                            ..Default::default()
                        },
                        format!("{mode} {:.4} m", p.distanceM),
                    )
                };
                Some((CadOpCodeSpec::PullModify, params, sum))
            }
            ActiveCadTool::Move => {
                let mv = &self.cadTool.moveOpts;
                let ucs = &self.cadTool.compass;
                let baseNorm = if useFrozenBase && self.cadTool.gizmo.liveBaseCaptured {
                    [
                        self.cadTool.gizmo.liveBaseNormal[0] as f32,
                        self.cadTool.gizmo.liveBaseNormal[1] as f32,
                        self.cadTool.gizmo.liveBaseNormal[2] as f32,
                    ]
                } else {
                    self.cadTool.gizmo.anchorNormal
                };
                let ax = match mv.axis {
                    MoveAxisMode::AxisX => ucs.xAxis,
                    MoveAxisMode::AxisY => ucs.yAxis,
                    MoveAxisMode::AxisZ => ucs.zAxis,
                    MoveAxisMode::FaceNormal => mv.axis.unitVec(baseNorm),
                };
                let targetBodyId = if useFrozenBase && self.cadTool.gizmo.liveBaseCaptured {
                    self.cadTool.gizmo.liveBaseBodyId
                } else {
                    self.activeTargetBodySummary().map(|b| b.bodyId).unwrap_or(0)
                };
                let anchorPt = {
                    let a = if useFrozenBase && self.cadTool.gizmo.liveBaseCaptured {
                        self.cadTool.gizmo.liveBaseAnchorWorld
                    } else {
                        self.cadTool.gizmo.anchorWorld
                    };
                    [a[0] as f64, a[1] as f64, a[2] as f64]
                };
                let orig = if mv.kind == MoveKind::Rotate || mv.kind == MoveKind::Scale {
                    anchorPt
                } else {
                    ucs.origin
                };
                let copyTag = if mv.copyOnDrag || self.cadTool.gizmo.ctrlCopyActive { " (copy)" } else { "" };
                let useCopy = mv.copyOnDrag || self.cadTool.gizmo.ctrlCopyActive;
                match mv.kind {
                    MoveKind::Translate => {
                        if mv.distanceM.abs() < 1e-5 {
                            return None;
                        }
                        Some((
                            CadOpCodeSpec::MoveTransform,
                            CadOpParamsSpec {
                                bodyId: targetBodyId,
                                mode: "translate".into(),
                                translate: Some([ax[0] * mv.distanceM, ax[1] * mv.distanceM, ax[2] * mv.distanceM]),
                                copy: useCopy,
                                ..Default::default()
                            },
                            format!("translate {:.4} m{copyTag}", mv.distanceM),
                        ))
                    }
                    MoveKind::Rotate => {
                        if mv.angleDeg.abs() < 1e-4 {
                            return None;
                        }
                        Some((
                            CadOpCodeSpec::MoveTransform,
                            CadOpParamsSpec {
                                bodyId: targetBodyId,
                                mode: "rotate".into(),
                                origin: Some(orig),
                                axisVec: Some(ax),
                                angleDeg: Some(mv.angleDeg),
                                copy: useCopy,
                                ..Default::default()
                            },
                            format!("rotate {:.1}°{copyTag}", mv.angleDeg),
                        ))
                    }
                    MoveKind::Scale => {
                        if (mv.scaleFactor - 1.0).abs() < 1e-5 || mv.scaleFactor <= 1e-4 {
                            return None;
                        }
                        Some((
                            CadOpCodeSpec::MoveTransform,
                            CadOpParamsSpec {
                                bodyId: targetBodyId,
                                mode: "scale".into(),
                                origin: Some(anchorPt),
                                scaleVec: Some([mv.scaleFactor, mv.scaleFactor, mv.scaleFactor]),
                                copy: useCopy,
                                ..Default::default()
                            },
                            format!("scale {:.3}x{copyTag}", mv.scaleFactor),
                        ))
                    }
                }
            }
            ActiveCadTool::ShellOffset => {
                if self.cadTool.shellOpts.thicknessM.abs() < 1e-5 {
                    return None;
                }
                let d = if self.cadTool.shellOpts.outward {
                    self.cadTool.shellOpts.thicknessM.abs()
                } else {
                    -self.cadTool.shellOpts.thicknessM.abs()
                };
                let bodyId = self.activeTargetBodySummary().map(|b| b.bodyId).unwrap_or(0);
                let openIds: Vec<u32> = self.selectedFaces.iter().copied().collect();
                Some((
                    CadOpCodeSpec::ShellBody,
                    CadOpParamsSpec {
                        bodyId,
                        thicknessM: d,
                        openFaceIds: openIds.clone(),
                        ..Default::default()
                    },
                    format!("shell {d:.4} m ({} open)", openIds.len()),
                ))
            }
            _ => None,
        }
    }

    pub(super) fn requestLiveCadUpdate(&mut self) {
        if self.bodies.is_empty() && !self.liveTxnActive {
            return;
        }
        if !self.cadTool.gizmo.liveBaseCaptured {
            self.beginLiveDragBaseSnapshot();
        }
        let Some((opCode, params, _)) = self.buildLiveOrCommitCadOp(true) else {
            return;
        };
        let keyBytes = encodeCadRpcRequest(&CadRpcRequestSpec {
            kind: CadRpcKindSpec::LiveOp,
            opCode,
            livePhase: LivePhaseSpec::Update,
            cacheDir: String::new(),
            chainHash: String::new(),
            paths: Vec::new(),
            importOpts: None,
            params: Some(params.clone()),
        });
        if keyBytes == self.lastLiveSentBytes {
            return;
        }
        self.lastLiveSentBytes = keyBytes;
        self.liveTxnActive = true;
        if self.liveDragInFlight {
            self.pendingLiveOp = Some((opCode, params));
            return;
        }
        self.liveDragInFlight = true;
        self.net.send(NetCmd::CadLiveOp {
            phase: LivePhaseSpec::Update,
            opCode,
            params,
            cacheDir: self.activeCacheDir(),
        });
    }

    pub(super) fn commitLiveCadOp(&mut self) {
        let Some((opCode, params, summary)) = self.buildLiveOrCommitCadOp(true) else {
            if self.liveTxnActive {
                self.abortLiveCadOp();
            } else {
                self.cadTool.gizmo.liveBaseCaptured = false;
            }
            return;
        };
        self.pendingLiveOp = None;
        if self.liveDragInFlight {
            self.pendingLiveCommit = Some((opCode, params, summary));
            return;
        }
        self.dispatchLiveCommitNow(opCode, params, summary);
    }

    pub(super) fn dispatchLiveCommitNow(&mut self, opCode: CadOpCodeSpec, params: CadOpParamsSpec, summary: String) {
        let cacheDir = self.activeCacheDir();
        let storedBytes = encodeCadRpcRequest(&CadRpcRequestSpec {
            kind: CadRpcKindSpec::Op,
            opCode,
            livePhase: LivePhaseSpec::None,
            cacheDir: String::new(),
            chainHash: String::new(),
            paths: Vec::new(),
            importOpts: None,
            params: Some(params.clone()),
        });
        self.history.truncate(self.rollbackIndex);
        let id = self.nextOpId;
        self.nextOpId += 1;
        self.history.push(HistoryOp {
            id,
            opKind: opCode.asStr().into(),
            label: opCode.asStr().into(),
            summary,
            suppressed: false,
            chainHash: String::new(),
            snapshotName: String::new(),
            paramsFbs: storedBytes,
            parentGroupId: None,
            isGroup: false,
            expanded: true,
        });
        self.rollbackIndex = self.history.len();
        self.liveDragInFlight = true;
        self.net.send(NetCmd::CadLiveOp {
            phase: LivePhaseSpec::Commit,
            opCode,
            params,
            cacheDir,
        });
    }

    pub(super) fn abortLiveCadOp(&mut self) {
        let wasLive = self.liveTxnActive;
        self.pendingLiveOp = None;
        self.pendingLiveCommit = None;
        self.lastLiveSentBytes.clear();
        self.cadTool.gizmo.liveBaseCaptured = false;
        self.cadTool.gizmo.liveBaseIsEdge = false;
        self.cadTool.gizmo.maxClampedVal = None;
        self.cadTool.gizmo.dragging = false;
        self.cadTool.pullOpts.distanceM = 0.0;
        self.cadTool.moveOpts.scaleFactor = 1.0;
        self.cadTool.moveOpts.distanceM = 0.0;
        self.cadTool.moveOpts.angleDeg = 0.0;
        if wasLive {
            self.liveTxnActive = false;
            self.liveDragInFlight = true;
            self.net.send(NetCmd::CadLiveOp {
                phase: LivePhaseSpec::Abort,
                opCode: CadOpCodeSpec::None,
                params: CadOpParamsSpec::default(),
                cacheDir: self.activeCacheDir(),
            });
        }
    }

    pub(super) fn dispatchActiveCadTool(&mut self) {
        if let Some((opCode, params, sum)) = self.buildLiveOrCommitCadOp(false) {
            self.dispatchCadOp(opCode, params, sum, true);
            return;
        }
        let (bmin, bmax) = self.activeFitBbox();
        let mid = [
            0.5 * (bmin[0] + bmax[0]) as f64,
            0.5 * (bmin[1] + bmax[1]) as f64,
            0.5 * (bmin[2] + bmax[2]) as f64,
        ];
        let targetBodyId = self.activeTargetBodySummary().map(|b| b.bodyId).unwrap_or(0);
        match self.cadTool.activeTool {
            ActiveCadTool::Pull | ActiveCadTool::Move | ActiveCadTool::ShellOffset => {}
            ActiveCadTool::Fill => {
                let mode = match self.cadTool.fillOpts.kind {
                    crate::cadToolState::FillKind::Auto => "auto",
                    crate::cadToolState::FillKind::RemoveFillets => "removeFillets",
                    crate::cadToolState::FillKind::HealCaps => "healCaps",
                };
                self.dispatchCadOp(
                    CadOpCodeSpec::FillRemove,
                    CadOpParamsSpec {
                        bodyId: targetBodyId,
                        mode: mode.into(),
                        ..Default::default()
                    },
                    mode.into(),
                    true,
                );
            }
            ActiveCadTool::Combine => {
                let cb = &self.cadTool.combineOpts;
                let (params, sum) = if cb.useMultiBody && self.bodies.len() >= 2 {
                    let tId = if cb.targetBodyId != 0
                        && self.bodies.iter().any(|b| b.bodyId == cb.targetBodyId)
                    {
                        cb.targetBodyId
                    } else {
                        self.bodies[0].bodyId
                    };
                    let toolId = if cb.toolBodyId != 0
                        && cb.toolBodyId != tId
                        && self.bodies.iter().any(|b| b.bodyId == cb.toolBodyId)
                    {
                        cb.toolBodyId
                    } else {
                        self.bodies
                            .iter()
                            .find(|b| b.bodyId != tId)
                            .map(|b| b.bodyId)
                            .unwrap_or(0)
                    };
                    (
                        CadOpParamsSpec {
                            mode: cb.kind.rpcKey().into(),
                            targetBodyId: tId,
                            toolBodyId: toolId,
                            primitive: String::new(),
                            keepTool: cb.keepCutter,
                            ..Default::default()
                        },
                        format!("{} (B#{tId} / B#{toolId})", cb.kind.label()),
                    )
                } else {
                    (
                        CadOpParamsSpec {
                            mode: cb.kind.rpcKey().into(),
                            primitive: cb.primitive.rpcKey().into(),
                            sizeRatio: cb.sizeRatio,
                            centerOffset: Some(cb.centerOffset),
                            keepTool: cb.keepCutter,
                            ..Default::default()
                        },
                        format!("{} ({})", cb.kind.label(), cb.primitive.label()),
                    )
                };
                self.dispatchCadOp(CadOpCodeSpec::CombineBoolean, params, sum, true);
            }
            ActiveCadTool::SplitBody | ActiveCadTool::SplitFace => {
                let (orig, norm) = self.cadTool.splitOpts.effectivePlane(mid);
                let isSplitBody = self.cadTool.activeTool == ActiveCadTool::SplitBody;
                let opCode = if isSplitBody {
                    CadOpCodeSpec::SplitBody
                } else {
                    CadOpCodeSpec::SplitFaceByPlane
                };
                let faceIds = if isSplitBody {
                    Vec::new()
                } else {
                    self.selectedFaces.iter().copied().collect()
                };
                let params = CadOpParamsSpec {
                    bodyId: targetBodyId,
                    origin: Some(orig),
                    normal: Some(norm),
                    keepBoth: self.cadTool.splitOpts.keepBoth,
                    faceIds,
                    ..Default::default()
                };
                let sum = format!("n=({:.2},{:.2},{:.2})", norm[0], norm[1], norm[2]);
                self.dispatchCadOp(opCode, params, sum, true);
            }
            ActiveCadTool::Enclosure => {
                let e = &self.cadTool.enclosureOpts;
                let params = CadOpParamsSpec {
                    shape: e.shape.rpcKey().into(),
                    padding: e.padding.to_vec(),
                    subtractModel: e.subtractModel,
                    ..Default::default()
                };
                let sum = format!("{} pad [{:.2},{:.2}]", e.shape.label(), e.padding[0], e.padding[1]);
                self.dispatchCadOp(CadOpCodeSpec::CreateEnclosure, params, sum, true);
            }
            ActiveCadTool::VolumeExtract => {
                let v = &self.cadTool.volumeOpts;
                let seedPt = v
                    .seedFace
                    .and_then(|f| self.topology.faceCentroids.get(&f).copied())
                    .map(|c| [c[0] as f64, c[1] as f64, c[2] as f64])
                    .unwrap_or(mid);
                let caps: Vec<u32> = v.capFaces.iter().copied().collect();
                let params = CadOpParamsSpec {
                    bodyId: targetBodyId,
                    targetBodyId,
                    extractMode: "internal".into(),
                    capFaceIds: caps,
                    faceId: v.seedFace.unwrap_or(0),
                    point: Some(seedPt),
                    ..Default::default()
                };
                let sum = format!("{} cap(s)", v.capFaces.len());
                self.dispatchCadOp(CadOpCodeSpec::ExtractFluidVolume, params, sum, true);
            }
            ActiveCadTool::ShareTopology => {
                let tol = self.cadTool.repairOpts.toleranceM;
                self.dispatchCadOp(
                    CadOpCodeSpec::ShareTopology,
                    CadOpParamsSpec { toleranceM: tol, ..Default::default() },
                    format!("tol={tol:.1e} m"),
                    true,
                );
            }
            ActiveCadTool::Repair => {
                let r = &self.cadTool.repairOpts;
                self.dispatchCadOp(
                    CadOpCodeSpec::HealGeometry,
                    CadOpParamsSpec {
                        toleranceM: r.toleranceM,
                        intoSolid: r.intoSolid,
                        ..Default::default()
                    },
                    format!("tol={:.1e} m", r.toleranceM),
                    true,
                );
            }
            ActiveCadTool::CheckGeom => {
                self.dispatchCadOp(CadOpCodeSpec::CheckGeometry, CadOpParamsSpec::default(), "SMLib check".into(), false);
            }
            ActiveCadTool::Sketch2D => {
                self.solidifyActiveSketch(None);
            }
            ActiveCadTool::Revolve => {
                let sk = &self.cadTool.sketchOpts;
                let ucs = &self.cadTool.compass;
                let axDir = match sk.revolveAxis {
                    MoveAxisMode::AxisX => ucs.xAxis,
                    MoveAxisMode::AxisY => ucs.yAxis,
                    _ => ucs.zAxis,
                };
                if self.isTargetBodySurface() {
                    let bodyId = self.activeTargetBodySummary().map(|b| b.bodyId).unwrap_or(0);
                    let params = CadOpParamsSpec {
                        bodyId,
                        mode: "revolveSurface".into(),
                        axisOrigin: Some(ucs.origin),
                        axisDir: Some(axDir),
                        angleDeg: Some(sk.revolveAngleDeg),
                        extrudeType: self.cadTool.pullOpts.extrudeType.rpcKey().into(),
                        ..Default::default()
                    };
                    self.dispatchCadOp(CadOpCodeSpec::PullModify, params, format!("Revolve surface {:.0}°", sk.revolveAngleDeg), true);
                } else {
                    let hasEngineCurves = self
                        .cadTool
                        .massReport
                        .as_ref()
                        .is_some_and(|r| r.curveCount > 0);
                    let params = CadOpParamsSpec {
                        fromSessionCurves: hasEngineCurves,
                        origin: Some(ucs.origin),
                        normal: Some(ucs.zAxis),
                        xAxis: Some(ucs.xAxis),
                        axisOrigin: Some(ucs.origin),
                        axisDir: Some(axDir),
                        angleDeg: Some(sk.revolveAngleDeg),
                        mode: "newBody".into(),
                        entities: if hasEngineCurves { Vec::new() } else { self.activeSketchEntities() },
                        ..Default::default()
                    };
                    self.dispatchCadOp(CadOpCodeSpec::SketchRevolve, params, format!("Revolve {:.0} deg", sk.revolveAngleDeg), true);
                }
            }
            ActiveCadTool::PipeSweep => {
                let sk = &self.cadTool.sketchOpts;
                let ucs = &self.cadTool.compass;
                let hasEngineCurves = self
                    .cadTool
                    .massReport
                    .as_ref()
                    .is_some_and(|r| r.curveCount > 0);
                let params = CadOpParamsSpec {
                    fromSessionCurves: hasEngineCurves,
                    origin: Some(ucs.origin),
                    normal: Some(ucs.zAxis),
                    xAxis: Some(ucs.xAxis),
                    pipeRadiusM: sk.pipeRadiusM,
                    mode: "newBody".into(),
                    entities: if hasEngineCurves { Vec::new() } else { self.activeSketchEntities() },
                    ..Default::default()
                };
                self.dispatchCadOp(CadOpCodeSpec::SketchPipeSweep, params, format!("Pipe R={:.3} m", sk.pipeRadiusM), true);
            }
            ActiveCadTool::Loft => {
                let lf = &self.cadTool.loftOpts;
                let ucs = &self.cadTool.compass;
                let params = if self.selectedFaces.len() >= 2 {
                    CadOpParamsSpec {
                        faceIds: self.selectedFaces.iter().copied().collect(),
                        ..Default::default()
                    }
                } else {
                    let profA = vec![freeFOAMProtocol::SketchEntityInput {
                        kind: "circle".into(),
                        radius: lf.radiusStartM,
                        closed: true,
                        ..Default::default()
                    }];
                    let profB = vec![freeFOAMProtocol::SketchEntityInput {
                        kind: "circle".into(),
                        radius: lf.radiusEndM,
                        closed: true,
                        ..Default::default()
                    }];
                    CadOpParamsSpec {
                        origin: Some(ucs.origin),
                        normal: Some(ucs.zAxis),
                        xAxis: Some(ucs.xAxis),
                        heightM: lf.heightM,
                        profileA: profA,
                        profileB: profB,
                        ..Default::default()
                    }
                };
                self.dispatchCadOp(CadOpCodeSpec::LoftProfiles, params, format!("Loft h={:.2} m", lf.heightM), true);
            }
            ActiveCadTool::CreatePrimitive => {
                let pr = &self.cadTool.primitiveOpts;
                let ucs = &self.cadTool.compass;
                let orig = [
                    ucs.origin[0] + pr.origin[0],
                    ucs.origin[1] + pr.origin[1],
                    ucs.origin[2] + pr.origin[2],
                ];
                let params = CadOpParamsSpec {
                    kind: pr.kind.rpcKey().into(),
                    role: pr.role.rpcKey().into(),
                    origin: Some(orig),
                    normal: Some(ucs.zAxis),
                    xAxis: Some(ucs.xAxis),
                    dims: Some(pr.dims),
                    radius: Some(pr.radiusM),
                    radius2: pr.radius2M,
                    addAsNewBody: pr.addAsNewBody,
                    ..Default::default()
                };
                self.dispatchCadOp(CadOpCodeSpec::CreatePrimitive, params, format!("Insert {} ({})", pr.kind.label(), pr.role.label()), true);
            }
            ActiveCadTool::MirrorBody => {
                let mr = &self.cadTool.mirrorOpts;
                let ucs = &self.cadTool.compass;
                let (baseOrig, norm) = match mr.preset {
                    crate::cadToolState::SplitPlanePreset::PlaneXZ => (ucs.origin, ucs.yAxis),
                    crate::cadToolState::SplitPlanePreset::PlaneXY => (ucs.origin, ucs.zAxis),
                    crate::cadToolState::SplitPlanePreset::PickedFace => (ucs.origin, ucs.zAxis),
                    crate::cadToolState::SplitPlanePreset::PlaneYZ => (ucs.origin, ucs.xAxis),
                };
                let orig = [
                    baseOrig[0] + norm[0] * mr.offsetM,
                    baseOrig[1] + norm[1] * mr.offsetM,
                    baseOrig[2] + norm[2] * mr.offsetM,
                ];
                let params = CadOpParamsSpec {
                    bodyId: targetBodyId,
                    origin: Some(orig),
                    normal: Some(norm),
                    keepOriginal: mr.keepOriginal,
                    ..Default::default()
                };
                self.dispatchCadOp(CadOpCodeSpec::MirrorBody, params, "Mirror Body".into(), true);
            }
            ActiveCadTool::PatternBody => {
                let pt = &self.cadTool.patternOpts;
                let ucs = &self.cadTool.compass;
                let ax = match pt.axis {
                    MoveAxisMode::AxisX => ucs.xAxis,
                    MoveAxisMode::AxisY => ucs.yAxis,
                    MoveAxisMode::AxisZ => ucs.zAxis,
                    MoveAxisMode::FaceNormal => pt.axis.unitVec(self.cadTool.gizmo.anchorNormal),
                };
                let kind = if pt.kind == crate::cadToolState::PatternKind::Circular { "circular" } else { "linear" };
                let params = CadOpParamsSpec {
                    bodyId: targetBodyId,
                    kind: kind.into(),
                    count: pt.count as u32,
                    direction: Some(ax),
                    pitchM: pt.pitchM,
                    axisOrigin: Some(ucs.origin),
                    axisDir: Some(ax),
                    totalAngleDeg: pt.totalAngleDeg,
                    ..Default::default()
                };
                self.dispatchCadOp(CadOpCodeSpec::PatternBody, params, format!("{kind} {}x", pt.count), true);
            }
            ActiveCadTool::RemoveFaces => {
                let fids: Vec<u32> = self.selectedFaces.iter().copied().collect();
                let n = fids.len();
                self.dispatchCadOp(
                    CadOpCodeSpec::RemoveFacesHeal,
                    CadOpParamsSpec {
                        bodyId: targetBodyId,
                        faceIds: fids,
                        ..Default::default()
                    },
                    format!("Remove {n} face(s)"),
                    true,
                );
            }
            ActiveCadTool::InterferenceCheck => {
                self.dispatchCadOp(CadOpCodeSpec::InterferenceCheck, CadOpParamsSpec::default(), "Interference check".into(), false);
            }
            ActiveCadTool::ExactMeasure => {
                let (bodyA, bodyB) = if self.bodies.len() >= 2 {
                    (self.bodies[0].bodyId, self.bodies[1].bodyId)
                } else {
                    (targetBodyId, 0)
                };
                self.dispatchCadOp(
                    CadOpCodeSpec::ExactMeasure,
                    CadOpParamsSpec {
                        bodyId: targetBodyId,
                        bodyA,
                        bodyB,
                        ..Default::default()
                    },
                    "B-Rep exact distance".into(),
                    false,
                );
            }
            ActiveCadTool::Select | ActiveCadTool::SeedAndBound => {}
        }
    }

    fn ingestCadMeta(&mut self, meta: &CadRpcMeta, logSummary: bool) {
        let bodiesList: Vec<crate::cadToolState::CadBodySummary> = meta
            .bodies
            .iter()
            .map(|b| crate::cadToolState::CadBodySummary {
                bodyId: b.bodyId,
                name: b.name.clone(),
                role: b.role.clone(),
                firstFaceId: b.firstFaceId,
                lastFaceId: b.lastFaceId,
            })
            .collect();
        let rep = CadMassReport {
            isSolid: meta.isSolid,
            faceCount: meta.faceCount,
            edgeCount: meta.edgeCount,
            openEdgeCount: meta.openEdgeCount,
            solidCount: meta.solidCount,
            volumeM3: meta.volumeM3,
            areaM2: meta.areaM2,
            centroid: meta.centroid,
            bboxMin: meta.bboxMin,
            bboxMax: meta.bboxMax,
            bodies: bodiesList,
            interfering: meta.interfering,
            overlapVolumeM3: meta.overlapVolumeM3,
            interferencePairs: meta.interferencePairs.clone(),
            exactDistanceM: meta.exactDistanceM,
            curveCount: meta.curveCount,
            curvesClosed: meta.curvesClosed,
            clampedLimit: meta.clampedLimit,
            clampedValue: meta.clampedValue,
            stlOpenEdges: meta.stlOpenEdges,
            stlNonManifoldEdges: meta.stlNonManifoldEdges,
            stlShellCount: meta.stlShellCount,
            stlTriCount: meta.stlTriCount,
            note: meta.note.clone(),
        };
        if rep.clampedLimit
            && let Some(cv) = rep.clampedValue
        {
            self.cadTool.gizmo.maxClampedVal = Some(cv);
            let clampedPrec = (cv * 10_000.0).trunc() / 10_000.0;
            match self.cadTool.activeTool {
                ActiveCadTool::Pull => {
                    self.cadTool.pullOpts.distanceM = if self.cadTool.gizmo.liveBaseIsEdge
                        || self.cadTool.pullOpts.kind != crate::cadToolState::PullKind::OffsetSolid
                    {
                        clampedPrec.abs()
                    } else {
                        clampedPrec
                    };
                }
                ActiveCadTool::ShellOffset => {
                    self.cadTool.shellOpts.thicknessM = clampedPrec.abs();
                }
                _ => {}
            }
        } else if self.liveTxnActive {
            self.cadTool.gizmo.maxClampedVal = None;
        }
        self.cadTool.sketchSession.closedLoopDetected = rep.curvesClosed;
        if rep.curveCount == 0 {
            self.cadTool.sketchSession.clear();
        }
        if let Some(ref hf) = meta.handleFrame {
            self.cadTool.gizmo.kernelFrameValid = true;
            self.cadTool.gizmo.kernelIsEdge = hf.isEdge;
            self.cadTool.gizmo.kernelIsConcave = hf.isConcave;
            self.cadTool.gizmo.kernelAnchor = [hf.anchor[0] as f32, hf.anchor[1] as f32, hf.anchor[2] as f32];
            self.cadTool.gizmo.kernelNormal = [hf.normal[0] as f32, hf.normal[1] as f32, hf.normal[2] as f32];
            self.cadTool.gizmo.kernelSurfaceKind = hf.surfaceKind.clone();
            self.cadTool.gizmo.kernelRadiusM = hf.radiusM;
            if let Some(pendingFid) = self.cadTool.pendingCompassFaceId
                && !hf.isEdge
            {
                self.cadTool.pendingCompassFaceId = None;
                self.cadTool.compass = crate::cadToolState::CompassUcs::fromFace(hf.anchor, hf.normal);
                self.cadTool.resetCompassBase();
                self.syncToolsWithCompass();
                self.showGrid = true;
                self.showOriginTriad = true;
                if hf.surfaceKind == "plane" {
                    self.pushConsoleLine(format!("Compass: Aligned to planar Face #{pendingFid}"));
                } else {
                    self.pushConsoleLine(format!(
                        "Warning: Face #{pendingFid} is '{}' (non-planar) — Compass aligned to analytic tangent plane.",
                        hf.surfaceKind
                    ));
                }
            }
            if !hf.tangentChainEdgeIds.is_empty() {
                for &eid in &hf.tangentChainEdgeIds {
                    for (idx, seg) in self.topology.edgeSegments.iter().enumerate() {
                        if seg.edgeId == eid {
                            self.cadTool.selectedEdgeIndices.insert(idx);
                        }
                    }
                }
            } else {
                for pt in &hf.tangentChainMidpoints {
                    let targetPt = glam::Vec3::new(pt[0] as f32, pt[1] as f32, pt[2] as f32);
                    let mut bestIdx = None;
                    let mut bestD = 3e-2_f32;
                    for (idx, seg) in self.topology.edgeSegments.iter().enumerate() {
                        let mid = 0.5 * (glam::Vec3::from(seg.a) + glam::Vec3::from(seg.b));
                        let d = (mid - targetPt).length();
                        if d < bestD {
                            bestD = d;
                            bestIdx = Some(idx);
                        }
                    }
                    if let Some(idx) = bestIdx {
                        self.cadTool.selectedEdgeIndices.insert(idx);
                    }
                }
            }
        }
        let isSingleCurveAdd = meta.note.starts_with("SketchAddCurve");
        if !meta.polylines2d.is_empty() && !isSingleCurveAdd {
            let mut imported: Vec<crate::cadToolState::SketchEntity2D> = Vec::new();
            for poly in &meta.polylines2d {
                if poly.len() >= 2 {
                    let mut pts = poly.clone();
                    let first = pts[0];
                    let last = *pts.last().unwrap_or(&first);
                    let closed = ((first[0] - last[0]).hypot(first[1] - last[1])) < 1e-4 && pts.len() >= 3;
                    if closed {
                        pts.pop();
                    }
                    imported.push(crate::cadToolState::SketchEntity2D::Polyline { points: pts, closed });
                }
            }
            if !imported.is_empty() {
                let flags: Vec<bool> = imported
                    .iter()
                    .enumerate()
                    .map(|(i, _)| {
                        meta.curves
                            .get(i)
                            .is_some_and(|c| c.label.starts_with("construction"))
                    })
                    .collect();
                self.cadTool.sketchSession.setEntitiesWithFlags(imported, flags);
                self.cadTool.sketchSession.draftPts.clear();
            }
        }
        let createdSurfId = meta.createdSurfaceBodyId;
        let autoSelectFace = if self.cadTool.autoSelectPendingSurface {
            self.cadTool.autoSelectPendingSurface = false;
            createdSurfId
                .and_then(|sid| rep.bodies.iter().find(|b| b.bodyId == sid))
                .or_else(|| rep.bodies.iter().find(|b| b.role == "surface"))
                .map(|b| b.firstFaceId)
                .filter(|&fid| fid > 0)
        } else {
            None
        };
        if logSummary {
            let massStr = if rep.volumeM3 == 0.0 && rep.areaM2 == 0.0 {
                String::new()
            } else {
                format!(" | V={:.5} m3 | A={:.5} m2", rep.volumeM3, rep.areaM2)
            };
            let summary = format!(
                "{}{} | {} faces, {} open edges{}",
                if rep.isSolid { "Watertight Solid" } else { "Surface / Shell" },
                massStr,
                rep.faceCount,
                rep.openEdgeCount,
                if rep.note.is_empty() { String::new() } else { format!(" | {}", rep.note) }
            );
            self.pushEngineActivity("SMLib", EngineLogSeverity::Info, summary);
        }
        self.cadTool.massReport = Some(rep);
        if let Some(fid) = autoSelectFace {
            self.selectedFace = fid;
            self.selectedFaces.clear();
            self.selectedFaces.insert(fid);
            self.syncPaletteToGpu();
        }
    }

    fn applySelectCoplanar(&mut self) {
        if self.selectedFaces.is_empty() {
            return;
        }
        let allowed = self.allowedPickFaces();
        let (mn, mx) = self.activeFitBbox();
        let diag = (glam::Vec3::from(mx) - glam::Vec3::from(mn)).length().max(0.01);
        self.selectedFaces = self.topology.selectCoplanar(
            &self.selectedFaces,
            self.angleSelectDeg.min(5.0),
            diag * 1e-3,
            &allowed,
        );
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        self.syncInspectorTargetFromSelection();
    }

    fn applySelectEqualArea(&mut self) {
        if self.selectedFaces.is_empty() {
            return;
        }
        let allowed = self.allowedPickFaces();
        self.selectedFaces = self.topology.selectEqualArea(&self.selectedFaces, 0.03, &allowed);
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        self.syncInspectorTargetFromSelection();
    }

    fn applyInvertSelection(&mut self) {
        let mut next = BTreeSet::new();
        for p in &self.patches {
            if p.visible && !p.suppressed && !self.selectedFaces.contains(&p.faceId) {
                next.insert(p.faceId);
            }
        }
        self.selectedFaces = next;
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        self.syncInspectorTargetFromSelection();
    }

    pub(super) fn dumpSetupTomlMirrors(&self) {
        let Some(ref caseStr) = self.activeCaseDir else {
            return;
        };
        let meshName = match self.meshSetup.mesher.canonical() {
            MesherKind::CfMesh => "cfMesh.toml",
            MesherKind::BlockMesh => "blockMesh.toml",
            _ => "snappyHexMesh.toml",
        };
        let files: Vec<(String, Result<String, toml::ser::Error>)> = vec![
            (format!("freeFOAM/setup/{meshName}"), toml::to_string_pretty(&self.meshSetup)),
            ("freeFOAM/setup/physicsSetup.toml".into(), toml::to_string_pretty(&self.physicsSetup)),
        ];
        for (rel, res) in files {
            if let Ok(text) = res {
                self.net.send(NetCmd::RemoteWriteFile {
                    caseDir: caseStr.clone(),
                    relPath: rel,
                    content: text.replace("\r\n", "\n"),
                });
            }
        }
    }

    pub(super) fn appendEngineLog(&self, source: &str, message: &str) {
        let Some(ref caseDir) = self.activeCaseDir else {
            return;
        };
        let logDir = Path::new(caseDir).join("freeFOAM").join("logs");
        if std::fs::create_dir_all(&logDir).is_ok() {
            let logPath = logDir.join("engine.log");
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(logPath)
            {
                use std::io::Write as _;
                let ts = localTimestampString();
                let _ = writeln!(f, "[{ts}] [{source}] {message}");
            }
        }
    }

    pub(super) fn pushEngineActivity(
        &mut self,
        source: &str,
        severity: EngineLogSeverity,
        message: String,
    ) {
        let ts = localTimestampString();
        self.appendEngineLog(source, &message);
        self.engineErrors.push_front(EngineErrorItem {
            source: source.to_string(),
            message,
            timestamp: ts,
            unread: severity == EngineLogSeverity::Error,
            severity,
        });
        while self.engineErrors.len() > 300 {
            self.engineErrors.pop_back();
        }
        if severity == EngineLogSeverity::Error {
            self.errorToastUntil = Some(Instant::now() + Duration::from_secs(8));
        }
    }

    pub(super) fn pushEngineError(&mut self, rawMsg: String) {
        let lower = rawMsg.to_ascii_lowercase();
        let source = if rawMsg.starts_with("[VTK]")
            || lower.contains("vtk")
            || lower.contains("slice")
            || lower.contains("mesh")
        {
            "VTK"
        } else if rawMsg.starts_with("[Engine]") || lower.contains("restarted") || lower.contains("unreachable") {
            "Engine"
        } else {
            "SMLib"
        };
        let cleaned = rawMsg
            .strip_prefix("[VTK]")
            .or_else(|| rawMsg.strip_prefix("[SMLib]"))
            .or_else(|| rawMsg.strip_prefix("[Engine]"))
            .unwrap_or(&rawMsg)
            .trim()
            .to_string();
        self.pushEngineActivity(source, EngineLogSeverity::Error, cleaned);
        self.log(rawMsg);
    }

    fn hideSelectedFaces(&mut self) {
        if self.selectedFaces.is_empty() {
            return;
        }
        for p in &mut self.patches {
            if self.selectedFaces.contains(&p.faceId) {
                p.visible = false;
            }
        }
        for p in &mut self.skinPatches {
            if self.selectedFaces.contains(&p.faceId) {
                p.visible = false;
            }
        }
        if let Some(ref mut mo) = self.meshObject {
            for mp in &mut mo.patches {
                if mp.faceId.is_some_and(|fid| self.selectedFaces.contains(&fid)) {
                    mp.visible = false;
                }
            }
        }
        for g in &mut self.namedGroups {
            if !g.faceIds.is_empty() && g.faceIds.iter().all(|fid| self.selectedFaces.contains(fid)) {
                g.visible = false;
            }
        }
        if let Some(gid) = self.selectedGroup
            && let Some(g) = self.namedGroups.iter_mut().find(|g| g.id == gid)
        {
            g.visible = false;
        }
        self.refreshValidationAndBadges();
    }

    fn isolateSelectedFaces(&mut self) {
        if self.selectedFaces.is_empty() {
            return;
        }
        for p in &mut self.patches {
            p.visible = self.selectedFaces.contains(&p.faceId);
        }
        for p in &mut self.skinPatches {
            p.visible = self.selectedFaces.contains(&p.faceId);
        }
        if let Some(ref mut mo) = self.meshObject {
            for mp in &mut mo.patches {
                mp.visible = mp.faceId.is_some_and(|fid| self.selectedFaces.contains(&fid));
            }
        }
        for g in &mut self.namedGroups {
            g.visible = g.faceIds.iter().any(|fid| self.selectedFaces.contains(fid));
        }
        self.refreshValidationAndBadges();
    }

    fn showAllFaces(&mut self) {
        for p in &mut self.patches {
            p.visible = true;
        }
        for p in &mut self.skinPatches {
            p.visible = true;
        }
        if let Some(ref mut mo) = self.meshObject {
            for mp in &mut mo.patches {
                mp.visible = true;
            }
        }
        for g in &mut self.namedGroups {
            g.visible = true;
        }
        self.translucentFaces.clear();
        self.refreshValidationAndBadges();
    }

    fn toggleTranslucentSelected(&mut self) {
        if self.selectedFaces.is_empty() {
            return;
        }
        let allTrans = self
            .selectedFaces
            .iter()
            .all(|fid| self.translucentFaces.contains(fid));
        for &fid in &self.selectedFaces {
            if allTrans {
                self.translucentFaces.remove(&fid);
            } else {
                self.translucentFaces.insert(fid);
            }
        }
    }

    fn pointerWorldRay(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<([f32; 3], [f32; 3])> {
        let w = rect.width().max(1.0);
        let h = rect.height().max(1.0);
        let ndcX = ((pos.x - rect.left()) / w) * 2.0 - 1.0;
        let ndcY = 1.0 - ((pos.y - rect.top()) / h) * 2.0;
        let invVp = self.camera.viewProjReversedZ(w / h).inverse();
        let pNearClip = invVp * glam::Vec4::new(ndcX, ndcY, 1.0, 1.0);
        let pFarClip = invVp * glam::Vec4::new(ndcX, ndcY, 0.1, 1.0);
        if pNearClip.w.abs() < 1e-6 || pFarClip.w.abs() < 1e-6 {
            return None;
        }
        let pNear = pNearClip.truncate() / pNearClip.w;
        let pFar = pFarClip.truncate() / pFarClip.w;
        let dir = (pFar - pNear).normalize_or_zero();
        if dir.length_squared() < 1e-8 {
            return None;
        }
        Some((pNear.to_array(), dir.to_array()))
    }

    pub(super) fn clearSelectionSavingPrevious(&mut self) {
        if !self.selectedFaces.is_empty() {
            self.lastNonEmptySelection = self.selectedFaces.clone();
        } else if self.selectedFace != 0 {
            self.lastNonEmptySelection.clear();
            self.lastNonEmptySelection.insert(self.selectedFace);
        }
        self.selectedFace = 0;
        self.selectedFaces.clear();
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        self.selectedEdgeIdx = None;
        self.selectedVertexIdx = None;
        self.depthPeelHits.clear();
        self.depthPeelCursor = 0;
        self.cadTool.selectedEdgeIndices.clear();
        self.cadTool.gizmo.kernelFrameValid = false;
        self.syncInspectorTargetFromSelection();
        self.syncPaletteToGpu();
    }

    pub(super) fn restorePreviousSelection(&mut self) -> bool {
        if self.lastNonEmptySelection.is_empty() {
            return false;
        }
        let valid: BTreeSet<u32> = self
            .lastNonEmptySelection
            .iter()
            .copied()
            .filter(|fid| self.topology.faceCentroids.contains_key(fid))
            .collect();
        if valid.is_empty() {
            self.pushConsoleLine("Command: Previous selection no longer exists on current B-Rep.".into());
            return false;
        }
        self.selectedFaces = valid;
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.selectedGroup = None;
        self.selectedMeshPatch = None;
        let cnt = self.selectedFaces.len();
        self.syncInspectorTargetFromSelection();
        self.syncPaletteToGpu();
        self.pushConsoleLine(format!("Command: Restored previous selection ({cnt} faces)."));
        true
    }

    pub(super) fn handleEscapeKey(&mut self, ctx: &egui::Context, paletteDirty: &mut bool) {
        let hadKbFocus = ctx.egui_wants_keyboard_input();
        if hadKbFocus {
            if let Some(fid) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(fid));
            }
            if !self.cadTool.activeTool.isInteractive() {
                return;
            }
        }

        if self.liveTxnActive {
            self.abortLiveCadOp();
            *paletteDirty = true;
            return;
        }

        if self.cadTool.activeTool == ActiveCadTool::Sketch2D {
            if !self.cadTool.sketchSession.draftPts.is_empty() || self.cadTool.liveDim.active {
                self.cadTool.sketchSession.draftPts.clear();
                self.cadTool.liveDim.clear();
                return;
            }
            self.cadTool.resetToSelect();
            self.activeSketchGroupId = None;
            *paletteDirty = true;
            return;
        }

        let hasSubMode = self.boxZoomMode
            || self.probeMode
            || self.measureMode
            || self.pickLocationInMeshMode
            || self.boxDragStart.is_some()
            || self.cadTool.boxSelectMode
            || self.cadTool.pickOriginPending
            || self.cadTool.pickFaceUcsPending
            || self.cadTool.gizmo.dragging
            || self.cadTool.activeTool.isInteractive();

        if hasSubMode {
            self.boxZoomMode = false;
            self.boxZoomDrag = None;
            self.probeMode = false;
            self.measureMode = false;
            self.measurePickA = None;
            self.pickLocationInMeshMode = false;
            self.boxDragStart = None;
            self.boxDragCurrent = None;
            self.cadTool.resetToSelect();
            *paletteDirty = true;
            return;
        }

        if !self.selectedFaces.is_empty()
            || self.selectedFace != 0
            || self.selectedGroup.is_some()
            || self.selectedEdgeIdx.is_some()
            || self.selectedVertexIdx.is_some()
            || !self.depthPeelHits.is_empty()
        {
            self.clearSelectionSavingPrevious();
            *paletteDirty = true;
        }
    }

    pub(super) fn pumpNextReplayOp(&mut self) {
        if self.activeReplayTargetOpId.is_some() {
            return;
        }
        let Some((opId, opCode, reqBytes)) = self.pendingReplayQueue.pop_front() else {
            return;
        };
        self.activeReplayTargetOpId = Some(opId);
        self.cadBusy = Some((
            format!("Regenerating '{}' on NVIDIA SMLib kernel...", opCode.asStr()),
            Instant::now(),
        ));
        self.net.send(NetCmd::CadOperationRaw { opCode, reqBytes });
    }

    pub(super) fn replayHistoryFrom(&mut self, changedIdx: usize) {
        if self.liveTxnActive {
            self.abortLiveCadOp();
        }
        let limit = self.rollbackIndex.min(self.history.len());
        let start = changedIdx.min(limit);
        let baseOp = self.history[..start]
            .iter()
            .rev()
            .find(|op| !op.suppressed && !op.chainHash.is_empty())
            .cloned();
        let cacheDir = self.activeCacheDir();
        let toReplay: Vec<(u32, CadOpCodeSpec, Vec<u8>)> = self.history[start..limit]
            .iter()
            .filter(|op| {
                !op.suppressed
                    && !op.isGroup
                    && !op.paramsFbs.is_empty()
                    && op.opKind != "Import"
            })
            .map(|op| {
                let oc = CadOpCodeSpec::fromName(&op.opKind);
                let liveBytes = rewrapCadOpWithCacheDir(&op.paramsFbs, oc, &cacheDir);
                (op.id, oc, liveBytes)
            })
            .collect();

        if toReplay.is_empty() {
            self.pendingReplayQueue.clear();
            self.activeReplayTargetOpId = None;
            self.applyActiveHistoryState(false);
            return;
        }
        self.pendingReplayQueue = toReplay.into_iter().collect();
        self.activeReplayTargetOpId = None;
        if let Some(base) = baseOp {
            let snapName = if base.snapshotName.is_empty() {
                self.projectName.clone()
            } else {
                base.snapshotName
            };
            self.net.send(NetCmd::CadLoadCache {
                cacheDir,
                chainHash: base.chainHash,
                restoreName: Some(snapName),
            });
        } else {
            self.bodies.clear();
            self.patches.clear();
            self.topology.clear();
            self.cadTool.gizmo.kernelFrameValid = false;
            if let Ok(mut shared) = self.gpuShared.lock() {
                shared.clearScene = true;
                shared.pendingUploads.clear();
            }
            self.net.send(NetCmd::CadOperation {
                opCode: CadOpCodeSpec::DeleteBody,
                params: CadOpParamsSpec {
                    allBodies: true,
                    ..Default::default()
                },
                cacheDir,
            });
        }
    }

    fn isSketchHistoryOp(kind: &str) -> bool {
        matches!(
            kind,
            "SketchAddCurve"
                | "SketchCurve"
                | "SketchGroup"
                | "SketchOffset2D"
                | "SketchFillet2D"
                | "SketchTrim2D"
                | "SketchBoolean2D"
                | "SketchSectionFromBrep"
        )
    }

    pub(super) fn rollbackHistoryTo(&mut self, idx: usize) {
        if self.liveTxnActive {
            self.abortLiveCadOp();
        }
        self.pendingReplayQueue.clear();
        self.activeReplayTargetOpId = None;
        let prevIdx = self.rollbackIndex.min(self.history.len());
        let nextIdx = idx.min(self.history.len());
        let stayInSketch = self.cadTool.activeTool == ActiveCadTool::Sketch2D && {
            let lo = prevIdx.min(nextIdx);
            let hi = prevIdx.max(nextIdx);
            lo < hi
                && self.history[lo..hi]
                    .iter()
                    .all(|op| Self::isSketchHistoryOp(&op.opKind))
        };
        if stayInSketch && nextIdx < prevIdx {
            self.cadTool.sketchSession.draftPts.clear();
            self.cadTool.liveDim.clear();
        }
        self.rollbackIndex = nextIdx;
        self.pushConsoleLine(format!(
            "Command: History rolled back to step {}/{}",
            self.rollbackIndex,
            self.history.len()
        ));
        self.applyActiveHistoryState(stayInSketch);
    }

    fn applyActiveHistoryState(&mut self, preserveSketchTool: bool) {
        let limit = self.rollbackIndex.min(self.history.len());
        let hasActiveOps = self.history[..limit].iter().any(|op| !op.suppressed);
        let sendClearScene = |this: &mut Self| {
            this.cadTool.sketchSession.clear();
            this.cadTool.gizmo.kernelFrameValid = false;
            this.activeSketchGroupId = None;
            this.bodies.clear();
            this.patches.clear();
            this.topology.clear();
            if let Ok(mut shared) = this.gpuShared.lock() {
                shared.clearScene = true;
                shared.pendingUploads.clear();
            }
            this.net.send(NetCmd::CadOperation {
                opCode: CadOpCodeSpec::DeleteBody,
                params: CadOpParamsSpec {
                    allBodies: true,
                    ..Default::default()
                },
                cacheDir: this.activeCacheDir(),
            });
        };

        if limit == 0 || !hasActiveOps {
            self.historyCadHidden = true;
            self.selectedFace = 0;
            self.selectedFaces.clear();
            self.depthPeelHits.clear();
            self.depthPeelCursor = 0;
            sendClearScene(self);
            if !preserveSketchTool {
                self.cadTool.resetToSelect();
            }
            self.syncPaletteToGpu();
            self.refreshValidationAndBadges();
            return;
        }

        let targetOp = self.history[..limit]
            .iter()
            .rev()
            .find(|op| !op.suppressed && !op.chainHash.is_empty())
            .cloned();

        let Some(target) = targetOp else {
            self.historyCadHidden = false;
            sendClearScene(self);
            self.syncPaletteToGpu();
            self.refreshValidationAndBadges();
            return;
        };

        self.historyCadHidden = false;
        self.meshLocCache = None;
        self.blockMeshFresh = false;
        self.activeJobKind = 0;
        self.selectedFace = 0;
        self.selectedFaces.clear();
        self.depthPeelHits.clear();
        self.depthPeelCursor = 0;
        if !preserveSketchTool {
            self.cadTool.resetToSelect();
        }

        let cacheDir = self.activeCacheDir();
        let snapName = if target.snapshotName.is_empty() {
            self.projectName.clone()
        } else {
            target.snapshotName.clone()
        };
        let cadmPath = Path::new(&cacheDir)
            .join("cadm")
            .join(format!("{}.cadm", target.chainHash));
        let diskChunk = std::fs::read(&cadmPath)
            .ok()
            .and_then(|b| CadmChunk::decode(&b).ok());

        if let Some(chunk) = diskChunk {
            self.bodies.clear();
            self.patches.clear();
            self.topology.clear();
            self.nextBodyId = 1;
            let srcPath = self.sourceCadPath.clone();
            let srcHash = self.sourceHash.clone();
            self.chainHash = Some(target.chainHash.clone());
            self.loadCadmChunk(
                snapName,
                chunk,
                srcPath,
                srcHash,
                Some(target.chainHash.clone()),
                false,
                false,
                true,
                None,
            );
            NamedPatchManager::rematchAfterReload(&mut self.namedGroups, &self.topology);
            self.syncPaletteToGpu();
            self.refreshValidationAndBadges();
            self.net.send(NetCmd::CadLoadCache {
                cacheDir,
                chainHash: target.chainHash,
                restoreName: None,
            });
        } else {
            self.net.send(NetCmd::CadLoadCache {
                cacheDir,
                chainHash: target.chainHash,
                restoreName: Some(snapName),
            });
        }
    }

    pub(super) fn openInspectorWindow(&mut self, target: InspectorTarget) {
        if target == InspectorTarget::None {
            return;
        }
        if !self.openInspectors.contains(&target) {
            self.openInspectors.push(target);
        }
        self.inspectorTarget = target;
        self.showInspectorWin = true;
        self.inspectorBringToFront = Some(target);
    }

    pub(super) fn openSingleInspectorWindow(&mut self, target: InspectorTarget) {
        self.openInspectors.clear();
        if target != InspectorTarget::None {
            self.openInspectors.push(target);
            self.inspectorTarget = target;
            self.showInspectorWin = true;
            self.inspectorBringToFront = Some(target);
        } else {
            self.inspectorTarget = InspectorTarget::None;
            self.showInspectorWin = false;
        }
    }

    pub(super) fn dispatchAsyncMeshingStl(&mut self, sigHex: String, metaPath: Option<PathBuf>) -> bool {
        if self.bodies.is_empty() || self.settings.connectionMode.isRemote() {
            return false;
        }
        let Some(ref caseDir) = self.activeCaseDir else {
            return false;
        };
        let hiddenBodies: Vec<u32> = self
            .bodies
            .iter()
            .filter(|b| b.suppressed)
            .map(|b| b.bodyId)
            .collect();
        let triDir = PathBuf::from(caseDir).join("constant").join("triSurface");
        let stlPath = triDir.join(format!("{}.stl", crate::app::appMesh::sanitizeSolidName(&self.projectName)));
        let mut specParts: Vec<String> = Vec::new();
        for g in &self.namedGroups {
            if g.suppressed || g.faceIds.is_empty() {
                continue;
            }
            let sname = crate::app::appMesh::sanitizeSolidName(&g.name);
            let idList: Vec<String> = g.faceIds.iter().map(|id| id.to_string()).collect();
            specParts.push(format!("{sname}={}", idList.join(",")));
        }
        let patchSpec = specParts.join(";");
        self.cadBusy = Some(("Exporting SMLib STL (3.0 deg)...".into(), Instant::now()));
        self.net.send(NetCmd::ExportMeshingStl {
            path: stlPath.to_string_lossy().to_string(),
            angleDeg: 3.0,
            patchSpec,
            hiddenBodies,
            sigHex,
            metaPath,
        });
        true
    }

    fn exportNamedPatchesStlAction(&mut self) {
        let hiddenBodies: BTreeSet<u32> = self
            .bodies
            .iter()
            .filter(|b| b.suppressed)
            .map(|b| b.bodyId)
            .collect();
        let triDir = if let Some(ref caseDir) = self.activeCaseDir {
            PathBuf::from(caseDir).join("constant").join("triSurface")
        } else if let Some(folder) = rfd::FileDialog::new()
            .set_title("Select folder for Named Patch STL export")
            .pick_folder()
        {
            folder
        } else {
            return;
        };
        let _ = std::fs::create_dir_all(&triDir);
        let stlPath = triDir.join(format!("{}.stl", sanitizeSolidName(&self.projectName)));
        if !self.bodies.is_empty() && !self.settings.connectionMode.isRemote() {
            let mut specParts: Vec<String> = Vec::new();
            for g in &self.namedGroups {
                if g.suppressed || g.faceIds.is_empty() {
                    continue;
                }
                let sname = sanitizeSolidName(&g.name);
                let idList: Vec<String> = g.faceIds.iter().map(|id| id.to_string()).collect();
                specParts.push(format!("{sname}={}", idList.join(",")));
            }
            let patchSpec = specParts.join(";");
            let hiddenVec: Vec<u32> = hiddenBodies.iter().copied().collect();
            let stlStr = stlPath.to_string_lossy().to_string();
            let sigHex = format!("{:016x}", self.cadStlSignature());
            let metaPath = self.activeCaseDir.as_ref().map(|d| {
                PathBuf::from(d).join("freeFOAM").join("setup").join("stlState.toml")
            });
            self.cadBusy = Some(("Exporting SMLib STL (3.0 deg)...".into(), Instant::now()));
            self.net.send(NetCmd::ExportMeshingStl {
                path: stlStr,
                angleDeg: 3.0,
                patchSpec,
                hiddenBodies: hiddenVec,
                sigHex,
                metaPath,
            });
            return;
        }
        let mut out = String::new();
        let mut totalTris: usize = 0;
        let mut assigned: BTreeSet<u32> = BTreeSet::new();
        for g in &self.namedGroups {
            if g.suppressed {
                continue;
            }
            let sname = sanitizeSolidName(&g.name);
            out.push_str(&format!("solid {sname}
"));
            for &fid in &g.faceIds {
                assigned.insert(fid);
                if let Some(tris) = self.topology.faceTris.get(&fid) {
                    for tri in tris {
                        let e1 = tri[1] - tri[0];
                        let e2 = tri[2] - tri[0];
                        let n = e1.cross(e2).normalize_or_zero();
                        out.push_str(&format!(
                            "  facet normal {} {} {}
    outer loop
      vertex {} {} {}
      vertex {} {} {}
      vertex {} {} {}
    endloop
  endfacet
",
                            n.x, n.y, n.z,
                            tri[0].x, tri[0].y, tri[0].z,
                            tri[1].x, tri[1].y, tri[1].z,
                            tri[2].x, tri[2].y, tri[2].z
                        ));
                        totalTris += 1;
                    }
                }
            }
            out.push_str(&format!("endsolid {sname}
"));
        }
        let mut wallTris = String::new();
        for p in &self.patches {
            if p.suppressed || hiddenBodies.contains(&p.bodyId) || assigned.contains(&p.faceId) {
                continue;
            }
            if let Some(tris) = self.topology.faceTris.get(&p.faceId) {
                for tri in tris {
                    let e1 = tri[1] - tri[0];
                    let e2 = tri[2] - tri[0];
                    let n = e1.cross(e2).normalize_or_zero();
                    wallTris.push_str(&format!(
                        "  facet normal {} {} {}
    outer loop
      vertex {} {} {}
      vertex {} {} {}
      vertex {} {} {}
    endloop
  endfacet
",
                        n.x, n.y, n.z,
                        tri[0].x, tri[0].y, tri[0].z,
                        tri[1].x, tri[1].y, tri[1].z,
                        tri[2].x, tri[2].y, tri[2].z
                    ));
                    totalTris += 1;
                }
            }
        }
        if !wallTris.is_empty() {
            out.push_str("solid wall
");
            out.push_str(&wallTris);
            out.push_str("endsolid wall
");
        }
        match std::fs::write(&stlPath, out.as_bytes()) {
            Ok(()) => {
                let msg = format!("Exported Named Patch STL ({totalTris} tris) -> {}", stlPath.display());
                self.pushConsoleLine(format!("Command: {msg}"));
                self.log(msg);
                self.caseBrowser.refresh();
            }
            Err(e) => {
                let msg = format!("STL Export failed: {e}");
                self.pushConsoleLine(format!("Command: {msg}"));
                self.log(msg);
            }
        }
    }

    fn removeBody(&mut self, bodyId: u32) {
        if bodyId == SKIN_BODY_ID {
            self.clearSkinMesh();
            return;
        }
        let removedName = self
            .bodies
            .iter()
            .find(|b| b.bodyId == bodyId)
            .map(|b| b.name.clone())
            .unwrap_or_else(|| format!("body_{bodyId}"));

        self.bodies.retain(|b| b.bodyId != bodyId);
        let removedFids: BTreeSet<u32> = self
            .patches
            .iter()
            .filter(|p| p.bodyId == bodyId)
            .map(|p| p.faceId)
            .collect();
        self.patches.retain(|p| p.bodyId != bodyId);
        self.topology.removeBody(bodyId);
        self.meshLocCache = None;
        self.blockMeshFresh = false;
        self.activeJobKind = 0;
        if !removedFids.is_empty() {
            let groupIds: Vec<u32> = self.namedGroups.iter().map(|g| g.id).collect();
            for gid in groupIds {
                NamedPatchManager::removeFacesFromGroup(
                    &mut self.namedGroups,
                    gid,
                    &removedFids,
                );
            }
        }
        self.selectedFaces.retain(|fid| !removedFids.contains(fid));
        if removedFids.contains(&self.selectedFace) {
            self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        }
        if let Some(gid) = self.selectedGroup
            && !self.namedGroups.iter().any(|g| g.id == gid)
        {
            self.selectedGroup = None;
        }
        self.syncInspectorTargetFromSelection();

        if let Ok(mut shared) = self.gpuShared.lock() {
            if self.bodies.is_empty() {
                shared.clearScene = true;
            } else {
                shared.removeBodyIds.push(bodyId);
            }
        }
        if self.servers.cadConnected {
            self.dispatchCadOp(
                CadOpCodeSpec::DeleteBody,
                CadOpParamsSpec {
                    bodyId,
                    ..CadOpParamsSpec::default()
                },
                format!("Delete '{removedName}'"),
                false,
            );
        }
        self.syncPaletteToGpu();
        self.refreshValidationAndBadges();
        self.pushConsoleLine(format!(
            "Command: Removed body #{bodyId} ('{removedName}', {} faces). Remaining: {} bodies.",
            removedFids.len(),
            self.bodies.len()
        ));
    }

    fn pushConsoleLine(&mut self, line: String) {
        let source = if line.contains("[SMLib]")
            || line.contains("[cadm]")
            || line.contains("[stl]")
            || line.contains("[STL]")
            || line.contains("Sketch 2D:")
            || line.contains("Compass:")
            || line.contains("CAD Tool")
            || line.contains("Move Anchor")
            || line.contains("Geometry:")
        {
            "SMLib"
        } else if line.contains("[VTK]")
            || line.contains("[Quality:")
            || line.contains("[freeFOAMEngine]")
            || line.contains("SkinMesh")
        {
            "VTK"
        } else if line.contains("[HashGate]")
            || line.contains("[Engine]")
            || line.contains("[CaseSnapshot]")
            || line.contains("[checkMesh]")
            || line.contains("[Sync]")
            || line.contains("[Interference]")
        {
            "Engine"
        } else {
            "Command"
        };
        let lower = line.to_ascii_lowercase();
        let severity = if lower.contains("failed")
            || lower.contains("error")
            || lower.contains("rejected")
            || lower.contains("unreachable")
        {
            EngineLogSeverity::Error
        } else if lower.contains("warn")
            || lower.contains("offline")
            || lower.contains("cannot")
            || lower.contains("clamped")
            || lower.contains("cancelled")
        {
            EngineLogSeverity::Warn
        } else {
            EngineLogSeverity::Info
        };
        let mut cleaned = line.trim();
        for prefix in [
            "Command Error:",
            "Command:",
            "Warning:",
            "[SMLib]",
            "[cadm]",
            "[stl]",
            "[STL]",
            "[VTK]",
            "[Engine]",
        ] {
            if let Some(rest) = cleaned.strip_prefix(prefix) {
                cleaned = rest.trim();
            }
        }
        let msg = if cleaned.is_empty() {
            line.trim().to_string()
        } else {
            cleaned.to_string()
        };
        self.pushEngineActivity(source, severity, msg);
    }

    fn activeCadTriangles(&self) -> Vec<[[f32; 3]; 3]> {
        let hiddenBodies: BTreeSet<u32> = self
            .bodies
            .iter()
            .filter(|b| !b.visible || b.suppressed)
            .map(|b| b.bodyId)
            .collect();
        let mut tris = Vec::new();
        for p in &self.patches {
            if p.suppressed || hiddenBodies.contains(&p.bodyId) {
                continue;
            }
            if let Some(ft) = self.topology.faceTris.get(&p.faceId) {
                for t in ft {
                    tris.push([t[0].to_array(), t[1].to_array(), t[2].to_array()]);
                }
            }
        }
        tris
    }

    fn syncPaletteToGpu(&mut self) {
        self.syncGroupVisualsToPatches();
        if let Some(mo) = &self.meshObject {
            for sp in &mut self.skinPatches {
                if let Some(mp) = mo
                    .patches
                    .iter()
                    .find(|mp| mp.faceId == Some(sp.faceId) || mp.name.eq_ignore_ascii_case(&sp.name))
                {
                    sp.color = mp.color;
                    sp.visible = mp.visible && mo.visible;
                    sp.suppressed = mp.suppressed;
                    sp.name = mp.name.clone();
                    sp.role = Self::roleIdToPatchRole(&mp.roleId);
                }
            }
        }
        let hiddenBodies: BTreeSet<u32> = self
            .bodies
            .iter()
            .filter(|b| !b.visible || b.suppressed)
            .map(|b| b.bodyId)
            .collect();
        let cadActive = self.showCad && !self.historyCadHidden;

        if let Ok(mut shared) = self.gpuShared.lock() {
            let mut maxIdx = 1usize;
            let mut visibilityChanged = false;
            for (p, layerVisible) in self
                .patches
                .iter()
                .map(|p| (p, cadActive && !hiddenBodies.contains(&p.bodyId)))
                .chain(self.skinPatches.iter().map(|p| (p, self.showSkinMesh)))
            {
                let idx = p.faceId as usize;
                if idx < shared.palette.len() {
                    if idx + 1 > maxIdx {
                        maxIdx = idx + 1;
                    }
                    let state = if !layerVisible || !p.visible || p.suppressed {
                        PAL_HIDDEN
                    } else if self.selectedFaces.contains(&p.faceId)
                        || self.selectedMeshPatch.is_some_and(|mpId| {
                            self.meshObject.as_ref().is_some_and(|mo| {
                                mo.patches
                                    .iter()
                                    .any(|mp| mp.id == mpId && mp.faceId == Some(p.faceId))
                            })
                        })
                    {
                        PAL_SELECTED
                    } else if self.hoveredFaces.contains(&p.faceId)
                        || (self.hoveredFace != 0 && p.faceId == self.hoveredFace)
                    {
                        PAL_HOVERED
                    } else if self.translucentFaces.contains(&p.faceId) {
                        PAL_TRANSLUCENT
                    } else {
                        PAL_VISIBLE
                    };
                    let prevHidden = shared.palette[idx][3] == PAL_HIDDEN;
                    let nextHidden = state == PAL_HIDDEN;
                    if prevHidden != nextHidden {
                        visibilityChanged = true;
                    }
                    shared.palette[idx] = [p.color[0], p.color[1], p.color[2], state];
                }
            }
            if self.crinkleFaceId != 0 && (self.crinkleFaceId as usize) < shared.palette.len() {
                let cidx = self.crinkleFaceId as usize;
                shared.palette[cidx] = [216, 174, 114, PAL_VISIBLE];
                if cidx + 1 > maxIdx {
                    maxIdx = cidx + 1;
                }
            }
            shared.paletteActiveLen = maxIdx;
            if visibilityChanged {
                shared.paletteVisEpoch = shared.paletteVisEpoch.wrapping_add(1);
            }
            shared.paletteDirty = true;
        }
    }

    fn log(&mut self, msg: impl Into<String>) {
        self.activityLog.push(msg.into());
        if self.activityLog.len() > 200 {
            self.activityLog.remove(0);
        }
    }

}

fn winToWslPath(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let trimmed = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        let drive = (bytes[0] as char).to_ascii_lowercase();
        let rest = trimmed[2..].replace('\\', "/");
        if rest.starts_with('/') {
            return format!("/mnt/{drive}{rest}");
        }
        return format!("/mnt/{drive}/{rest}");
    }
    trimmed.replace('\\', "/")
}

fn computeFlowDir(
    roleId: &str,
    fieldBcs: &BTreeMap<String, FieldBcConfig>,
    outwardNormal: [f32; 3],
) -> Option<glam::Vec3> {
    let n = glam::Vec3::from_array(outwardNormal).normalize_or_zero();
    match roleId {
        "inlet" => {
            if let Some(uBc) = fieldBcs.get("U")
                && let Some(v) = uBc.params.get("value").and_then(|p| p.asVec3())
            {
                let vec = glam::Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
                if vec.length_squared() > 1e-8 {
                    return Some(vec.normalize());
                }
            }
            (n.length_squared() > 1e-8).then_some(-n)
        }
        "outlet" => (n.length_squared() > 1e-8).then_some(n),
        _ => None,
    }
}

fn buildBcSummary(
    roleLabel: &str,
    fieldBcs: &BTreeMap<String, FieldBcConfig>,
    areaM2: f64,
    pField: &str,
) -> String {
    let mut parts = vec![roleLabel.to_string()];
    if let Some(uBc) = fieldBcs.get("U") {
        if let Some(v) = uBc.params.get("value").and_then(|p| p.asVec3()) {
            parts.push(format!("U=({:.2}, {:.2}, {:.2}) m/s", v[0], v[1], v[2]));
        } else if let Some(q) = uBc
            .params
            .get("volumetricFlowRate")
            .and_then(|p| p.asF64())
        {
            parts.push(format!("Q={q:.4} m³/s"));
        } else if let Some(m) = uBc.params.get("massFlowRate").and_then(|p| p.asF64()) {
            parts.push(format!("mÌ‡={m:.4} kg/s"));
        } else {
            parts.push(format!("U: {}", uBc.bcType));
        }
    }
    if let Some(pBc) = fieldBcs.get(pField) {
        if let Some(v) = pBc.params.get("value").and_then(|p| p.asF64()) {
            parts.push(format!("{pField}={v:.2}"));
        } else {
            parts.push(format!("{pField}: {}", pBc.bcType));
        }
    }
    if areaM2 > 0.0 {
        parts.push(format!("Area={areaM2:.4} m²"));
    }
    parts.join(" · ")
}

fn buildEndpointConfig(s: &AppSettings) -> EndpointConfig {
    let (engineUrl, computeUrl, sshTarget) = s.resolvedEndpoints();
    EndpointConfig {
        mode: s.connectionMode,
        engineUrl,
        computeUrl,
        sshTarget,
        enginePort: s.enginePort,
        computePort: s.computePort,
        token: s.engineToken.clone(),
        wslDistro: s.wslDistro.clone(),
    }
}

fn cadmToSkinBuffers(chunk: CadmChunk, faceIdOffset: u32, patchNames: &[String]) -> SkinMeshBuffers {
    let nVerts = chunk.numVerts();
    let nTris = chunk.numTris();
    let normals = chunk.normals.unwrap_or_else(|| {
        let mut n = Vec::with_capacity(nVerts * 3);
        for _ in 0..nVerts {
            n.extend_from_slice(&[0.0, 0.0, 1.0]);
        }
        n
    });
    let mut vertFaceIds = vec![faceIdOffset + 1; nVerts];
    let mut triCounts: BTreeMap<u32, usize> = BTreeMap::new();
    if let Some(ref tfids) = chunk.triFaceIds {
        for (ti, &fid) in tfids.iter().enumerate() {
            let mapped = faceIdOffset + fid.max(1);
            *triCounts.entry(fid.max(1)).or_insert(0) += 1;
            let base = ti * 3;
            if base + 2 < chunk.indices.len() {
                for k in 0..3 {
                    let vi = chunk.indices[base + k] as usize;
                    if vi < vertFaceIds.len() {
                        vertFaceIds[vi] = mapped;
                    }
                }
            }
        }
    } else {
        triCounts.insert(1, nTris);
    }

    let mut edgePositions = Vec::new();
    let mut edgeFaceIds = Vec::new();
    if let Some(ref eidx) = chunk.edgeIndices {
        edgePositions.reserve(eidx.len());
        edgeFaceIds.reserve(eidx.len());
        for pair in eidx.chunks_exact(2) {
            let a = pair[0] as usize;
            let b = pair[1] as usize;
            if a < nVerts && b < nVerts {
                edgePositions.push([
                    chunk.positions[a * 3],
                    chunk.positions[a * 3 + 1],
                    chunk.positions[a * 3 + 2],
                ]);
                edgePositions.push([
                    chunk.positions[b * 3],
                    chunk.positions[b * 3 + 1],
                    chunk.positions[b * 3 + 2],
                ]);
                let ef = vertFaceIds[a];
                edgeFaceIds.push(ef);
                edgeFaceIds.push(ef);
            }
        }
    }

    let nPatches = patchNames.len().max(triCounts.len()).max(1);
    let mut patchStats = Vec::with_capacity(nPatches);
    for idx in 0..nPatches {
        let fid1 = (idx + 1) as u32;
        let name = patchNames
            .get(idx)
            .cloned()
            .unwrap_or_else(|| format!("patch_{fid1}"));
        let tc = *triCounts.get(&fid1).unwrap_or(&0);
        patchStats.push(SkinPatchStats {
            patchIndex: idx,
            faceId: faceIdOffset + fid1,
            name,
            patchType: "patch".into(),
            polyFaces: tc,
            triCount: tc,
            areaM2: 0.0,
        });
    }

    SkinMeshBuffers {
        positions: chunk.positions,
        normals,
        indices: chunk.indices,
        vertFaceIds,
        edgePositions,
        edgeFaceIds,
        bboxMin: chunk.bboxMin,
        bboxMax: chunk.bboxMax,
        skinPolyFaces: nTris,
        exposedCutFaces: 0,
        keptCells: 0,
        patchStats,
    }
}

fn unpackSketchEntitiesFb(
    vec: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<freeFOAMProtocol::cadRpcGenerated::ff::cad::SketchEntitySpec<'_>>>>,
) -> Vec<freeFOAMProtocol::SketchEntityInput> {
    let Some(list) = vec else {
        return Vec::new();
    };
    list.iter()
        .map(|e| freeFOAMProtocol::SketchEntityInput {
            kind: e.kind().unwrap_or_default().to_string(),
            x0: e.x0(),
            y0: e.y0(),
            x1: e.x1(),
            y1: e.y1(),
            cx: e.cx(),
            cy: e.cy(),
            width: e.width(),
            height: e.height(),
            radius: e.radius(),
            radius1: e.radius1(),
            radius2: e.radius2(),
            startDeg: e.startDeg(),
            endDeg: e.endDeg(),
            sides: e.sides(),
            degree: e.degree(),
            targetRatio: 0.5,
            iterations: 10,
            closed: e.closed(),
            points: e
                .points()
                .map(|pv| pv.iter().map(|pt| [pt.x(), pt.y()]).collect())
                .unwrap_or_default(),
        })
        .collect()
}

fn rewrapCadOpWithCacheDir(storedBytes: &[u8], fallbackOp: CadOpCodeSpec, cacheDir: &str) -> Vec<u8> {
    let Ok(req) = flatbuffers::root::<freeFOAMProtocol::cadRpcGenerated::ff::cad::CadRpcRequest>(storedBytes) else {
        return storedBytes.to_vec();
    };
    let readOptV3 = |v: Option<&freeFOAMProtocol::cadRpcGenerated::ff::cad::Vec3d>, has: bool| -> Option<[f64; 3]> {
        if has {
            v.map(|p| [p.x(), p.y(), p.z()])
        } else {
            None
        }
    };
    let params = req.params().map(|p| CadOpParamsSpec {
        bodyId: p.bodyId(),
        targetBodyId: p.targetBodyId(),
        toolBodyId: p.toolBodyId(),
        hostBodyId: p.hostBodyId(),
        bodyA: p.bodyA(),
        bodyB: p.bodyB(),
        faceId: p.faceId(),
        groupId: p.groupId(),
        faceIds: p.faceIds().map(|v| v.iter().collect()).unwrap_or_default(),
        openFaceIds: p.openFaceIds().map(|v| v.iter().collect()).unwrap_or_default(),
        capFaceIds: p.capFaceIds().map(|v| v.iter().collect()).unwrap_or_default(),
        edgeIds: p.edgeIds().map(|v| v.iter().collect()).unwrap_or_default(),
        origin: readOptV3(p.origin(), p.hasOrigin()),
        normal: readOptV3(p.normal(), p.hasNormal()),
        xAxis: readOptV3(p.xAxis(), p.hasXAxis()),
        direction: readOptV3(p.direction(), p.hasDirection()),
        translate: readOptV3(p.translate(), p.hasTranslate()),
        axisOrigin: readOptV3(p.axisOrigin(), p.hasAxisOrigin()),
        axisDir: readOptV3(p.axisDir(), p.hasAxisDir()),
        dims: readOptV3(p.dims(), p.hasDims()),
        padding: p.padding().map(|v| v.iter().collect()).unwrap_or_default(),
        centerOffset: readOptV3(p.centerOffset(), p.hasCenterOffset()),
        axisVec: readOptV3(p.axisVec(), p.hasAxisVec()),
        scaleVec: readOptV3(p.scaleVec(), p.hasScaleVec()),
        point: readOptV3(p.point(), p.hasPoint()),
        pickPoint: readOptV3(p.pickPoint(), p.hasPickPoint()),
        edgeMidpoint: readOptV3(p.edgeMidpoint(), p.hasEdgeMidpoint()),
        edgeMidpoints: p
            .edgeMidpoints()
            .map(|v| v.iter().map(|pt| [pt.x(), pt.y(), pt.z()]).collect())
            .unwrap_or_default(),
        points: p
            .points()
            .map(|v| v.iter().map(|pt| [pt.x(), pt.y(), pt.z()]).collect())
            .unwrap_or_default(),
        distanceM: p.hasDistanceM().then(|| p.distanceM()),
        angleDeg: p.hasAngleDeg().then(|| p.angleDeg()),
        totalAngleDeg: p.totalAngleDeg(),
        radiusM: p.hasRadiusM().then(|| p.radiusM()),
        radius: p.hasRadius().then(|| p.radius()),
        radius1: p.radius1(),
        radius2: p.radius2(),
        radiusStartM: p.radiusStartM(),
        radiusEndM: p.radiusEndM(),
        pipeRadiusM: p.pipeRadiusM(),
        pitchM: p.pitchM(),
        offsetM: p.offsetM(),
        thicknessM: p.thicknessM(),
        toleranceM: p.toleranceM(),
        scale: p.scale(),
        sizeRatio: p.sizeRatio(),
        heightM: p.heightM(),
        taperDeg: p.taperDeg(),
        draftDeg: p.draftDeg(),
        count: p.count(),
        sides: p.sides(),
        degree: p.degree(),
        targetRatio: p.targetRatio(),
        iterations: p.iterations(),
        kind: p.kind().unwrap_or_default().to_string(),
        mode: p.mode().unwrap_or_default().to_string(),
        extrudeType: p.extrudeType().unwrap_or_default().to_string(),
        extractMode: p.extractMode().unwrap_or_default().to_string(),
        primitive: p.primitive().unwrap_or_default().to_string(),
        shape: p.shape().unwrap_or_default().to_string(),
        axis: p.axis().unwrap_or_default().to_string(),
        name: p.name().unwrap_or_default().to_string(),
        role: p.role().unwrap_or_default().to_string(),
        path: p.path().unwrap_or_default().to_string(),
        label: p.label().unwrap_or_default().to_string(),
        stlSigHex: p.stlSigHex().unwrap_or_default().to_string(),
        clampLimit: p.clampLimit(),
        bothSides: p.bothSides(),
        keepBoth: p.keepBoth(),
        keepOriginal: p.keepOriginal(),
        keepTool: p.keepTool(),
        keepTargetBody: p.keepTargetBody(),
        keepLongest: p.keepLongest(),
        subtractModel: p.subtractModel(),
        allBodies: p.allBodies(),
        addAsNewBody: p.addAsNewBody(),
        copy: p.copy(),
        intoSolid: p.intoSolid(),
        extendedOffset: p.extendedOffset(),
        checkSelfInt: p.checkSelfInt(),
        roundCorners: p.roundCorners(),
        expandTangentChain: p.expandTangentChain(),
        fromSessionCurves: p.fromSessionCurves(),
        buildFace: p.buildFace(),
        closed: p.closed(),
        entities: unpackSketchEntitiesFb(p.entities()),
        profileA: unpackSketchEntitiesFb(p.profileA()),
        profileB: unpackSketchEntitiesFb(p.profileB()),
    });
    encodeCadRpcRequest(&CadRpcRequestSpec {
        kind: CadRpcKindSpec::Op,
        opCode: fallbackOp,
        livePhase: LivePhaseSpec::None,
        cacheDir: cacheDir.to_string(),
        chainHash: String::new(),
        paths: Vec::new(),
        importOpts: None,
        params,
    })
}
