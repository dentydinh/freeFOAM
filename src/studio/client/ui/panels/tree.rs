use crate::ui::inspector::InspectorTarget;
use crate::ui::meshPopup::MeshEditorTab;
use crate::ui::svgIcons::{SvgIcon, paintSvg};
use crate::ui::theme::{Tokens, withAlpha};
use crate::ui::uiKit::{self, ChipTone, DropdownWidth, UiDensity, UiMetrics};
use egui::{
    Color32, CornerRadius, Id, Order, Rect, Sense, Stroke, Ui, pos2,
    scroll_area::ScrollBarVisibility, vec2,
};
use freeFOAMProtocol::{
    ColorPaletteRegistry, ConstraintOrigin,
    PhysicsSchemaRegistry, SolverConstraintEngine, ValidationIssue, ValidationSeverity,
};
use freeFOAMProtocol::rpc::{CfDomainMode, FlowDomainMode, VolumeZoneRole};
use freeFOAMProtocol::{
    BodyRecord, DecomposeMethod, FieldBcConfig, HistoryOp, InitMethod,
    MeshObjectState,
    MeshSetupConfig, MesherKind, NamedPatchGroup, OpenFoamCapabilities, PatchInfo,
    PhysicsSetupState,
};
use std::collections::{BTreeMap, BTreeSet};

pub struct TreeState {
    pub geomOpen: bool,
    pub namedPatchesOpen: bool,
    pub meshOpen: bool,
    pub meshRefinementsOpen: bool,
    pub meshLayersOpen: bool,
    pub meshPatchesOpen: bool,
    pub physicsOpen: bool,
    pub fluidOpen: bool,
    pub solveCtrlOpen: bool,
    pub solveControlSubOpen: bool,
    pub solveResidualSubOpen: bool,
    pub solveSchemesSubOpen: bool,
    pub solveSolutionSubOpen: bool,
    pub solveParallelSubOpen: bool,
    pub runOpen: bool,
    pub postOpen: bool,
    pub postFoSubOpen: bool,
    pub treeScrollY: f32,
    pub treeContentH: f32,
    pub histScrollY: f32,
    pub histContentH: f32,
    pub selectedBodies: BTreeSet<u32>,
    pub bodyAnchor: Option<u32>,
    pub selectedGroups: BTreeSet<u32>,
    pub groupAnchor: Option<u32>,
    pub selectedMeshPatches: BTreeSet<u32>,
    pub meshPatchAnchor: Option<u32>,
}

impl Default for TreeState {
    fn default() -> Self {
        Self {
            geomOpen: false,
            namedPatchesOpen: false,
            meshOpen: false,
            meshRefinementsOpen: false,
            meshLayersOpen: false,
            meshPatchesOpen: false,
            physicsOpen: false,
            fluidOpen: false,
            solveCtrlOpen: false,
            solveControlSubOpen: true,
            solveResidualSubOpen: false,
            solveSchemesSubOpen: false,
            solveSolutionSubOpen: false,
            solveParallelSubOpen: false,
            runOpen: false,
            postOpen: false,
            postFoSubOpen: true,
            treeScrollY: 0.0,
            treeContentH: 0.0,
            histScrollY: 0.0,
            histContentH: 0.0,
            selectedBodies: BTreeSet::new(),
            bodyAnchor: None,
            selectedGroups: BTreeSet::new(),
            groupAnchor: None,
            selectedMeshPatches: BTreeSet::new(),
            meshPatchAnchor: None,
        }
    }
}

pub enum HistoryAction {
    ToggleSuppress(u32),
    RollbackTo(usize),
    Delete(u32),
    ToggleGroupExpand(u32),
}

pub enum TreeGroupAction {
    Select(u32),
    Inspect(u32),
    SelectMany(Vec<u32>),
    Rename(u32),
    AddSelected(u32),
    RemoveSelected(u32),
    SetRoleMany(Vec<u32>, String),
    MergeInto { sourceId: u32, targetId: u32 },
    MergeManyInto { sourceIds: Vec<u32>, targetId: u32 },
    RequestMergeIntoNew(Vec<u32>),
    Delete(u32),
    DeleteMany(Vec<u32>),
    ToggleVisible(u32),
    SetVisibleMany(Vec<u32>, bool),
    ToggleSuppress(u32),
    SetSuppressMany(Vec<u32>, bool),
}

pub struct MeshTreeContext {
    pub hasCaseDir: bool,
    pub locationInsideCad: Option<bool>,
    pub hasBlockMeshPoly: bool,
    pub blockMeshOutdated: bool,
    pub meshLoadPending: bool,
    pub hasPolyMesh: bool,
    pub meshStaleVsCad: bool,
    pub meshDiskOutdated: bool,
    pub decompStale: bool,
    pub hasProcessorDirs: bool,
    pub hasPrevCadCache: bool,
    pub prevCadName: String,
}

#[derive(Default)]
pub struct TreeEvents {
    pub selectedFace: Option<u32>,
    pub selectedBodyClick: Option<(u32, bool, bool)>,
    pub setBodiesVisibleMany: Option<(Vec<u32>, bool)>,
    pub setBodiesSuppressedMany: Option<(Vec<u32>, bool)>,
    pub deleteBodiesMany: Option<Vec<u32>>,
    pub selectedGroup: Option<u32>,
    pub selectedGroupClick: Option<(u32, bool, bool)>,
    pub selectedMeshPatch: Option<u32>,
    pub selectedMeshPatchClick: Option<(u32, bool, bool)>,
    pub groupAction: Option<TreeGroupAction>,
    pub selectUnassigned: bool,
    pub quickCreateWallFromUnassigned: bool,
    pub importCadFile: bool,
    pub showAllGeometry: bool,
    pub hideAllGeometry: bool,
    pub rematchFromPrevCad: bool,
    pub exportNamedPatchesStl: bool,
    pub toggleSkinMesh: bool,
    pub loadSkinMesh: bool,
    pub cleanPolyMesh: bool,
    pub cleanPolyMeshWithProcs: bool,
    pub cleanTimeDirs: bool,
    pub cleanPostProcessing: bool,
    pub toggleMeshPatchVisible: Option<u32>,
    pub openMeshEditorTab: Option<MeshEditorTab>,
    pub meshConfigChanged: bool,
    pub deltaHChanged: bool,
    pub domainModeChanged: bool,
    pub autoLocationInMesh: bool,
    pub pickLocationInMesh: bool,
    pub autoCfMeshSizing: bool,
    pub generateMesh: bool,
    pub checkMesh: bool,
    pub renumberMesh: bool,
    pub inspectMeshQuality: Option<(&'static str, f64)>,
    pub openCopyBcPopupForPatch: Option<String>,
    pub batchChangeMeshPatchBcKind: Option<(Vec<u32>, crate::ui::dialogs::bcPopup::BcBoundaryKind)>,
    pub hoverBlockMeshRow: bool,
    pub hoverLocationRow: bool,
    pub openInspectorTarget: Option<InspectorTarget>,
    pub openBcPopupPatch: Option<String>,
    pub openCalculators: bool,
    pub paletteChanged: bool,
    pub dirtyMask: crate::app::CaseDirtyMask,
    pub materialChanged: bool,
    pub runInit: bool,
    pub exportCase: bool,
    pub runSolver: bool,
    pub gracefulStopSolver: bool,
    pub stopSolver: bool,
    pub reconstructPar: bool,
    pub runPostProcess: bool,
    pub openFoId: Option<String>,
    pub openResiduals: bool,
    pub openParaview: bool,
    pub deleteBodyId: Option<u32>,
    pub renameBodyId: Option<u32>,
    pub historyAction: Option<HistoryAction>,
    pub solidifySketch: bool,
    pub projectImprintSketch: bool,
    pub clearSketchCurves: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn showFloatingTree(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    projectName: &str,
    bodies: &mut [BodyRecord],
    patches: &mut [PatchInfo],
    groups: &mut [NamedPatchGroup],
    unassignedCount: usize,
    selectedFace: u32,
    selectedGroup: Option<u32>,
    hoveredFaces: &mut BTreeSet<u32>,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    palettes: &ColorPaletteRegistry,
    validationIssues: &[ValidationIssue],
    history: &[HistoryOp],
    rollbackIndex: usize,
    mut meshObject: Option<&mut MeshObjectState>,
    meshSetup: &mut MeshSetupConfig,
    meshCtx: &MeshTreeContext,
    showSkinMesh: bool,
    solverRunning: bool,
    selectedMeshPatch: Option<u32>,
    ofCapabilities: &OpenFoamCapabilities,
    sketchCurveCount: usize,
    treeState: &mut TreeState,
) -> TreeEvents {
    let hasViewportSelection = selectedFace != 0;
    let mut events = TreeEvents::default();

    let x = uiKit::uiUnit(12.0);
    let pad = (viewportRect.height() * 0.012).clamp(1.5 * x, 3.5 * x);
    let leftX = viewportRect.left() + (viewportRect.width() * 0.012).clamp(3.0 * x, 5.0 * x);
    let sbX = viewportRect.left() + 0.75 * x;
    let topY = viewportRect.top() + pad;
    let totalH = (viewportRect.height() - pad * 2.0).max(viewportRect.height() * 0.5);

    let splitGap = (pad * 1.2).max(2.0 * x);
    let treeH = (totalH * (4.0 / 6.0) - splitGap * 0.5).max(totalH * 0.4);
    let histTopY = topY + treeH + splitGap;
    let histH = (totalH - treeH - splitGap).max(totalH * 0.25);

    let availW = (viewportRect.width() - (leftX - viewportRect.left()) * 2.0).max(50.0 * x);
    let treeMaxW = (viewportRect.width() * 0.45).clamp((availW * 0.45).min(availW), availW);
    let histMaxW = (viewportRect.width() * 0.36).clamp((availW * 0.36).min(treeMaxW), treeMaxW);
    let ddMaxW = (treeMaxW * 0.42).clamp(35.0 * x, 60.0 * x);

    let interactH = uiKit::UiMetrics::forCtx(ctx, uiKit::UiDensity::Inline).ctrlH;
    let histHdrH = (interactH + 1.5 * x).max(6.0 * x);

    drawLeftScrollbar(
        ctx,
        "ff_tree_left_sb",
        sbX,
        topY,
        treeH,
        treeState.treeContentH,
        &mut treeState.treeScrollY,
        tokens,
    );
    drawLeftScrollbar(
        ctx,
        "ff_hist_left_sb",
        sbX,
        histTopY + histHdrH,
        (histH - histHdrH).max(interactH * 2.0),
        treeState.histContentH,
        &mut treeState.histScrollY,
        tokens,
    );

    egui::Area::new(Id::unique("ff_floating_model_tree"))
        .order(Order::Middle)
        .fixed_pos(pos2(leftX, topY))
        .default_height(treeH)
        .show(ctx, |ui| {
            ui.set_max_width(treeMaxW);
            ui.set_min_height(treeH);
            ui.set_max_height(treeH);

            let out = egui::ScrollArea::vertical()
                .id_salt("ff_tree_scroll_area")
                .max_height(treeH)
                .min_scrolled_height(treeH)
                .auto_shrink([true, false])
                .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                .vertical_scroll_offset(treeState.treeScrollY)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let mRef = UiMetrics::forUi(ui, UiDensity::Inline);
                    let secGap = (mRef.rowH * 0.4).round();

                    let hasGeom = !bodies.is_empty() || !patches.is_empty() || sketchCurveCount > 0;
                    let geomTitle = if hasGeom && !projectName.trim().is_empty() {
                        projectName
                    } else {
                        "Geometry"
                    };
                    let bodyCount = bodies.len();
                    let geomBadge = format!(
                        "{bodyCount} {} · {} named",
                        if bodyCount == 1 { "body" } else { "bodies" },
                        groups.len()
                    );

                    let geomAccent = crate::ui::theme::WorkspaceTab::Geometry.accent(tokens.dark);
                    let mut collapseAllRequested = false;
                    if sectionHeaderRowWithMenu(
                        ui,
                        tokens,
                        &mut treeState.geomOpen,
                        SvgIcon::Box,
                        geomAccent,
                        geomTitle,
                        Some(&geomBadge),
                        None,
                        |ui, cm| {
                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                uiKit::rowLabel(ui, tokens, rm, "GEOMETRY", geomAccent, true, false, false);
                                uiKit::chip(ui, tokens, rm, &geomBadge, ChipTone::Muted);
                            });
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::FolderOpen),
                                    ..uiKit::MenuItem::new("Import / Overwrite CAD...")
                                },
                            ) {
                                events.importCadFile = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Download),
                                    enabled: hasGeom,
                                    ..uiKit::MenuItem::new("Export Named Patches STL")
                                },
                            ) {
                                events.exportNamedPatchesStl = true;
                            }
                            if hasGeom && meshCtx.hasPrevCadCache {
                                let rematchLbl = if meshCtx.prevCadName.is_empty() {
                                    "Rematch from Previous CAD".to_string()
                                } else {
                                    format!("Rematch from '{}'", meshCtx.prevCadName)
                                };
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Tag),
                                        ..uiKit::MenuItem::new(&rematchLbl)
                                    },
                                ) {
                                    events.rematchFromPrevCad = true;
                                }
                            }
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Eye),
                                    enabled: hasGeom,
                                    ..uiKit::MenuItem::new("Show All Bodies & Patches")
                                },
                            ) {
                                events.showAllGeometry = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::EyeOff),
                                    enabled: hasGeom,
                                    ..uiKit::MenuItem::new("Hide All Geometry")
                                },
                            ) {
                                events.hideAllGeometry = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Layers),
                                    ..uiKit::MenuItem::new("Collapse All Sections")
                                },
                            ) {
                                collapseAllRequested = true;
                            }
                        },
                    ) {
                        if !hasGeom {
                            treeLeafRow(ui, tokens, &[], true, tokens.textMuted, |ui, m| {
                                uiKit::rowLabel(
                                    ui,
                                    tokens,
                                    m,
                                    "No geometry loaded — File -> Import CAD",
                                    tokens.textMuted,
                                    false,
                                    false,
                                    false,
                                );
                            });
                        } else {
                            let hasNamed = !groups.is_empty();
                            let hasUnassigned = unassignedCount > 0;
                            let hasSketchCurves = sketchCurveCount > 0;
                            let mut isolateBodyId: Option<u32> = None;

                            let bLen = bodies.len();
                            let multiBodyIds: Vec<u32> = treeState.selectedBodies.iter().copied().collect();
                            for (bIdx, body) in bodies.iter_mut().enumerate() {
                                let isLastRow = !hasSketchCurves
                                    && !hasNamed
                                    && !hasUnassigned
                                    && (bIdx + 1 == bLen);
                                let bid = body.bodyId;
                                let isBodySel = treeState.selectedBodies.contains(&bid);
                                let bFaces = patches.iter().filter(|p| p.bodyId == bid).count();
                                let bTris: usize = patches
                                    .iter()
                                    .filter(|p| p.bodyId == bid)
                                    .map(|p| p.triCount)
                                    .sum();
                                let bodyLabel = std::path::Path::new(&body.name)
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(&body.name);
                                let isSurface = bodyLabel.starts_with("Surface")
                                    || bodyLabel.starts_with("SketchSolidify")
                                    || bFaces == 1;
                                let bodyStats = if bFaces == 1 {
                                    format!("1 face · {bTris} tris")
                                } else {
                                    format!("{bFaces} faces · {bTris} tris")
                                };

                                let bRes = solidBodyRow(
                                    ui,
                                    tokens,
                                    bid,
                                    bodyLabel,
                                    &bodyStats,
                                    isSurface,
                                    body.visible,
                                    body.suppressed,
                                    isBodySel,
                                    isLastRow,
                                    &multiBodyIds,
                                );
                                if bRes.clicked {
                                    let (ctrl, shift) = ui.input(|i| {
                                        (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift)
                                    });
                                    events.selectedBodyClick = Some((bid, ctrl, shift));
                                }
                                if bRes.rightClickedUnselected {
                                    events.selectedBodyClick = Some((bid, false, false));
                                }
                                if bRes.eyeToggled {
                                    body.visible = !body.visible;
                                    events.paletteChanged = true;
                                }
                                if bRes.supToggled {
                                    body.suppressed = !body.suppressed;
                                    events.paletteChanged = true;
                                }
                                if let Some((ids, vis)) = bRes.setVisMany {
                                    events.setBodiesVisibleMany = Some((ids, vis));
                                }
                                if let Some((ids, sup)) = bRes.setSupMany {
                                    events.setBodiesSuppressedMany = Some((ids, sup));
                                }
                                if bRes.isolateClicked {
                                    isolateBodyId = Some(bid);
                                }
                                if bRes.renameClicked {
                                    events.renameBodyId = Some(bid);
                                }
                                if bRes.deleteClicked {
                                    events.deleteBodyId = Some(bid);
                                }
                                if let Some(ids) = bRes.deleteMany {
                                    events.deleteBodiesMany = Some(ids);
                                }
                            }
                            if let Some(isoBid) = isolateBodyId {
                                for b in bodies.iter_mut() {
                                    b.visible = b.bodyId == isoBid;
                                }
                                events.paletteChanged = true;
                            }
                            if hasSketchCurves {
                                let (solidifyClicked, projectClicked, clearClicked) = sketchCurvesRow(
                                    ui,
                                    tokens,
                                    sketchCurveCount,
                                    !hasNamed && !hasUnassigned,
                                );
                                if solidifyClicked {
                                    events.solidifySketch = true;
                                }
                                if projectClicked {
                                    events.projectImprintSketch = true;
                                }
                                if clearClicked {
                                    events.clearSketchCurves = true;
                                }
                            }

                            let mut selectAllNamed = false;
                            let mut setAllNamedVis: Option<bool> = None;
                            if hasNamed
                                && subBranchRowWithMenu(
                                    ui,
                                    tokens,
                                    &mut treeState.namedPatchesOpen,
                                    !hasUnassigned,
                                    SvgIcon::Tag,
                                    crate::ui::theme::WorkspaceTab::Geometry.accent(tokens.dark),
                                    &format!("Named Patches ({})", groups.len()),
                                    None,
                                    |ui, cm| {
                                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                            uiKit::rowLabel(ui, tokens, rm, "NAMED PATCHES", geomAccent, true, false, false);
                                            uiKit::chip(ui, tokens, rm, &format!("{} groups", groups.len()), ChipTone::Muted);
                                        });
                                        ui.separator();
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::Eye),
                                                ..uiKit::MenuItem::new("Show All Named Patches")
                                            },
                                        ) {
                                            setAllNamedVis = Some(true);
                                        }
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::EyeOff),
                                                ..uiKit::MenuItem::new("Hide All Named Patches")
                                            },
                                        ) {
                                            setAllNamedVis = Some(false);
                                        }
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::BoxSelect),
                                                ..uiKit::MenuItem::new("Select All Named Patches")
                                            },
                                        ) {
                                            selectAllNamed = true;
                                        }
                                        if meshCtx.hasPrevCadCache {
                                            ui.separator();
                                            let rematchLbl = if meshCtx.prevCadName.is_empty() {
                                                "Rematch from Previous CAD".to_string()
                                            } else {
                                                format!("Rematch from '{}'", meshCtx.prevCadName)
                                            };
                                            if uiKit::menuItem(
                                                ui,
                                                tokens,
                                                cm,
                                                uiKit::MenuItem {
                                                    icon: Some(SvgIcon::Tag),
                                                    ..uiKit::MenuItem::new(&rematchLbl)
                                                },
                                            ) {
                                                events.rematchFromPrevCad = true;
                                            }
                                        }
                                    },
                                )
                            {
                                let groupTargets: Vec<(u32, String)> =
                                    groups.iter().map(|g| (g.id, g.name.clone())).collect();
                                let groupMeta: Vec<(u32, String, usize, f64)> = groups
                                    .iter()
                                    .map(|g| {
                                        let a: f64 = patches
                                            .iter()
                                            .filter(|p| g.faceIds.contains(&p.faceId))
                                            .map(|p| p.areaM2)
                                            .sum();
                                        (g.id, g.roleId.clone(), g.faceIds.len(), a)
                                    })
                                    .collect();
                                let multiSelIds: Vec<u32> = treeState.selectedGroups.iter().copied().collect();
                                let gTotal = groups.len();
                                for (pos, g) in groups.iter_mut().enumerate() {
                                    let isLast = pos + 1 == gTotal;
                                    let isSel = selectedGroup == Some(g.id)
                                        || treeState.selectedGroups.contains(&g.id);
                                    let rawArea: f64 = patches
                                        .iter()
                                        .filter(|p| g.faceIds.contains(&p.faceId))
                                        .map(|p| p.areaM2)
                                        .sum();
                                    let roleLbl = schema
                                        .role(&g.roleId)
                                        .map(|r| r.label.clone())
                                        .unwrap_or_else(|| g.roleId.clone());

                                    let gRes = namedGroupRow(
                                        ui,
                                        tokens,
                                        g,
                                        palettes,
                                        schema,
                                        rawArea,
                                        &roleLbl,
                                        isSel,
                                        hasUnassigned,
                                        isLast,
                                        hasViewportSelection,
                                        &groupTargets,
                                        &groupMeta,
                                        &multiSelIds,
                                    );
                                    if gRes.colorChanged {
                                        events.paletteChanged = true;
                                    }
                                    if gRes.hovered {
                                        for &fid in &g.faceIds {
                                            hoveredFaces.insert(fid);
                                        }
                                    }
                                    if gRes.clicked {
                                        let (ctrl, shift) = ui.input(|i| {
                                            (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift)
                                        });
                                        events.selectedGroupClick = Some((g.id, ctrl, shift));
                                    }
                                    if gRes.rightClickedUnselected {
                                        events.selectedGroupClick = Some((g.id, false, false));
                                    }
                                    if let Some(act) = gRes.action {
                                        if matches!(
                                            act,
                                            TreeGroupAction::ToggleVisible(_)
                                                | TreeGroupAction::SetVisibleMany(_, _)
                                                | TreeGroupAction::ToggleSuppress(_)
                                                | TreeGroupAction::SetSuppressMany(_, _)
                                        ) {
                                            events.paletteChanged = true;
                                        }
                                        events.groupAction = Some(act);
                                    }
                                }
                            }
                            if let Some(vis) = setAllNamedVis {
                                let allIds: Vec<u32> = groups.iter().map(|g| g.id).collect();
                                events.groupAction = Some(TreeGroupAction::SetVisibleMany(allIds, vis));
                                events.paletteChanged = true;
                            }
                            if selectAllNamed {
                                treeState.namedPatchesOpen = true;
                                treeState.selectedGroups.clear();
                                for g in groups.iter() {
                                    treeState.selectedGroups.insert(g.id);
                                }
                                if let Some(first) = groups.first() {
                                    treeState.groupAnchor = Some(first.id);
                                }
                            }

                            if hasUnassigned {
                                let unResp = ui.scope(|ui| {
                                    treeLeafRow(ui, tokens, &[], true, tokens.warn, |ui, m| {
                                        let lbl = uiKit::rowLabel(
                                            ui,
                                            tokens,
                                            m,
                                            &format!("Unassigned ({unassignedCount} faces)"),
                                            tokens.warn,
                                            false,
                                            false,
                                            true,
                                        );
                                        if lbl.clicked() {
                                            events.selectUnassigned = true;
                                        }
                                    });
                                }).response;
                                uiKit::contextMenu(&unResp, tokens, |ui, cm| {
                                    uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                        uiKit::rowLabel(ui, tokens, rm, "UNASSIGNED FACES", tokens.warn, true, false, false);
                                        uiKit::chip(ui, tokens, rm, &format!("{unassignedCount}f"), ChipTone::Warn);
                                    });
                                    ui.separator();
                                    if uiKit::menuItem(
                                        ui,
                                        tokens,
                                        cm,
                                        uiKit::MenuItem {
                                            icon: Some(SvgIcon::BoxSelect),
                                            ..uiKit::MenuItem::new("Select Unassigned Faces")
                                        },
                                    ) {
                                        events.selectUnassigned = true;
                                    }
                                    if uiKit::menuItem(
                                        ui,
                                        tokens,
                                        cm,
                                        uiKit::MenuItem {
                                            icon: Some(SvgIcon::Tag),
                                            ..uiKit::MenuItem::new("Assign All Unassigned -> wall")
                                        },
                                    ) {
                                        events.quickCreateWallFromUnassigned = true;
                                    }
                                    if meshCtx.hasPrevCadCache {
                                        ui.separator();
                                        let rematchLbl = if meshCtx.prevCadName.is_empty() {
                                            "Rematch from Previous CAD".to_string()
                                        } else {
                                            format!("Rematch from '{}'", meshCtx.prevCadName)
                                        };
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::Tag),
                                                ..uiKit::MenuItem::new(&rematchLbl)
                                            },
                                        ) {
                                            events.rematchFromPrevCad = true;
                                        }
                                    }
                                });
                            }
                        }
                    }

                    ui.add_space(secGap);

                    let activeMesher = meshSetup.mesher.canonical();
                    meshSetup.mesher = activeMesher;
                    let meshAccent = crate::ui::theme::WorkspaceTab::Mesh.accent(tokens.dark);
                    let meshHeaderBadge = (activeMesher != MesherKind::None).then(|| activeMesher.label());
                    let meshStatusChip: Option<(&str, ChipTone)> = if meshCtx.meshDiskOutdated {
                        Some(("Outdated · Reload", ChipTone::Warn))
                    } else if meshCtx.meshStaleVsCad {
                        Some(("Stale vs CAD", ChipTone::Warn))
                    } else if meshCtx.hasPolyMesh {
                        Some(("polyMesh", ChipTone::Ok))
                    } else {
                        None
                    };
                    let mut openMeshAfterPick = false;
                    if sectionHeaderRowWithMenu(
                        ui,
                        tokens,
                        &mut treeState.meshOpen,
                        SvgIcon::GridMesh,
                        meshAccent,
                        "Mesh",
                        meshHeaderBadge,
                        meshStatusChip,
                        |ui, cm| {
                            let hdrTitle = if activeMesher != MesherKind::None {
                                format!("MESH · {}", activeMesher.label())
                            } else {
                                "MESH".to_string()
                            };
                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                uiKit::rowLabel(ui, tokens, rm, &hdrTitle, meshAccent, true, false, false);
                                if meshCtx.meshStaleVsCad {
                                    uiKit::chip(ui, tokens, rm, "Stale vs CAD", ChipTone::Warn);
                                }
                            });
                            ui.separator();
                            uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::GridMesh), "Mesher", |ui, sm| {
                                for &kind in &MesherKind::SELECTABLE {
                                    if kind == MesherKind::None {
                                        continue;
                                    }
                                    if uiKit::menuItem(
                                        ui,
                                        tokens,
                                        sm,
                                        uiKit::MenuItem {
                                            checked: Some(activeMesher == kind),
                                            ..uiKit::MenuItem::new(kind.label())
                                        },
                                    ) {
                                        meshSetup.mesher = kind;
                                        openMeshAfterPick = true;
                                        events.meshConfigChanged = true;
                                        if kind == MesherKind::SnappyHexMesh {
                                            events.domainModeChanged = true;
                                        } else if kind == MesherKind::CfMesh {
                                            events.autoCfMeshSizing = true;
                                        }
                                    }
                                }
                            });
                            ui.separator();
                            let runLbl = if activeMesher == MesherKind::CfMesh {
                                "Run cfMesh (cartesianMesh)"
                            } else if activeMesher == MesherKind::SnappyHexMesh {
                                "Run snappyHexMesh"
                            } else {
                                "Run Mesher"
                            };
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Play),
                                    enabled: meshCtx.hasCaseDir && !solverRunning && activeMesher != MesherKind::None,
                                    ..uiKit::MenuItem::new(runLbl)
                                },
                            ) {
                                events.generateMesh = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::CheckSquare),
                                    enabled: meshCtx.hasCaseDir && !solverRunning,
                                    ..uiKit::MenuItem::new("Check Mesh (checkMesh)")
                                },
                            ) {
                                events.checkMesh = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::RefreshCw),
                                    enabled: meshCtx.hasCaseDir && meshCtx.hasPolyMesh && !solverRunning,
                                    ..uiKit::MenuItem::new("Renumber Mesh (renumberMesh)")
                                },
                            ) {
                                events.renumberMesh = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Activity),
                                    enabled: meshCtx.hasPolyMesh,
                                    ..uiKit::MenuItem::new("Inspect Quality: Non-Ortho (> 70°)")
                                },
                            ) {
                                events.inspectMeshQuality = Some(("nonOrtho", 70.0));
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Activity),
                                    enabled: meshCtx.hasPolyMesh,
                                    ..uiKit::MenuItem::new("Inspect Quality: Skewness (> 4.0)")
                                },
                            ) {
                                events.inspectMeshQuality = Some(("skewness", 4.0));
                            }
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Wrench),
                                    enabled: activeMesher != MesherKind::None,
                                    ..uiKit::MenuItem::new("Open Mesh Setup...")
                                },
                            ) {
                                events.openMeshEditorTab = Some(MeshEditorTab::BaseGrid);
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Layers),
                                    enabled: meshCtx.hasPolyMesh,
                                    ..uiKit::MenuItem::new("Load Skin Mesh to Viewport")
                                },
                            ) {
                                events.loadSkinMesh = true;
                            }
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Trash),
                                    enabled: meshCtx.hasPolyMesh && !solverRunning,
                                    danger: true,
                                    ..uiKit::MenuItem::new("Clear PolyMesh (foamCleanPolyMesh)")
                                },
                            ) {
                                events.cleanPolyMesh = true;
                            }
                            if meshCtx.hasProcessorDirs
                                && uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Trash),
                                        enabled: !solverRunning,
                                        danger: true,
                                        ..uiKit::MenuItem::new("Clear PolyMesh + Processors")
                                    },
                                )
                            {
                                events.cleanPolyMeshWithProcs = true;
                            }
                        },
                    ) {
                        if meshCtx.meshDiskOutdated {
                            treeLeafRow(ui, tokens, &[], false, tokens.warn, |ui, m| {
                                uiKit::rowLabel(
                                    ui,
                                    tokens,
                                    m,
                                    "Disk polyMesh changed",
                                    tokens.warn,
                                    false,
                                    false,
                                    false,
                                );
                                if uiKit::pillBtn(
                                    ui,
                                    tokens,
                                    m,
                                    "Outdated · Reload",
                                    Some(SvgIcon::RefreshCw),
                                    Some(tokens.warn),
                                    "",
                                )
                                .clicked()
                                {
                                    events.loadSkinMesh = true;
                                }
                            });
                        }
                        match activeMesher {
                            MesherKind::None => {
                                let isOnly = meshObject.is_none();
                                treeLeafRow(ui, tokens, &[], isOnly, tokens.textMuted, |ui, m| {
                                    uiKit::rowLabel(
                                        ui,
                                        tokens,
                                        m,
                                        "Right-click Mesh -> Mesher to select",
                                        tokens.textMuted,
                                        false,
                                        false,
                                        false,
                                    );
                                });
                            }
                            MesherKind::SnappyHexMesh | MesherKind::BlockMesh | MesherKind::FfMeshing => {
                                let domainReady = meshSetup.baseGridConfigured
                                    && meshSetup.flowDomainMode != FlowDomainMode::Unselected;
                                let hasMeshObj = meshObject.is_some();

                                let bgRowHovered = uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                    ui.add_enabled_ui(domainReady, |ui| {
                                        if uiKit::eyeToggle(ui, tokens, m, domainReady && meshSetup.showBaseGrid)
                                            .clicked()
                                        {
                                            meshSetup.showBaseGrid = !meshSetup.showBaseGrid;
                                        }
                                    });
                                    drawTreeGuides(ui, tokens, m, &[], false);
                                    let (icR, _) = ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
                                    paintSvg(
                                        ui.painter(),
                                        Rect::from_center_size(icR.center(), vec2(m.iconS, m.iconS)),
                                        SvgIcon::Box,
                                        meshAccent,
                                    );
                                    let lblResp = uiKit::rowLabel(ui, tokens, m, "Base Grid", tokens.textPrimary, false, false, true);
                                    let domainTag = match meshSetup.flowDomainMode {
                                        FlowDomainMode::External => "External",
                                        FlowDomainMode::Internal | FlowDomainMode::Unselected => "Internal",
                                    };
                                    let mut hit = lblResp;
                                    if domainReady {
                                        let shortTxt = format!("{domainTag} · {:.3} m", meshSetup.baseCellSizeM);
                                        let valResp = uiKit::rowLabel(ui, tokens, m, &shortTxt, tokens.textMuted, false, false, true);
                                        hit = hit.union(valResp);
                                        if meshCtx.hasBlockMeshPoly {
                                            hit = hit.union(uiKit::chip(ui, tokens, m, "Ready", ChipTone::Ok));
                                        } else if meshCtx.blockMeshOutdated {
                                            hit = hit.union(uiKit::chip(ui, tokens, m, "Outdated", ChipTone::Warn));
                                        }
                                    } else {
                                        hit = hit.union(uiKit::chip(ui, tokens, m, "Not set", ChipTone::Muted));
                                    }
                                    if hit.clicked() {
                                        events.openMeshEditorTab = Some(MeshEditorTab::BaseGrid);
                                    }
                                    domainReady && hit.hovered()
                                });
                                if bgRowHovered {
                                    events.hoverBlockMeshRow = true;
                                }

                                let locHovered = uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                    ui.add_enabled_ui(domainReady, |ui| {
                                        if uiKit::eyeToggle(ui, tokens, m, domainReady && meshSetup.showRegionPoint)
                                            .clicked()
                                        {
                                            meshSetup.showRegionPoint = !meshSetup.showRegionPoint;
                                        }
                                    });
                                    drawTreeGuides(ui, tokens, m, &[], false);
                                    let (icR, _) = ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
                                    paintSvg(
                                        ui.painter(),
                                        Rect::from_center_size(icR.center(), vec2(m.iconS, m.iconS)),
                                        SvgIcon::Pin,
                                        meshAccent,
                                    );
                                    let lblResp = uiKit::rowLabel(ui, tokens, m, "Region Point", tokens.textPrimary, false, false, true);
                                    let mut hit = lblResp;
                                    if domainReady {
                                        let shortLoc = format!(
                                            "({:.2}, {:.2}, {:.2})",
                                            meshSetup.locationInMesh[0],
                                            meshSetup.locationInMesh[1],
                                            meshSetup.locationInMesh[2]
                                        );
                                        hit = hit.union(uiKit::rowLabel(ui, tokens, m, &shortLoc, tokens.textMuted, false, false, true));
                                        match meshCtx.locationInsideCad {
                                            Some(true) => {
                                                hit = hit.union(uiKit::chip(ui, tokens, m, "In", ChipTone::Ok));
                                            }
                                            Some(false) => {
                                                hit = hit.union(uiKit::chip(ui, tokens, m, "Out", ChipTone::Warn));
                                            }
                                            None => {}
                                        }
                                    } else {
                                        hit = hit.union(uiKit::chip(ui, tokens, m, "Not set", ChipTone::Muted));
                                    }
                                    if hit.clicked() {
                                        events.openMeshEditorTab = Some(MeshEditorTab::BaseGrid);
                                    }
                                    domainReady && hit.hovered()
                                });
                                if locHovered {
                                    events.hoverLocationRow = true;
                                }

                                let activeShmPatches: Vec<usize> = meshSetup
                                    .patchRefinements
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, pr)| {
                                        pr.minLevel > 0
                                            || pr.maxLevel > 0
                                            || matches!(
                                                pr.surfaceRole,
                                                freeFOAMProtocol::rpc::SurfaceZoneRole::Baffle
                                                    | freeFOAMProtocol::rpc::SurfaceZoneRole::CyclicAmi
                                            )
                                    })
                                    .map(|(i, _)| i)
                                    .collect();
                                let nBoxes = meshSetup.refinementBoxes.len();
                                let refSummary = if activeShmPatches.is_empty() && nBoxes == 0 {
                                    "Global default".to_string()
                                } else {
                                    format!("{} active · {} box", activeShmPatches.len(), nBoxes)
                                };
                                if meshSubBranchRow(
                                    ui,
                                    tokens,
                                    &mut treeState.meshRefinementsOpen,
                                    false,
                                    SvgIcon::Wrench,
                                    meshAccent,
                                    "Refinements",
                                    Some(&refSummary),
                                ) {
                                    if activeShmPatches.is_empty() && nBoxes == 0 {
                                        uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                            meshGutterSpacer(ui, m);
                                            drawTreeGuides(ui, tokens, m, &[true], true);
                                            let hint = format!(
                                                "All {} patches inherit global sizing",
                                                meshSetup.patchRefinements.len()
                                            );
                                            if uiKit::rowLabel(ui, tokens, m, &hint, tokens.textMuted, false, false, true)
                                                .clicked()
                                            {
                                                events.openMeshEditorTab = Some(MeshEditorTab::Refinements);
                                            }
                                        });
                                    } else {
                                        for (pos, pIdx) in activeShmPatches.iter().enumerate() {
                                            let pr = &meshSetup.patchRefinements[*pIdx];
                                            let last = pos + 1 == activeShmPatches.len() && nBoxes == 0;
                                            let pCol = groups
                                                .iter()
                                                .find(|g| g.name.eq_ignore_ascii_case(&pr.patchName))
                                                .map(|g| crate::ui::theme::rgbBytes(g.color))
                                                .unwrap_or(meshAccent);
                                            uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                                meshGutterSpacer(ui, m);
                                                drawTreeGuides(ui, tokens, m, &[true], last);
                                                uiKit::colorDot(ui, m, pCol, false);
                                                let r = uiKit::rowLabel(ui, tokens, m, &pr.patchName, tokens.textPrimary, false, false, true);
                                                let lvlTxt = format!("L{}-{}", pr.minLevel, pr.maxLevel);
                                                let r2 = uiKit::rowLabel(ui, tokens, m, &lvlTxt, tokens.textMuted, false, false, true);
                                                if r.union(r2).clicked() {
                                                    events.openMeshEditorTab = Some(MeshEditorTab::Refinements);
                                                }
                                            });
                                        }
                                        for (idx, rb) in meshSetup.refinementBoxes.iter_mut().enumerate() {
                                            let last = idx + 1 == nBoxes;
                                            uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                                if uiKit::eyeToggle(ui, tokens, m, rb.visible).clicked() {
                                                    rb.visible = !rb.visible;
                                                }
                                                drawTreeGuides(ui, tokens, m, &[true], last);
                                                let r = uiKit::rowLabel(ui, tokens, m, &rb.name, tokens.textPrimary, false, !rb.visible, true);
                                                let ztag = match rb.zoneRole {
                                                    VolumeZoneRole::RefinementOnly => "",
                                                    VolumeZoneRole::CellZone => " · CellZone",
                                                    VolumeZoneRole::FaceZone => " · FaceZone",
                                                };
                                                let zTxt = format!("{} · L{}{}", rb.shape.label(), rb.level, ztag);
                                                let r2 = uiKit::rowLabel(ui, tokens, m, &zTxt, tokens.textMuted, false, !rb.visible, true);
                                                if r.union(r2).clicked() {
                                                    events.openMeshEditorTab = Some(MeshEditorTab::Refinements);
                                                }
                                            });
                                        }
                                    }
                                }

                                let layResp = uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                    meshGutterSpacer(ui, m);
                                    drawTreeGuides(ui, tokens, m, &[], !hasMeshObj);
                                    let (icR, _) = ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
                                    paintSvg(
                                        ui.painter(),
                                        Rect::from_center_size(icR.center(), vec2(m.iconS, m.iconS)),
                                        SvgIcon::Layers,
                                        meshAccent,
                                    );
                                    let lbl = uiKit::rowLabel(ui, tokens, m, "Boundary Layers", tokens.textPrimary, false, false, true);
                                    let mut hit = lbl;
                                    if meshSetup.doLayers {
                                        let sumTxt = format!("{} L · {:.1}×", meshSetup.nSurfaceLayers, meshSetup.expansionRatio);
                                        hit = hit.union(uiKit::rowLabel(ui, tokens, m, &sumTxt, tokens.textMuted, false, false, true));
                                        hit = hit.union(uiKit::chip(ui, tokens, m, "ON", ChipTone::Ok));
                                    } else {
                                        hit = hit.union(uiKit::chip(ui, tokens, m, "OFF", ChipTone::Muted));
                                    }
                                    hit
                                });
                                if layResp.clicked() {
                                    events.openMeshEditorTab = Some(MeshEditorTab::Layers);
                                }
                                uiKit::contextMenu(&layResp, tokens, |ui, cm| {
                                    let toggleLbl = if meshSetup.doLayers {
                                        "Disable Boundary Layers"
                                    } else {
                                        "Enable Boundary Layers"
                                    };
                                    if uiKit::menuItem(
                                        ui,
                                        tokens,
                                        cm,
                                        uiKit::MenuItem {
                                            icon: Some(SvgIcon::Layers),
                                            ..uiKit::MenuItem::new(toggleLbl)
                                        },
                                    ) {
                                        meshSetup.doLayers = !meshSetup.doLayers;
                                        events.meshConfigChanged = true;
                                    }
                                    if uiKit::menuItem(
                                        ui,
                                        tokens,
                                        cm,
                                        uiKit::MenuItem {
                                            icon: Some(SvgIcon::Wrench),
                                            ..uiKit::MenuItem::new("Open Layers Setup...")
                                        },
                                    ) {
                                        events.openMeshEditorTab = Some(MeshEditorTab::Layers);
                                    }
                                });
                            }
                            MesherKind::CfMesh => {
                                let cfReady = meshSetup.cfConfigured
                                    && meshSetup.cfDomainMode != CfDomainMode::Unselected;
                                let hasMeshObj = meshObject.is_some();

                                uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                    meshGutterSpacer(ui, m);
                                    drawTreeGuides(ui, tokens, m, &[], false);
                                    let (icR, _) = ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
                                    paintSvg(
                                        ui.painter(),
                                        Rect::from_center_size(icR.center(), vec2(m.iconS, m.iconS)),
                                        SvgIcon::Ruler,
                                        meshAccent,
                                    );
                                    let lbl = uiKit::rowLabel(ui, tokens, m, "Global Sizing", tokens.textPrimary, false, false, true);
                                    let domTag = if meshSetup.cfDomainMode == CfDomainMode::ExternalBoundingBox {
                                        "External"
                                    } else {
                                        "Internal"
                                    };
                                    let hit = if cfReady {
                                        let shortTxt = format!("{domTag} · {:.4} m", meshSetup.cfMaxCellSizeM);
                                        lbl.union(uiKit::rowLabel(ui, tokens, m, &shortTxt, tokens.textMuted, false, false, true))
                                    } else {
                                        lbl.union(uiKit::chip(ui, tokens, m, "Not set", ChipTone::Muted))
                                    };
                                    if hit.clicked() {
                                        events.openMeshEditorTab = Some(MeshEditorTab::BaseGrid);
                                    }
                                });

                                let activeCfPatches: Vec<usize> = meshSetup
                                    .patchRefinements
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, pr)| pr.cfCellSizeM > 0.0 || pr.cfRefinementThicknessM > 0.0)
                                    .map(|(i, _)| i)
                                    .collect();
                                let nObjs = meshSetup.cfObjects.len();
                                let refSummary = if activeCfPatches.is_empty() && nObjs == 0 {
                                    "Global default".to_string()
                                } else {
                                    format!("{} active · {} zone", activeCfPatches.len(), nObjs)
                                };
                                if meshSubBranchRow(
                                    ui,
                                    tokens,
                                    &mut treeState.meshRefinementsOpen,
                                    false,
                                    SvgIcon::Wrench,
                                    meshAccent,
                                    "Refinements",
                                    Some(&refSummary),
                                ) {
                                    if activeCfPatches.is_empty() && nObjs == 0 {
                                        uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                            meshGutterSpacer(ui, m);
                                            drawTreeGuides(ui, tokens, m, &[true], true);
                                            let hint = format!(
                                                "All {} patches inherit global sizing",
                                                meshSetup.patchRefinements.len()
                                            );
                                            if uiKit::rowLabel(ui, tokens, m, &hint, tokens.textMuted, false, false, true)
                                                .clicked()
                                            {
                                                events.openMeshEditorTab = Some(MeshEditorTab::Refinements);
                                            }
                                        });
                                    } else {
                                        for (pos, pIdx) in activeCfPatches.iter().enumerate() {
                                            let pr = &meshSetup.patchRefinements[*pIdx];
                                            let last = pos + 1 == activeCfPatches.len() && nObjs == 0;
                                            let pCol = groups
                                                .iter()
                                                .find(|g| g.name.eq_ignore_ascii_case(&pr.patchName))
                                                .map(|g| crate::ui::theme::rgbBytes(g.color))
                                                .unwrap_or(meshAccent);
                                            uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                                meshGutterSpacer(ui, m);
                                                drawTreeGuides(ui, tokens, m, &[true], last);
                                                uiKit::colorDot(ui, m, pCol, false);
                                                let r = uiKit::rowLabel(ui, tokens, m, &pr.patchName, tokens.textPrimary, false, false, true);
                                                let szTxt = if pr.cfRefinementThicknessM > 0.0 {
                                                    format!("{:.4} m · t {:.3} m", pr.cfCellSizeM, pr.cfRefinementThicknessM)
                                                } else {
                                                    format!("{:.4} m", pr.cfCellSizeM)
                                                };
                                                let r2 = uiKit::rowLabel(ui, tokens, m, &szTxt, tokens.textMuted, false, false, true);
                                                if r.union(r2).clicked() {
                                                    events.openMeshEditorTab = Some(MeshEditorTab::Refinements);
                                                }
                                            });
                                        }
                                        for (idx, obj) in meshSetup.cfObjects.iter_mut().enumerate() {
                                            let last = idx + 1 == nObjs;
                                            uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                                if uiKit::eyeToggle(ui, tokens, m, obj.visible).clicked() {
                                                    obj.visible = !obj.visible;
                                                }
                                                drawTreeGuides(ui, tokens, m, &[true], last);
                                                let r = uiKit::rowLabel(ui, tokens, m, &obj.name, tokens.textPrimary, false, !obj.visible, true);
                                                let zTxt = format!("{} · {:.4} m", obj.kind.label(), obj.cellSizeM);
                                                let r2 = uiKit::rowLabel(ui, tokens, m, &zTxt, tokens.textMuted, false, !obj.visible, true);
                                                if r.union(r2).clicked() {
                                                    events.openMeshEditorTab = Some(MeshEditorTab::Refinements);
                                                }
                                            });
                                        }
                                    }
                                }

                                let layResp = uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                    meshGutterSpacer(ui, m);
                                    drawTreeGuides(ui, tokens, m, &[], !hasMeshObj);
                                    let (icR, _) = ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
                                    paintSvg(
                                        ui.painter(),
                                        Rect::from_center_size(icR.center(), vec2(m.iconS, m.iconS)),
                                        SvgIcon::Layers,
                                        meshAccent,
                                    );
                                    let lbl = uiKit::rowLabel(ui, tokens, m, "Boundary Layers", tokens.textPrimary, false, false, true);
                                    let mut hit = lbl;
                                    if meshSetup.cfDoLayers {
                                        let sumTxt = format!("{} L · {:.1}×", meshSetup.cfNLayers, meshSetup.cfThicknessRatio);
                                        hit = hit.union(uiKit::rowLabel(ui, tokens, m, &sumTxt, tokens.textMuted, false, false, true));
                                        hit = hit.union(uiKit::chip(ui, tokens, m, "ON", ChipTone::Ok));
                                    } else {
                                        hit = hit.union(uiKit::chip(ui, tokens, m, "OFF", ChipTone::Muted));
                                    }
                                    hit
                                });
                                if layResp.clicked() {
                                    events.openMeshEditorTab = Some(MeshEditorTab::Layers);
                                }
                                uiKit::contextMenu(&layResp, tokens, |ui, cm| {
                                    let toggleLbl = if meshSetup.cfDoLayers {
                                        "Disable Boundary Layers"
                                    } else {
                                        "Enable Boundary Layers"
                                    };
                                    if uiKit::menuItem(
                                        ui,
                                        tokens,
                                        cm,
                                        uiKit::MenuItem {
                                            icon: Some(SvgIcon::Layers),
                                            ..uiKit::MenuItem::new(toggleLbl)
                                        },
                                    ) {
                                        meshSetup.cfDoLayers = !meshSetup.cfDoLayers;
                                        events.meshConfigChanged = true;
                                    }
                                    if uiKit::menuItem(
                                        ui,
                                        tokens,
                                        cm,
                                        uiKit::MenuItem {
                                            icon: Some(SvgIcon::Wrench),
                                            ..uiKit::MenuItem::new("Open Layers Setup...")
                                        },
                                    ) {
                                        events.openMeshEditorTab = Some(MeshEditorTab::Layers);
                                    }
                                });
                            }
                        }


                        if let Some(mo) = meshObject.as_deref_mut() {
                            let moName = if mo.name.trim().is_empty() {
                                "polyMesh".to_string()
                            } else {
                                mo.name.clone()
                            };
                            let sourceTag = if mo.loadedKind != freeFOAMProtocol::LoadedMeshKind::None {
                                mo.loadedKind.label()
                            } else {
                                "polyMesh"
                            };
                            let moStats = if mo.hasPolymesh || mo.nCells > 0 {
                                format!("{} cells", mo.nCells)
                            } else {
                                "pending".to_string()
                            };
                            let hasMp = !mo.patches.is_empty();

                            let eyeOn = showSkinMesh && mo.skinLoaded;
                            uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                if uiKit::eyeToggle(ui, tokens, m, eyeOn)
                                    .clicked()
                                {
                                    events.toggleSkinMesh = true;
                                }
                                drawTreeGuides(ui, tokens, m, &[], !hasMp);
                                let (icR, _) =
                                    ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
                                paintSvg(
                                    ui.painter(),
                                    Rect::from_center_size(icR.center(), vec2(m.iconS, m.iconS)),
                                    SvgIcon::GridMesh,
                                    meshAccent,
                                );
                                let compactCells = if mo.nCells >= 1_000_000 {
                                    format!("{:.2}M", mo.nCells as f64 / 1_000_000.0)
                                } else if mo.nCells >= 1_000 {
                                    format!("{}k", mo.nCells / 1_000)
                                } else if mo.hasPolymesh || mo.nCells > 0 {
                                    format!("{}", mo.nCells)
                                } else {
                                    "pending".to_string()
                                };
                                let _ = (sourceTag, &moStats);
                                uiKit::rowLabel(
                                    ui,
                                    tokens,
                                    m,
                                    &moName,
                                    if showSkinMesh { tokens.textPrimary } else { tokens.textMuted },
                                    false,
                                    !showSkinMesh,
                                    false,
                                );
                                uiKit::rowLabel(ui, tokens, m, &compactCells, tokens.textMuted, false, false, false);
                                if meshCtx.meshLoadPending {
                                    uiKit::spinner(ui, tokens, m, tokens.warn);
                                    uiKit::rowLabel(ui, tokens, m, "Loading...", tokens.warn, true, false, false);
                                } else if let Some(ok) = mo.checkOk {
                                    let lbl = mo.checkSummary.as_deref().unwrap_or(if ok { "OK" } else { "Warn" });
                                    uiKit::chip(ui, tokens, m, lbl, if ok { ChipTone::Ok } else { ChipTone::Warn });
                                }
                            });

                            if hasMp
                                && meshSubBranchRow(
                                    ui,
                                    tokens,
                                    &mut treeState.meshPatchesOpen,
                                    true,
                                    SvgIcon::Layers,
                                    meshAccent,
                                    &format!("Mesh Patches ({})", mo.patches.len()),
                                    None,
                                )
                            {
                                let mpTotal = mo.patches.len();
                                for (idx, mp) in mo.patches.iter_mut().enumerate() {
                                    let isLast = idx + 1 == mpTotal;
                                    let isSel = selectedMeshPatch == Some(mp.id)
                                        || treeState.selectedMeshPatches.contains(&mp.id);
                                    let faceTxt = match mp.areaM2 {
                                        Some(a) if a > 0.0 => format!("{}f · {:.2} m²", mp.nMeshFaces, a),
                                        _ => format!("{}f", mp.nMeshFaces),
                                    };
                                    let roleLbl = schema
                                        .role(&mp.roleId)
                                        .map(|r| r.label.as_str())
                                        .unwrap_or(&mp.roleId);
                                    let mRow = UiMetrics::forUi(ui, UiDensity::Inline);
                                    let bgIdx = ui.painter().add(egui::Shape::Noop);
                                    let rowScope = ui.scope(|ui| {
                                        uiKit::row(ui, UiDensity::Inline, |ui, m| {
                                            if mp.faceId.is_some()
                                                && uiKit::eyeToggle(ui, tokens, m, mp.visible)
                                                    .clicked()
                                            {
                                                events.toggleMeshPatchVisible = Some(mp.id);
                                            }
                                            drawTreeGuides(ui, tokens, m, &[true], isLast);
                                            if uiKit::colorSwatchPicker(
                                                ui,
                                                tokens,
                                                m,
                                                ("mpSwatch", mp.id),
                                                &mut mp.color,
                                                palettes,
                                                "Click to change Mesh Patch color",
                                            ) {
                                                events.paletteChanged = true;
                                            }
                                            let lblCol = if mp.suppressed || !mp.visible {
                                                tokens.textMuted
                                            } else if isSel {
                                                tokens.accent
                                            } else {
                                                tokens.textPrimary
                                            };
                                            let lbl = uiKit::rowLabel(
                                                ui,
                                                tokens,
                                                m,
                                                &mp.name,
                                                lblCol,
                                                isSel,
                                                mp.suppressed || !mp.visible,
                                                true,
                                            );
                                            let _ = &faceTxt;
                                            let c2 = uiKit::chip(ui, tokens, m, roleLbl, ChipTone::Muted);
                                            lbl.union(c2)
                                        })
                                    });
                                    let mpHit = rowScope.inner;
                                    if mpHit.clicked() {
                                        let (ctrl, shift) = ui.input(|i| {
                                            (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift)
                                        });
                                        events.selectedMeshPatchClick = Some((mp.id, ctrl, shift));
                                    }
                                    let mpNameCtx = mp.name.clone();
                                    let mpIdCtx = mp.id;
                                    let batchIds: Vec<u32> = if treeState.selectedMeshPatches.contains(&mpIdCtx)
                                        && treeState.selectedMeshPatches.len() > 1
                                    {
                                        treeState.selectedMeshPatches.iter().copied().collect()
                                    } else {
                                        vec![mpIdCtx]
                                    };
                                    let batchSuffix = if batchIds.len() > 1 {
                                        format!(" ({} selected)", batchIds.len())
                                    } else {
                                        String::new()
                                    };
                                    uiKit::contextMenu(&mpHit, tokens, |ui, cm| {
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::Cog),
                                                ..uiKit::MenuItem::new(&format!("Properties{batchSuffix}..."))
                                            },
                                        ) {
                                            events.openInspectorTarget = Some(InspectorTarget::MeshPatch(mpIdCtx));
                                        }
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::Wind),
                                                ..uiKit::MenuItem::new("Edit Boundary Condition...")
                                            },
                                        ) {
                                            events.openBcPopupPatch = Some(mpNameCtx.clone());
                                        }
                                        uiKit::contextSubMenu(
                                            ui,
                                            tokens,
                                            cm,
                                            Some(SvgIcon::Tag),
                                            &format!("Change Boundary Type{batchSuffix}"),
                                            |ui, sm| {
                                                for &kind in &crate::ui::dialogs::bcPopup::BcBoundaryKind::ALL {
                                                    if uiKit::menuItem(
                                                        ui,
                                                        tokens,
                                                        sm,
                                                        uiKit::MenuItem::new(kind.label()),
                                                    ) {
                                                        events.batchChangeMeshPatchBcKind = Some((batchIds.clone(), kind));
                                                    }
                                                }
                                            },
                                        );
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::Layers),
                                                ..uiKit::MenuItem::new("Copy Boundary Conditions...")
                                            },
                                        ) {
                                            events.openCopyBcPopupForPatch = Some(mpNameCtx.clone());
                                        }
                                    });
                                    if isSel {
                                        ui.painter().set(
                                            bgIdx,
                                            egui::Shape::rect_filled(
                                                rowScope.response.rect,
                                                CornerRadius::same(mRow.radius),
                                                tokens.accentStep(3),
                                            ),
                                        );
                                    }
                                    if (mpHit.hovered() || rowScope.response.hovered())
                                        && let Some(fid) = mp.faceId
                                    {
                                        hoveredFaces.insert(fid);
                                    }
                                }
                            }
                        }
                    }

                    if openMeshAfterPick {
                        treeState.meshOpen = true;
                    }
                    ui.add_space(secGap);

                    let physAccent = crate::ui::theme::WorkspaceTab::Simulation.accent(tokens.dark);
                    let geomAccent = crate::ui::theme::WorkspaceTab::Geometry.accent(tokens.dark);
                    let activeSolver = schema.solver(&setup.solverId);
                    let supportsTurb = activeSolver.map(|s| s.supportsTurbulence).unwrap_or(true);
                    let solverNeedsGrav = activeSolver.is_some_and(|s| s.requiresGravity);
                    let physHeaderBadgeStr = if supportsTurb {
                        setup.turbulenceId.clone()
                    } else {
                        "Laminar".to_string()
                    };
                    let physHeaderBadge = meshCtx.hasCaseDir.then_some(physHeaderBadgeStr.as_str());

                    let physStatusChip = solverRunning.then_some(("Running · Hot-Tune Only", ChipTone::Warn));
                    if sectionHeaderRowWithMenu(
                        ui,
                        tokens,
                        &mut treeState.physicsOpen,
                        SvgIcon::Droplet,
                        physAccent,
                        "Physics",
                        physHeaderBadge,
                        physStatusChip,
                        |ui, cm| {
                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                uiKit::rowLabel(ui, tokens, rm, "PHYSICS", physAccent, true, false, false);
                                if let Some(b) = physHeaderBadge {
                                    uiKit::chip(ui, tokens, rm, b, ChipTone::Muted);
                                }
                            });
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Droplet),
                                    ..uiKit::MenuItem::new("Material & Thermo Setup...")
                                },
                            ) {
                                events.openInspectorTarget = Some(InspectorTarget::MaterialEditor);
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Wind),
                                    ..uiKit::MenuItem::new("Boundary Conditions Setup...")
                                },
                            ) {
                                events.openBcPopupPatch = Some(String::new());
                            }
                        },
                    ) {
                        treeLeafRow(ui, tokens, &[], false, physAccent, |ui, m| {
                            uiKit::rowLabel(
                                ui,
                                tokens,
                                m,
                                "Turbulence",
                                tokens.textPrimary,
                                false,
                                false,
                                false,
                            );
                            ui.add_enabled_ui(!solverRunning, |ui| {

                            if supportsTurb {
                                let curTurb = setup.turbulenceId.clone();
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    m,
                                    "tree_models_turb_dd",
                                    &curTurb,
                                    DropdownWidth::FitContent { maxW: ddMaxW },
                                    |ui, dm| {
                                        for t in &schema.turbulenceModels {
                                            if uiKit::dropdownItem(
                                                ui,
                                                tokens,
                                                dm,
                                                setup.turbulenceId == t.id,
                                                &t.id,
                                            ) {
                                                setup.turbulenceId = t.id.clone();
                                                let activeFields = schema.resolveActiveFields(
                                                    &setup.solverId,
                                                    &setup.turbulenceId,
                                                );
                                                let activeSet: BTreeSet<&str> = activeFields
                                                    .iter()
                                                    .map(|f| f.id.as_str())
                                                    .collect();
                                                for tf in ["k", "epsilon", "omega", "nuTilda", "nut"] {
                                                    if !activeSet.contains(tf) {
                                                        setup.initialFields.remove(tf);
                                                    }
                                                }
                                                events.dirtyMask.turbulence = true;
                                                events.dirtyMask.fvSchemes = true;
                                                events.dirtyMask.fvSolution = true;
                                                events.dirtyMask.controlDict = true;
                                                events.dirtyMask.initialFields = true;
                                            }
                                        }
                                    },
                                );
                            } else {
                                uiKit::chip(ui, tokens, m, "Laminar (fixed)", ChipTone::Muted);
                            }
                            });
                        });


                        let quickMats: Vec<(String, String)> = schema
                            .materials
                            .iter()
                            .filter(|m| m.phase.eq_ignore_ascii_case("Fluid") || m.id == setup.materialId)
                            .map(|m| (m.id.clone(), m.name.clone()))
                            .collect();
                        let evalMat = schema
                            .material(&setup.materialId)
                            .map(|m| m.evaluateAtTemp(setup.operatingTempK));
                        let matLabel = evalMat
                            .as_ref()
                            .map(|m| m.name.clone())
                            .unwrap_or_else(|| setup.materialId.clone());
                        let matChipTxt = evalMat
                            .as_ref()
                            .map(|m| {
                                format!(
                                    "{} K · {:.2} kg/m³",
                                    setup.operatingTempK.round() as i64,
                                    m.rho
                                )
                            })
                            .unwrap_or_default();

                        treeLeafRow(ui, tokens, &[], false, geomAccent, |ui, m| {
                            if uiKit::rowLabel(
                                ui,
                                tokens,
                                m,
                                "Material",
                                tokens.textPrimary,
                                false,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                events.openInspectorTarget =
                                    Some(InspectorTarget::MaterialEditor);
                            }

                            uiKit::dropdown(
                                ui,
                                tokens,
                                m,
                                "tree_fluid_material_dd",
                                &matLabel,
                                DropdownWidth::FitContent { maxW: ddMaxW },
                                |ui, dm| {
                                    for (id, name) in &quickMats {
                                        if uiKit::dropdownItem(
                                            ui,
                                            tokens,
                                            dm,
                                            setup.materialId == *id,
                                            name,
                                        ) {
                                            if !solverRunning {
                                                setup.materialId = id.clone();
                                                events.materialChanged = true;
                                            }
                                        }
                                    }
                                },
                            );

                            if !matChipTxt.is_empty()
                                && uiKit::chip(ui, tokens, m, &matChipTxt, ChipTone::Muted).clicked()
                            {
                                events.openInspectorTarget =
                                    Some(InspectorTarget::MaterialEditor);
                            }
                        });


                        let gravNorm = glam::DVec3::from_array(setup.gravity).length();
                        let gravActive = gravNorm > 1e-9;

                        treeLeafRow(ui, tokens, &[], false, physAccent, |ui, m| {
                            uiKit::rowLabel(
                                ui,
                                tokens,
                                m,
                                "Gravity",
                                if solverNeedsGrav {
                                    tokens.textPrimary
                                } else {
                                    tokens.textMuted
                                },
                                false,
                                false,
                                false,
                            );
                            if !solverNeedsGrav {
                                uiKit::chip(ui, tokens, m, "Unused", ChipTone::Muted);
                            } else {
                                let gLbl = if gravActive { "ON" } else { "OFF" };
                                if uiKit::toggleChip(
                                    ui,
                                    tokens,
                                    m,
                                    gLbl,
                                    gravActive,
                                    physAccent,
                                    "Toggle gravity vector (m/s²)",
                                )
                                .clicked()
                                {
                                    if !solverRunning {
                                        if gravActive {
                                            setup.gravity = [0.0, 0.0, 0.0];
                                        } else {
                                            setup.gravity = [0.0, 0.0, -9.81];
                                        }
                                        events.dirtyMask.gravity = true;
                                    }
                                }
                                if gravActive {
                                    let changed = ui.add_enabled_ui(!solverRunning, |ui| {
                                        uiKit::vec3Input(
                                            ui,
                                            tokens,
                                            m,
                                            &mut setup.gravity,
                                            0.1,
                                            -100.0..=100.0,
                                            "m/s²",
                                            2,
                                        )
                                    }).inner;
                                    if changed {
                                        events.dirtyMask.gravity = true;
                                    }
                                } else {
                                    uiKit::chip(ui, tokens, m, "Required", ChipTone::Warn);
                                }
                            }
                        });


                        let hasMeshPatches = meshObject
                            .as_ref()
                            .is_some_and(|mo| !mo.patches.is_empty());
                        let bcSourceBadge = if hasMeshPatches {
                            "from Mesh"
                        } else {
                            "from Geometry"
                        };

                        let bcBranchOpen = subBranchRowWithMenu(
                            ui,
                            tokens,
                            &mut treeState.fluidOpen,
                            true,
                            SvgIcon::Wind,
                            geomAccent,
                            "Boundary Conditions",
                            Some(bcSourceBadge),
                            |ui, cm| {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Wind),
                                        ..uiKit::MenuItem::new("Open Boundary Conditions Setup...")
                                    },
                                ) {
                                    events.openBcPopupPatch = Some(String::new());
                                }
                            },
                        );
                        if bcBranchOpen {
                            let pField =
                                activeSolver.map(|s| s.pressureField.as_str()).unwrap_or("p");

                            if let Some(mo) = meshObject
                                .as_deref_mut()
                                .filter(|mo| !mo.patches.is_empty())
                            {
                                let mpIndices: Vec<usize> = mo
                                    .patches
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, mp)| {
                                        !mp.suppressed
                                            && schema
                                                .role(&mp.roleId)
                                                .map(|r| r.isBoundary)
                                                .unwrap_or(true)
                                    })
                                    .map(|(i, _)| i)
                                    .collect();
                                let bcCount = mpIndices.len();

                                if bcCount == 0 {
                                    treeLeafRow(
                                        ui,
                                        tokens,
                                        &[true],
                                        true,
                                        tokens.textMuted,
                                        |ui, m| {
                                            uiKit::rowLabel(
                                                ui,
                                                tokens,
                                                m,
                                                "No active boundary mesh patches",
                                                tokens.textMuted,
                                                false,
                                                false,
                                                false,
                                            );
                                        },
                                    );
                                }

                                let hasThermal = schema.solver(&setup.solverId).is_some_and(|s| s.requiresEnergy)
                                    || setup.initialFields.contains_key("T")
                                    || mo.patches.iter().any(|p| p.fieldBcs.contains_key("T"));
                                for (pos, &mpIdx) in mpIndices.iter().enumerate() {
                                    let isLastBc = pos + 1 == bcCount;
                                    let mp = &mut mo.patches[mpIdx];
                                    let mpId = mp.id;
                                    let mpFaceId = mp.faceId;
                                    let mpName = mp.name.clone();
                                    let isSelBc = selectedMeshPatch == Some(mpId)
                                        || treeState.selectedMeshPatches.contains(&mpId);

                                    let rowOut = renderSharedBcRow(
                                        ui,
                                        tokens,
                                        &mpName,
                                        &mp.roleId,
                                        mp.color,
                                        &mp.fieldBcs,
                                        isSelBc,
                                        isLastBc,
                                        pField,
                                        hasThermal,
                                        schema,
                                    );
                                    if rowOut.clicked {
                                        let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift));
                                        events.selectedMeshPatchClick = Some((mpId, ctrl, shift));
                                    }
                                    if rowOut.doubleClicked {
                                        events.selectedMeshPatch = Some(mpId);
                                        events.openBcPopupPatch = Some(mpName.clone());
                                    }
                                    let batchIds: Vec<u32> = if treeState.selectedMeshPatches.contains(&mpId)
                                        && treeState.selectedMeshPatches.len() > 1
                                    {
                                        treeState.selectedMeshPatches.iter().copied().collect()
                                    } else {
                                        vec![mpId]
                                    };
                                    let batchSuffix = if batchIds.len() > 1 {
                                        format!(" ({} selected)", batchIds.len())
                                    } else {
                                        String::new()
                                    };
                                    uiKit::contextMenu(&rowOut.response, tokens, |ui, cm| {
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::Wind),
                                                ..uiKit::MenuItem::new("Edit Boundary Condition...")
                                            },
                                        ) {
                                            events.openBcPopupPatch = Some(mpName.clone());
                                        }
                                        uiKit::contextSubMenu(
                                            ui,
                                            tokens,
                                            cm,
                                            Some(SvgIcon::Tag),
                                            &format!("Change Boundary Type{batchSuffix}"),
                                            |ui, sm| {
                                                for &kind in &crate::ui::dialogs::bcPopup::BcBoundaryKind::ALL {
                                                    if uiKit::menuItem(
                                                        ui,
                                                        tokens,
                                                        sm,
                                                        uiKit::MenuItem::new(kind.label()),
                                                    ) {
                                                        events.batchChangeMeshPatchBcKind = Some((batchIds.clone(), kind));
                                                    }
                                                }
                                            },
                                        );
                                        if uiKit::menuItem(
                                            ui,
                                            tokens,
                                            cm,
                                            uiKit::MenuItem {
                                                icon: Some(SvgIcon::Layers),
                                                ..uiKit::MenuItem::new("Copy Boundary Conditions...")
                                            },
                                        ) {
                                            events.openCopyBcPopupForPatch = Some(mpName.clone());
                                        }
                                    });
                                    if rowOut.hovered
                                        && let Some(fid) = mpFaceId
                                    {
                                        hoveredFaces.insert(fid);
                                    }
                                }
                            } else {
                                let bcIndices: Vec<usize> = groups
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, g)| {
                                        !g.suppressed
                                            && schema
                                                .role(&g.roleId)
                                                .is_some_and(|r| r.isBoundary)
                                    })
                                    .map(|(i, _)| i)
                                    .collect();
                                let bcCount = bcIndices.len();

                                if bcCount == 0 {
                                    treeLeafRow(
                                        ui,
                                        tokens,
                                        &[true],
                                        true,
                                        tokens.textMuted,
                                        |ui, m| {
                                            uiKit::rowLabel(
                                                ui,
                                                tokens,
                                                m,
                                                "No active boundary patches",
                                                tokens.textMuted,
                                                false,
                                                false,
                                                false,
                                            );
                                        },
                                    );
                                }

                                let hasThermal = schema.solver(&setup.solverId).is_some_and(|s| s.requiresEnergy)
                                    || setup.initialFields.contains_key("T")
                                    || groups.iter().any(|g| g.fieldBcs.contains_key("T"));
                                for (pos, &gIdx) in bcIndices.iter().enumerate() {
                                    let isLastBc = pos + 1 == bcCount;
                                    let g = &mut groups[gIdx];
                                    let gid = g.id;
                                    let gname = g.name.clone();

                                    let rowOut = renderSharedBcRow(
                                        ui,
                                        tokens,
                                        &gname,
                                        &g.roleId,
                                        g.color,
                                        &g.fieldBcs,
                                        selectedGroup == Some(gid),
                                        isLastBc,
                                        pField,
                                        hasThermal,
                                        schema,
                                    );
                                    if rowOut.clicked {
                                        events.selectedGroup = Some(gid);
                                    }
                                    if rowOut.doubleClicked {
                                        events.selectedGroup = Some(gid);
                                        events.openBcPopupPatch = Some(gname.clone());
                                    }
                                    if rowOut.hovered {
                                        for &fid in &groups[gIdx].faceIds {
                                            hoveredFaces.insert(fid);
                                        }
                                    }
                                }
                            }
                        }

                    }

                    ui.add_space(secGap);

                    let isTransient = activeSolver.is_some_and(|s| s.timeMode == "transient");
                    let endUnit = if isTransient { "s" } else { "it" };
                    let solveAccent = physAccent;
                    let pKey = activeSolver
                        .map(|s| s.pressureField.as_str())
                        .unwrap_or("p");
                    let algoName = activeSolver
                        .map(|s| s.algorithm.as_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("SIMPLE");
                    let solverBadge = format!("{} · {algoName}", setup.solverId);
                    let solverHeaderBadge = meshCtx.hasCaseDir.then_some(solverBadge.as_str());

                    let solverStatusChip = if solverRunning {
                        if setup.controlDict.runTimeModifiable {
                            Some(("Hot-Tune Only", ChipTone::Ok))
                        } else {
                            Some(("Locked", ChipTone::Warn))
                        }
                    } else {
                        None
                    };
                    if sectionHeaderRowWithMenu(
                        ui,
                        tokens,
                        &mut treeState.solveCtrlOpen,
                        SvgIcon::Cog,
                        solveAccent,
                        "Solver",
                        solverHeaderBadge,
                        solverStatusChip,
                        |ui, cm| {
                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                uiKit::rowLabel(ui, tokens, rm, "SOLVER", solveAccent, true, false, false);
                                if let Some(b) = solverHeaderBadge {
                                    uiKit::chip(ui, tokens, rm, b, ChipTone::Muted);
                                }
                            });
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::FileCode),
                                    ..uiKit::MenuItem::new("Discretization Schemes (fvSchemes)...")
                                },
                            ) {
                                events.openInspectorTarget = Some(InspectorTarget::SolverSchemes);
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Cpu),
                                    ..uiKit::MenuItem::new("Linear Solvers & Relaxation (fvSolution)...")
                                },
                            ) {
                                events.openInspectorTarget = Some(InspectorTarget::SolverSolution);
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Activity),
                                    ..uiKit::MenuItem::new("Residual Control...")
                                },
                            ) {
                                events.openInspectorTarget = Some(InspectorTarget::SolverResidual);
                            }
                        },
                    ) {
                        let cat = &schema.solveCatalog;

                        treeLeafRow(ui, tokens, &[], false, solveAccent, |ui, m| {
                            uiKit::rowLabel(
                                ui,
                                tokens,
                                m,
                                "Application",
                                tokens.textPrimary,
                                false,
                                false,
                                false,
                            );
                            ui.add_enabled_ui(!solverRunning, |ui| {
                            let curApp = setup.solverId.clone();
                            uiKit::dropdown(
                                ui,
                                tokens,
                                m,
                                "tree_solver_app_dd",
                                &curApp,
                                DropdownWidth::FitContent { maxW: ddMaxW },
                                |ui, dm| {
                                    for s in &schema.solvers {
                                        if uiKit::dropdownItem(
                                            ui,
                                            tokens,
                                            dm,
                                            setup.solverId == s.id,
                                            &s.id,
                                        ) {
                                            setup.solverId = s.id.clone();
                                            setup.deltaT = s.defaultDeltaT;
                                            setup.endTime = s.defaultEndTime;
                                            setup.writeInterval = s.defaultWriteInterval;
                                            SolverConstraintEngine::propagate(
                                                setup,
                                                schema,
                                                Some(ofCapabilities),
                                                ConstraintOrigin::ApplicationChanged,
                                            );
                                            events.dirtyMask = crate::app::CaseDirtyMask::all();
                                            events.materialChanged = true;
                                        }
                                    }
                                },
                            );
                            });
                        });


                        let divUSchemeFull = setup
                            .fvSchemes
                            .divSchemes
                            .get("div(phi,U)")
                            .cloned()
                            .unwrap_or_else(|| {
                                cat.divVelocitySchemes
                                    .first()
                                    .cloned()
                                    .unwrap_or_else(|| "bounded Gauss linearUpwind grad(U)".into())
                            });
                        let divUShort = if divUSchemeFull.contains("linearUpwind") {
                            "linearUpwind"
                        } else if divUSchemeFull.contains("limitedLinear") {
                            "limitedLinear"
                        } else if divUSchemeFull.contains("LUST") {
                            "LUST"
                        } else if divUSchemeFull.contains("upwind") {
                            "upwind"
                        } else {
                            divUSchemeFull.as_str()
                        };
                        let schemesBadge = format!("{} · {divUShort}", setup.fvSchemes.ddtDefault);
                        if subBranchRowWithMenu(
                            ui,
                            tokens,
                            &mut treeState.solveSchemesSubOpen,
                            false,
                            SvgIcon::FileCode,
                            solveAccent,
                            "Schemes",
                            Some(&schemesBadge),
                            |ui, cm| {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::FileCode),
                                        ..uiKit::MenuItem::new("Open fvSchemes Editor...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::SolverSchemes);
                                }
                            },
                        ) {
                            treeLeafRow(ui, tokens, &[true], false, solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Time", tokens.textMuted, false, false, false);
                                let cur = setup.fvSchemes.ddtDefault.clone();
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    m,
                                    "tree_sch_ddt_dd",
                                    &cur,
                                    DropdownWidth::FitContent { maxW: ddMaxW },
                                    |ui, dm| {
                                        for opt in &cat.ddtSchemes {
                                            let allowed = SolverConstraintEngine::isDdtAllowed(isTransient, opt);
                                            if uiKit::dropdownItemEnabled(
                                                ui,
                                                tokens,
                                                dm,
                                                setup.fvSchemes.ddtDefault == *opt,
                                                allowed,
                                                opt,
                                            ) {
                                                setup.fvSchemes.ddtDefault = opt.clone();
                                                SolverConstraintEngine::propagate(
                                                    setup,
                                                    schema,
                                                    Some(ofCapabilities),
                                                    ConstraintOrigin::DdtChanged,
                                                );
                                                events.dirtyMask.fvSchemes = true;
                                            }
                                        }
                                    },
                                );
                            });
                            treeLeafRow(ui, tokens, &[true], false, solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Gradient", tokens.textMuted, false, false, false);
                                let curGrad = setup.fvSchemes.gradDefault.clone();
                                let gradShort = if curGrad.starts_with("cellLimited Gauss linear") {
                                    curGrad.replacen("cellLimited Gauss linear", "cellLimited", 1)
                                } else if curGrad.starts_with("cellMDLimited Gauss linear") {
                                    curGrad.replacen("cellMDLimited Gauss linear", "cellMDLimited", 1)
                                } else if curGrad.starts_with("faceLimited Gauss linear") {
                                    curGrad.replacen("faceLimited Gauss linear", "faceLimited", 1)
                                } else {
                                    curGrad.clone()
                                };
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    m,
                                    "tree_sch_grad_dd",
                                    &gradShort,
                                    DropdownWidth::FitContent { maxW: ddMaxW },
                                    |ui, dm| {
                                        for opt in &cat.gradSchemes {
                                            if uiKit::dropdownItem(ui, tokens, dm, setup.fvSchemes.gradDefault == *opt, opt) {
                                                setup.fvSchemes.gradDefault = opt.clone();
                                                events.dirtyMask.fvSchemes = true;
                                            }
                                        }
                                    },
                                );
                            });
                            treeLeafRow(ui, tokens, &[true], false, solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Velocity", tokens.textMuted, false, false, false);
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    m,
                                    "tree_sch_divu_dd",
                                    divUShort,
                                    DropdownWidth::FitContent { maxW: ddMaxW },
                                    |ui, dm| {
                                        for opt in &cat.divVelocitySchemes {
                                            if uiKit::dropdownItem(ui, tokens, dm, divUSchemeFull == *opt, opt) {
                                                setup.fvSchemes.divSchemes.insert("div(phi,U)".into(), opt.clone());
                                                events.dirtyMask.fvSchemes = true;
                                            }
                                        }
                                    },
                                );
                            });
                            treeLeafRow(ui, tokens, &[true], true, solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Surface Normal", tokens.textMuted, false, false, false);
                                let cur = setup.fvSchemes.snGradDefault.clone();
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    m,
                                    "tree_sch_sngrad_dd",
                                    &cur,
                                    DropdownWidth::FitContent { maxW: ddMaxW },
                                    |ui, dm| {
                                        for opt in &cat.snGradSchemes {
                                            if uiKit::dropdownItem(ui, tokens, dm, setup.fvSchemes.snGradDefault == *opt, opt) {
                                                setup.fvSchemes.snGradDefault = opt.clone();
                                                SolverConstraintEngine::propagate(
                                                    setup,
                                                    schema,
                                                    Some(ofCapabilities),
                                                    ConstraintOrigin::SnGradChanged,
                                                );
                                                events.dirtyMask.fvSchemes = true;
                                            }
                                        }
                                    },
                                );
                            });
                        }


                        let pSolName = setup
                            .fvSolution
                            .solvers
                            .get(pKey)
                            .map(|c| c.solver.clone())
                            .unwrap_or_else(|| "GAMG".into());
                        let solBadge = format!("{algoName} · {pSolName}");
                        if subBranchRowWithMenu(
                            ui,
                            tokens,
                            &mut treeState.solveSolutionSubOpen,
                            false,
                            SvgIcon::Cpu,
                            solveAccent,
                            "Solution",
                            Some(&solBadge),
                            |ui, cm| {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Cpu),
                                        ..uiKit::MenuItem::new("Open fvSolution Editor...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::SolverSolution);
                                }
                            },
                        ) {
                            treeLeafRow(ui, tokens, &[true], false, solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Pressure Solver", tokens.textMuted, false, false, false);
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    m,
                                    "tree_sol_p_dd",
                                    &pSolName,
                                    DropdownWidth::FitContent { maxW: ddMaxW },
                                    |ui, dm| {
                                        for opt in &cat.linearSolvers {
                                            let allowed = SolverConstraintEngine::isLinearSolverAllowed(
                                                pKey,
                                                &setup.solverId,
                                                opt,
                                                Some(ofCapabilities),
                                            );
                                            if uiKit::dropdownItemEnabled(ui, tokens, dm, pSolName == *opt, allowed, opt) {
                                                let entry = setup
                                                    .fvSolution
                                                    .solvers
                                                    .entry(pKey.to_string())
                                                    .or_insert_with(freeFOAMProtocol::LinearSolverConfig::defaultPressure);
                                                entry.solver = opt.clone();
                                                SolverConstraintEngine::propagate(
                                                    setup,
                                                    schema,
                                                    Some(ofCapabilities),
                                                    ConstraintOrigin::LinearSolverChanged(pKey.to_string()),
                                                );
                                                events.dirtyMask.fvSolution = true;
                                            }
                                        }
                                    },
                                );
                            });
                            let uSolName = setup
                                .fvSolution
                                .solvers
                                .get("U")
                                .map(|c| c.solver.clone())
                                .unwrap_or_else(|| "PBiCGStab".into());
                            treeLeafRow(ui, tokens, &[true], false, solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Transport Solver", tokens.textMuted, false, false, false);
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    m,
                                    "tree_sol_u_dd",
                                    &uSolName,
                                    DropdownWidth::FitContent { maxW: ddMaxW },
                                    |ui, dm| {
                                        for opt in &cat.linearSolvers {
                                            let allowed = SolverConstraintEngine::isLinearSolverAllowed(
                                                "U",
                                                &setup.solverId,
                                                opt,
                                                Some(ofCapabilities),
                                            );
                                            if uiKit::dropdownItemEnabled(ui, tokens, dm, uSolName == *opt, allowed, opt) {
                                                SolverConstraintEngine::propagate(
                                                    setup,
                                                    schema,
                                                    Some(ofCapabilities),
                                                    ConstraintOrigin::TransportSolverChanged(opt.clone()),
                                                );
                                                events.dirtyMask.fvSolution = true;
                                            }
                                        }
                                    },
                                );
                            });
                            treeLeafRow(ui, tokens, &[true], false, solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Non-Ortho Loops", tokens.textMuted, false, false, false);
                                if uiKit::dragUsize(ui, tokens, m, &mut setup.nNonOrthoCorrectors, 0..=10, "", "", "") {
                                    SolverConstraintEngine::propagate(
                                        setup,
                                        schema,
                                        Some(ofCapabilities),
                                        ConstraintOrigin::NonOrthoChanged,
                                    );
                                    events.dirtyMask.fvSolution = true;
                                }
                            });
                            if algoName == "SIMPLE" {
                                treeLeafRow(ui, tokens, &[true], true, solveAccent, |ui, m| {
                                    uiKit::rowLabel(ui, tokens, m, "Consistent", tokens.textMuted, false, false, false);
                                    let lbl = if setup.fvSolution.consistent { "ON" } else { "OFF" };
                                    if uiKit::toggleChip(
                                        ui,
                                        tokens,
                                        m,
                                        lbl,
                                        setup.fvSolution.consistent,
                                        tokens.accent,
                                        "",
                                    )
                                    .clicked()
                                    {
                                        setup.fvSolution.consistent = !setup.fvSolution.consistent;
                                        SolverConstraintEngine::propagate(
                                            setup,
                                            schema,
                                            Some(ofCapabilities),
                                            ConstraintOrigin::SimpleConsistentChanged,
                                        );
                                        events.dirtyMask.fvSolution = true;
                                    }
                                });
                            } else {
                                treeLeafRow(ui, tokens, &[true], true, solveAccent, |ui, m| {
                                    uiKit::rowLabel(ui, tokens, m, "Outer Loops", tokens.textMuted, false, false, false);
                                    let mut nOut = setup.fvSolution.nOuterCorrectors as usize;
                                    if uiKit::dragUsize(ui, tokens, m, &mut nOut, 1..=100, "", "", "") {
                                        setup.fvSolution.nOuterCorrectors = nOut as u32;
                                        events.dirtyMask.fvSolution = true;
                                    }
                                });
                            }
                        }


                        let mut pRes = setup.residualTargets.get(pKey).copied().unwrap_or(1e-4);
                        let mut uRes = setup.residualTargets.get("U").copied().unwrap_or(1e-4);
                        let resBadge = format!("{pKey} {pRes:.0e} · U {uRes:.0e}");
                        if subBranchRowWithMenu(
                            ui,
                            tokens,
                            &mut treeState.solveResidualSubOpen,
                            true,
                            SvgIcon::Activity,
                            solveAccent,
                            "Residual",
                            Some(&resBadge),
                            |ui, cm| {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Activity),
                                        ..uiKit::MenuItem::new("Open Residual Control...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::SolverResidual);
                                }
                            },
                        ) {
                            let activeFields = schema.resolveActiveFields(&setup.solverId, &setup.turbulenceId);
                            let extraTurb: Vec<String> = activeFields
                                .iter()
                                .map(|f| f.id.clone())
                                .filter(|id| {
                                    id != pKey
                                        && id != "U"
                                        && !matches!(id.as_str(), "nut" | "alphat")
                                })
                                .collect();
                            treeLeafRow(ui, tokens, &[false], false, solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, &format!("Pressure ({pKey})"), tokens.textMuted, false, false, false);
                                if uiKit::dragF64(ui, tokens, m, &mut pRes, 1e-5, 1e-12..=1.0, "", "", 6, "") {
                                    setup.residualTargets.insert(pKey.to_string(), pRes);
                                    events.dirtyMask.fvSolution = true;
                                }
                            });
                            treeLeafRow(ui, tokens, &[false], extraTurb.is_empty(), solveAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Velocity (U)", tokens.textMuted, false, false, false);
                                if uiKit::dragF64(ui, tokens, m, &mut uRes, 1e-5, 1e-12..=1.0, "", "", 6, "") {
                                    setup.residualTargets.insert("U".to_string(), uRes);
                                    events.dirtyMask.fvSolution = true;
                                }
                            });
                            for (idx, tf) in extraTurb.iter().enumerate() {
                                let isLast = idx + 1 == extraTurb.len();
                                let mut tRes = setup.residualTargets.get(tf).copied().unwrap_or(1e-4);
                                let fieldLabel = match tf.as_str() {
                                    "k" | "omega" | "epsilon" | "nuTilda" => format!("Turbulence ({tf})"),
                                    "T" => "Temperature (T)".into(),
                                    "h" => "Enthalpy (h)".into(),
                                    "e" => "Energy (e)".into(),
                                    "alpha.water" => "Phase (alpha.water)".into(),
                                    other => other.to_string(),
                                };
                                treeLeafRow(ui, tokens, &[false], isLast, solveAccent, |ui, m| {
                                    uiKit::rowLabel(ui, tokens, m, &fieldLabel, tokens.textMuted, false, false, false);
                                    if uiKit::dragF64(ui, tokens, m, &mut tRes, 1e-5, 1e-12..=1.0, "", "", 6, "") {
                                        setup.residualTargets.insert(tf.clone(), tRes);
                                        events.dirtyMask.fvSolution = true;
                                    }
                                });
                            }
                        }
                    }

                    ui.add_space(secGap);

                    let runAccent = if solverRunning { tokens.ok } else { solveAccent };
                    let runIcon = if solverRunning {
                        SvgIcon::Activity
                    } else {
                        SvgIcon::Play
                    };
                    let runBadge = if solverRunning {
                        "Running".to_string()
                    } else if meshCtx.hasCaseDir {
                        format!("{} {endUnit} · {}c", setup.endTime as i64, setup.nProcs)
                    } else {
                        "No Case".to_string()
                    };
                    let runExtraChip: Option<(&str, ChipTone)> = if !solverRunning && meshCtx.decompStale {
                        Some(("Decomp Stale", ChipTone::Warn))
                    } else {
                        None
                    };
                    if sectionHeaderRowWithMenu(
                        ui,
                        tokens,
                        &mut treeState.runOpen,
                        runIcon,
                        runAccent,
                        "Run",
                        Some(&runBadge),
                        runExtraChip,
                        |ui, cm| {
                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                uiKit::rowLabel(ui, tokens, rm, "RUN", runAccent, true, false, false);
                                uiKit::chip(ui, tokens, rm, &runBadge, if solverRunning { ChipTone::Ok } else { ChipTone::Muted });
                            });
                            ui.separator();
                            if solverRunning {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Save),
                                        ..uiKit::MenuItem::new("Write & Stop Gracefully")
                                    },
                                ) {
                                    events.gracefulStopSolver = true;
                                }
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Stop),
                                        danger: true,
                                        ..uiKit::MenuItem::new("Force Stop Solver")
                                    },
                                ) {
                                    events.stopSolver = true;
                                }
                            } else {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Play),
                                        enabled: meshCtx.hasCaseDir,
                                        ..uiKit::MenuItem::new("Run Solver")
                                    },
                                ) {
                                    events.runSolver = true;
                                }
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Play),
                                        enabled: meshCtx.hasCaseDir,
                                        ..uiKit::MenuItem::new("Initialize Fields")
                                    },
                                ) {
                                    events.runInit = true;
                                }
                                ui.separator();
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Clock),
                                        ..uiKit::MenuItem::new("Control Settings...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::RunControl);
                                }
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Layers),
                                        ..uiKit::MenuItem::new("Parallel Settings...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::RunParallel);
                                }
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::CheckSquare),
                                        ..uiKit::MenuItem::new("Pre-Flight Check...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::ValidationReport);
                                }
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Layers),
                                        enabled: meshCtx.hasCaseDir,
                                        ..uiKit::MenuItem::new("ReconstructPar...")
                                    },
                                ) {
                                    events.reconstructPar = true;
                                }
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Download),
                                        ..uiKit::MenuItem::new("Export Case...")
                                    },
                                ) {
                                    events.exportCase = true;
                                }
                                ui.separator();
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Trash),
                                        enabled: meshCtx.hasCaseDir,
                                        danger: true,
                                        ..uiKit::MenuItem::new("Clean Time Directories (> 0)")
                                    },
                                ) {
                                    events.cleanTimeDirs = true;
                                }
                            }
                        },
                    ) {
                        let ctrlBadge = format!("{} {endUnit} \u{00B7} dt {}", freeFOAMProtocol::formatOpenFoamScalar(setup.endTime), freeFOAMProtocol::formatOpenFoamScalar(setup.deltaT));
                        if subBranchRowWithMenu(
                            ui,
                            tokens,
                            &mut treeState.solveControlSubOpen,
                            false,
                            SvgIcon::Clock,
                            runAccent,
                            "Control",
                            Some(&ctrlBadge),
                            |ui, cm| {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Clock),
                                        ..uiKit::MenuItem::new("Open Control Settings...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::RunControl);
                                }
                            },
                        ) {
                            treeLeafRow(ui, tokens, &[true], false, runAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "End Time", tokens.textMuted, false, false, false);
                                if uiKit::dragF64(
                                    ui,
                                    tokens,
                                    m,
                                    &mut setup.endTime,
                                    if isTransient { 0.1 } else { 10.0 },
                                    1e-6..=1e7,
                                    "",
                                    endUnit,
                                    2,
                                    "",
                                ) {
                                    events.dirtyMask.controlDict = true;
                                }
                            });
                            treeLeafRow(ui, tokens, &[true], false, runAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Time Step", tokens.textMuted, false, false, false);
                                let dtChanged = ui.add_enabled_ui(!solverRunning || setup.controlDict.runTimeModifiable, |ui| {
                                    uiKit::dragF64(
                                        ui,
                                        tokens,
                                        m,
                                        &mut setup.deltaT,
                                        if isTransient { 0.001 } else { 0.1 },
                                        1e-9..=1e4,
                                        "",
                                        if isTransient { "s" } else { "" },
                                        4,
                                        "",
                                    )
                                }).inner;
                                if dtChanged {
                                    events.dirtyMask.controlDict = true;
                                }
                            });
                            treeLeafRow(ui, tokens, &[true], true, runAccent, |ui, m| {
                                uiKit::rowLabel(ui, tokens, m, "Write Interval", tokens.textMuted, false, false, false);
                                if uiKit::dragF64(
                                    ui,
                                    tokens,
                                    m,
                                    &mut setup.writeInterval,
                                    if isTransient { 0.05 } else { 5.0 },
                                    1e-6..=1e7,
                                    "",
                                    "",
                                    2,
                                    "",
                                ) {
                                    events.dirtyMask.controlDict = true;
                                }
                            });
                        }


                        let parBadge = if matches!(
                            setup.decomposeMethod,
                            DecomposeMethod::Hierarchical | DecomposeMethod::Simple
                        ) {
                            let d = setup.decomposeDivisions.unwrap_or_else(|| {
                                let f = freeFOAMProtocol::autoFactorizeDecomp(setup.nProcs.max(1));
                                [f[0] as u32, f[1] as u32, f[2] as u32]
                            });
                            format!("{}c · {} {}×{}×{}", setup.nProcs, setup.decomposeMethod.label(), d[0], d[1], d[2])
                        } else {
                            format!("{}c · {}", setup.nProcs, setup.decomposeMethod.label())
                        };
                        if subBranchRowWithMenu(
                            ui,
                            tokens,
                            &mut treeState.solveParallelSubOpen,
                            false,
                            SvgIcon::Layers,
                            runAccent,
                            "Parallel",
                            Some(&parBadge),
                            |ui, cm| {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Layers),
                                        ..uiKit::MenuItem::new("Open Parallel Settings...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::RunParallel);
                                }
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Calculator),
                                        ..uiKit::MenuItem::new("CFD Calculators...")
                                    },
                                ) {
                                    events.openCalculators = true;
                                }
                            },
                        ) {
                            ui.add_enabled_ui(!solverRunning, |ui| {
                                treeLeafRow(ui, tokens, &[true], false, runAccent, |ui, m| {
                                    uiKit::rowLabel(ui, tokens, m, "MPI Cores", tokens.textMuted, false, false, false);
                                    if uiKit::dragUsize(ui, tokens, m, &mut setup.nProcs, 1..=2048, "", "", "") {
                                        SolverConstraintEngine::propagate(
                                            setup,
                                            schema,
                                            Some(ofCapabilities),
                                            ConstraintOrigin::NProcsChanged,
                                        );
                                        events.dirtyMask.decomposePar = true;
                                    }
                                });
                                treeLeafRow(ui, tokens, &[true], true, runAccent, |ui, m| {
                                    uiKit::rowLabel(ui, tokens, m, "Method", tokens.textMuted, false, false, false);
                                    if let Some(nextMethod) = uiKit::enumDropdown(
                                        ui,
                                        tokens,
                                        m,
                                        "tree_decomp_method_dd",
                                        setup.decomposeMethod,
                                        &DecomposeMethod::ALL,
                                        DecomposeMethod::label,
                                        DropdownWidth::FitContent { maxW: ddMaxW },
                                    ) {
                                        setup.decomposeMethod = nextMethod;
                                        SolverConstraintEngine::propagate(
                                            setup,
                                            schema,
                                            Some(ofCapabilities),
                                            ConstraintOrigin::DecomposeMethodChanged,
                                        );
                                        events.dirtyMask.decomposePar = true;
                                    }
                                });
                            });
                        }

                        treeLeafRow(ui, tokens, &[], false, runAccent, |ui, m| {
                            if uiKit::rowLabel(
                                ui,
                                tokens,
                                m,
                                "Initialization",
                                tokens.textPrimary,
                                false,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                events.openInspectorTarget =
                                    Some(InspectorTarget::InitialConditions);
                            }

                            ui.add_enabled_ui(!solverRunning, |ui| {
                                if let Some(nextInit) = uiKit::enumDropdown(
                                    ui,
                                    tokens,
                                    m,
                                    "tree_init_method_dd",
                                    setup.initMethod,
                                    &InitMethod::ALL,
                                    InitMethod::label,
                                    DropdownWidth::FitContent { maxW: ddMaxW },
                                ) {
                                    setup.initMethod = nextInit;
                                    events.dirtyMask.initialFields = true;
                                }
                            });
                        });

                        let errors = validationIssues
                            .iter()
                            .filter(|i| i.severity == ValidationSeverity::Error)
                            .count();
                        let warnings = validationIssues
                            .iter()
                            .filter(|i| i.severity == ValidationSeverity::Warning)
                            .count();
                        let (valDot, valTxt, valTone) = if !meshCtx.hasCaseDir {
                            (tokens.textMuted, "No Case".to_string(), ChipTone::Muted)
                        } else if errors > 0 {
                            (
                                tokens.err,
                                format!("{errors} err · {warnings} warn"),
                                ChipTone::Err,
                            )
                        } else if warnings > 0 {
                            (tokens.warn, format!("{warnings} warn"), ChipTone::Warn)
                        } else {
                            (tokens.ok, "Case Ready".to_string(), ChipTone::Ok)
                        };

                        treeLeafRow(ui, tokens, &[], true, valDot, |ui, m| {
                            if uiKit::rowLabel(
                                ui,
                                tokens,
                                m,
                                "Pre-Flight Check",
                                tokens.textPrimary,
                                false,
                                false,
                                true,
                            )
                            .clicked()
                            {
                                events.openInspectorTarget =
                                    Some(InspectorTarget::ValidationReport);
                            }
                            if uiKit::chip(ui, tokens, m, &valTxt, valTone).clicked() {
                                events.openInspectorTarget =
                                    Some(InspectorTarget::ValidationReport);
                            }
                        });
                    }

                    ui.add_space(secGap);


                    let postAccent = geomAccent;
                    let activeFoCount = setup.functionObjects.iter().filter(|f| f.active).count();
                    let postBadge = if activeFoCount > 0 {
                        format!("{activeFoCount} active")
                    } else if meshCtx.hasCaseDir {
                        "Ready".to_string()
                    } else {
                        "Idle".to_string()
                    };
                    if sectionHeaderRowWithMenu(
                        ui,
                        tokens,
                        &mut treeState.postOpen,
                        SvgIcon::Activity,
                        postAccent,
                        "Post-Processing",
                        Some(&postBadge),
                        None,
                        |ui, cm| {
                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                uiKit::rowLabel(ui, tokens, rm, "POST-PROCESSING", postAccent, true, false, false);
                                uiKit::chip(ui, tokens, rm, &postBadge, ChipTone::Muted);
                            });
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Play),
                                    enabled: meshCtx.hasCaseDir && !solverRunning,
                                    ..uiKit::MenuItem::new("Run Post-Process")
                                },
                            ) {
                                events.runPostProcess = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Activity),
                                    ..uiKit::MenuItem::new("Open Residuals Monitor")
                                },
                            ) {
                                events.openResiduals = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Layers),
                                    ..uiKit::MenuItem::new("Manage Function Objects...")
                                },
                            ) {
                                events.openInspectorTarget = Some(InspectorTarget::FunctionObjects);
                            }
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::ExternalLink),
                                    enabled: meshCtx.hasCaseDir,
                                    ..uiKit::MenuItem::new("Launch ParaView (case.foam)")
                                },
                            ) {
                                events.openParaview = true;
                            }
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Trash),
                                    enabled: meshCtx.hasCaseDir && !solverRunning,
                                    danger: true,
                                    ..uiKit::MenuItem::new("Clean Post-Processing Data")
                                },
                            ) {
                                events.cleanPostProcessing = true;
                            }
                        },
                    ) {
                        let foBadge = format!("{activeFoCount} active");
                        if subBranchRowWithMenu(
                            ui,
                            tokens,
                            &mut treeState.postFoSubOpen,
                            true,
                            SvgIcon::Activity,
                            postAccent,
                            "Function Objects",
                            Some(&foBadge),
                            |ui, cm| {
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(SvgIcon::Layers),
                                        ..uiKit::MenuItem::new("Manage Function Objects...")
                                    },
                                ) {
                                    events.openInspectorTarget = Some(InspectorTarget::FunctionObjects);
                                }
                            },
                        ) {
                            if setup.functionObjects.is_empty() {
                                treeLeafRow(ui, tokens, &[true], true, tokens.textMuted, |ui, m| {
                                    if uiKit::rowLabel(
                                        ui,
                                        tokens,
                                        m,
                                        "No monitors — click wrench to add",
                                        tokens.textMuted,
                                        false,
                                        false,
                                        true,
                                    )
                                    .clicked()
                                    {
                                        events.openInspectorTarget = Some(InspectorTarget::FunctionObjects);
                                    }
                                });
                            } else {
                                let foTotal = setup.functionObjects.len();
                                for (idx, fo) in setup.functionObjects.iter_mut().enumerate() {
                                    let isLast = idx + 1 == foTotal;
                                    treeLeafRow(ui, tokens, &[true], isLast, postAccent, |ui, m| {
                                        if uiKit::toggleChip(
                                            ui,
                                            tokens,
                                            m,
                                            if fo.active { "ON" } else { "OFF" },
                                            fo.active,
                                            tokens.accent,
                                            "",
                                        )
                                        .clicked()
                                        {
                                            fo.active = !fo.active;
                                            events.dirtyMask.controlDict = true;
                                        }
                                        if uiKit::rowLabel(
                                            ui,
                                            tokens,
                                            m,
                                            &fo.id,
                                            if fo.active { tokens.textPrimary } else { tokens.textMuted },
                                            false,
                                            !fo.active,
                                            true,
                                        )
                                        .clicked()
                                        {
                                            events.openFoId = Some(fo.id.clone());
                                            events.openInspectorTarget = Some(InspectorTarget::FunctionObjects);
                                        }
                                        uiKit::monoChip(ui, tokens, m, &fo.kind);
                                    });
                                }
                            }
                        }

                    }
                    if collapseAllRequested {
                        treeState.geomOpen = false;
                        treeState.namedPatchesOpen = false;
                        treeState.meshOpen = false;
                        treeState.meshRefinementsOpen = false;
                        treeState.meshLayersOpen = false;
                        treeState.meshPatchesOpen = false;
                        treeState.physicsOpen = false;
                        treeState.fluidOpen = false;
                        treeState.solveCtrlOpen = false;
                        treeState.runOpen = false;
                        treeState.postOpen = false;
                    }
                    ui.add_space(secGap);
                });

            treeState.treeScrollY = out.state.clamped_offset().y;
            treeState.treeContentH = out.content_size.y;
        });

    egui::Area::new(Id::unique("ff_floating_history_tree"))
        .order(Order::Middle)
        .fixed_pos(pos2(leftX, histTopY))
        .default_height(histH)
        .show(ctx, |ui| {
            ui.set_max_width(histMaxW);
            ui.set_min_height(histH);
            ui.set_max_height(histH);

            let mHist = UiMetrics::forUi(ui, UiDensity::Inline);
            let divRect = ui.available_rect_before_wrap();
            let divW = (histMaxW * 0.68).min(divRect.width().max(20.0 * x));
            ui.painter().line_segment(
                [
                    pos2(divRect.left(), divRect.top()),
                    pos2(divRect.left() + divW, divRect.top()),
                ],
                Stroke::new(1.0, tokens.border),
            );
            ui.add_space(x);

            uiKit::row(ui, UiDensity::Inline, |ui, m| {
                let (dotR, _) =
                    ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
                paintSvg(
                    ui.painter(),
                    Rect::from_center_size(dotR.center(), vec2(m.iconS, m.iconS)),
                    SvgIcon::History,
                    tokens.accent,
                );
                uiKit::rowLabel(
                    ui,
                    tokens,
                    m,
                    "CAD HISTORY",
                    tokens.textPrimary,
                    true,
                    false,
                    false,
                );
                uiKit::chip(
                    ui,
                    tokens,
                    m,
                    &format!("{}/{} active", rollbackIndex.min(history.len()), history.len()),
                    ChipTone::Muted,
                );
                if rollbackIndex < history.len()
                    && uiKit::pillBtn(
                        ui,
                        tokens,
                        m,
                        "Restore End",
                        None,
                        Some(tokens.accent),
                        "Move Rollback Bar back to latest operation",
                    )
                    .clicked()
                {
                    events.historyAction = Some(HistoryAction::RollbackTo(history.len()));
                }
            });
            ui.add_space(0.5 * x);

            let listH = (histH - mHist.rowH - 1.5 * x).max(mHist.rowH * 2.0);
            let out = egui::ScrollArea::vertical()
                .id_salt("ff_hist_scroll_area")
                .max_height(listH)
                .min_scrolled_height(listH)
                .auto_shrink([true, false])
                .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                .vertical_scroll_offset(treeState.histScrollY)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let total = history.len();
                    if total == 0 {
                        ui.add_space(x);
                        uiKit::row(ui, UiDensity::Inline, |ui, m| {
                            uiKit::rowLabel(
                                ui,
                                tokens,
                                m,
                                "No operations yet",
                                tokens.textMuted,
                                false,
                                false,
                                false,
                            );
                        });
                    }

                    let mut visibleRows: Vec<(usize, bool, bool, usize)> = Vec::new();
                    for (idx, op) in history.iter().enumerate() {
                        if let Some(pgid) = op.parentGroupId {
                            let parentExpanded = history
                                .iter()
                                .find(|p| p.id == pgid)
                                .is_some_and(|p| p.expanded);
                            if !parentExpanded {
                                continue;
                            }
                        }
                        let mut rbTarget = idx + 1;
                        if op.isGroup && !op.expanded {
                            for (cIdx, cand) in history.iter().enumerate().skip(idx + 1) {
                                if cand.parentGroupId == Some(op.id) {
                                    rbTarget = cIdx + 1;
                                }
                            }
                        }
                        visibleRows.push((idx, op.parentGroupId.is_some(), false, rbTarget));
                    }
                    let visLen = visibleRows.len();
                    for vIdx in 0..visLen {
                        let (idx, isChild, _, _) = visibleRows[vIdx];
                        if isChild {
                            let pgid = history[idx].parentGroupId;
                            let nextSameParent = visibleRows
                                .get(vIdx + 1)
                                .is_some_and(|(nIdx, _, _, _)| history[*nIdx].parentGroupId == pgid);
                            visibleRows[vIdx].2 = !nextSameParent;
                        } else {
                            let nextTopExists = visibleRows
                                .iter()
                                .skip(vIdx + 1)
                                .any(|(_, nChild, _, _)| !nChild);
                            visibleRows[vIdx].2 = !nextTopExists;
                        }
                    }

                    let mut topDisplayNum = 0usize;
                    if rollbackIndex == 0 && !visibleRows.is_empty() {
                        let barW = (histMaxW * 0.65).max(20.0 * x);
                        let (barR, _) =
                            ui.allocate_exact_size(vec2(barW, 1.5 * x), Sense::hover());
                        ui.painter().line_segment(
                            [
                                pos2(barR.left(), barR.center().y),
                                pos2(barR.right(), barR.center().y),
                            ],
                            Stroke::new(2.0, tokens.warn),
                        );
                    }
                    for (vIdx, &(idx, isChild, isLastInLevel, rbTarget)) in visibleRows.iter().enumerate() {
                        let op = &history[idx];
                        let rolledBack = idx >= rollbackIndex;
                        let inactive = op.suppressed || rolledBack;
                        if !isChild {
                            topDisplayNum += 1;
                        }
                        let parentHasMoreSiblings = if isChild {
                            visibleRows
                                .iter()
                                .skip(vIdx + 1)
                                .any(|(_, nChild, _, _)| !nChild)
                        } else {
                            false
                        };

                        let rowResp = uiKit::row(ui, UiDensity::Inline, |ui, m| {
                            if isChild {
                                drawTreeGuides(ui, tokens, m, &[parentHasMoreSiblings], isLastInLevel);
                            } else {
                                drawTreeGuides(ui, tokens, m, &[], isLastInLevel);
                            }

                            let dotSide = (m.ctrlH * 0.34).round().max(1.5 * m.x);
                            let (dotR, _) = ui.allocate_exact_size(vec2(dotSide, m.ctrlH), Sense::hover());
                            let dotCol = if op.suppressed {
                                tokens.warn
                            } else if rolledBack {
                                withAlpha(tokens.textMuted, 8)
                            } else {
                                tokens.ok
                            };
                            ui.painter().circle_filled(dotR.center(), dotSide * 0.42, dotCol);

                            if op.isGroup
                                && paintChevron(ui, m, op.expanded, tokens.textMuted).clicked()
                            {
                                events.historyAction = Some(HistoryAction::ToggleGroupExpand(op.id));
                            }

                            if !isChild {
                                uiKit::rowLabel(
                                    ui,
                                    tokens,
                                    m,
                                    &format!("{topDisplayNum}."),
                                    tokens.textMuted,
                                    false,
                                    false,
                                    false,
                                );
                            }

                            let lbl = uiKit::rowLabel(
                                ui,
                                tokens,
                                m,
                                &op.label,
                                if inactive {
                                    tokens.textMuted
                                } else {
                                    tokens.textPrimary
                                },
                                op.isGroup,
                                op.suppressed,
                                true,
                            );
                            if lbl.clicked() && op.isGroup {
                                events.historyAction = Some(HistoryAction::ToggleGroupExpand(op.id));
                            }

                            let mut hit = lbl;
                            if !op.summary.is_empty() {
                                let sc = uiKit::rowLabel(ui, tokens, m, &op.summary, tokens.textMuted, false, op.suppressed, false);
                                hit = hit.union(sc);
                            }
                            if op.suppressed {
                                let supC = uiKit::chip(ui, tokens, m, "Sup", ChipTone::Warn);
                                hit = hit.union(supC);
                            }
                            hit
                        });

                        let isStartBlock = idx == 0 && op.opKind == "Import";
                        let stepHdr = format!("STEP #{} · {}", idx + 1, op.opKind);
                        uiKit::contextMenu(&rowResp, tokens, |ui, cm| {
                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                uiKit::rowLabel(ui, tokens, rm, &stepHdr, tokens.accent, true, false, false);
                                if op.suppressed {
                                    uiKit::chip(ui, tokens, rm, "Suppressed", ChipTone::Warn);
                                }
                            });
                            ui.separator();
                            if op.isGroup {
                                let (expTxt, expIco) = if op.expanded {
                                    ("Collapse Sketch", SvgIcon::ChevronRight)
                                } else {
                                    ("Expand Sketch", SvgIcon::ChevronDown)
                                };
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    cm,
                                    uiKit::MenuItem {
                                        icon: Some(expIco),
                                        ..uiKit::MenuItem::new(expTxt)
                                    },
                                ) {
                                    events.historyAction =
                                        Some(HistoryAction::ToggleGroupExpand(op.id));
                                }
                            }
                            let supTxt = if op.suppressed {
                                "Unsuppress Step"
                            } else {
                                "Suppress Step"
                            };
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Ban),
                                    enabled: !isStartBlock,
                                    ..uiKit::MenuItem::new(supTxt)
                                },
                            ) {
                                events.historyAction =
                                    Some(HistoryAction::ToggleSuppress(op.id));
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::UndoCad),
                                    ..uiKit::MenuItem::new("Roll Back To Here")
                                },
                            ) {
                                events.historyAction = Some(HistoryAction::RollbackTo(rbTarget));
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::UndoCad),
                                    ..uiKit::MenuItem::new("Roll Back Before This Step")
                                },
                            ) {
                                events.historyAction = Some(HistoryAction::RollbackTo(idx));
                            }
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::Trash),
                                    enabled: !isStartBlock,
                                    danger: true,
                                    ..uiKit::MenuItem::new("Delete Step")
                                },
                            ) {
                                events.historyAction = Some(HistoryAction::Delete(op.id));
                            }
                        });

                        let nextRbTarget = visibleRows
                            .get(vIdx + 1)
                            .map(|row| row.3)
                            .unwrap_or(total);
                        if rollbackIndex < total
                            && rollbackIndex > idx
                            && (rbTarget == rollbackIndex || rollbackIndex <= nextRbTarget && rbTarget >= rollbackIndex)
                        {
                            let barW = (histMaxW * 0.65).max(20.0 * x);
                            let (barR, _) =
                                ui.allocate_exact_size(vec2(barW, 1.5 * x), Sense::hover());
                            ui.painter().line_segment(
                                [
                                    pos2(barR.left(), barR.center().y),
                                    pos2(barR.right(), barR.center().y),
                                ],
                                Stroke::new(2.0, tokens.warn),
                            );
                        }
                    }
                    ui.add_space(2.0 * x);
                });

            treeState.histScrollY = out.state.clamped_offset().y;
            treeState.histContentH = out.content_size.y;
        });

    events
}

struct SharedBcRowResult {
    clicked: bool,
    doubleClicked: bool,
    hovered: bool,
    response: egui::Response,
}

#[allow(clippy::too_many_arguments)]
fn renderSharedBcRow(
    ui: &mut Ui,
    tokens: Tokens,
    name: &str,
    roleId: &str,
    color: [u8; 4],
    fieldBcs: &BTreeMap<String, FieldBcConfig>,
    isSelected: bool,
    isLast: bool,
    pField: &str,
    hasThermal: bool,
    schema: &PhysicsSchemaRegistry,
) -> SharedBcRowResult {
    let mut clicked = false;
    let mut doubleClicked = false;
    let mut hovered = false;
    let dotCol = crate::ui::theme::rgbBytes(color);
    let _ = schema;
    let hasVof = fieldBcs.contains_key("alpha.water");
    let summary = freeFOAMProtocol::summarizePatchBcCompact(roleId, fieldBcs, pField, hasThermal, hasVof);
    let mRow = UiMetrics::forUi(ui, UiDensity::Inline);
    let bgIdx = ui.painter().add(egui::Shape::Noop);
    let mut hitResp: Option<egui::Response> = None;
    let rowScope = ui.scope(|ui| {
        treeLeafRow(ui, tokens, &[true], isLast, dotCol, |ui, m| {
            let nameMaxW = (ui.available_width() * 0.56).max(m.ctrlH * 3.5);
            let nameResp = uiKit::marqueeLabel(
                ui,
                tokens,
                m,
                name,
                if isSelected { tokens.accent } else { tokens.textPrimary },
                isSelected,
                nameMaxW,
                true,
            );
            let sumResp = uiKit::chip(ui, tokens, m, &summary, ChipTone::Muted);
            if nameResp.double_clicked() || sumResp.double_clicked() {
                doubleClicked = true;
            } else if nameResp.clicked() {
                clicked = true;
            }
            if nameResp.hovered() || sumResp.hovered() {
                hovered = true;
            }
            hitResp = Some(nameResp.union(sumResp));
        });
    });
    if isSelected {
        ui.painter().set(
            bgIdx,
            egui::Shape::rect_filled(
                rowScope.response.rect,
                CornerRadius::same(mRow.radius),
                tokens.accentStep(3),
            ),
        );
    }
    let response = hitResp.unwrap_or(rowScope.response);
    SharedBcRowResult {
        clicked,
        doubleClicked,
        hovered,
        response,
    }
}



struct GroupRowResult {
    clicked: bool,
    rightClickedUnselected: bool,
    hovered: bool,
    colorChanged: bool,
    action: Option<TreeGroupAction>,
}

#[allow(clippy::too_many_arguments)]
fn namedGroupRow(
    ui: &mut Ui,
    tokens: Tokens,
    g: &mut NamedPatchGroup,
    palettes: &ColorPaletteRegistry,
    schema: &PhysicsSchemaRegistry,
    areaM2: f64,
    roleLabel: &str,
    isSel: bool,
    hasUnassigned: bool,
    isLast: bool,
    hasViewportSelection: bool,
    allGroups: &[(u32, String)],
    groupMeta: &[(u32, String, usize, f64)],
    multiSelIds: &[u32],
) -> GroupRowResult {
    let mut res = GroupRowResult {
        clicked: false,
        rightClickedUnselected: false,
        hovered: false,
        colorChanged: false,
        action: None,
    };

    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let bg = if isSel {
        tokens.accentStep(3)
    } else {
        Color32::TRANSPARENT
    };

    let gid = g.id;
    let _ = areaM2;
    let bgIdx = ui.painter().add(egui::Shape::Noop);
    let rowOut = ui.scope(|ui| {
        uiKit::row(ui, UiDensity::Inline, |ui, m| {
            ui.add_space(0.5 * m.x);
            if uiKit::eyeToggle(ui, tokens, m, g.visible).clicked() {
                res.action = Some(TreeGroupAction::ToggleVisible(gid));
            }

            drawTreeGuides(ui, tokens, m, &[hasUnassigned], isLast);

            if uiKit::colorSwatchPicker(
                ui,
                tokens,
                m,
                ("ng_swatch", gid),
                &mut g.color,
                palettes,
                "Click to change Named Patch color",
            ) {
                res.colorChanged = true;
            }

            let lblCol = if g.suppressed || !g.visible {
                tokens.textMuted
            } else if isSel {
                tokens.accent
            } else {
                tokens.textPrimary
            };
            let lbl = uiKit::rowLabel(
                ui,
                tokens,
                m,
                &g.name,
                lblCol,
                isSel,
                g.suppressed,
                true,
            );
            let roleChip = uiKit::chip(ui, tokens, m, roleLabel, ChipTone::Muted);
            let mut hit = lbl.union(roleChip);
            if g.suppressed {
                let supChip = uiKit::chip(ui, tokens, m, "Sup", ChipTone::Warn);
                hit = hit.union(supChip);
            }
            hit
        })
    });
    let frameResp = rowOut.inner;
    if frameResp.clicked() {
        res.clicked = true;
    }
    if frameResp.secondary_clicked() && !isSel {
        res.rightClickedUnselected = true;
    }
    if bg != Color32::TRANSPARENT {
        ui.painter().set(
            bgIdx,
            egui::Shape::rect_filled(rowOut.response.rect, CornerRadius::same(m.radius), bg),
        );
    }

    if frameResp.hovered() || rowOut.response.hovered() {
        res.hovered = true;
    }

    let batchActive = multiSelIds.len() > 1 && multiSelIds.contains(&gid);
    let activeIds: Vec<u32> = if batchActive {
        multiSelIds.to_vec()
    } else {
        vec![gid]
    };
    let mut totalBatchFaces = 0usize;
    let mut totalBatchArea = 0.0f64;
    let mut commonRoleId: Option<&str> = None;
    let mut roleMixed = false;
    for (id, rId, nf, a) in groupMeta {
        if activeIds.contains(id) {
            totalBatchFaces += *nf;
            totalBatchArea += *a;
            match commonRoleId {
                None => commonRoleId = Some(rId.as_str()),
                Some(prev) if prev != rId.as_str() => roleMixed = true,
                _ => {}
            }
        }
    }
    if roleMixed {
        commonRoleId = None;
    }

    uiKit::contextMenu(&frameResp, tokens, |ui, cm| {
        let headerTitle = if batchActive {
            format!("{} Selected Patches", activeIds.len())
        } else {
            g.name.clone()
        };
        let faceBadge = format!("{}f · {:.2} m²", totalBatchFaces, totalBatchArea.max(0.0));
        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
            uiKit::marqueeLabel(ui, tokens, rm, &headerTitle, tokens.accent, true, rm.ctrlH * 6.8, false);
            uiKit::chip(ui, tokens, rm, &faceBadge, ChipTone::Muted);
        });
        ui.separator();
        if !batchActive
            && uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::PencilSketch),
                    ..uiKit::MenuItem::new("Rename...")
                },
            )
        {
            res.action = Some(TreeGroupAction::Rename(gid));
        }
        if !batchActive
            && uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Cog),
                    ..uiKit::MenuItem::new("Properties / Edit Faces...")
                },
            )
        {
            res.action = Some(TreeGroupAction::Inspect(gid));
        }
        let selFacesLbl = if batchActive {
            format!("Select All Faces ({totalBatchFaces}f)")
        } else {
            "Select All Faces".to_string()
        };
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::BoxSelect),
                ..uiKit::MenuItem::new(&selFacesLbl)
            },
        ) {
            if batchActive {
                res.action = Some(TreeGroupAction::SelectMany(activeIds.clone()));
            } else {
                res.action = Some(TreeGroupAction::Select(gid));
            }
        }
        ui.separator();
        let roleMenuLbl = if batchActive {
            format!("Change CFD Role ({})", activeIds.len())
        } else {
            "Change CFD Role".to_string()
        };
        uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::Tag), &roleMenuLbl, |ui, sm| {
            for role in &schema.roles {
                if uiKit::menuItem(
                    ui,
                    tokens,
                    sm,
                    uiKit::MenuItem {
                        checked: Some(commonRoleId == Some(role.id.as_str())),
                        ..uiKit::MenuItem::new(&role.label)
                    },
                ) {
                    res.action = Some(TreeGroupAction::SetRoleMany(activeIds.clone(), role.id.clone()));
                }
            }
        });
        if batchActive {
            let mergeLbl = format!("Merge {} Patches", activeIds.len());
            let nonSelOthers: Vec<&(u32, String)> = allGroups
                .iter()
                .filter(|(id, _)| !activeIds.contains(id))
                .collect();
            let intoSelfSources: Vec<u32> = activeIds.iter().copied().filter(|&id| id != gid).collect();
            uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::Layers), &mergeLbl, |ui, sm| {
                let selfLbl = format!("Merge {} into \"{}\"", activeIds.len(), g.name);
                if uiKit::menuItem(
                    ui,
                    tokens,
                    sm,
                    uiKit::MenuItem {
                        icon: Some(SvgIcon::Layers),
                        ..uiKit::MenuItem::new(&selfLbl)
                    },
                ) {
                    res.action = Some(TreeGroupAction::MergeManyInto {
                        sourceIds: intoSelfSources.clone(),
                        targetId: gid,
                    });
                }
                let newLbl = format!("Merge {} into New Patch...", activeIds.len());
                if uiKit::menuItem(
                    ui,
                    tokens,
                    sm,
                    uiKit::MenuItem {
                        icon: Some(SvgIcon::FilePlus),
                        ..uiKit::MenuItem::new(&newLbl)
                    },
                ) {
                    res.action = Some(TreeGroupAction::RequestMergeIntoNew(activeIds.clone()));
                }
                if !nonSelOthers.is_empty() {
                    ui.separator();
                    for (targetId, targetName) in &nonSelOthers {
                        if uiKit::menuItem(ui, tokens, sm, uiKit::MenuItem::new(targetName)) {
                            res.action = Some(TreeGroupAction::MergeManyInto {
                                sourceIds: activeIds.clone(),
                                targetId: *targetId,
                            });
                        }
                    }
                }
            });
        } else {
            let others: Vec<&(u32, String)> = allGroups.iter().filter(|(id, _)| *id != gid).collect();
            if !others.is_empty() {
                uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::Layers), "Merge Into", |ui, sm| {
                    for (targetId, targetName) in others {
                        if uiKit::menuItem(ui, tokens, sm, uiKit::MenuItem::new(targetName)) {
                            res.action = Some(TreeGroupAction::MergeInto {
                                sourceId: gid,
                                targetId: *targetId,
                            });
                        }
                    }
                });
            }
        }
        ui.separator();
        if batchActive {
            let nextVis = !g.visible;
            let lbl = if nextVis {
                format!("Show {} Selected Groups", activeIds.len())
            } else {
                format!("Hide {} Selected Groups", activeIds.len())
            };
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(if nextVis { SvgIcon::Eye } else { SvgIcon::EyeOff }),
                    ..uiKit::MenuItem::new(&lbl)
                },
            ) {
                res.action = Some(TreeGroupAction::SetVisibleMany(activeIds.clone(), nextVis));
            }
            let nextSup = !g.suppressed;
            let supLbl = if nextSup {
                format!("Suppress {} Selected Groups", activeIds.len())
            } else {
                format!("Unsuppress {} Selected Groups", activeIds.len())
            };
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Ban),
                    ..uiKit::MenuItem::new(&supLbl)
                },
            ) {
                res.action = Some(TreeGroupAction::SetSuppressMany(activeIds.clone(), nextSup));
            }
        } else {
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(if g.visible { SvgIcon::EyeOff } else { SvgIcon::Eye }),
                    ..uiKit::MenuItem::new(if g.visible { "Hide Group" } else { "Show Group" })
                },
            ) {
                res.action = Some(TreeGroupAction::ToggleVisible(gid));
            }
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Ban),
                    ..uiKit::MenuItem::new(if g.suppressed { "Unsuppress Group" } else { "Suppress Group" })
                },
            ) {
                res.action = Some(TreeGroupAction::ToggleSuppress(gid));
            }
            ui.separator();
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::FilePlus),
                    enabled: hasViewportSelection,
                    ..uiKit::MenuItem::new("Add Selected Faces")
                },
            ) {
                res.action = Some(TreeGroupAction::AddSelected(gid));
            }
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::X),
                    enabled: hasViewportSelection,
                    ..uiKit::MenuItem::new("Remove Selected Faces")
                },
            ) {
                res.action = Some(TreeGroupAction::RemoveSelected(gid));
            }
        }
        ui.separator();
        if batchActive {
            let delLbl = format!("Delete {} Selected Groups", activeIds.len());
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Trash),
                    danger: true,
                    ..uiKit::MenuItem::new(&delLbl)
                },
            ) {
                res.action = Some(TreeGroupAction::DeleteMany(activeIds.clone()));
            }
        } else if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Trash),
                danger: true,
                ..uiKit::MenuItem::new("Delete Group")
            },
        ) {
            res.action = Some(TreeGroupAction::Delete(gid));
        }
    });

    res
}

#[allow(clippy::too_many_arguments)]
fn drawLeftScrollbar(
    ctx: &egui::Context,
    id: &str,
    trackX: f32,
    topY: f32,
    viewH: f32,
    contentH: f32,
    scrollY: &mut f32,
    tokens: Tokens,
) {
    let maxScroll = (contentH - viewH).max(0.0);
    if maxScroll <= 1.0 {
        *scrollY = 0.0;
        return;
    }
    let interactH = uiKit::UiMetrics::forCtx(ctx, uiKit::UiDensity::Inline).ctrlH;
    let trackW = (interactH * 0.45).max(6.0);
    egui::Area::new(Id::unique(id))
        .order(Order::Foreground)
        .fixed_pos(pos2(trackX, topY))
        .show(ctx, |ui| {
            let (trackRect, resp) =
                ui.allocate_exact_size(vec2(trackW, viewH), Sense::click_and_drag());
            let ratio = (viewH / contentH.max(1.0)).clamp(0.10, 1.0);
            let thumbH = (viewH * ratio).max(interactH * 1.3);
            let travel = (viewH - thumbH).max(1.0);
            let frac = (*scrollY / maxScroll).clamp(0.0, 1.0);
            let thumbY = trackRect.top() + frac * travel;
            let thumbRect = Rect::from_min_size(
                pos2(trackRect.left() + 1.5, thumbY),
                vec2(trackW - 3.0, thumbH),
            );

            ui.painter().rect_filled(
                Rect::from_min_size(
                    pos2(trackRect.left() + 2.5, trackRect.top()),
                    vec2(3.0, viewH),
                ),
                2.0,
                withAlpha(tokens.border, 3),
            );
            let thumbCol = if resp.dragged() {
                tokens.accent
            } else if resp.hovered() {
                withAlpha(tokens.textPrimary, 14)
            } else {
                withAlpha(tokens.textMuted, 10)
            };
            ui.painter().rect_filled(thumbRect, 2.5, thumbCol);

            if resp.dragged() {
                let dy = resp.drag_delta().y;
                *scrollY = (*scrollY + (dy / travel) * maxScroll).clamp(0.0, maxScroll);
            } else if resp.clicked()
                && let Some(pos) = resp.interact_pointer_pos()
            {
                let targetFrac =
                    ((pos.y - trackRect.top() - thumbH * 0.5) / travel).clamp(0.0, 1.0);
                *scrollY = targetFrac * maxScroll;
            }
        });
}

fn paintChevron(ui: &mut Ui, m: UiMetrics, open: bool, color: Color32) -> egui::Response {
    let w = (m.ctrlH * 0.68).round().max(3.0 * m.x);
    let ico = (m.ctrlH * 0.52).round().max(2.5 * m.x);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, m.ctrlH), Sense::click());
    let icon = if open {
        SvgIcon::ChevronDown
    } else {
        SvgIcon::ChevronRight
    };
    paintSvg(
        ui.painter(),
        Rect::from_center_size(rect.center(), vec2(ico, ico)),
        icon,
        color,
    );
    resp
}

#[allow(clippy::too_many_arguments)]
fn sectionHeaderRowWithMenu(
    ui: &mut Ui,
    tokens: Tokens,
    open: &mut bool,
    icon: SvgIcon,
    accent: Color32,
    title: &str,
    badge: Option<&str>,
    extraChip: Option<(&str, ChipTone)>,
    addContextMenu: impl FnOnce(&mut Ui, UiMetrics),
) -> bool {
    let hitResp = uiKit::row(ui, UiDensity::Inline, |ui, m| {
        let chevResp = paintChevron(ui, m, *open, tokens.textMuted);
        let icS = (m.ctrlH * 0.72).round().max(3.25 * m.x);
        let (iconR, iconResp) = ui.allocate_exact_size(vec2(icS, m.ctrlH), Sense::click());
        paintSvg(
            ui.painter(),
            Rect::from_center_size(iconR.center(), vec2(icS, icS)),
            icon,
            accent,
        );

        let hdrM = UiMetrics {
            fontSz: (m.fontSz * 1.12).min(15.0),
            ..m
        };
        let lblResp = uiKit::rowLabel(
            ui,
            tokens,
            hdrM,
            title,
            tokens.textPrimary,
            true,
            false,
            true,
        );
        let mut hit = chevResp.union(iconResp).union(lblResp);
        if let Some(b) = badge {
            hit = hit.union(uiKit::chip(ui, tokens, m, b, ChipTone::Muted));
        }
        if let Some((lbl, tone)) = extraChip {
            hit = hit.union(uiKit::chip(ui, tokens, m, lbl, tone));
        }
        hit
    });
    if hitResp.clicked() {
        *open = !*open;
    }
    uiKit::contextMenu(&hitResp, tokens, addContextMenu);
    *open
}

#[allow(clippy::too_many_arguments)]
fn meshGutterSpacer(ui: &mut Ui, m: UiMetrics) {
    let _ = ui.allocate_exact_size(vec2(m.ctrlH, m.ctrlH), Sense::hover());
}

#[allow(clippy::too_many_arguments)]
fn meshSubBranchRow(
    ui: &mut Ui,
    tokens: Tokens,
    open: &mut bool,
    isLast: bool,
    icon: SvgIcon,
    accent: Color32,
    title: &str,
    summary: Option<&str>,
) -> bool {
    let mut toggled = false;
    uiKit::row(ui, UiDensity::Inline, |ui, m| {
        meshGutterSpacer(ui, m);
        drawTreeGuides(ui, tokens, m, &[], isLast);
        if paintChevron(ui, m, *open, tokens.textMuted).clicked() {
            toggled = true;
        }
        let icS = (m.ctrlH * 0.62).round().max(2.9 * m.x);
        let (r, _) = ui.allocate_exact_size(vec2(icS, m.ctrlH), Sense::hover());
        paintSvg(
            ui.painter(),
            Rect::from_center_size(r.center(), vec2(icS, icS)),
            icon,
            accent,
        );
        if uiKit::rowLabel(ui, tokens, m, title, tokens.textPrimary, true, false, true).clicked() {
            toggled = true;
        }
        if let Some(s) = summary {
            if uiKit::rowLabel(ui, tokens, m, s, tokens.textMuted, false, false, true).clicked() {
                toggled = true;
            }
        }
    });
    if toggled {
        *open = !*open;
    }
    *open
}

#[allow(clippy::too_many_arguments)]
fn subBranchRowWithMenu(
    ui: &mut Ui,
    tokens: Tokens,
    open: &mut bool,
    isLast: bool,
    icon: SvgIcon,
    accent: Color32,
    title: &str,
    badge: Option<&str>,
    addContextMenu: impl FnOnce(&mut Ui, UiMetrics),
) -> bool {
    let hitResp = uiKit::row(ui, UiDensity::Inline, |ui, m| {
        drawTreeGuides(ui, tokens, m, &[], isLast);
        let chevResp = paintChevron(ui, m, *open, tokens.textMuted);
        let icS = (m.ctrlH * 0.62).round().max(2.9 * m.x);
        let (r, iconResp) = ui.allocate_exact_size(vec2(icS, m.ctrlH), Sense::click());
        paintSvg(
            ui.painter(),
            Rect::from_center_size(r.center(), vec2(icS, icS)),
            icon,
            accent,
        );
        let lblResp = uiKit::rowLabel(
            ui,
            tokens,
            m,
            title,
            tokens.textPrimary,
            true,
            false,
            true,
        );
        let mut hit = chevResp.union(iconResp).union(lblResp);
        if let Some(b) = badge {
            hit = hit.union(uiKit::chip(ui, tokens, m, b, ChipTone::Muted));
        }
        hit
    });
    if hitResp.clicked() {
        *open = !*open;
    }
    uiKit::contextMenu(&hitResp, tokens, addContextMenu);
    *open
}

struct BodyRowResult {
    clicked: bool,
    rightClickedUnselected: bool,
    eyeToggled: bool,
    supToggled: bool,
    renameClicked: bool,
    deleteClicked: bool,
    isolateClicked: bool,
    setVisMany: Option<(Vec<u32>, bool)>,
    setSupMany: Option<(Vec<u32>, bool)>,
    deleteMany: Option<Vec<u32>>,
}

#[allow(clippy::too_many_arguments)]
fn solidBodyRow(
    ui: &mut Ui,
    tokens: Tokens,
    bodyId: u32,
    bodyName: &str,
    stats: &str,
    isSurface: bool,
    visible: bool,
    suppressed: bool,
    isSel: bool,
    isLast: bool,
    multiSelIds: &[u32],
) -> BodyRowResult {
    let mut res = BodyRowResult {
        clicked: false,
        rightClickedUnselected: false,
        eyeToggled: false,
        supToggled: false,
        renameClicked: false,
        deleteClicked: false,
        isolateClicked: false,
        setVisMany: None,
        setSupMany: None,
        deleteMany: None,
    };
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let bgIdx = ui.painter().add(egui::Shape::Noop);
    let rowOut = ui.scope(|ui| {
        uiKit::row(ui, UiDensity::Inline, |ui, m| {
            ui.add_space(0.5 * m.x);
            if uiKit::eyeToggle(ui, tokens, m, visible).clicked() {
                res.eyeToggled = true;
            }

            drawTreeGuides(ui, tokens, m, &[], isLast);

            let bodyCol = if isSurface {
                tokens.ok
            } else {
                crate::ui::theme::WorkspaceTab::File.accent(tokens.dark)
            };
            let (swR, iconResp) =
                ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::click());
            paintSvg(
                ui.painter(),
                Rect::from_center_size(swR.center(), vec2(m.iconS, m.iconS)),
                if isSurface { SvgIcon::PlaneDatum } else { SvgIcon::Box },
                if suppressed || !visible {
                    tokens.textMuted
                } else {
                    bodyCol
                },
            );

            let lbl = uiKit::rowLabel(
                ui,
                tokens,
                m,
                bodyName,
                if !visible || suppressed {
                    tokens.textMuted
                } else if isSel {
                    tokens.accent
                } else {
                    tokens.textPrimary
                },
                isSel,
                !visible || suppressed,
                true,
            );
            let _ = stats;
            let mut hit = iconResp.union(lbl);
            if suppressed {
                hit = hit.union(uiKit::chip(ui, tokens, m, "Sup", ChipTone::Warn));
            }
            hit
        })
    });

    let hitResp = rowOut.inner;
    if hitResp.clicked() {
        res.clicked = true;
    }
    if hitResp.secondary_clicked() && !isSel {
        res.rightClickedUnselected = true;
    }
    if isSel {
        ui.painter().set(
            bgIdx,
            egui::Shape::rect_filled(rowOut.response.rect, CornerRadius::same(m.radius), tokens.accentStep(3)),
        );
    }

    let batchActive = multiSelIds.len() > 1 && multiSelIds.contains(&bodyId);
    uiKit::contextMenu(&hitResp, tokens, |ui, cm| {
        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
            let hdr = if batchActive { "SOLID BODIES" } else { bodyName };
            uiKit::rowLabel(ui, tokens, rm, hdr, tokens.accent, true, false, false);
            let badge = if batchActive {
                format!("{} selected", multiSelIds.len())
            } else if isSurface {
                "Surface".to_string()
            } else {
                "Solid".to_string()
            };
            uiKit::chip(
                ui,
                tokens,
                rm,
                &badge,
                if !batchActive && isSurface { ChipTone::Ok } else { ChipTone::Muted },
            );
        });
        ui.separator();
        if batchActive {
            let nextVis = !visible;
            let visLbl = if nextVis {
                format!("Show {} Selected Bodies", multiSelIds.len())
            } else {
                format!("Hide {} Selected Bodies", multiSelIds.len())
            };
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(if nextVis { SvgIcon::Eye } else { SvgIcon::EyeOff }),
                    ..uiKit::MenuItem::new(&visLbl)
                },
            ) {
                res.setVisMany = Some((multiSelIds.to_vec(), nextVis));
            }
            let nextSup = !suppressed;
            let supLbl = if nextSup {
                format!("Suppress {} Selected Bodies", multiSelIds.len())
            } else {
                format!("Unsuppress {} Selected Bodies", multiSelIds.len())
            };
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Ban),
                    ..uiKit::MenuItem::new(&supLbl)
                },
            ) {
                res.setSupMany = Some((multiSelIds.to_vec(), nextSup));
            }
            ui.separator();
            let delLbl = format!("Remove {} Selected Bodies", multiSelIds.len());
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Trash),
                    danger: true,
                    ..uiKit::MenuItem::new(&delLbl)
                },
            ) {
                res.deleteMany = Some(multiSelIds.to_vec());
            }
        } else {
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::BoxSelect),
                    ..uiKit::MenuItem::new("Isolate Body")
                },
            ) {
                res.isolateClicked = true;
            }
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(if visible { SvgIcon::EyeOff } else { SvgIcon::Eye }),
                    ..uiKit::MenuItem::new(if visible { "Hide Body" } else { "Show Body" })
                },
            ) {
                res.eyeToggled = true;
            }
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Ban),
                    ..uiKit::MenuItem::new(if suppressed { "Unsuppress Body" } else { "Suppress Body" })
                },
            ) {
                res.supToggled = true;
            }
            ui.separator();
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::PencilSketch),
                    ..uiKit::MenuItem::new("Rename Body...")
                },
            ) {
                res.renameClicked = true;
            }
            if uiKit::menuItem(
                ui,
                tokens,
                cm,
                uiKit::MenuItem {
                    icon: Some(SvgIcon::Trash),
                    danger: true,
                    ..uiKit::MenuItem::new("Remove Body from Scene")
                },
            ) {
                res.deleteClicked = true;
            }
        }
    });

    res
}

fn sketchCurvesRow(
    ui: &mut Ui,
    tokens: Tokens,
    curveCount: usize,
    isLast: bool,
) -> (bool, bool, bool) {
    let mut solidifyClicked = false;
    let mut projectClicked = false;
    let mut clearClicked = false;
    let badge = format!(
        "{curveCount} {}",
        if curveCount == 1 { "curve" } else { "curves" }
    );

    let resp = uiKit::row(ui, UiDensity::Inline, |ui, m| {
        ui.add_space(0.5 * m.x);
        drawTreeGuides(ui, tokens, m, &[], isLast);
        let (swR, _) = ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
        paintSvg(
            ui.painter(),
            Rect::from_center_size(swR.center(), vec2(m.iconS, m.iconS)),
            SvgIcon::SketchLine,
            tokens.accent,
        );
        let lbl = uiKit::rowLabel(
            ui,
            tokens,
            m,
            "Sketch Curves",
            tokens.textPrimary,
            false,
            false,
            true,
        );
        uiKit::chip(ui, tokens, m, &badge, ChipTone::Accent);
        lbl
    });

    uiKit::contextMenu(&resp, tokens, |ui, cm| {
        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
            uiKit::rowLabel(ui, tokens, rm, "SKETCH CURVES", tokens.accent, true, false, false);
            uiKit::chip(ui, tokens, rm, &badge, ChipTone::Accent);
        });
        ui.separator();
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::CheckSquare),
                ..uiKit::MenuItem::new("Solidify to Surface (3D)")
            },
        ) {
            solidifyClicked = true;
        }
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Layers),
                ..uiKit::MenuItem::new("Project / Imprint onto Solid")
            },
        ) {
            projectClicked = true;
        }
        ui.separator();
        if uiKit::menuItem(
            ui,
            tokens,
            cm,
            uiKit::MenuItem {
                icon: Some(SvgIcon::Trash),
                danger: true,
                ..uiKit::MenuItem::new("Clear Sketch Curves")
            },
        ) {
            clearClicked = true;
        }
    });

    (solidifyClicked, projectClicked, clearClicked)
}

fn treeLeafRow(
    ui: &mut Ui,
    tokens: Tokens,
    ancestorsContinue: &[bool],
    isLast: bool,
    dotColor: Color32,
    addContents: impl FnOnce(&mut Ui, UiMetrics),
) -> bool {
    uiKit::row(ui, UiDensity::Inline, |ui, m| {
        drawTreeGuides(ui, tokens, m, ancestorsContinue, isLast);
        let dotSide = (m.ctrlH * 0.34).round().max(1.5 * m.x);
        let (r, _) = ui.allocate_exact_size(vec2(dotSide, m.ctrlH), Sense::hover());
        ui.painter()
            .circle_filled(r.center(), dotSide * 0.44, dotColor);
        addContents(ui, m);
        ui.ui_contains_pointer()
    })
}

fn drawTreeGuides(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    ancestorsContinue: &[bool],
    isLast: bool,
) {
    let indentW = (m.x * 3.0).round().max(3.0 * m.x);
    uiKit::drawTreeGuides(ui, tokens, ancestorsContinue, isLast, m.ctrlH, indentW);
}
