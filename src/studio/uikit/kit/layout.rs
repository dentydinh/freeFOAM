use super::*;
use crate::fonts;
use crate::svgIcons::{SvgIcon, paintSvg};
use crate::theme::{Tokens, withAlpha};
use egui::{
    Align, Color32, CornerRadius, Grid, Layout, Margin, Rect, RichText, ScrollArea, Sense, Stroke,
    Ui, Vec2, pos2, vec2,
};
use std::hash::Hash;


pub fn row<R>(ui: &mut Ui, density: UiDensity, add: impl FnOnce(&mut Ui, UiMetrics) -> R) -> R {
    let m = UiMetrics::forUi(ui, density);
    ui.horizontal(|ui| {
        ui.set_min_height(m.rowH);
        ui.spacing_mut().item_spacing.x = m.gapX;
        ui.spacing_mut().interact_size.y = m.ctrlH;
        ui.spacing_mut().button_padding = vec2(m.padX, m.padY);
        add(ui, m)
    })
    .inner
}

pub fn splitRow(
    ui: &mut Ui,
    density: UiDensity,
    left: impl FnOnce(&mut Ui, UiMetrics),
    right: impl FnOnce(&mut Ui, UiMetrics),
) {
    let m = UiMetrics::forUi(ui, density);
    ui.horizontal(|ui| {
        ui.set_min_height(m.rowH);
        ui.spacing_mut().item_spacing.x = m.gapX;
        ui.spacing_mut().interact_size.y = m.ctrlH;
        ui.spacing_mut().button_padding = vec2(m.padX, m.padY);
        left(ui, m);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_height(m.rowH);
            ui.spacing_mut().item_spacing.x = m.gapX;
            ui.spacing_mut().interact_size.y = m.ctrlH;
            right(ui, m);
        });
    });
}

pub fn toolbarSep(ui: &mut Ui, tokens: Tokens, m: UiMetrics, height: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(m.gapX, height.max(m.ctrlH)), Sense::hover());
    let x = rect.center().x.round() + 0.5;
    ui.painter().line_segment(
        [pos2(x, rect.top() + m.x), pos2(x, rect.bottom() - m.x)],
        Stroke::new(1.0, tokens.borderSubtle),
    );
}

#[allow(clippy::too_many_arguments)]

fn paletteGroupSep(ui: &mut Ui, tokens: Tokens, m: UiMetrics) {
    let w = ui.available_width().max(m.tileSide);
    let (rect, _) = ui.allocate_exact_size(vec2(w, m.clusterSepH), Sense::hover());
    let y = rect.center().y.round() + 0.5;
    ui.painter().line_segment(
        [pos2(rect.left() + m.x, y), pos2(rect.right() - m.x, y)],
        Stroke::new(1.0, tokens.borderSubtle),
    );
}

#[derive(Debug, Clone, Copy)]
pub struct TileClusterGridMetrics {
    pub gridW: f32,
    pub contentH: f32,
    pub needsScroll: bool,
}

pub fn computeTileClusterGridMetrics(
    m: UiMetrics,
    clusterCounts: &[usize],
    cols: usize,
    maxVisibleRows: usize,
) -> TileClusterGridMetrics {
    let c = cols.clamp(2, 6);
    let rMax = maxVisibleRows.clamp(4, 12);
    let gridW = c as f32 * m.tileSide + (c.saturating_sub(1)) as f32 * m.tileGap;
    let mut totalRows = 0usize;
    let mut nonEmptyClusters = 0usize;
    for &n in clusterCounts {
        if n > 0 {
            totalRows += n.div_ceil(c);
            nonEmptyClusters += 1;
        }
    }
    let sepCount = nonEmptyClusters.saturating_sub(1);
    let visibleRows = totalRows.min(rMax).max(1);
    let needsScroll = totalRows > rMax;
    let rowGaps = visibleRows.saturating_sub(1);
    let sepH = if needsScroll {
        0.0
    } else {
        sepCount as f32 * m.clusterSepH
    };
    let contentH = visibleRows as f32 * m.tileSide + rowGaps as f32 * m.tileGap + sepH;
    TileClusterGridMetrics {
        gridW,
        contentH,
        needsScroll,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tileClusterGrid<T, FRender>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    idSalt: &str,
    clusterCounts: &[usize],
    cols: usize,
    maxVisibleRows: usize,
    mut renderTile: FRender,
) -> Option<T>
where
    FRender: FnMut(&mut Ui, usize, usize) -> Option<T>,
{
    let c = cols.clamp(2, 6);
    let gm = computeTileClusterGridMetrics(m, clusterCounts, c, maxVisibleRows);
    let mut result: Option<T> = None;

    let mut drawClusters = |ui: &mut Ui| {
        ui.set_width(gm.gridW);
        ui.spacing_mut().item_spacing = vec2(m.tileGap, 0.0);
        let mut firstCluster = true;
        for (ci, &count) in clusterCounts.iter().enumerate() {
            if count == 0 {
                continue;
            }
            if !firstCluster {
                paletteGroupSep(ui, tokens, m);
            }
            firstCluster = false;
            Grid::new((idSalt, ci))
                .num_columns(c)
                .spacing(vec2(m.tileGap, m.tileGap))
                .show(ui, |ui| {
                    for ti in 0..count {
                        if let Some(val) = renderTile(ui, ci, ti) {
                            result = Some(val);
                        }
                        if (ti + 1) % c == 0 && ti + 1 < count {
                            ui.end_row();
                        }
                    }
                });
        }
    };

    if gm.needsScroll {
        ScrollArea::vertical()
            .id_salt((idSalt, "scroll"))
            .max_height(gm.contentH)
            .auto_shrink([true, true])
            .show(ui, |ui| {
                drawClusters(ui);
            });
    } else {
        drawClusters(ui);
    }

    result
}

pub fn segmentedTabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    items: &[(T, &str)],
    active: &mut T,
    equalWidth: bool,
) -> bool {
    let mut changed = false;
    let count = items.len().max(1) as f32;
    let eqW = equalWidth
        .then(|| ((ui.available_width() - m.gapX * (count - 1.0)) / count).max(m.ctrlH * 2.2));
    ui.horizontal(|ui| {
        ui.set_min_height(m.rowH);
        ui.spacing_mut().item_spacing.x = m.gapX;
        for &(val, lbl) in items {
            let isSel = *active == val;
            let fg = if isSel { tokens.accent } else { tokens.textPrimary };
            let font = if isSel { fonts::semiboldId(m.fontSz) } else { m.font() };
            let resp = paintBox(
                ui,
                m,
                BoxSpec {
                    label: lbl,
                    font,
                    fg,
                    icon: None,
                    sense: Sense::click(),
                    fixedW: eqW,
                    padX: m.padX * 1.1,
                    gapX: m.gapX,
                    radius: m.radius,
                    tip: "",
                },
                |resp| {
                    let fill = if isSel {
                        tokens.accentStep(3)
                    } else if resp.hovered() {
                        tokens.hover
                    } else {
                        tokens.surfaceStep(13, 15)
                    };
                    let b = if isSel {
                        tokens.accent
                    } else if resp.hovered() {
                        tokens.border
                    } else {
                        tokens.borderSubtle
                    };
                    (fill, Stroke::new(1.0, b), fg)
                },
            );
            if resp.clicked() && *active != val {
                *active = val;
                changed = true;
            }
        }
    });
    changed
}

pub fn sectionHeader(ui: &mut Ui, tokens: Tokens, icon: SvgIcon, title: &str) {
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    ui.add_space(m.x * 0.5);
    row(ui, UiDensity::Inline, |ui, m| {
        let _ = paintSquareIcon(
            ui,
            m.iconS,
            m.ctrlH,
            m.iconS,
            icon,
            m.radius,
            tokens.accent,
            Color32::TRANSPARENT,
            Sense::hover(),
            "",
        );
        rowLabel(ui, tokens, m, title, tokens.accent, true, false, false);
    });
    ui.add_space(m.x * 0.5);
}

pub fn card(ui: &mut Ui, tokens: Tokens, add: impl FnOnce(&mut Ui)) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    egui::Frame::new()
        .fill(tokens.surfaceStep(13, 15))
        .stroke(Stroke::new(1.0, tokens.borderSubtle))
        .corner_radius(CornerRadius::same((m.x * 1.75) as u8))
        .inner_margin(Margin::symmetric((m.x * 2.5) as i8, (m.x * 2.0) as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

pub fn tintedFrame(
    ui: &mut Ui,
    fill: Color32,
    strokeColor: Color32,
    radius: u8,
    padX: i8,
    padY: i8,
    add: impl FnOnce(&mut Ui),
) {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, strokeColor))
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(Margin::symmetric(padX, padY))
        .show(ui, |ui| {
            ui.vertical(add);
        });
}

#[allow(clippy::too_many_arguments)]
pub fn collapsibleSection(
    ui: &mut Ui,
    tokens: Tokens,
    id: impl Hash,
    icon: SvgIcon,
    title: &str,
    headerCtrl: SectionHeaderControl<'_>,
    defaultOpen: bool,
    addBody: impl FnOnce(&mut Ui),
) -> bool {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.hash(&mut hasher);
    let stateId = ui.make_persistent_id(("ffCollapseSec", std::hash::Hasher::finish(&hasher)));
    let mut open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(stateId))
        .unwrap_or(defaultOpen);
    let mut toggled = false;
    card(ui, tokens, |ui| {
        splitRow(
            ui,
            UiDensity::Form,
            |ui, m| {
                let chevIcon = if open {
                    SvgIcon::ChevronDown
                } else {
                    SvgIcon::ChevronRight
                };
                let chevCol = tokens.textMuted;
                let (_, chevResp) = paintSquareIcon(
                    ui,
                    m.iconS,
                    m.ctrlH,
                    m.iconS * 0.85,
                    chevIcon,
                    m.radius,
                    chevCol,
                    Color32::TRANSPARENT,
                    Sense::click(),
                    "",
                );
                let chevResp = chevResp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let _ = paintSquareIcon(
                    ui,
                    m.iconS,
                    m.ctrlH,
                    m.iconS,
                    icon,
                    m.radius,
                    tokens.accent,
                    Color32::TRANSPARENT,
                    Sense::hover(),
                    "",
                );
                let titleResp = rowLabel(ui, tokens, m, title, tokens.textPrimary, true, false, true)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if chevResp.clicked() || titleResp.clicked() {
                    open = !open;
                    ui.ctx().data_mut(|d| d.insert_temp(stateId, open));
                }
            },
            |ui, m| match headerCtrl {
                SectionHeaderControl::None => {}
                SectionHeaderControl::Badge(bTxt, bTone) => {
                    chip(ui, tokens, m, bTxt, bTone);
                }
                SectionHeaderControl::Toggle(flag) => {
                    let lbl = if *flag { "ON" } else { "OFF" };
                    if toggleChip(ui, tokens, m, lbl, *flag, tokens.accent, "").clicked() {
                        *flag = !*flag;
                        toggled = true;
                    }
                }
            },
        );
        if open {
            let m = UiMetrics::forUi(ui, UiDensity::Form);
            ui.add_space(m.gapY);
            ui.separator();
            ui.add_space(m.gapY);
            addBody(ui);
        }
    });
    toggled
}

pub fn formGrid(ui: &mut Ui, id: &str, addRows: impl FnOnce(&mut Ui)) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let maxMinCol = (m.ctrlH * 6.5).min(ui.available_width() * 0.42);
    let minCol =
        (ui.available_width() * 0.28).clamp(m.ctrlH * 4.5, maxMinCol.max(m.ctrlH * 4.5));
    Grid::new(id)
        .num_columns(2)
        .spacing([m.gapX * 1.6, m.gapY])
        .min_col_width(minCol)
        .show(ui, addRows);
}

pub fn formRow(
    ui: &mut Ui,
    tokens: Tokens,
    label: &str,
    tip: &str,
    addCtrl: impl FnOnce(&mut Ui, UiMetrics),
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    row(ui, UiDensity::Form, |ui, m| {
        let _ = rowLabel(ui, tokens, m, label, tokens.textMuted, false, false, false);
        if !tip.is_empty() {
            guideButton(ui, tokens, m, ("rowGuide", label, tip), tip);
        }
    });
    row(ui, UiDensity::Form, |ui, _| {
        addCtrl(ui, m);
    });
    ui.end_row();
}

pub fn formRowReadonly(
    ui: &mut Ui,
    tokens: Tokens,
    label: &str,
    value: &str,
    accent: Option<Color32>,
    mono: bool,
) {
    formRow(ui, tokens, label, "", |ui, m| {
        let col = accent.unwrap_or(tokens.textPrimary);
        let availW = ui.available_width().max(m.ctrlH * 4.0);
        let _ = mono;
        let font = m.font();
        let fullW = ui
            .painter()
            .layout_no_wrap(value.to_string(), font.clone(), col)
            .size()
            .x;
        let rt = RichText::new(value).font(font).color(col);
        let resp = ui
            .allocate_ui_with_layout(
                vec2(fullW.min(availW), m.ctrlH),
                Layout::left_to_right(Align::Center),
                |ui| ui.add(egui::Label::new(rt).truncate()),
            )
            .inner;
        let _ = (fullW, availW, resp);
    });
}

#[allow(clippy::too_many_arguments)]
pub fn formRowF64(
    ui: &mut Ui,
    tokens: Tokens,
    label: &str,
    val: &mut f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
    tip: &str,
) -> bool {
    let mut changed = false;
    formRow(ui, tokens, label, tip, |ui, m| {
        changed = dragF64(ui, tokens, m, val, speed, range, "", unit, 6, tip);
    });
    changed
}

pub fn formRowUsize(
    ui: &mut Ui,
    tokens: Tokens,
    label: &str,
    val: &mut usize,
    range: std::ops::RangeInclusive<usize>,
    suffix: &str,
    tip: &str,
) -> bool {
    let mut changed = false;
    formRow(ui, tokens, label, tip, |ui, m| {
        changed = dragUsize(ui, tokens, m, val, range, "", suffix, tip);
    });
    changed
}

pub fn formRowCheckbox(
    ui: &mut Ui,
    tokens: Tokens,
    label: &str,
    val: &mut bool,
    desc: &str,
) -> bool {
    let mut changed = false;
    formRow(ui, tokens, label, "", |ui, m| {
        changed = ui
            .checkbox(
                val,
                RichText::new(desc).size(m.fontSz).color(tokens.textPrimary),
            )
            .changed();
    });
    changed
}

pub fn scrollableBtnStrip<H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    idSalt: H,
    maxStripW: f32,
    addButtons: impl FnOnce(&mut Ui, UiMetrics),
) {
    let stateId = ui.make_persistent_id((&idSalt, "ffScrollStrip"));
    let (mut scrollX, prevMax, prevContentW) = ui
        .ctx()
        .data(|d| d.get_temp::<(f32, f32, f32)>(stateId))
        .unwrap_or((0.0, 0.0, 0.0));
    let arrowW = (m.ctrlH * 0.68).round();
    let maxTotalW = maxStripW.max(arrowW * 2.0 + m.ctrlH * 4.0);
    let fitsDirectly = prevContentW <= maxTotalW;

    if fitsDirectly {
        let allocW = if prevContentW > 0.5 { prevContentW } else { maxTotalW };
        let mut innerCw = 0.0_f32;
        ui.allocate_ui_with_layout(
            vec2(allocW, m.ctrlH),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = m.gapX;
                ui.spacing_mut().interact_size.y = m.ctrlH;
                addButtons(ui, m);
                innerCw = ui.min_rect().width().ceil();
            },
        );
        ui.ctx().data_mut(|d| d.insert_temp(stateId, (0.0_f32, 0.0_f32, innerCw)));
        return;
    }

    let innerW = (maxTotalW - arrowW * 2.0 - m.gapX * 2.0).max(m.ctrlH * 3.0);
    let stepPx = (innerW * 0.45).max(m.ctrlH * 4.0);
    let (stripRect, _) = ui.allocate_exact_size(vec2(maxTotalW, m.ctrlH), Sense::hover());

    if prevMax > 0.5 && ui.ctx().input(|i| i.pointer.hover_pos().is_some_and(|p| stripRect.contains(p))) {
        let d = ui.ctx().input(|i| if i.smooth_scroll_delta.x.abs() > 0.05 { i.smooth_scroll_delta.x } else { i.smooth_scroll_delta.y });
        if d.abs() > 0.05 {
            scrollX = (scrollX - d * 1.5).clamp(0.0, prevMax);
            ui.ctx().request_repaint();
        }
    }

    let leftRect = Rect::from_min_size(stripRect.min, vec2(arrowW, m.ctrlH));
    let midRect = Rect::from_min_size(pos2(leftRect.right() + m.gapX, stripRect.top()), vec2(innerW, m.ctrlH));
    let rightRect = Rect::from_min_size(pos2(midRect.right() + m.gapX, stripRect.top()), vec2(arrowW, m.ctrlH));
    let tri = |ui: &mut Ui, r: Rect, left: bool, on: bool, id: &str| -> bool {
        let resp = ui.interact(r, stateId.with(id), Sense::click());
        if on && resp.hovered() {
            ui.painter().rect_filled(r, CornerRadius::same(m.radius), withAlpha(tokens.accent, if tokens.dark { 3 } else { 2 }));
        }
        let col = if !on { withAlpha(tokens.textMuted, 5) } else if resp.hovered() { tokens.accent } else { tokens.textPrimary };
        let (c, hh) = (r.center(), (m.ctrlH * 0.22).clamp(3.5, 5.5));
        let hw = (hh * 0.85).clamp(3.0, 5.0);
        let s = if left { -1.0 } else { 1.0 };
        ui.painter().add(egui::Shape::convex_polygon(vec![pos2(c.x + s * hw, c.y), pos2(c.x - s * hw, c.y - hh), pos2(c.x - s * hw, c.y + hh)], col, Stroke::NONE));
        resp.clicked() && on
    };

    if tri(ui, leftRect, true, scrollX > 0.5, "l") { scrollX = (scrollX - stepPx).max(0.0); }
    let mut midUi = ui.new_child(egui::UiBuilder::new().max_rect(midRect).layout(Layout::left_to_right(Align::Center)));
    midUi.set_clip_rect(midRect);
    let out = ScrollArea::horizontal()
        .id_salt((&idSalt, "ffScrollArea"))
        .max_width(innerW)
        .max_height(m.ctrlH)
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .horizontal_scroll_offset(scrollX)
        .show(&mut midUi, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = m.gapX;
                ui.spacing_mut().interact_size.y = m.ctrlH;
                addButtons(ui, m);
            });
        });
    let cw = out.content_size.x.ceil();
    let maxScroll = (cw.max(innerW) - innerW).max(0.0);
    scrollX = out.state.clamped_offset().x.clamp(0.0, maxScroll);
    if tri(ui, rightRect, false, scrollX < prevMax - 0.5, "r") { scrollX = (scrollX + stepPx).min(maxScroll); }
    ui.ctx().data_mut(|d| d.insert_temp(stateId, (scrollX, maxScroll, cw)));
}

#[allow(clippy::too_many_arguments)]

pub fn dragGrip(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    dragOffset: &mut Vec2,
    tooltip: &str,
) -> egui::Response {
    let rowH = m.rowH;
    let (gripR, gripResp) = ui.allocate_exact_size(
        vec2((rowH * 0.42).round().max(8.0), rowH),
        Sense::click_and_drag(),
    );
    let gripCol = if gripResp.hovered() || gripResp.dragged() {
        tokens.accent
    } else {
        tokens.textMuted
    };
    let dy = (rowH * 0.16).round();
    for row in [-dy, 0.0, dy] {
        for col in [-2.0_f32, 2.0] {
            ui.painter().circle_filled(
                pos2(gripR.center().x + col, gripR.center().y + row),
                1.0,
                gripCol,
            );
        }
    }
    if gripResp.dragged() {
        *dragOffset += gripResp.drag_delta();
    }
    if gripResp.double_clicked() {
        *dragOffset = Vec2::ZERO;
    }
    let _ = tooltip;
    gripResp
}

pub fn collapsibleGroupHeader(
    ui: &mut Ui,
    tokens: Tokens,
    _m: UiMetrics,
    open: &mut bool,
    title: &str,
    count: usize,
) -> bool {
    let mut toggled = false;
    splitRow(
        ui,
        UiDensity::Inline,
        |ui, im| {
            let ic = if *open {
                SvgIcon::ChevronDown
            } else {
                SvgIcon::ChevronRight
            };
            let (icR, icResp) = ui.allocate_exact_size(vec2(im.iconS, im.ctrlH), Sense::click());
            paintSvg(
                ui.painter(),
                Rect::from_center_size(icR.center(), vec2(im.iconS * 0.85, im.iconS * 0.85)),
                ic,
                tokens.textMuted,
            );
            let lblResp = rowLabel(ui, tokens, im, title, tokens.textMuted, true, false, true);
            if icResp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() || lblResp.clicked() {
                *open = !*open;
                toggled = true;
            }
        },
        |ui, im| {
            chip(ui, tokens, im, &count.to_string(), ChipTone::Muted);
        },
    );
    toggled
}

#[allow(clippy::too_many_arguments)]

pub fn drawTreeGuides(
    ui: &mut Ui,
    tokens: Tokens,
    ancestorsContinue: &[bool],
    isLast: bool,
    rowH: f32,
    indentW: f32,
) {
    let cols = ancestorsContinue.len() + 1;
    let totalW = cols as f32 * indentW;
    let (rect, _) = ui.allocate_exact_size(vec2(totalW, rowH), Sense::hover());
    let stroke = Stroke::new(1.0, crate::theme::withAlpha(tokens.textMuted, 8));

    for (colIdx, &continues) in ancestorsContinue.iter().enumerate() {
        if continues {
            let x = (rect.left() + colIdx as f32 * indentW + indentW * 0.5).round() + 0.5;
            ui.painter()
                .line_segment([Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())], stroke);
        }
    }

    let ownCol = ancestorsContinue.len();
    let x = (rect.left() + ownCol as f32 * indentW + indentW * 0.5).round() + 0.5;
    let midY = rect.center().y.round() + 0.5;
    let botY = if isLast { midY } else { rect.bottom() };
    ui.painter()
        .line_segment([Pos2::new(x, rect.top()), Pos2::new(x, botY)], stroke);
    ui.painter()
        .line_segment([Pos2::new(x, midY), Pos2::new(rect.right() - 1.0, midY)], stroke);
}
