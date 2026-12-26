use crate::gpu::DisplayMode;
use crate::gpu::camera::{OrbitCamera, ViewPreset};
use crate::selection::{MeasureResult, ProbeHit};
use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::{Tokens, withAlpha};
use crate::ui::uiKit::{self, UiDensity, UiMetrics};
use egui::{
    Align2, Color32, CornerRadius, FontId, Id, Key, Order, Pos2, Rect,
    Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use freeFOAMProtocol::PhysicsSchemaRegistry;
use freeFOAMProtocol::SectionPlaneSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectMode {
    Face,
    NamedPatch,
    Body,
    Edge,
    Vertex,
    MeshPatch,
}

impl SelectMode {
    pub const ALL: [Self; 6] = [
        Self::Face,
        Self::NamedPatch,
        Self::Body,
        Self::Edge,
        Self::Vertex,
        Self::MeshPatch,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Face => "Face (1)",
            Self::NamedPatch => "Named Patch (2)",
            Self::Body => "Solid Body (3)",
            Self::Edge => "Edge (4)",
            Self::Vertex => "Vertex (5)",
            Self::MeshPatch => "Mesh Patch (6)",
        }
    }

    pub fn shortLabel(self) -> &'static str {
        match self {
            Self::Face => "Face",
            Self::NamedPatch => "Patch",
            Self::Body => "Body",
            Self::Edge => "Edge",
            Self::Vertex => "Vert",
            Self::MeshPatch => "Mesh",
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct QuickNamedPatchState {
    pub open: bool,
    pub name: String,
    pub roleId: String,
    pub roleLockedByUser: bool,
    pub focusRequested: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickNamedPatchOutcome {
    None,
    Confirmed { name: String, roleId: String },
    Cancelled,
}

pub struct MeshingGuideOverlay {
    pub showBlockBounds: bool,
    pub bgMin: [f32; 3],
    pub bgMax: [f32; 3],
    pub showLocation: bool,
    pub location: [f32; 3],
    pub locationInside: Option<bool>,
    pub refinementBoxes: Vec<([f32; 3], [f32; 3], String)>,
    pub activePivot: Option<[f32; 3]>,
    pub selectedEdge: Option<([f32; 3], [f32; 3])>,
    pub selectedVertex: Option<[f32; 3]>,
    pub measureLine: Option<([f32; 3], [f32; 3], String)>,
    pub probePoint: Option<([f32; 3], String)>,
    pub boxZoomRect: Option<(Pos2, Pos2)>,
}

fn sanitizePatchName(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn showQuickNamedPatchPopup(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    _topOffset: f32,
    state: &mut QuickNamedPatchState,
    schema: &PhysicsSchemaRegistry,
    selectedCount: usize,
    totalArea: f64,
    existingGroupNames: &[String],
) -> QuickNamedPatchOutcome {
    if !state.open {
        return QuickNamedPatchOutcome::None;
    }

    if state.roleId.is_empty() {
        state.roleId = "wall".to_string();
    }

    let escapePressed = ctx.input(|i| i.key_pressed(Key::Escape));
    let enterPressed = ctx.input(|i| i.key_pressed(Key::Enter));

    let sanitized = sanitizePatchName(&state.name);
    let canConfirm = !sanitized.is_empty();
    let isAppend = canConfirm && existingGroupNames.iter().any(|g| g == &sanitized);
    let confirmLbl = if isAppend {
        format!("+ Append to '{sanitized}'")
    } else {
        "Create Named Patch".to_string()
    };
    let subtitle = format!("{selectedCount} face(s) · {totalArea:.4} m²");

    let mut cfg = DialogShellConfig::modal("ff_quick_named_patch", "Named Patch", SvgIcon::Tag);
    cfg.subtitle = Some(&subtitle);
    cfg.width = (viewportRect.width() * 0.34).clamp(360.0, 480.0);
    cfg.maxBodyHeight = 260.0;
    cfg.primaryLabel = &confirmLbl;
    cfg.primaryIcon = Some(SvgIcon::CheckSquare);
    cfg.primaryDisabled = !canConfirm;
    cfg.primaryDisabledReason = Some("Enter a non-empty patch name");
    cfg.cancelLabel = "Cancel";
    cfg.showCancel = true;

    let dlgOutcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);
        uiKit::rowLabel(ui, tokens, m, "Patch Name", tokens.textMuted, false, false, false);
        ui.add_space(m.gapY * 0.5);
        let nameResp = uiKit::textInput(
            ui,
            tokens,
            m,
            &mut state.name,
            ui.available_width(),
            "Patch name (e.g. inlet_air, outlet, wall_hot)",
        );
        if state.focusRequested {
            nameResp.request_focus();
            state.focusRequested = false;
        }


        ui.add_space(m.gapY);
        uiKit::rowLabel(ui, tokens, m, "Boundary Role", tokens.textMuted, false, false, false);
        ui.add_space(m.gapY * 0.5);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(m.gapX, m.gapY);
            for role in schema.roles.iter().filter(|r| r.isBoundary) {
                let active = state.roleId == role.id;
                let roleCol = crate::ui::theme::rgbaBytes(role.color);
                if uiKit::toggleChip(ui, tokens, m, &role.label, active, roleCol, "").clicked() {
                    state.roleId = role.id.clone();
                    state.roleLockedByUser = true;
                }
            }
        });
    });

    let finalSanitized = sanitizePatchName(&state.name);
    let finalCanConfirm = !finalSanitized.is_empty();
    if matches!(dlgOutcome, DialogOutcome::Apply) || (enterPressed && finalCanConfirm) {
        state.open = false;
        QuickNamedPatchOutcome::Confirmed {
            name: finalSanitized,
            roleId: state.roleId.clone(),
        }
    } else if matches!(dlgOutcome, DialogOutcome::Cancel | DialogOutcome::Closed) || escapePressed {
        state.open = false;
        QuickNamedPatchOutcome::Cancelled
    } else {
        QuickNamedPatchOutcome::None
    }
}

pub(crate) fn paintDashedLine(
    painter: &egui::Painter,
    a: Pos2,
    b: Pos2,
    dashLen: f32,
    gapLen: f32,
    stroke: Stroke,
) {
    let delta = b - a;
    let total = delta.length();
    if total <= 1e-3 {
        return;
    }
    let dir = delta / total;
    let step = dashLen + gapLen;
    let mut dist = 0.0_f32;
    while dist < total {
        let endDist = (dist + dashLen).min(total);
        painter.line_segment([a + dir * dist, a + dir * endDist], stroke);
        dist += step;
    }
}

pub fn paintMarqueeBox(painter: &egui::Painter, start: Pos2, end: Pos2) {
    let rect = Rect::from_two_pos(start, end);
    let isWindow = end.x >= start.x;
    let font = FontId::proportional(9.5);
    let (strokeCol, fillCol, badgeBg) = crate::ui::theme::marqueePalette(isWindow);
    let label = if isWindow { "WINDOW" } else { "CROSSING" };

    painter.rect_filled(rect, CornerRadius::ZERO, fillCol);
    if isWindow {
        painter.rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.5, strokeCol),
            StrokeKind::Middle,
        );
    } else {
        let stroke = Stroke::new(1.5, strokeCol);
        let tl = rect.left_top();
        let tr = rect.right_top();
        let br = rect.right_bottom();
        let bl = rect.left_bottom();
        paintDashedLine(painter, tl, tr, 6.0, 4.0, stroke);
        paintDashedLine(painter, tr, br, 6.0, 4.0, stroke);
        paintDashedLine(painter, br, bl, 6.0, 4.0, stroke);
        paintDashedLine(painter, bl, tl, 6.0, 4.0, stroke);
    }

    let galley = painter.layout_no_wrap(label.to_string(), font, strokeCol);
    let badgeSz = vec2(galley.size().x + 10.0, galley.size().y + 4.0);
    let badgePos = pos2(rect.left() + 4.0, (rect.top() - badgeSz.y - 2.0).max(4.0));
    let badgeRect = Rect::from_min_size(badgePos, badgeSz);
    painter.rect_filled(badgeRect, CornerRadius::same(3), badgeBg);
    painter.galley(
        pos2(
            badgeRect.center().x - galley.size().x * 0.5,
            badgeRect.center().y - galley.size().y * 0.5,
        ),
        galley,
        strokeCol,
    );
}

#[derive(Default)]
pub struct HudEvents {
    pub fitView: bool,
    pub preset: Option<ViewPreset>,
    pub sectionDragging: bool,
    pub sectionCommitted: bool,
    pub alignSectionToFace: Option<usize>,
    pub sectionHudBottomY: f32,
    pub depthPeelPick: Option<u32>,
    pub clearMeasure: bool,
    pub clearProbe: bool,
}

pub struct HudExtras<'a> {
    pub hasSelectedFace: bool,
    pub showOnlyCutLayer: &'a mut bool,
    pub primarySectionMuted: &'a mut bool,
    pub extraSections: &'a mut Vec<SectionPlaneSpec>,
    pub sectionHudDrag: &'a mut egui::Vec2,
    pub sliceBusySecs: Option<f32>,
    pub depthPeelItems: &'a [(u32, String)],
    pub activeFaceId: u32,
    pub measureResult: Option<&'a MeasureResult>,
    pub probeHit: Option<&'a ProbeHit>,
}

#[allow(clippy::too_many_arguments)]
pub fn showViewportHuds(
    ctx: &egui::Context,
    viewportRect: Rect,
    tokens: Tokens,
    camera: &mut OrbitCamera,
    displayMode: &mut DisplayMode,
    section: &mut SectionPlaneSpec,
    crinkleMode: &mut bool,
    hasVolumeMesh: bool,
    showGrid: &mut bool,
    showOriginTriad: &mut bool,
    showBcBadges: &mut bool,
    bboxMin: [f32; 3],
    bboxMax: [f32; 3],
    showPtyBar: bool,
    extras: HudExtras<'_>,
) -> HudEvents {
    let mut events = HudEvents::default();

    let baseFontSz = ctx
        .global_style()
        .text_styles
        .get(&egui::TextStyle::Body)
        .map(|f| f.size)
        .unwrap_or(14.0);
    let estM = UiMetrics::fromBodyH(baseFontSz * 1.25, UiDensity::Inline);

    let viewBarResp = egui::Area::new(Id::unique("ff_hud_view_bar"))
        .order(Order::Middle)
        .pivot(Align2::RIGHT_TOP)
        .fixed_pos(pos2(
            (viewportRect.right() - estM.x * 2.5).round(),
            (viewportRect.top() + estM.x * 2.0).round(),
        ))
        .show(ctx, |ui| {
            uiKit::row(ui, UiDensity::Inline, |ui, m| {
                let viewLbl = if camera.orthographic {
                    "[Ortho View]"
                } else {
                    "[Custom View]"
                };
                uiKit::transparentHudMenu(ui, tokens, "ff_hud_view_menu", viewLbl, |ui| {
                    let dm = UiMetrics::forUi(ui, UiDensity::Inline);
                    uiKit::rowLabel(ui, tokens, dm, "VIEW ORIENTATION", tokens.textMuted, true, false, false);
                    for preset in ViewPreset::ALL {
                        if uiKit::dropdownItem(ui, tokens, dm, false, preset.label()) {
                            events.preset = Some(preset);
                        }
                    }
                    ui.separator();
                    if uiKit::dropdownItem(ui, tokens, dm, false, "Fit All (F)") {
                        events.fitView = true;
                    }
                    let projTxt = if camera.orthographic {
                        "Switch to Perspective"
                    } else {
                        "Switch to Orthographic"
                    };
                    if uiKit::dropdownItem(ui, tokens, dm, false, projTxt) {
                        camera.orthographic = !camera.orthographic;
                    }
                    let _ = (&showGrid, &showOriginTriad, &showBcBadges);
                });

                let styleLbl = if section.enabled {
                    format!("[{} | Sec]", displayMode.label())
                } else {
                    format!("[{}]", displayMode.label())
                };
                uiKit::transparentHudMenu(ui, tokens, "ff_hud_style_menu", &styleLbl, |ui| {
                    let dm = UiMetrics::forUi(ui, UiDensity::Inline);
                    uiKit::rowLabel(ui, tokens, dm, "VISUAL STYLE", tokens.textMuted, true, false, false);
                    for mode in DisplayMode::ALL {
                        if uiKit::dropdownItem(ui, tokens, dm, *displayMode == mode, mode.label()) {
                            *displayMode = mode;
                        }
                    }
                });
                let _ = m;
            });
        });

    let viewBarBottom = viewBarResp.response.rect.bottom();
    let gizmoSide = (estM.x * 22.0).clamp(76.0, 104.0);
    let gizmoRadius = gizmoSide * 0.33;
    let gizmoCenter = pos2(
        viewportRect.right() - gizmoSide * 0.5 - estM.x * 2.5,
        (viewBarBottom + estM.x * 2.5 + gizmoSide * 0.5).round(),
    );
    egui::Area::new(Id::unique("ff_hud_6axis_gizmo"))
        .order(Order::Middle)
        .fixed_pos(gizmoCenter - vec2(gizmoSide * 0.5, gizmoSide * 0.5))
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(gizmoSide, gizmoSide), Sense::hover());
            let (fitClicked, axisPreset) =
                draw6AxisGizmo(ui, tokens, camera, rect.center(), gizmoRadius);
            if fitClicked {
                events.fitView = true;
            }
            if let Some(p) = axisPreset {
                events.preset = Some(p);
            }
        });

    if *showOriginTriad && viewportRect.width() > 2.0 && viewportRect.height() > 2.0 {
        let triadScale = camera.distance.max(0.04) * 0.095;
        let tipDist = 1.18 * triadScale;
        let painter = ctx.layer_painter(egui::LayerId::new(
            Order::Background,
            Id::unique("ff_origin_axis_labels"),
        ));
        for (worldPt, lbl, col) in [
            (glam::Vec3::new(tipDist, 0.0, 0.0), "X", crate::ui::theme::axisColor(3, true)),
            (glam::Vec3::new(0.0, tipDist, 0.0), "Y", crate::ui::theme::axisColor(4, true)),
            (glam::Vec3::new(0.0, 0.0, tipDist), "Z", crate::ui::theme::axisColor(5, true)),
        ] {
            if let Some((screenPos, _)) = camera.projectWorldToScreen(worldPt, viewportRect) {
                if viewportRect.contains(screenPos) {
                    painter.text(screenPos, Align2::CENTER_CENTER, lbl, estM.font(), col);
                }
            }
        }
    }

    if section.enabled {
        let totalPlanes = 1 + extras.extraSections.len();
        let activePlanes = usize::from(!*extras.primarySectionMuted)
            + extras.extraSections.iter().filter(|p| p.enabled).count();
        let panelW = (viewportRect.width() * 0.54).clamp(estM.x * 92.0, estM.x * 168.0);
        let defaultPos = pos2(
            (viewportRect.center().x - panelW * 0.5).round(),
            (viewportRect.top() + estM.x * 2.0).round(),
        );
        let estPanelH = estM.rowH * (totalPlanes as f32 + 1.4) + estM.gapY * (totalPlanes as f32 + 2.0);
        let clampedPos = uiKit::clampPopupRect(
            defaultPos + *extras.sectionHudDrag,
            vec2(panelW, estPanelH),
            viewportRect,
            estM.x * 1.5,
        );
        *extras.sectionHudDrag = clampedPos - defaultPos;

        let secArea = egui::Area::new(Id::unique("ff_section_hud"))
            .order(Order::Middle)
            .fixed_pos(clampedPos)
            .show(ctx, |ui| {
                uiKit::floatingPanel(ui, tokens, estM, panelW, None, 15, |ui| {
                    let mut addPlaneClicked = false;
                    let mut hdrRightCommit = false;
                    uiKit::splitRow(
                        ui,
                        UiDensity::Inline,
                        |ui, m| {
                            uiKit::dragGrip(ui, tokens, m, extras.sectionHudDrag, "");
                            let (icoR, _) = ui.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
                            crate::ui::svgIcons::paintSvg(
                                ui.painter(),
                                Rect::from_center_size(icoR.center(), vec2(m.iconS, m.iconS)),
                                SvgIcon::SectionCut,
                                tokens.accent,
                            );
                            uiKit::rowLabel(ui, tokens, m, "SECTION", tokens.accent, true, false, false);
                            let countBadge = format!("{activePlanes}/{totalPlanes}");
                            uiKit::chip(ui, tokens, m, &countBadge, uiKit::ChipTone::Accent);
                            if totalPlanes < crate::gpu::viewportRenderer::MAX_SECTION_PLANES
                                && uiKit::pillBtn(
                                    ui,
                                    tokens,
                                    m,
                                    "Add Plane",
                                    Some(SvgIcon::FilePlus),
                                    None,
                                    "",
                                )
                                .clicked()
                            {
                                addPlaneClicked = true;
                            }
                        },
                        |ui, m| {
                            if uiKit::iconBtn(ui, tokens, m, SvgIcon::X, false, None, "").clicked() {
                                section.enabled = false;
                                hdrRightCommit = true;
                            }
                            if hasVolumeMesh {
                                if *crinkleMode {
                                    uiKit::checkboxRow(
                                        ui,
                                        tokens,
                                        m,
                                        "Cut Layer",
                                        extras.showOnlyCutLayer,
                                    );
                                }
                                if uiKit::checkboxRow(ui, tokens, m, "Crinkle", crinkleMode) {
                                    if !*crinkleMode {
                                        *extras.showOnlyCutLayer = false;
                                    }
                                    hdrRightCommit = true;
                                }
                            }
                            if let Some(secs) = extras.sliceBusySecs {
                                uiKit::monoChip(ui, tokens, m, &format!("{secs:.1}s"));
                                uiKit::spinner(ui, tokens, m, tokens.warn);
                            }
                        },
                    );
                    if addPlaneClicked {
                        let nextAxis = match totalPlanes % 3 {
                            1 => 0usize,
                            2 => 1usize,
                            _ => 2usize,
                        };
                        let mut n = [0.0_f32; 3];
                        n[nextAxis] = 1.0;
                        extras.extraSections.push(SectionPlaneSpec {
                            enabled: true,
                            normal: n,
                            offset: 0.5 * (bboxMin[nextAxis] + bboxMax[nextAxis]),
                            flip: totalPlanes >= 3,
                        });
                        events.sectionCommitted = true;
                    }
                    if hdrRightCommit {
                        events.sectionCommitted = true;
                    }

                    ui.separator();

                    let mut removeIdx: Option<usize> = None;
                    for planeIdx in 0..totalPlanes {
                        let (isActive, planeRef): (bool, &mut SectionPlaneSpec) = if planeIdx == 0 {
                            (!*extras.primarySectionMuted, &mut *section)
                        } else {
                            let p = &mut extras.extraSections[planeIdx - 1];
                            (p.enabled, p)
                        };
                        let mut planeVis = isActive;
                        let mut axisIdx: usize = if planeRef.normal[0].abs() > 0.5 {
                            0
                        } else if planeRef.normal[1].abs() > 0.5 {
                            1
                        } else {
                            2
                        };
                        let pNorm = glam::Vec3::from(planeRef.normal).normalize_or_zero();
                        let (lo, hi) = if pNorm.length_squared() > 0.5 {
                            let mut pMin = f32::INFINITY;
                            let mut pMax = f32::NEG_INFINITY;
                            for cx in [bboxMin[0], bboxMax[0]] {
                                for cy in [bboxMin[1], bboxMax[1]] {
                                    for cz in [bboxMin[2], bboxMax[2]] {
                                        let d = cx * pNorm.x + cy * pNorm.y + cz * pNorm.z;
                                        pMin = pMin.min(d);
                                        pMax = pMax.max(d);
                                    }
                                }
                            }
                            let pSpan = (pMax - pMin).abs().max(0.1);
                            (pMin - pSpan * 0.02, pMax + pSpan * 0.02)
                        } else {
                            let sp = (bboxMax[axisIdx] - bboxMin[axisIdx]).abs().max(0.1);
                            (bboxMin[axisIdx] - sp * 0.02, bboxMax[axisIdx] + sp * 0.02)
                        };
                        let span = (hi - lo).abs().max(0.1);

                        uiKit::row(ui, UiDensity::Inline, |ui, m| {
                            if uiKit::eyeToggle(ui, tokens, m, planeVis).clicked() {
                                planeVis = !planeVis;
                                if planeIdx == 0 {
                                    *extras.primarySectionMuted = !planeVis;
                                } else {
                                    planeRef.enabled = planeVis;
                                }
                                events.sectionCommitted = true;
                            }
                            let prevAxis = axisIdx;
                            if uiKit::segmentedTabs(
                                ui,
                                tokens,
                                m,
                                &[(0usize, "X"), (1usize, "Y"), (2usize, "Z")],
                                &mut axisIdx,
                                false,
                            ) && axisIdx != prevAxis
                            {
                                let mut n = [0.0_f32; 3];
                                n[axisIdx] = 1.0;
                                planeRef.normal = n;
                                planeRef.offset = 0.5 * (bboxMin[axisIdx] + bboxMax[axisIdx]);
                                events.sectionCommitted = true;
                            }

                            let reserveRight = m.x * 46.0
                                + if extras.hasSelectedFace { m.ctrlH + m.x } else { 0.0 }
                                + if totalPlanes > 1 { m.ctrlH + m.x } else { 0.0 };
                            let sliderW = (ui.available_width() - reserveRight).max(m.x * 20.0);
                            let slAccent = if planeVis { tokens.accent } else { tokens.textMuted };
                            let sliderResp = uiKit::slider(
                                ui,
                                tokens,
                                m,
                                &mut planeRef.offset,
                                lo..=hi,
                                sliderW,
                                slAccent,
                            );
                            if sliderResp.dragged() {
                                events.sectionDragging = true;
                            }
                            if sliderResp.drag_stopped()
                                || (sliderResp.changed() && !sliderResp.dragged())
                            {
                                events.sectionCommitted = true;
                            }

                            let mut offF64 = planeRef.offset as f64;
                            let step = (span as f64 * 0.004).max(1e-4);
                            if uiKit::dragF64(
                                ui,
                                tokens,
                                m,
                                &mut offF64,
                                step,
                                lo as f64..=hi as f64,
                                "",
                                " m",
                                3,
                                "",
                            ) {
                                planeRef.offset = offF64 as f32;
                                events.sectionCommitted = true;
                            }

                            if uiKit::pillBtn(
                                ui,
                                tokens,
                                m,
                                if planeRef.flip { "Flip-" } else { "Flip+" },
                                None,
                                None,
                                "",
                            )
                            .clicked()
                            {
                                planeRef.flip = !planeRef.flip;
                                events.sectionCommitted = true;
                            }
                            if uiKit::iconBtn(ui, tokens, m, SvgIcon::RefreshCw, false, None, "")
                                .clicked()
                            {
                                planeRef.offset = 0.5 * (bboxMin[axisIdx] + bboxMax[axisIdx]);
                                events.sectionCommitted = true;
                            }
                            if extras.hasSelectedFace
                                && uiKit::iconBtn(ui, tokens, m, SvgIcon::CompassUcs, false, None, "")
                                    .clicked()
                            {
                                events.alignSectionToFace = Some(planeIdx);
                            }
                            if totalPlanes > 1
                                && uiKit::iconBtn(ui, tokens, m, SvgIcon::Trash, false, Some(tokens.err), "")
                                    .clicked()
                            {
                                removeIdx = Some(planeIdx);
                            }
                        });
                    }

                    if let Some(rmIdx) = removeIdx {
                        if rmIdx == 0 {
                            if !extras.extraSections.is_empty() {
                                let promoted = extras.extraSections.remove(0);
                                section.normal = promoted.normal;
                                section.offset = promoted.offset;
                                section.flip = promoted.flip;
                                *extras.primarySectionMuted = !promoted.enabled;
                            }
                        } else if rmIdx - 1 < extras.extraSections.len() {
                            extras.extraSections.remove(rmIdx - 1);
                        }
                        events.sectionCommitted = true;
                    }
                });
            });
        events.sectionHudBottomY = secArea.response.rect.bottom();
    }

    let bottomPad = if showPtyBar {
        estM.rowH + estM.x * 6.0
    } else {
        estM.x * 3.0
    };
    let mut stackBottom = viewportRect.bottom() - bottomPad;

    if extras.depthPeelItems.len() > 1 {
        let paneW = (viewportRect.width() * 0.42).clamp(220.0, 440.0);
        let resp = egui::Area::new(Id::unique("ffDepthPeelPanes"))
            .order(Order::Middle)
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(pos2(viewportRect.left() + estM.x * 2.5, stackBottom))
            .show(ctx, |ui| {
                uiKit::floatingPanel(ui, tokens, estM, paneW, None, 15, |ui| {
                    uiKit::row(ui, UiDensity::Inline, |ui, m| {
                        uiKit::rowLabel(ui, tokens, m, "DEPTH PEEL", tokens.accent, true, false, false);
                        for (idx, (fid, label)) in extras.depthPeelItems.iter().take(6).enumerate() {
                            let active = *fid == extras.activeFaceId;
                            let txt = format!("{}: {label}", idx + 1);
                            if uiKit::toggleChip(ui, tokens, m, &txt, active, tokens.accent, "Select occluded face behind cursor (Tab)").clicked() {
                                events.depthPeelPick = Some(*fid);
                            }
                        }
                    });
                });
            });
        stackBottom = resp.response.rect.top() - estM.gapY;
    }

    if let Some(res) = extras.measureResult {
        let txt = match res {
            MeasureResult::SingleFace { faceId, areaM2, centroid, normal } => format!(
                "Face #{faceId} · A={areaM2:.5} m² · C=({:.3}, {:.3}, {:.3}) · n=({:.2}, {:.2}, {:.2})",
                centroid[0], centroid[1], centroid[2], normal[0], normal[1], normal[2]
            ),
            MeasureResult::SingleEdge { length, .. } => format!("Edge L={length:.5} m"),
            MeasureResult::PointToPoint { distance, delta, .. } => format!(
                "L={distance:.5} m · Δ=({:.4}, {:.4}, {:.4}) m",
                delta[0], delta[1], delta[2]
            ),
            MeasureResult::FaceToFace { faceA, faceB, distance, delta, angleDeg, .. } => format!(
                "#{faceA}↔#{faceB} · L={distance:.5} m · Δ=({:.4}, {:.4}, {:.4}) · θ={angleDeg:.2}°",
                delta[0], delta[1], delta[2]
            ),
        };
        let pillW = (viewportRect.width() * 0.48).clamp(240.0, 520.0);
        let resp = egui::Area::new(Id::unique("ffMeasurePill"))
            .order(Order::Middle)
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(pos2(viewportRect.left() + estM.x * 2.5, stackBottom))
            .show(ctx, |ui| {
                uiKit::floatingPanel(ui, tokens, estM, pillW, None, 15, |ui| {
                    uiKit::splitRow(
                        ui,
                        UiDensity::Inline,
                        |ui, m| {
                            uiKit::rowLabel(ui, tokens, m, "MEASURE", tokens.warn, true, false, false);
                            uiKit::monoChip(ui, tokens, m, &txt);
                        },
                        |ui, m| {
                            if uiKit::iconBtn(ui, tokens, m, SvgIcon::X, false, None, "Clear Measurement").clicked() {
                                events.clearMeasure = true;
                            }
                        },
                    );
                });
            });
        stackBottom = resp.response.rect.top() - estM.gapY;
    }

    if let Some(hit) = extras.probeHit {
        let kind = if hit.isMeshPatch { "Mesh" } else { "CAD" };
        let txt = format!(
            "[{kind}] {} (#{}) · ({:.4}, {:.4}, {:.4}) m · A={:.5} m²",
            hit.label, hit.faceId, hit.worldPos[0], hit.worldPos[1], hit.worldPos[2], hit.areaM2
        );
        let pillW = (viewportRect.width() * 0.48).clamp(240.0, 520.0);
        egui::Area::new(Id::unique("ffProbePill"))
            .order(Order::Middle)
            .pivot(Align2::LEFT_BOTTOM)
            .fixed_pos(pos2(viewportRect.left() + estM.x * 2.5, stackBottom))
            .show(ctx, |ui| {
                uiKit::floatingPanel(ui, tokens, estM, pillW, None, 15, |ui| {
                    uiKit::splitRow(
                        ui,
                        UiDensity::Inline,
                        |ui, m| {
                            uiKit::rowLabel(ui, tokens, m, "PROBE", tokens.ok, true, false, false);
                            uiKit::monoChip(ui, tokens, m, &txt);
                        },
                        |ui, m| {
                            if uiKit::iconBtn(ui, tokens, m, SvgIcon::X, false, None, "Clear Probe").clicked() {
                                events.clearProbe = true;
                            }
                        },
                    );
                });
            });
    }

    events
}

pub fn drawMeshingGuidesOverlay(
    ctx: &egui::Context,
    tokens: Tokens,
    camera: &OrbitCamera,
    viewportRect: Rect,
    guide: &MeshingGuideOverlay,
) {
    let hasAny = guide.showBlockBounds
        || guide.showLocation
        || !guide.refinementBoxes.is_empty()
        || guide.activePivot.is_some()
        || guide.selectedEdge.is_some()
        || guide.selectedVertex.is_some()
        || guide.measureLine.is_some()
        || guide.probePoint.is_some()
        || guide.boxZoomRect.is_some();
    if !hasAny || viewportRect.width() < 4.0 || viewportRect.height() < 4.0 {
        return;
    }

    let m = UiMetrics::fromBodyH(
        ctx.global_style()
            .text_styles
            .get(&egui::TextStyle::Body)
            .map(|f| f.size)
            .unwrap_or(14.0),
        UiDensity::Inline,
    );
    let painter = ctx
        .layer_painter(egui::LayerId::new(Order::Background, Id::unique("ff_meshing_guides")))
        .with_clip_rect(viewportRect);

    if guide.showBlockBounds {
        let [x0, y0, z0] = [
            guide.bgMin[0] as f32,
            guide.bgMin[1] as f32,
            guide.bgMin[2] as f32,
        ];
        let [x1, y1, z1] = [
            guide.bgMax[0] as f32,
            guide.bgMax[1] as f32,
            guide.bgMax[2] as f32,
        ];
        let corners = [
            glam::Vec3::new(x0, y0, z0),
            glam::Vec3::new(x1, y0, z0),
            glam::Vec3::new(x1, y1, z0),
            glam::Vec3::new(x0, y1, z0),
            glam::Vec3::new(x0, y0, z1),
            glam::Vec3::new(x1, y0, z1),
            glam::Vec3::new(x1, y1, z1),
            glam::Vec3::new(x0, y1, z1),
        ];
        let proj: [Option<Pos2>; 8] = corners
            .map(|c| camera.projectWorldToScreen(c, viewportRect).map(|(p, _)| p));
        let edges = [
            (0, 1), (1, 2), (2, 3), (3, 0),
            (4, 5), (5, 6), (6, 7), (7, 4),
            (0, 4), (1, 5), (2, 6), (3, 7),
        ];
        let lineStroke = Stroke::new(1.2, withAlpha(tokens.accent, 13));
        for (a, b) in edges {
            if let (Some(pa), Some(pb)) = (proj[a], proj[b]) {
                paintDashedLine(&painter, pa, pb, m.x * 1.5, m.x, lineStroke);
            }
        }
        if let Some(pMin) = proj[0] {
            painter.circle_filled(pMin, m.x * 0.9, tokens.accent);
            painter.text(pMin + vec2(m.x, m.x), Align2::LEFT_TOP, "Min", m.font(), tokens.accent);
        }
        if let Some(pMax) = proj[6] {
            painter.circle_filled(pMax, m.x * 0.9, tokens.accent);
            painter.text(pMax - vec2(m.x, m.x), Align2::RIGHT_BOTTOM, "Max", m.font(), tokens.accent);
        }
    }

    if guide.showLocation {
        let locVec = glam::Vec3::new(
            guide.location[0] as f32,
            guide.location[1] as f32,
            guide.location[2] as f32,
        );
        if let Some((pt, _)) = camera.projectWorldToScreen(locVec, viewportRect) {
            let col = match guide.locationInside {
                Some(true) => tokens.ok,
                Some(false) => tokens.warn,
                None => tokens.accent,
            };
            let arm = m.x * 2.0;
            let rad = m.x * 1.25;
            let st = Stroke::new(1.5, col);
            painter.line_segment([pt - vec2(arm, 0.0), pt + vec2(arm, 0.0)], st);
            painter.line_segment([pt - vec2(0.0, arm), pt + vec2(0.0, arm)], st);
            painter.circle_stroke(pt, rad, st);
            painter.text(
                pt + vec2(rad + m.x, -rad),
                Align2::LEFT_BOTTOM,
                "locationInMesh",
                m.font(),
                col,
            );
        }
    }

    for (bmin, bmax, label) in &guide.refinementBoxes {
        let corners = [
            glam::Vec3::new(bmin[0], bmin[1], bmin[2]),
            glam::Vec3::new(bmax[0], bmin[1], bmin[2]),
            glam::Vec3::new(bmax[0], bmax[1], bmin[2]),
            glam::Vec3::new(bmin[0], bmax[1], bmin[2]),
            glam::Vec3::new(bmin[0], bmin[1], bmax[2]),
            glam::Vec3::new(bmax[0], bmin[1], bmax[2]),
            glam::Vec3::new(bmax[0], bmax[1], bmax[2]),
            glam::Vec3::new(bmin[0], bmax[1], bmax[2]),
        ];
        let proj: [Option<Pos2>; 8] = corners
            .map(|c| camera.projectWorldToScreen(c, viewportRect).map(|(p, _)| p));
        let edges = [
            (0, 1), (1, 2), (2, 3), (3, 0),
            (4, 5), (5, 6), (6, 7), (7, 4),
            (0, 4), (1, 5), (2, 6), (3, 7),
        ];
        let st = Stroke::new(1.2, withAlpha(tokens.warn, 14));
        for (a, b) in edges {
            if let (Some(pa), Some(pb)) = (proj[a], proj[b]) {
                paintDashedLine(&painter, pa, pb, m.x * 1.4, m.x * 0.8, st);
            }
        }
        if let Some(pTop) = proj[6] {
            painter.text(pTop + vec2(m.x, -m.x), Align2::LEFT_BOTTOM, label, m.font(), tokens.warn);
        }
    }

    if let Some(pv) = guide.activePivot
        && let Some((pt, _)) = camera.projectWorldToScreen(glam::Vec3::from(pv), viewportRect)
    {
        let st = Stroke::new(1.5, tokens.ok);
        let r = m.x * 1.5;
        painter.circle_stroke(pt, r, st);
        painter.line_segment([pt - vec2(r * 1.4, 0.0), pt + vec2(r * 1.4, 0.0)], st);
        painter.line_segment([pt - vec2(0.0, r * 1.4), pt + vec2(0.0, r * 1.4)], st);
    }

    if let Some((a, b)) = guide.selectedEdge
        && let (Some((pa, _)), Some((pb, _))) = (
            camera.projectWorldToScreen(glam::Vec3::from(a), viewportRect),
            camera.projectWorldToScreen(glam::Vec3::from(b), viewportRect),
        )
    {
        let col = crate::ui::theme::viewportHighlightCyan();
        painter.line_segment([pa, pb], Stroke::new(2.8, col));
        painter.circle_filled(pa, 3.0, col);
        painter.circle_filled(pb, 3.0, col);
    }

    if let Some(vp) = guide.selectedVertex
        && let Some((pt, _)) = camera.projectWorldToScreen(glam::Vec3::from(vp), viewportRect)
    {
        let col = crate::ui::theme::viewportHighlightCyan();
        let r = m.x * 1.4;
        painter.circle_filled(pt, r, col);
        painter.circle_stroke(pt, r + 2.0, Stroke::new(1.2, Color32::WHITE));
    }

    if let Some((a, b, ref lbl)) = guide.measureLine
        && let (Some((pa, _)), Some((pb, _))) = (
            camera.projectWorldToScreen(glam::Vec3::from(a), viewportRect),
            camera.projectWorldToScreen(glam::Vec3::from(b), viewportRect),
        )
    {
        let col = tokens.warn;
        painter.line_segment([pa, pb], Stroke::new(2.0, col));
        painter.circle_filled(pa, 3.5, col);
        painter.circle_filled(pb, 3.5, col);
        let mid = pos2(0.5 * (pa.x + pb.x), 0.5 * (pa.y + pb.y));
        painter.text(mid + vec2(0.0, -m.x * 1.5), Align2::CENTER_BOTTOM, lbl, m.font(), col);
    }

    if let Some((pt3, ref lbl)) = guide.probePoint
        && let Some((pt, _)) = camera.projectWorldToScreen(glam::Vec3::from(pt3), viewportRect)
    {
        let col = tokens.ok;
        let r = m.x * 1.4;
        painter.circle_filled(pt, r * 0.6, col);
        painter.circle_stroke(pt, r * 1.2, Stroke::new(1.5, col));
        painter.text(pt + vec2(r * 1.6, -r), Align2::LEFT_BOTTOM, lbl, m.font(), col);
    }

    if let Some((a, b)) = guide.boxZoomRect {
        let zRect = Rect::from_two_pos(a, b);
        let col = crate::ui::theme::boxZoomColor();
        painter.rect_filled(zRect, CornerRadius::ZERO, crate::ui::theme::withRawAlpha(col, 26));
        let st = Stroke::new(1.5, col);
        paintDashedLine(&painter, zRect.left_top(), zRect.right_top(), 6.0, 4.0, st);
        paintDashedLine(&painter, zRect.right_top(), zRect.right_bottom(), 6.0, 4.0, st);
        paintDashedLine(&painter, zRect.right_bottom(), zRect.left_bottom(), 6.0, 4.0, st);
        paintDashedLine(&painter, zRect.left_bottom(), zRect.left_top(), 6.0, 4.0, st);
        painter.text(zRect.left_top() + vec2(4.0, -4.0), Align2::LEFT_BOTTOM, "BOX-ZOOM", m.font(), col);
    }
}

fn draw6AxisGizmo(
    ui: &mut Ui,
    tokens: Tokens,
    camera: &OrbitCamera,
    center: Pos2,
    radius: f32,
) -> (bool, Option<ViewPreset>) {
    let right = camera.right();
    let up = camera.up();
    let back = camera.back();

    struct AxisArm {
        label: &'static str,
        col: Color32,
        preset: ViewPreset,
        pos: bool,
        depth: f32,
        screen: Pos2,
    }

    let mut arms = [
        (glam::Vec3::X, "X", crate::ui::theme::axisColor(0, true), ViewPreset::Front, true),
        (-glam::Vec3::X, "-X", crate::ui::theme::axisColor(0, false), ViewPreset::Back, false),
        (glam::Vec3::Y, "Y", crate::ui::theme::axisColor(1, true), ViewPreset::Right, true),
        (-glam::Vec3::Y, "-Y", crate::ui::theme::axisColor(1, false), ViewPreset::Left, false),
        (glam::Vec3::Z, "Z", crate::ui::theme::axisColor(2, true), ViewPreset::Top, true),
        (-glam::Vec3::Z, "-Z", crate::ui::theme::axisColor(2, false), ViewPreset::Bottom, false),
    ]
    .map(|(dir, label, col, preset, pos)| {
        let sx = dir.dot(right);
        let sy = -dir.dot(up);
        let depth = dir.dot(back);
        AxisArm {
            label,
            col,
            preset,
            pos,
            depth,
            screen: pos2(center.x + sx * radius, center.y + sy * radius),
        }
    });

    arms.sort_by(|a, b| a.depth.total_cmp(&b.depth));

    let mut fitClicked = false;
    let mut chosenPreset = None;

    for (idx, ax) in arms.iter().enumerate() {
        let lineW = if ax.pos { 2.2 } else { 1.3 };
        let lineCol = if ax.pos { ax.col } else { withAlpha(ax.col, 9) };
        ui.painter().line_segment([center, ax.screen], Stroke::new(lineW, lineCol));

        let curR = if ax.pos { radius * 0.28 } else { radius * 0.21 };
        let p = ax.screen;
        let hit = Rect::from_center_size(p, vec2(curR * 2.3, curR * 2.3));
        let resp = ui.interact(hit, Id::unique(("ff_6axis", idx, ax.label)), Sense::click());
        let hovered = resp.hovered();

        let fill = if hovered { Color32::WHITE } else { ax.col };
        let (gizmoHoverText, gizmoBackText, _gizmoCenterIdle) = crate::ui::theme::viewGizmoColors();
        let textCol = if hovered {
            gizmoHoverText
        } else if ax.depth >= -0.05 {
            Color32::WHITE
        } else {
            gizmoBackText
        };

        ui.painter().circle_filled(p, curR, fill);
        ui.painter().circle_stroke(p, curR, Stroke::new(1.0, tokens.border));
        if ax.pos || hovered {
            ui.painter().text(
                p,
                Align2::CENTER_CENTER,
                ax.label,
                FontId::proportional((curR * 1.1).clamp(8.5, 11.5)),
                textCol,
            );
        }

        if resp.clicked() {
            chosenPreset = Some(ax.preset);
        }
    }

    let cR = radius * 0.14;
    let cHit = Rect::from_center_size(center, vec2(cR * 2.8, cR * 2.8));
    let cResp = ui.interact(cHit, Id::unique("ff_6axis_center"), Sense::click());
    let cCol = if cResp.hovered() {
        tokens.accent
    } else {
        crate::ui::theme::viewGizmoColors().2
    };
    ui.painter().circle_filled(center, cR, cCol);
    ui.painter().circle_stroke(center, cR, Stroke::new(1.0, tokens.border));
    if cResp.clicked() {
        fitClicked = true;
    }

    (fitClicked, chosenPreset)
}
