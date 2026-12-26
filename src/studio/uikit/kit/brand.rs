use crate::fonts;
use crate::kit::{ChipTone, UiDensity, UiMetrics, chip};
use crate::theme::Tokens;
use egui::{
    Color32, ColorImage, CornerRadius, FontId, Id, Margin, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, ViewportCommand, pos2, vec2,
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
    egui::Frame::new()
        .fill(tokens.surfaceStep(14, 15))
        .stroke(Stroke::new(1.0, tokens.borderSubtle))
        .corner_radius(CornerRadius::same(m.radius.saturating_add(1)))
        .inner_margin(Margin::symmetric(m.padX.round() as i8, (m.padY * 1.2).round() as i8))
        .show(ui, |ui| {
            ui.set_width((width - m.padX * 2.0).max(m.x * 18.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = m.gapY * 0.6;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = m.x * 1.4;
                    let (dotR, _) = ui.allocate_exact_size(vec2(m.x * 1.8, m.x * 1.8), Sense::hover());
                    ui.painter().circle_filled(dotR.center(), m.x * 0.9, dotCol);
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
    ui.painter().rect_filled(fullRect, CornerRadius::ZERO, tokens.panelBg);
    ui.painter().rect_stroke(
        fullRect,
        CornerRadius::ZERO,
        Stroke::new(1.0, tokens.border),
        StrokeKind::Inside,
    );

    let padX = (m.padX * 2.4).round();
    let padY = (m.padY * 2.6).round();
    let innerRect = fullRect.shrink2(vec2(padX, padY));
    let innerW = innerRect.width().max(260.0);

    ui.scope_builder(egui::UiBuilder::new().max_rect(innerRect), |ui| {
        ui.set_width(innerW);
        ui.set_height(innerRect.height().max(180.0));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = m.gapY * 2.0;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = m.padX * 1.4;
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
                        ui.spacing_mut().item_spacing.x = m.x * 1.2;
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

            ui.add_space(m.gapY * 1.0);
            let capGap = m.gapX * 1.2;
            let capW = ((innerW - capGap * 2.0) / 3.0).max(80.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = capGap;
                drawCapCard(ui, tokens, m, capW, "CAD Kernel", "NVIDIA SMLib v1.0.2", info.cadReady);
                drawCapCard(ui, tokens, m, capW, "Viewport", info.gpuName, true);
                drawCapCard(ui, tokens, m, capW, "CFD Compute", "WSL2 OpenFOAM v2412", info.computeReady);
            });

            let pct = info.progress.clamp(0.0, 1.0);
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.spacing_mut().item_spacing.y = m.gapY * 1.0;
                ui.label(
                    RichText::new("Apache-2.0 · VTK 9.4 · OCCT 7.8 · FlatBuffers")
                        .font(FontId::proportional((m.fontSz * 0.86).round().max(9.0)))
                        .color(tokens.textMuted),
                );
                let barH = (m.x * 1.6).clamp(6.0, 9.0);
                let (barRect, _) = ui.allocate_exact_size(vec2(innerW, barH), Sense::hover());
                let barRadius = CornerRadius::same((barH * 0.5).round() as u8);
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
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = m.x * 1.6;
                    let (sDotR, _) = ui.allocate_exact_size(vec2(m.x * 2.0, m.x * 2.0), Sense::hover());
                    let sCol = if pct >= 0.999 { tokens.ok } else { tokens.accent };
                    ui.painter().circle_filled(sDotR.center(), m.x, sCol);
                    ui.label(
                        RichText::new(info.statusText)
                            .font(FontId::proportional((m.fontSz * 0.95).round().max(10.0)))
                            .color(tokens.textPrimary),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let pctText = format!("{}%", (pct * 100.0).round() as u32);
                        chip(
                            ui,
                            tokens,
                            m,
                            &pctText,
                            if pct >= 0.999 { ChipTone::Ok } else { ChipTone::Accent },
                        );
                    });
                });
            });
        });
    });
}
