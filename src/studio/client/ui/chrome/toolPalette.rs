use crate::cadToolState::{ActiveCadTool, CompassUcs, MoveKind, SketchShapeKind, SketchSubOp};
use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::theme::Tokens;
use crate::ui::toolCommands::{ToolAction, ToolActiveKind, ToolPaletteTab, clustersForTab};
use crate::ui::uiKit::{self, UiDensity, UiMetrics};
use egui::{pos2, vec2};

#[derive(Debug, Clone)]
pub struct ToolPaletteState {
    pub open: bool,
    pub minimized: bool,
    pub activeTab: ToolPaletteTab,
}

impl Default for ToolPaletteState {
    fn default() -> Self {
        Self {
            open: false,
            minimized: false,
            activeTab: ToolPaletteTab::Compass,
        }
    }
}

pub struct ToolPaletteContext<'a> {
    pub activeTool: ActiveCadTool,
    pub moveKind: MoveKind,
    pub sketchShape: SketchShapeKind,
    pub sketchSubOp: SketchSubOp,
    pub boxSelectMode: bool,
    pub pickOriginPending: bool,
    pub pickFaceUcsPending: bool,
    pub compass: &'a CompassUcs,
    pub caseBrowserOpen: bool,
    pub gridCols: usize,
    pub maxVisibleRows: usize,
}

pub fn computeToolPaletteWidth(
    ctx: &egui::Context,
    viewportRect: egui::Rect,
    tab: ToolPaletteTab,
    gridCols: usize,
    maxVisibleRows: usize,
) -> f32 {
    let estM = UiMetrics::forCtx(ctx, UiDensity::Inline);
    let cols = gridCols.clamp(2, 6);
    let maxRows = maxVisibleRows.clamp(4, 12);
    let clusters = clustersForTab(tab);
    let clusterCounts: Vec<usize> = clusters.iter().map(|c| c.items.len()).collect();
    let gm = uiKit::computeTileClusterGridMetrics(estM, &clusterCounts, cols, maxRows);
    let scrollExtra = if gm.needsScroll { estM.padX * 2.0 } else { 0.0 };
    let framePadX = (estM.x * 2.5).round() * 2.0;
    let sepW = estM.tileGap * 3.0;
    (estM.railW + sepW + gm.gridW + scrollExtra + framePadX)
        .min((viewportRect.width() * 0.48).max(estM.tileSide * 4.0))
}

fn isToolActive(kind: ToolActiveKind, pctx: &ToolPaletteContext<'_>) -> bool {
    match kind {
        ToolActiveKind::None => false,
        ToolActiveKind::CompassWorld => pctx.compass.isWorld(),
        ToolActiveKind::CompassFacePending => pctx.pickFaceUcsPending,
        ToolActiveKind::CompassOriginPending => pctx.pickOriginPending,
        ToolActiveKind::CompassXPlus => {
            pctx.compass.zAxis[0].abs() > 0.99 && !pctx.compass.isWorld()
        }
        ToolActiveKind::CompassYPlus => pctx.compass.zAxis[1].abs() > 0.99,
        ToolActiveKind::CompassZPlus => {
            pctx.compass.zAxis[2].abs() > 0.99 && !pctx.compass.isWorld()
        }
        ToolActiveKind::SketchShape(sh) => {
            pctx.activeTool == ActiveCadTool::Sketch2D
                && pctx.sketchSubOp == SketchSubOp::Draw
                && pctx.sketchShape == sh
        }
        ToolActiveKind::SketchSubOp(sub) => {
            pctx.activeTool == ActiveCadTool::Sketch2D && pctx.sketchSubOp == sub
        }
        ToolActiveKind::ActiveTool(tool) => {
            if tool == ActiveCadTool::Move {
                pctx.activeTool == ActiveCadTool::Move && pctx.moveKind != MoveKind::Rotate
            } else {
                pctx.activeTool == tool
            }
        }
        ToolActiveKind::RotateModel => {
            pctx.activeTool == ActiveCadTool::Move && pctx.moveKind == MoveKind::Rotate
        }
        ToolActiveKind::BoxSelect => pctx.boxSelectMode,
    }
}

pub fn showToolPalette(
    ctx: &egui::Context,
    viewportRect: egui::Rect,
    tokens: Tokens,
    state: &mut ToolPaletteState,
    pctx: &ToolPaletteContext<'_>,
) -> Option<ToolAction> {
    let estM = UiMetrics::forCtx(ctx, UiDensity::Inline);
    if !state.open
        || viewportRect.width() < estM.tileSide * 3.0
        || viewportRect.height() < estM.tileSide * 3.0
    {
        return None;
    }

    let cols = pctx.gridCols.clamp(2, 6);
    let maxRows = pctx.maxVisibleRows.clamp(4, 12);
    let curClusters = clustersForTab(state.activeTab);
    let curCounts: Vec<usize> = curClusters.iter().map(|c| c.items.len()).collect();
    let curGm = uiKit::computeTileClusterGridMetrics(estM, &curCounts, cols, maxRows);
    let tabCount = ToolPaletteTab::ALL.len();
    let railMinH =
        tabCount as f32 * estM.tileSide + (tabCount.saturating_sub(1)) as f32 * estM.tileGap;
    let bodyH = curGm.contentH.max(railMinH);

    let paletteW = computeToolPaletteWidth(ctx, viewportRect, state.activeTab, pctx.gridCols, pctx.maxVisibleRows);
    let rightReserve = if pctx.caseBrowserOpen {
        (viewportRect.width() * 0.25).clamp(estM.tileSide * 6.0, estM.tileSide * 9.0)
    } else {
        0.0
    };
    let defaultAnchor = pos2(
        (viewportRect.right() - rightReserve - paletteW - estM.x * 3.0)
            .max(viewportRect.left() + estM.x * 2.0),
        (viewportRect.top() + estM.x * 26.0).max(viewportRect.top() + estM.padY * 2.0),
    );

    let tabAccent = state.activeTab.toWorkspaceTab().accent(tokens.dark);
    let mut cfg = DialogShellConfig::floating(
        "ffToolPaletteAnchor",
        state.activeTab.title(),
        state.activeTab.icon(),
    );
    cfg.width = paletteW;
    cfg.maxBodyHeight = bodyH.min((viewportRect.height() - estM.padY * 10.0).max(estM.tileSide * 5.0));
    cfg.allowPopout = false;
    cfg.showFooter = false;
    cfg.resizable = false;
    cfg.compact = true;
    cfg.closeOnEscape = false;
    cfg.anchorRight = true;
    cfg.rightReserve = rightReserve;
    cfg.defaultPos = Some(defaultAnchor);
    cfg.guideKey = Some("cad.toolbox");
    cfg.accentOverride = Some(tabAccent);

    let mut action: Option<ToolAction> = None;

    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Inline);
        let uiGm = uiKit::computeTileClusterGridMetrics(m, &curCounts, cols, maxRows);
        let uiRailMinH =
            tabCount as f32 * m.tileSide + (tabCount.saturating_sub(1)) as f32 * m.tileGap;
        let uiBodyH = uiGm.contentH.max(uiRailMinH);


        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = vec2(m.tileGap, m.tileGap);

            ui.vertical(|ui| {
                ui.set_width(m.railW);
                ui.set_min_height(uiBodyH);
                ui.spacing_mut().item_spacing.y = m.tileGap;
                for &tab in ToolPaletteTab::ALL.iter() {
                    let isCur = state.activeTab == tab;
                    let accent = tab.toWorkspaceTab().accent(tokens.dark);
                    if uiKit::railIconBtn(
                        ui,
                        tokens,
                        m,
                        tab.icon(),
                        isCur,
                        Some(accent),
                        tab.title(),
                        tab.subtitle(),
                    )
                    .clicked()
                    {
                        state.activeTab = tab;
                    }
                }
            });

            uiKit::toolbarSep(ui, tokens, m, uiBodyH);

            ui.vertical(|ui| {
                let picked = uiKit::tileClusterGrid(
                    ui,
                    tokens,
                    m,
                    state.activeTab.title(),
                    &curCounts,
                    cols,
                    maxRows,
                    |ui, ci, ti| {
                        let cluster = &curClusters[ci];
                        let spec = &cluster.items[ti];
                        let active = isToolActive(spec.activeKind, pctx);
                        ui.push_id((cluster.id, ti), |ui| {
                            if uiKit::toolTileBtn(
                                ui,
                                tokens,
                                m,
                                spec.icon,
                                active,
                                Some(tabAccent),
                                spec.title,
                                spec.hint,
                            )
                            .clicked()
                            {
                                Some(spec.action.clone())
                            } else {
                                None
                            }
                        })
                        .inner
                    },
                );
                if picked.is_some() {
                    action = picked;
                }
            });
        });
    });

    if outcome == DialogOutcome::Closed {
        state.open = false;
    }
    if action.is_some()
        && let Some(fid) = ctx.memory(|m| m.focused())
    {
        ctx.memory_mut(|m| m.surrender_focus(fid));
    }

    action
}
