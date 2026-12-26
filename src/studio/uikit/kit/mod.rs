pub mod brand;
pub mod button;
pub mod feedback;
pub mod input;
pub mod layout;
pub mod overlay;
pub mod select;

pub use brand::*;
pub use button::*;
pub use feedback::*;
pub use input::*;
pub use layout::*;
pub use overlay::*;
pub use select::*;

use crate::fonts;
use crate::svgIcons::{SvgIcon, paintSvg};
use crate::theme::{Tokens, alphaLevel, withAlpha};
use egui::{
    Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, TextStyle, Ui, pos2, vec2,
};

pub const UI_DENSITY_COMPACT: f32 = 5.0;
pub const UI_DENSITY_STANDARD: f32 = 5.5;
pub const UI_DENSITY_COMFORTABLE: f32 = 6.0;

pub fn setUiDensityK(ctx: &egui::Context, k: f32) {
    let clamped = k.clamp(UI_DENSITY_COMPACT, UI_DENSITY_COMFORTABLE);
    ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("ffUiDensityK"), clamped));
}

fn activeUiDensityK(ctx: &egui::Context) -> f32 {
    ctx.data(|d| d.get_temp::<f32>(egui::Id::NULL.with("ffUiDensityK")))
        .unwrap_or(UI_DENSITY_STANDARD)
        .clamp(UI_DENSITY_COMPACT, UI_DENSITY_COMFORTABLE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiDensity {
    Inline,
    Form,
}

#[derive(Debug, Clone, Copy)]
pub struct UiMetrics {
    pub x: f32,
    pub fontSz: f32,
    pub ctrlH: f32,
    pub rowH: f32,
    pub padX: f32,
    pub padY: f32,
    pub gapX: f32,
    pub gapY: f32,
    pub radius: u8,
    pub iconS: f32,
    pub caretW: f32,
    pub tileSide: f32,
    pub tileIconS: f32,
    pub tileGap: f32,
    pub clusterSepH: f32,
    pub railW: f32,
}

pub fn uiUnit(bodyH: f32) -> f32 {
    (bodyH / 4.0).clamp(2.5, 6.0)
}

impl UiMetrics {
    fn fromBodyHWithK(bodyH: f32, ctrlK: f32) -> Self {
        let x = uiUnit(bodyH);
        let k = ctrlK.clamp(UI_DENSITY_COMPACT, UI_DENSITY_COMFORTABLE);
        let fontSz = (x * 3.25).round().clamp(10.0, 15.0);
        let ctrlH = (x * k).round().max(19.0);
        let gapX = (x * (k * 0.24)).round().max(4.0);
        let gapY = (x * (k * 0.16)).round().max(3.0);
        let iconS = (x * 3.15).round().max(11.0);
        let tileSide = (ctrlH * 1.8).round();
        let tileIconS = (tileSide * 0.52).round().max(iconS);
        Self {
            x,
            fontSz,
            ctrlH,
            rowH: (x * (k + 0.5)).round().max(ctrlH + 2.0),
            padX: (x * (k * 0.32)).round().max(5.0),
            padY: ((ctrlH - fontSz * 1.32) * 0.5).floor().max(1.0),
            gapX,
            gapY,
            radius: (x * 1.25).round().clamp(3.0, 8.0) as u8,
            iconS,
            caretW: (x * 2.85).round().max(10.0),
            tileSide,
            tileIconS,
            tileGap: gapX,
            clusterSepH: gapY * 2.0,
            railW: tileSide,
        }
    }

    pub fn fromBodyH(bodyH: f32, _density: UiDensity) -> Self {
        Self::fromBodyHWithK(bodyH, UI_DENSITY_STANDARD)
    }

    pub fn forCtx(ctx: &egui::Context, _density: UiDensity) -> Self {
        let bodyH = ctx
            .global_style()
            .text_styles
            .get(&TextStyle::Body)
            .map(|f| f.size * 1.333)
            .unwrap_or(17.33);
        Self::fromBodyHWithK(bodyH, activeUiDensityK(ctx))
    }

    pub fn forUi(ui: &Ui, _density: UiDensity) -> Self {
        Self::fromBodyHWithK(
            ui.text_style_height(&TextStyle::Body),
            activeUiDensityK(ui.ctx()),
        )
    }

    pub fn font(self) -> FontId {
        FontId::proportional(self.fontSz)
    }

}

#[derive(Debug, Clone, Copy)]
pub enum DropdownWidth {
    FitContent { maxW: f32 },
    Fill,
}

#[derive(Debug, Clone, Copy)]
pub enum ChipTone {
    Muted,
    Accent,
    Ok,
    Warn,
    Err,
    Custom(Color32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerKind {
    Ok,
    Warn,
    Err,
    Info,
}

pub enum SectionHeaderControl<'a> {
    None,
    Badge(&'a str, ChipTone),
    Toggle(&'a mut bool),
}

#[inline]
pub fn textCenterY(rect: Rect, galleyH: f32) -> f32 {
    (rect.center().y - galleyH * 0.5 - 1.0).round()
}

pub(super) struct BoxSpec<'a> {
    label: &'a str,
    font: FontId,
    fg: Color32,
    icon: Option<(SvgIcon, f32)>,
    sense: Sense,
    fixedW: Option<f32>,
    padX: f32,
    gapX: f32,
    radius: u8,
    tip: &'a str,
}

pub(super) fn paintBox(
    ui: &mut Ui,
    m: UiMetrics,
    spec: BoxSpec<'_>,
    styleFn: impl FnOnce(&egui::Response) -> (Color32, Stroke, Color32),
) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(spec.label.to_string(), spec.font, spec.fg);
    let (icSz, icGap) = match spec.icon {
        Some((_, sz)) if !spec.label.is_empty() => (sz, spec.gapX),
        Some((_, sz)) => (sz, 0.0),
        None => (0.0, 0.0),
    };
    let contentW = icSz + icGap + galley.size().x;
    let w = spec
        .fixedW
        .unwrap_or_else(|| (contentW + spec.padX * 2.0).ceil().max(m.ctrlH));
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, m.ctrlH), spec.sense);
    if spec.sense.interactive() {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let (fill, stroke, icCol) = styleFn(&resp);
    if fill != Color32::TRANSPARENT {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(spec.radius), fill);
    }
    let effStroke = if resp.has_focus() {
        Stroke::new(2.0, icCol)
    } else {
        stroke
    };
    if effStroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, CornerRadius::same(spec.radius), effStroke, StrokeKind::Inside);
    }
    let mut x = (rect.center().x - contentW * 0.5).round();
    if let Some((ic, sz)) = spec.icon {
        let ir = Rect::from_center_size(pos2(x + sz * 0.5, rect.center().y), vec2(sz, sz));
        paintSvg(ui.painter(), ir, ic, icCol);
        x += sz + icGap;
    }
    if !spec.label.is_empty() {
        ui.painter().galley(
            pos2(x, textCenterY(rect, galley.size().y)),
            galley,
            spec.fg,
        );
    }
    let _ = spec.tip;
    resp
}

pub(super) fn applyInputVisuals(ui: &mut Ui, tokens: Tokens, m: UiMetrics, bg: Color32, transparent: bool) {
    ui.style_mut().text_styles.insert(TextStyle::Button, m.font());
    ui.style_mut().text_styles.insert(TextStyle::Body, m.font());
    let lineH = ui.text_style_height(&TextStyle::Button);
    let py = ((m.ctrlH - lineH) * 0.5).floor().max(1.0);
    ui.spacing_mut().interact_size.y = m.ctrlH;
    ui.spacing_mut().button_padding = vec2(if transparent { m.padX * 0.55 } else { m.padX }, py);
    let (inFill, hovFill, actFill, inStroke, actStroke) = if transparent {
        (
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            Color32::TRANSPARENT,
            Stroke::NONE,
            Stroke::NONE,
        )
    } else {
        (
            bg,
            tokens.hover,
            tokens.active,
            Stroke::new(1.0, tokens.border),
            Stroke::new(1.0, tokens.accent),
        )
    };
    if transparent {
        ui.visuals_mut().extreme_bg_color = Color32::TRANSPARENT;
        ui.spacing_mut().item_spacing.x = 2.0;
    }
    let w = &mut ui.visuals_mut().widgets;
    for (ws, fill, stroke) in [
        (&mut w.inactive, inFill, inStroke),
        (&mut w.hovered, hovFill, actStroke),
        (&mut w.active, actFill, actStroke),
    ] {
        ws.bg_fill = fill;
        ws.weak_bg_fill = fill;
        ws.bg_stroke = stroke;
        ws.corner_radius = CornerRadius::same(m.radius);
        ws.expansion = 0.0;
    }
}

pub(super) fn paintSquareIcon(
    ui: &mut Ui,
    side: f32,
    h: f32,
    iconS: f32,
    icon: SvgIcon,
    radius: u8,
    fg: Color32,
    fill: Color32,
    sense: Sense,
    tip: &str,
) -> (Rect, egui::Response) {
    let (rect, resp) = ui.allocate_exact_size(vec2(side, h), sense);
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, CornerRadius::same(radius), fill);
    }
    let ir = Rect::from_center_size(rect.center(), vec2(iconS, iconS));
    paintSvg(ui.painter(), ir, icon, fg);
    let _ = tip;
    (rect, resp)
}

pub(super) fn paintDelayedTooltip(
    ui: &Ui,
    tokens: Tokens,
    m: UiMetrics,
    resp: &egui::Response,
    title: &str,
    hint: &str,
) {
    if title.is_empty() {
        return;
    }
    let rect = resp.rect;
    let hov = resp.hovered();
    let down = resp.is_pointer_button_down_on();
    let hoverKey = egui::Id::NULL.with(("ffTileHoverT0", resp.id));
    let now = ui.ctx().input(|i| i.time);
    if hov && !down {
        let t0 = ui.ctx().data_mut(|d| {
            if let Some(prev) = d.get_temp::<f64>(hoverKey) {
                prev
            } else {
                d.insert_temp(hoverKey, now);
                now
            }
        });
        let elapsed = now - t0;
        if elapsed >= 0.50 {
            let screen = ui.ctx().content_rect();
            let estW = (m.ctrlH * 9.5).clamp(180.0, 260.0);
            let estH = if hint.is_empty() { m.ctrlH * 1.4 } else { m.ctrlH * 2.6 };
            let desired = if rect.right() + estW + 16.0 <= screen.right() {
                pos2(rect.right() + m.gapX * 2.0, rect.top())
            } else {
                pos2(rect.left() - estW - m.gapX * 2.0, rect.top())
            };
            let tipPos = clampPopupRect(desired, vec2(estW, estH), screen, m.gapX);
            egui::Area::new(egui::Id::unique(("ffTileTooltip", resp.id)))
                .order(egui::Order::Tooltip)
                .interactable(false)
                .fixed_pos(tipPos)
                .show(ui.ctx(), |tui| {
                    let tm = UiMetrics::forUi(tui, UiDensity::Inline);
                    egui::Frame::new()
                        .fill(withAlpha(tokens.panelBg, 15))
                        .stroke(Stroke::new(1.0, tokens.border))
                        .corner_radius(CornerRadius::same(tm.radius))
                        .inner_margin(Margin::symmetric((tm.padX * 1.1) as i8, (tm.gapY * 1.4) as i8))
                        .show(tui, |ui| {
                            ui.set_max_width(estW);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(fonts::semibold(title, tm.fontSz, tokens.textPrimary));
                            if !hint.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(hint)
                                            .font(tm.font())
                                            .color(tokens.textMuted),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                });
        } else {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
    } else {
        ui.ctx().data_mut(|d| {
            d.remove_temp::<f64>(hoverKey);
        });
    }
}

#[allow(clippy::too_many_arguments)]

pub(super) fn paintCaretDown(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let hw = size * 0.44;
    let hh = size * 0.26;
    painter.add(egui::Shape::convex_polygon(
        vec![
            pos2(center.x - hw, center.y - hh),
            pos2(center.x + hw, center.y - hh),
            pos2(center.x, center.y + hh),
        ],
        color,
        Stroke::NONE,
    ));
}

pub fn withUnconfiguredPlaceholder<R>(ui: &mut Ui, blank: bool, add: impl FnOnce(&mut Ui) -> R) -> R {
    let key = egui::Id::NULL.with("ffNumBlank");
    let prev = ui.ctx().data(|d| d.get_temp::<bool>(key).unwrap_or(false));
    ui.ctx().data_mut(|d| d.insert_temp(key, blank));
    let out = add(ui);
    ui.ctx().data_mut(|d| d.insert_temp(key, prev));
    out
}
