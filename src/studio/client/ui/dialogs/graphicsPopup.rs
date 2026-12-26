use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::settings::{
    GpuDiagnosticsSnapshot, GraphicsBackendPref, GraphicsPowerPref, GraphicsPresentMode,
    GraphicsSettings, InteractiveEdgeMode, LightingMode,
};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::Tokens;
use crate::ui::uiKit::{self, BannerKind, ChipTone, DropdownWidth, UiDensity, UiMetrics};
use egui::{RichText, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GraphicsTab {
    #[default]
    Rendering,
    Diagnostics,
}

#[derive(Default)]
pub struct GraphicsPopupEvents {
    pub changed: bool,
    pub restoredDefaults: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn showGraphicsPopup(
    ctx: &egui::Context,
    tokens: Tokens,
    open: &mut bool,
    activeTab: &mut GraphicsTab,
    graphics: &mut GraphicsSettings,
    bootGraphics: &GraphicsSettings,
    diag: &GpuDiagnosticsSnapshot,
    uploadedVramBytes: usize,
    uploadedTris: usize,
    uploadedEdges: usize,
    frameMs: f32,
) -> GraphicsPopupEvents {
    let mut ev = GraphicsPopupEvents::default();
    if !*open {
        return ev;
    }

    let screen = ctx.content_rect();
    let mut cfg = DialogShellConfig::modal(
        "ff_graphics_perf_dialog",
        "Graphics Performance (wgpu)",
        SvgIcon::Cpu,
    );
    cfg.subtitle = Some("Real-time 3D Viewport Acceleration & Hardware Diagnostics");
    cfg.width = (screen.width() * 0.44).clamp(520.0, 680.0);
    cfg.maxBodyHeight = (screen.height() * 0.62).clamp(360.0, 560.0);
    cfg.primaryLabel = "Close";
    cfg.showCancel = false;
    cfg.extraLabel = Some("Restore Defaults");

    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);

        uiKit::segmentedTabs(
            ui,
            tokens,
            m,
            &[
                (GraphicsTab::Rendering, "Rendering & Performance"),
                (GraphicsTab::Diagnostics, "Device & Diagnostics"),
            ],
            activeTab,
            true,
        );
        ui.add_space(m.gapY * 1.2);

        match *activeTab {
            GraphicsTab::Rendering => {
                renderPerformanceTab(ui, tokens, m, graphics, bootGraphics, diag, &mut ev);
            }
            GraphicsTab::Diagnostics => {
                renderDiagnosticsTab(
                    ui,
                    tokens,
                    m,
                    diag,
                    uploadedVramBytes,
                    uploadedTris,
                    uploadedEdges,
                    frameMs,
                );
            }
        }
    });

    match outcome {
        DialogOutcome::Apply | DialogOutcome::Cancel | DialogOutcome::Closed => {
            *open = false;
        }
        DialogOutcome::Extra => {
            *graphics = GraphicsSettings::default();
            ev.changed = true;
            ev.restoredDefaults = true;
        }
        DialogOutcome::None | DialogOutcome::TogglePopout | DialogOutcome::FooterAction(_) => {}
    }
    ev
}

fn renderPerformanceTab(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    graphics: &mut GraphicsSettings,
    bootGraphics: &GraphicsSettings,
    diag: &GpuDiagnosticsSnapshot,
    ev: &mut GraphicsPopupEvents,
) {
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Layers, "Runtime Viewport Controls");
        uiKit::formGrid(ui, "ff_gfx_runtime_grid", |ui| {
            uiKit::formRow(
                ui,
                tokens,
                "Anti-Aliasing (MSAA)",
                "Offscreen 3D viewport multisampling (instant rebuild)",
                |ui, rm| {
                    let mut msaaIdx = if graphics.msaaSamples >= 4 && diag.supportsMsaa4 {
                        1u8
                    } else {
                        0u8
                    };
                    let items: &[(u8, &str)] = if diag.supportsMsaa4 {
                        &[(0, "1x (Off)"), (1, "4x MSAA")]
                    } else {
                        &[(0, "1x (Only Supported)")]
                    };
                    if uiKit::segmentedTabs(ui, tokens, rm, items, &mut msaaIdx, false) {
                        graphics.msaaSamples = if msaaIdx == 1 { 4 } else { 1 };
                        ev.changed = true;
                    }
                },
            );

            uiKit::formRow(
                ui,
                tokens,
                "Viewport Render Scale",
                "Offscreen 3D resolution scale (Nearest at 100%, Linear when < 100%)",
                |ui, rm| {
                    let mut scaleIdx: u8 = if graphics.renderScale < 0.625 {
                        0
                    } else if graphics.renderScale < 0.875 {
                        1
                    } else {
                        2
                    };
                    if uiKit::segmentedTabs(
                        ui,
                        tokens,
                        rm,
                        &[(0, "50%"), (1, "75%"), (2, "100%")],
                        &mut scaleIdx,
                        false,
                    ) {
                        graphics.renderScale = match scaleIdx {
                            0 => 0.5,
                            1 => 0.75,
                            _ => 1.0,
                        };
                        ev.changed = true;
                    }
                },
            );

            uiKit::formRow(
                ui,
                tokens,
                "Interactive Edges",
                "Control wireframe/B-Rep edge drawing during camera orbit/pan/zoom",
                |ui, rm| {
                    if let Some(nextMode) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        rm,
                        "ff_gfx_edge_mode_dd",
                        graphics.interactiveEdgeMode,
                        &InteractiveEdgeMode::ALL,
                        InteractiveEdgeMode::label,
                        DropdownWidth::FitContent {
                            maxW: rm.ctrlH * 10.0,
                        },
                    ) {
                        graphics.interactiveEdgeMode = nextMode;
                        ev.changed = true;
                    }
                },
            );

            if graphics.interactiveEdgeMode == InteractiveEdgeMode::Auto {
                if uiKit::formRowUsize(
                    ui,
                    tokens,
                    "Edge Hide Threshold",
                    &mut graphics.edgeHideThreshold,
                    100_000..=20_000_000,
                    " verts",
                    "Hide edges during orbit when total edge vertices exceed threshold",
                ) {
                    ev.changed = true;
                }
            }

            if uiKit::formRowCheckbox(
                ui,
                tokens,
                "Dynamic Nav Scale",
                &mut graphics.interactiveScaleDrop,
                "Temporarily lower render scale while orbiting/panning",
            ) {
                ev.changed = true;
            }

            uiKit::formRow(
                ui,
                tokens,
                "Shading / Lighting",
                "Switch between 3-point studio PBR lighting and fast flat shading",
                |ui, rm| {
                    if uiKit::segmentedTabs(
                        ui,
                        tokens,
                        rm,
                        &[
                            (LightingMode::StudioPbr, LightingMode::StudioPbr.label()),
                            (LightingMode::FastFlat, LightingMode::FastFlat.label()),
                        ],
                        &mut graphics.lightingMode,
                        false,
                    ) {
                        ev.changed = true;
                    }
                },
            );
        });
    });

    ui.add_space(m.gapY);

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Server, "Startup / Hardware Pipeline");
        if graphics.requiresRestartComparedTo(bootGraphics) {
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Warn,
                "Restart required",
                Some("Backend, adapter preference, VSync, or frame latency changes apply on next launch."),
            );
            ui.add_space(m.gapY * 0.6);
        }
        uiKit::formGrid(ui, "ff_gfx_startup_grid", |ui| {
            uiKit::formRow(
                ui,
                tokens,
                "Graphics Backend",
                "Preferred wgpu hardware backend on startup",
                |ui, rm| {
                    if let Some(nextB) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        rm,
                        "ff_gfx_backend_dd",
                        graphics.backendPref,
                        &GraphicsBackendPref::ALL,
                        GraphicsBackendPref::label,
                        DropdownWidth::FitContent {
                            maxW: rm.ctrlH * 10.0,
                        },
                    ) {
                        graphics.backendPref = nextB;
                        ev.changed = true;
                    }
                },
            );

            uiKit::formRow(
                ui,
                tokens,
                "Adapter Preference",
                "Preferred GPU power class or CPU fallback on startup",
                |ui, rm| {
                    if let Some(nextP) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        rm,
                        "ff_gfx_power_dd",
                        graphics.powerPref,
                        &GraphicsPowerPref::ALL,
                        GraphicsPowerPref::label,
                        DropdownWidth::FitContent {
                            maxW: rm.ctrlH * 11.5,
                        },
                    ) {
                        graphics.powerPref = nextP;
                        ev.changed = true;
                    }
                },
            );

            uiKit::formRow(
                ui,
                tokens,
                "Present Mode (VSync)",
                "Swapchain presentation timing policy",
                |ui, rm| {
                    if let Some(nextPm) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        rm,
                        "ff_gfx_present_dd",
                        graphics.presentMode,
                        &GraphicsPresentMode::ALL,
                        GraphicsPresentMode::label,
                        DropdownWidth::FitContent {
                            maxW: rm.ctrlH * 11.5,
                        },
                    ) {
                        graphics.presentMode = nextPm;
                        ev.changed = true;
                    }
                },
            );

            uiKit::formRow(
                ui,
                tokens,
                "Max Frame Latency",
                "Swapchain queued frames in flight (1 = lowest latency)",
                |ui, rm| {
                    let mut lat = graphics.maxFrameLatency.clamp(1, 2);
                    if uiKit::segmentedTabs(
                        ui,
                        tokens,
                        rm,
                        &[(1usize, "1 Frame"), (2usize, "2 Frames")],
                        &mut lat,
                        false,
                    ) {
                        graphics.maxFrameLatency = lat;
                        ev.changed = true;
                    }
                },
            );
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn renderDiagnosticsTab(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    diag: &GpuDiagnosticsSnapshot,
    uploadedVramBytes: usize,
    uploadedTris: usize,
    uploadedEdges: usize,
    frameMs: f32,
) {
    let toneCol = match diag.activeDeviceKind {
        0 => tokens.ok,
        1 => tokens.accent,
        _ => tokens.warn,
    };

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Cpu, "Active Adapter");
        uiKit::formGrid(ui, "ff_gfx_active_adapter_grid", |ui| {
            uiKit::formRowReadonly(ui, tokens, "Video Card", &diag.activeName, Some(toneCol), false);
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Device Type / Backend",
                &format!("{} · {}", diag.activeDeviceType, diag.activeBackend),
                None,
                false,
            );
            let driverLine = if diag.activeDriverInfo.is_empty() {
                diag.activeDriver.clone()
            } else {
                format!("{} ({})", diag.activeDriver, diag.activeDriverInfo)
            };
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Driver",
                if driverLine.is_empty() { "—" } else { &driverLine },
                None,
                true,
            );
            uiKit::formRowReadonly(
                ui,
                tokens,
                "PCI Vendor / Device",
                &format!("0x{:04X} / 0x{:04X}", diag.activeVendor, diag.activeDevice),
                None,
                true,
            );
        });
    });

    ui.add_space(m.gapY);

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Activity, "Hardware Limits & Live Telemetry");
        let fps = if frameMs > 0.01 { 1000.0 / frameMs } else { 0.0 };
        uiKit::formGrid(ui, "ff_gfx_limits_grid", |ui| {
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Max Buffer Size",
                &format!("{:.0} MB", diag.maxBufferSize as f64 / (1024.0 * 1024.0)),
                None,
                true,
            );
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Max 2D Texture",
                &format!("{} px", diag.maxTextureDimension2d),
                None,
                true,
            );
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Max Storage Binding",
                &format!(
                    "{:.0} MB",
                    diag.maxStorageBufferBindingSize as f64 / (1024.0 * 1024.0)
                ),
                None,
                true,
            );
            uiKit::formRowReadonly(
                ui,
                tokens,
                "MSAA Support",
                if diag.supportsMsaa4 { "1x, 4x" } else { "1x" },
                None,
                true,
            );
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Uploaded Scene VRAM",
                &format!(
                    "{:.2} MB ({uploadedTris} tris · {uploadedEdges} edges)",
                    uploadedVramBytes as f64 / (1024.0 * 1024.0)
                ),
                None,
                true,
            );
            uiKit::formRowReadonly(
                ui,
                tokens,
                "Last Frame Time",
                &format!("{frameMs:.2} ms ({fps:.0} FPS)"),
                None,
                true,
            );
        });
    });

    ui.add_space(m.gapY);

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(
            ui,
            tokens,
            SvgIcon::Server,
            &format!("Detected Adapters ({})", diag.availableAdapters.len()),
        );
        if diag.availableAdapters.is_empty() {
            ui.label(
                RichText::new("No adapter enumeration reported by wgpu.")
                    .size(m.fontSz)
                    .color(tokens.textMuted),
            );
        } else {
            for a in &diag.availableAdapters {
                uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                    let tone = if a.isActive {
                        ChipTone::Ok
                    } else {
                        ChipTone::Muted
                    };
                    let tag = if a.isActive { "ACTIVE" } else { "AVAIL" };
                    uiKit::chip(ui, tokens, rm, tag, tone);
                    let tip = format!(
                        "Driver: {} {} | PCI: 0x{:04X}:0x{:04X}",
                        a.driver, a.driverInfo, a.vendor, a.device
                    );
                    uiKit::rowLabel(
                        ui,
                        tokens,
                        rm,
                        &format!("{} [{} · {}]", a.name, a.deviceType, a.backend),
                        if a.isActive {
                            tokens.textPrimary
                        } else {
                            tokens.textMuted
                        },
                        a.isActive,
                        false,
                        false,
                    )
;
                    let _ = tip;
                });
            }
        }
    });
}
