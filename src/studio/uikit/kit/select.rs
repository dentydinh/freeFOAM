use super::*;
use crate::fonts;
use crate::svgIcons::{SvgIcon, paintSvg};
use crate::theme::{Tokens, withAlpha};
use egui::{
    Color32, CornerRadius, PopupCloseBehavior, Rect, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::hash::Hash;


fn dropdownFitWidth(textW: f32, m: UiMetrics, maxW: f32) -> f32 {
    let raw = (textW + m.padX * 2.0 + m.caretW + m.x).ceil();
    let floorW = (m.ctrlH * 5.8).ceil().min(maxW.max((m.ctrlH * 2.8).ceil()));
    raw.max(floorW).min(maxW.max(floorW))
}

pub fn dropdown<H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    idSalt: H,
    selectedLabel: &str,
    widthMode: DropdownWidth,
    addItems: impl FnOnce(&mut Ui, UiMetrics),
) {
    let popupId = ui.make_persistent_id(idSalt);
    let galley = ui
        .painter()
        .layout_no_wrap(selectedLabel.to_string(), m.font(), tokens.textPrimary);
    let btnW = match widthMode {
        DropdownWidth::FitContent { maxW } => dropdownFitWidth(galley.size().x, m, maxW),
        DropdownWidth::Fill => ui.available_width().max(m.ctrlH * 3.0),
    };

    let (rect, resp) = ui.allocate_exact_size(vec2(btnW, m.ctrlH), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let isOpen = egui::Popup::is_id_open(ui.ctx(), popupId);
    let hov = resp.hovered();
    let fill = if isOpen {
        tokens.active
    } else if hov {
        tokens.hover
    } else {
        tokens.surfaceStep(13, 15)
    };
    let (strokeW, border) = if resp.has_focus() {
        (2.0, tokens.accent)
    } else if isOpen || hov {
        (1.0, tokens.accent)
    } else {
        (1.0, tokens.border)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(m.radius), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(m.radius),
        Stroke::new(strokeW, border),
        StrokeKind::Inside,
    );

    let textClip = Rect::from_min_max(
        pos2(rect.left() + m.padX, rect.top()),
        pos2((rect.right() - m.caretW - m.padX * 0.4).max(rect.left() + m.padX), rect.bottom()),
    );
    ui.painter().with_clip_rect(textClip).galley(
        pos2(rect.left() + m.padX, textCenterY(rect, galley.size().y)),
        galley,
        tokens.textPrimary,
    );
    paintCaretDown(
        ui.painter(),
        pos2(rect.right() - m.caretW * 0.55 - m.padX * 0.3, rect.center().y),
        (m.x * 2.0).clamp(6.5, 9.0),
        if isOpen || hov { tokens.accent } else { tokens.textMuted },
    );

    let popupMinW = btnW.max(m.ctrlH * 5.2);
    let fitWId = popupId.with("ffDdFitW");
    let prevFitW = ui
        .ctx()
        .data_mut(|d| d.get_temp::<f32>(fitWId))
        .unwrap_or(popupMinW)
        .max(popupMinW);
    let curMaxId = egui::Id::NULL.with("ffDdCurMaxW");
    let targetWId = egui::Id::NULL.with("ffDdTargetW");

    egui::Popup::from_toggle_button_response(&resp)
        .id(popupId)
        .gap(m.gapY)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .show(|ui| {
            let pm = UiMetrics::forUi(ui, UiDensity::Form);
            let maxAllowedW = (ui.ctx().content_rect().width() * 0.45).max(popupMinW);
            let menuW = prevFitW.min(maxAllowedW);
            ui.set_min_width(menuW);
            ui.set_max_width(menuW);
            ui.ctx().data_mut(|d| {
                d.insert_temp(curMaxId, popupMinW);
                d.insert_temp(targetWId, menuW);
            });
            let maxMenuH = (ui.ctx().content_rect().height() * 0.42).clamp(160.0, 340.0);
            ScrollArea::vertical()
                .max_height(maxMenuH)
                .auto_shrink([true, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = m.gapY * 0.5;
                    addItems(ui, pm);
                });
            let measuredW = ui
                .ctx()
                .data_mut(|d| {
                    d.remove_temp::<f32>(targetWId);
                    d.get_temp::<f32>(curMaxId)
                })
                .unwrap_or(popupMinW)
                .clamp(popupMinW, maxAllowedW);
            if (measuredW - prevFitW).abs() > 0.5 {
                ui.ctx().data_mut(|d| d.insert_temp(fitWId, measuredW));
                ui.ctx().request_repaint();
            }
        });
}

fn paintListItem(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    selected: bool,
    enabled: bool,
    label: &str,
    inDropdown: bool,
) -> bool {
    let resp = paintListRow(
        ui,
        tokens,
        m,
        MenuItem {
            enabled,
            ..MenuItem::new(label)
        },
        selected,
        inDropdown,
        false,
        false,
        false,
    );
    if enabled && resp.clicked() {
        if inDropdown {
            ui.close();
        }
        return true;
    }
    false
}

pub fn selectableRow(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    selected: bool,
    label: &str,
) -> bool {
    paintListItem(ui, tokens, m, selected, true, label, false)
}

pub fn dropdownItem(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    selected: bool,
    label: &str,
) -> bool {
    dropdownItemEnabled(ui, tokens, m, selected, true, label)
}

pub fn dropdownItemEnabled(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    selected: bool,
    enabled: bool,
    label: &str,
) -> bool {
    paintListItem(ui, tokens, m, selected, enabled, label, true)
}

#[allow(clippy::too_many_arguments)]
pub fn enumDropdown<T: Copy + PartialEq, H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    idSalt: H,
    current: T,
    items: &[T],
    labelFn: fn(T) -> &'static str,
    width: DropdownWidth,
) -> Option<T> {
    let mut picked = None;
    dropdown(ui, tokens, m, idSalt, labelFn(current), width, |ui, dm| {
        for &item in items {
            if dropdownItem(ui, tokens, dm, current == item, labelFn(item)) {
                picked = Some(item);
            }
        }
    });
    picked
}

pub fn strDropdown<'a, H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    idSalt: H,
    current: &str,
    items: &[&'a str],
    width: DropdownWidth,
) -> Option<&'a str> {
    let mut picked = None;
    dropdown(ui, tokens, m, idSalt, current, width, |ui, dm| {
        for &item in items {
            if dropdownItem(ui, tokens, dm, current == item, item) {
                picked = Some(item);
            }
        }
    });
    picked
}

pub fn transparentHudMenu<H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    idSalt: H,
    label: &str,
    addMenu: impl FnOnce(&mut Ui),
) {
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let popupId = ui.make_persistent_id(idSalt);
    let isOpen = egui::Popup::is_id_open(ui.ctx(), popupId);
    let fg = if isOpen { tokens.accent } else { tokens.textPrimary };
    let font = m.font();
    let galley = ui.painter().layout_no_wrap(label.to_string(), font.clone(), fg);
    let w = (galley.size().x + m.padX * 1.6).ceil();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, m.ctrlH), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    if isOpen || resp.hovered() {
        let a = alphaLevel(if isOpen { 2 } else { 1 });
        let hoverBg = if tokens.dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, a)
        } else {
            Color32::from_rgba_unmultiplied(15, 23, 42, a)
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(m.radius), hoverBg);
    }

    let tp = pos2(
        (rect.center().x - galley.size().x * 0.5).round(),
        textCenterY(rect, galley.size().y),
    );
    if tokens.dark {
        let shadowCol = Color32::from_rgba_unmultiplied(0, 0, 0, alphaLevel(11));
        let shadow = ui.painter().layout_no_wrap(label.to_string(), font, shadowCol);
        ui.painter().galley(tp + vec2(0.0, 1.0), shadow, shadowCol);
    }
    ui.painter().galley(tp, galley, fg);

    egui::Popup::from_toggle_button_response(&resp)
        .id(popupId)
        .gap(m.gapY)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(m.ctrlH * 5.0);
            ui.set_max_width(m.ctrlH * 7.2);
            addMenu(ui);
        });
}

pub fn selectOptionRow(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    title: &str,
    subtitle: &str,
    active: bool,
) -> bool {
    let itemH = (m.rowH * 1.95).round();
    let (itemRect, itemResp) = ui.allocate_exact_size(vec2(ui.available_width(), itemH), Sense::click());
    let itemResp = itemResp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = itemResp.hovered();
    let fill = if active {
        tokens.accentStep(2)
    } else if hovered {
        tokens.hover
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(itemRect, CornerRadius::same(m.radius), fill);
    }
    if active {
        ui.painter().rect_stroke(
            itemRect,
            CornerRadius::same(m.radius),
            Stroke::new(1.0, withAlpha(tokens.accent, 8)),
            StrokeKind::Inside,
        );
    }
    let innerRect = itemRect.shrink2(vec2(m.padX, m.gapY * 0.45));
    let titleCol = if active { tokens.accent } else { tokens.textPrimary };
    let titleGalley = ui.painter().layout_no_wrap(
        title.to_string(),
        fonts::boldId(m.fontSz),
        titleCol,
    );
    ui.painter().galley(pos2(innerRect.left(), innerRect.top()), titleGalley, titleCol);
    if active {
        let icSz = m.iconS;
        let icRect = Rect::from_center_size(
            pos2(innerRect.right() - icSz * 0.5, innerRect.top() + m.fontSz * 0.55),
            vec2(icSz, icSz),
        );
        paintSvg(ui.painter(), icRect, SvgIcon::CheckGeom, tokens.accent);
    }
    let subRect = Rect::from_min_max(
        pos2(innerRect.left(), innerRect.top() + m.fontSz * 1.15),
        innerRect.max,
    );
    let mut subJob = egui::text::LayoutJob::simple_singleline(
        subtitle.to_string(),
        m.font(),
        tokens.textMuted,
    );
    subJob.wrap = egui::text::TextWrapping::truncate_at_width(subRect.width());
    let subGalley = ui.painter().layout_job(subJob);
    ui.painter().galley(subRect.left_top(), subGalley, tokens.textMuted);
    itemResp.clicked()
}
