use super::*;
use crate::dialogShell::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::svgIcons::{SvgIcon, paintSvg};
use crate::theme::{Tokens, withAlpha};
use egui::{
    Color32, CornerRadius, Key, Margin, PopupCloseBehavior,
    Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::hash::Hash;


pub fn anchorPopover<H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    m: UiMetrics,
    trigger: &egui::Response,
    idSalt: H,
    alignAbove: bool,
    minW: f32,
    forceOpen: bool,
    addContents: impl FnOnce(&mut Ui, UiMetrics),
) -> bool {
    let popupId = ui.make_persistent_id(idSalt);
    if forceOpen {
        egui::Popup::open_id(ui.ctx(), popupId);
    }
    let mut pop = egui::Popup::from_toggle_button_response(trigger)
        .id(popupId)
        .gap(m.gapY)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    if alignAbove {
        pop = pop.align(egui::RectAlign::TOP);
    }
    pop.show(|ui| {
        let pm = UiMetrics::forUi(ui, UiDensity::Form);
        ui.set_min_width(minW);
        ui.set_max_width(minW);
        ui.spacing_mut().item_spacing.y = pm.gapY * 0.65;
        addContents(ui, pm);
    });
    egui::Popup::is_id_open(ui.ctx(), popupId)
}

#[inline]
pub fn clampPopupRect(desired: Pos2, size: Vec2, screen: Rect, pad: f32) -> Pos2 {
    let minX = screen.left() + pad;
    let minY = screen.top() + pad;
    let maxX = (screen.right() - size.x - pad).max(minX);
    let maxY = (screen.bottom() - size.y - pad).max(minY);
    pos2(desired.x.clamp(minX, maxX), desired.y.clamp(minY, maxY))
}

pub struct MenuItem<'a> {
    pub label: &'a str,
    pub icon: Option<SvgIcon>,
    pub shortcut: &'a str,
    pub checked: Option<bool>,
    pub swatch: Option<Color32>,
    pub enabled: bool,
    pub danger: bool,
}

impl<'a> MenuItem<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            label,
            icon: None,
            shortcut: "",
            checked: None,
            swatch: None,
            enabled: true,
            danger: false,
        }
    }
}

pub(super) fn paintListRow(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    item: MenuItem<'_>,
    selected: bool,
    autoWidth: bool,
    hasGutter: bool,
    hasChevron: bool,
    subOpen: bool,
) -> egui::Response {
    let fg = if !item.enabled {
        withAlpha(tokens.textMuted, 9)
    } else if item.danger {
        tokens.err
    } else if selected {
        tokens.accent
    } else {
        tokens.textPrimary
    };
    let font = if selected && item.enabled {
        fonts::semiboldId(m.fontSz)
    } else {
        m.font()
    };
    let galley = ui.painter().layout_no_wrap(item.label.to_string(), font, fg);
    let gutterW = if hasGutter { m.iconS + m.gapX } else { 0.0 };
    let scGalley = if !item.shortcut.is_empty() {
        let scCol = if item.enabled {
            tokens.textMuted
        } else {
            withAlpha(tokens.textMuted, 8)
        };
        Some(ui.painter().layout_no_wrap(item.shortcut.to_string(), m.font(), scCol))
    } else {
        None
    };
    let trailingW = if hasChevron {
        m.iconS + m.gapX * 1.5
    } else if let Some(ref sc) = scGalley {
        sc.size().x + m.gapX * 2.5
    } else {
        0.0
    };
    let itemW = m.padX * 2.2 + gutterW + galley.size().x + trailingW;
    let targetW = if autoWidth {
        let curMaxId = egui::Id::NULL.with("ffDdCurMaxW");
        let targetWId = egui::Id::NULL.with("ffDdTargetW");
        ui.ctx().data_mut(|d| {
            let cur = d.get_temp::<f32>(curMaxId).unwrap_or(0.0);
            if itemW > cur {
                d.insert_temp(curMaxId, itemW);
            }
            d.get_temp::<f32>(targetWId)
                .unwrap_or_else(|| itemW.max(ui.available_width()))
        })
    } else {
        ui.available_width().max(itemW)
    };
    let sense = if item.enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(itemW.max(targetW), m.ctrlH), sense);
    let resp = if item.enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    };
    let hov = item.enabled && (resp.hovered() || subOpen);
    if item.enabled && (selected || hov) {
        let (fill, stroke) = if item.danger && hov {
            (withAlpha(tokens.err, 2), Stroke::new(1.0, withAlpha(tokens.err, 8)))
        } else if selected {
            (tokens.accentStep(3), Stroke::NONE)
        } else if hasGutter {
            (tokens.hover, Stroke::new(1.0, tokens.borderSubtle))
        } else {
            (tokens.hover, Stroke::NONE)
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(m.radius), fill);
        if stroke != Stroke::NONE {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(m.radius),
                stroke,
                StrokeKind::Inside,
            );
        }
    }
    let gutterCenter = pos2(rect.left() + m.padX + m.iconS * 0.5, rect.center().y);
    if item.checked == Some(true) {
        let s = m.iconS * 0.42;
        let checkCol = if item.enabled {
            tokens.accent
        } else {
            withAlpha(tokens.textMuted, 9)
        };
        ui.painter().line_segment(
            [
                pos2(gutterCenter.x - s * 0.9, gutterCenter.y + s * 0.05),
                pos2(gutterCenter.x - s * 0.15, gutterCenter.y + s * 0.8),
            ],
            Stroke::new(1.75, checkCol),
        );
        ui.painter().line_segment(
            [
                pos2(gutterCenter.x - s * 0.15, gutterCenter.y + s * 0.8),
                pos2(gutterCenter.x + s * 1.0, gutterCenter.y - s * 0.75),
            ],
            Stroke::new(1.75, checkCol),
        );
    } else if let Some(sw) = item.swatch {
        let r = (m.iconS * 0.36).max(3.5);
        ui.painter().circle_filled(gutterCenter, r, sw);
        ui.painter()
            .circle_stroke(gutterCenter, r, Stroke::new(1.0, tokens.border));
    } else if let Some(ic) = item.icon {
        let icCol = if !item.enabled {
            withAlpha(tokens.textMuted, 9)
        } else if item.danger {
            tokens.err
        } else if hov {
            tokens.textPrimary
        } else {
            tokens.textMuted
        };
        paintSvg(
            ui.painter(),
            Rect::from_center_size(gutterCenter, vec2(m.iconS, m.iconS)),
            ic,
            icCol,
        );
    }
    ui.painter().galley(
        pos2(rect.left() + m.padX + gutterW, textCenterY(rect, galley.size().y)),
        galley,
        fg,
    );
    if hasChevron {
        let chSz = (m.iconS * 0.86).max(9.0);
        let chRect = Rect::from_center_size(
            pos2(rect.right() - m.padX - chSz * 0.4, rect.center().y),
            vec2(chSz, chSz),
        );
        paintSvg(
            ui.painter(),
            chRect,
            SvgIcon::ChevronRight,
            if hov { tokens.textPrimary } else { tokens.textMuted },
        );
    } else if let Some(sc) = scGalley {
        let scCol = if item.enabled {
            tokens.textMuted
        } else {
            withAlpha(tokens.textMuted, 8)
        };
        ui.painter().galley(
            pos2(rect.right() - m.padX - sc.size().x, textCenterY(rect, sc.size().y)),
            sc,
            scCol,
        );
    }
    resp
}

fn runMenuAutoWidth(
    ui: &mut Ui,
    scopeId: egui::Id,
    tokens: Tokens,
    minW: f32,
    add: impl FnOnce(&mut Ui, UiMetrics),
) {
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let fitWId = scopeId.with("ffCtxFitW");
    let maxAllowedW = (ui.ctx().content_rect().width() * 0.36).max(minW);
    let prevFitW = ui
        .ctx()
        .data_mut(|d| d.get_temp::<f32>(fitWId))
        .unwrap_or(minW)
        .clamp(minW, maxAllowedW);
    let curMaxId = egui::Id::NULL.with("ffDdCurMaxW");
    let targetWId = egui::Id::NULL.with("ffDdTargetW");
    let (savedCur, savedTarget) = ui.ctx().data_mut(|d| {
        let prev = (d.get_temp::<f32>(curMaxId), d.get_temp::<f32>(targetWId));
        d.insert_temp(curMaxId, minW);
        d.insert_temp(targetWId, prevFitW);
        prev
    });
    ui.set_min_width(prevFitW);
    ui.set_max_width(prevFitW);
    ui.spacing_mut().item_spacing.y = (m.gapY * 0.5).max(1.0);
    ui.visuals_mut().widgets.noninteractive.bg_stroke = Stroke::new(1.0, tokens.borderSubtle);
    add(ui, m);
    let measuredW = ui
        .ctx()
        .data_mut(|d| {
            let w = d.get_temp::<f32>(curMaxId).unwrap_or(minW);
            match savedCur {
                Some(v) => {
                    d.insert_temp(curMaxId, v);
                }
                None => {
                    d.remove_temp::<f32>(curMaxId);
                }
            }
            match savedTarget {
                Some(v) => {
                    d.insert_temp(targetWId, v);
                }
                None => {
                    d.remove_temp::<f32>(targetWId);
                }
            }
            w
        })
        .clamp(minW, maxAllowedW);
    if (measuredW - prevFitW).abs() > 0.5 {
        ui.ctx().data_mut(|d| d.insert_temp(fitWId, measuredW));
        ui.ctx().request_repaint();
    }
}

pub fn contextMenu(
    resp: &egui::Response,
    tokens: Tokens,
    add: impl FnOnce(&mut Ui, UiMetrics),
) {
    let m = UiMetrics::forCtx(&resp.ctx, UiDensity::Inline);
    let pad = (m.x * 1.5).round() as i8;
    let auditPos = resp.ctx.data(|d| {
        d.get_temp::<Pos2>(resp.id.with("ffAuditCtxPos")).or_else(|| {
            let vpId = d.get_temp::<egui::Id>(egui::Id::NULL.with("ffViewportRespId"));
            if vpId == Some(resp.id) {
                d.get_temp::<Pos2>(egui::Id::NULL.with("ffAuditViewportCtxPos"))
            } else {
                None
            }
        })
    });
    let mut popup = egui::Popup::context_menu(resp).frame(tokens.floatingWindowFrame(pad));
    if let Some(pos) = auditPos {
        popup = popup.open(true).at_position(pos);
    }
    popup.show(|ui| {
        runMenuAutoWidth(ui, resp.id, tokens, (m.ctrlH * 8.5).round(), add);
    });
}

pub fn menuItem(ui: &mut Ui, tokens: Tokens, m: UiMetrics, item: MenuItem<'_>) -> bool {
    let enabled = item.enabled;
    let resp = paintListRow(ui, tokens, m, item, false, true, true, false, false);
    if enabled && resp.clicked() {
        ui.close();
        return true;
    }
    false
}

pub fn contextSubMenu(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    icon: Option<SvgIcon>,
    label: &str,
    add: impl FnOnce(&mut Ui, UiMetrics),
) {
    let rowId = ui.next_auto_id();
    let subId = egui::containers::menu::SubMenu::id_from_widget_id(rowId);
    let auditMatch = ui.ctx().data(|d| {
        d.get_temp::<String>(egui::Id::NULL.with("ffAuditOpenSubMenu"))
            .is_some_and(|s| s == label)
    });
    if auditMatch {
        egui::containers::menu::MenuState::from_ui(ui, |state, _| {
            state.open_item = Some(subId);
        });
    }
    let isOpen = egui::containers::menu::MenuState::from_ui(ui, |state, _| {
        state.open_item == Some(subId)
    });
    let resp = paintListRow(
        ui,
        tokens,
        m,
        MenuItem {
            icon,
            ..MenuItem::new(label)
        },
        false,
        true,
        true,
        true,
        isOpen,
    );
    let actualSubId = egui::containers::menu::SubMenu::id_from_widget_id(resp.id);
    if auditMatch && actualSubId != subId {
        egui::containers::menu::MenuState::from_ui(ui, |state, _| {
            state.open_item = Some(actualSubId);
        });
    }
    let pad = (m.x * 1.5).round() as i8;
    let cfg = egui::containers::menu::MenuConfig::new().style(move |style: &mut egui::Style| {
        style.spacing.menu_margin = Margin::same(pad);
        style.visuals.window_fill = tokens.panelBg;
        style.visuals.window_stroke = Stroke::new(1.0, tokens.border);
        style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, tokens.borderSubtle);
    });
    egui::containers::menu::SubMenu::new()
        .config(cfg)
        .show(ui, &resp, |ui| {
            runMenuAutoWidth(ui, actualSubId, tokens, (m.ctrlH * 7.5).round(), add);
        });
}

pub struct ToolWindowSpec<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub icon: SvgIcon,
    pub widthFrac: f32,
    pub minW: f32,
    pub maxW: f32,
    pub maxHFrac: f32,
    pub anchorRight: bool,
    pub rightReserve: f32,
    pub defaultPos: Option<egui::Pos2>,
    pub forceFront: bool,
    pub resizable: bool,
}

pub fn toolWindow<R>(
    ctx: &egui::Context,
    tokens: Tokens,
    open: &mut bool,
    spec: &ToolWindowSpec<'_>,
    addBody: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    if !*open {
        return None;
    }

    let screen = ctx.content_rect();
    let m = UiMetrics::forCtx(ctx, UiDensity::Form);
    let pad = (screen.width().min(screen.height()) * 0.025).clamp(m.x * 2.5, m.x * 6.0);
    let effMaxW = (screen.width() - pad * 2.0).max(m.ctrlH * 11.0);
    let effW = (screen.width() * spec.widthFrac)
        .clamp(spec.minW, spec.maxW)
        .min(effMaxW);
    let minH = m.ctrlH * 9.0;
    let effMaxH = (screen.height() * spec.maxHFrac)
        .clamp(minH, (screen.height() - pad * 3.0).max(minH));

    let mut cfg = crate::dialogShell::DialogShellConfig::floating(spec.id, spec.title, spec.icon);
    cfg.width = effW;
    cfg.maxBodyHeight = effMaxH;
    cfg.allowPopout = false;
    cfg.showFooter = false;
    cfg.anchorRight = spec.anchorRight;
    cfg.rightReserve = spec.rightReserve;
    cfg.defaultPos = spec.defaultPos;
    cfg.forceFront = spec.forceFront;
    cfg.resizable = spec.resizable;

    let mut out = None;
    let outcome = crate::dialogShell::DialogShell::show(ctx, tokens, &cfg, |ui| {
        out = Some(addBody(ui));
    });
    if matches!(
        outcome,
        crate::dialogShell::DialogOutcome::Closed | crate::dialogShell::DialogOutcome::Cancel
    ) {
        *open = false;
    }
    out
}

#[allow(clippy::too_many_arguments)]
pub fn confirmModal(
    ctx: &egui::Context,
    tokens: Tokens,
    id: &str,
    title: &str,
    icon: SvgIcon,
    message: &str,
    detail: Option<&str>,
    confirmLabel: &str,
    danger: bool,
) -> DialogOutcome {
    let mut cfg = DialogShellConfig::modal(id, title, icon);
    cfg.width = (ctx.content_rect().width() * 0.30).clamp(360.0, 460.0);
    cfg.maxBodyHeight = 240.0;
    cfg.primaryLabel = confirmLabel;
    DialogShell::show(ctx, tokens, &cfg, |ui| {
        statusBanner(
            ui,
            tokens,
            if danger { BannerKind::Err } else { BannerKind::Warn },
            message,
            detail,
        );
    })
}

#[allow(clippy::too_many_arguments)]
pub fn promptModal(
    ctx: &egui::Context,
    tokens: Tokens,
    id: &str,
    title: &str,
    icon: SvgIcon,
    subtitle: Option<&str>,
    fieldLabel: &str,
    value: &mut String,
    hint: &str,
    confirmLabel: &str,
) -> DialogOutcome {
    let mut cfg = DialogShellConfig::modal(id, title, icon);
    cfg.subtitle = subtitle;
    cfg.width = (ctx.content_rect().width() * 0.30).clamp(360.0, 460.0);
    cfg.maxBodyHeight = 220.0;
    cfg.primaryLabel = confirmLabel;
    cfg.primaryDisabled = value.trim().is_empty();

    let mut enterSubmit = false;
    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);
        rowLabel(ui, tokens, m, fieldLabel, tokens.textMuted, false, false, false);
        ui.add_space(m.gapY);
        let resp = textInput(ui, tokens, m, value, ui.available_width(), hint);
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !value.trim().is_empty()
        {
            enterSubmit = true;
        }
    });
    if enterSubmit {
        DialogOutcome::Apply
    } else {
        outcome
    }
}

pub fn floatingPanel(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    width: f32,
    heightOpt: Option<f32>,
    alpha: u8,
    add: impl FnOnce(&mut Ui),
) {
    let ux = m.x;
    let padX = (2.0 * ux).round() as i8;
    let padY = (1.0 * ux).round() as i8;
    egui::Frame::new()
        .fill(withAlpha(tokens.panelBg, alpha))
        .stroke(Stroke::new(1.0, tokens.border))
        .corner_radius(CornerRadius::same((1.5 * ux).round() as u8))
        .inner_margin(Margin::symmetric(padX, padY))
        .show(ui, |ui| {
            ui.set_width((width - (padX as f32) * 2.0).max(40.0));
            if let Some(h) = heightOpt {
                ui.set_height((h - (padY as f32) * 2.0).max(20.0));
            }
            add(ui);
        });
}

pub fn hoverPill(ctx: &egui::Context, tokens: Tokens, anchorRect: Rect, text: &str) {
    if text.is_empty() {
        return;
    }
    let m = UiMetrics::forCtx(ctx, UiDensity::Inline);
    let padX = (m.x * 2.0).round();
    let padY = (m.x * 1.1).round();
    let galley = ctx.fonts_mut(|f| {
        f.layout_no_wrap(text.to_string(), m.font(), tokens.textPrimary)
    });
    let boxSize = vec2(galley.size().x + padX * 2.0, galley.size().y + padY * 2.0);
    let desired = pos2(
        (anchorRect.center().x - boxSize.x * 0.5).round(),
        (anchorRect.top() - boxSize.y - m.x * 1.5).round(),
    );
    let screen = ctx.content_rect();
    let pos = clampPopupRect(desired, boxSize, screen, m.x);
    egui::Area::new(egui::Id::unique("ff_uikit_hover_pill"))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(pos)
        .default_width(boxSize.x)
        .show(ctx, |ui| {
            ui.set_min_width(boxSize.x);
            egui::Frame::new()
                .fill(withAlpha(tokens.panelBg, 15))
                .stroke(Stroke::new(1.0, tokens.border))
                .corner_radius(CornerRadius::same(m.radius))
                .inner_margin(Margin::symmetric(padX as i8, padY as i8))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(text).font(m.font()).color(tokens.textPrimary),
                        )
                        .extend(),
                    );
                });
        });
}
