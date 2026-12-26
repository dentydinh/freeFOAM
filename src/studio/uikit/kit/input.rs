use super::*;
use crate::svgIcons::{SvgIcon, paintSvg};
use crate::theme::{Tokens, alphaLevel, withAlpha};
use egui::{
    Align, Color32, CornerRadius, Layout, Margin, PopupCloseBehavior, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, pos2, vec2,
};
use freeFOAMProtocol::ColorPaletteRegistry;
use std::hash::Hash;


fn formatNumericDisplay<T: egui::emath::Numeric>(val: T, maxDecimals: Option<usize>) -> String {
    if T::INTEGRAL {
        return format!("{}", val.to_f64().round() as i64);
    }
    let v = val.to_f64();
    if !v.is_finite() {
        return "0".into();
    }
    let abs = v.abs();
    if abs > 0.0 && (abs < 1e-4 || abs >= 1e7) {
        return format!("{v:.3e}");
    }
    let prec = maxDecimals.unwrap_or(4).min(6);
    let mut s = format!("{v:.prec$}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

#[allow(clippy::too_many_arguments)]
fn renderDrag<T: egui::emath::Numeric>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    val: &mut T,
    _speed: f64,
    range: std::ops::RangeInclusive<T>,
    prefix: &str,
    suffix: &str,
    maxDecimals: Option<usize>,
    tip: &str,
) -> bool {
    let editId = ui.next_auto_id().with("numTypedV1");
    let lastValId = editId.with("lastVal");
    let curValF64 = val.to_f64();
    let prevValF64 = ui.ctx().data(|d| d.get_temp::<f64>(lastValId));
    let externallyChanged = prevValF64.is_some_and(|pv| (pv - curValF64).abs() > 1e-12);
    let formatted = formatNumericDisplay(*val, maxDecimals);
    let isFocused = ui.ctx().memory(|mem| mem.has_focus(editId));
    let isBlank = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(egui::Id::NULL.with("ffNumBlank")).unwrap_or(false));
    let mut buf = if isFocused && !externallyChanged {
        ui.ctx()
            .data(|d| d.get_temp::<String>(editId))
            .unwrap_or_else(|| if isBlank { String::new() } else { formatted.clone() })
    } else if isBlank {
        String::new()
    } else {
        formatted.clone()
    };

    let tag = prefix.trim();
    let sfx = suffix.trim();
    let isPlaceholderTag = matches!(
        tag,
        "x" | "y" | "z" | "-x" | "-y" | "-z" | "+x" | "+y" | "+z" | "min x" | "min y" | "min z" | "max x" | "max y" | "max z" | "nx" | "ny" | "nz" | "gx" | "gy" | "gz" | "Min" | "Max" | "Δh" | "max" | "bnd" | "min" | "h" | "t" | "r" | "h1" | "r0" | "r1" | "In" | "Out"
    );
    let extPrefix = if isPlaceholderTag { "" } else { tag };
    let placeholderText = if isPlaceholderTag {
        tag
    } else if isBlank {
        if !tag.is_empty() { tag } else { "—" }
    } else {
        ""
    };

    let measureStr = if buf.is_empty() { placeholderText } else { buf.as_str() };
    let textW = ui
        .painter()
        .layout_no_wrap(measureStr.to_string(), m.font(), tokens.textPrimary)
        .size()
        .x;
    let edgePad = (m.padX * 0.75).max(5.0);
    let boxW = (textW + edgePad * 2.0 + m.padX * 0.5).clamp((m.ctrlH * 2.8).round(), m.ctrlH * 5.2);
    let lo = range.start().to_f64();
    let hi = range.end().to_f64();

    let commitVal = |raw: &str, target: &mut T, clampNow: bool| -> bool {
        let Ok(parsed) = raw.trim().parse::<f64>() else {
            return false;
        };
        if !parsed.is_finite() {
            return false;
        }
        if !clampNow && (parsed < lo || parsed > hi) {
            return false;
        }
        let clamped = parsed.clamp(lo, hi);
        let sanitized = if T::INTEGRAL || clamped == 0.0 {
            if clamped == 0.0 { 0.0 } else { clamped }
        } else {
            format!("{clamped:.8e}").parse::<f64>().unwrap_or(clamped)
        };
        let nextVal = T::from_f64(sanitized);
        if isBlank || (nextVal.to_f64() - target.to_f64()).abs() > 1e-12 {
            *target = nextVal;
            true
        } else {
            false
        }
    };

    let mut drawInner = |ui: &mut Ui, isRtl: bool| -> bool {
        ui.spacing_mut().item_spacing.x = 0.0;
        let lblCol = tokens.textMuted;
        let pfxGalley = (!extPrefix.is_empty())
            .then(|| ui.painter().layout_no_wrap(extPrefix.to_string(), m.font(), lblCol));
        let sfxGalley = (!sfx.is_empty())
            .then(|| ui.painter().layout_no_wrap(sfx.to_string(), m.font(), lblCol));
        let extGap = (m.gapX * 1.1).max(5.0);
        let pfxExtW = pfxGalley.as_ref().map(|g| g.size().x + extGap).unwrap_or(0.0);
        let sfxExtW = sfxGalley.as_ref().map(|g| g.size().x + extGap).unwrap_or(0.0);

        let (pfxRect, resp, sfxRect) = if isRtl {
            let sr = (sfxExtW > 0.0).then(|| ui.allocate_exact_size(vec2(sfxExtW, m.ctrlH), Sense::hover()).0);
            let (_, r) = paintInputBox(ui, tokens, m, boxW, editId, &mut buf, placeholderText, false);
            let pr = (pfxExtW > 0.0).then(|| ui.allocate_exact_size(vec2(pfxExtW, m.ctrlH), Sense::hover()).0);
            (pr, r, sr)
        } else {
            let pr = (pfxExtW > 0.0).then(|| ui.allocate_exact_size(vec2(pfxExtW, m.ctrlH), Sense::hover()).0);
            let (_, r) = paintInputBox(ui, tokens, m, boxW, editId, &mut buf, placeholderText, false);
            let sr = (sfxExtW > 0.0).then(|| ui.allocate_exact_size(vec2(sfxExtW, m.ctrlH), Sense::hover()).0);
            (pr, r, sr)
        };

        if let (Some(g), Some(pr)) = (pfxGalley, pfxRect) {
            ui.painter().galley(
                pos2(pr.left(), textCenterY(pr, g.size().y)),
                g,
                lblCol,
            );
        }
        if let (Some(g), Some(sr)) = (sfxGalley, sfxRect) {
            ui.painter().galley(
                pos2(sr.left() + extGap, textCenterY(sr, g.size().y)),
                g,
                lblCol,
            );
        }
        let focused = resp.has_focus();
        let mut changed = false;
        let escPressed = focused && ui.input(|i| i.key_pressed(egui::Key::Escape));
        let enterPressed = focused && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if escPressed {
            ui.ctx().data_mut(|d| d.remove::<String>(editId));
            resp.surrender_focus();
        } else {
            if resp.changed() {
                if commitVal(&buf, val, false) {
                    changed = true;
                }
                ui.ctx().data_mut(|d| d.insert_temp(editId, buf.clone()));
            } else if focused {
                ui.ctx().data_mut(|d| d.insert_temp(editId, buf.clone()));
            }
            if enterPressed || resp.lost_focus() {
                if commitVal(&buf, val, true) {
                    changed = true;
                }
                ui.ctx().data_mut(|d| d.remove::<String>(editId));
            }
        }
        ui.ctx().data_mut(|d| d.insert_temp(lastValId, val.to_f64()));
        let _ = tip;
        changed
    };

    if ui.layout().is_horizontal() {
        let isRtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
        ui.scope(|ui| drawInner(ui, isRtl)).inner
    } else {
        ui.horizontal(|ui| drawInner(ui, false)).inner
    }
}

#[allow(clippy::too_many_arguments)]
pub fn dragF64(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    val: &mut f64,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    prefix: &str,
    unit: &str,
    maxDecimals: usize,
    tip: &str,
) -> bool {
    let sfx = if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    };
    renderDrag(ui, tokens, m, val, speed, range, prefix, &sfx, Some(maxDecimals), tip)
}

#[allow(clippy::too_many_arguments)]
pub fn dragUsize(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    val: &mut usize,
    range: std::ops::RangeInclusive<usize>,
    prefix: &str,
    suffix: &str,
    tip: &str,
) -> bool {
    renderDrag(ui, tokens, m, val, 0.15, range, prefix, suffix, None, tip)
}

#[allow(clippy::too_many_arguments)]
pub fn vectorInput<T: egui::emath::Numeric>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    vals: &mut [T],
    labels: &[&str],
    speed: f64,
    range: std::ops::RangeInclusive<T>,
    unit: &str,
    maxDecimals: Option<usize>,
    tips: &[&str],
) -> bool {
    let mut changed = false;
    let lastIdx = vals.len().saturating_sub(1);
    let unitSfx = if unit.is_empty() {
        String::new()
    } else {
        format!(" {unit}")
    };
    for (i, v) in vals.iter_mut().enumerate() {
        let lbl = labels.get(i).copied().unwrap_or("");
        let tip = tips.get(i).copied().unwrap_or("");
        let sfx = if i == lastIdx { unitSfx.as_str() } else { "" };
        changed |= renderDrag(ui, tokens, m, v, speed, range.clone(), lbl, sfx, maxDecimals, tip);
    }
    changed
}

#[allow(clippy::too_many_arguments)]
pub fn vec3Input(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    v: &mut [f64; 3],
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
    unit: &str,
    maxDecimals: usize,
) -> bool {
    vectorInput(
        ui,
        tokens,
        m,
        v,
        &["x", "y", "z"],
        speed,
        range,
        unit,
        Some(maxDecimals),
        &["X component", "Y component", "Z component"],
    )
}

pub fn ivec3Input(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    vals: &mut [u32; 3],
    range: std::ops::RangeInclusive<usize>,
    labels: [&str; 3],
) -> bool {
    let lo = *range.start() as u32;
    let hi = (*range.end()).min(u32::MAX as usize) as u32;
    vectorInput(ui, tokens, m, vals, &labels, 0.15, lo..=hi, "", None, &[])
}

#[allow(clippy::too_many_arguments)]
fn paintInputBox(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    boxW: f32,
    editId: egui::Id,
    buf: &mut String,
    placeholder: &str,
    password: bool,
) -> (Rect, egui::Response) {
    let bg = tokens.surfaceStep(13, 15);
    let hintCol = withAlpha(tokens.textMuted, 10);
    let edgePad = (m.padX * 0.75).max(5.0);
    let bgIdx = ui.painter().add(egui::Shape::Noop);
    let (boxRect, _) = ui.allocate_exact_size(vec2(boxW, m.ctrlH), Sense::hover());
    let innerRect = Rect::from_min_max(
        pos2(boxRect.left() + edgePad, boxRect.top()),
        pos2(boxRect.right() - edgePad, boxRect.bottom()),
    );
    let innerW = (boxW - edgePad * 2.0).max(m.ctrlH);
    let mut childUi = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(innerRect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    let resp = (|ui: &mut Ui| {
        applyInputVisuals(ui, tokens, m, bg, true);
        ui.spacing_mut().interact_size.y = 0.0;
        let mut te = egui::TextEdit::singleline(buf)
            .id(editId)
            .font(m.font())
            .frame(egui::Frame::NONE)
            .margin(Margin::ZERO)
            .desired_width(innerW)
            .min_size(vec2(innerW, 0.0))
            .password(password)
            .align(egui::Align2::LEFT_CENTER);
        if !placeholder.is_empty() {
            te = te.hint_text(
                RichText::new(placeholder)
                    .font(m.font())
                    .color(hintCol),
            );
        }
        ui.add(te)
    })(&mut childUi);

    let focused = resp.has_focus();
    let hovered = resp.hovered() || ui.rect_contains_pointer(boxRect);
    let fill = if focused {
        tokens.active
    } else if hovered {
        tokens.hover
    } else {
        bg
    };
    let (strokeW, strokeCol) = if focused {
        (2.0, tokens.accent)
    } else if hovered {
        (1.0, tokens.accent)
    } else {
        (1.0, tokens.border)
    };
    ui.painter().set(
        bgIdx,
        egui::Shape::Rect(egui::epaint::RectShape::new(
            boxRect,
            CornerRadius::same(m.radius),
            fill,
            Stroke::new(strokeW, strokeCol),
            StrokeKind::Inside,
        )),
    );
    (boxRect, resp)
}

fn renderTextInput(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    value: &mut String,
    width: f32,
    hint: &str,
    password: bool,
) -> egui::Response {
    let editId = ui.next_auto_id().with("txtBoxV1");
    let effW = width
        .min(ui.available_width().max(m.ctrlH * 2.8))
        .max(m.ctrlH * 2.8);
    paintInputBox(ui, tokens, m, effW, editId, value, hint, password).1
}

pub fn textInput(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    value: &mut String,
    width: f32,
    hint: &str,
) -> egui::Response {
    renderTextInput(ui, tokens, m, value, width, hint, false)
}

pub fn passwordInput(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    value: &mut String,
    width: f32,
    hint: &str,
) -> egui::Response {
    renderTextInput(ui, tokens, m, value, width, hint, true)
}

pub fn colorSwatchPicker<H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    idSalt: H,
    color: &mut [u8; 4],
    palettes: &ColorPaletteRegistry,
    tip: &str,
) -> bool {
    let popupId = ui.make_persistent_id(("ffSwatchPicker", &idSalt));
    let palStateId = ui.make_persistent_id("ffActiveColorPaletteId");
    let swSide = (m.ctrlH * 0.62).round().clamp(11.0, 16.0);
    let (hitRect, resp) = ui.allocate_exact_size(vec2(swSide + 2.0, m.ctrlH), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let swRect = Rect::from_center_size(hitRect.center(), vec2(swSide, swSide));
    let curCol = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 255);

    ui.painter().rect_filled(swRect, CornerRadius::same(m.radius.min(3)), curCol);
    let borderCol = if resp.hovered() || egui::Popup::is_id_open(ui.ctx(), popupId) {
        tokens.accent
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, alphaLevel(if tokens.dark { 5 } else { 7 }))
    };
    ui.painter().rect_stroke(
        swRect,
        CornerRadius::same(m.radius.min(3)),
        Stroke::new(1.0, borderCol),
        StrokeKind::Inside,
    );
    let _ = tip;

    let mut changed = false;
    egui::Popup::from_toggle_button_response(&resp)
        .id(popupId)
        .gap(m.gapY)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            let pm = UiMetrics::forUi(ui, UiDensity::Form);
            let popupW = (pm.ctrlH * 9.8).clamp(220.0, 290.0);
            ui.set_width(popupW);

            let mut activePalId = ui
                .ctx()
                .data_mut(|d| d.get_temp::<String>(palStateId))
                .unwrap_or_else(|| {
                    palettes
                        .defaultPalette()
                        .map(|p| p.id.clone())
                        .unwrap_or_else(|| "cfdBoundary".to_string())
                });
            let activePalLabel = palettes
                .palette(&activePalId)
                .map(|p| p.label.clone())
                .unwrap_or_else(|| "Palette".to_string());

            row(ui, UiDensity::Inline, |ui, im| {
                rowLabel(ui, tokens, im, "Palette", tokens.textMuted, true, false, false);
                dropdown(
                    ui,
                    tokens,
                    im,
                    ("ffPaletteSelect", &idSalt),
                    &activePalLabel,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for pal in palettes.palettes() {
                            if dropdownItem(ui, tokens, dm, pal.id == activePalId, &pal.label) {
                                activePalId = pal.id.clone();
                                ui.ctx()
                                    .data_mut(|d| d.insert_temp(palStateId, activePalId.clone()));
                            }
                        }
                    },
                );
            });

            ui.add_space(pm.gapY * 1.5);

            if let Some(pal) = palettes
                .palette(&activePalId)
                .or_else(|| palettes.defaultPalette())
            {
                let cols = 6usize;
                let gap = pm.x * 1.25;
                let cell = ((popupW - gap * (cols as f32 - 1.0)) / cols as f32)
                    .floor()
                    .clamp(22.0, 34.0);
                for chunk in pal.swatches.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for sw in chunk {
                            let swC = Color32::from_rgba_unmultiplied(
                                sw.rgba[0],
                                sw.rgba[1],
                                sw.rgba[2],
                                255,
                            );
                            let isCur = sw.rgba[0] == color[0]
                                && sw.rgba[1] == color[1]
                                && sw.rgba[2] == color[2];
                            let (r, sresp) =
                                ui.allocate_exact_size(vec2(cell, cell * 0.78), Sense::click());
                            ui.painter().rect_filled(r, CornerRadius::same(pm.radius), swC);
                            if isCur || sresp.hovered() {
                                ui.painter().rect_stroke(
                                    r,
                                    CornerRadius::same(pm.radius),
                                    Stroke::new(if isCur { 2.0 } else { 1.0 }, Color32::WHITE),
                                    StrokeKind::Inside,
                                );
                            }
                            if sresp.clicked()
                            {
                                *color = [sw.rgba[0], sw.rgba[1], sw.rgba[2], 255];
                                changed = true;
                                ui.close();
                            }
                        }
                    });
                    ui.add_space(gap);
                }
            }

            ui.separator();
            ui.add_space(pm.gapY);
            row(ui, UiDensity::Inline, |ui, im| {
                rowLabel(ui, tokens, im, "Custom", tokens.textMuted, false, false, false);
                let mut c32 = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], 255);
                if ui.color_edit_button_srgba(&mut c32).changed() {
                    *color = [c32.r(), c32.g(), c32.b(), 255];
                    changed = true;
                }
                let hex = ColorPaletteRegistry::formatHex(*color);
                monoChip(ui, tokens, im, &hex);
            });
        });

    changed
}

pub fn checkboxRow(ui: &mut Ui, tokens: Tokens, m: UiMetrics, label: &str, val: &mut bool) -> bool {
    let col = if *val { tokens.textPrimary } else { tokens.textMuted };
    row(ui, UiDensity::Inline, |ui, _| {
        ui.checkbox(val, RichText::new(label).font(m.font()).color(col)).changed()
    })
}

pub fn slider(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    val: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    width: f32,
    accent: Color32,
) -> egui::Response {
    let lo = *range.start();
    let hi = *range.end();
    let span = (hi - lo).max(1e-6);
    let w = width.max(m.x * 16.0);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, m.ctrlH), Sense::click_and_drag());
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);

    let thumbR = (m.ctrlH * 0.24).clamp(4.5, 7.0);
    let trackH = (m.x * 0.95).clamp(3.0, 4.5);
    let trackLeft = rect.left() + thumbR + 1.0;
    let trackRight = (rect.right() - thumbR - 1.0).max(trackLeft + 1.0);
    let trackSpan = trackRight - trackLeft;
    let cy = rect.center().y;

    if resp.double_clicked() {
        *val = 0.5 * (lo + hi);
        resp.mark_changed();
    } else if (resp.dragged() || resp.clicked())
        && let Some(pos) = resp.interact_pointer_pos()
    {
        let frac = ((pos.x - trackLeft) / trackSpan).clamp(0.0, 1.0);
        let next = lo + frac * span;
        if (next - *val).abs() > 1e-7 {
            *val = next;
            resp.mark_changed();
        }
    }

    let frac = ((*val - lo) / span).clamp(0.0, 1.0);
    let thumbX = trackLeft + frac * trackSpan;
    let trackRect = Rect::from_min_max(
        pos2(trackLeft, cy - trackH * 0.5),
        pos2(trackRight, cy + trackH * 0.5),
    );
    let trackRad = CornerRadius::same((trackH * 0.5).ceil() as u8);
    ui.painter()
        .rect_filled(trackRect, trackRad, withAlpha(tokens.textMuted, 4));

    let midX = trackLeft + 0.5 * trackSpan;
    ui.painter().line_segment(
        [pos2(midX, cy - trackH * 1.25), pos2(midX, cy + trackH * 1.25)],
        Stroke::new(1.0, withAlpha(tokens.textMuted, 6)),
    );

    if thumbX > trackLeft + 0.5 {
        let fillRect = Rect::from_min_max(
            pos2(trackLeft, cy - trackH * 0.5),
            pos2(thumbX, cy + trackH * 0.5),
        );
        ui.painter().rect_filled(fillRect, trackRad, accent);
    }

    let active = resp.hovered() || resp.dragged();
    let thumbCenter = pos2(thumbX, cy);
    if active {
        ui.painter()
            .circle_filled(thumbCenter, thumbR + 3.0, withAlpha(accent, 4));
    }
    let fillCol = if resp.dragged() { accent } else { tokens.panelBg };
    let ringW = if active { 2.0 } else { 1.6 };
    ui.painter().circle_filled(thumbCenter, thumbR, fillCol);
    ui.painter()
        .circle_stroke(thumbCenter, thumbR, Stroke::new(ringW, accent));
    resp
}

#[allow(clippy::too_many_arguments)]

pub fn codeEditor<H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    idSalt: H,
    content: &mut String,
    height: f32,
    hint: &str,
    readOnly: bool,
    errorLines: &[usize],
) -> bool {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let lineCount = content.lines().count().max(1) + usize::from(content.ends_with('\n'));
    let digits = lineCount.to_string().len().max(2);
    let gutterW = (digits as f32 * m.fontSz * 0.68 + m.padX * 1.8).max(m.ctrlH * 1.25);
    let autoHeight = height <= 0.0;
    let desiredRows = if autoHeight { lineCount.max(1) } else { 8 };
    let mut changed = false;

    let mut renderInner = |ui: &mut Ui, editW: f32| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let gutterTop = ui.cursor().min;
            ui.add_space(gutterW + 6.0);
            let bgLayerIdx = ui.painter().add(egui::Shape::Noop);
            let output = if readOnly {
                let mut viewStr: &str = content.as_str();
                egui::TextEdit::multiline(&mut viewStr)
                    .font(egui::TextStyle::Monospace)
                    .code_editor()
                    .desired_width(editW)
                    .desired_rows(desiredRows)
                    .frame(egui::Frame::NONE)
                    .text_color(tokens.textPrimary)
                    .show(ui)
            } else {
                egui::TextEdit::multiline(content)
                    .font(egui::TextStyle::Monospace)
                    .code_editor()
                    .desired_width(editW)
                    .desired_rows(desiredRows)
                    .frame(egui::Frame::NONE)
                    .hint_text(hint)
                    .show(ui)
            };
            changed = !readOnly && output.response.changed();
            let gutterRect = Rect::from_min_max(
                pos2(gutterTop.x, output.response.rect.top().min(gutterTop.y)),
                pos2(gutterTop.x + gutterW, output.response.rect.bottom()),
            );
            ui.painter().rect_filled(gutterRect, 0.0, tokens.panelBg);
            ui.painter().line_segment(
                [
                    pos2(gutterRect.right(), gutterRect.top()),
                    pos2(gutterRect.right(), gutterRect.bottom()),
                ],
                Stroke::new(1.0, tokens.borderSubtle),
            );
            let srcLines: Vec<&str> = content.lines().collect();
            let activeLineIdx = output.cursor_range.map(|cr| {
                content.chars().take(cr.primary.index.into()).filter(|c| *c == '\n').count()
            });
            let monoFont = egui::TextStyle::Monospace.resolve(ui.style());
            let mut bgShapes: Vec<egui::Shape> = Vec::new();
            let mut lineNum: usize = 1;
            let mut isLineStart = true;
            for placed in &output.galley.rows {
                if isLineStart {
                    let yTop = output.galley_pos.y + placed.pos.y;
                    let rowH = placed.rect().height().max(m.fontSz * 1.2);
                    let lineText = srcLines.get(lineNum - 1).copied().unwrap_or("").trim();
                    let isDivider = lineText.starts_with("/* \u{2550}")
                        || (lineText.starts_with("/*") && lineText.contains("0/") && lineText.ends_with("*/"));
                    let isErr = errorLines.contains(&lineNum);
                    let isActive = activeLineIdx == Some(lineNum - 1);
                    let rowRect = Rect::from_min_max(
                        pos2(gutterRect.right() + 1.0, yTop),
                        pos2(output.response.rect.right(), yTop + rowH),
                    );
                    if isDivider {
                        bgShapes.push(egui::Shape::rect_filled(rowRect, 0.0, tokens.accentStep(2)));
                        bgShapes.push(egui::Shape::rect_filled(
                            Rect::from_min_max(
                                pos2(gutterRect.right() + 1.0, yTop),
                                pos2(gutterRect.right() + 3.5, yTop + rowH),
                            ),
                            0.0,
                            tokens.accent,
                        ));
                    } else if isErr {
                        bgShapes.push(egui::Shape::rect_filled(rowRect, 0.0, withAlpha(tokens.err, 3)));
                    }
                    let col = if isErr {
                        tokens.err
                    } else if isDivider || isActive {
                        tokens.accent
                    } else {
                        tokens.textMuted
                    };
                    if isErr {
                        ui.painter().circle_filled(
                            pos2(gutterRect.left() + 6.0, yTop + rowH * 0.5),
                            3.0,
                            tokens.err,
                        );
                    }
                    ui.painter().text(
                        pos2(gutterRect.right() - 6.0, yTop),
                        egui::Align2::RIGHT_TOP,
                        lineNum.to_string(),
                        monoFont.clone(),
                        col,
                    );
                    lineNum += 1;
                }
                isLineStart = placed.ends_with_newline;
            }
            if !bgShapes.is_empty() {
                ui.painter().set(bgLayerIdx, egui::Shape::Vec(bgShapes));
            }
        });
    };

    egui::Frame::new()
        .fill(tokens.appBar)
        .stroke(Stroke::new(
            1.0,
            if errorLines.is_empty() {
                tokens.borderSubtle
            } else {
                withAlpha(tokens.err, 10)
            },
        ))
        .corner_radius(CornerRadius::same(m.radius))
        .inner_margin(egui::Margin::symmetric(0, 4))
        .show(ui, |ui| {
            let fullW = ui.available_width();
            let editW = (fullW - gutterW - m.padX).max(160.0);
            if autoHeight {
                egui::ScrollArea::horizontal()
                    .id_salt(idSalt)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        renderInner(ui, editW);
                    });
            } else {
                egui::ScrollArea::both()
                    .id_salt(idSalt)
                    .max_height(height)
                    .min_scrolled_height(height.min(180.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        renderInner(ui, editW);
                    });
            }
        });
    changed
}

#[allow(clippy::too_many_arguments)]
pub fn codeBlockCard<H: Hash + std::fmt::Debug>(
    ui: &mut Ui,
    tokens: Tokens,
    idSalt: H,
    title: &str,
    open: &mut bool,
    content: &mut String,
    hint: &str,
    errorLines: &[usize],
    errorCount: usize,
) -> (bool, bool) {
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let lineCount = content.lines().count().max(1);
    let mut changed = false;
    let mut resetClicked = false;

    egui::Frame::new()
        .fill(tokens.panelBg)
        .stroke(Stroke::new(
            1.0,
            if errorCount == 0 {
                tokens.borderSubtle
            } else {
                withAlpha(tokens.err, 10)
            },
        ))
        .corner_radius(CornerRadius::same(m.radius))
        .inner_margin(egui::Margin::symmetric(m.padX as i8, (m.gapY * 0.7) as i8))
        .show(ui, |ui| {
            splitRow(
                ui,
                UiDensity::Inline,
                |ui, im| {
                    let chev = if *open {
                        SvgIcon::ChevronDown
                    } else {
                        SvgIcon::ChevronRight
                    };
                    let (chR, chResp) = ui.allocate_exact_size(vec2(im.iconS, im.ctrlH), Sense::click());
                    paintSvg(
                        ui.painter(),
                        Rect::from_center_size(chR.center(), vec2(im.iconS * 0.85, im.iconS * 0.85)),
                        chev,
                        tokens.textMuted,
                    );
                    let (icR, icResp) = ui.allocate_exact_size(vec2(im.iconS, im.ctrlH), Sense::click());
                    paintSvg(
                        ui.painter(),
                        Rect::from_center_size(icR.center(), vec2(im.iconS * 0.9, im.iconS * 0.9)),
                        SvgIcon::FileCode,
                        if errorCount == 0 { tokens.accent } else { tokens.err },
                    );
                    let titleResp = rowLabel(ui, tokens, im, title, tokens.textPrimary, true, false, true);
                    if chResp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                        || icResp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                        || titleResp.clicked()
                    {
                        *open = !*open;
                    }
                    chip(
                        ui,
                        tokens,
                        im,
                        &format!("{lineCount} {}", if lineCount == 1 { "line" } else { "lines" }),
                        ChipTone::Muted,
                    );
                },
                |ui, im| {
                    if errorCount == 0 {
                        chip(ui, tokens, im, "OK", ChipTone::Ok);
                    } else {
                        chip(
                            ui,
                            tokens,
                            im,
                            &format!("{errorCount} {}", if errorCount == 1 { "err" } else { "errs" }),
                            ChipTone::Err,
                        );
                    }
                    if iconBtn(ui, tokens, im, SvgIcon::RefreshCw, false, None, "").clicked() {
                        resetClicked = true;
                    }
                },
            );
            if *open {
                ui.add_space(m.gapY * 0.5);
                changed = codeEditor(ui, tokens, idSalt, content, 0.0, hint, false, errorLines);
            }
        });
    (changed, resetClicked)
}
