use crate::fonts;
use crate::svgIcons::{SvgIcon, paintSvg};
use crate::theme::{Tokens, alphaLevel};
use crate::uiKit::{self, UiDensity, UiMetrics};
use egui::{
    Color32, CornerRadius, Id, Key, Margin, Order, Rect, RichText, Sense, Stroke,
    Ui, ViewportBuilder, ViewportId, pos2, vec2,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogMode {
    Modal,
    FloatingHud,
    PopoutViewport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogOutcome {
    None,
    Apply,
    Cancel,
    Extra,
    FooterAction(usize),
    Closed,
    TogglePopout,
}

#[derive(Clone, Copy)]
pub struct DialogFooterAction<'a> {
    pub label: &'a str,
    pub icon: Option<SvgIcon>,
    pub enabled: bool,
    pub tip: &'a str,
    pub disabledTip: Option<&'a str>,
}

pub struct DialogShellConfig<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub icon: SvgIcon,
    pub width: f32,
    pub maxBodyHeight: f32,
    pub mode: DialogMode,
    pub allowPopout: bool,
    pub showFooter: bool,
    pub primaryLabel: &'a str,
    pub primaryIcon: Option<SvgIcon>,
    pub primaryDisabled: bool,
    pub primaryDisabledReason: Option<&'a str>,
    pub primaryBusy: bool,
    pub cancelLabel: &'a str,
    pub showCancel: bool,
    pub extraLabel: Option<&'a str>,
    pub footerActions: &'a [DialogFooterAction<'a>],
    pub scrollSalt: Option<&'a str>,
    pub anchorRight: bool,
    pub rightReserve: f32,
    pub forceFront: bool,
    pub resizable: bool,
    pub guideKey: Option<&'a str>,
    pub compact: bool,
    pub defaultPos: Option<egui::Pos2>,
    pub closeOnEscape: bool,
    pub accentOverride: Option<Color32>,
    pub disableBodyScroll: bool,
    pub collapsible: bool,
}

impl<'a> DialogShellConfig<'a> {
    pub fn modal(id: &'a str, title: &'a str, icon: SvgIcon) -> Self {
        let u = uiKit::uiUnit(14.0);
        Self {
            id,
            title,
            subtitle: None,
            icon,
            width: u * 125.0,
            maxBodyHeight: u * 115.0,
            mode: DialogMode::Modal,
            allowPopout: false,
            showFooter: true,
            primaryLabel: "Apply",
            primaryIcon: None,
            primaryDisabled: false,
            primaryDisabledReason: None,
            primaryBusy: false,
            cancelLabel: "Cancel",
            showCancel: true,
            extraLabel: None,
            footerActions: &[],
            scrollSalt: None,
            anchorRight: false,
            rightReserve: 0.0,
            forceFront: false,
            resizable: false,
            guideKey: None,
            compact: false,
            defaultPos: None,
            closeOnEscape: true,
            accentOverride: None,
            disableBodyScroll: false,
            collapsible: false,
        }
    }

        pub fn floating(id: &'a str, title: &'a str, icon: SvgIcon) -> Self {
        let u = uiKit::uiUnit(14.0);
        Self {
            mode: DialogMode::FloatingHud,
            allowPopout: true,
            showFooter: false,
            width: u * 110.0,
            maxBodyHeight: u * 120.0,
            resizable: false,
            collapsible: true,
            ..Self::modal(id, title, icon)
        }
    }

    pub fn setupModal(ctx: &egui::Context, id: &'a str, title: &'a str, icon: SvgIcon) -> Self {
        let screen = ctx.content_rect();
        let m = UiMetrics::forCtx(ctx, UiDensity::Form);
        let w = (screen.width() * 0.62).clamp(m.ctrlH * 30.0, m.ctrlH * 42.0);
        let h = (screen.height() * 0.72).clamp(m.ctrlH * 18.0, m.ctrlH * 26.0);
        Self {
            width: w,
            maxBodyHeight: h,
            mode: DialogMode::FloatingHud,
            allowPopout: false,
            showFooter: true,
            cancelLabel: "Close",
            showCancel: true,
            resizable: false,
            disableBodyScroll: true,
            ..Self::floating(id, title, icon)
        }
    }
}

pub struct DialogShell;

impl DialogShell {
    pub fn isDialogCollapsed(ctx: &egui::Context, id: &str) -> bool {
        let collapseId = Id::unique((id, "shellCollapsed"));
        ctx.data(|d| d.get_temp::<bool>(collapseId).unwrap_or(false))
    }

    pub fn showMasterDetail<S>(
        ctx: &egui::Context,
        tokens: Tokens,
        cfg: &DialogShellConfig<'_>,
        sidebarFrac: f32,
        shared: &mut S,
        renderSidebar: impl FnOnce(&mut Ui, &mut S, f32, f32),
        renderDetail: impl FnOnce(&mut Ui, &mut S, f32, f32),
    ) -> DialogOutcome {
        let m = UiMetrics::forCtx(ctx, UiDensity::Form);
        let bodyH = (cfg.maxBodyHeight - m.ctrlH * 1.1).max(m.ctrlH * 10.5);
        Self::show(ctx, tokens, cfg, |ui| {
            let bodyW = ui.available_width();
            let leftW = (bodyW * sidebarFrac).clamp(m.ctrlH * 8.4, m.ctrlH * 13.0);
            let rightW = (bodyW - leftW - m.gapX * 2.5).max(m.ctrlH * 13.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(leftW);
                    renderSidebar(ui, shared, leftW, bodyH);
                });
                uiKit::toolbarSep(ui, tokens, m, bodyH);
                ui.vertical(|ui| {
                    ui.set_width(rightW);
                    renderDetail(ui, shared, rightW, bodyH);
                });
            });
        })
    }

    pub fn show(
        ctx: &egui::Context,
        tokens: Tokens,
        cfg: &DialogShellConfig<'_>,
        addBody: impl FnOnce(&mut Ui),
    ) -> DialogOutcome {
        let mut outcome = DialogOutcome::None;
        let screen = ctx.content_rect();

        if cfg.mode == DialogMode::Modal {
            egui::Area::new(Id::unique((cfg.id, "backdrop")))
                .order(Order::Middle)
                .fixed_pos(screen.min)
                .show(ctx, |ui| {
                    let (_r, _resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                    let scrimAlpha = alphaLevel(if tokens.dark { 7 } else { 5 });
                    ui.painter().rect_filled(
                        screen,
                        0.0,
                        Color32::from_rgba_unmultiplied(8, 12, 18, scrimAlpha),
                    );
                });
        }

        let winId = Id::unique((cfg.id, "shell_win"));
        let collapseId = Id::unique((cfg.id, "shellCollapsed"));
        let canCollapse = cfg.collapsible && cfg.mode == DialogMode::FloatingHud;
        if cfg.forceFront && canCollapse {
            ctx.data_mut(|d| d.insert_temp(collapseId, false));
        }
        let mut isCollapsed = if canCollapse {
            ctx.data(|d| d.get_temp::<bool>(collapseId).unwrap_or(false))
        } else {
            false
        };
        let winOrder = if cfg.mode == DialogMode::Modal {
            Order::Foreground
        } else {
            Order::Middle
        };
        let winLayer = egui::LayerId::new(winOrder, winId);
        if cfg.closeOnEscape
            && matches!(cfg.mode, DialogMode::Modal | DialogMode::FloatingHud)
            && !ctx.egui_wants_keyboard_input()
            && ctx.input(|i| i.key_pressed(Key::Escape))
        {
            let topLayer = ctx.top_layer_id();
            let isTopmostForEsc = match cfg.mode {
                DialogMode::Modal => topLayer.map(|l| l == winLayer || l.order <= Order::Foreground).unwrap_or(true),
                DialogMode::FloatingHud => topLayer == Some(winLayer),
                _ => false,
            };
            if isTopmostForEsc && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                return DialogOutcome::Cancel;
            }
        }

        let effectiveCompact = cfg.compact || isCollapsed;
        let estM = UiMetrics::forCtx(
            ctx,
            if effectiveCompact { UiDensity::Inline } else { UiDensity::Form },
        );
        let pad = (screen.width().min(screen.height()) * 0.04).clamp(estM.x * 3.0, estM.x * 8.0);
        let maxWinW = (screen.width() - pad * 2.0).max((screen.width() * 0.6).max(estM.tileSide * 6.0));
        let effW = cfg.width.min(maxWinW);
        let minWinW = if effectiveCompact {
            effW.min(estM.tileSide * 3.0)
        } else {
            effW.min((maxWinW * 0.72).max(estM.tileSide * 5.5))
        };
        let maxChromeH = (screen.height() - pad * 2.0).max(estM.tileSide * 4.5);
        let chromeReserve = estM.ctrlH * if effectiveCompact { 3.4 } else { 5.2 };
        let effBodyH = cfg.maxBodyHeight.min((maxChromeH - chromeReserve).max(estM.tileSide * 3.0));

        let estH = (effBodyH + chromeReserve).min(maxChromeH);
        let rightEdge = (screen.right() - cfg.rightReserve).max(screen.left() + effW + pad * 2.0);
        let desired = if let Some(dp) = cfg.defaultPos {
            dp
        } else if cfg.anchorRight {
            pos2(rightEdge - effW - pad, screen.top() + pad * 2.2)
        } else {
            pos2(
                screen.center().x - effW * 0.5,
                screen.center().y - estH * 0.48,
            )
        };
        let clamped = uiKit::clampPopupRect(desired, vec2(effW, estH), screen, pad);

        let mut nudgePos = None;
        if cfg.forceFront && cfg.anchorRight && cfg.rightReserve > 0.0 {
            let maxAllowedX = (rightEdge - effW - pad).max(screen.left() + pad);
            if let Some(prevRect) = ctx.memory(|mem| mem.area_rect(winId))
                && prevRect.left() > maxAllowedX
            {
                nudgePos = Some(pos2(maxAllowedX, prevRect.top()));
            }
        }

        let mut win = egui::Window::new(cfg.title)
            .id(winId)
            .title_bar(false)
            .collapsible(false)
            .movable(true)
            .constrain_to(screen)
            .fade_in(cfg.mode == DialogMode::Modal)
            .default_pos(clamped)
            .default_size(vec2(effW, estH))
            .frame(dialogFrame(tokens, estM, effectiveCompact));
        if let Some(np) = nudgePos {
            win = win.current_pos(np);
        }

        let _ = cfg.resizable;
        win = win.resizable(false).auto_sized();

        win = win.order(winOrder);

        win.show(ctx, |ui| {
            let hdrDensity = if effectiveCompact { UiDensity::Inline } else { UiDensity::Form };
            let m = UiMetrics::forUi(ui, hdrDensity);
            let lockedW = if isCollapsed {
                let titleGalley = ui.painter().layout_no_wrap(
                    cfg.title.to_string(),
                    fonts::boldId(m.fontSz),
                    tokens.textPrimary,
                );
                let btnCount = 1u32 + u32::from(canCollapse) + u32::from(cfg.allowPopout);
                let pillW = m.ctrlH
                    + titleGalley.size().x
                    + (btnCount as f32) * m.ctrlH
                    + m.padX * 5.0
                    + m.gapX * (btnCount as f32 + 2.0);
                pillW.min(maxWinW)
            } else {
                let compactPadX = (m.x * 2.5).round() * 2.0;
                let innerMinW = if cfg.compact {
                    (minWinW - compactPadX).max(m.tileSide * 2.5).min(effW)
                } else {
                    (minWinW - m.x * 7.0).max(m.x * 55.0).min(effW)
                };
                let framePad = if cfg.compact { compactPadX } else { m.x * 6.0 };
                (effW - framePad).max(innerMinW).min(effW)
            };
            ui.set_width(lockedW);
            ui.set_min_width(lockedW);
            ui.set_max_width(lockedW);

            let hdrAccent = cfg.accentOverride.unwrap_or(tokens.accent);
            let mut toggleLeft = false;
            let mut toggleRight = false;
            uiKit::splitRow(
                ui,
                hdrDensity,
                |ui, fm| {
                    let badgeSide = if effectiveCompact {
                        fm.ctrlH
                    } else {
                        (fm.ctrlH * 1.15).clamp(fm.x * 5.5, fm.x * 8.0)
                    };
                    let (badgeR, badgeResp) =
                        ui.allocate_exact_size(vec2(badgeSide, badgeSide), Sense::hover());
                    let _ = badgeResp.on_hover_cursor(egui::CursorIcon::Grab);
                    ui.painter().rect_filled(
                        badgeR,
                        CornerRadius::same(fm.radius),
                        Color32::from_rgba_unmultiplied(
                            hdrAccent.r(),
                            hdrAccent.g(),
                            hdrAccent.b(),
                            alphaLevel(2),
                        ),
                    );
                    ui.painter().rect_stroke(
                        badgeR,
                        CornerRadius::same(fm.radius),
                        Stroke::new(
                            1.0,
                            Color32::from_rgba_unmultiplied(
                                hdrAccent.r(),
                                hdrAccent.g(),
                                hdrAccent.b(),
                                alphaLevel(6),
                            ),
                        ),
                        egui::StrokeKind::Inside,
                    );
                    paintSvg(ui.painter(), badgeR.shrink(badgeSide * 0.21), cfg.icon, hdrAccent);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let titleColor = if cfg.accentOverride.is_some() {
                            hdrAccent
                        } else {
                            tokens.textPrimary
                        };
                        let titleResp = ui
                            .add(
                                egui::Label::new(fonts::bold(cfg.title, fm.fontSz, titleColor))
                                    .sense(Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::Grab);
                        if canCollapse && titleResp.double_clicked() {
                            toggleLeft = true;
                        }
                        if !isCollapsed
                            && let Some(sub) = cfg.subtitle
                        {
                            let subResp = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(sub).size(fm.fontSz).color(tokens.textMuted),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::Grab);
                            if canCollapse && subResp.double_clicked() {
                                toggleLeft = true;
                            }
                        }
                    });
                },
                |ui, fm| {
                    if uiKit::iconBtn(ui, tokens, fm, SvgIcon::X, false, None, "").clicked() {
                        outcome = DialogOutcome::Closed;
                    }
                    if !isCollapsed
                        && let Some(gk) = cfg.guideKey
                    {
                        uiKit::guideButton(ui, tokens, fm, (cfg.id, "dlgGuide"), gk);
                    }
                    if canCollapse {
                        let colIcon = if isCollapsed {
                            SvgIcon::ChevronDown
                        } else {
                            SvgIcon::ChevronsUp
                        };
                        let colTip = if isCollapsed {
                            "Expand popup"
                        } else {
                            "Collapse popup"
                        };
                        if uiKit::iconBtn(ui, tokens, fm, colIcon, false, None, colTip).clicked() {
                            toggleRight = true;
                        }
                    }
                    if cfg.allowPopout
                        && uiKit::iconBtn(
                            ui,
                            tokens,
                            fm,
                            SvgIcon::ExternalLink,
                            false,
                            None,
                            "Pop out to independent window",
                        )
                        .clicked()
                    {
                        outcome = DialogOutcome::TogglePopout;
                    }
                },
            );

            if canCollapse && (toggleLeft || toggleRight) {
                isCollapsed = !isCollapsed;
                ui.ctx().data_mut(|d| d.insert_temp(collapseId, isCollapsed));
            }
            if isCollapsed {
                return;
            }

            ui.add_space(m.gapY);
            hairlineDivider(ui, tokens);
            ui.add_space(m.gapY);

            if cfg.disableBodyScroll {
                ui.vertical(|ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = m.gapY;
                    addBody(ui);
                });
            } else {
                let scrollSalt = cfg.scrollSalt.unwrap_or("body_scroll");
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt((cfg.id, scrollSalt))
                    .max_height(effBodyH)
                    .auto_shrink([false, true]);
                if !cfg.compact {
                    scroll = scroll.min_scrolled_height(effBodyH);
                }
                scroll.show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = m.gapY;
                    addBody(ui);
                });
            }

            if cfg.showFooter {
                let footGap = if cfg.compact { m.gapY } else { m.gapY * 1.5 };
                ui.add_space(footGap);
                hairlineDivider(ui, tokens);
                ui.add_space(footGap);

                let mut cancelClk = false;
                let mut extraClk = false;
                let mut footerActionClk: Option<usize> = None;
                let mut applyClk = false;
                uiKit::splitRow(
                    ui,
                    hdrDensity,
                    |ui, fm| {
                        if cfg.showCancel
                            && uiKit::pillBtn(ui, tokens, fm, cfg.cancelLabel, None, None, "").clicked()
                        {
                            cancelClk = true;
                        }
                        if let Some(extra) = cfg.extraLabel {
                            if uiKit::pillBtn(ui, tokens, fm, extra, None, None, "").clicked() {
                                extraClk = true;
                            }
                        }
                        for (idx, act) in cfg.footerActions.iter().enumerate() {
                            let r = ui
                                .add_enabled_ui(act.enabled, |ui| {
                                    uiKit::pillBtn(ui, tokens, fm, act.label, act.icon, None, act.tip)
                                })
                                .inner;
                            let _ = act.disabledTip;
                            if r.clicked() {
                                footerActionClk = Some(idx);
                            }
                        }
                    },
                    |ui, fm| {
                        let enabled = !cfg.primaryDisabled && !cfg.primaryBusy;
                        let btnResp = ui
                            .add_enabled_ui(enabled, |ui| {
                                primaryBtn(
                                    ui,
                                    tokens,
                                    fm,
                                    cfg.primaryLabel,
                                    cfg.primaryIcon,
                                    cfg.primaryBusy,
                                )
                            })
                            .inner;
                        let _ = cfg.primaryDisabledReason;
                        if btnResp.clicked() {
                            applyClk = true;
                        }
                    },
                );
                if applyClk {
                    outcome = DialogOutcome::Apply;
                } else if let Some(idx) = footerActionClk {
                    outcome = DialogOutcome::FooterAction(idx);
                } else if extraClk {
                    outcome = DialogOutcome::Extra;
                } else if cancelClk {
                    outcome = DialogOutcome::Cancel;
                }
            }
        });

        if cfg.forceFront {
            ctx.move_to_top(egui::LayerId::new(winOrder, winId));
        }

        outcome
    }

    pub fn showPopoutViewport(
        ctx: &egui::Context,
        viewportIdSalt: &str,
        title: &str,
        defaultSize: [f32; 2],
        tokens: Tokens,
        mut addContents: impl FnMut(&egui::Context, &mut Ui),
    ) -> bool {
        let screen = ctx.content_rect();
        let minW = (screen.width() * 0.24).clamp(280.0, 420.0);
        let minH = (screen.height() * 0.22).clamp(180.0, 280.0);
        let defW = defaultSize[0].max(minW);
        let defH = defaultSize[1].max(minH);

        let vid = ViewportId::from_hash_of(viewportIdSalt);
        let builder = ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([defW, defH])
            .with_min_inner_size([minW, minH]);

        let mut closeRequested = false;
        ctx.show_viewport_immediate(vid, builder, |vui, _class| {
            let vctx = vui.ctx().clone();
            if vctx.input(|i| i.viewport().close_requested()) {
                closeRequested = true;
            }
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(tokens.panelBg).inner_margin(Margin::same(10)))
                .show(vui, |ui| {
                    ui.set_width(ui.available_width());
                    addContents(&vctx, ui);
                });
        });
        closeRequested
    }
}

fn dialogFrame(tokens: Tokens, m: UiMetrics, compact: bool) -> egui::Frame {
    let a = if tokens.dark { alphaLevel(15) } else { 255 };
    let margin = if compact {
        Margin::symmetric((m.x * 2.5).round() as i8, (m.x * 2.0).round() as i8)
    } else {
        Margin::symmetric((m.x * 3.5).round() as i8, (m.x * 3.0).round() as i8)
    };
    egui::Frame::new()
        .fill(Color32::from_rgba_unmultiplied(
            tokens.panelBg.r(),
            tokens.panelBg.g(),
            tokens.panelBg.b(),
            a,
        ))
        .stroke(Stroke::new(1.0, tokens.border))
        .corner_radius(CornerRadius::same(m.radius.saturating_add(2)))
        .inner_margin(margin)
        .shadow(egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(
                0,
                0,
                0,
                alphaLevel(if tokens.dark { 7 } else { 3 }),
            ),
        })
}

fn hairlineDivider(ui: &mut Ui, tokens: Tokens) {
    let rect = ui.available_rect_before_wrap();
    let y = rect.top().round() + 0.5;
    ui.painter().line_segment(
        [pos2(rect.left(), y), pos2(rect.right(), y)],
        Stroke::new(1.0, tokens.borderSubtle),
    );
}

fn primaryBtn(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    label: &str,
    icon: Option<SvgIcon>,
    busy: bool,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let ink = if enabled { tokens.onAccent() } else { tokens.textMuted };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), fonts::semiboldId(m.fontSz), ink);
    let leadW = if busy || icon.is_some() { m.ctrlH * 0.65 } else { 0.0 };
    let w = (m.padX * 3.0 + leadW + galley.size().x).max(m.ctrlH * 3.6);
    let (rect, mut resp) = ui.allocate_exact_size(vec2(w, m.ctrlH), Sense::click());
    if enabled {
        resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    let (fill, stroke) = if !enabled {
        (tokens.surfaceStep(12, 14), Stroke::new(1.0, tokens.border))
    } else if resp.is_pointer_button_down_on() {
        (tokens.accentStep(12), Stroke::NONE)
    } else if resp.hovered() {
        (tokens.accentStep(14), Stroke::new(1.0, tokens.accent))
    } else {
        (tokens.accent, Stroke::NONE)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(m.radius), fill);
    if stroke != Stroke::NONE {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(m.radius),
            stroke,
            egui::StrokeKind::Inside,
        );
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.5),
            CornerRadius::same(m.radius.saturating_add(1)),
            Stroke::new(2.0, tokens.textPrimary),
            egui::StrokeKind::Outside,
        );
    }

    let contentW = leadW + galley.size().x;
    let mut x = rect.center().x - contentW * 0.5;
    if busy {
        let t = ui.ctx().input(|i| i.time) as f32;
        let center = pos2(x + m.iconS * 0.5, rect.center().y);
        let rad = m.iconS * 0.4;
        let mut pts = Vec::with_capacity(13);
        for k in 0..=12 {
            let ang = t * 5.0 + (k as f32 / 12.0) * std::f32::consts::PI * 1.45;
            pts.push(pos2(center.x + rad * ang.cos(), center.y + rad * ang.sin()));
        }
        ui.painter().add(egui::Shape::line(pts, Stroke::new(1.6, ink)));
        ui.ctx().request_repaint();
        x += leadW;
    } else if let Some(ico) = icon {
        paintSvg(
            ui.painter(),
            Rect::from_center_size(pos2(x + m.iconS * 0.5, rect.center().y), vec2(m.iconS, m.iconS)),
            ico,
            ink,
        );
        x += leadW;
    }
    ui.painter().galley(
        pos2(x, uiKit::textCenterY(rect, galley.size().y)),
        galley,
        ink,
    );
    resp
}
