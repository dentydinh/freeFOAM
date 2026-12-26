use super::*;
use crate::svgIcons::SvgIcon;
use crate::theme::{Tokens, withAlpha};
use egui::{
    Color32, CornerRadius, Margin, Rect, RichText, Sense, Stroke, Ui,
    pos2, vec2,
};


pub fn rowLabel(
    ui: &mut Ui,
    _tokens: Tokens,
    m: UiMetrics,
    text: &str,
    color: Color32,
    semibold: bool,
    strike: bool,
    clickable: bool,
) -> egui::Response {
    let font = if semibold {
        fonts::semiboldId(m.fontSz)
    } else {
        m.font()
    };
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
    let sense = if clickable { Sense::click() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(galley.size().x, m.ctrlH), sense);
    if clickable {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let tp = pos2(rect.left(), textCenterY(rect, galley.size().y));
    ui.painter().galley(tp, galley, color);
    if strike {
        let y = rect.center().y.round();
        ui.painter()
            .line_segment([pos2(rect.left(), y), pos2(rect.right(), y)], Stroke::new(1.0, color));
    }
    resp
}

pub fn chip(ui: &mut Ui, tokens: Tokens, m: UiMetrics, text: &str, tone: ChipTone) -> egui::Response {
    let (fg, bg, border) = match tone {
        ChipTone::Muted => (tokens.textMuted, tokens.surfaceStep(12, 14), tokens.border),
        ChipTone::Accent => (tokens.accent, tokens.accentStep(2), tokens.accentStep(9)),
        ChipTone::Ok => (tokens.ok, withAlpha(tokens.ok, 2), withAlpha(tokens.ok, 9)),
        ChipTone::Warn => (tokens.warn, withAlpha(tokens.warn, 2), withAlpha(tokens.warn, 9)),
        ChipTone::Err => (tokens.err, withAlpha(tokens.err, 2), withAlpha(tokens.err, 9)),
        ChipTone::Custom(c) => (c, withAlpha(c, 2), withAlpha(c, 9)),
    };
    paintBox(
        ui,
        m,
        BoxSpec {
            label: text,
            font: m.font(),
            fg,
            icon: None,
            sense: Sense::hover(),
            fixedW: None,
            padX: m.padX,
            gapX: m.gapX,
            radius: m.radius,
            tip: "",
        },
        |_| (bg, Stroke::new(1.0, border), fg),
    )
}

pub fn monoChip(ui: &mut Ui, tokens: Tokens, m: UiMetrics, text: &str) -> egui::Response {
    let bg = tokens.surfaceStep(12, 14);
    paintBox(
        ui,
        m,
        BoxSpec {
            label: text,
            font: m.font(),
            fg: tokens.textMuted,
            icon: None,
            sense: Sense::hover(),
            fixedW: None,
            padX: m.padX,
            gapX: m.gapX,
            radius: m.radius,
            tip: "",
        },
        |_| (bg, Stroke::new(1.0, tokens.borderSubtle), tokens.textMuted),
    )
}

pub fn statusBanner(
    ui: &mut Ui,
    tokens: Tokens,
    kind: BannerKind,
    title: &str,
    detail: Option<&str>,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let col = match kind {
        BannerKind::Ok => tokens.ok,
        BannerKind::Warn => tokens.warn,
        BannerKind::Err => tokens.err,
        BannerKind::Info => tokens.accent,
    };
    let fill = withAlpha(col, if tokens.dark { 2 } else { 1 });
    let stroke = withAlpha(col, 7);

    let frameResp = egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(CornerRadius::same(m.radius))
        .inner_margin(Margin {
            left: (m.x * 3.0) as i8,
            right: (m.x * 2.5) as i8,
            top: (m.x * 1.75) as i8,
            bottom: (m.x * 1.75) as i8,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = m.x * 0.5;
                ui.label(fonts::semibold(title, m.fontSz, col));
                if let Some(d) = detail {
                    ui.label(RichText::new(d).size(m.fontSz).color(tokens.textMuted));
                }
            });
        })
        .response;

    let r = frameResp.rect;
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(r.left() + 1.0, r.top() + m.x), pos2(r.left() + m.x, r.bottom() - m.x)),
        CornerRadius::same(2),
        col,
    );
}

pub fn statusBadge(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    iconOpt: Option<SvgIcon>,
    dotCol: Color32,
    text: &str,
    accentStyle: bool,
    tooltip: &str,
) -> egui::Response {
    let x = m.x;
    let resp = if accentStyle {
        let ctrlH = m.ctrlH;
        egui::Frame::new()
            .fill(tokens.accentStep(2))
            .stroke(Stroke::new(1.0, tokens.accent))
            .corner_radius(CornerRadius::same(m.radius))
            .inner_margin(Margin::symmetric((1.5 * x).round() as i8, 0))
            .show(ui, |ui| {
                ui.set_min_height(ctrlH);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = x;
                    if let Some(ico) = iconOpt {
                        let _ = paintSquareIcon(
                            ui,
                            m.iconS,
                            ctrlH,
                            m.iconS,
                            ico,
                            m.radius,
                            tokens.accent,
                            Color32::TRANSPARENT,
                            Sense::hover(),
                            "",
                        );
                    }
                    let (dr, _) = ui.allocate_exact_size(vec2(1.5 * x, ctrlH), Sense::hover());
                    ui.painter().circle_filled(dr.center(), (x * 0.65).clamp(2.4, 3.2), dotCol);
                    rowLabel(ui, tokens, m, text, tokens.textPrimary, false, false, false);
                });
            })
            .response
    } else {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = x;
            let (r, _) = ui.allocate_exact_size(vec2(2.0 * x, m.ctrlH), Sense::hover());
            ui.painter().circle_filled(r.center(), (x * 0.75).clamp(2.6, 3.5), dotCol);
            rowLabel(ui, tokens, m, text, dotCol, true, false, false);
        })
        .response
    };
    let _ = tooltip;
    resp
}

pub fn spinner(ui: &mut Ui, _tokens: Tokens, m: UiMetrics, color: Color32) {
    let side = m.iconS.max(10.0);
    let (rect, _) = ui.allocate_exact_size(vec2(side, m.ctrlH), Sense::hover());
    let center = rect.center();
    let radius = (side * 0.42).max(4.0);
    let strokeW = (side * 0.14).clamp(1.4, 2.4);
    ui.painter()
        .circle_stroke(center, radius, Stroke::new(strokeW, withAlpha(color, 3)));
    let time = ui.input(|i| i.time) as f32;
    let startAngle = time * 5.2;
    let sweep = std::f32::consts::TAU * 0.68;
    const SEGS: usize = 16;
    let mut pts = Vec::with_capacity(SEGS + 1);
    for i in 0..=SEGS {
        let a = startAngle + sweep * (i as f32 / SEGS as f32);
        pts.push(pos2(center.x + radius * a.cos(), center.y + radius * a.sin()));
    }
    ui.painter()
        .add(egui::Shape::line(pts, Stroke::new(strokeW, color)));
    ui.ctx().request_repaint();
}

pub fn marqueeLabel(
    ui: &mut Ui,
    _tokens: Tokens,
    m: UiMetrics,
    text: &str,
    color: Color32,
    bold: bool,
    maxW: f32,
    clickable: bool,
) -> egui::Response {
    let fontId = if bold { fonts::boldId(m.fontSz) } else { m.font() };
    let fullGalley = ui.painter().layout_no_wrap(text.to_string(), fontId.clone(), color);
    let availW = maxW.max(m.x * 6.0);
    let slotW = fullGalley.size().x.min(availW);
    let sense = if clickable { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(slotW, m.rowH), sense);
    let overflow = fullGalley.size().x - rect.width();
    let yOff = (rect.height() - fullGalley.size().y) * 0.5;
    if overflow <= 1.0 {
        ui.painter().galley(pos2(rect.left(), rect.top() + yOff), fullGalley, color);
        return resp;
    }
    let hovered = resp.hovered() || ui.rect_contains_pointer(rect);
    let stateId = ui.scope_id().with(("ff_marquee", rect.left().to_bits(), rect.top().to_bits(), text.len()));
    if hovered {
        let now = ui.ctx().input(|i| i.time);
        let startT = ui.ctx().data_mut(|d| *d.get_temp_mut_or(stateId, now));
        let elapsed = (now - startT).max(0.0) as f32;
        let travel = overflow + m.x * 2.0;
        let speed = (m.x * 12.0).max(42.0);
        let pauseStart = 0.35f32;
        let pauseEnd = 0.65f32;
        let moveDur = (travel / speed).max(0.4);
        let cycle = pauseStart + moveDur + pauseEnd + moveDur * 0.6;
        let t = elapsed % cycle;
        let shift = if t < pauseStart {
            0.0
        } else if t < pauseStart + moveDur {
            ((t - pauseStart) / moveDur) * travel
        } else if t < pauseStart + moveDur + pauseEnd {
            travel
        } else {
            let back = (t - pauseStart - moveDur - pauseEnd) / (moveDur * 0.6);
            (1.0 - back.clamp(0.0, 1.0)) * travel
        };
        let clipped = ui.painter().with_clip_rect(rect);
        clipped.galley(pos2(rect.left() - shift, rect.top() + yOff), fullGalley, color);
        ui.ctx().request_repaint();
    } else {
        ui.ctx().data_mut(|d| d.remove::<f64>(stateId));
        let ellGalley = ui.painter().layout_no_wrap("\u{2026}".to_string(), fontId.clone(), color);
        let clipW = (rect.width() - ellGalley.size().x - 1.0).max(0.0);
        let textClip = Rect::from_min_size(rect.min, vec2(clipW, rect.height()));
        ui.painter()
            .with_clip_rect(textClip)
            .galley(pos2(rect.left(), rect.top() + yOff), fullGalley, color);
        ui.painter().galley(
            pos2(rect.right() - ellGalley.size().x, rect.top() + yOff),
            ellGalley,
            color,
        );
    }
    resp
}

pub fn colorDot(ui: &mut Ui, m: UiMetrics, color: Color32, clickable: bool) -> egui::Response {
    let sense = if clickable { Sense::click() } else { Sense::hover() };
    let (rect, mut resp) = ui.allocate_exact_size(vec2(m.x * 2.2, m.rowH), sense);
    if clickable {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let rad = (m.x * 0.92).clamp(3.2, 4.8);
    ui.painter().circle_filled(rect.center(), rad, color);
    resp
}
