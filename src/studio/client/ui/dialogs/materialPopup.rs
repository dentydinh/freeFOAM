use crate::ui::dialogs::{
    DialogFooterAction, DialogOutcome, DialogShell, DialogShellConfig,
};
use egui::{RichText, Ui};
use freeFOAMProtocol::{
    MaterialSchema, MaterialSolverMode, MaterialThermoConfig, PhysicsSchemaRegistry,
    PhysicsSetupState, evaluateActiveMaterialAt, formatOpenFoamMaterialDict, formatOpenFoamScalar,
    populateMaterialConfigFromSchema, sanitizeCleanF64, sutherlandFromFluent3Coeff,
    validEnergiesFor, validEosFor, validThermoTypesForSolver, validThermosFor, validTransportsFor,
};
use freeFOAMUiKit::fonts;
use freeFOAMUiKit::svgIcons::SvgIcon;
use freeFOAMUiKit::theme::Tokens;
use freeFOAMUiKit::uiKit::{self, BannerKind, ChipTone, DropdownWidth, UiDensity, UiMetrics};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialPopupTab {
    #[default]
    ModelLaws,
    OperatingPoint,
    OpenFoamDict,
}

#[derive(Debug, Clone)]
pub struct MaterialPopupState {
    pub open: bool,
    pub filterText: String,
    pub activeTab: MaterialPopupTab,
    pub collapsedGroups: [bool; 4],
    pub showFluentHelper: bool,
    pub fluentMu0: f64,
    pub fluentT0: f64,
    pub fluentS: f64,
    pub dictDraft: String,
    pub dictDirty: bool,
    pub customDraft: MaterialSchema,
    pub cloneModalOpen: bool,
    pub dictCardOpen: bool,
}

impl Default for MaterialPopupState {
    fn default() -> Self {
        Self {
            open: false,
            filterText: String::new(),
            activeTab: MaterialPopupTab::ModelLaws,
            collapsedGroups: [false, false, true, false],
            showFluentHelper: false,
            fluentMu0: 1.716e-5,
            fluentT0: 273.15,
            fluentS: 110.4,
            dictDraft: String::new(),
            dictDirty: false,
            customDraft: MaterialSchema {
                id: "customFluid".into(),
                name: "Custom Fluid".into(),
                phase: "Fluid".into(),
                category: "Custom".into(),
                formula: "Mix".into(),
                description: "User-defined custom material".into(),
                provenance: "Custom".into(),
                rho: 1.204,
                nu: 1.516e-5,
                mu: 1.825e-5,
                cp: 1006.1,
                k: 0.0257,
                pr: 0.713,
                mw: 28.965,
                beta: 0.00341,
                tRef: 293.15,
                tempTable: Vec::new(),
            },
            cloneModalOpen: false,
            dictCardOpen: true,
        }
    }
}

#[derive(Debug, Default)]
pub struct MaterialPopupEvents {
    pub physicsChanged: bool,
    pub applyToDisk: bool,
    pub saveCustomMaterial: Option<MaterialSchema>,
}

fn matGroupIndex(mat: &MaterialSchema) -> usize {
    if mat.provenance.eq_ignore_ascii_case("Custom") || mat.category.eq_ignore_ascii_case("Custom") {
        3
    } else if mat.phase.eq_ignore_ascii_case("Solid") {
        2
    } else if mat.category.to_ascii_lowercase().contains("gas") {
        0
    } else {
        1
    }
}

fn fmtDeltaChip(val: f64, refVal: f64) -> (String, ChipTone) {
    if !refVal.is_finite() || refVal.abs() < 1e-18 || !val.is_finite() {
        return ("-".into(), ChipTone::Muted);
    }
    let pct = ((val - refVal) / refVal) * 100.0;
    let absPct = pct.abs();
    let tone = if absPct <= 2.0 {
        ChipTone::Ok
    } else if absPct <= 6.0 {
        ChipTone::Warn
    } else {
        ChipTone::Err
    };
    (format!("{pct:+.1}%"), tone)
}

#[allow(clippy::too_many_arguments)]
pub fn showMaterialSetupPopup(
    ctx: &egui::Context,
    tokens: Tokens,
    state: &mut MaterialPopupState,
    matCfg: &mut MaterialThermoConfig,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    hasCaseDir: bool,
    solverRunning: bool,
    forceFront: bool,
) -> MaterialPopupEvents {
    let mut events = MaterialPopupEvents::default();
    if !state.open {
        return events;
    }

    let solverSchema = schema.solver(&setup.solverId);
    let mode = MaterialSolverMode::fromSolver(&setup.solverId, solverSchema);
    let targetRel = mode.targetRelPath(setup.ofFlavor);
    if mode.isCompressible() {
        matCfg.coerceLegalForSolver(&setup.solverId);
    }

    let subtitle = format!(
        "{} \u{00B7} {} \u{00B7} {}",
        setup.solverId,
        mode.badgeLabel(),
        targetRel
    );
    let disabledReason = if !hasCaseDir {
        Some("Open or create a case directory first")
    } else if solverRunning {
        Some("Stop the running solver before updating constant/")
    } else {
        None
    };

    let footerActs = [DialogFooterAction {
        label: "Clone to Custom",
        icon: Some(SvgIcon::Wrench),
        enabled: true,
        tip: "",
        disabledTip: None,
    }];

    let cfg = DialogShellConfig {
        subtitle: Some(&subtitle),
        primaryLabel: "Apply to constant/",
        primaryIcon: Some(SvgIcon::Save),
        primaryDisabled: !hasCaseDir || solverRunning,
        primaryDisabledReason: disabledReason,
        footerActions: &footerActs,
        forceFront,
        guideKey: Some("physics.material.dialog"),
        ..DialogShellConfig::setupModal(
            ctx,
            "ffMaterialSetupPopup",
            "Material & Thermophysics Setup",
            SvgIcon::Database,
        )
    };

    let m = UiMetrics::forCtx(ctx, UiDensity::Form);
    let filterLow = state.filterText.trim().to_ascii_lowercase();

    let mut ctxState = (state, matCfg, setup, &mut events);
    let outcome = DialogShell::showMasterDetail(
        ctx,
        tokens,
        &cfg,
        0.30,
        &mut ctxState,
        |ui, (state, matCfg, setup, events), leftW, bodyH| {
            uiKit::row(ui, UiDensity::Inline, |ui, im| {
                uiKit::textInput(
                    ui,
                    tokens,
                    im,
                    &mut state.filterText,
                    leftW,
                    "Filter materials, formula...",
                );
            });
            ui.add_space(m.gapY * 0.4);

            let listH = (bodyH - m.ctrlH * 1.5).max(m.ctrlH * 7.5);
            let groupTitles = ["Gases", "Liquids", "Solids", "Custom"];

            egui::ScrollArea::vertical()
                .id_salt("ffMatPopupList")
                .max_height(listH)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(leftW);
                    for (gIdx, gTitle) in groupTitles.iter().enumerate() {
                        let items: Vec<&MaterialSchema> = schema
                            .materials
                            .iter()
                            .filter(|mat| {
                                matGroupIndex(mat) == gIdx
                                    && (filterLow.is_empty()
                                        || mat.name.to_ascii_lowercase().contains(&filterLow)
                                        || mat.formula.to_ascii_lowercase().contains(&filterLow)
                                        || mat.id.to_ascii_lowercase().contains(&filterLow))
                            })
                            .collect();
                        if items.is_empty() {
                            continue;
                        }
                        let mut isOpen = !state.collapsedGroups[gIdx];
                        uiKit::collapsibleGroupHeader(ui, tokens, m, &mut isOpen, gTitle, items.len());
                        state.collapsedGroups[gIdx] = !isOpen;
                        if isOpen {
                            for mat in items {
                                let isSel = setup.materialId == mat.id;
                                let tag = if !mat.formula.is_empty() {
                                    mat.formula.as_str()
                                } else {
                                    mat.category.as_str()
                                };
                                let dotCol = match gIdx {
                                    0 => tokens.accent,
                                    1 => tokens.ok,
                                    2 => tokens.textMuted,
                                    _ => tokens.warn,
                                };
                                let mut clicked = false;
                                uiKit::row(ui, UiDensity::Inline, |ui, im| {
                                    if uiKit::patchListRow(ui, tokens, im, isSel, dotCol, &mat.name, tag)
                                        .clicked()
                                    {
                                        clicked = true;
                                    }
                                });
                                if clicked {
                                    setup.materialId = mat.id.clone();
                                    matCfg.useRawOverride = false;
                                    matCfg.rawOverride.clear();
                                    populateMaterialConfigFromSchema(
                                        matCfg,
                                        mat,
                                        setup.operatingTempK,
                                        setup.operatingPressurePa,
                                        &setup.solverId,
                                    );
                                    state.dictDirty = false;
                                    state.dictDraft.clear();
                                    events.physicsChanged = true;
                                }
                            }
                        }
                        ui.add_space(m.gapY * 0.3);
                    }
                });
        },
        |ui, (state, matCfg, setup, events), rightW, bodyH| {
            let baseMat = schema.material(&setup.materialId);
            let matTitle = baseMat
                .map(|b| b.name.as_str())
                .unwrap_or(setup.materialId.as_str());

            let thermoBadge = matCfg.thermoType.clone();
            uiKit::card(ui, tokens, |ui| {
                uiKit::splitRow(
                    ui,
                    UiDensity::Form,
                    |ui, fm| {
                        uiKit::colorDot(ui, fm, tokens.accent, false);
                        uiKit::marqueeLabel(
                            ui,
                            tokens,
                            fm,
                            matTitle,
                            tokens.textPrimary,
                            true,
                            fm.ctrlH * 7.5,
                            false,
                        );
                        if let Some(bm) = baseMat
                            && let Some((lo, hi)) = bm.tempRangeK()
                        {
                            let rng = format!("NIST {lo:.0}\u{2013}{hi:.0} K");
                            uiKit::chip(ui, tokens, fm, &rng, ChipTone::Muted);
                        }
                        if mode.isCompressible() {
                            uiKit::chip(ui, tokens, fm, &thermoBadge, ChipTone::Accent);
                        }
                    },
                    |ui, fm| {
                        if let Some(bm) = baseMat
                            && !bm.tempTable.is_empty()
                            && uiKit::pillBtn(
                                ui,
                                tokens,
                                fm,
                                "Auto-Fit NIST",
                                Some(SvgIcon::RefreshCw),
                                None,
                                "physics.material.operatingTemp",
                            )
                            .clicked()
                        {
                            matCfg.useRawOverride = false;
                            matCfg.rawOverride.clear();
                            populateMaterialConfigFromSchema(
                                matCfg,
                                bm,
                                setup.operatingTempK,
                                setup.operatingPressurePa,
                                &setup.solverId,
                            );
                            state.dictDirty = false;
                            state.dictDraft.clear();
                            events.physicsChanged = true;
                        }
                    },
                );
            });

            ui.add_space(m.gapY * 0.5);
            uiKit::segmentedTabs(
                ui,
                tokens,
                m,
                &[
                    (MaterialPopupTab::ModelLaws, "Model & Laws"),
                    (MaterialPopupTab::OperatingPoint, "Operating Point"),
                    (MaterialPopupTab::OpenFoamDict, "OpenFOAM Dict"),
                ],
                &mut state.activeTab,
                false,
            );
            ui.add_space(m.gapY * 0.5);

            let detailScrollH = (bodyH - m.ctrlH * 3.8).max(m.ctrlH * 6.5);
            egui::ScrollArea::vertical()
                .id_salt(("ffMatPopupDetailScroll", state.activeTab as u8))
                .max_height(detailScrollH)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.set_width(rightW);
                    match state.activeTab {
                        MaterialPopupTab::ModelLaws => {
                            renderModelLawsTab(ui, tokens, m, state, matCfg, setup, schema, mode, events);
                        }
                        MaterialPopupTab::OperatingPoint => {
                            renderOperatingPointTab(ui, tokens, m, matCfg, setup, baseMat, mode, events);
                        }
                        MaterialPopupTab::OpenFoamDict => {
                            renderMaterialDictTab(ui, tokens, m, state, matCfg, setup, schema, mode, targetRel, events);
                        }
                    }
                });
        },
    );

    let (state, _, setup, _) = ctxState;
    match outcome {
        DialogOutcome::Apply => {
            events.applyToDisk = true;
        }
        DialogOutcome::FooterAction(0) => {
            if let Some(bm) = schema.material(&setup.materialId) {
                let mut draft = bm.evaluateAtTemp(setup.operatingTempK);
                if !bm.provenance.eq_ignore_ascii_case("Custom") {
                    draft.id = format!("{}_custom", bm.id);
                    draft.name = format!("{} (Custom)", bm.name);
                }
                state.customDraft = draft;
            }
            state.cloneModalOpen = true;
        }
        DialogOutcome::Cancel | DialogOutcome::Closed => {
            state.open = false;
            state.cloneModalOpen = false;
        }
        _ => {}
    }

    if state.cloneModalOpen {
        let cloneCfg = DialogShellConfig {
            subtitle: Some("Save a user-defined material into the Custom library"),
            primaryLabel: "Save Custom Material",
            primaryIcon: Some(SvgIcon::Save),
            forceFront: true,
            guideKey: Some("physics.material.custom"),
            ..DialogShellConfig::modal(
                "ffMaterialCloneCustomModal",
                "Clone to Custom Material",
                SvgIcon::Wrench,
            )
        };
        let cloneOut = DialogShell::show(ctx, tokens, &cloneCfg, |ui| {
            renderCustomMaterialForm(ui, tokens, state);
        });
        match cloneOut {
            DialogOutcome::Apply => {
                state.customDraft.category = "Custom".into();
                state.customDraft.provenance = "Custom".into();
                events.saveCustomMaterial = Some(state.customDraft.clone());
                events.physicsChanged = true;
                state.cloneModalOpen = false;
            }
            DialogOutcome::Cancel | DialogOutcome::Closed => {
                state.cloneModalOpen = false;
            }
            _ => {}
        }
    }

    events
}

#[allow(clippy::too_many_arguments)]
fn renderModelLawsTab(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    state: &mut MaterialPopupState,
    matCfg: &mut MaterialThermoConfig,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    mode: MaterialSolverMode,
    events: &mut MaterialPopupEvents,
) {
    if mode.isCompressible() {
        let allowedTypes = validThermoTypesForSolver(&setup.solverId);
        let eosOpts = validEosFor(&matCfg.thermoType);
        let thermoOpts = validThermosFor(&matCfg.thermoType, &matCfg.equationOfState);
        let transOpts = validTransportsFor(&matCfg.thermoType, &matCfg.equationOfState, &matCfg.thermoModel);
        let energyOpts = validEnergiesFor(
            &matCfg.thermoType,
            &matCfg.equationOfState,
            &matCfg.thermoModel,
            &matCfg.transportModel,
        );

        uiKit::card(ui, tokens, |ui| {
            uiKit::splitRow(
                ui,
                UiDensity::Inline,
                |ui, im| {
                    ui.label(fonts::semibold("Thermophysical Model (thermoType)", im.fontSz, tokens.accent));
                },
                |ui, im| {
                    uiKit::chip(ui, tokens, im, "Compiled v2412 Tuple", ChipTone::Ok);
                },
            );
            ui.add_space(m.gapY * 0.5);

            uiKit::formGrid(ui, "ffMatThermoTypeGrid", |ui| {
                if allowedTypes.len() > 1 {
                    uiKit::formRow(ui, tokens, "Thermo Base", "physics.material.thermoType", |ui, fm| {
                        let cur = matCfg.thermoType.clone();
                        if let Some(pick) = uiKit::strDropdown(
                            ui,
                            tokens,
                            fm,
                            "ffMatThermoTypeDd",
                            &cur,
                            allowedTypes,
                            DropdownWidth::Fill,
                        ) {
                            matCfg.thermoType = pick.to_string();
                            matCfg.coerceLegalForSolver(&setup.solverId);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    });
                }

                uiKit::formRow(ui, tokens, "Equation of State", "physics.material.eos", |ui, fm| {
                    let cur = matCfg.equationOfState.clone();
                    if let Some(pick) = uiKit::strDropdown(
                        ui,
                        tokens,
                        fm,
                        "ffMatEosDd",
                        &cur,
                        &eosOpts,
                        DropdownWidth::Fill,
                    ) {
                        matCfg.equationOfState = pick.to_string();
                        matCfg.coerceLegalForSolver(&setup.solverId);
                        matCfg.useRawOverride = false;
                        events.physicsChanged = true;
                    }
                });

                uiKit::formRow(ui, tokens, "Thermodynamics", "physics.material.thermo", |ui, fm| {
                    let cur = matCfg.thermoModel.clone();
                    if let Some(pick) = uiKit::strDropdown(
                        ui,
                        tokens,
                        fm,
                        "ffMatThermoDd",
                        &cur,
                        &thermoOpts,
                        DropdownWidth::Fill,
                    ) {
                        matCfg.thermoModel = pick.to_string();
                        matCfg.coerceLegalForSolver(&setup.solverId);
                        matCfg.useRawOverride = false;
                        events.physicsChanged = true;
                    }
                });

                uiKit::formRow(ui, tokens, "Transport Law", "physics.material.transport", |ui, fm| {
                    let cur = matCfg.transportModel.clone();
                    if let Some(pick) = uiKit::strDropdown(
                        ui,
                        tokens,
                        fm,
                        "ffMatTransDd",
                        &cur,
                        &transOpts,
                        DropdownWidth::Fill,
                    ) {
                        matCfg.transportModel = pick.to_string();
                        matCfg.coerceLegalForSolver(&setup.solverId);
                        matCfg.useRawOverride = false;
                        events.physicsChanged = true;
                    }
                });

                uiKit::formRow(ui, tokens, "Energy Form", "physics.material.thermoType", |ui, fm| {
                    let cur = matCfg.energyModel.clone();
                    if let Some(pick) = uiKit::strDropdown(
                        ui,
                        tokens,
                        fm,
                        "ffMatEnergyDd",
                        &cur,
                        &energyOpts,
                        DropdownWidth::Fill,
                    ) {
                        matCfg.energyModel = pick.to_string();
                        matCfg.coerceLegalForSolver(&setup.solverId);
                        matCfg.useRawOverride = false;
                        events.physicsChanged = true;
                    }
                });
            });
        });

        ui.add_space(m.gapY * 0.6);

        uiKit::card(ui, tokens, |ui| {
            uiKit::splitRow(
                ui,
                UiDensity::Inline,
                |ui, im| {
                    ui.label(fonts::semibold("Coefficients (mixture)", im.fontSz, tokens.accent));
                },
                |ui, im| {
                    if matCfg.transportModel == "sutherland"
                        && uiKit::pillBtn(
                            ui,
                            tokens,
                            im,
                            if state.showFluentHelper { "Hide Fluent 3-Coeff" } else { "Fluent 3-Coeff..." },
                            None,
                            None,
                            "",
                        )
                        .clicked()
                    {
                        state.showFluentHelper = !state.showFluentHelper;
                    }
                },
            );
            ui.add_space(m.gapY * 0.5);

            uiKit::formGrid(ui, "ffMatCoeffGrid", |ui| {
                if uiKit::formRowF64(
                    ui,
                    tokens,
                    "Molar Weight",
                    &mut matCfg.molWeight,
                    0.05,
                    1.0..=500.0,
                    "kg/kmol",
                    "physics.material.thermoType",
                ) {
                    matCfg.molWeight = sanitizeCleanF64(matCfg.molWeight);
                    matCfg.useRawOverride = false;
                    events.physicsChanged = true;
                }

                match matCfg.equationOfState.as_str() {
                    "incompressiblePerfectGas" => {
                        if uiKit::formRowF64(
                            ui,
                            tokens,
                            "Reference P (pRef)",
                            &mut matCfg.pRef,
                            100.0,
                            100.0..=1e8,
                            "Pa",
                            "physics.material.eos",
                        ) {
                            matCfg.pRef = sanitizeCleanF64(matCfg.pRef);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "rhoConst" => {
                        if uiKit::formRowF64(
                            ui,
                            tokens,
                            "Density (rho)",
                            &mut matCfg.rhoConst,
                            0.1,
                            1e-4..=30000.0,
                            "kg/m\u{00B3}",
                            "physics.material.eos",
                        ) {
                            matCfg.rhoConst = sanitizeCleanF64(matCfg.rhoConst);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "Boussinesq" => {
                        if uiKit::formRowF64(ui, tokens, "Ref Density (rho0)", &mut matCfg.rho0, 0.1, 1e-4..=30000.0, "kg/m\u{00B3}", "physics.material.eos") {
                            matCfg.rho0 = sanitizeCleanF64(matCfg.rho0);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Ref Temp (T0)", &mut matCfg.t0, 1.0, 50.0..=3000.0, "K", "physics.material.eos") {
                            matCfg.t0 = sanitizeCleanF64(matCfg.t0);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Thermal Exp (beta)", &mut matCfg.beta, 1e-4, 0.0..=1.0, "1/K", "physics.material.eos") {
                            matCfg.beta = sanitizeCleanF64(matCfg.beta);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "PengRobinsonGas" => {
                        if uiKit::formRowF64(ui, tokens, "Critical T (Tc)", &mut matCfg.tc, 1.0, 10.0..=3000.0, "K", "physics.material.eos") {
                            matCfg.tc = sanitizeCleanF64(matCfg.tc);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Critical P (Pc)", &mut matCfg.pc, 1000.0, 1e4..=1e9, "Pa", "physics.material.eos") {
                            matCfg.pc = sanitizeCleanF64(matCfg.pc);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Critical V (Vc)", &mut matCfg.vc, 1e-4, 1e-6..=1.0, "m\u{00B3}/kg", "physics.material.eos") {
                            matCfg.vc = sanitizeCleanF64(matCfg.vc);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Acentric (omega)", &mut matCfg.omega, 0.005, -0.5..=2.0, "-", "physics.material.eos") {
                            matCfg.omega = sanitizeCleanF64(matCfg.omega);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "icoTabulated" => {
                        let pts = matCfg.tabulatedRows.len();
                        uiKit::formRow(ui, tokens, "Density Table", "physics.material.eos", |ui, fm| {
                            uiKit::chip(ui, tokens, fm, &format!("{pts} NIST (T, rho) points"), ChipTone::Ok);
                        });
                    }
                    _ => {}
                }

                match matCfg.thermoModel.as_str() {
                    "hConst" => {
                        if uiKit::formRowF64(ui, tokens, "Specific Heat (Cp)", &mut matCfg.cp, 1.0, 10.0..=50000.0, "J/(kg\u{00B7}K)", "physics.material.thermo") {
                            matCfg.cp = sanitizeCleanF64(matCfg.cp);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Heat of Form. (Hf)", &mut matCfg.hf, 100.0, -1e9..=1e9, "J/kg", "physics.material.thermo") {
                            matCfg.hf = sanitizeCleanF64(matCfg.hf);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "eConst" => {
                        if uiKit::formRowF64(ui, tokens, "Specific Heat (Cv)", &mut matCfg.cv, 1.0, 10.0..=50000.0, "J/(kg\u{00B7}K)", "physics.material.thermo") {
                            matCfg.cv = sanitizeCleanF64(matCfg.cv);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Heat of Form. (Hf)", &mut matCfg.hf, 100.0, -1e9..=1e9, "J/kg", "physics.material.thermo") {
                            matCfg.hf = sanitizeCleanF64(matCfg.hf);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "janaf" => {
                        if uiKit::formRowF64(ui, tokens, "Tlow / Tcommon", &mut matCfg.tLow, 10.0, 50.0..=2000.0, "K", "physics.material.thermo") {
                            matCfg.tLow = sanitizeCleanF64(matCfg.tLow);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Thigh", &mut matCfg.tHigh, 50.0, 500.0..=20000.0, "K", "physics.material.thermo") {
                            matCfg.tHigh = sanitizeCleanF64(matCfg.tHigh);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Tcommon", &mut matCfg.tCommon, 10.0, 100.0..=5000.0, "K", "physics.material.thermo") {
                            matCfg.tCommon = sanitizeCleanF64(matCfg.tCommon);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "hPolynomial" => {
                        uiKit::formRow(ui, tokens, "CpCoeffs<8>", "physics.material.thermo", |ui, fm| {
                            uiKit::chip(ui, tokens, fm, "Auto-fitted Poly<8> (edit in Dict tab)", ChipTone::Accent);
                        });
                    }
                    "hTabulated" => {
                        let pts = matCfg.tabulatedRows.len();
                        uiKit::formRow(ui, tokens, "Cp Table", "physics.material.thermo", |ui, fm| {
                            uiKit::chip(ui, tokens, fm, &format!("{pts} NIST (T, Cp) points"), ChipTone::Ok);
                        });
                    }
                    _ => {}
                }

                match matCfg.transportModel.as_str() {
                    "sutherland" => {
                        uiKit::formRow(ui, tokens, "Sutherland As", "physics.material.transport", |ui, fm| {
                            if uiKit::dragF64(
                                ui,
                                tokens,
                                fm,
                                &mut matCfg.sutherlandAs,
                                1e-8,
                                1e-9..=1e-3,
                                "",
                                "Pa\u{00B7}s/\u{221A}K",
                                9,
                                "",
                            ) {
                                matCfg.sutherlandAs = sanitizeCleanF64(matCfg.sutherlandAs);
                                matCfg.useRawOverride = false;
                                events.physicsChanged = true;
                            }
                        });
                        if uiKit::formRowF64(
                            ui,
                            tokens,
                            "Sutherland Ts",
                            &mut matCfg.sutherlandTs,
                            0.5,
                            0.0..=5000.0,
                            "K",
                            "physics.material.transport",
                        ) {
                            matCfg.sutherlandTs = sanitizeCleanF64(matCfg.sutherlandTs);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "const" => {
                        uiKit::formRow(ui, tokens, "Dynamic Visc (mu)", "physics.material.transport", |ui, fm| {
                            if uiKit::dragF64(
                                ui,
                                tokens,
                                fm,
                                &mut matCfg.muConst,
                                1e-7,
                                1e-9..=100.0,
                                "",
                                "Pa\u{00B7}s",
                                8,
                                "",
                            ) {
                                matCfg.muConst = sanitizeCleanF64(matCfg.muConst);
                                matCfg.useRawOverride = false;
                                events.physicsChanged = true;
                            }
                        });
                        if uiKit::formRowF64(ui, tokens, "Prandtl (Pr)", &mut matCfg.prConst, 0.01, 1e-4..=1e5, "-", "physics.material.transport") {
                            matCfg.prConst = sanitizeCleanF64(matCfg.prConst);
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "WLF" => {
                        if uiKit::formRowF64(ui, tokens, "WLF mu0", &mut matCfg.wlfMu0, 1.0, 1e-6..=1e8, "Pa\u{00B7}s", "physics.material.transport") {
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "WLF Tr", &mut matCfg.wlfTr, 1.0, 50.0..=2000.0, "K", "physics.material.transport") {
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "WLF C1 / C2", &mut matCfg.wlfC1, 0.1, 0.0..=200.0, "-", "physics.material.transport") {
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "WLF C2", &mut matCfg.wlfC2, 0.5, 1.0..=500.0, "K", "physics.material.transport") {
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    }
                    "polynomial" => {
                        uiKit::formRow(ui, tokens, "mu / kappa Poly<8>", "physics.material.transport", |ui, fm| {
                            uiKit::chip(ui, tokens, fm, "Auto-fitted Poly<8> (edit in Dict tab)", ChipTone::Accent);
                        });
                    }
                    "tabulated" => {
                        let pts = matCfg.tabulatedRows.len();
                        uiKit::formRow(ui, tokens, "mu / kappa Table", "physics.material.transport", |ui, fm| {
                            uiKit::chip(ui, tokens, fm, &format!("{pts} NIST (T, mu, k) points"), ChipTone::Ok);
                        });
                    }
                    _ => {}
                }
            });

            if matCfg.transportModel == "sutherland" && state.showFluentHelper {
                ui.add_space(m.gapY * 0.5);
                ui.separator();
                ui.add_space(m.gapY * 0.4);
                ui.label(fonts::semibold("Convert ANSYS Fluent 3-Coeff Sutherland (mu0, T0, S -> As, Ts)", m.fontSz, tokens.textMuted));
                uiKit::formGrid(ui, "ffFluentSuthGrid", |ui| {
                    uiKit::formRow(ui, tokens, "Ref Visc (mu0)", "", |ui, fm| {
                        uiKit::dragF64(ui, tokens, fm, &mut state.fluentMu0, 1e-7, 1e-9..=1.0, "", "Pa\u{00B7}s", 8, "");
                    });
                    uiKit::formRowF64(ui, tokens, "Ref Temp (T0)", &mut state.fluentT0, 1.0, 50.0..=2000.0, "K", "");
                    uiKit::formRowF64(ui, tokens, "Sutherland Const (S)", &mut state.fluentS, 0.5, 0.0..=5000.0, "K", "");
                    uiKit::formRow(ui, tokens, "Apply Conversion", "", |ui, fm| {
                        if uiKit::pillBtn(ui, tokens, fm, "Compute As & Ts", Some(SvgIcon::CheckSquare), Some(tokens.accent), "").clicked() {
                            let (a, ts) = sutherlandFromFluent3Coeff(state.fluentMu0, state.fluentT0, state.fluentS);
                            matCfg.sutherlandAs = a;
                            matCfg.sutherlandTs = ts;
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    });
                });
            }
        });
        return;
    }

    uiKit::card(ui, tokens, |ui| {
        ui.label(fonts::semibold(mode.badgeLabel(), m.fontSz, tokens.accent));
        ui.add_space(m.gapY * 0.5);

        uiKit::formGrid(ui, "ffMatIncompGrid", |ui| {
            if mode == MaterialSolverMode::DiffusionOnly {
                uiKit::formRow(ui, tokens, "Diffusivity (DT)", "physics.material.operatingTemp", |ui, fm| {
                    if uiKit::dragF64(ui, tokens, fm, &mut matCfg.dtScalar, 1e-6, 0.0..=100.0, "", "m\u{00B2}/s", 8, "") {
                        matCfg.dtScalar = sanitizeCleanF64(matCfg.dtScalar);
                        matCfg.useRawOverride = false;
                        events.physicsChanged = true;
                    }
                });
            } else {
                if mode != MaterialSolverMode::IncompressibleVof {
                    let viscModels = ["Newtonian", "powerLaw", "CrossPowerLaw", "BirdCarreau", "HerschelBulkley", "Casson"];
                    uiKit::formRow(ui, tokens, "Transport Model", "physics.material.transport", |ui, fm| {
                        let cur = matCfg.incompModel.clone();
                        if let Some(pick) = uiKit::strDropdown(ui, tokens, fm, "ffMatIncompDd", &cur, &viscModels, DropdownWidth::Fill) {
                            matCfg.incompModel = pick.to_string();
                            setup.rheologyId = pick.to_string();
                            matCfg.useRawOverride = false;
                            events.physicsChanged = true;
                        }
                    });
                }

                match matCfg.incompModel.as_str() {
                    "powerLaw" if mode != MaterialSolverMode::IncompressibleVof => {
                        if uiKit::formRowF64(ui, tokens, "Consistency (k)", &mut matCfg.kPower, 1e-4, 0.0..=1000.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "Power Index (n)", &mut matCfg.nPower, 0.05, 0.01..=5.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "nuMin", &mut matCfg.nuMin, 1e-7, 0.0..=10.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "nuMax", &mut matCfg.nuMax, 1e-3, 0.0..=1000.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                    }
                    "CrossPowerLaw" if mode != MaterialSolverMode::IncompressibleVof => {
                        if uiKit::formRowF64(ui, tokens, "nu0", &mut matCfg.nu0, 1e-5, 0.0..=100.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "nuInf", &mut matCfg.nuInf, 1e-7, 0.0..=100.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "m", &mut matCfg.mCross, 0.05, 0.0..=100.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "n", &mut matCfg.nPower, 0.05, 0.0..=5.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                    }
                    "BirdCarreau" if mode != MaterialSolverMode::IncompressibleVof => {
                        if uiKit::formRowF64(ui, tokens, "nu0", &mut matCfg.nu0, 1e-5, 0.0..=100.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "nuInf", &mut matCfg.nuInf, 1e-7, 0.0..=100.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "k", &mut matCfg.kPower, 0.05, 0.0..=100.0, "s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "n", &mut matCfg.nPower, 0.05, 0.0..=5.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "a", &mut matCfg.aCarreau, 0.05, 0.1..=10.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                    }
                    "HerschelBulkley" if mode != MaterialSolverMode::IncompressibleVof => {
                        if uiKit::formRowF64(ui, tokens, "k", &mut matCfg.kPower, 1e-4, 0.0..=1000.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "n", &mut matCfg.nPower, 0.05, 0.01..=5.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "tau0", &mut matCfg.tau0, 0.01, 0.0..=1000.0, "m\u{00B2}/s\u{00B2}", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "nu0", &mut matCfg.nu0, 1e-4, 0.0..=1000.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                    }
                    "Casson" if mode != MaterialSolverMode::IncompressibleVof => {
                        if uiKit::formRowF64(ui, tokens, "m", &mut matCfg.mCross, 1e-4, 0.0..=100.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "tau0", &mut matCfg.tau0, 0.01, 0.0..=1000.0, "", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "nuMin", &mut matCfg.nuMin, 1e-7, 0.0..=10.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                        if uiKit::formRowF64(ui, tokens, "nuMax", &mut matCfg.nuMax, 1e-3, 0.0..=1000.0, "m\u{00B2}/s", "") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                    }
                    _ => {
                        uiKit::formRow(ui, tokens, "Kinematic Visc (nu)", "physics.material.transport", |ui, fm| {
                            if uiKit::dragF64(ui, tokens, fm, &mut matCfg.nu, 1e-7, 0.0..=100.0, "", "m\u{00B2}/s", 8, "") {
                                matCfg.nu = sanitizeCleanF64(matCfg.nu);
                                matCfg.useRawOverride = false;
                                events.physicsChanged = true;
                            }
                        });
                    }
                }

                if mode == MaterialSolverMode::IncompressibleBoussinesq {
                    if uiKit::formRowF64(ui, tokens, "Thermal Exp (beta)", &mut matCfg.betaBouss, 1e-4, 0.0..=1.0, "1/K", "physics.material.eos") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                    if uiKit::formRowF64(ui, tokens, "Ref Temp (TRef)", &mut matCfg.tRefBouss, 1.0, 50.0..=3000.0, "K", "physics.material.operatingTemp") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                    if uiKit::formRowF64(ui, tokens, "Laminar Pr", &mut matCfg.prBouss, 0.01, 1e-4..=1e5, "-", "physics.material.transport") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                    if uiKit::formRowF64(ui, tokens, "Turbulent Prt", &mut matCfg.prtBouss, 0.01, 0.1..=5.0, "-", "physics.material.transport") { matCfg.useRawOverride = false; events.physicsChanged = true; }
                }

                if mode == MaterialSolverMode::IncompressibleVof {
                    if uiKit::formRowF64(ui, tokens, "Phase 1 Density", &mut matCfg.rhoConst, 1.0, 1e-4..=30000.0, "kg/m\u{00B3}", "physics.material.vofPhase2") {
                        matCfg.useRawOverride = false;
                        events.physicsChanged = true;
                    }
                    let secName = schema
                        .material(&setup.secondaryMaterialId)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| setup.secondaryMaterialId.clone());
                    uiKit::formRow(ui, tokens, "Phase 2 (VOF)", "physics.material.vofPhase2", |ui, fm| {
                        uiKit::dropdown(ui, tokens, fm, "ffMatVofSecDd", &secName, DropdownWidth::Fill, |ui, dm| {
                            for cand in schema.materials.iter().filter(|x| x.phase.eq_ignore_ascii_case("Fluid")) {
                                if uiKit::dropdownItem(ui, tokens, dm, setup.secondaryMaterialId == cand.id, &cand.name) {
                                    setup.secondaryMaterialId = cand.id.clone();
                                    matCfg.useRawOverride = false;
                                    events.physicsChanged = true;
                                }
                            }
                        });
                    });
                    if uiKit::formRowF64(ui, tokens, "Surface Tension", &mut setup.surfaceTensionNPerM, 0.002, 0.0..=2.0, "N/m", "physics.material.vofPhase2") {
                        matCfg.useRawOverride = false;
                        events.physicsChanged = true;
                    }
                }
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn renderOperatingPointTab(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    matCfg: &mut MaterialThermoConfig,
    setup: &mut PhysicsSetupState,
    baseMat: Option<&MaterialSchema>,
    mode: MaterialSolverMode,
    events: &mut MaterialPopupEvents,
) {
    uiKit::card(ui, tokens, |ui| {
        ui.label(fonts::semibold("Operating Conditions", m.fontSz, tokens.accent));
        ui.add_space(m.gapY * 0.4);
        uiKit::formGrid(ui, "ffMatOpGrid", |ui| {
            if uiKit::formRowF64(
                ui,
                tokens,
                "Operating Temp",
                &mut setup.operatingTempK,
                1.0,
                50.0..=3000.0,
                "K",
                "physics.material.operatingTemp",
            ) {
                setup.operatingTempK = sanitizeCleanF64(setup.operatingTempK);
                events.physicsChanged = true;
            }
            if uiKit::formRowF64(
                ui,
                tokens,
                "Operating Pressure",
                &mut setup.operatingPressurePa,
                100.0,
                100.0..=1e8,
                "Pa",
                "physics.material.operatingTemp",
            ) {
                setup.operatingPressurePa = sanitizeCleanF64(setup.operatingPressurePa);
                events.physicsChanged = true;
            }
        });
    });

    ui.add_space(m.gapY * 0.6);

    let eval = evaluateActiveMaterialAt(matCfg, mode, setup.operatingTempK, setup.operatingPressurePa);
    let nist = baseMat.map(|b| b.evaluateAtTemp(setup.operatingTempK));

    uiKit::card(ui, tokens, |ui| {
        uiKit::splitRow(
            ui,
            UiDensity::Inline,
            |ui, im| {
                ui.label(fonts::semibold(
                    &format!("Active OpenFOAM Law @ {} K, {} Pa", formatOpenFoamScalar(setup.operatingTempK), formatOpenFoamScalar(setup.operatingPressurePa)),
                    im.fontSz,
                    tokens.accent,
                ));
            },
            |ui, im| {
                if mode.isCompressible() && matCfg.transportModel == "sutherland" {
                    uiKit::chip(ui, tokens, im, "Eucken kappa", ChipTone::Accent);
                }
            },
        );
        ui.add_space(m.gapY * 0.5);

        let rows: [(&str, String, Option<f64>, f64); 6] = [
            ("Density \u{03C1} [kg/m\u{00B3}]", formatOpenFoamScalar(eval.rho), nist.as_ref().map(|n| n.rho), eval.rho),
            ("Dynamic Visc \u{03BC} [Pa\u{00B7}s]", formatOpenFoamScalar(eval.mu), nist.as_ref().map(|n| n.mu), eval.mu),
            ("Kinematic Visc \u{03BD} [m\u{00B2}/s]", formatOpenFoamScalar(eval.nu), nist.as_ref().map(|n| n.nu), eval.nu),
            ("Specific Heat Cp [J/(kg\u{00B7}K)]", formatOpenFoamScalar(eval.cp), nist.as_ref().map(|n| n.cp), eval.cp),
            ("Thermal Cond \u{03BA} [W/(m\u{00B7}K)]", formatOpenFoamScalar(eval.kappa), nist.as_ref().map(|n| n.k), eval.kappa),
            ("Prandtl Number Pr [-]", formatOpenFoamScalar(eval.pr), nist.as_ref().map(|n| n.pr), eval.pr),
        ];

        egui::Grid::new("ffMatEvalCompareGrid")
            .num_columns(4)
            .spacing([m.gapX * 1.6, m.gapY * 0.45])
            .show(ui, |ui| {
                ui.label(fonts::semibold("Property", m.fontSz, tokens.textMuted));
                ui.label(fonts::semibold("Active Model", m.fontSz, tokens.textMuted));
                ui.label(fonts::semibold("NIST Ref", m.fontSz, tokens.textMuted));
                ui.label(fonts::semibold("Delta", m.fontSz, tokens.textMuted));
                ui.end_row();

                for (lbl, activeStr, refOpt, activeVal) in rows {
                    ui.label(RichText::new(lbl).size(m.fontSz).color(tokens.textPrimary));
                    ui.label(RichText::new(activeStr).monospace().size(m.fontSz).color(tokens.textPrimary));
                    if let Some(rv) = refOpt {
                        ui.label(RichText::new(formatOpenFoamScalar(rv)).monospace().size(m.fontSz).color(tokens.textMuted));
                        let (dStr, tone) = fmtDeltaChip(activeVal, rv);
                        uiKit::chip(ui, tokens, m, &dStr, tone);
                    } else {
                        ui.label(RichText::new("-").size(m.fontSz).color(tokens.textMuted));
                        ui.label(RichText::new("-").size(m.fontSz).color(tokens.textMuted));
                    }
                    ui.end_row();
                }

                if let Some(c) = eval.soundSpeed {
                    ui.label(RichText::new("Speed of Sound c [m/s]").size(m.fontSz).color(tokens.textPrimary));
                    ui.label(RichText::new(formatOpenFoamScalar(c)).monospace().size(m.fontSz).color(tokens.accent));
                    ui.label(RichText::new("-").size(m.fontSz).color(tokens.textMuted));
                    uiKit::chip(ui, tokens, m, "Ideal Gas", ChipTone::Accent);
                    ui.end_row();
                }
            });

        if mode.isCompressible()
            && matCfg.transportModel == "sutherland"
            && let Some(ref nr) = nist
            && nr.k > 0.0
            && ((eval.kappa - nr.k) / nr.k).abs() > 0.05
        {
            ui.add_space(m.gapY * 0.5);
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Warn,
                "Eucken thermal conductivity deviates > 5% from NIST at this operating point",
                Some("For polyatomic gases (CO2, steam, flue gas), switch to 'tabulated' or 'polynomial' transport for exact kappa(T)."),
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn renderMaterialDictTab(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    state: &mut MaterialPopupState,
    matCfg: &mut MaterialThermoConfig,
    setup: &PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    mode: MaterialSolverMode,
    targetRel: &str,
    events: &mut MaterialPopupEvents,
) {
    let secondaryMat = schema.material(&setup.secondaryMaterialId);
    let generated = formatOpenFoamMaterialDict(
        matCfg,
        mode,
        setup.ofFlavor,
        secondaryMat,
        setup.surfaceTensionNPerM,
        setup.operatingTempK,
    );
    if !state.dictDirty || state.dictDraft.is_empty() {
        state.dictDraft = generated;
        state.dictDirty = false;
    }

    if matCfg.useRawOverride {
        uiKit::splitRow(
            ui,
            UiDensity::Inline,
            |ui, im| {
                uiKit::chip(ui, tokens, im, "Raw Override Active", ChipTone::Warn);
            },
            |ui, im| {
                if uiKit::pillBtn(ui, tokens, im, "Reset to Form", Some(SvgIcon::RefreshCw), None, "").clicked() {
                    matCfg.useRawOverride = false;
                    matCfg.rawOverride.clear();
                    state.dictDirty = false;
                    state.dictDraft.clear();
                    events.physicsChanged = true;
                }
            },
        );
        ui.add_space(m.gapY * 0.4);
    }

    let (changed, resetClicked) = uiKit::codeBlockCard(
        ui,
        tokens,
        "ffMatDictCodeCard",
        targetRel,
        &mut state.dictCardOpen,
        &mut state.dictDraft,
        if matCfg.useRawOverride {
            "Raw edit (validated by WSL foamDictionary on Apply)"
        } else {
            "OpenFOAM v2412 canonical dictionary"
        },
        &[],
        0,
    );
    if resetClicked {
        matCfg.useRawOverride = false;
        matCfg.rawOverride.clear();
        state.dictDirty = false;
        state.dictDraft.clear();
        events.physicsChanged = true;
    } else if changed {
        state.dictDirty = true;
        matCfg.useRawOverride = true;
        matCfg.rawOverride = state.dictDraft.clone();
        events.physicsChanged = true;
    }
}

fn renderCustomMaterialForm(
    ui: &mut Ui,
    tokens: Tokens,
    state: &mut MaterialPopupState,
) {
    uiKit::card(ui, tokens, |ui| {
        let d = &mut state.customDraft;
        uiKit::formGrid(ui, "ffMatCustomGrid", |ui| {
            uiKit::formRow(ui, tokens, "ID", "physics.material.custom", |ui, fm| {
                uiKit::textInput(ui, tokens, fm, &mut d.id, ui.available_width(), "");
            });
            uiKit::formRow(ui, tokens, "Name", "", |ui, fm| {
                uiKit::textInput(ui, tokens, fm, &mut d.name, ui.available_width(), "");
            });
            uiKit::formRow(ui, tokens, "Phase", "", |ui, fm| {
                let curPhase = d.phase.clone();
                if let Some(ph) = uiKit::strDropdown(
                    ui,
                    tokens,
                    fm,
                    "ffMatCustomPhaseDd",
                    &curPhase,
                    &["Fluid", "Solid"],
                    DropdownWidth::Fill,
                ) {
                    d.phase = ph.to_string();
                }
            });
            uiKit::formRowF64(ui, tokens, "rho [kg/m\u{00B3}]", &mut d.rho, 0.5, 1e-4..=50_000.0, "", "");
            uiKit::formRow(ui, tokens, "nu [m\u{00B2}/s]", "", |ui, fm| {
                if uiKit::dragF64(ui, tokens, fm, &mut d.nu, 1e-7, 0.0..=100.0, "", "", 8, "") {
                    d.mu = sanitizeCleanF64(d.nu * d.rho);
                }
            });
            uiKit::formRow(ui, tokens, "mu [Pa\u{00B7}s]", "", |ui, fm| {
                if uiKit::dragF64(ui, tokens, fm, &mut d.mu, 1e-7, 0.0..=1000.0, "", "", 8, "")
                    && d.rho > 0.0
                {
                    d.nu = sanitizeCleanF64(d.mu / d.rho);
                }
            });
            uiKit::formRowF64(ui, tokens, "Cp [J/(kg\u{00B7}K)]", &mut d.cp, 5.0, 0.0..=50_000.0, "", "");
            uiKit::formRowF64(ui, tokens, "k [W/(m\u{00B7}K)]", &mut d.k, 0.01, 0.0..=5000.0, "", "");
            uiKit::formRowF64(ui, tokens, "Pr [-]", &mut d.pr, 0.01, 0.0..=100_000.0, "", "");
            uiKit::formRowF64(ui, tokens, "MW [kg/kmol]", &mut d.mw, 0.1, 0.1..=1000.0, "", "");
            uiKit::formRowF64(ui, tokens, "beta [1/K]", &mut d.beta, 1e-4, 0.0..=1.0, "", "");
            uiKit::formRowF64(ui, tokens, "T_ref [K]", &mut d.tRef, 1.0, 1.0..=5000.0, "", "");
        });

    });
}
