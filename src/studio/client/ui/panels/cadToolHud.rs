use crate::cadToolState::{
    ActiveCadTool, CadToolState, CombineKind, CombinePrimitive, EnclosureShape, FillKind,
    MoveAxisMode, MoveKind, PatternKind, PrimitiveKind, PrimitiveRole, PullExtrudeType, PullKind,
    SelectionBucket, SketchEntity2D, SketchShapeKind, SketchSubOp, SnapKind, SplitPlanePreset,
};
use crate::gpu::camera::OrbitCamera;
use crate::selection::SceneTopologyCache;
use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::{Tokens, withAlpha};
use crate::ui::panels::viewportHud::paintDashedLine;
use crate::ui::uiKit::{self, ChipTone, UiDensity, UiMetrics};
use egui::{Align2, Color32, Id, Order, Pos2, Rect, Sense, Stroke, pos2, vec2};

#[derive(Default)]
pub struct CadHudEvents {
    pub completeTool: bool,
    pub cancelTool: bool,
    pub runCheckGeom: bool,
    pub applySeedBoundToSelection: bool,
    pub recomputeCavityFaces: bool,
    pub useSelectedFaceForSplit: bool,
    pub autoFitEnclosure: bool,
    pub gizmoInteracting: bool,
    pub liveDragStarted: bool,
    pub liveDragChanged: bool,
    pub liveDragCommitted: bool,
    pub liveValueEdited: bool,
    pub lookAtCompass: bool,
    pub clearSketch: bool,
    pub sketchOffset2D: bool,
    pub sketchFillet2D: bool,
    pub sketchTrim2D: bool,
    pub sketchBoolean2D: bool,
    pub sketchSectionFromBrep: bool,
    pub finishSolidifySketch: bool,
    pub compassOffsetDelta: f64,
}

pub struct CadHudContext<'a> {
    pub hasGeometry: bool,
    pub isTargetSurface: bool,
    pub selectedFace: u32,
    pub selectedFaceCount: usize,
    pub bodies: &'a [(u32, String)],
    pub modelBboxMin: [f32; 3],
    pub modelBboxMax: [f32; 3],
    pub hasModal: bool,
    pub toolPaletteRightReserve: f32,
    pub topology: &'a SceneTopologyCache,
}

pub(crate) fn projectRayOntoAxis3d(
    camera: &OrbitCamera,
    viewportRect: Rect,
    screenPos: [f32; 2],
    axisOrigin: glam::Vec3,
    axisDir: glam::Vec3,
) -> Option<f64> {
    let dir = axisDir.normalize_or_zero();
    if dir.length_squared() < 0.5 {
        return None;
    }
    let (rayOrig, rayDir) = camera.screenRay(
        screenPos,
        [viewportRect.left(), viewportRect.top()],
        [viewportRect.width(), viewportRect.height()],
    )?;
    let w = (rayOrig - axisOrigin).as_dvec3();
    let d1 = dir.as_dvec3();
    let d2 = rayDir.normalize_or_zero().as_dvec3();
    let a = d1.dot(d2);
    let denom = 1.0 - a * a;
    if denom < 0.02 {
        return None;
    }
    let t = (w.dot(d1) - a * w.dot(d2)) / denom;
    t.is_finite().then_some(t)
}

pub(crate) fn niceSnapStep(diag: f32, fine: bool) -> f64 {
    let raw = (diag as f64 * 0.002).max(1e-5);
    let exp = raw.log10().floor();
    let base = 10.0_f64.powf(exp);
    let frac = raw / base;
    let nice = if frac < 1.5 {
        1.0
    } else if frac < 3.5 {
        2.0
    } else if frac < 7.5 {
        5.0
    } else {
        10.0
    };
    let step = nice * base;
    if fine { step * 0.1 } else { step }
}

fn rayPlaneAngleRad(
    camera: &OrbitCamera,
    viewportRect: Rect,
    screenPos: [f32; 2],
    planeOrig: glam::Vec3,
    axis: glam::Vec3,
    basis1: glam::Vec3,
    basis2: glam::Vec3,
) -> Option<f64> {
    let n = axis.normalize_or_zero();
    if n.length_squared() < 0.5 {
        return None;
    }
    let (ro, rd) = camera.screenRay(
        screenPos,
        [viewportRect.left(), viewportRect.top()],
        [viewportRect.width(), viewportRect.height()],
    )?;
    let denom = rd.dot(n);
    if denom.abs() < 0.03 {
        return None;
    }
    let t = (planeOrig - ro).dot(n) / denom;
    if !t.is_finite() || t < 0.0 {
        return None;
    }
    let hit = ro + rd * t - planeOrig;
    let x = hit.dot(basis1) as f64;
    let y = hit.dot(basis2) as f64;
    if x * x + y * y < 1e-10 {
        return None;
    }
    Some(y.atan2(x))
}

fn toolIcon(tool: ActiveCadTool) -> SvgIcon {
    match tool {
        ActiveCadTool::Select => SvgIcon::Mouse,
        ActiveCadTool::SeedAndBound => SvgIcon::SeedBound,
        ActiveCadTool::Pull => SvgIcon::PullExtrude,
        ActiveCadTool::Move => SvgIcon::ArrowMove,
        ActiveCadTool::Fill => SvgIcon::FillPatch,
        ActiveCadTool::Combine => SvgIcon::Boolean,
        ActiveCadTool::SplitBody => SvgIcon::SplitBody,
        ActiveCadTool::SplitFace => SvgIcon::Split,
        ActiveCadTool::ShellOffset => SvgIcon::ShellOffset,
        ActiveCadTool::Enclosure => SvgIcon::Enclosure,
        ActiveCadTool::VolumeExtract => SvgIcon::VolumeExtract,
        ActiveCadTool::ShareTopology => SvgIcon::ShareTopo,
        ActiveCadTool::Repair => SvgIcon::StitchHeal,
        ActiveCadTool::CheckGeom => SvgIcon::CheckGeom,
        ActiveCadTool::Sketch2D => SvgIcon::PencilSketch,
        ActiveCadTool::Revolve => SvgIcon::Revolve,
        ActiveCadTool::PipeSweep => SvgIcon::PipeSweep,
        ActiveCadTool::Loft => SvgIcon::LoftSkin,
        ActiveCadTool::CreatePrimitive => SvgIcon::PrimitiveBox,
        ActiveCadTool::MirrorBody => SvgIcon::MirrorFlip,
        ActiveCadTool::PatternBody => SvgIcon::PatternGrid,
        ActiveCadTool::RemoveFaces => SvgIcon::Trash,
        ActiveCadTool::InterferenceCheck => SvgIcon::Interference,
        ActiveCadTool::ExactMeasure => SvgIcon::SketchLine,
    }
}

pub(crate) fn resolvePullAnchorAndNormal(
    state: &CadToolState,
    selectedFace: u32,
    topology: &SceneTopologyCache,
    modelBboxMin: [f32; 3],
    modelBboxMax: [f32; 3],
) -> ([f32; 3], [f32; 3], bool) {
    let wantEdge = state.activeTool == ActiveCadTool::Pull && !state.selectedEdgeIndices.is_empty();
    if state.gizmo.kernelFrameValid && state.gizmo.kernelIsEdge == wantEdge {
        let kn = glam::Vec3::from(state.gizmo.kernelNormal);
        if kn.length_squared() > 0.25 {
            return (state.gizmo.kernelAnchor, kn.normalize().to_array(), state.gizmo.kernelIsEdge);
        }
    }
    let bboxCenter = glam::Vec3::new(
        0.5 * (modelBboxMin[0] + modelBboxMax[0]),
        0.5 * (modelBboxMin[1] + modelBboxMax[1]),
        0.5 * (modelBboxMin[2] + modelBboxMax[2]),
    );
    if state.activeTool == ActiveCadTool::Pull && !state.selectedEdgeIndices.is_empty() {
        let mut midSum = glam::Vec3::ZERO;
        let mut normSum = glam::Vec3::ZERO;
        let mut count = 0usize;
        for &idx in &state.selectedEdgeIndices {
            let Some(seg) = topology.edgeSegments.get(idx) else {
                continue;
            };
            let a = glam::Vec3::from(seg.a);
            let b = glam::Vec3::from(seg.b);
            let mid = 0.5 * (a + b);
            let tangent = (b - a).normalize_or_zero();
            let nA = topology
                .faceNormals
                .get(&seg.faceIdA)
                .copied()
                .map(glam::Vec3::from)
                .unwrap_or(glam::Vec3::ZERO);
            let nB = topology
                .faceNormals
                .get(&seg.faceIdB)
                .copied()
                .map(glam::Vec3::from)
                .unwrap_or(glam::Vec3::ZERO);
            let mut bis = nA + nB;
            if tangent.length_squared() > 0.25 {
                bis -= tangent * bis.dot(tangent);
            }
            if bis.length_squared() < 1e-4 {
                bis = if nA.length_squared() > 1e-4 {
                    nA - tangent * nA.dot(tangent)
                } else {
                    let radial = mid - bboxCenter;
                    radial - tangent * radial.dot(tangent)
                };
            }
            if bis.length_squared() < 1e-4 {
                let up = if tangent.z.abs() < 0.9 { glam::Vec3::Z } else { glam::Vec3::X };
                bis = tangent.cross(up);
            }
            midSum += mid;
            normSum += bis.normalize_or_zero();
            count += 1;
        }
        if count > 0 {
            let avgMid = (midSum / count as f32).to_array();
            let avgNorm = if normSum.length_squared() > 1e-4 {
                normSum.normalize().to_array()
            } else {
                [0.0, 0.0, 1.0]
            };
            return (avgMid, avgNorm, true);
        }
    }
    if selectedFace != 0
        && let Some(&c) = topology.faceCentroids.get(&selectedFace)
    {
        let n = topology
            .faceNormals
            .get(&selectedFace)
            .copied()
            .map(|v| glam::Vec3::from(v).normalize_or_zero().to_array())
            .filter(|v| v[0] * v[0] + v[1] * v[1] + v[2] * v[2] > 0.25)
            .unwrap_or([0.0, 0.0, 1.0]);
        return (c, n, false);
    }
    if topology.faceCentroids.len() == 1
        && let Some((&fid, &c)) = topology.faceCentroids.iter().next()
    {
        let n = topology
            .faceNormals
            .get(&fid)
            .copied()
            .map(|v| glam::Vec3::from(v).normalize_or_zero().to_array())
            .filter(|v| v[0] * v[0] + v[1] * v[1] + v[2] * v[2] > 0.25)
            .unwrap_or([0.0, 0.0, 1.0]);
        return (c, n, false);
    }
    (bboxCenter.to_array(), [0.0, 0.0, 1.0], false)
}

fn anchorPointAndNormal(
    state: &CadToolState,
    hctx: &CadHudContext<'_>,
) -> ([f32; 3], [f32; 3], bool) {
    resolvePullAnchorAndNormal(
        state,
        hctx.selectedFace,
        hctx.topology,
        hctx.modelBboxMin,
        hctx.modelBboxMax,
    )
}

pub fn showCadToolHuds(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    camera: &OrbitCamera,
    state: &mut CadToolState,
    hctx: &CadHudContext<'_>,
) -> CadHudEvents {
    let mut ev = CadHudEvents::default();
    if viewportRect.width() < 260.0 || viewportRect.height() < 180.0 {
        return ev;
    }

    let m = UiMetrics::forCtx(ctx, UiDensity::Inline);

    if !state.activeTool.isInteractive() {
        drawEdgeHighlights(ctx, viewportRect, tokens, camera, state, hctx);
        if state.pickOriginPending {
            drawOriginSnapReticle(ctx, viewportRect, tokens, camera, state);
        }
        return ev;
    }

    if hctx.hasModal {
        return ev;
    }

    let activeTool = state.activeTool;
    let canDone = state.canCompleteWithContext(hctx.hasGeometry, hctx.selectedFaceCount, hctx.isTargetSurface);
    let dialogW = (viewportRect.width() * 0.25).clamp(320.0, 388.0);
    let dialogTopY = viewportRect.top() + m.x * 26.0;

    let subtitle = if activeTool == ActiveCadTool::Sketch2D {
        format!("{} · {} ent · SI [m]", state.compass.label, state.sketchSession.entities.len())
    } else if activeTool == ActiveCadTool::Pull && !state.selectedEdgeIndices.is_empty() {
        format!("{} Edge(s) · SI [m]", state.selectedEdgeIndices.len())
    } else if activeTool == ActiveCadTool::Pull && hctx.isTargetSurface {
        "Surface · SI [m]".to_string()
    } else if hctx.selectedFace != 0 {
        format!("Face #{} · SI [m]", hctx.selectedFace)
    } else if hctx.hasGeometry {
        "Solid · SI [m]".to_string()
    } else {
        "No CAD · SI [m]".to_string()
    };
    let isRotateMode = activeTool == ActiveCadTool::Move && state.moveOpts.kind == MoveKind::Rotate;
    let dlgTitle = if isRotateMode {
        "Rotate Model"
    } else {
        activeTool.title()
    };
    let dlgIcon = if isRotateMode {
        SvgIcon::Rotate3d
    } else {
        toolIcon(activeTool)
    };
    let doneLbl = match activeTool {
        ActiveCadTool::SeedAndBound => "Apply",
        ActiveCadTool::CheckGeom => "Run Check",
        ActiveCadTool::InterferenceCheck => "Run Interference",
        ActiveCadTool::ExactMeasure => "Measure Gap",
        ActiveCadTool::Sketch2D => "Finish & Solidify",
        _ => "Complete",
    };

    let mut cfg = DialogShellConfig::floating("ffCadToolDialogAnchor", dlgTitle, dlgIcon);
    cfg.subtitle = Some(&subtitle);
    cfg.width = dialogW;
    cfg.maxBodyHeight = (viewportRect.height() * 0.62).clamp(260.0, 560.0);
    cfg.allowPopout = false;
    cfg.resizable = false;
    cfg.compact = true;
    cfg.collapsible = true;
    cfg.closeOnEscape = true;
    cfg.anchorRight = true;
    cfg.rightReserve = hctx.toolPaletteRightReserve;
    let defaultX = if hctx.toolPaletteRightReserve > m.x * 4.0
        && let Some(palRect) = ctx.memory(|mem| mem.area_rect(Id::unique(("ffToolPaletteAnchor", "shell_win"))))
    {
        (palRect.left() - dialogW - m.x * 3.0).max(viewportRect.left() + m.x * 2.0)
    } else {
        (viewportRect.right() - hctx.toolPaletteRightReserve - dialogW - m.x * 2.0)
            .max(viewportRect.left() + m.x * 2.0)
    };
    let defaultY = if hctx.toolPaletteRightReserve > m.x * 4.0
        && let Some(palRect) = ctx.memory(|mem| mem.area_rect(Id::unique(("ffToolPaletteAnchor", "shell_win"))))
    {
        palRect.top()
    } else {
        dialogTopY
    };
    cfg.defaultPos = Some(pos2(defaultX, defaultY));
    cfg.guideKey = Some(activeTool.guideKey());
    cfg.accentOverride = Some(tokens.accent);
    cfg.showFooter = true;
    cfg.showCancel = true;
    cfg.cancelLabel = "Cancel";
    cfg.primaryLabel = doneLbl;
    cfg.primaryIcon = Some(SvgIcon::CheckSquare);
    cfg.primaryDisabled = !canDone;

    if activeTool == ActiveCadTool::Sketch2D {
        drawCadToolOverlay(ctx, viewportRect, tokens, camera, state, hctx, &mut ev);
    }

    let shouldFade = state.gizmo.dragging
        || (activeTool == ActiveCadTool::Sketch2D && !state.sketchSession.draftPts.is_empty());
    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        if shouldFade {
            ui.set_opacity(0.62);
        }
        let hasActionBar = matches!(
            activeTool,
            ActiveCadTool::SeedAndBound
                | ActiveCadTool::VolumeExtract
                | ActiveCadTool::SplitBody
                | ActiveCadTool::SplitFace
                | ActiveCadTool::Enclosure
        );
        if hasActionBar {
            uiKit::row(ui, UiDensity::Inline, |ui, rm| match activeTool {
                ActiveCadTool::SeedAndBound => {
                    let bLbl = format!("1. Bound ({})", state.secondaryFaces.len());
                    if uiKit::toggleChip(
                        ui, tokens, rm, &bLbl,
                        state.bucket == SelectionBucket::Secondary,
                        tokens.warn, "",
                    ).clicked() {
                        state.bucket = SelectionBucket::Secondary;
                    }
                    let sLbl = match state.seedFace {
                        Some(f) => format!("2. Seed #{f}"),
                        None => "2. Pick Seed".to_string(),
                    };
                    if uiKit::toggleChip(
                        ui, tokens, rm, &sLbl,
                        state.bucket == SelectionBucket::Primary,
                        tokens.accent, "",
                    ).clicked() {
                        state.bucket = SelectionBucket::Primary;
                    }
                    if uiKit::pillBtn(ui, tokens, rm, "Clear", None, None, "").clicked() {
                        state.secondaryFaces.clear();
                        state.seedFace = None;
                    }
                }
                ActiveCadTool::VolumeExtract => {
                    let cLbl = format!("1. Caps ({})", state.volumeOpts.capFaces.len());
                    if uiKit::toggleChip(
                        ui, tokens, rm, &cLbl,
                        state.bucket == SelectionBucket::Secondary,
                        tokens.warn, "",
                    ).clicked() {
                        state.bucket = SelectionBucket::Secondary;
                    }
                    let sLbl = match state.volumeOpts.seedFace {
                        Some(f) => format!("2. Seed #{f}"),
                        None => "2. Pick Seed".to_string(),
                    };
                    if uiKit::toggleChip(
                        ui, tokens, rm, &sLbl,
                        state.bucket == SelectionBucket::Primary,
                        tokens.accent, "",
                    ).clicked() {
                        state.bucket = SelectionBucket::Primary;
                    }
                    if uiKit::toggleChip(
                        ui, tokens, rm, "Select Cavity",
                        state.volumeOpts.highlightCavityFaces,
                        tokens.ok, "",
                    ).clicked() {
                        state.volumeOpts.highlightCavityFaces = !state.volumeOpts.highlightCavityFaces;
                        ev.recomputeCavityFaces = true;
                    }
                }
                ActiveCadTool::SplitBody | ActiveCadTool::SplitFace => {
                    if uiKit::pillBtn(
                        ui, tokens, rm, "Use Selected Face",
                        Some(SvgIcon::PlaneDatum), Some(tokens.accent), "",
                    ).clicked() {
                        ev.useSelectedFaceForSplit = true;
                    }
                }
                ActiveCadTool::Enclosure => {
                    if uiKit::pillBtn(
                        ui, tokens, rm, "Auto 50%",
                        Some(SvgIcon::Enclosure), None, "",
                    ).clicked() {
                        ev.autoFitEnclosure = true;
                    }
                }
                _ => {}
            });
            ui.separator();
        }

        showToolOptionsBody(ui, tokens, state, hctx, &mut ev);
    });

    match outcome {
        DialogOutcome::Apply => {
            if activeTool == ActiveCadTool::SeedAndBound {
                ev.applySeedBoundToSelection = true;
            } else if activeTool == ActiveCadTool::CheckGeom {
                ev.runCheckGeom = true;
            } else if activeTool == ActiveCadTool::Sketch2D {
                ev.finishSolidifySketch = true;
            } else {
                ev.completeTool = true;
            }
        }
        DialogOutcome::Cancel | DialogOutcome::Closed => {
            ev.cancelTool = true;
        }
        _ => {}
    }

    if activeTool != ActiveCadTool::Sketch2D {
        drawCadToolOverlay(ctx, viewportRect, tokens, camera, state, hctx, &mut ev);
    }
    if state.pickOriginPending && activeTool != ActiveCadTool::Sketch2D {
        drawOriginSnapReticle(ctx, viewportRect, tokens, camera, state);
    }

    let anyBtnAction = ev.completeTool
        || ev.cancelTool
        || ev.runCheckGeom
        || ev.applySeedBoundToSelection
        || ev.recomputeCavityFaces
        || ev.useSelectedFaceForSplit
        || ev.autoFitEnclosure
        || ev.lookAtCompass
        || ev.clearSketch
        || ev.sketchOffset2D
        || ev.sketchFillet2D
        || ev.sketchTrim2D
        || ev.sketchBoolean2D
        || ev.sketchSectionFromBrep
        || ev.finishSolidifySketch;
    if anyBtnAction
        && let Some(fid) = ctx.memory(|mem| mem.focused())
    {
        ctx.memory_mut(|mem| mem.surrender_focus(fid));
    }

    ev
}

fn showToolOptionsBody(
    ui: &mut egui::Ui,
    tokens: Tokens,
    state: &mut CadToolState,
    hctx: &CadHudContext<'_>,
    ev: &mut CadHudEvents,
) {
    let fm = UiMetrics::forUi(ui, UiDensity::Form);
    match state.activeTool {
                    ActiveCadTool::Pull => {
                        let hasEdges = !state.selectedEdgeIndices.is_empty();
                        let prevDist = state.pullOpts.distanceM;
                        let prevBoth = state.pullOpts.bothSides;
                        let prevEt = state.pullOpts.extrudeType;
                        let prevKind = state.pullOpts.kind;
                        let prevExt = state.pullOpts.extendedOffset;
                        if hctx.isTargetSurface && !hasEdges {
                            state.pullOpts.kind = PullKind::OffsetSolid;
                            uiKit::formGrid(ui, "cadPullSurfGrid", |ui| {
                                uiKit::formRow(ui, tokens, "Mode", "cad.tool.pull", |ui, rm| {
                                    for et in PullExtrudeType::ALL {
                                        if uiKit::toggleChip(
                                            ui, tokens, rm, et.label(),
                                            state.pullOpts.extrudeType == et, tokens.accent, "",
                                        ).clicked() {
                                            state.pullOpts.extrudeType = et;
                                        }
                                    }
                                });
                                uiKit::formRowF64(ui, tokens, "Distance", &mut state.pullOpts.distanceM, 0.005, -100.0..=100.0, "m", "cad.tool.pull");
                                uiKit::formRow(ui, tokens, "Both Sides", "cad.tool.pull", |ui, rm| {
                                    if uiKit::toggleChip(
                                        ui, tokens, rm,
                                        if state.pullOpts.bothSides { "ON" } else { "OFF" },
                                        state.pullOpts.bothSides, tokens.accent, "",
                                    ).clicked() {
                                        state.pullOpts.bothSides = !state.pullOpts.bothSides;
                                    }
                                });
                            });
                        } else if hasEdges {
                            if state.pullOpts.kind == PullKind::OffsetSolid {
                                state.pullOpts.kind = PullKind::Fillet;
                            }
                            uiKit::segmentedTabs(
                                ui, tokens, fm,
                                &[
                                    (PullKind::Fillet, "Fillet"),
                                    (PullKind::Chamfer, "Chamfer"),
                                ],
                                &mut state.pullOpts.kind,
                                true,
                            );
                            ui.add_space(fm.gapY);
                            let lbl = if state.pullOpts.kind == PullKind::Chamfer {
                                "Chamfer Size"
                            } else {
                                "Fillet Radius"
                            };
                            uiKit::formGrid(ui, "cadPullEdgeGrid", |ui| {
                                uiKit::formRowF64(ui, tokens, lbl, &mut state.pullOpts.distanceM, 0.002, 1e-4..=5.0, "m", "cad.tool.pull");
                                let edgeCount = state.selectedEdgeIndices.len();
                                uiKit::formRow(ui, tokens, "Edges", "cad.tool.pull", |ui, rm| {
                                    let eLbl = format!("{edgeCount} selected");
                                    uiKit::chip(ui, tokens, rm, &eLbl, ChipTone::Accent);
                                    if uiKit::pillBtn(ui, tokens, rm, "Clear", None, None, "").clicked() {
                                        state.selectedEdgeIndices.clear();
                                        state.gizmo.kernelFrameValid = false;
                                        state.pullOpts.kind = PullKind::OffsetSolid;
                                    }
                                });
                            });
                        } else {
                            uiKit::segmentedTabs(
                                ui, tokens, fm,
                                &[
                                    (PullKind::OffsetSolid, "Extrude / Offset"),
                                    (PullKind::Fillet, "Fillet"),
                                    (PullKind::Chamfer, "Chamfer"),
                                ],
                                &mut state.pullOpts.kind,
                                true,
                            );
                            ui.add_space(fm.gapY);
                            let lbl = match state.pullOpts.kind {
                                PullKind::OffsetSolid => "Distance",
                                PullKind::Fillet => "Fillet Radius",
                                PullKind::Chamfer => "Chamfer Size",
                            };
                            let range = match state.pullOpts.kind {
                                PullKind::OffsetSolid => -10.0..=10.0,
                                _ => 1e-4..=5.0,
                            };
                            uiKit::formGrid(ui, "cadPullOptGrid", |ui| {
                                if state.pullOpts.kind == PullKind::OffsetSolid && hctx.selectedFace != 0 {
                                    uiKit::formRow(ui, tokens, "Mode", "cad.tool.pull", |ui, rm| {
                                        for et in PullExtrudeType::ALL {
                                            if uiKit::toggleChip(
                                                ui, tokens, rm, et.label(),
                                                state.pullOpts.extrudeType == et, tokens.accent, "",
                                            ).clicked() {
                                                state.pullOpts.extrudeType = et;
                                            }
                                        }
                                    });
                                }
                                uiKit::formRowF64(ui, tokens, lbl, &mut state.pullOpts.distanceM, 0.002, range, "m", "cad.tool.pull");
                                if state.pullOpts.kind == PullKind::OffsetSolid && hctx.selectedFace == 0 {
                                    uiKit::formRow(ui, tokens, "Extended Offset", "cad.tool.pull", |ui, rm| {
                                        if uiKit::toggleChip(
                                            ui, tokens, rm,
                                            if state.pullOpts.extendedOffset { "ON" } else { "OFF" },
                                            state.pullOpts.extendedOffset, tokens.accent, "",
                                        ).clicked() {
                                            state.pullOpts.extendedOffset = !state.pullOpts.extendedOffset;
                                        }
                                    });
                                }
                            });
                        }
                        if (state.pullOpts.distanceM - prevDist).abs() > 1e-7
                            || state.pullOpts.bothSides != prevBoth
                            || state.pullOpts.extrudeType != prevEt
                            || state.pullOpts.kind != prevKind
                            || state.pullOpts.extendedOffset != prevExt
                        {
                            ev.liveValueEdited = true;
                        }
                    }
                    ActiveCadTool::Move => {
                        let prevKind = state.moveOpts.kind;
                        let prevAxis = state.moveOpts.axis;
                        let prevDist = state.moveOpts.distanceM;
                        let prevAng = state.moveOpts.angleDeg;
                        let prevScale = state.moveOpts.scaleFactor;
                        let prevCopy = state.moveOpts.copyOnDrag;
                        uiKit::segmentedTabs(
                            ui, tokens, fm,
                            &[
                                (MoveKind::Translate, "Translate"),
                                (MoveKind::Rotate, "Rotate"),
                                (MoveKind::Scale, "Scale"),
                            ],
                            &mut state.moveOpts.kind,
                            true,
                        );
                        ui.add_space(fm.gapY);
                        uiKit::formGrid(ui, "cadMoveOptGrid", |ui| {
                            if state.moveOpts.kind != MoveKind::Scale {
                                uiKit::formRow(ui, tokens, "Axis", "cad.tool.move", |ui, rm| {
                                    for ax in [MoveAxisMode::AxisX, MoveAxisMode::AxisY, MoveAxisMode::AxisZ, MoveAxisMode::FaceNormal] {
                                        if uiKit::toggleChip(ui, tokens, rm, ax.label(), state.moveOpts.axis == ax, tokens.accent, "").clicked() {
                                            state.moveOpts.axis = ax;
                                        }
                                    }
                                });
                            }
                            match state.moveOpts.kind {
                                MoveKind::Translate => {
                                    uiKit::formRowF64(ui, tokens, "Distance", &mut state.moveOpts.distanceM, 0.005, -1000.0..=1000.0, "m", "cad.tool.move");
                                }
                                MoveKind::Rotate => {
                                    uiKit::formRowF64(ui, tokens, "Angle", &mut state.moveOpts.angleDeg, 1.0, -360.0..=360.0, "°", "cad.tool.move");
                                }
                                MoveKind::Scale => {
                                    uiKit::formRowF64(ui, tokens, "Factor", &mut state.moveOpts.scaleFactor, 0.05, 0.001..=1000.0, "×", "cad.tool.move");
                                }
                            }
                            uiKit::formRow(ui, tokens, "Options", "cad.tool.move", |ui, rm| {
                                if uiKit::toggleChip(
                                    ui, tokens, rm, "Copy (Ctrl)",
                                    state.moveOpts.copyOnDrag, tokens.accent, "",
                                ).clicked() {
                                    state.moveOpts.copyOnDrag = !state.moveOpts.copyOnDrag;
                                }
                                if uiKit::toggleChip(
                                    ui, tokens, rm, "Anchor (U)",
                                    state.moveOpts.anchorPickPending, tokens.warn, "",
                                ).clicked() {
                                    state.moveOpts.anchorPickPending = !state.moveOpts.anchorPickPending;
                                }
                            });
                        });
                        if state.moveOpts.kind != prevKind
                            || state.moveOpts.axis != prevAxis
                            || (state.moveOpts.distanceM - prevDist).abs() > 1e-7
                            || (state.moveOpts.angleDeg - prevAng).abs() > 1e-7
                            || (state.moveOpts.scaleFactor - prevScale).abs() > 1e-7
                            || state.moveOpts.copyOnDrag != prevCopy
                        {
                            ev.liveValueEdited = true;
                        }
                    }
                    ActiveCadTool::Fill => {
                        uiKit::segmentedTabs(
                            ui, tokens, fm,
                            &[
                                (FillKind::Auto, "Auto"),
                                (FillKind::RemoveFillets, "Remove Fillets"),
                                (FillKind::HealCaps, "Heal & Cap"),
                            ],
                            &mut state.fillOpts.kind,
                            true,
                        );
                    }
                    ActiveCadTool::Combine => {
                        uiKit::segmentedTabs(
                            ui, tokens, fm,
                            &[
                                (CombineKind::Subtract, "Sub"),
                                (CombineKind::Union, "Union"),
                                (CombineKind::Intersect, "Int"),
                                (CombineKind::Merge, "Merge"),
                            ],
                            &mut state.combineOpts.kind,
                            true,
                        );
                        ui.add_space(fm.gapY * 0.4);
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            if hctx.bodies.len() >= 2 {
                                uiKit::segmentedTabs(
                                    ui, tokens, rm,
                                    &[(true, "Multi-Body"), (false, "Primitive")],
                                    &mut state.combineOpts.useMultiBody,
                                    false,
                                );
                            }
                            if uiKit::toggleChip(
                                ui, tokens, rm, "Keep Cutter",
                                state.combineOpts.keepCutter, tokens.accent, "",
                            ).clicked() {
                                state.combineOpts.keepCutter = !state.combineOpts.keepCutter;
                            }
                        });
                        ui.add_space(fm.gapY);
                        if state.combineOpts.useMultiBody && hctx.bodies.len() >= 2 {
                            let bodyIds: Vec<u32> = hctx.bodies.iter().map(|(id, _)| *id).collect();
                            if state.combineOpts.targetBodyId == 0
                                || !bodyIds.contains(&state.combineOpts.targetBodyId)
                            {
                                state.combineOpts.targetBodyId = bodyIds[0];
                            }
                            if state.combineOpts.toolBodyId == 0
                                || state.combineOpts.toolBodyId == state.combineOpts.targetBodyId
                                || !bodyIds.contains(&state.combineOpts.toolBodyId)
                            {
                                state.combineOpts.toolBodyId = bodyIds
                                    .iter()
                                    .copied()
                                    .find(|&id| id != state.combineOpts.targetBodyId)
                                    .unwrap_or(bodyIds[0]);
                            }
                            let targetLbl = hctx.bodies
                                .iter()
                                .find(|(bid, _)| *bid == state.combineOpts.targetBodyId)
                                .map(|(_, nm)| nm.as_str())
                                .unwrap_or("Body");
                            let toolLbl = hctx.bodies
                                .iter()
                                .find(|(bid, _)| *bid == state.combineOpts.toolBodyId)
                                .map(|(_, nm)| nm.as_str())
                                .unwrap_or("Body");
                            uiKit::formGrid(ui, "cadCombineMultiGrid", |ui| {
                                uiKit::formRow(ui, tokens, "Target Body", "cad.tool.combine", |ui, rm| {
                                    uiKit::dropdown(
                                        ui, tokens, rm, "cadCombTargetDd", targetLbl,
                                        uiKit::DropdownWidth::Fill,
                                        |ui, dm| {
                                            for (bid, bname) in hctx.bodies {
                                                if uiKit::dropdownItem(
                                                    ui, tokens, dm,
                                                    state.combineOpts.targetBodyId == *bid,
                                                    bname.as_str(),
                                                ) {
                                                    state.combineOpts.targetBodyId = *bid;
                                                }
                                            }
                                        },
                                    );
                                });
                                uiKit::formRow(ui, tokens, "Tool Body", "cad.tool.combine", |ui, rm| {
                                    uiKit::dropdown(
                                        ui, tokens, rm, "cadCombToolDd", toolLbl,
                                        uiKit::DropdownWidth::Fill,
                                        |ui, dm| {
                                            for (bid, bname) in hctx.bodies {
                                                if uiKit::dropdownItem(
                                                    ui, tokens, dm,
                                                    state.combineOpts.toolBodyId == *bid,
                                                    bname.as_str(),
                                                ) {
                                                    state.combineOpts.toolBodyId = *bid;
                                                }
                                            }
                                        },
                                    );
                                });
                            });
                        } else {
                            uiKit::formGrid(ui, "cadCombineOptGrid", |ui| {
                                uiKit::formRow(ui, tokens, "Tool Primitive", "cad.tool.combine", |ui, rm| {
                                    if let Some(nextP) = uiKit::enumDropdown(
                                        ui, tokens, rm, "cadCombPrimDd",
                                        state.combineOpts.primitive,
                                        &CombinePrimitive::ALL,
                                        CombinePrimitive::label,
                                        uiKit::DropdownWidth::Fill,
                                    ) {
                                        state.combineOpts.primitive = nextP;
                                    }
                                });
                                uiKit::formRowF64(ui, tokens, "Size Ratio", &mut state.combineOpts.sizeRatio, 0.02, 0.05..=2.0, "", "cad.tool.combine");
                                uiKit::formRow(ui, tokens, "Offset [m]", "cad.tool.combine", |ui, rm| {
                                    uiKit::vec3Input(ui, tokens, rm, &mut state.combineOpts.centerOffset, 0.01, -100.0..=100.0, "m", 3);
                                });
                            });
                        }
                    }
                    ActiveCadTool::SplitBody | ActiveCadTool::SplitFace => {
                        uiKit::segmentedTabs(
                            ui, tokens, fm,
                            &[
                                (SplitPlanePreset::PlaneYZ, "YZ"),
                                (SplitPlanePreset::PlaneXZ, "XZ"),
                                (SplitPlanePreset::PlaneXY, "XY"),
                                (SplitPlanePreset::PickedFace, "Face"),
                            ],
                            &mut state.splitOpts.preset,
                            true,
                        );
                        ui.add_space(fm.gapY);
                        uiKit::formGrid(ui, "cadSplitOptGrid", |ui| {
                            uiKit::formRowF64(ui, tokens, "Offset", &mut state.splitOpts.offsetM, 0.01, -1000.0..=1000.0, "m", "cad.tool.splitBody");
                            uiKit::formRow(ui, tokens, "Flip Normal", "cad.tool.splitBody", |ui, rm| {
                                if uiKit::toggleChip(
                                    ui, tokens, rm,
                                    if state.splitOpts.flipNormal { "ON" } else { "OFF" },
                                    state.splitOpts.flipNormal, tokens.accent, "",
                                ).clicked() {
                                    state.splitOpts.flipNormal = !state.splitOpts.flipNormal;
                                }
                            });
                            if state.activeTool == ActiveCadTool::SplitBody {
                                uiKit::formRow(ui, tokens, "Keep Both Halves", "cad.tool.splitBody", |ui, rm| {
                                    if uiKit::toggleChip(
                                        ui, tokens, rm,
                                        if state.splitOpts.keepBoth { "ON" } else { "OFF" },
                                        state.splitOpts.keepBoth, tokens.ok, "",
                                    ).clicked() {
                                        state.splitOpts.keepBoth = !state.splitOpts.keepBoth;
                                    }
                                });
                            }
                        });
                    }
                    ActiveCadTool::ShellOffset => {
                        let prevThick = state.shellOpts.thicknessM;
                        let prevOut = state.shellOpts.outward;
                        uiKit::formGrid(ui, "cadShellOptGrid", |ui| {
                            uiKit::formRowF64(ui, tokens, "Wall Thickness", &mut state.shellOpts.thicknessM, 0.001, 1e-4..=5.0, "m", "cad.tool.shell");
                            uiKit::formRow(ui, tokens, "Direction", "cad.tool.shell", |ui, rm| {
                                if uiKit::toggleChip(
                                    ui, tokens, rm,
                                    if state.shellOpts.outward { "Outward" } else { "Inward" },
                                    state.shellOpts.outward, tokens.accent, "",
                                ).clicked() {
                                    state.shellOpts.outward = !state.shellOpts.outward;
                                }
                            });
                        });
                        if (state.shellOpts.thicknessM - prevThick).abs() > 1e-7
                            || state.shellOpts.outward != prevOut
                        {
                            ev.liveValueEdited = true;
                        }
                    }
                    ActiveCadTool::Enclosure => {
                        uiKit::segmentedTabs(
                            ui, tokens, fm,
                            &[
                                (EnclosureShape::Box, "Box"),
                                (EnclosureShape::Cylinder, "Cylinder"),
                            ],
                            &mut state.enclosureOpts.shape,
                            true,
                        );
                        ui.add_space(fm.gapY);
                        uiKit::formGrid(ui, "cadEnclOptGrid", |ui| {
                            uiKit::formRow(ui, tokens, "Symmetric", "cad.tool.enclosure", |ui, rm| {
                                if uiKit::toggleChip(
                                    ui, tokens, rm,
                                    if state.enclosureOpts.symmetric { "ON" } else { "OFF" },
                                    state.enclosureOpts.symmetric, tokens.accent, "",
                                ).clicked() {
                                    state.enclosureOpts.symmetric = !state.enclosureOpts.symmetric;
                                    if state.enclosureOpts.symmetric {
                                        let v = state.enclosureOpts.padding[0];
                                        state.enclosureOpts.applySymmetric(v);
                                    }
                                }
                            });
                            if state.enclosureOpts.symmetric {
                                let mut uni = state.enclosureOpts.padding[0];
                                if uiKit::formRowF64(ui, tokens, "All Sides", &mut uni, 0.05, 0.0..=500.0, "m", "cad.tool.enclosure") {
                                    state.enclosureOpts.applySymmetric(uni);
                                }
                            } else {
                                uiKit::formRow(ui, tokens, "X Cushion", "cad.tool.enclosure", |ui, rm| {
                                    uiKit::dragF64(ui, tokens, rm, &mut state.enclosureOpts.padding[0], 0.05, 0.0..=500.0, "-X ", "m", 3, "");
                                    uiKit::dragF64(ui, tokens, rm, &mut state.enclosureOpts.padding[1], 0.05, 0.0..=500.0, "+X ", "m", 3, "");
                                });
                                uiKit::formRow(ui, tokens, "Y Cushion", "cad.tool.enclosure", |ui, rm| {
                                    uiKit::dragF64(ui, tokens, rm, &mut state.enclosureOpts.padding[2], 0.05, 0.0..=500.0, "-Y ", "m", 3, "");
                                    uiKit::dragF64(ui, tokens, rm, &mut state.enclosureOpts.padding[3], 0.05, 0.0..=500.0, "+Y ", "m", 3, "");
                                });
                                uiKit::formRow(ui, tokens, "Z Cushion", "cad.tool.enclosure", |ui, rm| {
                                    uiKit::dragF64(ui, tokens, rm, &mut state.enclosureOpts.padding[4], 0.05, 0.0..=500.0, "-Z ", "m", 3, "");
                                    uiKit::dragF64(ui, tokens, rm, &mut state.enclosureOpts.padding[5], 0.05, 0.0..=500.0, "+Z ", "m", 3, "");
                                });
                            }
                            uiKit::formRow(ui, tokens, "Subtract CAD", "cad.tool.enclosure", |ui, rm| {
                                if uiKit::toggleChip(
                                    ui, tokens, rm,
                                    if state.enclosureOpts.subtractModel { "ON" } else { "OFF" },
                                    state.enclosureOpts.subtractModel, tokens.accent, "",
                                ).clicked() {
                                    state.enclosureOpts.subtractModel = !state.enclosureOpts.subtractModel;
                                }
                            });
                        });
                    }
                    ActiveCadTool::VolumeExtract => {
                        uiKit::formGrid(ui, "cadVolOptGrid", |ui| {
                            uiKit::formRowReadonly(ui, tokens, "Cap Faces", &format!("{}", state.volumeOpts.capFaces.len()), None, true);
                            let seedStr = state
                                .volumeOpts
                                .seedFace
                                .map(|f| format!("Face #{f}"))
                                .unwrap_or_else(|| "Not picked".into());
                            uiKit::formRowReadonly(ui, tokens, "Seed Face", &seedStr, Some(tokens.accent), true);
                            if state.volumeOpts.highlightCavityFaces {
                                let (stTxt, stCol) = if state.volumeOpts.leakDetected {
                                    ("Leak Detected (add caps)", tokens.warn)
                                } else {
                                    ("Sealed Cavity", tokens.ok)
                                };
                                uiKit::formRowReadonly(
                                    ui, tokens, "Cavity Faces",
                                    &format!("{} faces · {stTxt}", state.volumeOpts.cavityFaceIds.len()),
                                    Some(stCol), false,
                                );
                            }
                        });
                    }
                    ActiveCadTool::SeedAndBound => {
                        uiKit::formGrid(ui, "cadSeedOptGrid", |ui| {
                            uiKit::formRowReadonly(ui, tokens, "Bound Faces", &format!("{} faces", state.secondaryFaces.len()), Some(tokens.warn), true);
                            let sTxt = state.seedFace.map(|f| format!("Face #{f}")).unwrap_or_else(|| "None".into());
                            uiKit::formRowReadonly(ui, tokens, "Seed Face", &sTxt, Some(tokens.accent), true);
                        });
                    }
                    ActiveCadTool::ShareTopology => {
                        uiKit::formGrid(ui, "cadShareTopoGrid", |ui| {
                            uiKit::formRowF64(ui, tokens, "Tolerance", &mut state.repairOpts.toleranceM, 1e-5, 1e-7..=0.1, "m", "cad.tool.shareTopo");
                        });
                    }
                    ActiveCadTool::Repair => {
                        uiKit::formGrid(ui, "cadRepairOptGrid", |ui| {
                            uiKit::formRowF64(ui, tokens, "Stitch Tol", &mut state.repairOpts.toleranceM, 1e-5, 1e-7..=0.1, "m", "cad.tool.repair");
                            uiKit::formRow(ui, tokens, "Manifold Solid", "cad.tool.repair", |ui, rm| {
                                if uiKit::toggleChip(
                                    ui, tokens, rm,
                                    if state.repairOpts.intoSolid { "ON" } else { "OFF" },
                                    state.repairOpts.intoSolid, tokens.accent, "",
                                ).clicked() {
                                    state.repairOpts.intoSolid = !state.repairOpts.intoSolid;
                                }
                            });
                        });
                    }
                    ActiveCadTool::CheckGeom => {
                        if let Some(ref rep) = state.massReport {
                            uiKit::formGrid(ui, "cadMassRepGrid", |ui| {
                                let (solTxt, solCol) = if rep.isSolid { ("Watertight Solid", tokens.ok) } else { ("Open Shell", tokens.warn) };
                                uiKit::formRowReadonly(ui, tokens, "Status", solTxt, Some(solCol), false);
                                uiKit::formRowReadonly(ui, tokens, "Volume", &format!("{:.6} m³", rep.volumeM3), None, true);
                                uiKit::formRowReadonly(ui, tokens, "Surface Area", &format!("{:.6} m²", rep.areaM2), None, true);
                                uiKit::formRowReadonly(ui, tokens, "Topology", &format!("{} F · {} E ({} open)", rep.faceCount, rep.edgeCount, rep.openEdgeCount), None, true);
                                let dx = (rep.bboxMax[0] - rep.bboxMin[0]).abs();
                                let dy = (rep.bboxMax[1] - rep.bboxMin[1]).abs();
                                let dz = (rep.bboxMax[2] - rep.bboxMin[2]).abs();
                                uiKit::formRowReadonly(ui, tokens, "Extents", &format!("{dx:.3} × {dy:.3} × {dz:.3} m"), None, true);
                                uiKit::formRowReadonly(
                                    ui, tokens, "Centroid",
                                    &format!("({:.2}, {:.2}, {:.2}) m", rep.centroid[0], rep.centroid[1], rep.centroid[2]),
                                    None, true,
                                );
                                if rep.stlTriCount > 0 {
                                    uiKit::formRowReadonly(
                                        ui, tokens, "STL Mesh",
                                        &format!("{} tris · {} open · {} nm · {} sh", rep.stlTriCount, rep.stlOpenEdges, rep.stlNonManifoldEdges, rep.stlShellCount),
                                        Some(if rep.stlOpenEdges == 0 && rep.stlNonManifoldEdges == 0 { tokens.ok } else { tokens.warn }),
                                        true,
                                    );
                                }
                            });
                        } else {
                            uiKit::formGrid(ui, "cadCheckGeomIdleGrid", |ui| {
                                uiKit::formRowReadonly(ui, tokens, "Status", "Ready", Some(tokens.textMuted), false);
                            });
                        }
                    }
                    ActiveCadTool::Sketch2D => {
                        let sk = &mut state.sketchOpts;
                        let sess = &mut state.sketchSession;
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            let modeLbl = match sk.subOp {
                                SketchSubOp::Draw => sk.shape.label(),
                                SketchSubOp::Offset2D => "Offset 2D",
                                SketchSubOp::Corner2D => "Corner 2D",
                                SketchSubOp::Boolean2D => "Boolean 2D",
                                SketchSubOp::Trim2D => "Trim 2D",
                            };
                            uiKit::chip(ui, tokens, rm, modeLbl, ChipTone::Accent);
                            if sess.closedLoopDetected {
                                uiKit::chip(ui, tokens, rm, "Closed", ChipTone::Ok);
                            }
                            if state.liveDim.frozen {
                                uiKit::chip(ui, tokens, rm, "Frozen", ChipTone::Warn);
                            }
                        });
                        ui.add_space(fm.gapY * 0.5);
                        match sk.subOp {
                            SketchSubOp::Draw => {
                                uiKit::formGrid(ui, "cadSketchOptGrid", |ui| {
                                    if sk.shape == SketchShapeKind::Polygon {
                                        uiKit::formRowUsize(ui, tokens, "Sides", &mut sk.sides, 3..=64, "", "cad.tool.sketch2d");
                                    }
                                    uiKit::formRow(ui, tokens, "Mode", "cad.tool.sketch2d", |ui, rm| {
                                        if uiKit::toggleChip(
                                            ui, tokens, rm, "Construction (X)",
                                            sk.construction, tokens.warn, "",
                                        ).clicked() {
                                            sk.construction = !sk.construction;
                                        }
                                        if uiKit::toggleChip(
                                            ui, tokens, rm, "Auto Look-At",
                                            sk.autoLookAt, tokens.accent, "",
                                        ).clicked() {
                                            sk.autoLookAt = !sk.autoLookAt;
                                        }
                                    });
                                    let prevOff = sk.compassOffsetM;
                                    uiKit::formRowF64(ui, tokens, "Plane Offset", &mut sk.compassOffsetM, 0.005, -100.0..=100.0, "m", "cad.tool.sketch2d");
                                    let dOff = sk.compassOffsetM - prevOff;
                                    if dOff.abs() > 1e-9 {
                                        ev.compassOffsetDelta += dOff;
                                    }
                                    uiKit::formRow(ui, tokens, "Plane View", "cad.tool.sketch2d", |ui, rm| {
                                        if uiKit::pillBtn(
                                            ui, tokens, rm, "Look At Plane",
                                            Some(SvgIcon::CompassUcs), Some(tokens.accent), "",
                                        ).clicked() {
                                            ev.lookAtCompass = true;
                                        }
                                        if uiKit::toggleChip(
                                            ui, tokens, rm, "Slice Model",
                                            sk.sliceModel, tokens.warn, "",
                                        ).clicked() {
                                            sk.sliceModel = !sk.sliceModel;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Session", "cad.tool.sketch2d", |ui, rm| {
                                        if uiKit::pillBtn(ui, tokens, rm, "Clear", Some(SvgIcon::Trash), Some(tokens.err), "").clicked() {
                                            ev.clearSketch = true;
                                        }
                                    });
                                });
                            }
                            SketchSubOp::Offset2D => {
                                uiKit::formGrid(ui, "cadSketchModOffsetGrid", |ui| {
                                    uiKit::formRow(ui, tokens, "Offset 2D", "cad.tool.sketch2d", |ui, rm| {
                                        uiKit::dragF64(ui, tokens, rm, &mut sess.offsetDistM, 0.002, -5.0..=5.0, "", "m", 4, "");
                                        if uiKit::pillBtn(ui, tokens, rm, "Apply", Some(SvgIcon::SketchOffset), Some(tokens.accent), "").clicked() {
                                            ev.sketchOffset2D = true;
                                        }
                                    });
                                });
                            }
                            SketchSubOp::Corner2D => {
                                uiKit::formGrid(ui, "cadSketchModCornerGrid", |ui| {
                                    uiKit::formRow(ui, tokens, "Corner 2D", "cad.tool.sketch2d", |ui, rm| {
                                        if uiKit::toggleChip(
                                            ui, tokens, rm,
                                            if sess.filletChamfer { "Chamfer" } else { "Fillet" },
                                            sess.filletChamfer, tokens.accent, "",
                                        ).clicked() {
                                            sess.filletChamfer = !sess.filletChamfer;
                                        }
                                        uiKit::dragF64(ui, tokens, rm, &mut sess.filletRadiusM, 0.001, 1e-4..=2.0, "R ", "m", 4, "");
                                        if uiKit::pillBtn(ui, tokens, rm, "Apply", Some(SvgIcon::SketchFillet), Some(tokens.accent), "").clicked() {
                                            ev.sketchFillet2D = true;
                                        }
                                    });
                                });
                            }
                            SketchSubOp::Boolean2D => {
                                uiKit::formGrid(ui, "cadSketchModBoolGrid", |ui| {
                                    uiKit::formRow(ui, tokens, "Boolean 2D", "cad.tool.sketch2d", |ui, rm| {
                                        for (key, lbl) in [("union", "Union"), ("difference", "Diff"), ("intersect", "Isect")] {
                                            if uiKit::toggleChip(
                                                ui, tokens, rm, lbl,
                                                sess.boolMode == key, tokens.accent, "",
                                            ).clicked() {
                                                sess.boolMode = key.to_string();
                                            }
                                        }
                                        if uiKit::pillBtn(ui, tokens, rm, "Run", Some(SvgIcon::SketchBoolean), Some(tokens.accent), "").clicked() {
                                            ev.sketchBoolean2D = true;
                                        }
                                    });
                                });
                            }
                            SketchSubOp::Trim2D => {
                                uiKit::formGrid(ui, "cadSketchModTrimGrid", |ui| {
                                    uiKit::formRow(ui, tokens, "Trim / Split", "cad.tool.sketch2d", |ui, rm| {
                                        if uiKit::pillBtn(ui, tokens, rm, "Trim Intersections", Some(SvgIcon::SketchTrim), Some(tokens.accent), "").clicked() {
                                            ev.sketchTrim2D = true;
                                        }
                                        if uiKit::pillBtn(ui, tokens, rm, "Section", Some(SvgIcon::SectionCut), None, "").clicked() {
                                            ev.sketchSectionFromBrep = true;
                                        }
                                    });
                                });
                            }
                        }
                    }
                    ActiveCadTool::Revolve => {
                        let sk = &mut state.sketchOpts;
                        let engineCurves = state.massReport.as_ref().map(|r| r.curveCount).unwrap_or(0);
                        let profLbl = if hctx.isTargetSurface {
                            "Picked Surface".to_string()
                        } else if engineCurves > 0 {
                            format!("Active Sketch ({engineCurves})")
                        } else {
                            "No Sketch Curves".to_string()
                        };
                        let profCol = if hctx.isTargetSurface || engineCurves > 0 {
                            tokens.accent
                        } else {
                            tokens.warn
                        };
                        uiKit::formGrid(ui, "cadRevolveGrid", |ui| {
                            uiKit::formRowReadonly(ui, tokens, "Profile", &profLbl, Some(profCol), false);
                            uiKit::formRow(ui, tokens, "Rev Axis", "cad.tool.revolve", |ui, rm| {
                                for ax in [MoveAxisMode::AxisX, MoveAxisMode::AxisY, MoveAxisMode::AxisZ] {
                                    if uiKit::toggleChip(ui, tokens, rm, ax.label(), sk.revolveAxis == ax, tokens.accent, "").clicked() {
                                        sk.revolveAxis = ax;
                                    }
                                }
                            });
                            uiKit::formRowF64(ui, tokens, "Angle", &mut sk.revolveAngleDeg, 5.0, 5.0..=360.0, "°", "cad.tool.revolve");
                            if hctx.isTargetSurface {
                                uiKit::formRow(ui, tokens, "Mode", "cad.tool.revolve", |ui, rm| {
                                    for et in PullExtrudeType::ALL {
                                        if uiKit::toggleChip(
                                            ui, tokens, rm, et.label(),
                                            state.pullOpts.extrudeType == et, tokens.accent, "",
                                        ).clicked() {
                                            state.pullOpts.extrudeType = et;
                                        }
                                    }
                                });
                            }
                        });
                    }
                    ActiveCadTool::PipeSweep => {
                        let sk = &mut state.sketchOpts;
                        let engineCurves = state.massReport.as_ref().map(|r| r.curveCount).unwrap_or(0);
                        let pathLbl = if engineCurves > 0 {
                            format!("Sketch Curves ({engineCurves})")
                        } else {
                            "No Sketch Curves".to_string()
                        };
                        uiKit::formGrid(ui, "cadPipeSweepGrid", |ui| {
                            uiKit::formRowReadonly(ui, tokens, "Path", &pathLbl, Some(if engineCurves > 0 { tokens.accent } else { tokens.warn }), false);
                            uiKit::formRowF64(ui, tokens, "Pipe Radius", &mut sk.pipeRadiusM, 0.002, 0.001..=10.0, "m", "cad.tool.pipeSweep");
                        });
                    }
                    ActiveCadTool::CreatePrimitive => {
                        let pr = &mut state.primitiveOpts;
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            for k in PrimitiveKind::ALL {
                                if uiKit::toggleChip(ui, tokens, rm, k.label(), pr.kind == k, tokens.accent, "").clicked() {
                                    pr.kind = k;
                                }
                            }
                        });
                        ui.add_space(fm.gapY * 0.4);
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            for rl in PrimitiveRole::ALL {
                                if uiKit::toggleChip(ui, tokens, rm, rl.label(), pr.role == rl, tokens.ok, "").clicked() {
                                    pr.role = rl;
                                }
                            }
                        });
                        ui.add_space(fm.gapY * 0.5);
                        uiKit::formGrid(ui, "cadPrimOptGrid", |ui| {
                            uiKit::formRow(ui, tokens, "Offset [m]", "cad.tool.primitive", |ui, rm| {
                                uiKit::vec3Input(ui, tokens, rm, &mut pr.origin, 0.01, -1000.0..=1000.0, "m", 3);
                            });
                            if pr.kind == PrimitiveKind::Box {
                                uiKit::formRow(ui, tokens, "Size [m]", "cad.tool.primitive", |ui, rm| {
                                    uiKit::vec3Input(ui, tokens, rm, &mut pr.dims, 0.01, 0.001..=1000.0, "m", 3);
                                });
                            } else {
                                uiKit::formRowF64(ui, tokens, "Radius", &mut pr.radiusM, 0.005, 0.001..=500.0, "m", "cad.tool.primitive");
                                if pr.kind == PrimitiveKind::Cone || pr.kind == PrimitiveKind::Torus {
                                    uiKit::formRowF64(ui, tokens, "Radius 2", &mut pr.radius2M, 0.005, 0.0..=500.0, "m", "cad.tool.primitive");
                                }
                                if pr.kind == PrimitiveKind::Cylinder || pr.kind == PrimitiveKind::Cone {
                                    uiKit::formRowF64(ui, tokens, "Height Z", &mut pr.dims[2], 0.01, 0.001..=1000.0, "m", "cad.tool.primitive");
                                }
                            }
                        });
                    }
                    ActiveCadTool::MirrorBody => {
                        let mr = &mut state.mirrorOpts;
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            for (lbl, preset) in [
                                ("YZ", SplitPlanePreset::PlaneYZ),
                                ("XZ", SplitPlanePreset::PlaneXZ),
                                ("XY", SplitPlanePreset::PlaneXY),
                            ] {
                                if uiKit::toggleChip(ui, tokens, rm, lbl, mr.preset == preset, tokens.accent, "").clicked() {
                                    mr.preset = preset;
                                }
                            }
                        });
                        ui.add_space(fm.gapY * 0.5);
                        uiKit::formGrid(ui, "cadMirrorOptGrid", |ui| {
                            uiKit::formRowF64(ui, tokens, "Plane Offset", &mut mr.offsetM, 0.01, -1000.0..=1000.0, "m", "cad.tool.mirror");
                            uiKit::formRow(ui, tokens, "Keep Original", "cad.tool.mirror", |ui, rm| {
                                if uiKit::toggleChip(ui, tokens, rm, if mr.keepOriginal { "ON" } else { "OFF" }, mr.keepOriginal, tokens.accent, "").clicked() {
                                    mr.keepOriginal = !mr.keepOriginal;
                                }
                            });
                        });
                    }
                    ActiveCadTool::PatternBody => {
                        let pt = &mut state.patternOpts;
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            for k in PatternKind::ALL {
                                if uiKit::toggleChip(ui, tokens, rm, k.label(), pt.kind == k, tokens.accent, "").clicked() {
                                    pt.kind = k;
                                }
                            }
                        });
                        ui.add_space(fm.gapY * 0.5);
                        uiKit::formGrid(ui, "cadPatternOptGrid", |ui| {
                            uiKit::formRow(ui, tokens, "Axis", "cad.tool.pattern", |ui, rm| {
                                for ax in [MoveAxisMode::AxisX, MoveAxisMode::AxisY, MoveAxisMode::AxisZ] {
                                    if uiKit::toggleChip(ui, tokens, rm, ax.label(), pt.axis == ax, tokens.accent, "").clicked() {
                                        pt.axis = ax;
                                    }
                                }
                            });
                            let mut cnt = pt.count as f64;
                            uiKit::formRowF64(ui, tokens, "Instances", &mut cnt, 1.0, 2.0..=64.0, "", "cad.tool.pattern");
                            pt.count = (cnt.round() as usize).clamp(2, 64);
                            if pt.kind == PatternKind::Linear {
                                uiKit::formRowF64(ui, tokens, "Pitch", &mut pt.pitchM, 0.01, 0.001..=100.0, "m", "cad.tool.pattern");
                            } else {
                                uiKit::formRowF64(ui, tokens, "Total Angle", &mut pt.totalAngleDeg, 5.0, 10.0..=360.0, "°", "cad.tool.pattern");
                            }
                        });
                    }
                    ActiveCadTool::Loft => {
                        let lf = &mut state.loftOpts;
                        let faceMode = hctx.selectedFaceCount >= 2;
                        uiKit::formGrid(ui, "cadLoftOptGrid", |ui| {
                            let modeLbl = if faceMode {
                                format!("Selected Faces ({})", hctx.selectedFaceCount)
                            } else {
                                "Circular Profile (R1/R2/H)".to_string()
                            };
                            uiKit::formRowReadonly(ui, tokens, "Mode", &modeLbl, Some(tokens.accent), false);
                            if !faceMode {
                                uiKit::formRowF64(ui, tokens, "Start Radius", &mut lf.radiusStartM, 0.005, 0.001..=100.0, "m", "cad.tool.loft");
                                uiKit::formRowF64(ui, tokens, "End Radius", &mut lf.radiusEndM, 0.005, 0.001..=100.0, "m", "cad.tool.loft");
                                uiKit::formRowF64(ui, tokens, "Height", &mut lf.heightM, 0.01, 0.001..=100.0, "m", "cad.tool.loft");
                            }
                        });
                    }
                    ActiveCadTool::RemoveFaces => {
                        uiKit::formGrid(ui, "cadRmFaceGrid", |ui| {
                            let faceLbl = if hctx.selectedFaceCount == 0 {
                                "None selected".to_string()
                            } else if hctx.selectedFaceCount == 1 {
                                format!("1 face (#{})", hctx.selectedFace)
                            } else {
                                format!("{} faces (#{}...)", hctx.selectedFaceCount, hctx.selectedFace)
                            };
                            uiKit::formRowReadonly(
                                ui, tokens, "Picked Faces", &faceLbl,
                                Some(if hctx.selectedFaceCount > 0 { tokens.warn } else { tokens.textMuted }),
                                true,
                            );
                        });
                    }
                    ActiveCadTool::InterferenceCheck => {
                        if let Some(ref rep) = state.massReport {
                            uiKit::formGrid(ui, "cadInterfGrid", |ui| {
                                let (stTxt, stCol) = if rep.interfering {
                                    ("Overlap Detected", tokens.warn)
                                } else {
                                    ("No Interference", tokens.ok)
                                };
                                uiKit::formRowReadonly(ui, tokens, "Status", stTxt, Some(stCol), false);
                                uiKit::formRowReadonly(ui, tokens, "Bodies", &format!("{} bodies · {} solids", rep.bodies.len().max(1), rep.solidCount.max(1)), None, true);
                                uiKit::formRowReadonly(ui, tokens, "Pairs", &format!("{}", rep.interferencePairs.len()), None, true);
                                for pair in rep.interferencePairs.iter().take(4) {
                                    let pLbl = format!("B#{} ↔ B#{}", pair.bodyA, pair.bodyB);
                                    let pVal = format!("rel={} V={:.5}", pair.relationship, pair.overlapVolumeM3);
                                    uiKit::formRowReadonly(ui, tokens, &pLbl, &pVal, Some(tokens.warn), true);
                                }
                                uiKit::formRowReadonly(ui, tokens, "Overlap Vol", &format!("{:.6} m³", rep.overlapVolumeM3), Some(if rep.interfering { tokens.warn } else { tokens.ok }), true);
                                uiKit::formRowReadonly(ui, tokens, "Total Vol", &format!("{:.6} m³", rep.volumeM3), None, true);
                            });
                        } else {
                            uiKit::formGrid(ui, "cadInterfIdleGrid", |ui| {
                                uiKit::formRowReadonly(ui, tokens, "Status", "Ready", Some(tokens.textMuted), false);
                            });
                        }
                    }
                    ActiveCadTool::ExactMeasure => {
                        uiKit::formGrid(ui, "cadExactDistGrid", |ui| {
                            let dTxt = state
                                .massReport
                                .as_ref()
                                .and_then(|r| r.exactDistanceM)
                                .map(|d| format!("{d:.6} m"))
                                .unwrap_or_else(|| "Click Measure".into());
                            uiKit::formRowReadonly(ui, tokens, "Min B-Rep Gap", &dTxt, Some(tokens.accent), true);
                        });
                    }
                    ActiveCadTool::Select => {}
    }
}

fn drawEdgeHighlights(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    camera: &OrbitCamera,
    state: &CadToolState,
    hctx: &CadHudContext<'_>,
) {
    if state.hoveredEdgeIdx.is_none() && state.selectedEdgeIndices.is_empty() {
        return;
    }
    let painter = ctx
        .layer_painter(egui::LayerId::new(Order::Middle, Id::unique("ffCadEdgeHighlights")))
        .with_clip_rect(viewportRect);
    for &idx in &state.selectedEdgeIndices {
        if let Some(seg) = hctx.topology.edgeSegments.get(idx)
            && let (Some((pa, _)), Some((pb, _))) = (
                camera.projectWorldToScreen(glam::Vec3::from(seg.a), viewportRect),
                camera.projectWorldToScreen(glam::Vec3::from(seg.b), viewportRect),
            )
        {
            painter.line_segment([pa, pb], Stroke::new(3.4, tokens.accent));
        }
    }
    if let Some(hidx) = state.hoveredEdgeIdx
        && let Some(seg) = hctx.topology.edgeSegments.get(hidx)
        && let (Some((pa, _)), Some((pb, _))) = (
            camera.projectWorldToScreen(glam::Vec3::from(seg.a), viewportRect),
            camera.projectWorldToScreen(glam::Vec3::from(seg.b), viewportRect),
        )
    {
        painter.line_segment([pa, pb], Stroke::new(2.8, tokens.warn));
    }
}

fn drawCadToolOverlay(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    camera: &OrbitCamera,
    state: &mut CadToolState,
    hctx: &CadHudContext<'_>,
    ev: &mut CadHudEvents,
) {
    let overlayOrder = if state.activeTool == ActiveCadTool::Sketch2D {
        Order::Background
    } else {
        Order::Middle
    };
    let painter = ctx
        .layer_painter(egui::LayerId::new(overlayOrder, Id::unique("ffCadTool3dOverlay")))
        .with_clip_rect(viewportRect);
    let m = UiMetrics::forCtx(ctx, UiDensity::Inline);

    match state.activeTool {
        ActiveCadTool::Move | ActiveCadTool::Pull => {
            if state.activeTool == ActiveCadTool::Pull {
                let hasPullTarget = state.gizmo.liveBaseCaptured
                    || !state.selectedEdgeIndices.is_empty()
                    || hctx.selectedFace != 0
                    || hctx.isTargetSurface
                    || hctx.topology.faceCentroids.len() == 1;
                if !hasPullTarget {
                    drawEdgeHighlights(ctx, viewportRect, tokens, camera, state, hctx);
                    return;
                }
            } else if !hctx.hasGeometry && !state.gizmo.liveBaseCaptured {
                return;
            }
            let (rawAnchor, rawNormal, rawIsEdge) = anchorPointAndNormal(state, hctx);
            let isEdgePull = if state.gizmo.liveBaseCaptured {
                state.gizmo.liveBaseIsEdge
            } else {
                rawIsEdge
            };
            let (anchor, normal) = if state.gizmo.liveBaseCaptured {
                (
                    state.gizmo.liveBaseAnchorWorld,
                    [
                        state.gizmo.liveBaseNormal[0] as f32,
                        state.gizmo.liveBaseNormal[1] as f32,
                        state.gizmo.liveBaseNormal[2] as f32,
                    ],
                )
            } else if state.activeTool == ActiveCadTool::Move
                && let Some(ma) = state.moveAnchorWorld
            {
                (ma, rawNormal)
            } else {
                (rawAnchor, rawNormal)
            };
            state.gizmo.anchorWorld = anchor;
            state.gizmo.anchorNormal = normal;
            let diag = (glam::Vec3::from(hctx.modelBboxMax) - glam::Vec3::from(hctx.modelBboxMin))
                .length()
                .max(0.25);
            let armLen = if state.gizmo.liveBaseCaptured && state.gizmo.liveBaseArmLen > 1e-4 {
                state.gizmo.liveBaseArmLen
            } else {
                diag * 0.24
            };
            let ucs = &state.compass;
            let mut axX = glam::Vec3::new(ucs.xAxis[0] as f32, ucs.xAxis[1] as f32, ucs.xAxis[2] as f32).normalize_or_zero();
            let mut axY = glam::Vec3::new(ucs.yAxis[0] as f32, ucs.yAxis[1] as f32, ucs.yAxis[2] as f32).normalize_or_zero();
            let mut axZ = glam::Vec3::new(ucs.zAxis[0] as f32, ucs.zAxis[1] as f32, ucs.zAxis[2] as f32).normalize_or_zero();
            let norm3 = glam::Vec3::from(normal).normalize_or_zero();
            if state.activeTool == ActiveCadTool::Move
                && state.moveOpts.kind == MoveKind::Rotate
                && state.gizmo.dragging
                && state.moveOpts.angleDeg.abs() > 1e-4
            {
                let rotAx = match state.moveOpts.axis {
                    MoveAxisMode::AxisX => axX,
                    MoveAxisMode::AxisY => axY,
                    MoveAxisMode::AxisZ => axZ,
                    MoveAxisMode::FaceNormal => norm3,
                };
                if rotAx.length_squared() > 0.25 {
                    let q = glam::Quat::from_axis_angle(rotAx.normalize(), (state.moveOpts.angleDeg as f32).to_radians());
                    axX = q * axX;
                    axY = q * axY;
                    axZ = q * axZ;
                }
            }
            let liveOffsetVec = if state.gizmo.liveBaseCaptured {
                if state.activeTool == ActiveCadTool::Pull && !isEdgePull {
                    let mult = if state.pullOpts.bothSides { 0.5 } else { 1.0 };
                    norm3 * (state.pullOpts.distanceM as f32 * mult)
                } else if state.activeTool == ActiveCadTool::Move && state.moveOpts.kind == MoveKind::Translate {
                    let mvDir = match state.moveOpts.axis {
                        MoveAxisMode::AxisX => axX,
                        MoveAxisMode::AxisY => axY,
                        MoveAxisMode::AxisZ => axZ,
                        MoveAxisMode::FaceNormal => norm3,
                    };
                    mvDir * (state.moveOpts.distanceM as f32)
                } else {
                    glam::Vec3::ZERO
                }
            } else {
                glam::Vec3::ZERO
            };
            let orig3 = glam::Vec3::from(anchor) + liveOffsetVec;
            let Some((orig2, _)) = camera.projectWorldToScreen(orig3, viewportRect) else {
                return;
            };
            let axes: [(u8, glam::Vec3, &str, Color32, MoveAxisMode); 4] = [
                (0, axX, "X", tokens.err, MoveAxisMode::AxisX),
                (1, axY, "Y", tokens.ok, MoveAxisMode::AxisY),
                (2, axZ, "Z", tokens.accent, MoveAxisMode::AxisZ),
                (3, norm3, "N", tokens.warn, MoveAxisMode::FaceNormal),
            ];

            drawEdgeHighlights(ctx, viewportRect, tokens, camera, state, hctx);
            let mut dimAnchorPos = orig2 + vec2(m.ctrlH * 2.2, -m.ctrlH * 1.4);

            for (axIdx, dir3, lbl, baseCol, axMode) in axes {
                if state.activeTool == ActiveCadTool::Pull && axIdx != 3 {
                    continue;
                }
                if state.activeTool == ActiveCadTool::Move
                    && axIdx == 3
                    && state.moveOpts.axis != MoveAxisMode::FaceNormal
                {
                    continue;
                }
                if dir3.length_squared() < 0.25 {
                    continue;
                }
                let isActiveAx = state.activeTool == ActiveCadTool::Pull || state.moveOpts.axis == axMode;
                let signedVal = if state.activeTool == ActiveCadTool::Pull {
                    state.pullOpts.distanceM
                } else if isActiveAx && state.moveOpts.kind == MoveKind::Translate {
                    state.moveOpts.distanceM
                } else {
                    0.0
                };
                let isNegative = !isEdgePull && signedVal < -1e-6;
                let renderDir = dir3;
                let col = if state.activeTool == ActiveCadTool::Pull && isEdgePull {
                    if state.gizmo.maxClampedVal.is_some() {
                        tokens.warn
                    } else {
                        tokens.accent
                    }
                } else if state.activeTool == ActiveCadTool::Pull && isNegative {
                    tokens.err
                } else {
                    baseCol
                };
                let isRadialFace = !isEdgePull
                    && state.gizmo.kernelFrameValid
                    && matches!(
                        state.gizmo.kernelSurfaceKind.as_str(),
                        "cylinder" | "cone" | "sphere"
                    );
                let displayLbl = if axIdx == 3 {
                    if isEdgePull {
                        let baseTag = if state.pullOpts.kind == PullKind::Chamfer { "C" } else { "R" };
                        if state.gizmo.maxClampedVal.is_some() {
                            if baseTag == "C" { "C MAX" } else { "R MAX" }
                        } else {
                            baseTag
                        }
                    } else if isRadialFace {
                        if state.gizmo.maxClampedVal.is_some() { "R MAX" } else { "R" }
                    } else if isNegative {
                        "-N"
                    } else {
                        "+N"
                    }
                } else {
                    lbl
                };

                let posTip3 = orig3 + dir3 * armLen;
                let Some((posTip2, _)) = camera.projectWorldToScreen(posTip3, viewportRect) else {
                    continue;
                };
                let tip3 = orig3 + renderDir * armLen;
                let Some((tip2, _)) = camera.projectWorldToScreen(tip3, viewportRect) else {
                    continue;
                };
                if let Some((stub2, _)) = camera.projectWorldToScreen(orig3 - renderDir * (armLen * 0.28), viewportRect) {
                    painter.line_segment([orig2, stub2], Stroke::new(1.4, withAlpha(col, 6)));
                }
                if isActiveAx {
                    dimAnchorPos = pos2(tip2.x - (m.ctrlH * 5.2).clamp(118.0, 152.0) * 0.5, tip2.y - m.ctrlH * 2.3);
                }

                let strokeW = if isActiveAx { 3.2 } else { 2.0 };
                painter.line_segment([orig2, tip2], Stroke::new(strokeW, col));

                let v = (tip2 - orig2).normalized();
                let perp = vec2(-v.y, v.x);
                let headLen = m.x * 2.8;
                let headW = m.x * 1.4;
                let base = tip2 - v * headLen;
                painter.add(egui::Shape::convex_polygon(
                    vec![tip2, base + perp * headW, base - perp * headW],
                    col,
                    Stroke::NONE,
                ));
                painter.text(tip2 + v * (m.x * 2.0), Align2::CENTER_CENTER, displayLbl, m.font(), col);

                let hitSize = vec2(m.ctrlH * 1.0, m.ctrlH * 1.0);
                for (segIdx, frac) in [(0u8, 0.33f32), (1u8, 0.66f32), (2u8, 1.0f32)] {
                    let hitCenter = orig2.lerp(tip2, frac);
                    let hitPos = hitCenter - hitSize * 0.5;
                    egui::Area::new(Id::unique(("ffGizmoHandle", axIdx, segIdx)))
                        .order(Order::Middle)
                        .fixed_pos(hitPos)
                        .show(ctx, |ui| {
                            let (_, resp) = ui.allocate_exact_size(hitSize, Sense::click_and_drag());
                            let resp = resp.on_hover_cursor(egui::CursorIcon::Grab);
                            if resp.clicked() || resp.drag_started() {
                                if state.activeTool == ActiveCadTool::Move {
                                    state.moveOpts.kind = MoveKind::Translate;
                                    state.moveOpts.axis = axMode;
                                    state.gizmo.ctrlCopyActive = ctx.input(|i| i.modifiers.ctrl);
                                }
                                state.gizmo.activeAxis = Some(axIdx);
                                state.gizmo.dragging = resp.drag_started();
                                if resp.drag_started() {
                                    state.gizmo.liveBaseAnchorWorld = anchor;
                                    state.gizmo.liveBaseArmLen = armLen;
                                    ev.liveDragStarted = true;
                                }
                                if let Some(pp) = resp.interact_pointer_pos() {
                                    state.gizmo.dragStartScreen = [pp.x, pp.y];
                                    if let Some(t0) = projectRayOntoAxis3d(camera, viewportRect, [pp.x, pp.y], glam::Vec3::from(anchor), dir3) {
                                        state.gizmo.dragStartParam = t0;
                                        state.gizmo.dragHasStartParam = true;
                                    } else {
                                        state.gizmo.dragHasStartParam = false;
                                    }
                                } else {
                                    state.gizmo.dragHasStartParam = false;
                                }
                                let posVec = posTip2 - orig2;
                                let posLen = posVec.length().max(24.0);
                                let posUnit = posVec / posLen;
                                state.gizmo.dragAxisScreen = [posUnit.x, posUnit.y];
                                state.gizmo.dragAxisPx = posLen;
                                state.gizmo.dragStartValue = if state.activeTool == ActiveCadTool::Pull {
                                    state.pullOpts.distanceM
                                } else {
                                    state.moveOpts.distanceM
                                };
                                state.gizmo.rawDragVal = state.gizmo.dragStartValue;
                            }
                            if resp.dragged() {
                                ev.gizmoInteracting = true;
                                let fine = ctx.input(|i| i.modifiers.shift);
                                let snapStep = niceSnapStep(diag, fine);
                                if let Some(pp) = resp.interact_pointer_pos() {
                                    let baseOrig = glam::Vec3::from(state.gizmo.liveBaseAnchorWorld);
                                    let worldDelta = if state.gizmo.dragHasStartParam
                                        && let Some(tNow) = projectRayOntoAxis3d(camera, viewportRect, [pp.x, pp.y], baseOrig, dir3)
                                    {
                                        tNow - state.gizmo.dragStartParam
                                    } else {
                                        let axisPx = state.gizmo.dragAxisPx.max(24.0);
                                        let axisUnit = vec2(state.gizmo.dragAxisScreen[0], state.gizmo.dragAxisScreen[1]);
                                        let dScr = vec2(
                                            pp.x - state.gizmo.dragStartScreen[0],
                                            pp.y - state.gizmo.dragStartScreen[1],
                                        );
                                        (dScr.dot(axisUnit) / axisPx) as f64 * armLen as f64
                                    };
                                    let rawNext = ((state.gizmo.dragStartValue + worldDelta) / snapStep).round() * snapStep;
                                    let nextVal = if state.activeTool == ActiveCadTool::Pull
                                        && (isEdgePull || state.pullOpts.kind != PullKind::OffsetSolid)
                                    {
                                        rawNext.max(0.0)
                                    } else {
                                        rawNext
                                    };
                                    if (nextVal - state.gizmo.rawDragVal).abs() > 1e-6 {
                                        state.gizmo.rawDragVal = nextVal;
                                        if state.activeTool == ActiveCadTool::Pull {
                                            if let Some(cap) = state.gizmo.maxClampedVal {
                                                if (cap >= 0.0 && nextVal < cap - 1e-4) || (cap < 0.0 && nextVal > cap + 1e-4) {
                                                    state.gizmo.maxClampedVal = None;
                                                }
                                            }
                                            state.pullOpts.distanceM = nextVal;
                                            ev.liveDragChanged = true;
                                        } else {
                                            state.moveOpts.distanceM = nextVal;
                                            ev.liveDragChanged = true;
                                        }
                                    }
                                }
                            }
                            if resp.drag_stopped() {
                                state.gizmo.dragging = false;
                                state.gizmo.dragHasStartParam = false;
                                ev.liveDragCommitted = true;
                            }
                        });
                }
            }

            if state.activeTool == ActiveCadTool::Move {
                let arcRadius = armLen * 0.68;
                let rotSpecs: [(u8, glam::Vec3, glam::Vec3, glam::Vec3, Color32, MoveAxisMode); 3] = [
                    (4, axX, axY, axZ, tokens.err, MoveAxisMode::AxisX),
                    (5, axY, axZ, axX, tokens.ok, MoveAxisMode::AxisY),
                    (6, axZ, axX, axY, tokens.accent, MoveAxisMode::AxisZ),
                ];
                for (arcId, rotAxis, b1, b2, col, axMode) in rotSpecs {
                    let isAct = state.moveOpts.kind == MoveKind::Rotate && state.moveOpts.axis == axMode;
                    let segs = 16usize;
                    let mut arcPts: Vec<Pos2> = Vec::with_capacity(segs + 1);
                    for s in 0..=segs {
                        let ang = (s as f32 / segs as f32) * std::f32::consts::FRAC_PI_2;
                        let pt3 = orig3 + (b1 * ang.cos() + b2 * ang.sin()) * arcRadius;
                        if let Some((pt2, _)) = camera.projectWorldToScreen(pt3, viewportRect) {
                            arcPts.push(pt2);
                        }
                    }
                    if arcPts.len() >= 2 {
                        let sw = if isAct { 3.0 } else { 1.8 };
                        painter.add(egui::Shape::line(arcPts.clone(), Stroke::new(sw, withAlpha(col, if isAct { 15 } else { 11 }))));
                        let midPt = arcPts[arcPts.len() / 2];
                        painter.circle_filled(midPt, m.x * 1.1, col);
                        if isAct {
                            dimAnchorPos = pos2(midPt.x - (m.ctrlH * 5.2).clamp(118.0, 152.0) * 0.5, midPt.y - m.ctrlH * 2.1);
                        }
                        let hitSz = vec2(m.ctrlH, m.ctrlH);
                        egui::Area::new(Id::unique(("ffGizmoRotArc", arcId)))
                            .order(Order::Middle)
                            .fixed_pos(midPt - hitSz * 0.5)
                            .show(ctx, |ui| {
                                let (_, r) = ui.allocate_exact_size(hitSz, Sense::click_and_drag());
                                let r = r.on_hover_cursor(egui::CursorIcon::Grab);
                                if r.clicked() || r.drag_started() {
                                    state.moveOpts.kind = MoveKind::Rotate;
                                    state.moveOpts.axis = axMode;
                                    state.gizmo.ctrlCopyActive = ctx.input(|i| i.modifiers.ctrl);
                                    state.gizmo.activeAxis = Some(arcId);
                                    state.gizmo.dragging = r.drag_started();
                                    if r.drag_started() {
                                        state.gizmo.liveBaseAnchorWorld = anchor;
                                        state.gizmo.liveBaseArmLen = armLen;
                                        ev.liveDragStarted = true;
                                    }
                                    if let Some(pp) = r.interact_pointer_pos() {
                                        state.gizmo.dragStartScreen = [pp.x, pp.y];
                                        if let Some(a0) = rayPlaneAngleRad(camera, viewportRect, [pp.x, pp.y], orig3, rotAxis, b1, b2) {
                                            state.gizmo.dragStartAngleRad = a0;
                                            state.gizmo.dragHasStartParam = true;
                                        } else {
                                            state.gizmo.dragHasStartParam = false;
                                        }
                                    } else {
                                        state.gizmo.dragHasStartParam = false;
                                    }
                                    state.gizmo.dragStartValue = state.moveOpts.angleDeg;
                                }
                                if r.dragged() {
                                    ev.gizmoInteracting = true;
                                    let fine = ctx.input(|i| i.modifiers.shift);
                                    let angStep = if fine { 0.5 } else { 1.0 };
                                    if let Some(pp) = r.interact_pointer_pos() {
                                        let deltaDeg = if state.gizmo.dragHasStartParam
                                            && let Some(aNow) = rayPlaneAngleRad(camera, viewportRect, [pp.x, pp.y], glam::Vec3::from(state.gizmo.liveBaseAnchorWorld), rotAxis, b1, b2)
                                        {
                                            let mut diff = aNow - state.gizmo.dragStartAngleRad;
                                            while diff > std::f64::consts::PI {
                                                diff -= std::f64::consts::TAU;
                                            }
                                            while diff < -std::f64::consts::PI {
                                                diff += std::f64::consts::TAU;
                                            }
                                            diff.to_degrees()
                                        } else {
                                            (pp.x - state.gizmo.dragStartScreen[0]) as f64 * 0.5
                                        };
                                        let nextAng = ((state.gizmo.dragStartValue + deltaDeg) / angStep).round() * angStep;
                                        if (nextAng - state.moveOpts.angleDeg).abs() > 1e-6 {
                                            state.moveOpts.angleDeg = nextAng;
                                            ev.liveDragChanged = true;
                                        }
                                    }
                                }
                                if r.drag_stopped() {
                                    state.gizmo.dragging = false;
                                    state.gizmo.dragHasStartParam = false;
                                    ev.liveDragCommitted = true;
                                }
                            });
                    }
                }
            }

            painter.circle_filled(orig2, m.x * 1.4, tokens.warn);
            painter.circle_stroke(orig2, m.x * 1.4, Stroke::new(1.2, tokens.panelBg));

            let dimW = if state.liveDim.active {
                (m.ctrlH * 7.8).clamp(180.0, 260.0)
            } else {
                (m.ctrlH * 5.2).clamp(118.0, 152.0)
            };
            let dimPos = uiKit::clampPopupRect(dimAnchorPos, vec2(dimW, m.rowH * 1.6), viewportRect, m.x * 2.0);
            egui::Area::new(Id::unique("ffLiveDimBox"))
                .order(Order::Foreground)
                .fixed_pos(dimPos)
                .show(ctx, |ui| {
                    let im = UiMetrics::forUi(ui, UiDensity::Inline);
                    uiKit::floatingPanel(ui, tokens, im, dimW, None, 15, |ui| {
                        if state.liveDim.active {
                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                let bufDisp = if state.liveDim.buffer.is_empty() {
                                    "_"
                                } else {
                                    state.liveDim.buffer.as_str()
                                };
                                let kbText = format!("{} {} [Enter]", state.liveDim.label, bufDisp);
                                uiKit::chip(ui, tokens, rm, &kbText, ChipTone::Warn);
                            });
                        }
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            if state.activeTool == ActiveCadTool::Pull {
                                let prev = state.pullOpts.distanceM;
                                let pullRange = if isEdgePull || state.pullOpts.kind != PullKind::OffsetSolid {
                                    0.0..=1000.0
                                } else {
                                    -1000.0..=1000.0
                                };
                                let _ = uiKit::dragF64(
                                    ui, tokens, rm,
                                    &mut state.pullOpts.distanceM,
                                    0.002, pullRange, "", "m", 4, "",
                                );
                                if (state.pullOpts.distanceM - prev).abs() > 1e-7 {
                                    ev.liveValueEdited = true;
                                }
                            } else {
                                match state.moveOpts.kind {
                                    MoveKind::Translate => {
                                        let prev = state.moveOpts.distanceM;
                                        let _ = uiKit::dragF64(
                                            ui, tokens, rm,
                                            &mut state.moveOpts.distanceM,
                                            0.005, -1000.0..=1000.0, "", "m", 4, "",
                                        );
                                        if (state.moveOpts.distanceM - prev).abs() > 1e-7 {
                                            ev.liveValueEdited = true;
                                        }
                                    }
                                    MoveKind::Rotate => {
                                        let prev = state.moveOpts.angleDeg;
                                        let _ = uiKit::dragF64(
                                            ui, tokens, rm,
                                            &mut state.moveOpts.angleDeg,
                                            1.0, -360.0..=360.0, "", "°", 1, "",
                                        );
                                        if (state.moveOpts.angleDeg - prev).abs() > 1e-7 {
                                            ev.liveValueEdited = true;
                                        }
                                    }
                                    MoveKind::Scale => {
                                        let prev = state.moveOpts.scaleFactor;
                                        let _ = uiKit::dragF64(
                                            ui, tokens, rm,
                                            &mut state.moveOpts.scaleFactor,
                                            0.05, 0.001..=1000.0, "", "×", 3, "",
                                        );
                                        if (state.moveOpts.scaleFactor - prev).abs() > 1e-7 {
                                            ev.liveValueEdited = true;
                                        }
                                    }
                                }
                            }
                            if uiKit::iconBtn(ui, tokens, rm, SvgIcon::CheckSquare, true, Some(tokens.ok), "").clicked() {
                                ev.completeTool = true;
                            }
                        });
                    });
                });
        }
        ActiveCadTool::SeedAndBound | ActiveCadTool::VolumeExtract => {
            let caps = if state.activeTool == ActiveCadTool::VolumeExtract {
                &state.volumeOpts.capFaces
            } else {
                &state.secondaryFaces
            };
            for &fid in caps {
                if let Some(&c) = hctx.topology.faceCentroids.get(&fid)
                    && let Some((p, _)) = camera.projectWorldToScreen(glam::Vec3::from(c), viewportRect)
                {
                    painter.circle_filled(p, m.x * 1.4, tokens.warn);
                    painter.circle_stroke(p, m.x * 2.1, Stroke::new(1.2, tokens.warn));
                }
            }
            let seed = if state.activeTool == ActiveCadTool::VolumeExtract {
                state.volumeOpts.seedFace
            } else {
                state.seedFace
            };
            if let Some(sf) = seed
                && let Some(&c) = hctx.topology.faceCentroids.get(&sf)
                && let Some((p, _)) = camera.projectWorldToScreen(glam::Vec3::from(c), viewportRect)
            {
                painter.circle_filled(p, m.x * 1.6, tokens.accent);
                painter.circle_stroke(p, m.x * 2.6, Stroke::new(1.5, tokens.accent));
                painter.text(p + vec2(m.x * 2.5, -m.x), Align2::LEFT_BOTTOM, "SEED", m.font(), tokens.accent);
            }
        }
        ActiveCadTool::Sketch2D | ActiveCadTool::Revolve | ActiveCadTool::PipeSweep => {
            let sk = &state.sketchOpts;
            let ucs = &state.compass;
            let orig = glam::Vec3::new(ucs.origin[0] as f32, ucs.origin[1] as f32, ucs.origin[2] as f32);
            let u = glam::Vec3::new(ucs.xAxis[0] as f32, ucs.xAxis[1] as f32, ucs.xAxis[2] as f32);
            let v = glam::Vec3::new(ucs.yAxis[0] as f32, ucs.yAxis[1] as f32, ucs.yAxis[2] as f32);

            let projUv = |uv: [f64; 2]| -> Option<Pos2> {
                let w = ucs.localToWorld(uv[0], uv[1]);
                camera
                    .projectWorldToScreen(glam::Vec3::new(w[0] as f32, w[1] as f32, w[2] as f32), viewportRect)
                    .map(|(p, _)| p)
            };

            let fillTint = withAlpha(tokens.accent, 3);
            let profileStroke = Stroke::new(1.8, tokens.accent);
            let closedPolyStroke = Stroke::new(2.0, tokens.ok);
            let constructionStroke = Stroke::new(1.3, withAlpha(tokens.warn, 11));

            for (idx, ent) in state.sketchSession.entities.iter().enumerate() {
                let isConst = state.sketchSession.isEntityConstruction(idx);
                let sampled = ent.sampleLoop2d(36);
                let screenPts: Vec<Pos2> = sampled.into_iter().filter_map(projUv).collect();
                if screenPts.len() < 2 {
                    continue;
                }
                let isConvexPrim = matches!(
                    ent,
                    SketchEntity2D::Rectangle { .. }
                        | SketchEntity2D::Circle { .. }
                        | SketchEntity2D::Ellipse { .. }
                        | SketchEntity2D::Polygon { .. }
                );
                let isClosedPoly = matches!(ent, SketchEntity2D::Polyline { closed: true, .. });
                if !isConst && isConvexPrim && screenPts.len() >= 4 {
                    let mut fillPts = screenPts.clone();
                    if let (Some(f), Some(l)) = (fillPts.first(), fillPts.last())
                        && (*f - *l).length() < 1.0
                    {
                        fillPts.pop();
                    }
                    if fillPts.len() >= 3 {
                        painter.add(egui::Shape::convex_polygon(fillPts, fillTint, Stroke::NONE));
                    }
                }
                if isConst {
                    for pair in screenPts.windows(2) {
                        paintDashedLine(&painter, pair[0], pair[1], 6.0, 4.0, constructionStroke);
                    }
                } else if isClosedPoly {
                    painter.add(egui::Shape::line(screenPts, closedPolyStroke));
                } else {
                    painter.add(egui::Shape::line(screenPts, profileStroke));
                }
            }

            let guideSpan = (camera.distance as f64 * 1.6).max(1.0);
            let guideStroke = Stroke::new(1.1, withAlpha(tokens.accent, 9));
            if let Some(gu) = state.sketchSession.alignGuideU
                && let (Some(p0), Some(p1)) = (projUv([gu, -guideSpan]), projUv([gu, guideSpan]))
            {
                paintDashedLine(&painter, p0, p1, 7.0, 5.0, guideStroke);
            }
            if let Some(gv) = state.sketchSession.alignGuideV
                && let (Some(p0), Some(p1)) = (projUv([-guideSpan, gv]), projUv([guideSpan, gv]))
            {
                paintDashedLine(&painter, p0, p1, 7.0, 5.0, guideStroke);
            }

            if !state.sketchSession.draftPts.is_empty() {
                if let (Some(&anchor), Some(hit)) = (state.sketchSession.draftPts.last(), state.sketchSession.hoverSnap) {
                    let previewStroke = if sk.construction {
                        Stroke::new(1.5, withAlpha(tokens.warn, 12))
                    } else {
                        Stroke::new(1.8, tokens.warn)
                    };
                    let draftEnt = match sk.shape {
                        SketchShapeKind::Rectangle => SketchEntity2D::Rectangle { a: anchor, b: hit.uv },
                        SketchShapeKind::Circle => SketchEntity2D::Circle {
                            center: anchor,
                            radius: (hit.uv[0] - anchor[0]).hypot(hit.uv[1] - anchor[1]).max(1e-4),
                        },
                        SketchShapeKind::Ellipse => SketchEntity2D::Ellipse {
                            center: anchor,
                            rx: (hit.uv[0] - anchor[0]).abs().max(1e-4),
                            ry: (hit.uv[1] - anchor[1]).abs().max(1e-4),
                        },
                        SketchShapeKind::Polygon => SketchEntity2D::Polygon {
                            center: anchor,
                            radius: (hit.uv[0] - anchor[0]).hypot(hit.uv[1] - anchor[1]).max(1e-4),
                            sides: sk.sides.clamp(3, 64),
                        },
                        SketchShapeKind::Arc => {
                            if state.sketchSession.draftPts.len() >= 2 {
                                SketchEntity2D::Arc3Pt {
                                    start: state.sketchSession.draftPts[0],
                                    mid: state.sketchSession.draftPts[1],
                                    end: hit.uv,
                                }
                            } else {
                                SketchEntity2D::Line { a: anchor, b: hit.uv }
                            }
                        }
                        SketchShapeKind::Spline => {
                            let mut ctrl = state.sketchSession.draftPts.clone();
                            ctrl.push(hit.uv);
                            SketchEntity2D::Spline { points: ctrl }
                        }
                        SketchShapeKind::Line => {
                            let mut pts = state.sketchSession.draftPts.clone();
                            pts.push(hit.uv);
                            SketchEntity2D::Polyline { points: pts, closed: false }
                        }
                    };
                    let draftScreen: Vec<Pos2> = draftEnt.sampleLoop2d(40).into_iter().filter_map(projUv).collect();
                    if draftScreen.len() >= 2 {
                        if sk.construction {
                            for pair in draftScreen.windows(2) {
                                paintDashedLine(&painter, pair[0], pair[1], 6.0, 4.0, previewStroke);
                            }
                        } else {
                            painter.add(egui::Shape::line(draftScreen, previewStroke));
                        }
                    }
                }
                for p in state.sketchSession.draftPts.iter().copied().filter_map(projUv) {
                    painter.circle_filled(p, m.x * 1.1, tokens.warn);
                }
            }

            if let Some(hit) = state.sketchSession.hoverSnap {
                let sp = projUv(hit.uv).unwrap_or_else(|| pos2(hit.screenPos[0], hit.screenPos[1]));
                let r = m.x * 1.9;
                match hit.kind {
                    SnapKind::Endpoint => {
                        painter.rect_stroke(
                            Rect::from_center_size(sp, vec2(r * 2.0, r * 2.0)),
                            0.0,
                            Stroke::new(1.8, tokens.warn),
                            egui::StrokeKind::Middle,
                        );
                    }
                    SnapKind::Intersection => {
                        let s = Stroke::new(2.0, tokens.warn);
                        painter.line_segment([pos2(sp.x - r, sp.y - r), pos2(sp.x + r, sp.y + r)], s);
                        painter.line_segment([pos2(sp.x - r, sp.y + r), pos2(sp.x + r, sp.y - r)], s);
                    }
                    SnapKind::Midpoint => {
                        let tri = vec![
                            pos2(sp.x, sp.y - r),
                            pos2(sp.x - r, sp.y + r),
                            pos2(sp.x + r, sp.y + r),
                            pos2(sp.x, sp.y - r),
                        ];
                        painter.add(egui::Shape::line(tri, Stroke::new(1.8, tokens.ok)));
                    }
                    SnapKind::Center => {
                        painter.circle_stroke(sp, r, Stroke::new(1.8, tokens.accent));
                        painter.circle_filled(sp, m.x * 0.45, tokens.accent);
                    }
                    SnapKind::Tangent => {
                        painter.circle_stroke(sp, r * 0.85, Stroke::new(1.7, tokens.accent));
                        painter.line_segment(
                            [pos2(sp.x - r * 1.1, sp.y - r * 0.85), pos2(sp.x + r * 1.1, sp.y - r * 0.85)],
                            Stroke::new(1.7, tokens.accent),
                        );
                    }
                    SnapKind::Perpendicular => {
                        let s = Stroke::new(1.8, tokens.ok);
                        painter.line_segment([pos2(sp.x - r, sp.y + r * 0.8), pos2(sp.x + r, sp.y + r * 0.8)], s);
                        painter.line_segment([pos2(sp.x, sp.y + r * 0.8), pos2(sp.x, sp.y - r * 0.9)], s);
                        painter.line_segment([pos2(sp.x, sp.y + r * 0.2), pos2(sp.x + r * 0.55, sp.y + r * 0.2)], s);
                        painter.line_segment([pos2(sp.x + r * 0.55, sp.y + r * 0.2), pos2(sp.x + r * 0.55, sp.y + r * 0.8)], s);
                    }
                    SnapKind::Origin => {
                        painter.circle_stroke(sp, r, Stroke::new(1.8, tokens.accent));
                        painter.line_segment([pos2(sp.x - r, sp.y), pos2(sp.x + r, sp.y)], Stroke::new(1.4, tokens.accent));
                        painter.line_segment([pos2(sp.x, sp.y - r), pos2(sp.x, sp.y + r)], Stroke::new(1.4, tokens.accent));
                    }
                    SnapKind::Grid => {
                        painter.line_segment([pos2(sp.x - r * 0.7, sp.y), pos2(sp.x + r * 0.7, sp.y)], Stroke::new(1.2, tokens.textMuted));
                        painter.line_segment([pos2(sp.x, sp.y - r * 0.7), pos2(sp.x, sp.y + r * 0.7)], Stroke::new(1.2, tokens.textMuted));
                    }
                    SnapKind::None => {}
                }

                let dimText = if state.liveDim.active {
                    let b0 = if state.liveDim.buffer.is_empty() { "_" } else { state.liveDim.buffer.as_str() };
                    let b1 = if state.liveDim.bufferSecondary.is_empty() { "_" } else { state.liveDim.bufferSecondary.as_str() };
                    let lock0 = if state.liveDim.lockedVal0.is_some() { "🔒" } else { "" };
                    let lock1 = if state.liveDim.lockedVal1.is_some() { "🔒" } else { "" };
                    let frzTag = if state.liveDim.frozen { " [Frozen]" } else { "" };
                    match sk.shape {
                        SketchShapeKind::Rectangle => {
                            if state.liveDim.activeField == 0 {
                                format!("[W={b0}{lock0}] m · H={b1}{lock1} m{frzTag} [Tab/Enter]")
                            } else {
                                format!("W={b0}{lock0} m · [H={b1}{lock1}] m{frzTag} [Tab/Enter]")
                            }
                        }
                        SketchShapeKind::Ellipse => {
                            if state.liveDim.activeField == 0 {
                                format!("[Rx={b0}{lock0}] m · Ry={b1}{lock1} m{frzTag} [Tab/Enter]")
                            } else {
                                format!("Rx={b0}{lock0} m · [Ry={b1}{lock1}] m{frzTag} [Tab/Enter]")
                            }
                        }
                        SketchShapeKind::Circle | SketchShapeKind::Polygon => {
                            format!("R={b0}{lock0} m{frzTag} [Enter]")
                        }
                        SketchShapeKind::Line => {
                            if state.liveDim.activeField == 0 {
                                format!("[L={b0}{lock0}] m · θ={b1}{lock1}°{frzTag} [Tab/Enter]")
                            } else {
                                format!("L={b0}{lock0} m · [θ={b1}{lock1}]°{frzTag} [Tab/Enter]")
                            }
                        }
                        _ => format!("{} {b0}{lock0} m{frzTag} [Enter]", state.liveDim.label),
                    }
                } else if let Some(&anchor) = state.sketchSession.draftPts.last() {
                    let du = hit.uv[0] - anchor[0];
                    let dv = hit.uv[1] - anchor[1];
                    let tag = hit.kind.label();
                    let prefix = if tag.is_empty() { String::new() } else { format!("[{tag}] ") };
                    match sk.shape {
                        SketchShapeKind::Rectangle => {
                            format!("{prefix}W = {:.3} m · H = {:.3} m", du.abs(), dv.abs())
                        }
                        SketchShapeKind::Ellipse => {
                            format!("{prefix}Rx = {:.3} m · Ry = {:.3} m", du.abs(), dv.abs())
                        }
                        SketchShapeKind::Circle | SketchShapeKind::Polygon => {
                            format!("{prefix}R = {:.3} m", du.hypot(dv))
                        }
                        _ => {
                            let len = du.hypot(dv);
                            let deg = dv.atan2(du).to_degrees();
                            format!("{prefix}L = {:.3} m · θ = {:.1}°", len, deg)
                        }
                    }
                } else {
                    let tag = hit.kind.label();
                    if tag.is_empty() {
                        format!("({:.3}, {:.3}) m", hit.uv[0], hit.uv[1])
                    } else {
                        format!("[{}] ({:.3}, {:.3}) m", tag, hit.uv[0], hit.uv[1])
                    }
                };
                let galley = painter.layout_no_wrap(dimText, m.font(), tokens.textPrimary);
                let boxPos = pos2(sp.x + m.x * 3.5, sp.y - galley.size().y - m.x * 2.5);
                let boxRect = Rect::from_min_size(
                    boxPos,
                    galley.size() + vec2(m.padX * 1.6, m.padY * 1.6),
                );
                painter.rect(
                    boxRect,
                    egui::CornerRadius::same(m.radius),
                    withAlpha(tokens.panelBg, 15),
                    Stroke::new(1.0, if state.liveDim.active { tokens.warn } else { tokens.accent }),
                    egui::StrokeKind::Inside,
                );
                painter.galley(
                    pos2(boxRect.left() + m.padX * 0.8, boxRect.top() + m.padY * 0.8),
                    galley,
                    tokens.textPrimary,
                );
            }

            if state.activeTool == ActiveCadTool::Revolve {
                let diag = (glam::Vec3::from(hctx.modelBboxMax) - glam::Vec3::from(hctx.modelBboxMin))
                    .length()
                    .max(0.5);
                let halfLen = diag * 0.6;
                let ax3 = match sk.revolveAxis {
                    MoveAxisMode::AxisX => u,
                    MoveAxisMode::AxisY => v,
                    _ => glam::Vec3::new(ucs.zAxis[0] as f32, ucs.zAxis[1] as f32, ucs.zAxis[2] as f32),
                };
                if let (Some((p0, _)), Some((p1, _))) = (
                    camera.projectWorldToScreen(orig - ax3 * halfLen, viewportRect),
                    camera.projectWorldToScreen(orig + ax3 * halfLen, viewportRect),
                ) {
                    painter.line_segment([p0, p1], Stroke::new(2.0, tokens.warn));
                }
            }
        }
        _ => {}
    }

    if let (Some(a), Some(b)) = (state.boxSelectStart, state.boxSelectCur) {
        let r = Rect::from_two_pos(pos2(a[0], a[1]), pos2(b[0], b[1]));
        let crossing = b[0] < a[0];
        let col = if crossing { tokens.ok } else { tokens.accent };
        painter.rect(r, 1.0, withAlpha(col, 3), Stroke::new(1.5, col), egui::StrokeKind::Inside);
    }
}

fn drawOriginSnapReticle(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    camera: &OrbitCamera,
    state: &CadToolState,
) {
    let Some(hit) = state.sketchSession.hoverSnap else {
        return;
    };
    let painter = ctx
        .layer_painter(egui::LayerId::new(Order::Foreground, Id::unique("ffOriginSnapReticle")))
        .with_clip_rect(viewportRect);
    let m = UiMetrics::forCtx(ctx, UiDensity::Inline);
    let sp = camera
        .projectWorldToScreen(
            glam::Vec3::new(hit.world[0] as f32, hit.world[1] as f32, hit.world[2] as f32),
            viewportRect,
        )
        .map(|(p, _)| p)
        .unwrap_or_else(|| pos2(hit.screenPos[0], hit.screenPos[1]));
    let r = m.x * 2.0;
    painter.circle_stroke(sp, r, Stroke::new(1.8, tokens.accent));
    painter.line_segment([pos2(sp.x - r * 1.4, sp.y), pos2(sp.x + r * 1.4, sp.y)], Stroke::new(1.4, tokens.accent));
    painter.line_segment([pos2(sp.x, sp.y - r * 1.4), pos2(sp.x, sp.y + r * 1.4)], Stroke::new(1.4, tokens.accent));
    let txt = format!("Origin ({:.3}, {:.3}, {:.3}) m", hit.world[0], hit.world[1], hit.world[2]);
    let galley = painter.layout_no_wrap(txt, m.font(), tokens.textPrimary);
    let boxPos = pos2(sp.x + m.x * 3.0, sp.y - galley.size().y - m.x * 2.0);
    let boxRect = Rect::from_min_size(boxPos, galley.size() + vec2(m.padX * 1.5, m.padY * 1.2));
    painter.rect(
        boxRect,
        egui::CornerRadius::same(m.radius),
        withAlpha(tokens.panelBg, 15),
        Stroke::new(1.0, tokens.accent),
        egui::StrokeKind::Inside,
    );
    painter.galley(pos2(boxRect.left() + m.padX * 0.75, boxRect.top() + m.padY * 0.6), galley, tokens.textPrimary);
}
