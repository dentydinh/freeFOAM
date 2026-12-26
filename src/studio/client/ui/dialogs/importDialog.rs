use crate::net::{CadImportRequest, CadProbeInfo};
use crate::ui::dialogs::{DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::fonts;
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::{Tokens, WorkspaceTab};
use crate::ui::uiKit::{self, BannerKind, ChipTone, UiDensity, UiMetrics};
use egui::{Align, Layout, RichText};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportMode {
    Append,
    Overwrite,
}

impl ImportMode {
    pub fn asStr(self) -> &'static str {
        match self {
            Self::Append => "append",
            Self::Overwrite => "overwrite",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportUnit {
    Auto,
    Mm,
    Cm,
    Meters,
    Inches,
    Feet,
    Custom,
}

impl ImportUnit {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Mm => "mm (×0.001)",
            Self::Cm => "cm (×0.01)",
            Self::Meters => "m (1:1)",
            Self::Inches => "in (×0.0254)",
            Self::Feet => "ft (×0.3048)",
            Self::Custom => "Custom",
        }
    }

    pub fn modeStr(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::Meters => "m",
            Self::Inches => "in",
            Self::Feet => "ft",
            Self::Custom => "custom",
        }
    }

    pub fn scaleFactor(self, customScale: f64, probeSuggested: f64) -> f64 {
        match self {
            Self::Auto => probeSuggested.max(1e-9),
            Self::Mm => 0.001,
            Self::Cm => 0.01,
            Self::Meters => 1.0,
            Self::Inches => 0.0254,
            Self::Feet => 0.3048,
            Self::Custom => customScale.max(1e-9),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TessQuality {
    Coarse,
    Standard,
    Fine,
}

impl TessQuality {
    pub fn label(self) -> &'static str {
        match self {
            Self::Coarse => "Coarse (Fast)",
            Self::Standard => "Standard",
            Self::Fine => "Fine (Dense)",
        }
    }

    pub fn angleDeg(self) -> f64 {
        match self {
            Self::Coarse => 25.0,
            Self::Standard => 15.0,
            Self::Fine => 8.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginAlign {
    Keep,
    Center,
    MinZ,
}

impl OriginAlign {
    pub fn label(self) -> &'static str {
        match self {
            Self::Keep => "Keep Original",
            Self::Center => "Center at (0,0,0)",
            Self::MinZ => "Seat Min-Z = 0",
        }
    }

    pub fn asStr(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Center => "center",
            Self::MinZ => "minZ",
        }
    }
}

pub struct PreImportState {
    pub paths: Vec<String>,
    pub displayName: String,
    pub existingBodies: usize,
    pub importMode: ImportMode,
    pub clearOldCache: bool,
    pub probing: bool,
    pub probe: Option<CadProbeInfo>,
    pub probeError: Option<String>,
    pub unit: ImportUnit,
    pub customScale: f64,
    pub tessQuality: TessQuality,
    pub featureAngleDeg: f64,
    pub keepStlSolids: bool,
    pub originAlign: OriginAlign,
}

impl PreImportState {
    pub fn new(paths: Vec<String>, displayName: String, existingBodies: usize) -> Self {
        let isStl = paths
            .first()
            .and_then(|p| std::path::Path::new(p).extension())
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("stl"));
        Self {
            paths,
            displayName,
            existingBodies,
            importMode: if existingBodies > 0 {
                ImportMode::Append
            } else {
                ImportMode::Overwrite
            },
            clearOldCache: false,
            probing: true,
            probe: None,
            probeError: None,
            unit: if isStl { ImportUnit::Mm } else { ImportUnit::Auto },
            customScale: 0.001,
            tessQuality: TessQuality::Standard,
            featureAngleDeg: 35.0,
            keepStlSolids: true,
            originAlign: OriginAlign::Keep,
        }
    }

    pub fn applyProbe(&mut self, info: CadProbeInfo) {
        self.probing = false;
        self.probeError = None;
        if info.isStl {
            self.unit = match info.suggestedUnit.as_str() {
                "mm" => ImportUnit::Mm,
                "cm" => ImportUnit::Cm,
                "in" => ImportUnit::Inches,
                "ft" => ImportUnit::Feet,
                _ => ImportUnit::Meters,
            };
            self.keepStlSolids = info.solidNames.len() > 1 || info.fileCount > 1;
        } else {
            self.unit = ImportUnit::Auto;
        }
        self.probe = Some(info);
    }

    pub fn buildRequest(&self, cacheDir: String) -> CadImportRequest {
        let suggested = self.probe.as_ref().map_or(1.0, |p| p.suggestedScale);
        let isStl = self.probe.as_ref().is_some_and(|p| p.isStl);
        let effectiveUnit = if isStl && self.unit == ImportUnit::Auto {
            ImportUnit::Mm
        } else {
            self.unit
        };
        CadImportRequest {
            paths: self.paths.clone(),
            displayName: self.displayName.clone(),
            cacheDir: cacheDir,
            unitMode: effectiveUnit.modeStr().to_string(),
            scale: effectiveUnit.scaleFactor(self.customScale, suggested),
            tessAngleDeg: self.tessQuality.angleDeg(),
            featureAngleDeg: self.featureAngleDeg,
            keepStlSolids: self.keepStlSolids,
            originMode: self.originAlign.asStr().to_string(),
            importMode: self.importMode.asStr().to_string(),
            clearCache: self.importMode == ImportMode::Overwrite && self.clearOldCache,
        }
    }
}

pub enum PreImportAction {
    None,
    Cancel,
    Confirm,
}

pub fn showPreImportDialog(
    ctx: &egui::Context,
    tokens: Tokens,
    state: &mut PreImportState,
) -> PreImportAction {
    let subtitle = if state.existingBodies > 0 {
        format!(
            "Convert to OpenFOAM SI Meters (m) · Scene currently has {} body(ies)",
            state.existingBodies
        )
    } else {
        "Convert CAD / STL geometry to OpenFOAM SI Meters (m)".to_string()
    };

    let primaryLbl = if state.existingBodies > 0 && state.importMode == ImportMode::Append {
        "Append to Scene (m)"
    } else {
        "Import into Scene (m)"
    };

    let screen = ctx.content_rect();
    let maxW = (screen.width() - 32.0).max(300.0);
    let maxH = (screen.height() - 140.0).max(200.0);

    let mut cfg = DialogShellConfig::modal("ff_pre_import", "Pre-Import Geometry", SvgIcon::Upload);
    cfg.subtitle = Some(&subtitle);
    cfg.width = (screen.width() * 0.48).clamp(560.0, 720.0).min(maxW);
    cfg.maxBodyHeight = (screen.height() * 0.58).clamp(240.0, 560.0).min(maxH);
    cfg.primaryLabel = primaryLbl;
    cfg.primaryIcon = Some(SvgIcon::Upload);
    cfg.primaryDisabled = state.probing;
    cfg.primaryDisabledReason = Some("Wait for geometry header probe to complete");

    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);

        let fileMb = state
            .probe
            .as_ref()
            .map(|p| p.fileSizeBytes as f64 / (1024.0 * 1024.0))
            .unwrap_or(0.0);
        let fmtTag = state
            .probe
            .as_ref()
            .map(|p| p.format.as_str())
            .unwrap_or("Inspecting...");

        uiKit::card(ui, tokens, |ui| {
            uiKit::row(ui, UiDensity::Form, |ui, fm| {
                ui.label(fonts::semibold(&state.displayName, fm.fontSz, tokens.textPrimary));
                uiKit::chip(ui, tokens, fm, fmtTag, ChipTone::Accent);
                if state.paths.len() > 1 {
                    uiKit::chip(
                        ui,
                        tokens,
                        fm,
                        &format!("{} files", state.paths.len()),
                        ChipTone::Custom(WorkspaceTab::Simulation.accent(tokens.dark)),
                    );
                }
                if fileMb > 0.0 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        uiKit::monoChip(ui, tokens, fm, &format!("{fileMb:.2} MB"));
                    });
                }
            });
        });

        if state.probing {
            uiKit::row(ui, UiDensity::Form, |ui, fm| {
                ui.add(egui::Spinner::new().size(fm.iconS).color(tokens.accent));
                uiKit::rowLabel(
                    ui,
                    tokens,
                    fm,
                    "Probing CAD units & STL topology on freeFOAMEngine...",
                    tokens.textMuted,
                    false,
                    false,
                    false,
                );
            });
        } else if let Some(ref err) = state.probeError {
            uiKit::statusBanner(ui, tokens, BannerKind::Warn, "Probe Warning", Some(err));
        }

        if state.existingBodies > 0 {
            uiKit::sectionHeader(ui, tokens, SvgIcon::Layers, "SCENE TARGET & CACHE MODE");
            ui.columns(2, |cols| {
                if uiKit::radioCard(
                    &mut cols[0],
                    tokens,
                    state.importMode == ImportMode::Append,
                    SvgIcon::FilePlus,
                    "Append (Add Body)",
                    "Keep existing bodies & Named Patches; add new cache entry",
                ) {
                    state.importMode = ImportMode::Append;
                }
                if uiKit::radioCard(
                    &mut cols[1],
                    tokens,
                    state.importMode == ImportMode::Overwrite,
                    SvgIcon::RefreshCw,
                    "Overwrite Scene",
                    "Replace all existing bodies with this import",
                ) {
                    state.importMode = ImportMode::Overwrite;
                }
            });
            if state.importMode == ImportMode::Overwrite {
                uiKit::row(ui, UiDensity::Form, |ui, fm| {
                    if uiKit::toggleChip(
                        ui,
                        tokens,
                        fm,
                        "Purge Old Cache",
                        state.clearOldCache,
                        tokens.warn,
                        "Also purge previous .brep/.smb/.cadm files in case cache",
                    )
                    .clicked()
                    {
                        state.clearOldCache = !state.clearOldCache;
                    }
                    uiKit::rowLabel(
                        ui,
                        tokens,
                        fm,
                        "Remove previous .brep/.smb/.cadm files in case cache",
                        tokens.textMuted,
                        false,
                        false,
                        false,
                    );
                });
            }
        }

        if let Some(ref probe) = state.probe
            && probe.isStl
        {
            let (kind, title, detail) = if probe.watertight {
                (
                    BannerKind::Ok,
                    format!(
                        "Watertight Closed Solid ({} shell{})",
                        probe.connectedShells,
                        if probe.connectedShells == 1 { "" } else { "s" }
                    ),
                    format!(
                        "0 open edges · 0 non-manifold · {} {} STL · {} tris",
                        if probe.isMultiSolid { "Multi-Solid" } else { "Single-Solid" },
                        if probe.isAscii { "ASCII" } else { "Binary" },
                        probe.triCount
                    ),
                )
            } else {
                (
                    BannerKind::Warn,
                    format!(
                        "Open / Non-Watertight STL ({} open edges · {} non-manifold)",
                        probe.openEdges, probe.nonManifoldEdges
                    ),
                    format!(
                        "{} shell(s) · {} tris — check gaps before snappyHexMesh",
                        probe.connectedShells, probe.triCount
                    ),
                )
            };
            uiKit::statusBanner(ui, tokens, kind, &title, Some(&detail));

            if !probe.solidNames.is_empty() {
                let preview: String = probe
                    .solidNames
                    .iter()
                    .take(8)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ");
                let suffix = if probe.solidNames.len() > 8 {
                    format!(" (+{} more)", probe.solidNames.len() - 8)
                } else {
                    String::new()
                };
                ui.label(
                    RichText::new(format!("Detected patches: {preview}{suffix}"))
                        .size(m.fontSz * 0.88)
                        .color(tokens.accent),
                );
            }
        }

        uiKit::sectionHeader(ui, tokens, SvgIcon::Ruler, "OPENFOAM SI UNITS (METERS)");
        uiKit::card(ui, tokens, |ui| {
            let isStl = state.probe.as_ref().is_some_and(|p| p.isStl);
            let detectedUnit = state
                .probe
                .as_ref()
                .map(|p| p.detectedUnit.as_str())
                .unwrap_or("unknown");
            let suggestedScale = state.probe.as_ref().map_or(1.0, |p| p.suggestedScale);
            let effectiveScale = state.unit.scaleFactor(state.customScale, suggestedScale);

            uiKit::formGrid(ui, "ff_pre_import_units_grid", |ui| {
                if !isStl {
                    let detTxt = match detectedUnit {
                        "mm" => "Millimeters (mm) -> auto x0.001 to m",
                        "cm" => "Centimeters (cm) -> auto x0.01 to m",
                        "m" => "Meters (m) -> 1:1 SI",
                        "in" => "Inches (in) -> auto x0.0254 to m",
                        "ft" => "Feet (ft) -> auto x0.3048 to m",
                        _ => "Unknown header unit (OCCT default -> m)",
                    };
                    uiKit::formRowReadonly(
                        ui,
                        tokens,
                        "Detected Header",
                        detTxt,
                        Some(tokens.ok),
                        false,
                    );
                }

                uiKit::formRow(ui, tokens, "Source Unit", "", |ui, fm| {
                    let choices: &[ImportUnit] = if isStl {
                        &[
                            ImportUnit::Mm,
                            ImportUnit::Cm,
                            ImportUnit::Meters,
                            ImportUnit::Inches,
                            ImportUnit::Custom,
                        ]
                    } else {
                        &[
                            ImportUnit::Auto,
                            ImportUnit::Mm,
                            ImportUnit::Meters,
                            ImportUnit::Inches,
                            ImportUnit::Custom,
                        ]
                    };
                    for &u in choices {
                        if uiKit::toggleChip(
                            ui,
                            tokens,
                            fm,
                            u.label(),
                            state.unit == u,
                            tokens.accent,
                            "",
                        )
                        .clicked()
                        {
                            state.unit = u;
                        }
                    }
                });

                if state.unit == ImportUnit::Custom {
                    uiKit::formRowF64(
                        ui,
                        tokens,
                        "Scale Factor",
                        &mut state.customScale,
                        0.0001,
                        1e-6..=1000.0,
                        "x",
                        "Custom multiplier converting source length units to meters (m)",
                    );
                }

                if let Some(ref probe) = state.probe
                    && probe.hasBbox
                {
                    let dx = (probe.bboxMax[0] - probe.bboxMin[0]) as f64;
                    let dy = (probe.bboxMax[1] - probe.bboxMin[1]) as f64;
                    let dz = (probe.bboxMax[2] - probe.bboxMin[2]) as f64;
                    uiKit::formRowReadonly(
                        ui,
                        tokens,
                        "Raw Size",
                        &format!("{dx:.3} x {dy:.3} x {dz:.3}"),
                        Some(tokens.textMuted),
                        true,
                    );
                    uiKit::formRowReadonly(
                        ui,
                        tokens,
                        "SI Output (m)",
                        &format!(
                            "{:.4} x {:.4} x {:.4} m",
                            dx * effectiveScale,
                            dy * effectiveScale,
                            dz * effectiveScale
                        ),
                        Some(tokens.accent),
                        true,
                    );
                }
            });
        });

        uiKit::sectionHeader(ui, tokens, SvgIcon::Cog, "TESSELLATION & ORIGIN ALIGNMENT");
        uiKit::card(ui, tokens, |ui| {
            let isStl = state.probe.as_ref().is_some_and(|p| p.isStl);
            uiKit::formGrid(ui, "ff_pre_import_opts_grid", |ui| {
                if isStl {
                    uiKit::formRowCheckbox(
                        ui,
                        tokens,
                        "Solid Regions",
                        &mut state.keepStlSolids,
                        "Preserve multi-solid / multi-file STL names as Named Patches",
                    );
                    if !state.keepStlSolids {
                        uiKit::formRowF64(
                            ui,
                            tokens,
                            "Feature Angle",
                            &mut state.featureAngleDeg,
                            0.5,
                            5.0..=85.0,
                            "deg",
                            "Crease angle threshold used to split single-solid STL into selectable faces",
                        );
                    }
                } else {
                    uiKit::formRow(ui, tokens, "Tessellation", "", |ui, fm| {
                        let items = [
                            (TessQuality::Coarse, TessQuality::Coarse.label()),
                            (TessQuality::Standard, TessQuality::Standard.label()),
                            (TessQuality::Fine, TessQuality::Fine.label()),
                        ];
                        uiKit::segmentedTabs(ui, tokens, fm, &items, &mut state.tessQuality, false);
                    });
                }

                uiKit::formRow(ui, tokens, "Origin Alignment", "", |ui, fm| {
                    let items = [
                        (OriginAlign::Keep, OriginAlign::Keep.label()),
                        (OriginAlign::Center, OriginAlign::Center.label()),
                        (OriginAlign::MinZ, OriginAlign::MinZ.label()),
                    ];
                    uiKit::segmentedTabs(ui, tokens, fm, &items, &mut state.originAlign, false);
                });
            });
        });
    });

    match outcome {
        DialogOutcome::Apply => PreImportAction::Confirm,
        DialogOutcome::Cancel | DialogOutcome::Closed => PreImportAction::Cancel,
        _ => PreImportAction::None,
    }
}
