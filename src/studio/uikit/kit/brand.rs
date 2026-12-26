use crate::fonts;
use crate::kit::{ChipTone, UiDensity, UiMetrics, chip};
use crate::theme::{Tokens, withAlpha};
use egui::{
    Color32, ColorImage, CornerRadius, FontId, Id, Margin, Order, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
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
    pub opacity: f32,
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
        .inner_margin(Margin::symmetric(m.padX.round() as i8, (m.padY * 1.1).round() as i8))
        .show(ui, |ui| {
            ui.set_width((width - m.padX * 2.0).max(m.x * 18.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = m.gapY * 0.5;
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

pub fn startupSplashOverlay(
    ctx: &egui::Context,
    tokens: Tokens,
    info: &StartupSplashInfo<'_>,
) -> bool {
    let opacity = info.opacity.clamp(0.0, 1.0);
    let screen = ctx.content_rect();
    let estM = UiMetrics::forCtx(ctx, UiDensity::Form);
    let cardW = (screen.width() * 0.44)
        .clamp(440.0, 580.0)
        .min((screen.width() - estM.x * 8.0).max(320.0));
    let cardH = (estM.ctrlH * 10.6)
        .clamp(290.0, 340.0)
        .min((screen.height() - estM.x * 8.0).max(240.0));
    let mut dismissed = false;

    egui::Area::new(Id::unique("ffStartupSplashScrim"))
        .order(Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (_, scrimResp) = ui.allocate_exact_size(screen.size(), Sense::click());
            if scrimResp.clicked() {
                dismissed = true;
            }
            let baseScrim = if tokens.dark { tokens.appBar } else { tokens.textPrimary };
            let scrimK = ((if tokens.dark { 10.0 } else { 5.0 }) * opacity)
                .round()
                .clamp(0.0, 16.0) as u8;
            ui.painter().rect_filled(screen, 0.0, withAlpha(baseScrim, scrimK));
        });

    let cardPos = pos2(
        screen.center().x - cardW * 0.5,
        screen.center().y - cardH * 0.5,
    );
    egui::Area::new(Id::unique("ffStartupSplashCard"))
        .order(Order::Foreground)
        .fixed_pos(cardPos)
        .show(ctx, |ui| {
            ui.set_opacity(opacity);
            let m = UiMetrics::forUi(ui, UiDensity::Form);
            let cardRadius = CornerRadius::same(m.radius.saturating_add(6));
            let frameResp = egui::Frame::new()
                .fill(tokens.panelBg)
                .stroke(Stroke::new(1.0, tokens.border))
                .corner_radius(cardRadius)
                .inner_margin(Margin::symmetric((m.padX * 2.2).round() as i8, (m.padY * 2.4).round() as i8))
                .show(ui, |ui| {
                    let innerW = (cardW - m.padX * 4.4).max(280.0);
                    ui.set_width(innerW);
                    ui.set_min_height((cardH - m.padY * 4.8).max(200.0));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = m.gapY * 2.4;

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = m.padX * 1.4;
                            let logoSide = (m.ctrlH * 1.86).clamp(48.0, 60.0);
                            let (logoRect, _) = ui.allocate_exact_size(vec2(logoSide, logoSide), Sense::hover());
                            if let Some(tex) = brandLogoTexture(ui.ctx()) {
                                ui.painter().image(
                                    tex.id(),
                                    logoRect,
                                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                ui.painter().rect_filled(logoRect, CornerRadius::same(m.radius.saturating_add(3)), tokens.accent);
                            }

                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = m.gapY * 0.4;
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

                        ui.add_space(m.gapY * 0.6);
                        let capGap = m.gapX * 1.2;
                        let capW = ((innerW - capGap * 2.0) / 3.0).max(80.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = capGap;
                            drawCapCard(ui, tokens, m, capW, "CAD Kernel", "NVIDIA SMLib v1.0.2", info.cadReady);
                            drawCapCard(ui, tokens, m, capW, "Viewport", info.gpuName, true);
                            drawCapCard(ui, tokens, m, capW, "CFD Compute", "WSL2 OpenFOAM v2412", info.computeReady);
                        });

                        ui.add_space(m.gapY * 1.4);
                        let pct = info.progress.clamp(0.0, 1.0);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = m.gapY * 1.1;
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
                                    chip(ui, tokens, m, &pctText, if pct >= 0.999 { ChipTone::Ok } else { ChipTone::Accent });
                                });
                            });
                            let barH = (m.x * 1.5).clamp(5.0, 8.0);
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
                                ui.painter().rect_filled(fillRect, barRadius, if pct >= 0.999 { tokens.ok } else { tokens.accent });
                            }
                            ui.label(
                                RichText::new("Apache-2.0 · VTK 9.4 · OCCT 7.8 · FlatBuffers")
                                    .font(FontId::proportional((m.fontSz * 0.86).round().max(9.0)))
                                    .color(tokens.textMuted),
                            );
                        });
                    });
                });
            let clickResp = ui.interact(
                frameResp.response.rect,
                Id::unique("ffStartupSplashClick"),
                Sense::click(),
            );
            if clickResp.clicked() {
                dismissed = true;
            }
        });

    dismissed
}
