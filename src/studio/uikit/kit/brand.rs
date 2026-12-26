use crate::fonts;
use crate::kit::{ChipTone, UiDensity, UiMetrics, chip};
use crate::theme::{Tokens, withAlpha};
use egui::{
    Color32, ColorImage, CornerRadius, FontId, Id, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, UiBuilder, ViewportCommand, pos2, vec2,
};

const BRAND_LOGO_PNG: &[u8] = include_bytes!("../../../../assets/brand/freeFOAMLogo256.png");

fn decodeBrandImage() -> Option<ColorImage> {
    let decoder = png::Decoder::new(std::io::Cursor::new(BRAND_LOGO_PNG));
    let mut reader = decoder.read_info().ok()?;
    let bufSize = reader.output_buffer_size()?;
    let mut buf = vec![0u8; bufSize];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for c in raw.chunks_exact(3) {
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
            out
        }
        _ => return None,
    };
    Some(ColorImage::from_rgba_unmultiplied(
        [info.width as usize, info.height as usize],
        &rgba,
    ))
}

pub fn brandLogoTexture(ctx: &egui::Context) -> Option<TextureHandle> {
    let cacheId = Id::NULL.with("ffBrandLogoTex");
    if let Some(existing) = ctx.data(|d| d.get_temp::<TextureHandle>(cacheId)) {
        return Some(existing);
    }
    let img = decodeBrandImage()?;
    let handle = ctx.load_texture("ffBrandLogo", img, TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(cacheId, handle.clone()));
    Some(handle)
}

pub struct StartupSplashInfo<'a> {
    pub version: &'a str,
    pub gpuName: &'a str,
    pub cadReady: bool,
    pub computeReady: bool,
    pub progress: f32,
    pub statusText: &'a str,
}

fn drawCapCard(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    width: f32,
    title: &str,
    value: &str,
    ready: bool,
) {
    let dotCol = if ready { tokens.ok } else { tokens.accent };
    let padX = (m.padX * 1.1).round();
    let padY = (m.padY * 1.2).round();
    egui::Frame::new()
        .fill(tokens.surfaceStep(14, 15))
        .stroke(Stroke::new(1.0, tokens.borderSubtle))
        .corner_radius(CornerRadius::same(m.radius.saturating_add(2)))
        .inner_margin(Margin::symmetric(padX as i8, padY as i8))
        .show(ui, |ui| {
            ui.set_width((width - padX * 2.0 - 2.0).max(m.x * 16.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = m.gapY * 0.7;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = m.x * 1.4;
                    let (dotR, _) = ui.allocate_exact_size(vec2(m.x * 1.8, m.x * 1.8), Sense::hover());
                    ui.painter().circle_filled(dotR.center(), m.x * 0.85, dotCol);
                    ui.label(
                        RichText::new(title)
                            .font(fonts::boldId((m.fontSz * 0.9).max(9.0)))
                            .color(tokens.textMuted),
                    );
                });
                ui.add(
                    egui::Label::new(
                        RichText::new(value)
                            .font(FontId::proportional((m.fontSz * 0.92).round().max(9.0)))
                            .color(tokens.textPrimary),
                    )
                    .truncate(),
                );
            });
        });
}

pub fn startupSplashPanel(ui: &mut Ui, tokens: Tokens, info: &StartupSplashInfo<'_>) {
    let fullRect = ui.available_rect_before_wrap();
    let dragResp = ui.allocate_rect(fullRect, Sense::drag());
    if dragResp.drag_started() {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let painter = ui.painter();
    painter.rect_filled(fullRect, CornerRadius::ZERO, tokens.panelBg);

    let gridCol = withAlpha(tokens.accent, 2);
    let step = (m.x * 7.0).round().max(24.0);
    let decoRight = fullRect.right();
    let decoTop = fullRect.top();
    let gridW = fullRect.width() * 0.42;
    let gridH = fullRect.height() * 0.56;
    let mut gx = decoRight - step;
    while gx > decoRight - gridW {
        painter.line_segment(
            [pos2(gx, decoTop), pos2(gx, decoTop + gridH)],
            Stroke::new(1.0, gridCol),
        );
        gx -= step;
    }
    let mut gy = decoTop + step;
    while gy < decoTop + gridH {
        painter.line_segment(
            [pos2(decoRight - gridW, gy), pos2(decoRight, gy)],
            Stroke::new(1.0, gridCol),
        );
        gy += step;
    }

    painter.rect_stroke(
        fullRect,
        CornerRadius::ZERO,
        Stroke::new(1.0, withAlpha(tokens.accent, 6)),
        StrokeKind::Inside,
    );

    let padX = (m.padX * 2.8).round().clamp(20.0, 28.0);
    let padY = (m.padY * 2.8).round().clamp(18.0, 24.0);
    let innerRect = fullRect.shrink2(vec2(padX, padY));
    let innerW = innerRect.width().max(260.0);

    let headerH = 68.0;
    let cardsH = 74.0;
    let footerH = 74.0;
    let headerRect = Rect::from_min_size(innerRect.min, vec2(innerW, headerH));
    let cardsTop = (headerRect.bottom() + 16.0).min(innerRect.bottom() - footerH - cardsH);
    let cardsRect = Rect::from_min_size(pos2(innerRect.left(), cardsTop), vec2(innerW, cardsH));
    let footerRect = Rect::from_min_max(
        pos2(innerRect.left(), (innerRect.bottom() - footerH).max(cardsRect.bottom() + 8.0)),
        innerRect.max,
    );

    let mut headerUi = ui.new_child(UiBuilder::new().max_rect(headerRect));
    headerUi.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = m.padX * 1.5;
        let logoSide = 56.0;
        let (logoRect, _) = ui.allocate_exact_size(vec2(logoSide, logoSide), Sense::hover());
        if let Some(tex) = brandLogoTexture(ui.ctx()) {
            ui.painter().image(
                tex.id(),
                logoRect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            ui.painter().rect_filled(
                logoRect,
                CornerRadius::same(m.radius.saturating_add(3)),
                tokens.accent,
            );
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = m.gapY * 0.5;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = m.x * 1.1;
                ui.label(
                    RichText::new("freeFOAM")
                        .font(fonts::boldId(m.fontSz * 1.75))
                        .color(tokens.textPrimary),
                );
                ui.label(
                    RichText::new("Studio")
                        .font(fonts::boldId(m.fontSz * 1.75))
                        .color(tokens.accent),
                );
                ui.add_space(m.x);
                chip(ui, tokens, m, info.version, ChipTone::Accent);
            });
            ui.label(
                RichText::new("Direct 3D CAD & OpenFOAM CFD Workstation")
                    .font(FontId::proportional((m.fontSz * 0.98).round().max(10.0)))
                    .color(tokens.textMuted),
            );
        });
    });

    let mut cardsUi = ui.new_child(UiBuilder::new().max_rect(cardsRect));
    let capGap = m.gapX * 1.2;
    let capW = ((innerW - capGap * 2.0) / 3.0).max(80.0);
    cardsUi.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = capGap;
        drawCapCard(ui, tokens, m, capW, "CAD Kernel", "NVIDIA SMLib v1.0.2", info.cadReady);
        drawCapCard(ui, tokens, m, capW, "Viewport", info.gpuName, true);
        drawCapCard(ui, tokens, m, capW, "CFD Compute", "WSL2 OpenFOAM v2412", info.computeReady);
    });

    let pct = info.progress.clamp(0.0, 1.0);
    let mut footerUi = ui.new_child(UiBuilder::new().max_rect(footerRect));
    footerUi.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let rowW = innerW;
        ui.allocate_ui_with_layout(
            vec2(rowW, m.ctrlH.min(26.0)),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = m.x * 1.4;
                let (sDotR, _) = ui.allocate_exact_size(vec2(m.x * 1.9, m.x * 1.9), Sense::hover());
                let sCol = if pct >= 0.999 { tokens.ok } else { tokens.accent };
                ui.painter().circle_filled(sDotR.center(), m.x * 0.9, sCol);
                let pctText = format!("{}%", (pct * 100.0).round() as u32);
                ui.add(
                    egui::Label::new(
                        RichText::new(info.statusText)
                            .font(FontId::proportional((m.fontSz * 0.94).round().max(10.0)))
                            .color(tokens.textPrimary),
                    )
                    .truncate(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    chip(
                        ui,
                        tokens,
                        m,
                        &pctText,
                        if pct >= 0.999 { ChipTone::Ok } else { ChipTone::Accent },
                    );
                });
            },
        );
        let barH = 6.0;
        let (barRect, _) = ui.allocate_exact_size(vec2(rowW, barH), Sense::hover());
        let barRadius = CornerRadius::same(3);
        ui.painter().rect_filled(barRect, barRadius, tokens.surfaceStep(12, 14));
        ui.painter().rect_stroke(
            barRect,
            barRadius,
            Stroke::new(1.0, tokens.borderSubtle),
            StrokeKind::Inside,
        );
        if pct > 0.01 {
            let fillRect = Rect::from_min_size(
                barRect.min,
                vec2((barRect.width() * pct).max(barH), barH),
            );
            ui.painter().rect_filled(
                fillRect,
                barRadius,
                if pct >= 0.999 { tokens.ok } else { tokens.accent },
            );
        }
        ui.label(
            RichText::new("Apache-2.0 · VTK 9.4 · OCCT 7.8 · FlatBuffers")
                .font(FontId::proportional((m.fontSz * 0.85).round().max(9.0)))
                .color(tokens.textMuted),
        );
    });
}
