use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::Tokens;
use crate::ui::uiKit::{self, BannerKind, ChipTone, DropdownWidth, UiDensity, UiMetrics};
use egui::{RichText, Ui};
use freeFOAMProtocol::{
    PhysicsSchemaRegistry, SolverSchema, autoFactorizeDecomp,
};
use freeFOAMProtocol::{
    DecomposeMethod, MesherKind, OpenFoamFlavor, PhysicsSetupState,
};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WizardCreationMode {
    #[default]
    PhysicsGuided,
    CloneTutorialOrCase,
    MinimalSkeleton,
}

impl WizardCreationMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::PhysicsGuided => "Physics-Guided (CfdOF)",
            Self::CloneTutorialOrCase => "Clone $FOAM_TUTORIALS / Case",
            Self::MinimalSkeleton => "Minimal Skeleton",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloneSourceKind {
    #[default]
    FoamTutorials,
    LocalFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WizardStep {
    #[default]
    Identity,
    Physics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WizardTimeAxis {
    #[default]
    Steady,
    Transient,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WizardPhaseAxis {
    #[default]
    SinglePhase,
    FreeSurfaceVof,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WizardFlowAxis {
    #[default]
    Isothermal,
    BuoyantThermal,
    Compressible,
    Special,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WizardTurbAxis {
    Laminar,
    #[default]
    Rans,
    Les,
}

#[derive(Debug, Clone)]
pub struct NewCaseRequest {
    pub caseName: String,
    pub parentDir: String,
    pub mode: WizardCreationMode,
    pub cloneSource: CloneSourceKind,
    pub tutorialRelPath: String,
    pub localCloneDir: String,
    pub cadFilePath: Option<String>,
    pub mesher: MesherKind,
    pub setup: PhysicsSetupState,
}

#[derive(Debug, Clone)]
pub struct NewCaseWizardState {
    pub open: bool,
    pub step: WizardStep,
    pub caseName: String,
    pub parentDir: String,
    pub ofFlavor: OpenFoamFlavor,
    pub mode: WizardCreationMode,
    pub cloneSource: CloneSourceKind,
    pub tutorials: Vec<String>,
    pub tutorialsLoaded: bool,
    pub tutorialFilter: String,
    pub selectedTutorial: String,
    pub localCloneDir: String,
    pub cadFilePath: String,
    pub mesher: MesherKind,
    pub nProcs: usize,
    pub decomposeMethod: DecomposeMethod,
    pub decomposeDivisions: [u32; 3],
    pub timeAxis: WizardTimeAxis,
    pub phaseAxis: WizardPhaseAxis,
    pub flowAxis: WizardFlowAxis,
    pub specialCategory: String,
    pub turbAxis: WizardTurbAxis,
    pub turbModelId: String,
    pub selectedSolverId: String,
    pub materialId: String,
    pub rheologyId: String,
    pub gravity: [f64; 3],
    pub endTime: f64,
    pub deltaT: f64,
    pub writeInterval: f64,
    pub errorMsg: Option<String>,
}

impl Default for NewCaseWizardState {
    fn default() -> Self {
        let defaultParent = std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .display()
            .to_string();
        let defaultN = 4usize;
        let divs = autoFactorizeDecomp(defaultN);
        Self {
            open: false,
            step: WizardStep::Identity,
            caseName: "newCase".into(),
            parentDir: defaultParent,
            ofFlavor: OpenFoamFlavor::OpenFoamCom,
            mode: WizardCreationMode::PhysicsGuided,
            cloneSource: CloneSourceKind::FoamTutorials,
            tutorials: Vec::new(),
            tutorialsLoaded: false,
            tutorialFilter: String::new(),
            selectedTutorial: String::new(),
            localCloneDir: String::new(),
            cadFilePath: String::new(),
            mesher: MesherKind::SnappyHexMesh,
            nProcs: defaultN,
            decomposeMethod: DecomposeMethod::Scotch,
            decomposeDivisions: [divs[0] as u32, divs[1] as u32, divs[2] as u32],
            timeAxis: WizardTimeAxis::Steady,
            phaseAxis: WizardPhaseAxis::SinglePhase,
            flowAxis: WizardFlowAxis::Isothermal,
            specialCategory: "PorousMedia".into(),
            turbAxis: WizardTurbAxis::Rans,
            turbModelId: "kOmegaSST".into(),
            selectedSolverId: "simpleFoam".into(),
            materialId: "air".into(),
            rheologyId: "Newtonian".into(),
            gravity: [0.0, 0.0, -9.81],
            endTime: 1000.0,
            deltaT: 1.0,
            writeInterval: 100.0,
            errorMsg: None,
        }
    }
}

impl NewCaseWizardState {
    pub fn openFresh(
        &mut self,
        defaultParent: Option<&str>,
        nProcs: usize,
        decomposeMethod: DecomposeMethod,
        schema: &PhysicsSchemaRegistry,
    ) {
        self.open = true;
        self.step = WizardStep::Identity;
        self.errorMsg = None;
        if let Some(p) = defaultParent.filter(|s| !s.trim().is_empty()) {
            self.parentDir = p.to_string();
        }
        self.nProcs = nProcs.max(1);
        self.decomposeMethod = decomposeMethod;
        let f = autoFactorizeDecomp(self.nProcs);
        self.decomposeDivisions = [f[0] as u32, f[1] as u32, f[2] as u32];
        self.syncSolverFromAxes(schema);
    }

    pub fn syncSolverFromAxes(&mut self, schema: &PhysicsSchemaRegistry) {
        if self.phaseAxis == WizardPhaseAxis::FreeSurfaceVof {
            self.timeAxis = WizardTimeAxis::Transient;
        }
        if self.timeAxis == WizardTimeAxis::Steady && self.turbAxis == WizardTurbAxis::Les {
            self.turbAxis = WizardTurbAxis::Rans;
        }
        let matches = resolveMatchingSolvers(
            schema,
            self.timeAxis,
            self.phaseAxis,
            self.flowAxis,
            &self.specialCategory,
            self.turbAxis,
        );
        if !matches.iter().any(|s| s.id == self.selectedSolverId) {
            if let Some(first) = matches.first() {
                self.applySolverDefaults(first);
            }
        }
        self.ensureValidTurbModel(schema);
    }

    fn applySolverDefaults(&mut self, solver: &SolverSchema) {
        self.selectedSolverId = solver.id.clone();
        self.deltaT = solver.defaultDeltaT;
        self.endTime = solver.defaultEndTime;
        self.writeInterval = solver.defaultWriteInterval;
    }

    fn ensureValidTurbModel(&mut self, schema: &PhysicsSchemaRegistry) {
        match self.turbAxis {
            WizardTurbAxis::Laminar => {
                self.turbModelId = "Laminar".into();
            }
            WizardTurbAxis::Rans => {
                let valid = schema
                    .turbulence(&self.turbModelId)
                    .is_some_and(|t| t.simulationType == "RAS");
                if !valid {
                    if let Some(t) = schema
                        .turbulenceModels
                        .iter()
                        .find(|t| t.simulationType == "RAS")
                    {
                        self.turbModelId = t.id.clone();
                    }
                }
            }
            WizardTurbAxis::Les => {
                let valid = schema
                    .turbulence(&self.turbModelId)
                    .is_some_and(|t| t.simulationType == "LES");
                if !valid {
                    if let Some(t) = schema
                        .turbulenceModels
                        .iter()
                        .find(|t| t.simulationType == "LES")
                    {
                        self.turbModelId = t.id.clone();
                    }
                }
            }
        }
    }

    pub fn isValidCaseName(&self) -> bool {
        let name = self.caseName.trim();
        !name.is_empty()
            && !name.contains('/')
            && !name.contains('\\')
            && !name.contains("..")
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    }

    pub fn targetPath(&self) -> PathBuf {
        Path::new(self.parentDir.trim()).join(self.caseName.trim())
    }

    pub fn buildRequest(&self) -> NewCaseRequest {
        let mut setup = PhysicsSetupState::default();
        setup.solverId = self.selectedSolverId.clone();
        setup.turbulenceId = self.turbModelId.clone();
        setup.materialId = self.materialId.clone();
        setup.rheologyId = self.rheologyId.clone();
        setup.syncForTimeMode(self.timeAxis == WizardTimeAxis::Transient);
        setup.ofFlavor = self.ofFlavor;
        setup.gravity = self.gravity;
        setup.endTime = self.endTime;
        setup.deltaT = self.deltaT;
        setup.writeInterval = self.writeInterval;
        setup.nProcs = self.nProcs.max(1);
        setup.decomposeMethod = self.decomposeMethod;
        setup.decomposeDivisions = if matches!(
            self.decomposeMethod,
            DecomposeMethod::Hierarchical | DecomposeMethod::Simple
        ) {
            Some(self.decomposeDivisions)
        } else {
            None
        };
        let cadPath = self.cadFilePath.trim();
        NewCaseRequest {
            caseName: self.caseName.trim().to_string(),
            parentDir: self.parentDir.trim().to_string(),
            mode: self.mode,
            cloneSource: self.cloneSource,
            tutorialRelPath: self.selectedTutorial.clone(),
            localCloneDir: self.localCloneDir.trim().to_string(),
            cadFilePath: (!cadPath.is_empty()).then(|| cadPath.to_string()),
            mesher: self.mesher.canonical(),
            setup,
        }
    }
}

pub fn resolveMatchingSolvers<'a>(
    schema: &'a PhysicsSchemaRegistry,
    timeAxis: WizardTimeAxis,
    phaseAxis: WizardPhaseAxis,
    flowAxis: WizardFlowAxis,
    specialCategory: &str,
    turbAxis: WizardTurbAxis,
) -> Vec<&'a SolverSchema> {
    let wantTime = match timeAxis {
        WizardTimeAxis::Steady => "steady",
        WizardTimeAxis::Transient => "transient",
    };
    let wantVof = phaseAxis == WizardPhaseAxis::FreeSurfaceVof;
    let exact: Vec<&SolverSchema> = schema
        .solvers
        .iter()
        .filter(|s| {
            if s.timeMode != wantTime {
                return false;
            }
            if wantVof {
                return s.requiresVof;
            }
            if s.requiresVof {
                return false;
            }
            if turbAxis != WizardTurbAxis::Laminar && !s.supportsTurbulence {
                return false;
            }
            match flowAxis {
                WizardFlowAxis::Isothermal => {
                    s.category == "Incompressible" && !s.requiresThermo && !s.requiresEnergy
                }
                WizardFlowAxis::BuoyantThermal => {
                    s.category == "BuoyantHeatTransfer" || (s.requiresGravity && s.requiresEnergy)
                }
                WizardFlowAxis::Compressible => {
                    s.category == "Compressible" || (s.requiresThermo && !s.requiresGravity && s.category != "CombustionReacting")
                }
                WizardFlowAxis::Special => s.category == specialCategory,
            }
        })
        .collect();
    if !exact.is_empty() {
        return exact;
    }
    schema
        .solvers
        .iter()
        .filter(|s| s.timeMode == wantTime && s.requiresVof == wantVof)
        .collect()
}

pub fn previewCaseFiles(
    state: &NewCaseWizardState,
    schema: &PhysicsSchemaRegistry,
) -> Vec<String> {
    let mut files = Vec::new();
    match state.mode {
        WizardCreationMode::MinimalSkeleton => {
            files.extend([
                "0/".into(),
                "constant/triSurface/".into(),
                "system/decomposeParDict".into(),
                "case.foam".into(),
                "freeFOAM/project.ffproj".into(),
            ]);
        }
        WizardCreationMode::CloneTutorialOrCase => {
            let src = match state.cloneSource {
                CloneSourceKind::FoamTutorials => {
                    if state.selectedTutorial.is_empty() {
                        "<select tutorial from $FOAM_TUTORIALS>".into()
                    } else {
                        format!("$FOAM_TUTORIALS/{}", state.selectedTutorial)
                    }
                }
                CloneSourceKind::LocalFolder => {
                    if state.localCloneDir.trim().is_empty() {
                        "<select local case folder>".into()
                    } else {
                        state.localCloneDir.clone()
                    }
                }
            };
            files.push(format!("Clone from: {src}"));
            files.push("Skip: processor*/, log.*, postProcessing/".into());
            files.push("system/decomposeParDict".into());
            files.push("case.foam".into());
            files.push("freeFOAM/project.ffproj".into());
        }
        WizardCreationMode::PhysicsGuided => {
            let activeFields = schema.resolveActiveFields(&state.selectedSolverId, &state.turbModelId);
            for f in activeFields {
                files.push(format!("0/{}", f.id));
            }
            let solver = schema.solver(&state.selectedSolverId);
            if solver.is_some_and(|s| s.requiresThermo) {
                files.push("constant/thermophysicalProperties".into());
            } else {
                files.push(match state.ofFlavor {
                    OpenFoamFlavor::OpenFoamCom => "constant/transportProperties".into(),
                    OpenFoamFlavor::OpenFoamOrg => "constant/physicalProperties".into(),
                });
            }
            files.push(match state.ofFlavor {
                OpenFoamFlavor::OpenFoamCom => "constant/turbulenceProperties".into(),
                OpenFoamFlavor::OpenFoamOrg => "constant/momentumTransport".into(),
            });
            if solver.is_some_and(|s| s.requiresGravity) {
                files.push("constant/g".into());
            }
            files.push("system/controlDict".into());
            files.push("system/fvSchemes".into());
            files.push("system/fvSolution".into());
            files.push("system/decomposeParDict".into());
            files.push("Allrun".into());
            files.push("case.foam".into());
            files.push("freeFOAM/project.ffproj".into());
        }
    }
    if !state.cadFilePath.trim().is_empty()
        && let Some(fname) = Path::new(state.cadFilePath.trim())
            .file_name()
            .and_then(|s| s.to_str())
    {
        files.push(format!("constant/triSurface/{fname}"));
    }
    files
}

#[derive(Default)]
pub struct NewCaseWizardEvents {
    pub createRequest: Option<NewCaseRequest>,
    pub refreshTutorials: bool,
}

pub fn showNewCaseWizard(
    ctx: &egui::Context,
    tokens: Tokens,
    state: &mut NewCaseWizardState,
    schema: &PhysicsSchemaRegistry,
    isRemote: bool,
    remoteHostLabel: &str,
) -> NewCaseWizardEvents {
    let mut ev = NewCaseWizardEvents::default();
    if !state.open {
        return ev;
    }

    let needsStep2 = state.mode == WizardCreationMode::PhysicsGuided;
    if !needsStep2 {
        state.step = WizardStep::Identity;
    }

    let canProceedStep1 = state.isValidCaseName()
        && !state.parentDir.trim().is_empty()
        && match state.mode {
            WizardCreationMode::CloneTutorialOrCase => match state.cloneSource {
                CloneSourceKind::FoamTutorials => !state.selectedTutorial.is_empty(),
                CloneSourceKind::LocalFolder => !state.localCloneDir.trim().is_empty(),
            },
            _ => true,
        };

    let screen = ctx.content_rect();
    let mut cfg = DialogShellConfig::modal(
        "ff_new_case_wizard_dialog",
        "New OpenFOAM Case Wizard",
        SvgIcon::FilePlus,
    );
    cfg.subtitle = Some(if isRemote {
        "Remote Server-Authoritative Case Setup (CfdOF Guided)"
    } else {
        "Schema-Driven CfdOF Physics & Unified Parallel Setup"
    });
    cfg.width = (screen.width() * 0.54).clamp(640.0, 820.0);
    cfg.maxBodyHeight = (screen.height() * 0.78).clamp(480.0, 720.0);
    cfg.scrollSalt = Some(match state.step {
        WizardStep::Identity => "ncw_step1",
        WizardStep::Physics => "ncw_step2",
    });
    let step1Reason = if !state.isValidCaseName() {
        Some("Case name must contain only letters, digits, '_', '-', '.'")
    } else if state.parentDir.trim().is_empty() {
        Some("Enter or browse a parent directory first")
    } else if state.mode == WizardCreationMode::CloneTutorialOrCase {
        Some("Select a source tutorial or local case folder")
    } else {
        None
    };
    if needsStep2 && state.step == WizardStep::Identity {
        cfg.primaryLabel = "Next: Physics →";
        cfg.primaryDisabled = !canProceedStep1;
        cfg.primaryDisabledReason = step1Reason;
        cfg.extraLabel = None;
    } else if needsStep2 && state.step == WizardStep::Physics {
        cfg.primaryLabel = "Create Case";
        cfg.primaryIcon = Some(SvgIcon::CheckSquare);
        cfg.primaryDisabled = !canProceedStep1 || state.selectedSolverId.is_empty();
        cfg.primaryDisabledReason = step1Reason.or(Some("Select a compatible physics combination"));
        cfg.extraLabel = Some("← Back");
    } else {
        cfg.primaryLabel = "Create Case";
        cfg.primaryIcon = Some(SvgIcon::CheckSquare);
        cfg.primaryDisabled = !canProceedStep1;
        cfg.primaryDisabledReason = step1Reason;
        cfg.extraLabel = None;
    }

    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);

        if let Some(ref err) = state.errorMsg {
            uiKit::statusBanner(ui, tokens, BannerKind::Err, "Cannot create case", Some(err));
            ui.add_space(m.gapY);
        }

        if needsStep2 {
            let mut stepVal = state.step;
            uiKit::segmentedTabs(
                ui,
                tokens,
                m,
                &[
                    (WizardStep::Identity, "1. Case Identity & Parallel"),
                    (WizardStep::Physics, "2. Physics Matrix & Preview"),
                ],
                &mut stepVal,
                true,
            );
            if stepVal == WizardStep::Identity || canProceedStep1 {
                state.step = stepVal;
            }
            ui.add_space(m.gapY);
        }

        match state.step {
            WizardStep::Identity => {
                renderStep1Identity(ui, tokens, m, state, isRemote, remoteHostLabel, &mut ev);
            }
            WizardStep::Physics => {
                renderStep2Physics(ui, tokens, m, state, schema);
            }
        }
    });

    match outcome {
        DialogOutcome::Apply => {
            if needsStep2 && state.step == WizardStep::Identity {
                state.syncSolverFromAxes(schema);
                state.step = WizardStep::Physics;
            } else {
                ev.createRequest = Some(state.buildRequest());
                state.open = false;
            }
        }
        DialogOutcome::Extra => {
            state.step = WizardStep::Identity;
        }
        DialogOutcome::Cancel | DialogOutcome::Closed => {
            state.open = false;
        }
        DialogOutcome::None | DialogOutcome::TogglePopout | DialogOutcome::FooterAction(_) => {}
    }
    ev
}

fn renderStep1Identity(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    state: &mut NewCaseWizardState,
    isRemote: bool,
    remoteHostLabel: &str,
    ev: &mut NewCaseWizardEvents,
) {
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Folder, "Case Identity & Location");
        uiKit::formGrid(ui, "ff_ncw_identity_grid", |ui| {
            uiKit::formRow(
                ui,
                tokens,
                "Case Name",
                "Folder name (letters, digits, '_', '-', '.')",
                |ui, rm| {
                    let reserve = if state.isValidCaseName() { 0.0 } else { rm.ctrlH * 3.0 };
                    let w = (ui.available_width() - reserve).max(rm.ctrlH * 8.0);
                    uiKit::textInput(ui, tokens, rm, &mut state.caseName, w, "myCase");
                    if !state.isValidCaseName() {
                        uiKit::chip(ui, tokens, rm, "Invalid", ChipTone::Err);
                    }
                },
            );

            uiKit::formRow(
                ui,
                tokens,
                if isRemote { "Server Workspace" } else { "Parent Directory" },
                "Directory where the new case folder will be created",
                |ui, rm| {
                    let reserve = if isRemote { 0.0 } else { rm.ctrlH * 4.4 };
                    let w = (ui.available_width() - reserve).max(rm.ctrlH * 8.0);
                    uiKit::textInput(
                        ui,
                        tokens,
                        rm,
                        &mut state.parentDir,
                        w,
                        if isRemote { "~/freeFOAMCases" } else { "freeFOAMCases" },
                    );
                    if !isRemote
                        && uiKit::pillBtn(
                            ui,
                            tokens,
                            rm,
                            "Browse...",
                            Some(SvgIcon::FolderOpen),
                            None,
                            "Pick parent directory",
                        )
                        .clicked()
                        && let Some(dir) = rfd::FileDialog::new()
                            .set_title("Select Parent Directory for New Case")
                            .pick_folder()
                    {
                        state.parentDir = dir.display().to_string();
                    }
                },
            );

            let targetDisp = if isRemote {
                format!("{remoteHostLabel}:{}/{}", state.parentDir.trim(), state.caseName.trim())
            } else {
                state.targetPath().display().to_string().replace('\\', "/")
            };
            uiKit::formRowReadonly(ui, tokens, "Target Path", &targetDisp, Some(tokens.accent), true);

            uiKit::formRow(
                ui,
                tokens,
                "OpenFOAM Flavor",
                "Dictionary naming convention (OpenFOAM.com vs OpenFOAM.org)",
                |ui, rm| {
                    uiKit::segmentedTabs(
                        ui,
                        tokens,
                        rm,
                        &[
                            (OpenFoamFlavor::OpenFoamCom, OpenFoamFlavor::OpenFoamCom.label()),
                            (OpenFoamFlavor::OpenFoamOrg, OpenFoamFlavor::OpenFoamOrg.label()),
                        ],
                        &mut state.ofFlavor,
                        false,
                    );
                },
            );
        });

        if !isRemote && state.isValidCaseName() && state.targetPath().exists() {
            ui.add_space(m.gapY * 0.5);
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Warn,
                "Target folder already exists",
                Some("Existing dictionaries will be patched in-place via fFPest; comments are preserved."),
            );
        }
    });

    ui.add_space(m.gapY);

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Layers, "Creation Mode");
        uiKit::segmentedTabs(
            ui,
            tokens,
            m,
            &[
                (WizardCreationMode::PhysicsGuided, WizardCreationMode::PhysicsGuided.label()),
                (
                    WizardCreationMode::CloneTutorialOrCase,
                    WizardCreationMode::CloneTutorialOrCase.label(),
                ),
                (WizardCreationMode::MinimalSkeleton, WizardCreationMode::MinimalSkeleton.label()),
            ],
            &mut state.mode,
            true,
        );

        if state.mode == WizardCreationMode::CloneTutorialOrCase {
            ui.add_space(m.gapY * 0.8);
            uiKit::formGrid(ui, "ff_ncw_clone_grid", |ui| {
                uiKit::formRow(ui, tokens, "Clone Source", "Pick $FOAM_TUTORIALS or local folder", |ui, rm| {
                    uiKit::segmentedTabs(
                        ui,
                        tokens,
                        rm,
                        &[
                            (CloneSourceKind::FoamTutorials, "$FOAM_TUTORIALS (Live)"),
                            (CloneSourceKind::LocalFolder, "Local Case Folder"),
                        ],
                        &mut state.cloneSource,
                        false,
                    );
                });

                match state.cloneSource {
                    CloneSourceKind::FoamTutorials => {
                        if !state.tutorialsLoaded {
                            ev.refreshTutorials = true;
                        }
                        uiKit::formRow(
                            ui,
                            tokens,
                            "Search Tutorial",
                            "Filter tutorials discovered from your sourced $FOAM_TUTORIALS",
                            |ui, rm| {
                                let w = (ui.available_width() - rm.ctrlH * 4.2).max(rm.ctrlH * 8.0);
                                uiKit::textInput(
                                    ui,
                                    tokens,
                                    rm,
                                    &mut state.tutorialFilter,
                                    w,
                                    "e.g. pitzDaily, cavity, motorBike...",
                                );
                                if uiKit::pillBtn(
                                    ui,
                                    tokens,
                                    rm,
                                    "Refresh",
                                    Some(SvgIcon::RefreshCw),
                                    None,
                                    "Re-scan $FOAM_TUTORIALS",
                                )
                                .clicked()
                                {
                                    ev.refreshTutorials = true;
                                }
                            },
                        );
                        let q = state.tutorialFilter.trim().to_ascii_lowercase();
                        let filtered: Vec<&str> = state
                            .tutorials
                            .iter()
                            .filter(|t| q.is_empty() || t.to_ascii_lowercase().contains(&q))
                            .take(60)
                            .map(String::as_str)
                            .collect();
                        uiKit::formRow(
                            ui,
                            tokens,
                            "Tutorial Case",
                            "Selected OpenFOAM tutorial case to clone",
                            |ui, rm| {
                                if filtered.is_empty() {
                                    uiKit::rowLabel(
                                        ui,
                                        tokens,
                                        rm,
                                        if state.tutorialsLoaded {
                                            "No tutorials found ($FOAM_TUTORIALS not sourced)"
                                        } else {
                                            "Scanning $FOAM_TUTORIALS..."
                                        },
                                        tokens.textMuted,
                                        false,
                                        false,
                                        false,
                                    );
                                } else {
                                    if state.selectedTutorial.is_empty() {
                                        state.selectedTutorial = filtered[0].to_string();
                                    }
                                    let cur = state.selectedTutorial.clone();
                                    let cur = cur.as_str();
                                    if let Some(picked) = uiKit::strDropdown(
                                        ui,
                                        tokens,
                                        rm,
                                        "ff_ncw_tut_dd",
                                        cur,
                                        &filtered,
                                        DropdownWidth::FitContent {
                                            maxW: rm.ctrlH * 16.0,
                                        },
                                    ) {
                                        state.selectedTutorial = picked.to_string();
                                    }
                                }
                            },
                        );
                    }
                    CloneSourceKind::LocalFolder => {
                        uiKit::formRow(
                            ui,
                            tokens,
                            "Source Folder",
                            "Existing case folder to clone (excludes processor* and logs)",
                            |ui, rm| {
                                let w = (ui.available_width() - rm.ctrlH * 4.4).max(rm.ctrlH * 8.0);
                                uiKit::textInput(
                                    ui,
                                    tokens,
                                    rm,
                                    &mut state.localCloneDir,
                                    w,
                                    "Select existing case folder...",
                                );
                                if uiKit::pillBtn(
                                    ui,
                                    tokens,
                                    rm,
                                    "Browse...",
                                    Some(SvgIcon::FolderOpen),
                                    None,
                                    "Browse local case directory",
                                )
                                .clicked()
                                    && let Some(dir) = rfd::FileDialog::new()
                                        .set_title("Select Existing Case Folder to Clone")
                                        .pick_folder()
                                {
                                    state.localCloneDir = dir.display().to_string();
                                }
                            },
                        );
                    }
                }
            });
        }
    });

    ui.add_space(m.gapY);

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(
            ui,
            tokens,
            SvgIcon::Cpu,
            "Optional Geometry, Mesher & Unified Parallel (decomposeParDict)",
        );
        uiKit::formGrid(ui, "ff_ncw_parallel_grid", |ui| {
            uiKit::formRow(
                ui,
                tokens,
                "Attach CAD / STL",
                "Optional geometry copied into constant/triSurface/ and imported automatically",
                |ui, rm| {
                    let w = (ui.available_width() - rm.ctrlH * 4.4).max(rm.ctrlH * 8.0);
                    uiKit::textInput(
                        ui,
                        tokens,
                        rm,
                        &mut state.cadFilePath,
                        w,
                        "Optional (.stp, .igs, .brep, .stl, .obj)",
                    );
                    if uiKit::pillBtn(
                        ui,
                        tokens,
                        rm,
                        "Browse...",
                        Some(SvgIcon::Upload),
                        None,
                        "Select CAD or STL file",
                    )
                    .clicked()
                        && let Some(file) = rfd::FileDialog::new()
                            .set_title("Attach CAD / STL Geometry")
                            .add_filter("CAD & Mesh", &["stp", "step", "igs", "iges", "brep", "stl", "obj"])
                            .pick_file()
                    {
                        state.cadFilePath = file.display().to_string();
                    }
                },
            );

            uiKit::formRow(
                ui,
                tokens,
                "Mesher",
                "Default meshing workflow for this case",
                |ui, rm| {
                    if let Some(nextM) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        rm,
                        "ff_ncw_mesher_dd",
                        state.mesher.canonical(),
                        &MesherKind::SELECTABLE,
                        MesherKind::label,
                        DropdownWidth::FitContent {
                            maxW: rm.ctrlH * 8.0,
                        },
                    ) {
                        state.mesher = nextM;
                    }
                },
            );

            if uiKit::formRowUsize(
                ui,
                tokens,
                "Parallel Cores",
                &mut state.nProcs,
                1..=1024,
                " cores",
                "Unified core count for snappyHexMesh (OpenMPI), cfMesh (OMP_NUM_THREADS), Solver & Allrun",
            ) {
                let f = autoFactorizeDecomp(state.nProcs.max(1));
                state.decomposeDivisions = [f[0] as u32, f[1] as u32, f[2] as u32];
            }

            if state.nProcs > 1 {
                uiKit::formRow(
                    ui,
                    tokens,
                    "Decompose Method",
                    "system/decomposeParDict domain decomposition method",
                    |ui, rm| {
                        if let Some(nextD) = uiKit::enumDropdown(
                            ui,
                            tokens,
                            rm,
                            "ff_ncw_decomp_dd",
                            state.decomposeMethod,
                            &DecomposeMethod::ALL,
                            DecomposeMethod::label,
                            DropdownWidth::FitContent {
                                maxW: rm.ctrlH * 8.0,
                            },
                        ) {
                            state.decomposeMethod = nextD;
                        }
                    },
                );

                if matches!(
                    state.decomposeMethod,
                    DecomposeMethod::Hierarchical | DecomposeMethod::Simple
                ) {
                    uiKit::formRow(
                        ui,
                        tokens,
                        "Hierarchy (nx ny nz)",
                        "Auto-factorized domain divisions for hierarchical/simple decomposition",
                        |ui, rm| {
                            uiKit::ivec3Input(
                                ui,
                                tokens,
                                rm,
                                &mut state.decomposeDivisions,
                                1..=256,
                                ["nx", "ny", "nz"],
                            );
                        },
                    );
                }
            }
        });
    });
}

fn renderStep2Physics(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    state: &mut NewCaseWizardState,
    schema: &PhysicsSchemaRegistry,
) {
    let mut axesChanged = false;
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Droplet, "Physics Matrix (CfdOF Auto-Solver)");
        uiKit::formGrid(ui, "ff_ncw_physics_axes_grid", |ui| {
            uiKit::formRow(ui, tokens, "Time", "Steady-state vs Transient simulation", |ui, rm| {
                let items: &[(WizardTimeAxis, &str)] = if state.phaseAxis == WizardPhaseAxis::FreeSurfaceVof {
                    &[(WizardTimeAxis::Transient, "Transient (VOF)")]
                } else {
                    &[
                        (WizardTimeAxis::Steady, "Steady"),
                        (WizardTimeAxis::Transient, "Transient"),
                    ]
                };
                if uiKit::segmentedTabs(ui, tokens, rm, items, &mut state.timeAxis, false) {
                    axesChanged = true;
                }
            });

            uiKit::formRow(ui, tokens, "Phase", "Single-phase vs Free-Surface Volume of Fluid", |ui, rm| {
                if uiKit::segmentedTabs(
                    ui,
                    tokens,
                    rm,
                    &[
                        (WizardPhaseAxis::SinglePhase, "Single-Phase"),
                        (WizardPhaseAxis::FreeSurfaceVof, "Free-Surface (VOF)"),
                    ],
                    &mut state.phaseAxis,
                    false,
                ) {
                    axesChanged = true;
                }
            });

            if state.phaseAxis == WizardPhaseAxis::SinglePhase {
                uiKit::formRow(
                    ui,
                    tokens,
                    "Flow / Thermal",
                    "Flow regime & energy equation class",
                    |ui, rm| {
                        if uiKit::segmentedTabs(
                            ui,
                            tokens,
                            rm,
                            &[
                                (WizardFlowAxis::Isothermal, "Isothermal"),
                                (WizardFlowAxis::BuoyantThermal, "Buoyant / Thermal"),
                                (WizardFlowAxis::Compressible, "Compressible"),
                                (WizardFlowAxis::Special, "Special"),
                            ],
                            &mut state.flowAxis,
                            false,
                        ) {
                            axesChanged = true;
                        }
                    },
                );

                if state.flowAxis == WizardFlowAxis::Special {
                    let specialCats: Vec<String> = schema
                        .solvers
                        .iter()
                        .map(|s| s.category.clone())
                        .filter(|c| {
                            !matches!(
                                c.as_str(),
                                "Incompressible" | "Compressible" | "BuoyantHeatTransfer" | "Multiphase"
                            )
                        })
                        .collect::<BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    let catRefs: Vec<&str> = specialCats.iter().map(String::as_str).collect();
                    if !catRefs.is_empty() {
                        if !specialCats.iter().any(|c| c == &state.specialCategory) {
                            state.specialCategory = specialCats[0].clone();
                            axesChanged = true;
                        }
                        uiKit::formRow(
                            ui,
                            tokens,
                            "Special Category",
                            "Specialized OpenFOAM solver family",
                            |ui, rm| {
                                if let Some(nextCat) = uiKit::strDropdown(
                                    ui,
                                    tokens,
                                    rm,
                                    "ff_ncw_special_cat_dd",
                                    &state.specialCategory,
                                    &catRefs,
                                    DropdownWidth::FitContent {
                                        maxW: rm.ctrlH * 10.0,
                                    },
                                ) {
                                    state.specialCategory = nextCat.to_string();
                                    axesChanged = true;
                                }
                            },
                        );
                    }
                }
            }

            uiKit::formRow(
                ui,
                tokens,
                "Turbulence",
                "Laminar, RANS, or LES (LES requires Transient)",
                |ui, rm| {
                    let turbItems: &[(WizardTurbAxis, &str)] =
                        if state.timeAxis == WizardTimeAxis::Steady {
                            &[
                                (WizardTurbAxis::Laminar, "Laminar"),
                                (WizardTurbAxis::Rans, "RANS"),
                            ]
                        } else {
                            &[
                                (WizardTurbAxis::Laminar, "Laminar"),
                                (WizardTurbAxis::Rans, "RANS"),
                                (WizardTurbAxis::Les, "LES"),
                            ]
                        };
                    if uiKit::segmentedTabs(ui, tokens, rm, turbItems, &mut state.turbAxis, false) {
                        axesChanged = true;
                    }
                },
            );

            if state.turbAxis != WizardTurbAxis::Laminar {
                let wantSim = if state.turbAxis == WizardTurbAxis::Les {
                    "LES"
                } else {
                    "RAS"
                };
                let models: Vec<&str> = schema
                    .turbulenceModels
                    .iter()
                    .filter(|t| t.simulationType == wantSim)
                    .map(|t| t.id.as_str())
                    .collect();
                if !models.is_empty() {
                    uiKit::formRow(
                        ui,
                        tokens,
                        "Turbulence Model",
                        "Model from assets/physics/turbulenceModels.ffb",
                        |ui, rm| {
                            if let Some(nextT) = uiKit::strDropdown(
                                ui,
                                tokens,
                                rm,
                                "ff_ncw_turb_model_dd",
                                &state.turbModelId,
                                &models,
                                DropdownWidth::FitContent {
                                    maxW: rm.ctrlH * 10.0,
                                },
                            ) {
                                state.turbModelId = nextT.to_string();
                            }
                        },
                    );
                }
            }
        });
    });

    if axesChanged {
        state.syncSolverFromAxes(schema);
    }

    ui.add_space(m.gapY);

    let matched = resolveMatchingSolvers(
        schema,
        state.timeAxis,
        state.phaseAxis,
        state.flowAxis,
        &state.specialCategory,
        state.turbAxis,
    );
    let activeSolver = schema.solver(&state.selectedSolverId).or_else(|| matched.first().copied());

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Cog, "Auto-Resolved Solver & Parameters");
        uiKit::formGrid(ui, "ff_ncw_solver_grid", |ui| {
            let solverIds: Vec<&str> = matched.iter().map(|s| s.id.as_str()).collect();
            uiKit::formRow(
                ui,
                tokens,
                "Resolved Solver",
                "Automatically derived from assets/physics/solvers.ffb",
                |ui, rm| {
                    if solverIds.len() > 1 {
                        if let Some(nextS) = uiKit::strDropdown(
                            ui,
                            tokens,
                            rm,
                            "ff_ncw_solver_dd",
                            &state.selectedSolverId,
                            &solverIds,
                            DropdownWidth::FitContent {
                                maxW: rm.ctrlH * 11.0,
                            },
                        ) && let Some(s) = schema.solver(&nextS)
                        {
                            state.applySolverDefaults(s);
                        }
                    } else {
                        uiKit::chip(ui, tokens, rm, &state.selectedSolverId, ChipTone::Ok);
                    }
                },
            );

            if let Some(s) = activeSolver {
                uiKit::formRow(ui, tokens, "Description", "", |ui, rm| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&s.description)
                                .size(rm.fontSz * 0.94)
                                .color(tokens.textMuted),
                        )
                        .wrap(),
                    );
                });

                let fluidIds: Vec<&str> = schema
                    .materials
                    .iter()
                    .filter(|mat| mat.phase.eq_ignore_ascii_case("Fluid"))
                    .map(|mat| mat.id.as_str())
                    .collect();
                if !fluidIds.is_empty() {
                    uiKit::formRow(
                        ui,
                        tokens,
                        "Fluid Material",
                        "Fluid from assets/physics/materials.ffb",
                        |ui, rm| {
                            if let Some(nextMat) = uiKit::strDropdown(
                                ui,
                                tokens,
                                rm,
                                "ff_ncw_mat_dd",
                                &state.materialId,
                                &fluidIds,
                                DropdownWidth::FitContent {
                                    maxW: rm.ctrlH * 10.0,
                                },
                            ) {
                                state.materialId = nextMat.to_string();
                            }
                        },
                    );
                }

                if !s.requiresThermo && !s.requiresVof {
                    let rheoIds: Vec<&str> =
                        schema.rheologyModels.iter().map(|r| r.id.as_str()).collect();
                    if !rheoIds.is_empty() {
                        uiKit::formRow(
                            ui,
                            tokens,
                            "Rheology",
                            "Transport viscosity model",
                            |ui, rm| {
                                if let Some(nextR) = uiKit::strDropdown(
                                    ui,
                                    tokens,
                                    rm,
                                    "ff_ncw_rheo_dd",
                                    &state.rheologyId,
                                    &rheoIds,
                                    DropdownWidth::FitContent {
                                        maxW: rm.ctrlH * 10.0,
                                    },
                                ) {
                                    state.rheologyId = nextR.to_string();
                                }
                            },
                        );
                    }
                }

                if s.requiresGravity {
                    uiKit::formRow(
                        ui,
                        tokens,
                        "Gravity (m/s²)",
                        "Gravitational acceleration vector in constant/g",
                        |ui, rm| {
                            uiKit::vec3Input(ui, tokens, rm, &mut state.gravity, 0.05, -100.0..=100.0, "m/s²", 3);
                        },
                    );
                }

                uiKit::formRow(
                    ui,
                    tokens,
                    "Time Control",
                    "endTime, deltaT, and writeInterval in system/controlDict",
                    |ui, rm| {
                        uiKit::dragF64(
                            ui,
                            tokens,
                            rm,
                            &mut state.endTime,
                            1.0,
                            1e-6..=1e7,
                            "end",
                            "",
                            4,
                            "endTime",
                        );
                        uiKit::dragF64(
                            ui,
                            tokens,
                            rm,
                            &mut state.deltaT,
                            0.001,
                            1e-9..=1e4,
                            "dt",
                            "s",
                            6,
                            "deltaT",
                        );
                        uiKit::dragF64(
                            ui,
                            tokens,
                            rm,
                            &mut state.writeInterval,
                            1.0,
                            1e-6..=1e7,
                            "write",
                            "",
                            4,
                            "writeInterval",
                        );
                    },
                );
            }
        });
    });

    ui.add_space(m.gapY);

    let files = previewCaseFiles(state, schema);
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(
            ui,
            tokens,
            SvgIcon::FileCode,
            &format!("Live Files Preview ({} items)", files.len()),
        );
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = m.gapX * 0.7;
            ui.spacing_mut().item_spacing.y = m.gapY * 0.6;
            for f in &files {
                uiKit::monoChip(ui, tokens, m, f);
            }
        });
        if files.is_empty() {
            ui.label(
                RichText::new("No files scheduled.")
                    .size(m.fontSz)
                    .color(tokens.textMuted),
            );
        }
    });
}
