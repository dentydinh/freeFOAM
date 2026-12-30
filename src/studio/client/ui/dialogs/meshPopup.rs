use crate::ui::dialogs::dialogShell::DialogMode;
use crate::ui::dialogs::{DialogFooterAction, DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::Tokens;
use crate::ui::uiKit::{
    self, BannerKind, ChipTone, DropdownWidth, SectionHeaderControl, UiDensity, UiMetrics,
};
use freeFOAMProtocol::rpc::{
    CfDomainMode, CfFileRefinementConfig, CfFileRefinementKind, CfMeshWorkflow, CfObjectKind,
    CfObjectRefinementConfig, CfPatchCellRetention, CfStopAfterStage, DecomposeMethod,
    Extrude2DMode, FlowDomainMode, GapMode, LayerThicknessModel, OpenFoamFlavor,
    PatchRefinementConfig, RefinementBoxConfig, RefinementShape, RegionSeedConfig, SurfaceZoneRole,
    VolumeZoneRole,
};
use freeFOAMProtocol::{MeshSetupConfig, MesherKind, NamedPatchGroup};
use std::collections::BTreeSet;

pub struct MeshPopupContext<'a> {
    pub namedGroups: &'a [NamedPatchGroup],
    pub hasCaseDir: bool,
    pub solverRunning: bool,
    pub nProcs: usize,
    pub locationInsideCad: Option<bool>,
    pub ofFlavor: OpenFoamFlavor,
    pub checkOk: Option<bool>,
    pub checkSummary: Option<&'a str>,
    pub forceFront: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MeshEditorTab {
    #[default]
    BaseGrid,
    Refinements,
    Layers,
    Advanced,
}

#[derive(Default)]
pub struct MeshPopupEvents {
    pub generateMesh: bool,
    pub runBlockMesh: bool,
    pub checkMesh: bool,
    pub loadSkinMesh: bool,
    pub pickLocation: bool,
    pub autoCfSizing: bool,
    pub configChanged: bool,
    pub deltaHChanged: bool,
    pub domainModeChanged: bool,
    pub resetDeltaH: bool,
    pub syncPatchesFromCad: bool,
    pub hoveredPatchName: Option<String>,
}

fn renderBlockMeshEditor(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    cfg: &mut MeshSetupConfig,
    configChanged: &mut bool,
    deltaHChanged: &mut bool,
    domainModeChanged: &mut bool,
    resetDeltaH: &mut bool,
) {
    let configured = cfg.baseGridConfigured && cfg.flowDomainMode != FlowDomainMode::Unselected;
    let totalCells = cfg.bgCells[0] as u64 * cfg.bgCells[1] as u64 * cfg.bgCells[2] as u64;
    uiKit::card(ui, tokens, |ui| {
        uiKit::formGrid(ui, "bm_flow_grid", |ui| {
            uiKit::formRow(
                ui,
                tokens,
                "Flow Domain",
                "snappy.baseGrid.flowDomain",
                |ui, fm| {
                    if let Some(mode) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        "bm_flow_mode_dd",
                        cfg.flowDomainMode,
                        &FlowDomainMode::SELECTABLE,
                        FlowDomainMode::label,
                        DropdownWidth::FitContent {
                            maxW: fm.ctrlH * 12.0,
                        },
                    ) {
                        cfg.flowDomainMode = mode;
                        *configChanged = true;
                        *domainModeChanged = true;
                        *resetDeltaH = true;
                    }
                    if cfg.flowDomainMode != FlowDomainMode::Unselected
                        && uiKit::iconBtn(
                            ui,
                            tokens,
                            fm,
                            SvgIcon::RefreshCw,
                            false,
                            Some(tokens.accent),
                            "Recalculate bounds, Δh & seed point from CAD BBox",
                        )
                        .clicked()
                    {
                        *configChanged = true;
                        *domainModeChanged = true;
                        *resetDeltaH = true;
                    }
                },
            );

            if cfg.flowDomainMode == FlowDomainMode::External {
                uiKit::formRow(
                    ui,
                    tokens,
                    "Tunnel Margins [×span]",
                    "snappy.baseGrid.tunnelMargins",
                    |ui, fm| {
                        if uiKit::vectorInput(
                            ui,
                            tokens,
                            fm,
                            &mut cfg.tunnelMargins,
                            &["Front", "Wake", "Top", "Ground"],
                            0.1,
                            0.0..=50.0,
                            "",
                            Some(2),
                            &["Wind tunnel padding multiplier"; 4],
                        ) {
                            *configChanged = true;
                            *domainModeChanged = true;
                        }
                    },
                );
            }
        });

        ui.add_space(m.gapY * 0.5);
        uiKit::withUnconfiguredPlaceholder(ui, !configured, |ui| {
            uiKit::formGrid(ui, "bm_bounds_grid", |ui| {
                uiKit::formRow(
                    ui,
                    tokens,
                    "Bounding Box",
                    "snappy.baseGrid.boundsMin",
                    |ui, fm| {
                        if uiKit::vectorInput(
                            ui,
                            tokens,
                            fm,
                            &mut cfg.bgBoundsMin,
                            &["min x", "min y", "min z"],
                            0.01,
                            -10000.0..=10000.0,
                            "m",
                            Some(4),
                            &[],
                        ) {
                            for i in 0..3 {
                                if cfg.bgBoundsMax[i] < cfg.bgBoundsMin[i] {
                                    cfg.bgBoundsMax[i] = cfg.bgBoundsMin[i];
                                }
                            }
                            if cfg.flowDomainMode == FlowDomainMode::Unselected {
                                cfg.flowDomainMode = FlowDomainMode::Internal;
                            }
                            cfg.baseGridConfigured = true;
                            *configChanged = true;
                        }
                    },
                );

                uiKit::formRow(ui, tokens, "", "", |ui, fm| {
                    if uiKit::vectorInput(
                        ui,
                        tokens,
                        fm,
                        &mut cfg.bgBoundsMax,
                        &["max x", "max y", "max z"],
                        0.01,
                        -10000.0..=10000.0,
                        "m",
                        Some(4),
                        &[],
                    ) {
                        for i in 0..3 {
                            if cfg.bgBoundsMin[i] > cfg.bgBoundsMax[i] {
                                cfg.bgBoundsMin[i] = cfg.bgBoundsMax[i];
                            }
                        }
                        if cfg.flowDomainMode == FlowDomainMode::Unselected {
                            cfg.flowDomainMode = FlowDomainMode::Internal;
                        }
                        cfg.baseGridConfigured = true;
                        *configChanged = true;
                    }
                });
            });

            ui.add_space(m.gapY * 0.5);
            uiKit::formGrid(ui, "bm_mesh_grid", |ui| {
                let dhStep = (cfg.baseCellSizeM * 0.05).max(1e-5);
                uiKit::formRow(
                    ui,
                    tokens,
                    "Base Cell Size Δh",
                    "snappy.baseGrid.deltaH",
                    |ui, fm| {
                        if uiKit::dragF64(
                            ui,
                            tokens,
                            fm,
                            &mut cfg.baseCellSizeM,
                            dhStep,
                            1e-5..=10.0,
                            "Δh",
                            "m",
                            4,
                            "snappy.baseGrid.deltaH",
                        ) {
                            if cfg.flowDomainMode == FlowDomainMode::Unselected {
                                cfg.flowDomainMode = FlowDomainMode::Internal;
                            }
                            cfg.baseGridConfigured = true;
                            *configChanged = true;
                            *deltaHChanged = true;
                        }
                    },
                );

                uiKit::formRow(
                    ui,
                    tokens,
                    "Grid Divisions",
                    "snappy.baseGrid.divisions",
                    |ui, fm| {
                        if uiKit::ivec3Input(
                            ui,
                            tokens,
                            fm,
                            &mut cfg.bgCells,
                            1..=2000,
                            ["nx", "ny", "nz"],
                        ) {
                            if cfg.flowDomainMode == FlowDomainMode::Unselected {
                                cfg.flowDomainMode = FlowDomainMode::Internal;
                            }
                            cfg.baseGridConfigured = true;
                            *configChanged = true;
                        }
                        if configured {
                            let dx = ((cfg.bgBoundsMax[0] - cfg.bgBoundsMin[0]).max(1e-9))
                                / (cfg.bgCells[0].max(1) as f64);
                            let dy = ((cfg.bgBoundsMax[1] - cfg.bgBoundsMin[1]).max(1e-9))
                                / (cfg.bgCells[1].max(1) as f64);
                            let dz = ((cfg.bgBoundsMax[2] - cfg.bgBoundsMin[2]).max(1e-9))
                                / (cfg.bgCells[2].max(1) as f64);
                            let ar = dx.max(dy).max(dz) / dx.min(dy).min(dz).max(1e-12);
                            uiKit::chip(
                                ui,
                                tokens,
                                fm,
                                &format!("{totalCells} cells · AR {ar:.2}"),
                                if ar > 5.0 { ChipTone::Warn } else { ChipTone::Muted },
                            );
                        } else {
                            uiKit::chip(ui, tokens, fm, "Select Flow Domain", ChipTone::Muted);
                        }
                    },
                );

                uiKit::formRow(
                    ui,
                    tokens,
                    "Grading",
                    "snappy.baseGrid.grading",
                    |ui, fm| {
                        if uiKit::vectorInput(
                            ui,
                            tokens,
                            fm,
                            &mut cfg.bgGrading,
                            &["gx", "gy", "gz"],
                            0.05,
                            0.1..=20.0,
                            "",
                            Some(2),
                            &["X grading", "Y grading", "Z grading"],
                        ) {
                            if cfg.flowDomainMode == FlowDomainMode::Unselected {
                                cfg.flowDomainMode = FlowDomainMode::Internal;
                            }
                            cfg.baseGridConfigured = true;
                            *configChanged = true;
                        }
                    },
                );
            });
        });
        if configured {
            let dx = ((cfg.bgBoundsMax[0] - cfg.bgBoundsMin[0]).max(1e-9))
                / (cfg.bgCells[0].max(1) as f64);
            let dy = ((cfg.bgBoundsMax[1] - cfg.bgBoundsMin[1]).max(1e-9))
                / (cfg.bgCells[1].max(1) as f64);
            let dz = ((cfg.bgBoundsMax[2] - cfg.bgBoundsMin[2]).max(1e-9))
                / (cfg.bgCells[2].max(1) as f64);
            let ar = dx.max(dy).max(dz) / dx.min(dy).min(dz).max(1e-12);
            if ar > 2.0 {
                ui.add_space(m.gapY * 0.5);
                uiKit::statusBanner(
                    ui,
                    tokens,
                    BannerKind::Warn,
                    &format!("High Base Grid Aspect Ratio (AR {ar:.2} > 2.0)"),
                    Some("Keep background hex cells near-cubic (AR <= 2.0) for clean octree splitting, snapping, and boundary layers."),
                );
            }
        }
    });
}

fn renderPatchRefinementFields(
    ui: &mut egui::Ui,
    tokens: Tokens,
    fm: UiMetrics,
    activeMesher: MesherKind,
    pr: &mut PatchRefinementConfig,
) -> bool {
    let mut changed = false;
    if let Some(role) = uiKit::enumDropdown(
        ui,
        tokens,
        fm,
        ("batchSurfRole", &pr.patchName),
        pr.surfaceRole,
        &SurfaceZoneRole::ALL,
        SurfaceZoneRole::label,
        DropdownWidth::FitContent { maxW: fm.ctrlH * 4.4 },
    ) {
        pr.surfaceRole = role;
        if role != SurfaceZoneRole::Wall && role != SurfaceZoneRole::Baffle {
            pr.layersEnabled = false;
        }
        changed = true;
    }
    if activeMesher == MesherKind::CfMesh {
        if uiKit::dragF64(ui, tokens, fm, &mut pr.cfCellSizeM, 0.0005, 0.0..=10.0, "h", "", 4, "") {
            changed = true;
        }
        if uiKit::dragF64(ui, tokens, fm, &mut pr.cfRefinementThicknessM, 0.001, 0.0..=100.0, "t", "", 3, "") {
            changed = true;
        }
        if let Some(ret) = uiKit::enumDropdown(
            ui,
            tokens,
            fm,
            ("batchCfPatchRet", &pr.patchName),
            pr.cfPatchCellRetention,
            &CfPatchCellRetention::ALL,
            CfPatchCellRetention::label,
            DropdownWidth::FitContent { maxW: fm.ctrlH * 4.2 },
        ) {
            pr.cfPatchCellRetention = ret;
            changed = true;
        }
    } else {
        let mut minL = pr.minLevel as usize;
        let mut maxL = pr.maxLevel as usize;
        if uiKit::dragUsize(ui, tokens, fm, &mut minL, 0..=10, "Min", "", "") {
            pr.minLevel = minL as u32;
            if pr.maxLevel < pr.minLevel {
                pr.maxLevel = pr.minLevel;
            }
            changed = true;
        }
        if uiKit::dragUsize(ui, tokens, fm, &mut maxL, 0..=10, "Max", "", "") {
            pr.maxLevel = maxL as u32;
            if pr.maxLevel < pr.minLevel {
                pr.minLevel = pr.maxLevel;
            }
            changed = true;
        }
    }
    let lbl = if pr.layersEnabled { "On" } else { "Off" };
    let tint = pr.layersEnabled.then_some(tokens.ok);
    if uiKit::pillBtn(ui, tokens, fm, lbl, None, tint, "").clicked() {
        pr.layersEnabled = !pr.layersEnabled;
        changed = true;
    }
    ui.add_enabled_ui(pr.layersEnabled, |ui| {
        let mut nl = pr.nLayers as usize;
        if uiKit::dragUsize(ui, tokens, fm, &mut nl, 1..=50, "", "L", "") {
            pr.nLayers = nl as u32;
            changed = true;
        }
    });
    changed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PatchRefFilter {
    #[default]
    All,
    Patch,
    Wall,
    Layered,
}

#[derive(Debug, Clone, Copy)]
struct BatchPatchTemplate {
    minLevel: u32,
    maxLevel: u32,
    cfCellSizeM: f64,
    cfRefinementThicknessM: f64,
    layersEnabled: bool,
    nLayers: u32,
    surfaceRole: SurfaceZoneRole,
    cfPatchCellRetention: CfPatchCellRetention,
}

fn renderPatchRefinementsEditor(
    ui: &mut egui::Ui,
    tokens: Tokens,
    cfg: &mut MeshSetupConfig,
    namedGroups: &[NamedPatchGroup],
    configChanged: &mut bool,
    _syncPatches: &mut bool,
    hoveredPatchName: &mut Option<String>,
) {
    let activeMesher = cfg.mesher.canonical();
    let selId = ui.make_persistent_id("ff_pr_batch_sel");
    let tplId = ui.make_persistent_id("ff_pr_batch_tpl_v2");
    let filtId = ui.make_persistent_id("ff_pr_filter_text");
    let fModeId = ui.make_persistent_id("ff_pr_filter_mode");
    let lastIdxId = ui.make_persistent_id("ff_pr_last_click");

    let mut batchSel = ui
        .ctx()
        .data_mut(|d| d.get_temp::<BTreeSet<String>>(selId))
        .unwrap_or_default();
    let mut filterText = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(filtId))
        .unwrap_or_default();
    let mut filterMode = ui
        .ctx()
        .data_mut(|d| d.get_temp::<PatchRefFilter>(fModeId))
        .unwrap_or_default();
    let mut lastClickedVis = ui
        .ctx()
        .data_mut(|d| d.get_temp::<Option<usize>>(lastIdxId))
        .unwrap_or(None);

    let nPatch = cfg
        .patchRefinements
        .iter()
        .filter(|p| p.surfaceRole == SurfaceZoneRole::Patch)
        .count();
    let nWall = cfg
        .patchRefinements
        .iter()
        .filter(|p| p.surfaceRole == SurfaceZoneRole::Wall)
        .count();
    let nLayered = cfg.patchRefinements.iter().filter(|p| p.layersEnabled).count();
    let summaryTxt = format!("{nPatch} patch \u{00B7} {nWall} wall \u{00B7} {nLayered} layered");
    let secTitle = format!("Patch Refinements ({})", cfg.patchRefinements.len());

    uiKit::collapsibleSection(
        ui,
        tokens,
        "ffPatchRefCollapsibleSec",
        SvgIcon::Layers,
        &secTitle,
        SectionHeaderControl::Badge(&summaryTxt, ChipTone::Muted),
        true,
        |ui| {
            if cfg.patchRefinements.is_empty() {
                uiKit::row(ui, UiDensity::Inline, |ui, fm| {
                    uiKit::rowLabel(
                        ui,
                        tokens,
                        fm,
                        "No CAD patches detected yet — import CAD or assign Named Selections.",
                        tokens.textMuted,
                        false,
                        false,
                        false,
                    );
                });
                return;
            }

            let fmBar = UiMetrics::forUi(ui, UiDensity::Inline);
            let cardAvailW = ui.available_width().max(420.0);
            uiKit::splitRow(
                ui,
                UiDensity::Form,
                |ui, fm| {
                    uiKit::textInput(ui, tokens, fm, &mut filterText, fm.ctrlH * 6.5, "Filter patches...");
                    for (modeOpt, lbl) in [
                        (PatchRefFilter::All, "All"),
                        (PatchRefFilter::Patch, "patch"),
                        (PatchRefFilter::Wall, "wall"),
                        (PatchRefFilter::Layered, "Layers On"),
                    ] {
                        let accentOpt = (filterMode == modeOpt).then_some(tokens.accent);
                        if uiKit::pillBtn(ui, tokens, fm, lbl, None, accentOpt, "").clicked() {
                            filterMode = modeOpt;
                        }
                    }
                },
                |ui, fm| {
                    uiKit::rowLabel(
                        ui,
                        tokens,
                        fm,
                        "Shift+Click rows to batch-edit",
                        tokens.textMuted,
                        false,
                        false,
                        false,
                    );
                },
            );
            ui.add_space(fmBar.gapY * 0.55);

            let qLow = filterText.trim().to_ascii_lowercase();
            let visIndices: Vec<usize> = cfg
                .patchRefinements
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    if !qLow.is_empty() && !p.patchName.to_ascii_lowercase().contains(&qLow) {
                        return false;
                    }
                    match filterMode {
                        PatchRefFilter::All => true,
                        PatchRefFilter::Patch => p.surfaceRole == SurfaceZoneRole::Patch,
                        PatchRefFilter::Wall => p.surfaceRole == SurfaceZoneRole::Wall,
                        PatchRefFilter::Layered => p.layersEnabled,
                    }
                })
                .map(|(i, _)| i)
                .collect();

            if batchSel.len() >= 2 {
                let mut tplVals = ui
                    .ctx()
                    .data_mut(|d| d.get_temp::<BatchPatchTemplate>(tplId))
                    .unwrap_or(BatchPatchTemplate {
                        minLevel: 1,
                        maxLevel: 2,
                        cfCellSizeM: 0.0,
                        cfRefinementThicknessM: 0.0,
                        layersEnabled: false,
                        nLayers: cfg.nSurfaceLayers.max(3),
                        surfaceRole: SurfaceZoneRole::Patch,
                        cfPatchCellRetention: CfPatchCellRetention::Auto,
                    });
                let mut tplPr = PatchRefinementConfig {
                    patchName: "batch".to_string(),
                    minLevel: tplVals.minLevel,
                    maxLevel: tplVals.maxLevel,
                    cfCellSizeM: tplVals.cfCellSizeM,
                    cfRefinementThicknessM: tplVals.cfRefinementThicknessM,
                    layersEnabled: tplVals.layersEnabled,
                    nLayers: tplVals.nLayers,
                    surfaceRole: tplVals.surfaceRole,
                    amiNeighbourPatch: String::new(),
                    cfLayerRatioOverride: 0.0,
                    cfFirstLayerOverrideM: 0.0,
                    cfPatchCellRetention: tplVals.cfPatchCellRetention,
                };
                ui.allocate_ui_with_layout(
                    egui::vec2(cardAvailW, 0.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(cardAvailW);
                        uiKit::card(ui, tokens, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let fm = UiMetrics::forUi(ui, UiDensity::Inline);
                                ui.spacing_mut().item_spacing = egui::vec2(fm.gapX * 0.75, fm.gapY * 0.5);
                                uiKit::chip(
                                    ui,
                                    tokens,
                                    fm,
                                    &format!("{} selected", batchSel.len()),
                                    ChipTone::Accent,
                                );
                                if renderPatchRefinementFields(ui, tokens, fm, activeMesher, &mut tplPr) {
                                    tplVals = BatchPatchTemplate {
                                        minLevel: tplPr.minLevel,
                                        maxLevel: tplPr.maxLevel,
                                        cfCellSizeM: tplPr.cfCellSizeM,
                                        cfRefinementThicknessM: tplPr.cfRefinementThicknessM,
                                        layersEnabled: tplPr.layersEnabled,
                                        nLayers: tplPr.nLayers,
                                        surfaceRole: tplPr.surfaceRole,
                                        cfPatchCellRetention: tplPr.cfPatchCellRetention,
                                    };
                                }
                                if uiKit::pillBtn(
                                    ui,
                                    tokens,
                                    fm,
                                    "Apply",
                                    Some(SvgIcon::CheckSquare),
                                    Some(tokens.accent),
                                    "",
                                )
                                .clicked()
                                {
                                    for pr in cfg.patchRefinements.iter_mut() {
                                        if batchSel.contains(&pr.patchName) {
                                            pr.minLevel = tplVals.minLevel;
                                            pr.maxLevel = tplVals.maxLevel;
                                            pr.cfCellSizeM = tplVals.cfCellSizeM;
                                            pr.cfRefinementThicknessM = tplVals.cfRefinementThicknessM;
                                            pr.layersEnabled = tplVals.layersEnabled;
                                            pr.nLayers = tplVals.nLayers;
                                            pr.surfaceRole = tplVals.surfaceRole;
                                            pr.cfPatchCellRetention = tplVals.cfPatchCellRetention;
                                        }
                                    }
                                    *configChanged = true;
                                }
                                if uiKit::pillBtn(ui, tokens, fm, "Clear", None, None, "").clicked() {
                                    batchSel.clear();
                                }
                            });
                        });
                    },
                );
                ui.ctx().data_mut(|d| d.insert_temp(tplId, tplVals));
                ui.add_space(fmBar.gapY * 0.5);
            }

            let fmHdr = UiMetrics::forUi(ui, UiDensity::Inline);
            let gapX = fmHdr.gapX;
            let numCols = if activeMesher == MesherKind::CfMesh { 5 } else { 4 };
            let gridAvailW = ui.available_width().max(cardAvailW);
            let usableW = (gridAvailW - gapX * ((numCols - 1) as f32)).max(360.0);
            let (nameColW, roleColW, sizeColW, retColW, layerColW) = if activeMesher == MesherKind::CfMesh {
                let lw = (usableW * 0.19).max(fmHdr.ctrlH * 4.5);
                let rw = (usableW * 0.16).max(fmHdr.ctrlH * 3.6);
                let tw = (usableW * 0.21).max(fmHdr.ctrlH * 4.4);
                let sw = (usableW * 0.21).max(fmHdr.ctrlH * 4.4);
                let nw = (usableW - lw - rw - tw - sw).max(fmHdr.ctrlH * 4.2);
                (nw, tw, sw, rw, lw)
            } else {
                let lw = (usableW * 0.20).max(fmHdr.ctrlH * 4.6);
                let tw = (usableW * 0.28).max(fmHdr.ctrlH * 5.2);
                let sw = (usableW * 0.24).max(fmHdr.ctrlH * 4.8);
                let nw = (usableW - lw - tw - sw).max(fmHdr.ctrlH * 4.6);
                (nw, tw, sw, 0.0, lw)
            };

            egui::Grid::new("ff_patch_ref_grid")
                .num_columns(numCols)
                .min_col_width(fmHdr.ctrlH * 2.0)
                .spacing(egui::vec2(gapX, fmHdr.gapY * 0.65))
                .striped(true)
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(nameColW, fmHdr.ctrlH),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(nameColW);
                            let hdrPatchResp = ui.add(
                                egui::Label::new(
                                    egui::RichText::new("Patch")
                                        .strong()
                                        .size(fmHdr.fontSz)
                                        .color(tokens.textMuted),
                                )
                                .sense(egui::Sense::click()),
                            );
                            if hdrPatchResp.clicked() {
                                let allSel = !visIndices.is_empty()
                                    && visIndices.iter().all(|&i| {
                                        batchSel.contains(&cfg.patchRefinements[i].patchName)
                                    });
                                if allSel {
                                    for &i in &visIndices {
                                        batchSel.remove(&cfg.patchRefinements[i].patchName);
                                    }
                                } else {
                                    for &i in &visIndices {
                                        batchSel.insert(cfg.patchRefinements[i].patchName.clone());
                                    }
                                }
                            }
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(roleColW, fmHdr.ctrlH),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(roleColW);
                            uiKit::rowLabel(ui, tokens, fmHdr, "Patch Type", tokens.textMuted, true, false, false);
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(sizeColW, fmHdr.ctrlH),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(sizeColW);
                            let lbl = if activeMesher == MesherKind::CfMesh {
                                "Cell / Thick (m)"
                            } else {
                                "Refinement (Min - Max)"
                            };
                            uiKit::rowLabel(ui, tokens, fmHdr, lbl, tokens.textMuted, true, false, false);
                        },
                    );
                    if activeMesher == MesherKind::CfMesh {
                        ui.allocate_ui_with_layout(
                            egui::vec2(retColW, fmHdr.ctrlH),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(retColW);
                                uiKit::rowLabel(ui, tokens, fmHdr, "Retention", tokens.textMuted, true, false, false);
                            },
                        );
                    }
                    ui.allocate_ui_with_layout(
                        egui::vec2(layerColW, fmHdr.ctrlH),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(layerColW);
                            uiKit::rowLabel(ui, tokens, fmHdr, "Boundary Layers", tokens.textMuted, true, false, false);
                        },
                    );
                    ui.end_row();

                    let modifiers = ui.input(|i| i.modifiers);
                    let mut toggleClick: Option<(usize, String)> = None;

                    for (visPos, &idx) in visIndices.iter().enumerate() {
                        let pr = &mut cfg.patchRefinements[idx];
                        let isSel = batchSel.contains(&pr.patchName);
                        let patchColor = namedGroups
                            .iter()
                            .find(|g| g.name == pr.patchName || g.name.replace('.', "_") == pr.patchName)
                            .map(|g| crate::ui::theme::rgbBytes(g.color))
                            .unwrap_or(tokens.textMuted);

                        let mut rowHov = false;
                        let mut nameClicked = false;
                        let nameAlloc = ui.allocate_ui_with_layout(
                            egui::vec2(nameColW, fmHdr.ctrlH),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.set_min_width(nameColW);
                                let fm = UiMetrics::forUi(ui, UiDensity::Inline);
                                let (barRect, _) = ui.allocate_exact_size(
                                    egui::vec2(3.0, fm.ctrlH * 0.78),
                                    egui::Sense::hover(),
                                );
                                if isSel {
                                    ui.painter().rect_filled(barRect, 1.5, tokens.accent);
                                }
                                uiKit::colorDot(ui, fm, patchColor, false);
                                let lblResp = uiKit::marqueeLabel(
                                    ui,
                                    tokens,
                                    fm,
                                    &pr.patchName,
                                    if isSel { tokens.accent } else { tokens.textPrimary },
                                    isSel,
                                    (nameColW - fm.ctrlH * 1.1).max(fm.ctrlH * 3.0),
                                    false,
                                )
                                .interact(egui::Sense::click());
                                if lblResp.clicked() {
                                    nameClicked = true;
                                }
                            },
                        );
                        if nameClicked || nameAlloc.response.clicked() {
                            toggleClick = Some((visPos, pr.patchName.clone()));
                        }
                        rowHov |= nameAlloc.response.hovered();

                        ui.push_id(("patch_ref_type", idx), |ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(roleColW, fmHdr.ctrlH),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_min_width(roleColW);
                                    let fm = UiMetrics::forUi(ui, UiDensity::Inline);
                                    let ddW = if pr.surfaceRole == SurfaceZoneRole::CyclicAmi {
                                        DropdownWidth::FitContent { maxW: (roleColW * 0.56).max(fm.ctrlH * 3.2) }
                                    } else {
                                        DropdownWidth::Fill
                                    };
                                    if let Some(role) = uiKit::enumDropdown(
                                        ui,
                                        tokens,
                                        fm,
                                        ("surfRole", idx),
                                        pr.surfaceRole,
                                        &SurfaceZoneRole::ALL,
                                        SurfaceZoneRole::label,
                                        ddW,
                                    ) {
                                        pr.surfaceRole = role;
                                        if role != SurfaceZoneRole::Wall && role != SurfaceZoneRole::Baffle {
                                            pr.layersEnabled = false;
                                        }
                                        *configChanged = true;
                                    }
                                    if pr.surfaceRole == SurfaceZoneRole::CyclicAmi
                                        && uiKit::textInput(
                                            ui,
                                            tokens,
                                            fm,
                                            &mut pr.amiNeighbourPatch,
                                            ui.available_width().max(fm.ctrlH * 2.2),
                                            "neighbour",
                                        )
                                        .changed()
                                    {
                                        *configChanged = true;
                                    }
                                },
                            );
                        });

                        ui.push_id(("patch_ref_size", idx), |ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(sizeColW, fmHdr.ctrlH),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_min_width(sizeColW);
                                    let fm = UiMetrics::forUi(ui, UiDensity::Inline);
                                    if activeMesher == MesherKind::CfMesh {
                                        if uiKit::dragF64(ui, tokens, fm, &mut pr.cfCellSizeM, 0.0005, 0.0..=10.0, "", "", 4, "") {
                                            *configChanged = true;
                                        }
                                        if uiKit::dragF64(ui, tokens, fm, &mut pr.cfRefinementThicknessM, 0.001, 0.0..=100.0, "", "", 3, "") {
                                            *configChanged = true;
                                        }
                                    } else {
                                        let mut minL = pr.minLevel as usize;
                                        if uiKit::dragUsize(ui, tokens, fm, &mut minL, 0..=10, "", "", "") {
                                            pr.minLevel = minL as u32;
                                            if pr.maxLevel < pr.minLevel {
                                                pr.maxLevel = pr.minLevel;
                                            }
                                            *configChanged = true;
                                        }
                                        uiKit::rowLabel(ui, tokens, fm, "-", tokens.textMuted, false, false, false);
                                        let mut maxL = pr.maxLevel as usize;
                                        if uiKit::dragUsize(ui, tokens, fm, &mut maxL, 0..=10, "", "", "") {
                                            pr.maxLevel = maxL as u32;
                                            if pr.maxLevel < pr.minLevel {
                                                pr.minLevel = pr.maxLevel;
                                            }
                                            *configChanged = true;
                                        }
                                    }
                                },
                            );
                        });

                        if activeMesher == MesherKind::CfMesh {
                            ui.push_id(("patch_ref_ret", idx), |ui| {
                                ui.allocate_ui_with_layout(
                                    egui::vec2(retColW, fmHdr.ctrlH),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_min_width(retColW);
                                        let fm = UiMetrics::forUi(ui, UiDensity::Inline);
                                        if let Some(ret) = uiKit::enumDropdown(
                                            ui,
                                            tokens,
                                            fm,
                                            ("cfPatchRet", idx),
                                            pr.cfPatchCellRetention,
                                            &CfPatchCellRetention::ALL,
                                            CfPatchCellRetention::label,
                                            DropdownWidth::Fill,
                                        ) {
                                            pr.cfPatchCellRetention = ret;
                                            *configChanged = true;
                                        }
                                    },
                                );
                            });
                        }

                        ui.push_id(("patch_ref_layers", idx), |ui| {
                            ui.allocate_ui_with_layout(
                                egui::vec2(layerColW, fmHdr.ctrlH),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.set_min_width(layerColW);
                                    let fm = UiMetrics::forUi(ui, UiDensity::Inline);
                                    let lbl = if pr.layersEnabled { "On" } else { "Off" };
                                    let tint = pr.layersEnabled.then_some(tokens.ok);
                                    if uiKit::pillBtn(ui, tokens, fm, lbl, None, tint, "").clicked() {
                                        pr.layersEnabled = !pr.layersEnabled;
                                        if pr.layersEnabled && pr.nLayers == 0 {
                                            pr.nLayers = cfg.nSurfaceLayers.max(3);
                                        }
                                        *configChanged = true;
                                    }
                                    ui.add_enabled_ui(pr.layersEnabled, |ui| {
                                        let mut nl = pr.nLayers as usize;
                                        if uiKit::dragUsize(ui, tokens, fm, &mut nl, 1..=50, "", "L", "") {
                                            pr.nLayers = nl as u32;
                                            *configChanged = true;
                                        }
                                    });
                                },
                            );
                        });

                        if rowHov {
                            *hoveredPatchName = Some(pr.patchName.clone());
                        }
                        ui.end_row();
                    }

                    if let Some((visPos, pname)) = toggleClick {
                        if modifiers.shift
                            && let Some(prevPos) = lastClickedVis
                        {
                            let a = prevPos.min(visPos);
                            let b = prevPos.max(visPos);
                            for &ri in &visIndices[a..=b] {
                                batchSel.insert(cfg.patchRefinements[ri].patchName.clone());
                            }
                        } else if modifiers.ctrl || modifiers.command {
                            if !batchSel.insert(pname.clone()) {
                                batchSel.remove(&pname);
                            }
                            lastClickedVis = Some(visPos);
                        } else if batchSel.len() == 1 && batchSel.contains(&pname) {
                            batchSel.clear();
                            lastClickedVis = None;
                        } else {
                            batchSel.clear();
                            batchSel.insert(pname);
                            lastClickedVis = Some(visPos);
                        }
                    }
                });
        },
    );

    ui.ctx().data_mut(|d| {
        d.insert_temp(selId, batchSel);
        d.insert_temp(filtId, filterText);
        d.insert_temp(fModeId, filterMode);
        d.insert_temp(lastIdxId, lastClickedVis);
    });
}

pub fn showMeshEditorDialog(
    ctx: &egui::Context,
    tokens: Tokens,
    open: &mut bool,
    activeTab: &mut MeshEditorTab,
    cfg: &mut MeshSetupConfig,
    mctx: &MeshPopupContext<'_>,
) -> MeshPopupEvents {
    let mut events = MeshPopupEvents::default();
    if !*open {
        return events;
    }

    cfg.mesher = cfg.mesher.canonical();
    if cfg.mesher == MesherKind::None {
        cfg.mesher = MesherKind::SnappyHexMesh;
    }

    let isCfMesh = cfg.mesher.canonical() == MesherKind::CfMesh;
    let domainReady = cfg.baseGridConfigured && cfg.flowDomainMode != FlowDomainMode::Unselected;
    let cfReady = cfg.cfConfigured && cfg.cfDomainMode != CfDomainMode::Unselected;
    let canRunActions = mctx.hasCaseDir && !mctx.solverRunning;
    let canGenSnappy = canRunActions && domainReady;
    let canGenCf = canRunActions && cfReady;
    let disabledTip = if mctx.solverRunning {
        "Wait for the active mesher or solver job to finish"
    } else {
        "Open or create an OpenFOAM case directory first"
    };
    let snappyGenDisabledTip = if mctx.solverRunning {
        "Wait for the active mesher or solver job to finish"
    } else if !mctx.hasCaseDir {
        "Open or create an OpenFOAM case directory first"
    } else {
        "Select Flow Domain (Internal or External) first"
    };

    let snappyActions = [
        DialogFooterAction {
            label: "Run blockMesh",
            icon: Some(SvgIcon::Box),
            enabled: canGenSnappy,
            tip: "Generate background blockMesh grid only",
            disabledTip: Some(snappyGenDisabledTip),
        },
        DialogFooterAction {
            label: "Check Mesh",
            icon: Some(SvgIcon::CheckSquare),
            enabled: canRunActions,
            tip: "Run OpenFOAM checkMesh quality diagnostics",
            disabledTip: Some(disabledTip),
        },
        DialogFooterAction {
            label: "Load SkinMesh",
            icon: Some(SvgIcon::Layers),
            enabled: canRunActions,
            tip: "Extract and display boundary SkinMesh from constant/polyMesh",
            disabledTip: Some(disabledTip),
        },
    ];
    let cfActions = [
        DialogFooterAction {
            label: "Check Mesh",
            icon: Some(SvgIcon::CheckSquare),
            enabled: canRunActions,
            tip: "Run OpenFOAM checkMesh quality diagnostics",
            disabledTip: Some(disabledTip),
        },
        DialogFooterAction {
            label: "Load SkinMesh",
            icon: Some(SvgIcon::Layers),
            enabled: canRunActions,
            tip: "Extract and display boundary SkinMesh from constant/polyMesh",
            disabledTip: Some(disabledTip),
        },
    ];

    let screen = ctx.content_rect();
    let modalTitle = if isCfMesh {
        "cfMesh Setup"
    } else {
        "snappyHexMesh Setup"
    };
    let mut shellCfg =
        DialogShellConfig::modal("ffMeshEditorDialog", modalTitle, SvgIcon::GridMesh);
    shellCfg.mode = DialogMode::FloatingHud;
    shellCfg.collapsible = true;
    shellCfg.forceFront = mctx.forceFront;
    shellCfg.subtitle = Some(if mctx.solverRunning {
        "Solver Running"
    } else if mctx.hasCaseDir {
        "SI Meters (m) · Auto-Synced"
    } else {
        "No Case Directory Loaded"
    });
    let fm = UiMetrics::forCtx(ctx, UiDensity::Form);
    shellCfg.width = (screen.width() * 0.50).clamp(fm.ctrlH * 25.0, fm.ctrlH * 33.0);
    shellCfg.maxBodyHeight = (screen.height() * 0.68).clamp(fm.ctrlH * 15.0, fm.ctrlH * 28.0);
    shellCfg.primaryLabel = if isCfMesh {
        "Run cfMesh"
    } else {
        "Run snappyHexMesh"
    };
    shellCfg.primaryIcon = Some(SvgIcon::Play);
    shellCfg.primaryDisabled = if isCfMesh { !canGenCf } else { !canGenSnappy };
    shellCfg.primaryDisabledReason = Some(if isCfMesh { disabledTip } else { snappyGenDisabledTip });
    shellCfg.cancelLabel = "Close";
    shellCfg.footerActions = if isCfMesh { &cfActions } else { &snappyActions };
    shellCfg.guideKey = Some(if isCfMesh { "cfmesh.dialog" } else { "snappy.dialog" });
    shellCfg.disableBodyScroll = true;

    let outcome = DialogShell::show(ctx, tokens, &shellCfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);

        let firstTabLabel = if isCfMesh { "Sizing" } else { "Base Grid" };
        let editorTabs: [(MeshEditorTab, &str); 4] = [
            (MeshEditorTab::BaseGrid, firstTabLabel),
            (MeshEditorTab::Refinements, "Refinements"),
            (MeshEditorTab::Layers, "Layers"),
            (MeshEditorTab::Advanced, "Advanced"),
        ];
        uiKit::segmentedTabs(ui, tokens, m, &editorTabs, activeTab, true);
        ui.add_space(m.gapY * 0.5);

        let innerH = (shellCfg.maxBodyHeight - m.ctrlH - m.gapY * 2.0).max(220.0);
        egui::ScrollArea::vertical()
            .id_salt(("ffMeshEditorInnerScroll", isCfMesh, *activeTab))
            .max_height(innerH)
            .min_scrolled_height(innerH)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = m.gapY;
                if let (Some(ok), Some(summary)) = (mctx.checkOk, mctx.checkSummary) {
                    uiKit::statusBanner(
                        ui,
                        tokens,
                        if ok { BannerKind::Ok } else { BannerKind::Err },
                        "checkMesh -allGeometry -allTopology",
                        Some(summary),
                    );
                    ui.add_space(m.gapY * 0.5);
                }
                if isCfMesh {
                    showCfmeshTab(ui, tokens, m, *activeTab, cfg, mctx, &mut events);
                } else {
                    showSnappyTab(ui, tokens, m, *activeTab, cfg, mctx, &mut events);
                }
            });
    });

    match outcome {
        DialogOutcome::Apply => events.generateMesh = true,
        DialogOutcome::FooterAction(idx) => {
            if isCfMesh {
                match idx {
                    0 => events.checkMesh = true,
                    1 => events.loadSkinMesh = true,
                    _ => {}
                }
            } else {
                match idx {
                    0 => events.runBlockMesh = true,
                    1 => events.checkMesh = true,
                    2 => events.loadSkinMesh = true,
                    _ => {}
                }
            }
        }
        DialogOutcome::Cancel | DialogOutcome::Closed => *open = false,
        DialogOutcome::None | DialogOutcome::Extra | DialogOutcome::TogglePopout => {}
    }

    events
}

fn showSnappyTab(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    tab: MeshEditorTab,
    cfg: &mut MeshSetupConfig,
    mctx: &MeshPopupContext<'_>,
    events: &mut MeshPopupEvents,
) {
    let configured = cfg.baseGridConfigured && cfg.flowDomainMode != FlowDomainMode::Unselected;
    match tab {
        MeshEditorTab::BaseGrid => {
            renderBlockMeshEditor(
                ui,
                tokens,
                m,
                cfg,
                &mut events.configChanged,
                &mut events.deltaHChanged,
                &mut events.domainModeChanged,
                &mut events.resetDeltaH,
            );
            ui.add_space(m.gapY);
            uiKit::card(ui, tokens, |ui| {
                let isMulti = !cfg.extraRegions.is_empty();
                let regTitle = if isMulti {
                    "Regions (locationsInMesh)"
                } else {
                    "Region Point (locationInMesh)"
                };
                uiKit::splitRow(
                    ui,
                    UiDensity::Form,
                    |ui, fm| {
                        uiKit::rowLabel(ui, tokens, fm, regTitle, tokens.accent, true, false, false);
                    },
                    |ui, fm| {
                        if uiKit::pillBtn(
                            ui,
                            tokens,
                            fm,
                            "+ Add Region",
                            Some(SvgIcon::FilePlus),
                            Some(tokens.accent),
                            "Add extra region seed point for Multi-Region / CHT meshing (locationsInMesh)",
                        )
                        .clicked()
                        {
                            let idx = cfg.extraRegions.len() + 1;
                            cfg.extraRegions.push(RegionSeedConfig {
                                name: format!("solid_{idx}"),
                                point: cfg.locationInMesh,
                            });
                            cfg.multiRegionFeatureSnap = true;
                            events.configChanged = true;
                        }
                    },
                );
                uiKit::withUnconfiguredPlaceholder(ui, !configured, |ui| {
                    uiKit::formGrid(ui, "snappyLocGrid", |ui| {
                        let primaryLbl = if isMulti { "Primary (fluid)" } else { "Location In Mesh" };
                        uiKit::formRow(
                            ui,
                            tokens,
                            primaryLbl,
                            "snappy.baseGrid.locationInMesh",
                            |ui, fm| {
                                if uiKit::vec3Input(
                                    ui,
                                    tokens,
                                    fm,
                                    &mut cfg.locationInMesh,
                                    0.005,
                                    -10000.0..=10000.0,
                                    "m",
                                    4,
                                ) {
                                    if cfg.flowDomainMode == FlowDomainMode::Unselected {
                                        cfg.flowDomainMode = FlowDomainMode::Internal;
                                    }
                                    cfg.baseGridConfigured = true;
                                    events.configChanged = true;
                                }
                                if configured {
                                    match mctx.locationInsideCad {
                                        Some(true) => {
                                            uiKit::chip(ui, tokens, fm, "Inside", ChipTone::Ok);
                                        }
                                        Some(false) => {
                                            uiKit::chip(ui, tokens, fm, "Outside", ChipTone::Warn);
                                        }
                                        None => {}
                                    }
                                }
                                if uiKit::pillBtn(
                                    ui,
                                    tokens,
                                    fm,
                                    "Pick",
                                    None,
                                    Some(tokens.accent),
                                    "Pick 3D seed point in viewport",
                                )
                                .clicked()
                                {
                                    events.pickLocation = true;
                                }
                            },
                        );
                    });
                });

                if !cfg.extraRegions.is_empty() {
                    ui.add_space(m.gapY * 0.4);
                    let mut rmRegIdx: Option<usize> = None;
                    for (idx, reg) in cfg.extraRegions.iter_mut().enumerate() {
                        ui.push_id(("snappyExtraReg", idx), |ui| {
                            uiKit::row(ui, UiDensity::Inline, |ui, fm| {
                                if uiKit::textInput(ui, tokens, fm, &mut reg.name, fm.ctrlH * 4.5, "regionName").changed() {
                                    events.configChanged = true;
                                }
                                if uiKit::vec3Input(ui, tokens, fm, &mut reg.point, 0.005, -10000.0..=10000.0, "m", 4) {
                                    events.configChanged = true;
                                }
                                if uiKit::iconBtn(ui, tokens, fm, SvgIcon::Trash, false, Some(tokens.err), "Remove region seed").clicked() {
                                    rmRegIdx = Some(idx);
                                }
                            });
                        });
                    }
                    if let Some(rm) = rmRegIdx {
                        cfg.extraRegions.remove(rm);
                        events.configChanged = true;
                    }
                    ui.add_space(m.gapY * 0.4);
                    uiKit::formGrid(ui, "snappyChtSplitGrid", |ui| {
                        uiKit::formRow(ui, tokens, "Auto-Split CHT", "snappy.baseGrid.autoSplitRegions", |ui, fm| {
                            if uiKit::toggleChip(
                                ui,
                                tokens,
                                fm,
                                if cfg.autoSplitRegions { "splitMeshRegions -cellZones" } else { "Off (Single Mesh)" },
                                cfg.autoSplitRegions,
                                tokens.accent,
                                "",
                            )
                            .clicked()
                            {
                                cfg.autoSplitRegions = !cfg.autoSplitRegions;
                                events.configChanged = true;
                            }
                        });
                    });
                    if mctx.ofFlavor == OpenFoamFlavor::OpenFoamOrg {
                        ui.add_space(m.gapY * 0.4);
                        uiKit::statusBanner(
                            ui,
                            tokens,
                            BannerKind::Warn,
                            "OpenFOAM.org Multi-Region Notice",
                            Some("locationsInMesh is native to OpenFOAM.com (v20xx-v24xx). Switch OpenFOAM flavor or use single-region cellZones for OpenFOAM.org."),
                        );
                    }
                }
            });
        }
        MeshEditorTab::Refinements => {
            renderPatchRefinementsEditor(
                ui,
                tokens,
                cfg,
                mctx.namedGroups,
                &mut events.configChanged,
                &mut events.syncPatchesFromCad,
                &mut events.hoveredPatchName,
            );
            ui.add_space(m.gapY);
            let gapHdr = if cfg.gapMode == GapMode::Off {
                SectionHeaderControl::Badge("None", ChipTone::Muted)
            } else {
                SectionHeaderControl::Badge(cfg.gapMode.label(), ChipTone::Accent)
            };
            uiKit::collapsibleSection(
                ui,
                tokens,
                "snappyGapSec",
                SvgIcon::Layers,
                "Narrow-Gap Proximity Refinement",
                gapHdr,
                cfg.gapMode != GapMode::Off,
                |ui| {
                    uiKit::formGrid(ui, "snappyGapModeGrid", |ui| {
                        uiKit::formRow(ui, tokens, "Gap Mode", "snappy.refinements.gapMode", |ui, fm| {
                            if let Some(gm) = uiKit::enumDropdown(
                                ui,
                                tokens,
                                fm,
                                "snappyGapModeDd",
                                cfg.gapMode,
                                &GapMode::ALL,
                                GapMode::label,
                                DropdownWidth::FitContent { maxW: fm.ctrlH * 9.5 },
                            ) {
                                cfg.gapMode = gm;
                                events.configChanged = true;
                            }
                        });
                    });
                    if cfg.gapMode != GapMode::Off {
                        ui.add_space(m.gapY * 0.35);
                        uiKit::formGrid(ui, "snappyGapParamsGrid", |ui| {
                            let mut gc = cfg.gapCells as usize;
                            if uiKit::formRowUsize(ui, tokens, "Min Cells in Gap", &mut gc, 1..=20, "cells", "snappy.refinements.gapCells") {
                                cfg.gapCells = gc as u32;
                                events.configChanged = true;
                            }
                            let mut gl = cfg.gapMaxLevel as usize;
                            if uiKit::formRowUsize(ui, tokens, "Max Gap Level", &mut gl, 1..=10, "", "snappy.refinements.gapMaxLevel") {
                                cfg.gapMaxLevel = gl as u32;
                                events.configChanged = true;
                            }
                        });
                    }
                },
            );
            ui.add_space(m.gapY);
            let rboxCount = cfg.refinementBoxes.len();
            uiKit::splitRow(
                ui,
                UiDensity::Form,
                |ui, fm| {
                    uiKit::rowLabel(
                        ui,
                        tokens,
                        fm,
                        &format!("Volume Refinements & Zones ({rboxCount})"),
                        tokens.textPrimary,
                        true,
                        false,
                        false,
                    );
                },
                |ui, fm| {
                    if uiKit::pillBtn(
                        ui,
                        tokens,
                        fm,
                        "+ Add Volume",
                        Some(SvgIcon::FilePlus),
                        Some(tokens.accent),
                        "Add Box / Cylinder / Sphere refinement or MRF / Porous / AMI zone",
                    )
                    .clicked()
                    {
                        let idx = cfg.refinementBoxes.len() + 1;
                        cfg.refinementBoxes.push(RefinementBoxConfig {
                            name: format!("zone_{idx}"),
                            shape: RefinementShape::Box,
                            mode: "inside".to_string(),
                            level: 2,
                            minPt: cfg.bgBoundsMin,
                            maxPt: cfg.bgBoundsMax,
                            radius: 0.1,
                            distanceM: 0.05,
                            zoneRole: VolumeZoneRole::RefinementOnly,
                            visible: true,
                        });
                        events.configChanged = true;
                    }
                },
            );
            let mut removeBoxIdx: Option<usize> = None;
            let modes = ["inside", "outside", "distance"];
            for (idx, rb) in cfg.refinementBoxes.iter_mut().enumerate() {
                ui.push_id(("snappyRboxItem", idx), |ui| {
                    uiKit::card(ui, tokens, |ui| {
                        uiKit::row(ui, UiDensity::Inline, |ui, fm| {
                            if uiKit::eyeToggle(ui, tokens, fm, rb.visible)
                                .clicked()
                            {
                                rb.visible = !rb.visible;
                            }
                            if uiKit::textInput(ui, tokens, fm, &mut rb.name, fm.ctrlH * 4.8, "zoneName").changed() {
                                events.configChanged = true;
                            }
                            if let Some(sh) = uiKit::enumDropdown(
                                ui,
                                tokens,
                                fm,
                                ("boxShape", idx),
                                rb.shape,
                                &RefinementShape::ALL,
                                RefinementShape::label,
                                DropdownWidth::FitContent { maxW: fm.ctrlH * 4.6 },
                            ) {
                                rb.shape = sh;
                                events.configChanged = true;
                            }
                            let curMode = rb.mode.clone();
                            if let Some(mStr) = uiKit::strDropdown(
                                ui,
                                tokens,
                                fm,
                                ("boxMode", idx),
                                &curMode,
                                &modes,
                                DropdownWidth::FitContent { maxW: fm.ctrlH * 4.6 },
                            ) {
                                rb.mode = mStr.to_string();
                                events.configChanged = true;
                            }
                            let mut lvl = rb.level as usize;
                            if uiKit::dragUsize(ui, tokens, fm, &mut lvl, 0..=10, "L", "", "Refinement level") {
                                rb.level = lvl as u32;
                                events.configChanged = true;
                            }
                            if uiKit::iconBtn(ui, tokens, fm, SvgIcon::Trash, false, Some(tokens.err), "Remove refinement volume").clicked() {
                                removeBoxIdx = Some(idx);
                            }
                        });
                        uiKit::formGrid(ui, &format!("snappyRboxPts{idx}"), |ui| {
                            uiKit::formRow(
                                ui,
                                tokens,
                                "Zone Role",
                                "snappy.refinements.zoneRole",
                                |ui, fm| {
                                    if let Some(zr) = uiKit::enumDropdown(
                                        ui,
                                        tokens,
                                        fm,
                                        ("boxZoneRole", idx),
                                        rb.zoneRole,
                                        &VolumeZoneRole::ALL,
                                        VolumeZoneRole::label,
                                        DropdownWidth::FitContent { maxW: fm.ctrlH * 10.0 },
                                    ) {
                                        rb.zoneRole = zr;
                                        events.configChanged = true;
                                    }
                                },
                            );
                            match rb.shape {
                                RefinementShape::Box => {
                                    uiKit::formRow(ui, tokens, "Min Point", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut rb.minPt, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Max Point", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut rb.maxPt, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                }
                                RefinementShape::Cylinder => {
                                    uiKit::formRow(ui, tokens, "Point 1", "Axis start point", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut rb.minPt, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Point 2", "Axis end point", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut rb.maxPt, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    if uiKit::formRowF64(ui, tokens, "Radius", &mut rb.radius, 0.005, 1e-5..=1000.0, "m", "Cylinder radius") {
                                        events.configChanged = true;
                                    }
                                }
                                RefinementShape::Sphere => {
                                    uiKit::formRow(ui, tokens, "Center", "Sphere center coordinates", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut rb.minPt, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    if uiKit::formRowF64(ui, tokens, "Radius", &mut rb.radius, 0.005, 1e-5..=1000.0, "m", "Sphere radius") {
                                        events.configChanged = true;
                                    }
                                }
                            }
                            if rb.mode == "distance"
                                && uiKit::formRowF64(ui, tokens, "Distance", &mut rb.distanceM, 0.005, 1e-5..=1000.0, "m", "snappy.refinements.distance")
                            {
                                events.configChanged = true;
                            }
                        });
                    });
                });
                ui.add_space(m.gapY * 0.5);
            }
            if let Some(rmIdx) = removeBoxIdx {
                cfg.refinementBoxes.remove(rmIdx);
                events.configChanged = true;
            }
        }
        MeshEditorTab::Layers => {
            uiKit::card(ui, tokens, |ui| {
                uiKit::formGrid(ui, "snappyLayersGrid", |ui| {
                    if uiKit::formRowCheckbox(ui, tokens, "Enable Boundary Layers", &mut cfg.doLayers, "Extrude viscous prism boundary layers on wall patches") {
                        events.configChanged = true;
                    }
                });
                ui.add_space(m.gapY * 0.5);
                ui.add_enabled_ui(cfg.doLayers, |ui| {
                    let sizeUnit = if cfg.relativeSizes { "× Δh_local" } else { "m" };
                    uiKit::formGrid(ui, "snappyLayersParamsGrid", |ui| {
                        uiKit::formRow(ui, tokens, "Sizing Mode", "snappy.layers.sizingMode", |ui, fm| {
                            let prev = cfg.relativeSizes;
                            uiKit::segmentedTabs(
                                ui,
                                tokens,
                                fm,
                                &[(true, "Relative"), (false, "Absolute [m]")],
                                &mut cfg.relativeSizes,
                                false,
                            );
                            if cfg.relativeSizes != prev {
                                let activeThk = match cfg.layerThicknessModel {
                                    LayerThicknessModel::FirstAndExpansion => cfg.firstLayerThicknessM,
                                    LayerThicknessModel::FinalAndExpansion => cfg.finalLayerThickness,
                                };
                                if !cfg.relativeSizes && cfg.minThickness >= activeThk {
                                    cfg.minThickness = (activeThk * 0.25).clamp(1e-7, 0.01);
                                } else if cfg.relativeSizes && cfg.minThickness < 0.01 {
                                    cfg.minThickness = 0.1;
                                }
                                events.configChanged = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Thickness Model", "snappy.layers.thicknessModel", |ui, fm| {
                            let prev = cfg.layerThicknessModel;
                            uiKit::segmentedTabs(
                                ui,
                                tokens,
                                fm,
                                &[
                                    (LayerThicknessModel::FinalAndExpansion, "Final + Expansion"),
                                    (LayerThicknessModel::FirstAndExpansion, "First (y+) + Expansion"),
                                ],
                                &mut cfg.layerThicknessModel,
                                false,
                            );
                            if cfg.layerThicknessModel != prev {
                                events.configChanged = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Default Surface Layers", "snappy.layers.nSurfaceLayers", |ui, fm| {
                            let mut nsl = cfg.nSurfaceLayers as usize;
                            if uiKit::dragUsize(ui, tokens, fm, &mut nsl, 0..=50, "", "layers", "") {
                                cfg.nSurfaceLayers = nsl as u32;
                                events.configChanged = true;
                            }
                            if !cfg.patchRefinements.is_empty()
                                && uiKit::pillBtn(ui, tokens, fm, "Apply to all", None, None, "").clicked()
                            {
                                for pr in cfg.patchRefinements.iter_mut() {
                                    if pr.layersEnabled {
                                        pr.nLayers = cfg.nSurfaceLayers;
                                    }
                                }
                                events.configChanged = true;
                            }
                        });
                        if uiKit::formRowF64(ui, tokens, "Expansion Ratio", &mut cfg.expansionRatio, 0.02, 1.0..=2.5, "", "snappy.layers.expansionRatio") {
                            events.configChanged = true;
                        }
                        match cfg.layerThicknessModel {
                            LayerThicknessModel::FinalAndExpansion => {
                                if uiKit::formRowF64(ui, tokens, "Final Layer Thickness", &mut cfg.finalLayerThickness, 0.02, 1e-6..=5.0, sizeUnit, "snappy.layers.finalThickness") {
                                    events.configChanged = true;
                                }
                            }
                            LayerThicknessModel::FirstAndExpansion => {
                                if uiKit::formRowF64(ui, tokens, "First Layer Thickness", &mut cfg.firstLayerThicknessM, 0.0001, 1e-7..=1.0, sizeUnit, "snappy.layers.firstThickness") {
                                    events.configChanged = true;
                                }
                            }
                        }
                        if uiKit::formRowF64(ui, tokens, "Min Thickness", &mut cfg.minThickness, 0.01, 1e-7..=2.0, sizeUnit, "snappy.layers.minThickness") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Layer Feature Angle", &mut cfg.layerFeatureAngleDeg, 1.0, 0.0..=180.0, "°", "snappy.layers.featureAngle") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Slip Feature Angle", &mut cfg.slipFeatureAngleDeg, 1.0, 0.0..=180.0, "°", "snappy.layers.slipFeatureAngle") {
                            events.configChanged = true;
                        }
                        let refLvl = cfg
                            .patchRefinements
                            .iter()
                            .filter(|p| p.layersEnabled)
                            .map(|p| p.maxLevel)
                            .max()
                            .unwrap_or(cfg.maxRefinementLevel);
                        let dhLocal = cfg.baseCellSizeM.max(1e-6) / 2.0_f64.powi(refLvl as i32);
                        let nLay = cfg.nSurfaceLayers.max(1) as i32;
                        let rExp = cfg.expansionRatio.max(1.0);
                        let (t1M, tNM) = match cfg.layerThicknessModel {
                            LayerThicknessModel::FirstAndExpansion => {
                                let t1 = if cfg.relativeSizes { cfg.firstLayerThicknessM * dhLocal } else { cfg.firstLayerThicknessM };
                                (t1, t1 * rExp.powi(nLay - 1))
                            }
                            LayerThicknessModel::FinalAndExpansion => {
                                let tN = if cfg.relativeSizes { cfg.finalLayerThickness * dhLocal } else { cfg.finalLayerThickness };
                                (tN / rExp.powi(nLay - 1), tN)
                            }
                        };
                        let totalM: f64 = (0..nLay).map(|k| t1M * rExp.powi(k)).sum();
                        let pctDh = (totalM / dhLocal) * 100.0;
                        let estTxt = format!(
                            "L{refLvl} (Δh {:.2} mm): t1 ≈ {:.3} mm · tN ≈ {:.3} mm · Total ≈ {:.2} mm ({:.0}% Δh)",
                            dhLocal * 1000.0,
                            t1M * 1000.0,
                            tNM * 1000.0,
                            totalM * 1000.0,
                            pctDh
                        );
                        uiKit::formRowReadonly(ui, tokens, "Estimated Layers", &estTxt, None, false);
                    });
                    let activeThk = match cfg.layerThicknessModel {
                        LayerThicknessModel::FirstAndExpansion => cfg.firstLayerThicknessM,
                        LayerThicknessModel::FinalAndExpansion => cfg.finalLayerThickness,
                    };
                    if !cfg.relativeSizes && cfg.minThickness >= activeThk {
                        ui.add_space(m.gapY * 0.5);
                        uiKit::statusBanner(
                            ui,
                            tokens,
                            BannerKind::Warn,
                            "Layer Collapse Risk (Absolute [m])",
                            Some("Min Thickness >= Layer Thickness — snappyHexMesh will discard all boundary layers. Lower Min Thickness below the target layer height."),
                        );
                    }
                });
            });
            ui.add_space(m.gapY);
            let mut advLayersOn = cfg.doLayers;
            let advLayersEnabled = cfg.doLayers;
            if uiKit::collapsibleSection(ui, tokens, "snappyAdvLayers", SvgIcon::Layers, "Advanced Layer Controls", SectionHeaderControl::Toggle(&mut advLayersOn), false, |ui| {
                ui.add_enabled_ui(advLayersEnabled, |ui| {
                    uiKit::formGrid(ui, "snappyAdvLayersGrid", |ui| {
                        let mut ng = cfg.nGrow as usize;
                        if uiKit::formRowUsize(ui, tokens, "Grow Unlayered", &mut ng, 0..=20, "", "snappy.layers.nGrow") {
                            cfg.nGrow = ng as u32;
                            events.configChanged = true;
                        }
                        let mut nb = cfg.nBufferCellsNoExtrude as usize;
                        if uiKit::formRowUsize(ui, tokens, "Buffer Cells No Extrude", &mut nb, 0..=20, "", "snappy.layers.nBufferCellsNoExtrude") {
                            cfg.nBufferCellsNoExtrude = nb as u32;
                            events.configChanged = true;
                        }
                        let mut nli = cfg.nLayerIter as usize;
                        if uiKit::formRowUsize(ui, tokens, "Layer Iterations", &mut nli, 1..=500, "", "snappy.layers.nLayerIter") {
                            cfg.nLayerIter = nli as u32;
                            events.configChanged = true;
                        }
                        let mut nri = cfg.nRelaxedIter as usize;
                        if uiKit::formRowUsize(ui, tokens, "Relaxed Iterations", &mut nri, 0..=200, "", "snappy.layers.nRelaxedIter") {
                            cfg.nRelaxedIter = nri as u32;
                            events.configChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Max Face Thickness Ratio", &mut cfg.maxFaceThicknessRatio, 0.05, 0.01..=5.0, "", "snappy.layers.maxFaceThicknessRatio") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Max Medial Ratio", &mut cfg.maxThicknessToMedialRatio, 0.05, 0.01..=5.0, "", "snappy.layers.maxMedialRatio") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Min Medial Axis Angle", &mut cfg.minMedialAxisAngle, 1.0, 0.0..=180.0, "°", "snappy.layers.minMedialAngle") {
                            events.configChanged = true;
                        }
                        let mut nssn = cfg.nSmoothSurfaceNormals as usize;
                        if uiKit::formRowUsize(ui, tokens, "Smooth Surface Normals", &mut nssn, 0..=50, "", "snappy.layers.nSmoothSurfaceNormals") {
                            cfg.nSmoothSurfaceNormals = nssn as u32;
                            events.configChanged = true;
                        }
                        let mut nsn = cfg.nSmoothNormals as usize;
                        if uiKit::formRowUsize(ui, tokens, "Smooth Mesh Normals", &mut nsn, 0..=50, "", "snappy.layers.nSmoothNormals") {
                            cfg.nSmoothNormals = nsn as u32;
                            events.configChanged = true;
                        }
                        let mut nst = cfg.nSmoothThickness as usize;
                        if uiKit::formRowUsize(ui, tokens, "Smooth Thickness", &mut nst, 0..=50, "", "snappy.layers.nSmoothThickness") {
                            cfg.nSmoothThickness = nst as u32;
                            events.configChanged = true;
                        }
                    });
                });
            }) {
                cfg.doLayers = advLayersOn;
                events.configChanged = true;
            }
        }
        MeshEditorTab::Advanced => {
            uiKit::collapsibleSection(ui, tokens, "snappyAdvCast", SvgIcon::GridMesh, "Stages & Castellated Controls", SectionHeaderControl::None, true, |ui| {
                uiKit::formGrid(ui, "snappyAdvCastToggleGrid", |ui| {
                    if uiKit::formRowCheckbox(ui, tokens, "Castellated Mesh", &mut cfg.doCastellated, "Enable octree cell splitting") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowCheckbox(ui, tokens, "Extract Features", &mut cfg.extractFeatures, "Run surfaceFeatureExtract (.eMesh)") {
                        events.configChanged = true;
                    }
                });
                ui.add_space(m.gapY * 0.35);
                ui.add_enabled_ui(cfg.extractFeatures, |ui| {
                    uiKit::formGrid(ui, "snappyAdvFeatAngleGrid", |ui| {
                        if uiKit::formRowF64(ui, tokens, "Included Angle", &mut cfg.snappyIncludedAngleDeg, 1.0, 0.0..=180.0, "°", "snappy.adv.featureAngle") {
                            events.configChanged = true;
                        }
                        let mut fl = cfg.featureEdgeLevel as usize;
                        if uiKit::formRowUsize(ui, tokens, "Feature Edge Level", &mut fl, 0..=10, "(0 = Auto)", "snappy.adv.featureEdgeLevel") {
                            cfg.featureEdgeLevel = fl as u32;
                            events.configChanged = true;
                        }
                    });
                });
                ui.add_space(m.gapY * 0.35);
                uiKit::formGrid(ui, "snappyAdvCastGrid", |ui| {
                    if uiKit::formRowUsize(ui, tokens, "Max Local Cells", &mut cfg.maxLocalCells, 1_000..=100_000_000, "", "snappy.adv.maxLocalCells") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowUsize(ui, tokens, "Max Global Cells", &mut cfg.maxGlobalCells, 1_000..=200_000_000, "", "snappy.adv.maxGlobalCells") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowUsize(ui, tokens, "Min Refinement Cells", &mut cfg.minRefinementCells, 0..=100_000, "", "snappy.adv.minRefinementCells") {
                        events.configChanged = true;
                    }
                    let mut nBetween = cfg.nCellsBetweenLevels as usize;
                    if uiKit::formRowUsize(ui, tokens, "Cells Between Levels", &mut nBetween, 1..=16, "", "snappy.adv.cellsBetweenLevels") {
                        cfg.nCellsBetweenLevels = nBetween as u32;
                        events.configChanged = true;
                    }
                    if uiKit::formRowF64(ui, tokens, "Resolve Feature Angle", &mut cfg.resolveFeatureAngleDeg, 0.5, 0.0..=180.0, "°", "snappy.adv.resolveFeatureAngle") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowF64(ui, tokens, "Max Load Unbalance", &mut cfg.maxLoadUnbalance, 0.02, 0.0..=1.0, "", "snappy.adv.maxLoadUnbalance") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowCheckbox(ui, tokens, "Free-Standing Zone Faces", &mut cfg.allowFreeStandingZoneFaces, "allowFreeStandingZoneFaces (required for thin baffles & AMI)") {
                        events.configChanged = true;
                    }
                });
            });
            ui.add_space(m.gapY);
            let snapOn = cfg.doSnap;
            if uiKit::collapsibleSection(ui, tokens, "snappyAdvSnap", SvgIcon::Wrench, "Snap Controls", SectionHeaderControl::Toggle(&mut cfg.doSnap), false, |ui| {
                ui.add_enabled_ui(snapOn, |ui| {
                    uiKit::formGrid(ui, "snappyAdvSnapGrid", |ui| {
                        let mut nsp = cfg.nSmoothPatch as usize;
                        if uiKit::formRowUsize(ui, tokens, "Smooth Patch Iter", &mut nsp, 0..=100, "", "snappy.adv.nSmoothPatch") {
                            cfg.nSmoothPatch = nsp as u32;
                            events.configChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Snap Tolerance", &mut cfg.snapTolerance, 0.05, 0.1..=20.0, "", "snappy.adv.snapTolerance") {
                            events.configChanged = true;
                        }
                        let mut nsi = cfg.nSolveIter as usize;
                        if uiKit::formRowUsize(ui, tokens, "Solve Iterations", &mut nsi, 1..=500, "", "snappy.adv.nSolveIter") {
                            cfg.nSolveIter = nsi as u32;
                            events.configChanged = true;
                        }
                        let mut nri = cfg.nRelaxIter as usize;
                        if uiKit::formRowUsize(ui, tokens, "Relax Iterations", &mut nri, 0..=100, "", "snappy.adv.nRelaxIter") {
                            cfg.nRelaxIter = nri as u32;
                            events.configChanged = true;
                        }
                        let mut nfs = cfg.nFeatureSnapIter as usize;
                        if uiKit::formRowUsize(ui, tokens, "Feature Snap Iter", &mut nfs, 0..=100, "", "snappy.adv.nFeatureSnapIter") {
                            cfg.nFeatureSnapIter = nfs as u32;
                            events.configChanged = true;
                        }
                        if uiKit::formRowCheckbox(ui, tokens, "Explicit Feature Snap", &mut cfg.explicitFeatureSnap, "Snap onto extracted .eMesh feature edges") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowCheckbox(ui, tokens, "Implicit Feature Snap", &mut cfg.implicitFeatureSnap, "Detect features implicitly from surface curvature") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowCheckbox(ui, tokens, "Multi-Region Snap", &mut cfg.multiRegionFeatureSnap, "Snap interfaces between multiple CHT / MRF regions") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowCheckbox(ui, tokens, "Avoid Diagonal Snap", &mut cfg.avoidDiagonal, "Prevent single-vertex diagonal attraction that splits rim quads") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowCheckbox(ui, tokens, "Strict Region Snap", &mut cfg.strictRegionSnap, "Attract snapped points strictly to their own patch surface") {
                            events.configChanged = true;
                        }
                    });
                });
            }) {
                events.configChanged = true;
            }
            ui.add_space(m.gapY);
            uiKit::collapsibleSection(ui, tokens, "snappyAdvQual", SvgIcon::Cpu, "Mesh Quality & MPI", SectionHeaderControl::None, false, |ui| {
                uiKit::formGrid(ui, "snappyAdvQualGrid", |ui| {
                    if uiKit::formRowF64(ui, tokens, "Max Non-Orthogonality", &mut cfg.maxNonOrtho, 0.5, 10.0..=89.0, "°", "snappy.adv.maxNonOrtho") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowF64(ui, tokens, "Relaxed Max Non-Ortho", &mut cfg.relaxedMaxNonOrtho, 0.5, 10.0..=89.0, "°", "snappy.adv.relaxedMaxNonOrtho") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowF64(ui, tokens, "Max Boundary Skewness", &mut cfg.maxBoundarySkewness, 0.5, 0.5..=50.0, "", "snappy.adv.maxBoundarySkewness") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowF64(ui, tokens, "Relaxed Boundary Skewness", &mut cfg.relaxedBoundarySkewness, 0.5, 0.5..=50.0, "", "snappy.adv.relaxedBoundarySkewness") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowF64(ui, tokens, "Max Internal Skewness", &mut cfg.maxInternalSkewness, 0.2, 0.5..=20.0, "", "snappy.adv.maxInternalSkewness") {
                        events.configChanged = true;
                    }
                    uiKit::formRow(ui, tokens, "Min Volume", "snappy.adv.minVol", |ui, fm| {
                        if uiKit::dragF64(ui, tokens, fm, &mut cfg.minVol, 1e-14, 0.0..=1e-3, "", "m³", 15, "minVol") {
                            events.configChanged = true;
                        }
                    });
                    if uiKit::formRowF64(ui, tokens, "Min Face Weight", &mut cfg.minFaceWeight, 0.005, 0.0..=0.5, "", "snappy.adv.minFaceWeight") {
                        events.configChanged = true;
                    }
                    let coresTxt = format!("{} cores (shared with decomposeParDict)", mctx.nProcs);
                    uiKit::formRowReadonly(ui, tokens, "MPI Subdomains", &coresTxt, None, false);
                    uiKit::formRow(ui, tokens, "Decompose Method", "snappy.adv.decompMethod", |ui, fm| {
                        if let Some(method) = uiKit::enumDropdown(
                            ui,
                            tokens,
                            fm,
                            "snappyDecompMethodDd",
                            cfg.decompMethod,
                            &DecomposeMethod::ALL,
                            DecomposeMethod::label,
                            DropdownWidth::FitContent { maxW: fm.ctrlH * 9.0 },
                        ) {
                            cfg.decompMethod = method;
                            events.configChanged = true;
                        }
                    });
                });
            });
        }
    }
}

pub fn showExtrudeMeshDialog(
    ctx: &egui::Context,
    tokens: Tokens,
    open: &mut bool,
    cfg: &mut MeshSetupConfig,
    hasCaseDir: bool,
    solverRunning: bool,
    forceFront: bool,
) -> (bool, bool) {
    if !*open {
        return (false, false);
    }
    if cfg.extrude2DMode == Extrude2DMode::None {
        cfg.extrude2DMode = Extrude2DMode::Planar2D;
    }
    let mut configChanged = false;
    let mut runExtrude = false;
    let canRun = hasCaseDir && !solverRunning && cfg.extrude2DMode != Extrude2DMode::None;
    let disabledTip = if solverRunning {
        "Wait for the active job to finish"
    } else if !hasCaseDir {
        "Open or create an OpenFOAM case directory first"
    } else {
        "Select Planar 2D or Wedge Axisymmetric mode"
    };
    let screen = ctx.content_rect();
    let mut shellCfg = DialogShellConfig::modal(
        "ffExtrudeMeshDialog",
        "Extrude Mesh (2D / Wedge)",
        SvgIcon::PullExtrude,
    );
    shellCfg.mode = DialogMode::FloatingHud;
    shellCfg.collapsible = true;
    shellCfg.forceFront = forceFront;
    shellCfg.subtitle = Some("OpenFOAM extrudeMesh Utility · system/extrudeMeshDict");
    shellCfg.width = (screen.width() * 0.38).clamp(480.0, 600.0);
    shellCfg.maxBodyHeight = (screen.height() * 0.52).clamp(280.0, 480.0);
    shellCfg.primaryLabel = "Run extrudeMesh";
    shellCfg.primaryIcon = Some(SvgIcon::Play);
    shellCfg.primaryDisabled = !canRun;
    shellCfg.primaryDisabledReason = Some(disabledTip);
    shellCfg.cancelLabel = "Close";
    shellCfg.guideKey = Some("snappy.adv.extrudeMode");

    let selectableModes = [Extrude2DMode::Planar2D, Extrude2DMode::WedgeAxisymmetric];
    let outcome = DialogShell::show(ctx, tokens, &shellCfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);
        uiKit::card(ui, tokens, |ui| {
            uiKit::formGrid(ui, "extrudeUtilGrid", |ui| {
                uiKit::formRow(ui, tokens, "Extrude Mode", "snappy.adv.extrudeMode", |ui, fm| {
                    if let Some(em) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        "extrudeUtilModeDd",
                        cfg.extrude2DMode,
                        &selectableModes,
                        Extrude2DMode::label,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 11.0 },
                    ) {
                        cfg.extrude2DMode = em;
                        configChanged = true;
                    }
                });
                uiKit::formRow(ui, tokens, "Source Patch", "snappy.adv.extrudeSource", |ui, fm| {
                    if uiKit::textInput(ui, tokens, fm, &mut cfg.extrudeSourcePatch, fm.ctrlH * 8.0, "zMin").changed() {
                        configChanged = true;
                    }
                });
                uiKit::formRow(ui, tokens, "Exposed Patch", "snappy.adv.extrudeExposed", |ui, fm| {
                    if uiKit::textInput(ui, tokens, fm, &mut cfg.extrudeExposedPatch, fm.ctrlH * 8.0, "zMax").changed() {
                        configChanged = true;
                    }
                });
                match cfg.extrude2DMode {
                    Extrude2DMode::Planar2D => {
                        if uiKit::formRowF64(ui, tokens, "Extrude Thickness", &mut cfg.extrudeThicknessM, 0.001, 1e-6..=100.0, "m", "snappy.adv.extrudeThickness") {
                            configChanged = true;
                        }
                    }
                    Extrude2DMode::WedgeAxisymmetric => {
                        if uiKit::formRowF64(ui, tokens, "Wedge Angle", &mut cfg.extrudeWedgeAngleDeg, 0.5, 0.5..=45.0, "°", "snappy.adv.extrudeWedgeAngle") {
                            configChanged = true;
                        }
                        uiKit::formRow(ui, tokens, "Axis Point", "snappy.adv.extrudeAxisPt", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut cfg.extrudeAxisPt, 0.01, -10000.0..=10000.0, "m", 4) {
                                configChanged = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Axis Direction", "snappy.adv.extrudeAxisDir", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut cfg.extrudeAxisDir, 0.1, -1.0..=1.0, "", 3) {
                                configChanged = true;
                            }
                        });
                    }
                    Extrude2DMode::None => {}
                }
            });
            ui.add_space(m.gapY * 0.5);
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Info,
                "Post-Mesh 2D / Axisymmetric Utility",
                Some("Extrudes an existing 3D mesh patch into a 1-cell 2D empty or axisymmetric wedge mesh, then updates patch types in constant/polyMesh/boundary."),
            );
        });
    });
    match outcome {
        DialogOutcome::Apply => runExtrude = true,
        DialogOutcome::Cancel | DialogOutcome::Closed => *open = false,
        _ => {}
    }
    (configChanged, runExtrude)
}

fn showCfmeshTab(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    tab: MeshEditorTab,
    cfg: &mut MeshSetupConfig,
    mctx: &MeshPopupContext<'_>,
    events: &mut MeshPopupEvents,
) {
    let configured = cfg.cfConfigured && cfg.cfDomainMode != CfDomainMode::Unselected;
    match tab {
        MeshEditorTab::BaseGrid => {
            uiKit::card(ui, tokens, |ui| {
                uiKit::formGrid(ui, "cfDomainGrid", |ui| {
                    uiKit::formRow(ui, tokens, "Domain Mode", "cfmesh.sizing.domainMode", |ui, fm| {
                        if let Some(dm) = uiKit::enumDropdown(
                            ui,
                            tokens,
                            fm,
                            "cfDomainModeDd",
                            cfg.cfDomainMode,
                            &CfDomainMode::SELECTABLE,
                            CfDomainMode::label,
                            DropdownWidth::FitContent { maxW: fm.ctrlH * 12.0 },
                        ) {
                            cfg.cfDomainMode = dm;
                            events.autoCfSizing = true;
                            events.configChanged = true;
                        }
                        if cfg.cfDomainMode != CfDomainMode::Unselected
                            && uiKit::iconBtn(
                                ui,
                                tokens,
                                fm,
                                SvgIcon::RefreshCw,
                                false,
                                Some(tokens.accent),
                                "",
                            )
                            .clicked()
                        {
                            events.autoCfSizing = true;
                            events.configChanged = true;
                        }
                    });
                    uiKit::formRow(ui, tokens, "cfMesh Workflow", "cfmesh.sizing.workflow", |ui, fm| {
                        if let Some(wf) = uiKit::enumDropdown(
                            ui,
                            tokens,
                            fm,
                            "cfWorkflowDd",
                            cfg.cfWorkflow,
                            &CfMeshWorkflow::ALL,
                            CfMeshWorkflow::label,
                            DropdownWidth::FitContent { maxW: fm.ctrlH * 9.5 },
                        ) {
                            cfg.cfWorkflow = wf;
                            events.configChanged = true;
                        }
                    });
                    if cfg.cfDomainMode == CfDomainMode::ExternalBoundingBox {
                        uiKit::formRow(ui, tokens, "Boundary Offset", "cfmesh.sizing.bboxOffsets", |ui, fm| {
                            let mut neg = [
                                cfg.cfBoundingBoxOffsets[0],
                                cfg.cfBoundingBoxOffsets[2],
                                cfg.cfBoundingBoxOffsets[4],
                            ];
                            if uiKit::vectorInput(
                                ui,
                                tokens,
                                fm,
                                &mut neg,
                                &["-x", "-y", "-z"],
                                0.05,
                                0.0..=100_000.0,
                                "m",
                                Some(3),
                                &[],
                            ) {
                                cfg.cfBoundingBoxOffsets[0] = neg[0];
                                cfg.cfBoundingBoxOffsets[2] = neg[1];
                                cfg.cfBoundingBoxOffsets[4] = neg[2];
                                events.configChanged = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "", "", |ui, fm| {
                            let mut pos = [
                                cfg.cfBoundingBoxOffsets[1],
                                cfg.cfBoundingBoxOffsets[3],
                                cfg.cfBoundingBoxOffsets[5],
                            ];
                            if uiKit::vectorInput(
                                ui,
                                tokens,
                                fm,
                                &mut pos,
                                &["+x", "+y", "+z"],
                                0.05,
                                0.0..=100_000.0,
                                "m",
                                Some(3),
                                &[],
                            ) {
                                cfg.cfBoundingBoxOffsets[1] = pos[0];
                                cfg.cfBoundingBoxOffsets[3] = pos[1];
                                cfg.cfBoundingBoxOffsets[5] = pos[2];
                                events.configChanged = true;
                            }
                        });
                    }
                });

                ui.add_space(m.gapY * 0.5);
                uiKit::sectionHeader(ui, tokens, SvgIcon::GridMesh, "Global Cell Sizing");
                uiKit::withUnconfiguredPlaceholder(ui, !configured, |ui| {
                    uiKit::formGrid(ui, "cfSizingGrid", |ui| {
                        uiKit::formRow(ui, tokens, "Max Cell Size", "cfmesh.sizing.maxCellSize", |ui, fm| {
                            if uiKit::dragF64(ui, tokens, fm, &mut cfg.cfMaxCellSizeM, 0.002, 1e-5..=10.0, "max", "m", 5, "") {
                                if cfg.cfDomainMode == CfDomainMode::Unselected {
                                    cfg.cfDomainMode = CfDomainMode::InternalWatertight;
                                }
                                cfg.cfConfigured = true;
                                events.configChanged = true;
                            }
                            if !configured {
                                uiKit::chip(ui, tokens, fm, "Select Domain Mode", ChipTone::Muted);
                            }
                        });
                        uiKit::formRow(ui, tokens, "Boundary Cell Size", "cfmesh.sizing.boundaryCellSize", |ui, fm| {
                            if uiKit::dragF64(ui, tokens, fm, &mut cfg.cfBoundaryCellSizeM, 0.0005, 1e-5..=10.0, "bnd", "m", 5, "") {
                                if cfg.cfDomainMode == CfDomainMode::Unselected {
                                    cfg.cfDomainMode = CfDomainMode::InternalWatertight;
                                }
                                cfg.cfConfigured = true;
                                events.configChanged = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Boundary Ref. Thickness", "cfmesh.sizing.boundaryThickness", |ui, fm| {
                            if uiKit::dragF64(ui, tokens, fm, &mut cfg.cfBoundaryRefinementThicknessM, 0.001, 0.0..=100.0, "t", "m", 4, "") {
                                if cfg.cfDomainMode == CfDomainMode::Unselected {
                                    cfg.cfDomainMode = CfDomainMode::InternalWatertight;
                                }
                                cfg.cfConfigured = true;
                                events.configChanged = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Min Cell Size", "cfmesh.sizing.minCellSize", |ui, fm| {
                            if uiKit::dragF64(ui, tokens, fm, &mut cfg.cfMinCellSizeM, 0.0002, 0.0..=10.0, "min", "m", 5, "") {
                                if cfg.cfDomainMode == CfDomainMode::Unselected {
                                    cfg.cfDomainMode = CfDomainMode::InternalWatertight;
                                }
                                cfg.cfConfigured = true;
                                events.configChanged = true;
                            }
                        });
                    });
                });

                if configured
                    && (cfg.cfBoundaryCellSizeM > cfg.cfMaxCellSizeM
                        || (cfg.cfMinCellSizeM > 0.0 && cfg.cfMinCellSizeM > cfg.cfBoundaryCellSizeM))
                {
                    ui.add_space(m.gapY * 0.5);
                    uiKit::statusBanner(
                        ui,
                        tokens,
                        BannerKind::Warn,
                        "Cell Size Ordering Warning",
                        Some("Recommended: Min Cell Size ≤ Boundary Cell Size ≤ Max Cell Size."),
                    );
                }
                if configured
                    && cfg.cfMaxCellSizeM > 0.0
                    && cfg.cfBoundaryCellSizeM > 0.0
                    && cfg.cfBoundaryCellSizeM < cfg.cfMaxCellSizeM
                {
                    let ratio = cfg.cfMaxCellSizeM / cfg.cfBoundaryCellSizeM;
                    let log2r = ratio.log2();
                    let nearestExp = log2r.round().max(0.0) as i32;
                    let ceilExp = log2r.ceil().max(0.0) as i32;
                    let targetRatio = 2.0_f64.powi(nearestExp);
                    let relErr = ((ratio - targetRatio) / targetRatio).abs();
                    if relErr > 0.02 {
                        let snappedBnd = cfg.cfMaxCellSizeM / targetRatio;
                        let snappedStr = freeFOAMProtocol::formatOpenFoamScalar(snappedBnd);
                        let effRatio = 2.0_f64.powi(ceilExp);
                        let msg = format!(
                            "Ratio {ratio:.2}x forces octree level 2^{ceilExp} ({effRatio:.0}x jump). Recommended boundaryCellSize = {snappedStr} m (maxCellSize / 2^{nearestExp})."
                        );
                        ui.add_space(m.gapY * 0.5);
                        uiKit::statusBanner(
                            ui,
                            tokens,
                            BannerKind::Warn,
                            "Non-Power-of-2 Octree Ratio",
                            Some(&msg),
                        );
                        uiKit::row(ui, UiDensity::Form, |ui, fm| {
                            if uiKit::pillBtn(
                                ui,
                                tokens,
                                fm,
                                &format!("Snap Boundary Size to {snappedStr} m (2^{nearestExp})"),
                                Some(SvgIcon::RefreshCw),
                                Some(tokens.accent),
                                "",
                            )
                            .clicked()
                            {
                                cfg.cfBoundaryCellSizeM = snappedBnd;
                                if cfg.cfMinCellSizeM > snappedBnd {
                                    cfg.cfMinCellSizeM = snappedBnd;
                                }
                                events.configChanged = true;
                            }
                        });
                    }
                }
                if cfg.cfWorkflow == CfMeshWorkflow::Cartesian2DMesh {
                    ui.add_space(m.gapY * 0.5);
                    uiKit::statusBanner(
                        ui,
                        tokens,
                        BannerKind::Info,
                        "2D Quad Mesh (cartesian2DMesh)",
                        Some("Input CAD must be a single-layer extrusion aligned along Z with front/back patches typed as empty."),
                    );
                }
            });
        }
        MeshEditorTab::Refinements => {
            renderPatchRefinementsEditor(
                ui,
                tokens,
                cfg,
                mctx.namedGroups,
                &mut events.configChanged,
                &mut events.syncPatchesFromCad,
                &mut events.hoveredPatchName,
            );
            ui.add_space(m.gapY);
            let objCount = cfg.cfObjects.len();
            uiKit::splitRow(
                ui,
                UiDensity::Form,
                |ui, fm| {
                    uiKit::rowLabel(ui, tokens, fm, &format!("Object Refinements & Anisotropic Sources ({objCount})"), tokens.textPrimary, true, false, false);
                },
                |ui, fm| {
                    if uiKit::pillBtn(ui, tokens, fm, "+ Add Object", Some(SvgIcon::FilePlus), Some(tokens.accent), "").clicked() {
                        let idx = cfg.cfObjects.len() + 1;
                        cfg.cfObjects.push(CfObjectRefinementConfig {
                            name: format!("zone_{idx}"),
                            kind: CfObjectKind::Box,
                            cellSizeM: (cfg.cfMaxCellSizeM * 0.25).max(1e-4),
                            p0: [0.0, 0.0, 0.0],
                            p1: [0.5, 0.0, 0.0],
                            radius0: 0.1,
                            radius1: 0.1,
                            radius0Inner: 0.05,
                            radius1Inner: 0.05,
                            length: [0.2, 0.2, 0.2],
                            anisotropic: false,
                            scale: [1.0, 1.0, 0.3],
                            refinementThicknessM: 0.0,
                            planeNormal: [0.0, 0.0, 1.0],
                            planeScalingFactor: 0.5,
                            zoneRole: VolumeZoneRole::RefinementOnly,
                            visible: true,
                        });
                        events.configChanged = true;
                    }
                },
            );
            let mut removeObjIdx: Option<usize> = None;
            for (idx, obj) in cfg.cfObjects.iter_mut().enumerate() {
                ui.push_id(("cfObjItem", idx), |ui| {
                    uiKit::card(ui, tokens, |ui| {
                        uiKit::row(ui, UiDensity::Inline, |ui, fm| {
                            if uiKit::eyeToggle(ui, tokens, fm, obj.visible).clicked() {
                                obj.visible = !obj.visible;
                            }
                            if uiKit::textInput(ui, tokens, fm, &mut obj.name, fm.ctrlH * 4.8, "zoneName").changed() {
                                events.configChanged = true;
                            }
                            if let Some(k) = uiKit::enumDropdown(
                                ui,
                                tokens,
                                fm,
                                ("cfObjKind", idx),
                                obj.kind,
                                &CfObjectKind::ALL,
                                CfObjectKind::label,
                                DropdownWidth::FitContent { maxW: fm.ctrlH * 6.4 },
                            ) {
                                obj.kind = k;
                                if k == CfObjectKind::Plane {
                                    obj.anisotropic = true;
                                } else if !k.supportsAnisotropic() {
                                    obj.anisotropic = false;
                                }
                                events.configChanged = true;
                            }
                            if obj.kind == CfObjectKind::Box
                                && uiKit::toggleChip(ui, tokens, fm, "Anisotropic", obj.anisotropic, tokens.accent, "").clicked()
                            {
                                obj.anisotropic = !obj.anisotropic;
                                events.configChanged = true;
                            }
                            if !obj.anisotropic && obj.kind != CfObjectKind::Plane
                                && uiKit::dragF64(ui, tokens, fm, &mut obj.cellSizeM, 0.0005, 1e-5..=10.0, "h", "m", 4, "")
                            {
                                events.configChanged = true;
                            }
                            if uiKit::iconBtn(ui, tokens, fm, SvgIcon::Trash, false, Some(tokens.err), "").clicked() {
                                removeObjIdx = Some(idx);
                            }
                        });
                        uiKit::formGrid(ui, &format!("cfObjPts{idx}"), |ui| {
                            match obj.kind {
                                CfObjectKind::Box => {
                                    uiKit::formRow(ui, tokens, "Center", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p0, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Length (X/Y/Z)", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.length, 0.01, 1e-4..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                }
                                CfObjectKind::Plane => {
                                    uiKit::formRow(ui, tokens, "Origin", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p0, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Normal", "cfmesh.refinements.planeNormal", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.planeNormal, 0.05, -1.0..=1.0, "", 3) {
                                            events.configChanged = true;
                                        }
                                    });
                                    if uiKit::formRowF64(ui, tokens, "Scaling Distance", &mut obj.refinementThicknessM, 0.01, 1e-4..=1000.0, "m", "cfmesh.refinements.planeDist") {
                                        events.configChanged = true;
                                    }
                                    if uiKit::formRowF64(ui, tokens, "Scaling Factor", &mut obj.planeScalingFactor, 0.05, 0.05..=20.0, "", "cfmesh.refinements.planeFactor") {
                                        events.configChanged = true;
                                    }
                                }
                                CfObjectKind::Sphere => {
                                    uiKit::formRow(ui, tokens, "Center", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p0, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    if uiKit::formRowF64(ui, tokens, "Radius", &mut obj.radius0, 0.005, 1e-4..=1000.0, "m", "") {
                                        events.configChanged = true;
                                    }
                                }
                                CfObjectKind::Cone => {
                                    uiKit::formRow(ui, tokens, "Point 0", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p0, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Point 1", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p1, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Radius 0 / 1", "", |ui, fm| {
                                        if uiKit::dragF64(ui, tokens, fm, &mut obj.radius0, 0.005, 1e-4..=1000.0, "r0", "", 4, "") {
                                            events.configChanged = true;
                                        }
                                        if uiKit::dragF64(ui, tokens, fm, &mut obj.radius1, 0.005, 1e-4..=1000.0, "r1", "m", 4, "") {
                                            events.configChanged = true;
                                        }
                                    });
                                }
                                CfObjectKind::HollowCone => {
                                    uiKit::formRow(ui, tokens, "Point 0", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p0, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Point 1", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p1, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "P0 Inner / Outer", "", |ui, fm| {
                                        if uiKit::dragF64(ui, tokens, fm, &mut obj.radius0Inner, 0.005, 1e-4..=1000.0, "In", "", 4, "") {
                                            if obj.radius0 < obj.radius0Inner {
                                                obj.radius0 = obj.radius0Inner + 0.001;
                                            }
                                            events.configChanged = true;
                                        }
                                        if uiKit::dragF64(ui, tokens, fm, &mut obj.radius0, 0.005, 1e-4..=1000.0, "Out", "m", 4, "") {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "P1 Inner / Outer", "", |ui, fm| {
                                        if uiKit::dragF64(ui, tokens, fm, &mut obj.radius1Inner, 0.005, 1e-4..=1000.0, "In", "", 4, "") {
                                            if obj.radius1 < obj.radius1Inner {
                                                obj.radius1 = obj.radius1Inner + 0.001;
                                            }
                                            events.configChanged = true;
                                        }
                                        if uiKit::dragF64(ui, tokens, fm, &mut obj.radius1, 0.005, 1e-4..=1000.0, "Out", "m", 4, "") {
                                            events.configChanged = true;
                                        }
                                    });
                                }
                                CfObjectKind::Line => {
                                    uiKit::formRow(ui, tokens, "Point 0", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p0, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Point 1", "", |ui, fm| {
                                        if uiKit::vec3Input(ui, tokens, fm, &mut obj.p1, 0.01, -10000.0..=10000.0, "m", 4) {
                                            events.configChanged = true;
                                        }
                                    });
                                }
                            }
                            if obj.anisotropic && obj.kind == CfObjectKind::Box {
                                uiKit::formRow(ui, tokens, "Anisotropic Scale", "cfmesh.refinements.anisoScale", |ui, fm| {
                                    if uiKit::vec3Input(ui, tokens, fm, &mut obj.scale, 0.05, 0.01..=20.0, "", 2) {
                                        events.configChanged = true;
                                    }
                                });
                            }
                            if !obj.anisotropic && obj.kind != CfObjectKind::Plane {
                                if uiKit::formRowF64(ui, tokens, "Ref. Thickness", &mut obj.refinementThicknessM, 0.005, 0.0..=1000.0, "m", "cfmesh.refinements.objThickness") {
                                    events.configChanged = true;
                                }
                                if matches!(obj.kind, CfObjectKind::Box | CfObjectKind::Sphere | CfObjectKind::Cone | CfObjectKind::HollowCone) {
                                    uiKit::formRow(ui, tokens, "Zone Role", "cfmesh.refinements.zoneRole", |ui, fm| {
                                        let roles = [VolumeZoneRole::RefinementOnly, VolumeZoneRole::CellZone];
                                        if let Some(zr) = uiKit::enumDropdown(
                                            ui,
                                            tokens,
                                            fm,
                                            ("cfObjZoneRole", idx),
                                            obj.zoneRole,
                                            &roles,
                                            VolumeZoneRole::label,
                                            DropdownWidth::FitContent { maxW: fm.ctrlH * 9.5 },
                                        ) {
                                            obj.zoneRole = zr;
                                            events.configChanged = true;
                                        }
                                    });
                                }
                            }
                        });
                    });
                });
                ui.add_space(m.gapY * 0.5);
            }
            if let Some(rmIdx) = removeObjIdx {
                cfg.cfObjects.remove(rmIdx);
                events.configChanged = true;
            }

            ui.add_space(m.gapY * 0.5);
            let fileCount = cfg.cfFileRefinements.len();
            let fileBadgeTxt = format!("{fileCount} files");
            let fileHdr = SectionHeaderControl::Badge(
                &fileBadgeTxt,
                if fileCount == 0 { ChipTone::Muted } else { ChipTone::Accent },
            );
            uiKit::collapsibleSection(
                ui,
                tokens,
                "cfFileRefSec",
                SvgIcon::Layers,
                "Surface & Edge File Refinements",
                fileHdr,
                fileCount > 0,
                |ui| {
                    uiKit::splitRow(
                        ui,
                        UiDensity::Form,
                        |ui, fm| {
                            uiKit::rowLabel(ui, tokens, fm, "surfaceMeshRefinement (.stl) / edgeMeshRefinement (.eMesh)", tokens.textMuted, false, false, false);
                        },
                        |ui, fm| {
                            if uiKit::pillBtn(ui, tokens, fm, "+ Add File", Some(SvgIcon::FilePlus), Some(tokens.accent), "").clicked() {
                                let idx = cfg.cfFileRefinements.len() + 1;
                                cfg.cfFileRefinements.push(CfFileRefinementConfig {
                                    name: format!("file_ref_{idx}"),
                                    kind: CfFileRefinementKind::SurfaceMesh,
                                    filePath: "constant/triSurface/wakeZone.stl".to_string(),
                                    cellSizeM: (cfg.cfMaxCellSizeM * 0.25).max(1e-4),
                                    refinementThicknessM: 0.0,
                                });
                                events.configChanged = true;
                            }
                        },
                    );
                    let mut rmFileIdx: Option<usize> = None;
                    for (idx, fr) in cfg.cfFileRefinements.iter_mut().enumerate() {
                        ui.push_id(("cfFileRefItem", idx), |ui| {
                            ui.add_space(m.gapY * 0.4);
                            uiKit::row(ui, UiDensity::Form, |ui, fm| {
                                if uiKit::textInput(ui, tokens, fm, &mut fr.name, fm.ctrlH * 4.5, "refName").changed() {
                                    events.configChanged = true;
                                }
                                if let Some(fk) = uiKit::enumDropdown(
                                    ui,
                                    tokens,
                                    fm,
                                    ("cfFileKind", idx),
                                    fr.kind,
                                    &CfFileRefinementKind::ALL,
                                    CfFileRefinementKind::label,
                                    DropdownWidth::FitContent { maxW: fm.ctrlH * 6.0 },
                                ) {
                                    fr.kind = fk;
                                    events.configChanged = true;
                                }
                                if uiKit::dragF64(ui, tokens, fm, &mut fr.cellSizeM, 0.0005, 1e-5..=10.0, "h", "m", 4, "") {
                                    events.configChanged = true;
                                }
                                if uiKit::dragF64(ui, tokens, fm, &mut fr.refinementThicknessM, 0.005, 0.0..=100.0, "t", "m", 4, "") {
                                    events.configChanged = true;
                                }
                                if uiKit::iconBtn(ui, tokens, fm, SvgIcon::Trash, false, Some(tokens.err), "").clicked() {
                                    rmFileIdx = Some(idx);
                                }
                            });
                            uiKit::formGrid(ui, &format!("cfFileRefPath{idx}"), |ui| {
                                uiKit::formRow(ui, tokens, "File Path", "cfmesh.refinements.fileRef", |ui, fm| {
                                    if uiKit::textInput(ui, tokens, fm, &mut fr.filePath, fm.ctrlH * 15.0, "constant/triSurface/...").changed() {
                                        events.configChanged = true;
                                    }
                                });
                            });
                        });
                    }
                    if let Some(rm) = rmFileIdx {
                        cfg.cfFileRefinements.remove(rm);
                        events.configChanged = true;
                    }
                },
            );
        }
        MeshEditorTab::Layers => {
            if cfg.cfDoLayers && cfg.cfNLayers > 0 {
                let effBnd = if cfg.cfBoundaryCellSizeM > 0.0 {
                    cfg.cfBoundaryCellSizeM
                } else {
                    cfg.cfMaxCellSizeM
                };
                let effMin = if cfg.cfMinCellSizeM > 0.0 {
                    cfg.cfMinCellSizeM.min(effBnd)
                } else {
                    effBnd
                };
                let mut totalLayerH = 0.0f64;
                if cfg.cfFirstLayerThicknessM > 0.0 {
                    let r = cfg.cfThicknessRatio.max(1.0);
                    let mut h = cfg.cfFirstLayerThicknessM;
                    for _ in 0..cfg.cfNLayers {
                        totalLayerH += h;
                        h *= r;
                    }
                }
                if totalLayerH > effMin * 0.75 && effMin > 0.0 {
                    let msg = format!(
                        "Estimated layer stack ({:.4} m) exceeds 75% of min boundary cell ({:.4} m) — lower Max First Layer Height or raise Min Cell Size to avoid wavy/inverted layers.",
                        totalLayerH, effMin
                    );
                    uiKit::statusBanner(ui, tokens, BannerKind::Warn, "Layer thickness vs cell size risk", Some(&msg));
                    ui.add_space(m.gapY * 0.5);
                } else if cfg.cfMinCellSizeM > 0.0 && cfg.cfMinCellSizeM < effBnd * 0.55 {
                    let msg = format!(
                        "Min Cell Size ({:.4} m) is much smaller than Boundary Cell Size ({:.4} m) — automatic curvature refinement may create uneven octree jumps inside boundary layers.",
                        cfg.cfMinCellSizeM, effBnd
                    );
                    uiKit::statusBanner(ui, tokens, BannerKind::Warn, "Uneven octree transition risk", Some(&msg));
                    ui.add_space(m.gapY * 0.5);
                }
            }
            uiKit::card(ui, tokens, |ui| {
                uiKit::formGrid(ui, "cfLayersGrid", |ui| {
                    if uiKit::formRowCheckbox(ui, tokens, "Enable Boundary Layers", &mut cfg.cfDoLayers, "Generate viscous prism boundary layers on wall patches") {
                        events.configChanged = true;
                    }
                });
                ui.add_space(m.gapY * 0.5);
                ui.add_enabled_ui(cfg.cfDoLayers, |ui| {
                    uiKit::formGrid(ui, "cfLayersParamsGrid", |ui| {
                        let mut nsl = cfg.cfNLayers as usize;
                        if uiKit::formRowUsize(ui, tokens, "Global Layers", &mut nsl, 0..=50, "layers", "cfmesh.layers.globalLayers") {
                            cfg.cfNLayers = nsl as u32;
                            events.configChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Thickness Ratio", &mut cfg.cfThicknessRatio, 0.02, 1.0..=2.5, "", "cfmesh.layers.thicknessRatio") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Max First Layer Height", &mut cfg.cfFirstLayerThicknessM, 0.0001, 0.0..=1.0, "m", "cfmesh.layers.firstHeight") {
                            events.configChanged = true;
                        }
                        if uiKit::formRowCheckbox(ui, tokens, "Allow Discontinuity", &mut cfg.cfAllowDiscontinuity, "Stop boundary layers from spreading across sharp corners") {
                            events.configChanged = true;
                        }
                    });
                });
            });
            ui.add_space(m.gapY);
            let optEnabled = cfg.cfDoLayers && cfg.cfOptimiseLayer;
            if uiKit::collapsibleSection(
                ui,
                tokens,
                "cfOptLayers",
                SvgIcon::Layers,
                "Layer Optimisation Controls",
                SectionHeaderControl::Toggle(&mut cfg.cfOptimiseLayer),
                false,
                |ui| {
                    ui.add_enabled_ui(optEnabled, |ui| {
                        uiKit::formGrid(ui, "cfOptLayersGrid", |ui| {
                            if uiKit::formRowCheckbox(ui, tokens, "Untangle Layers", &mut cfg.cfUntangleLayers, "Automatically repair inverted boundary layer cells") {
                                events.configChanged = true;
                            }
                            let mut nsn = cfg.cfOptSmoothNormals as usize;
                            if uiKit::formRowUsize(ui, tokens, "Smooth Normals", &mut nsn, 0..=50, "", "cfmesh.layers.optSmoothNormals") {
                                cfg.cfOptSmoothNormals = nsn as u32;
                                events.configChanged = true;
                            }
                            let mut mni = cfg.cfOptMaxIterations as usize;
                            if uiKit::formRowUsize(ui, tokens, "Max Iterations", &mut mni, 1..=50, "", "cfmesh.layers.optMaxIterations") {
                                cfg.cfOptMaxIterations = mni as u32;
                                events.configChanged = true;
                            }
                            if uiKit::formRowF64(ui, tokens, "Feature Size Factor", &mut cfg.cfOptFeatureSizeFactor, 0.05, 0.0..=1.0, "", "cfmesh.layers.optFeatureSizeFactor") {
                                events.configChanged = true;
                            }
                            if uiKit::formRowCheckbox(ui, tokens, "Recalculate Normals", &mut cfg.cfOptRecalcNormals, "Recompute patch normals between optimisation passes") {
                                events.configChanged = true;
                            }
                            if uiKit::formRowF64(ui, tokens, "Rel Thickness Tol", &mut cfg.cfOptRelThicknessTol, 0.02, 0.0..=1.0, "", "cfmesh.layers.optRelThicknessTol") {
                                events.configChanged = true;
                            }
                        });
                    });
                },
            ) {
                events.configChanged = true;
            }
            let layeredPatches = cfg.patchRefinements.iter().filter(|p| p.layersEnabled).count();
            if layeredPatches > 0 {
                ui.add_space(m.gapY);
                let plBadge = format!("{layeredPatches} patches");
                uiKit::collapsibleSection(
                    ui,
                    tokens,
                    "cfPatchLayerOv",
                    SvgIcon::Layers,
                    "Per-Patch Layer Overrides (y+)",
                    SectionHeaderControl::Badge(&plBadge, ChipTone::Accent),
                    false,
                    |ui| {
                        ui.add_enabled_ui(cfg.cfDoLayers, |ui| {
                            for (idx, pr) in cfg.patchRefinements.iter_mut().enumerate() {
                                if !pr.layersEnabled {
                                    continue;
                                }
                                ui.push_id(("cfPatchLayerOvRow", idx), |ui| {
                                    uiKit::row(ui, UiDensity::Form, |ui, fm| {
                                        uiKit::monoChip(ui, tokens, fm, &pr.patchName);
                                        if uiKit::dragF64(ui, tokens, fm, &mut pr.cfLayerRatioOverride, 0.02, 0.0..=2.5, "r", "", 3, "") {
                                            events.configChanged = true;
                                        }
                                        if uiKit::dragF64(ui, tokens, fm, &mut pr.cfFirstLayerOverrideM, 0.0001, 0.0..=1.0, "h1", "m", 5, "") {
                                            events.configChanged = true;
                                        }
                                    });
                                });
                            }
                        });
                    },
                );
            }
        }
        MeshEditorTab::Advanced => {
            uiKit::collapsibleSection(ui, tokens, "cfAdvFeatTopo", SvgIcon::Wrench, "Feature Extraction & Topology Controls", SectionHeaderControl::None, true, |ui| {
                uiKit::formGrid(ui, "cfAdvFeatGrid", |ui| {
                    if uiKit::formRowCheckbox(ui, tokens, "Extract Features (.fms)", &mut cfg.cfExtractFeatures, "Run surfaceFeatureEdges before meshing") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowCheckbox(ui, tokens, "Keep Intersecting Cells", &mut cfg.cfKeepCellsIntersectingBoundary, "Retain cells intersecting thin gaps and narrow passages") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowCheckbox(ui, tokens, "Check For Glued Mesh", &mut cfg.cfCheckForGluedMesh, "Prevent mesh bridging across tight opposing surfaces") {
                        events.configChanged = true;
                    }
                    if uiKit::formRowCheckbox(ui, tokens, "Improve Mesh Quality", &mut cfg.cfImproveQuality, "Run post-mesh quality smoothing pass") {
                        events.configChanged = true;
                    }
                });
                if cfg.cfKeepCellsIntersectingBoundary {
                    ui.add_space(m.gapY * 0.35);
                    uiKit::statusBanner(
                        ui,
                        tokens,
                        BannerKind::Warn,
                        "keepCellsIntersectingBoundary 1 Risk",
                        Some("Retaining cells intersecting outer boundaries can leave sliver/concave cells that fail checkMesh -allGeometry -allTopology and cause pressure oscillations."),
                    );
                }
                ui.add_space(m.gapY * 0.35);
                ui.add_enabled_ui(cfg.cfExtractFeatures, |ui| {
                    uiKit::formGrid(ui, "cfAdvAngleGrid", |ui| {
                        if uiKit::formRowF64(ui, tokens, "Feature Angle", &mut cfg.cfFeatureAngleDeg, 0.5, 0.0..=180.0, "°", "cfmesh.adv.featureAngle") {
                            events.configChanged = true;
                        }
                    });
                });
                ui.add_space(m.gapY * 0.35);
                uiKit::formGrid(ui, "cfAdvWorkflowGrid", |ui| {
                    uiKit::formRow(ui, tokens, "Stop After Stage", "cfmesh.adv.stopAfter", |ui, fm| {
                        if let Some(st) = uiKit::enumDropdown(
                            ui,
                            tokens,
                            fm,
                            "cfStopAfterDd",
                            cfg.cfStopAfter,
                            &CfStopAfterStage::ALL,
                            CfStopAfterStage::label,
                            DropdownWidth::FitContent { maxW: fm.ctrlH * 10.5 },
                        ) {
                            cfg.cfStopAfter = st;
                            events.configChanged = true;
                        }
                    });
                });
            });
            ui.add_space(m.gapY);
            let renEnabled = cfg.cfRenameBoundary;
            if uiKit::collapsibleSection(
                ui,
                tokens,
                "cfAdvRenPar",
                SvgIcon::Tag,
                "Boundary Renaming & OpenMP",
                SectionHeaderControl::Toggle(&mut cfg.cfRenameBoundary),
                false,
                |ui| {
                ui.add_enabled_ui(renEnabled, |ui| {
                    uiKit::formGrid(ui, "cfAdvRenGrid", |ui| {
                        uiKit::formRow(ui, tokens, "Default Boundary Name", "cfmesh.adv.renameBoundary", |ui, fm| {
                            if uiKit::textInput(ui, tokens, fm, &mut cfg.cfDefaultBoundaryName, fm.ctrlH * 8.0, "fixedWalls").changed() {
                                events.configChanged = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Default Boundary Type", "cfmesh.adv.renameBoundary", |ui, fm| {
                            let btypes = ["wall", "patch", "symmetryPlane", "empty"];
                            let cur = cfg.cfDefaultBoundaryType.clone();
                            if let Some(bt) = uiKit::strDropdown(ui, tokens, fm, "cfDefBtypeDd", &cur, &btypes, DropdownWidth::FitContent { maxW: fm.ctrlH * 7.5 }) {
                                cfg.cfDefaultBoundaryType = bt.to_string();
                                events.configChanged = true;
                            }
                        });
                    });
                });
                ui.add_space(m.gapY * 0.35);
                uiKit::formGrid(ui, "cfAdvParGrid", |ui| {
                    let threadsTxt = format!("{} threads (OMP_NUM_THREADS, shared with MPI)", mctx.nProcs);
                    uiKit::formRowReadonly(ui, tokens, "Parallel Threads", &threadsTxt, None, false);
                });
            }) {
                events.configChanged = true;
            }
        }
    }
}
