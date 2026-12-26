use super::*;
use crate::fonts;
use crate::svgIcons::{SvgIcon, paintSvg};
use crate::theme::{Tokens, withAlpha};
use egui::{
    Align, Color32, CornerRadius, FontId, Id, Layout, Margin, PopupCloseBehavior, Rect, RichText,
    Sense, Stroke, StrokeKind, Ui, pos2, vec2,
};
use std::hash::Hash;


pub fn guideButton<H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    idSalt: H,
    guideKey: &str,
) {
    let locale = crate::i18n::activeLocale(ui.ctx());
    let Some(entry) = crate::i18n::guide(&locale, guideKey) else {
        return;
    };
    let popupId = ui.make_persistent_id(idSalt);
    let auditKeyId = egui::Id::NULL.with("ffAuditOpenGuide");
    if let Some(targetKey) = ui.ctx().data(|d| d.get_temp::<String>(auditKeyId))
        && targetKey == guideKey
    {
        egui::Popup::open_id(ui.ctx(), popupId);
    }

    let isOpen = egui::Popup::is_id_open(ui.ctx(), popupId);
    let resp = iconBtn(ui, tokens, m, SvgIcon::HelpCircle, isOpen, Some(tokens.accent), "");

    egui::Popup::from_toggle_button_response(&resp)
        .id(popupId)
        .gap(m.gapY)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let pm = UiMetrics::forUi(ui, UiDensity::Form);
            let maxW = (ui.ctx().content_rect().width() * 0.30)
                .clamp(pm.ctrlH * 11.0, pm.ctrlH * 14.5);
            ui.set_min_width((pm.ctrlH * 10.0).min(maxW));
            ui.set_max_width(maxW);
            ui.spacing_mut().item_spacing.y = pm.gapY * 0.7;

            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = pm.gapX;
                rowLabel(ui, tokens, pm, &entry.title, tokens.textPrimary, true, false, false);
                if !entry.dictKey.is_empty() {
                    monoChip(ui, tokens, pm, &entry.dictKey);
                }
            });
            ui.separator();
            ui.add(
                egui::Label::new(
                    RichText::new(&entry.summary)
                        .font(pm.font())
                        .color(tokens.textPrimary),
                )
                .wrap(),
            );
            if !entry.hint.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(&entry.hint)
                            .font(pm.font())
                            .color(tokens.textMuted),
                    )
                    .wrap(),
                );
            }
        });
}

pub fn pillBtn(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    label: &str,
    icon: Option<SvgIcon>,
    accent: Option<Color32>,
    tip: &str,
) -> egui::Response {
    let fg = accent.unwrap_or(tokens.textPrimary);
    let font = if accent.is_some() {
        fonts::semiboldId(m.fontSz)
    } else {
        m.font()
    };
    paintBox(
        ui,
        m,
        BoxSpec {
            label,
            font,
            fg,
            icon: icon.map(|i| (i, m.iconS)),
            sense: Sense::click(),
            fixedW: None,
            padX: m.padX,
            gapX: m.gapX,
            radius: m.radius,
            tip,
        },
        |resp| {
            let hov = resp.hovered();
            let act = resp.is_pointer_button_down_on();
            if let Some(ac) = accent {
                let fill = withAlpha(ac, if act { 5 } else if hov { 3 } else { 2 });
                (fill, Stroke::new(1.0, ac), ac)
            } else {
                let fill = if act {
                    tokens.active
                } else if hov {
                    tokens.hover
                } else {
                    tokens.surfaceStep(13, 15)
                };
                let b = if hov { tokens.accent } else { tokens.border };
                (fill, Stroke::new(1.0, b), tokens.textPrimary)
            }
        },
    )
}

pub fn toggleChip(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    label: &str,
    active: bool,
    accent: Color32,
    tip: &str,
) -> egui::Response {
    let fg = if active { accent } else { tokens.textMuted };
    let font = if active {
        fonts::semiboldId(m.fontSz)
    } else {
        m.font()
    };
    paintBox(
        ui,
        m,
        BoxSpec {
            label,
            font,
            fg,
            icon: None,
            sense: Sense::click(),
            fixedW: None,
            padX: m.padX,
            gapX: m.gapX,
            radius: m.radius,
            tip,
        },
        |resp| {
            let hov = resp.hovered();
            let fill = if active {
                withAlpha(accent, if hov { 3 } else { 2 })
            } else if hov {
                tokens.hover
            } else {
                tokens.surfaceStep(12, 14)
            };
            let b = if active {
                accent
            } else if hov {
                tokens.border
            } else {
                tokens.borderSubtle
            };
            (fill, Stroke::new(1.0, b), fg)
        },
    )
}

pub fn toolTileBtn(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    icon: SvgIcon,
    active: bool,
    accent: Option<Color32>,
    title: &str,
    hint: &str,
) -> egui::Response {
    let ac = accent.unwrap_or(tokens.accent);
    let tileSide = m.tileSide;
    let (rect, resp) = ui.allocate_exact_size(vec2(tileSide, tileSide), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = resp.hovered();
    let down = resp.is_pointer_button_down_on();

    let fill = if active {
        withAlpha(ac, if hov { 4 } else { 3 })
    } else if down {
        tokens.active
    } else if hov {
        tokens.hover
    } else {
        tokens.surfaceStep(13, 15)
    };
    let (strokeW, border) = if active {
        (1.5, ac)
    } else if resp.has_focus() {
        (2.0, ac)
    } else if hov {
        (1.0, ac)
    } else {
        (1.0, tokens.borderSubtle)
    };

    ui.painter()
        .rect_filled(rect, CornerRadius::same(m.radius), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(m.radius),
        Stroke::new(strokeW, border),
        StrokeKind::Inside,
    );

    let iconCol = if active {
        ac
    } else if hov {
        tokens.textPrimary
    } else {
        tokens.textPrimary
    };
    let iconSide = m.tileIconS;
    let ir = Rect::from_center_size(rect.center(), vec2(iconSide, iconSide));
    paintSvg(ui.painter(), ir, icon, iconCol);

    paintDelayedTooltip(ui, tokens, m, &resp, title, hint);
    resp
}

pub fn railIconBtn(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    icon: SvgIcon,
    active: bool,
    accent: Option<Color32>,
    title: &str,
    hint: &str,
) -> egui::Response {
    toolTileBtn(ui, tokens, m, icon, active, accent, title, hint)
}

pub fn iconBtn(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    icon: SvgIcon,
    active: bool,
    accent: Option<Color32>,
    tip: &str,
) -> egui::Response {
    let ac = accent.unwrap_or(tokens.accent);
    let (rect, resp) = ui.allocate_exact_size(vec2(m.ctrlH, m.ctrlH), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = resp.hovered();
    if active || hov {
        let fill = if active { withAlpha(ac, 2) } else { tokens.hover };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(m.radius), fill);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(m.radius),
            Stroke::new(2.0, ac),
            StrokeKind::Inside,
        );
    }
    let col = if active {
        ac
    } else if hov {
        tokens.textPrimary
    } else {
        tokens.textMuted
    };
    let ir = Rect::from_center_size(rect.center(), vec2(m.iconS, m.iconS));
    paintSvg(ui.painter(), ir, icon, col);
    let _ = tip;
    resp
}

pub fn eyeToggle(ui: &mut Ui, tokens: Tokens, m: UiMetrics, visible: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(m.ctrlH, m.ctrlH), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = resp.hovered();
    if hov {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(m.radius), tokens.hover);
    }
    let col = if visible {
        if hov { tokens.accent } else { tokens.textPrimary }
    } else if hov {
        tokens.textPrimary
    } else {
        withAlpha(tokens.textMuted, 7)
    };
    let ic = if visible { SvgIcon::Eye } else { SvgIcon::EyeOff };
    let ir = Rect::from_center_size(rect.center(), vec2(m.iconS, m.iconS));
    paintSvg(ui.painter(), ir, ic, col);
    resp
}

pub fn statusTriggerPill(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    icon: SvgIcon,
    iconCol: Color32,
    label: &str,
    labelCol: Color32,
    labelMaxW: f32,
    countBadge: Option<&str>,
    trailingIcon: SvgIcon,
    active: bool,
) -> egui::Response {
    let pillH = m.ctrlH;
    let pillM = UiMetrics { rowH: pillH, ..m };
    let labelRawW = ui
        .painter()
        .layout_no_wrap(label.to_string(), pillM.font(), labelCol)
        .size()
        .x
        .ceil()
        .min(labelMaxW);
    let iconGap = m.gapX * 0.8;
    let countGap = if countBadge.is_some() { m.gapX * 0.7 } else { 0.0 };
    let badgeH = (pillH - 1.5 * m.x).max(3.5 * m.x);
    let badgePadX = 2.2 * m.x;
    let badgeGalley = countBadge.map(|text| {
        let badgeFg = if active { tokens.accent } else { tokens.textMuted };
        (
            badgeFg,
            ui.painter().layout_no_wrap(text.to_string(), pillM.font(), badgeFg),
        )
    });
    let countW = badgeGalley
        .as_ref()
        .map(|(_, g)| g.size().x.ceil() + badgePadX)
        .unwrap_or(0.0);
    let chvSz = (m.iconS * 0.85).round();
    let chvGap = m.gapX * 0.6;
    let pillW = (m.padX * 2.0 + m.iconS + iconGap + labelRawW + countGap + countW + chvGap + chvSz).ceil();
    let (pillRect, pillResp) = ui.allocate_exact_size(vec2(pillW, pillH), Sense::click());
    let hovered = pillResp.hovered() || ui.rect_contains_pointer(pillRect);
    let pillFill = if active {
        tokens.accentStep(2)
    } else if hovered {
        tokens.hover
    } else {
        tokens.surfaceStep(12, 14)
    };
    let pillBorder = if active || hovered {
        tokens.accent
    } else {
        tokens.borderSubtle
    };
    ui.painter().rect_filled(pillRect, CornerRadius::same(m.radius), pillFill);
    ui.painter().rect_stroke(
        pillRect,
        CornerRadius::same(m.radius),
        Stroke::new(1.0, pillBorder),
        StrokeKind::Inside,
    );
    let chvCol = if active { tokens.accent } else { tokens.textMuted };
    let mut innerUi = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(pillRect.shrink2(vec2(m.padX, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    innerUi.spacing_mut().item_spacing.x = 0.0;
    let (icR, _) = innerUi.allocate_exact_size(vec2(m.iconS, pillH), Sense::hover());
    paintSvg(
        innerUi.painter(),
        Rect::from_center_size(icR.center(), vec2(m.iconS, m.iconS)),
        icon,
        iconCol,
    );
    innerUi.add_space(iconGap);
    let lblResp = marqueeLabel(&mut innerUi, tokens, pillM, label, labelCol, false, labelMaxW, true);
    if let Some((badgeFg, g)) = badgeGalley {
        innerUi.add_space(countGap);
        let badgeW = g.size().x.ceil() + badgePadX;
        let (badgeSlot, _) = innerUi.allocate_exact_size(vec2(badgeW, pillH), Sense::hover());
        let badgeRect = Rect::from_center_size(badgeSlot.center(), vec2(badgeW, badgeH));
        let badgeFill = withAlpha(badgeFg, if active { 3 } else { 2 });
        innerUi
            .painter()
            .rect_filled(badgeRect, CornerRadius::same(m.radius.saturating_sub(1)), badgeFill);
        let gPos = pos2(
            badgeRect.center().x - g.size().x * 0.5,
            textCenterY(badgeRect, g.size().y),
        );
        innerUi.painter().galley(gPos, g, badgeFg);
    }
    innerUi.add_space(chvGap);
    let (chvR, _) = innerUi.allocate_exact_size(vec2(chvSz, pillH), Sense::hover());
    paintSvg(
        innerUi.painter(),
        Rect::from_center_size(chvR.center(), vec2(chvSz, chvSz)),
        trailingIcon,
        chvCol,
    );
    pillResp.union(lblResp).on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn radioCard(
    ui: &mut Ui,
    tokens: Tokens,
    selected: bool,
    icon: SvgIcon,
    title: &str,
    subtitle: &str,
) -> bool {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let bgIdx = ui.painter().add(egui::Shape::Noop);
    let inner = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .inner_margin(Margin::symmetric((m.x * 2.5) as i8, (m.x * 1.75) as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = m.x * 2.0;
                let icS = (m.iconS * 1.15).clamp(14.0, 20.0);
                let (r, _) = ui.allocate_exact_size(vec2(icS, icS), Sense::hover());
                paintSvg(
                    ui.painter(),
                    r,
                    icon,
                    if selected { tokens.accent } else { tokens.textMuted },
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(fonts::semibold(
                        title,
                        m.fontSz,
                        if selected { tokens.textPrimary } else { tokens.textMuted },
                    ));
                    ui.label(
                        RichText::new(subtitle)
                            .size(m.fontSz)
                            .color(tokens.textMuted),
                    );
                });
            });
        });
    let resp = inner
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = resp.hovered();
    let fill = if selected {
        tokens.accentStep(if hov { 3 } else { 2 })
    } else if hov {
        tokens.hover
    } else {
        tokens.cardBg
    };
    let (strokeW, border) = if resp.has_focus() {
        (2.0, tokens.accent)
    } else if selected || hov {
        (1.0, tokens.accent)
    } else {
        (1.0, tokens.borderSubtle)
    };
    ui.painter().set(
        bgIdx,
        egui::Shape::Rect(egui::epaint::RectShape::new(
            resp.rect,
            CornerRadius::same((m.x * 1.75) as u8),
            fill,
            Stroke::new(strokeW, border),
            StrokeKind::Inside,
        )),
    );
    resp.clicked()
}

pub fn patchListRow(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    selected: bool,
    swatch: Color32,
    name: &str,
    summary: &str,
) -> egui::Response {
    let availW = ui.available_width().max(m.ctrlH * 4.5);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(availW, m.ctrlH), Sense::click());
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let hov = resp.hovered();
    if selected || hov {
        let fill = if selected {
            tokens.accentStep(3)
        } else {
            tokens.hover
        };
        ui.painter()
            .rect_filled(rect, CornerRadius::same(m.radius), fill);
        if selected {
            ui.painter().rect_stroke(
                rect,
                CornerRadius::same(m.radius),
                Stroke::new(1.0, tokens.accentStep(8)),
                StrokeKind::Inside,
            );
        }
    }

    let dotR = (m.x * 0.88).clamp(3.2, 4.4);
    let dotCenter = pos2(rect.left() + m.padX + dotR, rect.center().y);
    ui.painter().circle_filled(dotCenter, dotR, swatch);

    let sumFont = m.font();
    let sumCol = if selected {
        tokens.textPrimary
    } else {
        tokens.textMuted
    };
    let sumGalley = ui
        .painter()
        .layout_no_wrap(summary.to_string(), sumFont, sumCol);
    let maxSumW = (availW * 0.44).max(m.x * 10.0);
    let sumW = sumGalley.size().x.min(maxSumW);
    let sumLeft = rect.right() - m.padX - sumW;
    let sumRect = Rect::from_min_max(
        pos2(sumLeft, rect.top()),
        pos2(rect.right() - m.padX, rect.bottom()),
    );
    ui.painter().with_clip_rect(sumRect).galley(
        pos2(sumLeft, textCenterY(rect, sumGalley.size().y)),
        sumGalley,
        sumCol,
    );

    let nameLeft = dotCenter.x + dotR + m.gapX * 1.1;
    let nameRight = (sumLeft - m.gapX * 1.2).max(nameLeft + m.x * 6.0);
    let nameRect = Rect::from_min_max(pos2(nameLeft, rect.top()), pos2(nameRight, rect.bottom()));
    let nameCol = if selected {
        tokens.accent
    } else {
        tokens.textPrimary
    };
    let nameFont = if selected {
        fonts::boldId(m.fontSz)
    } else {
        m.font()
    };
    let fullGalley = ui
        .painter()
        .layout_no_wrap(name.to_string(), nameFont.clone(), nameCol);
    let yOff = textCenterY(nameRect, fullGalley.size().y);
    let overflow = fullGalley.size().x - nameRect.width();
    if overflow <= 1.0 {
        ui.painter().galley(pos2(nameRect.left(), yOff), fullGalley, nameCol);
    } else {
        let stateId = ui
            .scope_id()
            .with(("ff_patch_marquee", rect.left().to_bits(), rect.top().to_bits(), name.len()));
        if hov {
            let now = ui.ctx().input(|i| i.time);
            let startT = ui.ctx().data_mut(|d| *d.get_temp_mut_or(stateId, now));
            let elapsed = (now - startT).max(0.0) as f32;
            let travel = overflow + m.x * 2.0;
            let speed = (m.x * 12.0).max(42.0);
            let moveDur = (travel / speed).max(0.4);
            let cycle = 0.35 + moveDur + 0.65 + moveDur * 0.6;
            let t = elapsed % cycle;
            let shift = if t < 0.35 {
                0.0
            } else if t < 0.35 + moveDur {
                ((t - 0.35) / moveDur) * travel
            } else if t < 1.0 + moveDur {
                travel
            } else {
                let back = (t - 1.0 - moveDur) / (moveDur * 0.6);
                (1.0 - back.clamp(0.0, 1.0)) * travel
            };
            ui.painter()
                .with_clip_rect(nameRect)
                .galley(pos2(nameRect.left() - shift, yOff), fullGalley, nameCol);
            ui.ctx().request_repaint();
        } else {
            ui.ctx().data_mut(|d| d.remove::<f64>(stateId));
            let ell = ui
                .painter()
                .layout_no_wrap("\u{2026}".to_string(), nameFont, nameCol);
            let clipW = (nameRect.width() - ell.size().x - 1.0).max(0.0);
            let clipR = Rect::from_min_size(nameRect.min, vec2(clipW, nameRect.height()));
            ui.painter()
                .with_clip_rect(clipR)
                .galley(pos2(nameRect.left(), yOff), fullGalley, nameCol);
            ui.painter()
                .galley(pos2(nameRect.right() - ell.size().x, yOff), ell, nameCol);
        }
    }
    resp
}


pub fn brandMenuBtn(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    menuOpen: bool,
) -> (Rect, egui::Response) {
    let brandGalley = ui
        .painter()
        .layout_no_wrap("freeFOAM".to_string(), fonts::boldId(m.fontSz), tokens.textPrimary);
    let badgeSide = (m.ctrlH - 1.5 * m.x).max(m.iconS + 1.0);
    let monoInk = if tokens.dark { tokens.appBar } else { Color32::WHITE };
    let monoGalley = ui.painter().layout_no_wrap(
        "fF".to_string(),
        fonts::boldId((m.fontSz - 1.0).max(9.0)),
        monoInk,
    );
    let chevSz = (m.iconS * 0.85).max(9.0);
    let pad = m.padX * 0.8;
    let w = (pad + badgeSide + m.gapX * 0.9 + brandGalley.size().x + m.gapX * 0.6 + chevSz + pad)
        .ceil();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, m.ctrlH), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if menuOpen {
        tokens.accentStep(2)
    } else if resp.hovered() {
        tokens.hover
    } else {
        tokens.surfaceStep(13, 15)
    };
    let border = if menuOpen || resp.hovered() {
        tokens.accent
    } else {
        tokens.borderSubtle
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(m.radius), fill);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(m.radius),
        Stroke::new(1.0, border),
        StrokeKind::Inside,
    );
    let badgeRect = Rect::from_min_size(
        pos2(rect.left() + pad, rect.center().y - badgeSide * 0.5),
        vec2(badgeSide, badgeSide),
    );
    if let Some(tex) = crate::kit::brand::brandLogoTexture(ui.ctx()) {
        ui.painter().image(
            tex.id(),
            badgeRect,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        ui.painter()
            .rect_filled(badgeRect, CornerRadius::same(m.radius.min(4)), tokens.accent);
        ui.painter().galley(
            pos2(
                badgeRect.center().x - monoGalley.size().x * 0.5,
                badgeRect.center().y - monoGalley.size().y * 0.5 - 0.5,
            ),
            monoGalley,
            monoInk,
        );
    }
    ui.painter().galley(
        pos2(
            badgeRect.right() + m.gapX * 0.9,
            textCenterY(rect, brandGalley.size().y),
        ),
        brandGalley,
        tokens.textPrimary,
    );
    let chevRect = Rect::from_center_size(
        pos2(rect.right() - pad - chevSz * 0.5, rect.center().y),
        vec2(chevSz, chevSz),
    );
    paintSvg(
        ui.painter(),
        chevRect,
        SvgIcon::ChevronDown,
        if menuOpen || resp.hovered() {
            tokens.accent
        } else {
            tokens.textMuted
        },
    );
    (rect, resp)
}

#[allow(clippy::too_many_arguments)]
pub fn titlebarCasePill(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    caseName: &str,
    solverLabel: &str,
    hasCase: bool,
    caseDirty: bool,
    caseBrowserOpen: bool,
    barRect: Rect,
    gapLeft: f32,
    gapRight: f32,
    menuOpen: bool,
) -> bool {
    let availGapW = gapRight - gapLeft;
    if availGapW < m.ctrlH * 4.5 {
        return false;
    }
    let displayCase = if caseName.is_empty() { "No Case" } else { caseName };
    let caseFg = if hasCase { tokens.textPrimary } else { tokens.textMuted };
    let caseTextW = ui
        .painter()
        .layout_no_wrap(displayCase.to_string(), m.font(), caseFg)
        .size()
        .x
        .ceil();
    let solverGalley = (hasCase && !solverLabel.is_empty()).then(|| {
        ui.painter().layout_no_wrap(
            format!(" · {solverLabel}"),
            FontId::monospace(m.fontSz),
            tokens.textMuted,
        )
    });
    let solverW = solverGalley.as_ref().map_or(0.0, |g| g.size().x.ceil());
    let pillM = UiMetrics { rowH: m.ctrlH, ..m };
    let folderGap = m.gapX * 0.8;
    let dirtyGap = if caseDirty { m.gapX * 0.6 } else { 0.0 };
    let dirtyW = if caseDirty {
        dirtyGap + pillM.x * 2.2
    } else {
        0.0
    };
    let chromeW = m.padX * 2.0 + m.iconS + folderGap + dirtyW + 2.0;
    let maxPillW = availGapW.min(barRect.width() * 0.44);
    let includeSolver = solverGalley.is_some() && (chromeW + caseTextW + solverW) <= maxPillW;
    let usedSolverW = if includeSolver { solverW } else { 0.0 };
    let caseMaxW = (maxPillW - chromeW - usedSolverW).max(m.x * 6.0);
    let pillW = (chromeW + caseTextW.min(caseMaxW) + usedSolverW)
        .min(maxPillW)
        .ceil();
    let halfW = pillW * 0.5;
    let centerX = if pillW <= availGapW {
        barRect.center().x.clamp(gapLeft + halfW, gapRight - halfW)
    } else {
        (gapLeft + gapRight) * 0.5
    };
    let pillRect = Rect::from_center_size(pos2(centerX.round(), barRect.center().y), vec2(pillW, m.ctrlH));
    let pillHov = !menuOpen && ui.rect_contains_pointer(pillRect);
    let pillFill = if caseBrowserOpen {
        tokens.accentStep(2)
    } else if pillHov {
        tokens.hover
    } else {
        tokens.surfaceStep(12, 14)
    };
    let pillBorder = if caseBrowserOpen || pillHov {
        tokens.accent
    } else {
        tokens.borderSubtle
    };
    ui.painter()
        .rect_filled(pillRect, CornerRadius::same(m.radius), pillFill);
    ui.painter().rect_stroke(
        pillRect,
        CornerRadius::same(m.radius),
        Stroke::new(1.0, pillBorder),
        StrokeKind::Inside,
    );

    let mut innerUi = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(pillRect.shrink2(vec2(m.padX, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    innerUi.spacing_mut().item_spacing.x = 0.0;
    let (icRect, _) = innerUi.allocate_exact_size(vec2(m.iconS, m.ctrlH), Sense::hover());
    let icCol = if caseBrowserOpen {
        tokens.accent
    } else if hasCase {
        tokens.textMuted
    } else {
        withAlpha(tokens.textMuted, 9)
    };
    paintSvg(
        innerUi.painter(),
        Rect::from_center_size(icRect.center(), vec2(m.iconS, m.iconS)),
        SvgIcon::FolderOpen,
        icCol,
    );
    innerUi.add_space(folderGap);
    let lblClicked = marqueeLabel(&mut innerUi, tokens, pillM, displayCase, caseFg, false, caseMaxW, true).clicked();
    if caseDirty {
        innerUi.add_space(dirtyGap);
        colorDot(&mut innerUi, pillM, tokens.warn, false);
    }
    if includeSolver && let Some(sg) = solverGalley {
        let (sr, _) = innerUi.allocate_exact_size(vec2(sg.size().x, m.ctrlH), Sense::hover());
        innerUi
            .painter()
            .galley(pos2(sr.left(), textCenterY(sr, sg.size().y)), sg, tokens.textMuted);
    }
    let pillResp = ui
        .interact(pillRect, Id::unique("ff_titlebar_case_pill"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    pillResp.clicked() || lblClicked
}

