use super::FreeFoamApp;
use crate::ui::meshPopup::MeshEditorTab;
use crate::ui::newCaseWizard::{WizardCreationMode, WizardStep};
use crate::ui::toolCommands::ToolPaletteTab;
use crate::ui::settings::SettingsCategory;
use crate::ui::theme::WorkspaceTab;
use egui::{ColorImage, ViewportCommand, vec2};
use freeFOAMProtocol::rpc::{
    CfDomainMode, CfMeshWorkflow, CfObjectKind, CfObjectRefinementConfig, Extrude2DMode, FlowDomainMode, GapMode, LayerThicknessModel, PatchRefinementConfig,
    RefinementBoxConfig, RefinementShape, RegionSeedConfig, SurfaceZoneRole, VolumeZoneRole,
};
use crate::ui::inspector::{InitEditorTab, InspectorTarget};
use freeFOAMProtocol::{
    BcParamValue, InitMethod, MesherKind, NamedPatchGroup, SetFieldRegionConfig, SetFieldShape,
};
use std::fs::{self, File};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const AUDIT_SCENES: [&str; 81] = [
    "01_main_dark_mesh_tree",
    "02_palette_cad",
    "03_palette_mesh",
    "04_snappy_unselected",
    "05_snappy_internal_base",
    "06_snappy_external_base",
    "07_snappy_refinements",
    "08_snappy_layers",
    "09_snappy_advanced",
    "10_cfmesh_setup_sizing",
    "11_cfmesh_setup_adv",
    "12_new_case_wizard_s2",
    "13_settings_appearance",
    "14_compact_1024x660",
    "15_main_light_mesh_tree",
    "16_snappy_light_unselected",
    "17_guide_overlay_dark",
    "18_guide_overlay_light",
    "19_snappy_gap_ami",
    "20_snappy_extrude_2d",
    "21_cfmesh_unselected",
    "22_cfmesh_external_sizing",
    "23_cfmesh_refinements_aniso",
    "24_cfmesh_layers_adv",
    "25_cfmesh_advanced",
    "26_physics_tree",
    "27_physics_material_lib",
    "28_physics_init_potential",
    "29_physics_setfields",
    "30_solve_control_tree",
    "31_solve_control_dict",
    "32_solve_fvschemes",
    "33_solve_fvsolution",
    "34_run_function_objects",
    "35_solver_residual",
    "36_run_parallel",
    "37_run_reconstruct",
    "38_cad_toolbox_edit",
    "39_cad_toolbox_prepare",
    "40_cad_pull_gizmo_dim",
    "41_cad_move_gizmo_hud",
    "42_cad_enclosure_preview",
    "43_cad_split_plane_preview",
    "44_cad_check_geom_mass",
    "45_cad_sketch_2d_plane",
    "46_cad_sketch_revolve",
    "47_cad_insert_primitives",
    "48_cad_pattern_circular",
    "49_cad_multibody_interference",
    "50_cad_palette_selection_icons",
    "51_cad_palette_view_icons",
    "52_palette_compass_oyz",
    "53_palette_sketch_osnap",
    "54_palette_geometry_prepare",
    "55_palette_tools_settings_grid",
    "56_sketch_canvas_live_dims",
    "57_sketch_auto_surface_tree",
    "58_pull_surface_mini_toolbar",
    "59_move_6dof_handle_arcs",
    "60_context_menu_viewport_empty",
    "61_context_menu_viewport_face",
    "68_p59_residuals_matte_gray",
    "69_p59_processes_mpi_grouped",
    "70_p59_hot_tune_tree_lock",
    "71_p59_testcase_studio_view",
    "72_p60_sketch_hud_and_dims",
    "73_p60_sketch_osnap_guides_shaded_loop",
    "74_p62_titlebar_c1_dark",
    "75_p62_titlebar_c1_light",
    "76_p63_case_bar_closed_dark",
    "77_p63_case_flyout_open_dark",
    "78_p63_case_flyout_open_light",
    "79_p64_bottom_bar_closed_dark",
    "80_p64_case_flyout_flush_dark",
    "81_p64_mouse_popover_dark",
    "82_p64_case_flyout_flush_light",
    "83_p66_wsl_console_light_ansi",
    "84_p66_wsl_console_dark_ansi",
    "85_showcase_named_patch_dialog",
    "86_showcase_mesh_slice_checkmesh",
    "87_showcase_residuals_monitor",
];

pub struct UiAuditRunner {
    outDir: PathBuf,
    selectedSteps: Vec<usize>,
    step: usize,
    configuredStep: Option<usize>,
    settleFrames: u8,
    sliceRequested: bool,
    pending: Option<Arc<AtomicBool>>,
    originalDark: bool,
    done: bool,
}

impl UiAuditRunner {
    pub fn fromEnv(originalDark: bool) -> Option<Self> {
        let dir = std::env::var("FREEFOAM_UI_AUDIT_DIR").ok()?;
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            return None;
        }
        let outDir = PathBuf::from(trimmed);
        let _ = fs::create_dir_all(&outDir);
        let filterRaw = std::env::var("FREEFOAM_UI_AUDIT_SCENES").unwrap_or_default();
        let filters: Vec<String> = filterRaw
            .split(',')
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect();
        let selectedSteps: Vec<usize> = if filters.is_empty() {
            (0..AUDIT_SCENES.len()).collect()
        } else {
            AUDIT_SCENES
                .iter()
                .enumerate()
                .filter(|(_, name)| {
                    let low = name.to_ascii_lowercase();
                    filters.iter().any(|f| low.contains(f))
                })
                .map(|(i, _)| i)
                .collect()
        };
        Some(Self {
            outDir,
            selectedSteps,
            step: 0,
            configuredStep: None,
            settleFrames: 0,
            sliceRequested: false,
            pending: None,
            originalDark,
            done: false,
        })
    }
}

fn writeColorImagePng(path: &Path, img: &ColorImage) -> Result<(), String> {
    let file = File::create(path).map_err(|e| e.to_string())?;
    let w = BufWriter::new(file);
    let width = img.resolution()[0] as u32;
    let height = img.resolution()[1] as u32;
    let mut encoder = png::Encoder::new(w, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    let mut rgba = Vec::with_capacity(img.pixels().len() * 4);
    for px in img.pixels() {
        rgba.extend_from_slice(&px.to_array());
    }
    writer.write_image_data(&rgba).map_err(|e| e.to_string())
}

fn formatShowcaseCheckMeshAnsi(logPath: &Path) -> String {
    let mut out = String::from(
        "\x1b[1;32mfreeFOAM\x1b[0m$ \x1b[1;36mcheckMesh -allGeometry -allTopology\x1b[0m\r\n",
    );
    let Ok(content) = fs::read_to_string(logPath) else {
        out.push_str("\x1b[33m[log.checkMesh not found]\x1b[0m\r\n");
        return out;
    };
    let mut kept = Vec::new();
    for rawLine in content.lines() {
        let line = rawLine.trim();
        if line.is_empty() {
            continue;
        }
        let isKey = line.starts_with("cells:")
            || line.starts_with("Max aspect ratio")
            || line.starts_with("Mesh non-orthogonality")
            || line.starts_with("Max skewness")
            || line.contains("Mesh OK.");
        if isKey {
            kept.push(line.to_string());
        }
    }
    let startIdx = kept.len().saturating_sub(6);
    for line in &kept[startIdx..] {
        if line.contains("Mesh OK.") {
            out.push_str(&format!("\x1b[1;32m{line}\x1b[0m\r\n"));
        } else if line.contains("Failed ") || line.contains("***") {
            out.push_str(&format!("\x1b[1;33m{line}\x1b[0m\r\n"));
        } else if line.starts_with("Checking ") || line.starts_with("Mesh stats") {
            out.push_str(&format!("\x1b[1;36m{line}\x1b[0m\r\n"));
        } else {
            out.push_str(&format!("{line}\r\n"));
        }
    }
    out
}

fn loadSolverInfoTelemetry(
    datPath: &Path,
    telemetry: &mut Vec<freeFOAMProtocol::TelemetrySample>,
) {
    let Ok(content) = fs::read_to_string(datPath) else {
        return;
    };
    let mut colIndex: std::collections::BTreeMap<String, usize> =
        std::collections::BTreeMap::new();
    let mut fieldNames: Vec<String> = Vec::new();
    for rawLine in content.lines() {
        let trimmed = rawLine.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            let cols: Vec<&str> = rest.split_whitespace().collect();
            if cols.first().copied() == Some("Time") {
                colIndex.clear();
                fieldNames.clear();
                for (idx, col) in cols.iter().enumerate() {
                    colIndex.insert((*col).to_string(), idx);
                    if let Some(base) = col.strip_suffix("_initial") {
                        fieldNames.push(base.to_string());
                    }
                }
            }
            continue;
        }
        if fieldNames.is_empty() {
            continue;
        }
        let toks: Vec<&str> = trimmed.split_whitespace().collect();
        let Some(iterVal) = toks.first().and_then(|s| s.parse::<f64>().ok()) else {
            continue;
        };
        let mut residuals = Vec::new();
        for fname in &fieldNames {
            let initKey = format!("{fname}_initial");
            let finalKey = format!("{fname}_final");
            let initVal = colIndex
                .get(&initKey)
                .and_then(|&i| toks.get(i))
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.0);
            let Some(initial) = initVal else {
                continue;
            };
            let finalVal = colIndex
                .get(&finalKey)
                .and_then(|&i| toks.get(i))
                .and_then(|s| s.parse::<f64>().ok())
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(initial);
            residuals.push(freeFOAMProtocol::ResidualEntryDto {
                field: fname.clone(),
                initial,
                finalVal,
            });
        }
        if !residuals.is_empty() {
            telemetry.push(freeFOAMProtocol::TelemetrySample {
                iteration: iterVal,
                residuals,
                ..freeFOAMProtocol::TelemetrySample::default()
            });
        }
    }
}

impl FreeFoamApp {
    fn resetAuditOverlays(&mut self) {
        self.fileMenuOpen = false;
        self.activeDock = None;
        self.toolPalette.open = false;
        self.toolPalette.minimized = false;
        self.showMeshSetupWin = false;
        self.showSettingsWin = false;
        self.showGraphicsWin = false;
        self.newCaseWizard.open = false;
        self.remoteSyncDialog.open = false;
        self.screenCapture.open = false;
        self.preImport = None;
        self.openInspectors.clear();
        self.showInspectorWin = false;
        self.materialPopup.open = false;
        self.bcPopup.open = false;
        self.showCalculatorsWin = false;
        self.showPlotWin = false;
        self.showCaseBrowser = false;
        self.quickNamedPatch.open = false;
        self.section.enabled = false;
        self.wslConsole.expanded = false;
        self.showPtyBar = false;
        self.engineErrors.clear();
        self.errorToastUntil = None;
        self.cadTool.resetToSelect();
    }

    fn applyAuditScene(&mut self, ctx: &egui::Context, step: usize) -> u8 {
        self.resetAuditOverlays();
        egui::Popup::close_all(ctx);
        ctx.data_mut(|d| {
            d.remove_temp::<bool>(egui::Id::NULL.with("ffAuditOpenOsnap"));
            d.remove_temp::<bool>(egui::Id::NULL.with("ffAuditOpenMousePreset"));
            d.remove_temp::<egui::Pos2>(egui::Id::NULL.with("ffAuditViewportCtxPos"));
            d.remove_temp::<String>(egui::Id::NULL.with("ffAuditOpenSubMenu"));
        });
        match step {
            0 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.flowDomainMode = FlowDomainMode::Unselected;
                self.meshSetup.baseGridConfigured = false;
                self.treeState.meshOpen = true;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                8
            }
            1 => {
                self.settings.darkMode = true;
                self.treeState.meshOpen = false;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                8
            }
            2 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Tools;
                4
            }
            3 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.flowDomainMode = FlowDomainMode::Unselected;
                self.meshSetup.baseGridConfigured = false;
                self.meshSetup.extraRegions.clear();
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::BaseGrid;
                4
            }
            4 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.flowDomainMode = FlowDomainMode::Internal;
                self.recomputeDomainBoundsFromMode(true);
                self.autoPlaceLocationInMeshFromCad();
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::BaseGrid;
                4
            }
            5 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.flowDomainMode = FlowDomainMode::External;
                self.recomputeDomainBoundsFromMode(true);
                self.autoPlaceLocationInMeshFromCad();
                self.meshSetup.extraRegions = vec![RegionSeedConfig {
                    name: "battery_solid".to_string(),
                    point: [0.0, 0.0, 0.0],
                }];
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::BaseGrid;
                4
            }
            6 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.refinementBoxes = vec![
                    RefinementBoxConfig {
                        name: "wake_box".to_string(),
                        shape: RefinementShape::Box,
                        mode: "inside".to_string(),
                        level: 2,
                        minPt: [-0.2, -0.3, -0.2],
                        maxPt: [1.5, 0.3, 0.4],
                        radius: 0.1,
                        distanceM: 0.05,
                        zoneRole: VolumeZoneRole::RefinementOnly,
                        visible: true,
                    },
                    RefinementBoxConfig {
                        name: "rotor_mrf".to_string(),
                        shape: RefinementShape::Cylinder,
                        mode: "inside".to_string(),
                        level: 3,
                        minPt: [0.0, 0.0, -0.05],
                        maxPt: [0.0, 0.0, 0.05],
                        radius: 0.18,
                        distanceM: 0.05,
                        zoneRole: VolumeZoneRole::CellZone,
                        visible: true,
                    },
                ];
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Refinements;
                4
            }
            7 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.doLayers = true;
                self.meshSetup.relativeSizes = false;
                self.meshSetup.layerThicknessModel = LayerThicknessModel::FirstAndExpansion;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Layers;
                4
            }
            8 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Advanced;
                4
            }
            9 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::CfMesh;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::BaseGrid;
                4
            }
            10 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::CfMesh;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Advanced;
                4
            }
            11 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::File);
                let auditParent = std::env::var("FREEFOAM_AUDIT_PARENT_DIR")
                    .ok()
                    .unwrap_or_else(|| {
                        std::env::temp_dir()
                            .join("freefoamAuditWorkspace")
                            .to_string_lossy()
                            .into_owned()
                    });
                self.newCaseWizard.openFresh(
                    Some(&auditParent),
                    4,
                    self.meshSetup.decompMethod,
                    &self.schema,
                );
                self.newCaseWizard.mode = WizardCreationMode::PhysicsGuided;
                self.newCaseWizard.syncSolverFromAxes(&self.schema);
                self.newCaseWizard.step = WizardStep::Physics;
                4
            }
            12 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Settings);
                self.showSettingsWin = true;
                self.settingsCat = SettingsCategory::Appearance;
                4
            }
            13 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1024.0, 660.0)));
                8
            }
            14 => {
                self.settings.darkMode = false;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.flowDomainMode = FlowDomainMode::Internal;
                self.recomputeDomainBoundsFromMode(true);
                self.autoPlaceLocationInMeshFromCad();
                self.treeState.meshOpen = true;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                8
            }
            15 => {
                self.settings.darkMode = false;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.flowDomainMode = FlowDomainMode::Unselected;
                self.meshSetup.baseGridConfigured = false;
                self.meshSetup.extraRegions.clear();
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::BaseGrid;
                4
            }
            16 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.doLayers = true;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Layers;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                ctx.data_mut(|d| {
                    d.insert_temp(
                        egui::Id::NULL.with("ffAuditOpenGuide"),
                        "snappy.layers.slipFeatureAngle".to_string(),
                    );
                });
                6
            }
            17 => {
                self.settings.darkMode = false;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.doLayers = true;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Layers;
                ctx.data_mut(|d| {
                    d.insert_temp(
                        egui::Id::NULL.with("ffAuditOpenGuide"),
                        "snappy.layers.slipFeatureAngle".to_string(),
                    );
                });
                6
            }
            18 => {
                ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::NULL.with("ffAuditOpenGuide")));
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.patchRefinements = vec![PatchRefinementConfig {
                    patchName: "ami_rotor".to_string(),
                    minLevel: 2,
                    maxLevel: 3,
                    cfCellSizeM: 0.0,
                    layersEnabled: false,
                    nLayers: 3,
                    surfaceRole: SurfaceZoneRole::CyclicAmi,
                    amiNeighbourPatch: "ami_stator".to_string(),
                    cfRefinementThicknessM: 0.0,
                    cfLayerRatioOverride: 0.0,
                    cfFirstLayerOverrideM: 0.0,
                    cfPatchCellRetention: freeFOAMProtocol::rpc::CfPatchCellRetention::Auto,
                }];
                self.meshSetup.gapMode = GapMode::Inside;
                self.meshSetup.gapCells = 4;
                self.meshSetup.gapMaxLevel = 5;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Refinements;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                6
            }
            19 => {
                ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::NULL.with("ffAuditOpenGuide")));
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::SnappyHexMesh;
                self.meshSetup.extrude2DMode = Extrude2DMode::WedgeAxisymmetric;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Advanced;
                6
            }
            20 => {
                ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::NULL.with("ffAuditOpenGuide")));
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::CfMesh;
                self.meshSetup.cfDomainMode = CfDomainMode::Unselected;
                self.meshSetup.cfConfigured = false;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::BaseGrid;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                6
            }
            21 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::CfMesh;
                self.meshSetup.cfWorkflow = CfMeshWorkflow::CartesianMesh;
                self.meshSetup.cfDomainMode = CfDomainMode::ExternalBoundingBox;
                self.autoComputeCfMeshSizing();
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::BaseGrid;
                4
            }
            22 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::CfMesh;
                self.meshSetup.cfObjects = vec![CfObjectRefinementConfig {
                    name: "wake_aniso".to_string(),
                    kind: CfObjectKind::HollowCone,
                    cellSizeM: 0.005,
                    p0: [0.0, 0.0, 0.0],
                    p1: [1.0, 0.0, 0.0],
                    radius0: 0.25,
                    radius1: 0.4,
                    radius0Inner: 0.1,
                    radius1Inner: 0.15,
                    length: [1.0, 0.5, 0.5],
                    anisotropic: false,
                    scale: [1.0, 1.0, 0.3],
                    refinementThicknessM: 0.02,
                    planeNormal: [0.0, 0.0, 1.0],
                    planeScalingFactor: 0.5,
                    zoneRole: VolumeZoneRole::CellZone,
                    visible: true,
                }];
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Refinements;
                4
            }
            23 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::CfMesh;
                self.meshSetup.cfDoLayers = true;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Layers;
                4
            }
            24 => {
                self.settings.darkMode = true;
                self.meshSetup.mesher = MesherKind::CfMesh;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.showMeshSetupWin = true;
                self.meshEditorTab = MeshEditorTab::Advanced;
                4
            }
            25 => {
                self.settings.darkMode = true;
                self.treeState.geomOpen = false;
                self.treeState.meshOpen = false;
                self.treeState.physicsOpen = true;
                self.treeState.fluidOpen = true;
                self.physicsSetup.solverId = "simpleFoam".into();
                self.physicsSetup.turbulenceId = "kOmegaSST".into();
                self.physicsSetup.materialId = "air".into();
                self.physicsSetup.operatingTempK = 293.15;
                self.physicsSetup.gravity = [0.0, 0.0, -9.81];
                self.physicsSetup.initMethod = InitMethod::PotentialFlow;
                if self.namedGroups.is_empty() {
                    self.namedGroups = vec![
                        NamedPatchGroup {
                            id: 1,
                            name: "inlet".into(),
                            roleId: "inlet".into(),
                            faceIds: vec![1],
                            faceSignatures: Vec::new(),
                            color: [56, 166, 242, 255],
                            visible: true,
                            suppressed: false,
                            fieldBcs: Default::default(),
                        },
                        NamedPatchGroup {
                            id: 2,
                            name: "outlet".into(),
                            roleId: "outlet".into(),
                            faceIds: vec![2],
                            faceSignatures: Vec::new(),
                            color: [235, 118, 86, 255],
                            visible: true,
                            suppressed: false,
                            fieldBcs: Default::default(),
                        },
                        NamedPatchGroup {
                            id: 3,
                            name: "walls".into(),
                            roleId: "wall".into(),
                            faceIds: vec![3],
                            faceSignatures: Vec::new(),
                            color: [148, 163, 184, 255],
                            visible: true,
                            suppressed: false,
                            fieldBcs: Default::default(),
                        },
                    ];
                }
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                6
            }
            26 => {
                self.settings.darkMode = true;
                self.treeState.physicsOpen = true;
                self.treeState.fluidOpen = false;
                self.physicsSetup.solverId = "buoyantSimpleFoam".into();
                self.physicsSetup.materialId = "air".into();
                self.physicsSetup.operatingTempK = 408.17;
                self.physicsSetup.operatingPressurePa = 101325.0;
                if let Some(bm) = self.schema.material("air") {
                    freeFOAMProtocol::populateMaterialConfigFromSchema(
                        &mut self.materialThermo,
                        bm,
                        408.17,
                        101325.0,
                        "buoyantSimpleFoam",
                    );
                }
                self.materialThermo.equationOfState = "perfectGas".into();
                self.materialThermo.thermoModel = "hConst".into();
                self.materialThermo.transportModel = "sutherland".into();
                self.materialThermo.energyModel = "sensibleEnthalpy".into();
                self.materialPopup.activeTab = crate::ui::materialPopup::MaterialPopupTab::ModelLaws;
                self.materialPopup.open = true;
                self.openInspectors.clear();
        self.showInspectorWin = false;
                self.popupBringToFront = Some("ffMaterialSetupPopup");
                4
            }
            27 => {
                self.settings.darkMode = true;
                self.treeState.physicsOpen = true;
                self.physicsSetup.solverId = "simpleFoam".into();
                self.physicsSetup.initMethod = InitMethod::PotentialFlow;
                self.inspectorState.initTab = InitEditorTab::Potential;
                self.inspectorState.initStatusMsg = Some(("Ready · Phi & potentialFlow synced".into(), true));
                self.openSingleInspectorWindow(InspectorTarget::InitialConditions);
                4
            }
            28 => {
                self.settings.darkMode = true;
                self.treeState.physicsOpen = true;
                self.physicsSetup.solverId = "interFoam".into();
                self.physicsSetup.materialId = "water".into();
                self.physicsSetup.operatingTempK = 293.15;
                self.physicsSetup.gravity = [0.0, 0.0, -9.81];
                self.physicsSetup.setFieldRegions = vec![SetFieldRegionConfig {
                    name: "water_pool".into(),
                    shape: SetFieldShape::Box,
                    fieldName: "alpha.water".into(),
                    value: BcParamValue::Scalar(1.0),
                    minPt: [0.0, 0.0, 0.0],
                    maxPt: [1.5, 0.8, 0.4],
                    radius: 0.25,
                }];
                self.inspectorState.initTab = InitEditorTab::SetFields;
                self.inspectorState.initStatusMsg = None;
                self.openSingleInspectorWindow(InspectorTarget::InitialConditions);
                4
            }
            29 => {
                self.settings.darkMode = true;
                self.treeState.geomOpen = false;
                self.treeState.meshOpen = false;
                self.treeState.physicsOpen = false;
                self.treeState.solveCtrlOpen = true;
                self.treeState.solveControlSubOpen = true;
                self.treeState.solveResidualSubOpen = true;
                self.treeState.solveSchemesSubOpen = true;
                self.treeState.solveSolutionSubOpen = true;
                self.treeState.solveParallelSubOpen = true;
                self.treeState.runOpen = true;
                self.physicsSetup.solverId = "simpleFoam".into();
                self.physicsSetup.syncForTimeMode(false);
                self.physicsSetup.endTime = 1000.0;
                self.physicsSetup.deltaT = 1.0;
                self.physicsSetup.writeInterval = 100.0;
                self.physicsSetup.nProcs = 8;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                6
            }
            30 => {
                self.settings.darkMode = true;
                self.treeState.solveCtrlOpen = true;
                self.treeState.solveControlSubOpen = true;
                self.treeState.solveResidualSubOpen = false;
                self.treeState.solveSchemesSubOpen = false;
                self.treeState.solveSolutionSubOpen = false;
                self.treeState.solveParallelSubOpen = false;
                self.treeState.runOpen = false;
                self.discoveredOfInstalls = vec![
                    freeFOAMProtocol::OpenFoamInstall {
                        id: "openfoam2412".into(),
                        label: "OpenFOAM v2412 (.com)".into(),
                        flavor: freeFOAMProtocol::OpenFoamFlavor::OpenFoamCom,
                        bashrc: "/usr/lib/openfoam/openfoam2412/etc/bashrc".into(),
                    },
                    freeFOAMProtocol::OpenFoamInstall {
                        id: "openfoam2306".into(),
                        label: "OpenFOAM v2306 (.com)".into(),
                        flavor: freeFOAMProtocol::OpenFoamFlavor::OpenFoamCom,
                        bashrc: "/usr/lib/openfoam/openfoam2306/etc/bashrc".into(),
                    },
                    freeFOAMProtocol::OpenFoamInstall {
                        id: "openfoam11".into(),
                        label: "OpenFOAM 11 (.org)".into(),
                        flavor: freeFOAMProtocol::OpenFoamFlavor::OpenFoamOrg,
                        bashrc: "/opt/openfoam11/etc/bashrc".into(),
                    },
                ];
                self.ofInstallsProbed = true;
                self.physicsSetup.ofVersion = "openfoam2412".into();
                self.physicsSetup.solverId = "pimpleFoam".into();
                self.physicsSetup.syncForTimeMode(true);
                self.physicsSetup.endTime = 2.0;
                self.physicsSetup.deltaT = 0.002;
                self.physicsSetup.writeInterval = 0.1;
                self.physicsSetup.controlDict.adjustTimeStep = true;
                self.physicsSetup.controlDict.writeControl = "adjustableRunTime".into();
                self.treeState.runOpen = true;
                self.openSingleInspectorWindow(InspectorTarget::RunControl);
                4
            }
            31 => {
                self.settings.darkMode = true;
                self.treeState.solveCtrlOpen = true;
                self.treeState.solveSchemesSubOpen = true;
                self.treeState.solveSolutionSubOpen = false;
                self.treeState.solveResidualSubOpen = false;
                self.treeState.runOpen = false;
                self.physicsSetup.solverId = "simpleFoam".into();
                self.physicsSetup.syncForTimeMode(false);
                self.openSingleInspectorWindow(InspectorTarget::SolverSchemes);
                4
            }
            32 => {
                self.settings.darkMode = true;
                self.treeState.solveCtrlOpen = true;
                self.treeState.solveSchemesSubOpen = false;
                self.treeState.solveSolutionSubOpen = true;
                self.treeState.solveResidualSubOpen = false;
                self.physicsSetup.solverId = "simpleFoam".into();
                self.physicsSetup.syncForTimeMode(false);
                self.inspectorState.activeSolverField = "p".into();
                self.openSingleInspectorWindow(InspectorTarget::SolverSolution);
                4
            }
            33 => {
                self.settings.darkMode = true;
                self.treeState.solveCtrlOpen = false;
                self.treeState.runOpen = false;
                self.treeState.postOpen = true;
                self.treeState.postFoSubOpen = true;
                self.physicsSetup.functionObjects = vec![
                    freeFOAMProtocol::FunctionObjectSpec {
                        id: "outletAvg_1".into(),
                        kind: "surfaceFieldValue".into(),
                        active: true,
                        params: Default::default(),
                    },
                    freeFOAMProtocol::FunctionObjectSpec {
                        id: "yPlus_2".into(),
                        kind: "yPlus".into(),
                        active: true,
                        params: Default::default(),
                    },
                ];
                self.inspectorState.expandedFoId = Some("outletAvg_1".into());
                self.openSingleInspectorWindow(InspectorTarget::FunctionObjects);
                4
            }
            34 => {
                self.settings.darkMode = true;
                self.treeState.solveCtrlOpen = true;
                self.treeState.solveSchemesSubOpen = false;
                self.treeState.solveSolutionSubOpen = false;
                self.treeState.solveResidualSubOpen = true;
                self.treeState.runOpen = false;
                self.physicsSetup.solverId = "simpleFoam".into();
                self.physicsSetup.syncForTimeMode(false);
                self.openSingleInspectorWindow(InspectorTarget::SolverResidual);
                4
            }
            35 => {
                self.settings.darkMode = true;
                self.treeState.solveCtrlOpen = false;
                self.treeState.runOpen = true;
                self.treeState.solveControlSubOpen = false;
                self.treeState.solveParallelSubOpen = true;
                self.physicsSetup.nProcs = 16;
                self.physicsSetup.decomposeMethod = freeFOAMProtocol::DecomposeMethod::Hierarchical;
                self.physicsSetup.decomposeDivisions = Some([4, 2, 2]);
                self.openSingleInspectorWindow(InspectorTarget::RunParallel);
                4
            }
            36 => {
                self.settings.darkMode = true;
                self.treeState.solveCtrlOpen = false;
                self.treeState.runOpen = true;
                self.treeState.solveControlSubOpen = false;
                self.treeState.solveParallelSubOpen = false;
                self.treeState.postOpen = true;
                self.treeState.postFoSubOpen = false;
                self.inspectorState.reconstructCfg.mode =
                    crate::ui::inspector::ReconstructMode::CustomRange;
                self.inspectorState.reconstructCfg.startTime = 0.0;
                self.inspectorState.reconstructCfg.endTime = 1000.0;
                self.inspectorState.reconstructCfg.keepEvery = 5;
                self.inspectorState.reconstructCfg.newTimes = true;
                self.openSingleInspectorWindow(InspectorTarget::ReconstructPar);
                4
            }
            37 => {
                self.settings.darkMode = true;
                self.treeState.meshOpen = false;
                self.treeState.physicsOpen = false;
                self.treeState.solveCtrlOpen = false;
                self.treeState.runOpen = false;
                self.treeState.postOpen = false;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.minimized = false;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                8
            }
            38 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.minimized = false;
                self.toolPalette.activeTab = ToolPaletteTab::Prepare;
                4
            }
            39 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Pull);
                self.cadTool.pullOpts.distanceM = 0.025;
                4
            }
            40 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Move);
                self.cadTool.moveOpts.distanceM = 0.040;
                self.cadTool.moveOpts.axis = crate::cadToolState::MoveAxisMode::AxisZ;
                4
            }
            41 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Prepare;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Enclosure);
                self.cadTool.enclosureOpts.padding = [0.6, 1.8, 0.6, 0.6, 0.4, 0.8];
                4
            }
            42 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Prepare;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::SplitBody);
                self.cadTool.splitOpts.preset = crate::cadToolState::SplitPlanePreset::PlaneYZ;
                self.cadTool.splitOpts.offsetM = 0.15;
                4
            }
            43 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Prepare;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::CheckGeom);
                self.cadTool.massReport = Some(crate::cadToolState::CadMassReport {
                    isSolid: true,
                    faceCount: 18,
                    edgeCount: 42,
                    openEdgeCount: 0,
                    solidCount: 1,
                    volumeM3: 0.148200,
                    areaM2: 2.341500,
                    centroid: [0.0, 0.0, 0.125],
                    bboxMin: [-0.5, -0.3, 0.0],
                    bboxMax: [0.5, 0.3, 0.25],
                    note: "SMLib CheckGeometry".into(),
                    ..Default::default()
                });
                4
            }
            44 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Sketch2D);
                self.cadTool.sketchOpts.shape = crate::cadToolState::SketchShapeKind::Circle;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                8
            }
            45 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Revolve);
                self.cadTool.sketchOpts.shape = crate::cadToolState::SketchShapeKind::Rectangle;
                self.cadTool.sketchOpts.revolveAngleDeg = 360.0;
                4
            }
            46 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::CreatePrimitive);
                self.cadTool.primitiveOpts.kind = crate::cadToolState::PrimitiveKind::Cylinder;
                self.cadTool.primitiveOpts.role = crate::cadToolState::PrimitiveRole::MrfZone;
                self.cadTool.primitiveOpts.radiusM = 0.25;
                self.cadTool.primitiveOpts.dims = [0.5, 0.5, 0.55];
                4
            }
            47 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::PatternBody);
                self.cadTool.patternOpts.kind = crate::cadToolState::PatternKind::Circular;
                self.cadTool.patternOpts.count = 6;
                4
            }
            48 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Prepare;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::InterferenceCheck);
                self.cadTool.massReport = Some(crate::cadToolState::CadMassReport {
                    isSolid: true,
                    faceCount: 15,
                    edgeCount: 33,
                    openEdgeCount: 0,
                    solidCount: 2,
                    volumeM3: 1.075398,
                    areaM2: 6.982100,
                    interfering: true,
                    overlapVolumeM3: 0.075398,
                    bodies: vec![
                        crate::cadToolState::CadBodySummary { bodyId: 1, name: "Fluid".into(), role: "fluid".into(), firstFaceId: 1, lastFaceId: 6 },
                        crate::cadToolState::CadBodySummary { bodyId: 2, name: "MRF".into(), role: "mrf".into(), firstFaceId: 7, lastFaceId: 9 },
                    ],
                    note: "SMLib InterferenceCheck".into(),
                    ..Default::default()
                });
                4
            }
            49 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Tools;
                4
            }
            50 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Compass;
                4
            }
            51 => {
                self.settings.darkMode = true;
                self.showGrid = true;
                self.showOriginTriad = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Compass;
                self.cadTool.compass = crate::cadToolState::CompassUcs::planeYzXPlus([0.0, 0.0, 0.0]);
                4
            }
            52 => {
                self.settings.darkMode = true;
                self.showGrid = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Sketch;
                self.cadTool.compass = crate::cadToolState::CompassUcs::worldXy();
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Sketch2D);
                self.cadTool.sketchOpts.shape = crate::cadToolState::SketchShapeKind::Line;
                self.cadTool.sketchSession.clear();
                self.cadTool.sketchSession.entities.push(crate::cadToolState::SketchEntity2D::Rectangle {
                    a: [-0.25, -0.15],
                    b: [0.25, 0.15],
                });
                self.cadTool.sketchSession.entities.push(crate::cadToolState::SketchEntity2D::Circle {
                    center: [0.0, 0.0],
                    radius: 0.08,
                });
                self.cadTool.sketchSession.draftPts = vec![[0.25, 0.15]];
                self.cadTool.sketchSession.closedLoopDetected = true;
                self.cadTool.sketchSession.hoverSnap = Some(crate::cadToolState::SnapHit {
                    uv: [0.45, 0.15],
                    world: [0.45, 0.15, 0.0],
                    screenPos: [760.0, 420.0],
                    kind: crate::cadToolState::SnapKind::Endpoint,
                });
                self.cadTool.liveDim.active = true;
                self.cadTool.liveDim.label = "L =".into();
                self.cadTool.liveDim.buffer = "0.200".into();
                4
            }
            53 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Move);
                self.cadTool.moveOpts.kind = crate::cadToolState::MoveKind::Rotate;
                self.cadTool.moveOpts.angleDeg = 90.0;
                4
            }
            54 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Mesh);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Tools;
                self.showSettingsWin = true;
                self.settingsCat = SettingsCategory::Appearance;
                4
            }
            55 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Sketch;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Sketch2D);
                self.cadTool.sketchOpts.shape = crate::cadToolState::SketchShapeKind::Line;
                self.cadTool.sketchSession.clear();
                self.cadTool.sketchSession.entities.push(
                    crate::cadToolState::SketchEntity2D::Line {
                        a: [-0.35, -0.15],
                        b: [0.45, -0.15],
                    },
                );
                self.cadTool.sketchSession.entities.push(
                    crate::cadToolState::SketchEntity2D::Line {
                        a: [0.45, -0.15],
                        b: [0.10, 0.45],
                    },
                );
                self.cadTool.sketchSession.draftPts = vec![[0.10, 0.45]];
                self.cadTool.sketchSession.closedLoopDetected = false;
                self.cadTool.sketchSession.hoverSnap = Some(crate::cadToolState::SnapHit {
                    uv: [-0.35, -0.15],
                    world: [-0.35, -0.15, 0.0],
                    screenPos: [620.0, 470.0],
                    kind: crate::cadToolState::SnapKind::Endpoint,
                });
                ctx.data_mut(|d| {
                    d.insert_temp(egui::Id::NULL.with("ffAuditOpenOsnap"), true);
                });
                4
            }
            56 => {
                self.settings.darkMode = true;
                self.treeState.geomOpen = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                if !self.bodies.iter().any(|b| b.name.starts_with("Surface")) {
                    let nextId = self.bodies.iter().map(|b| b.bodyId).max().unwrap_or(0) + 1;
                    self.bodies.push(freeFOAMProtocol::BodyRecord {
                        bodyId: nextId,
                        name: "Surface_1".into(),
                        sourcePath: None,
                        sourceHash: None,
                        chainHash: "audit-surface-1".into(),
                        faceIdOffset: 100,
                        faceCount: 1,
                        triCount: 2,
                        visible: true,
                        suppressed: false,
                    });
                    self.patches.push(freeFOAMProtocol::PatchInfo {
                        faceId: 100,
                        bodyId: nextId,
                        name: "Surface_1_Face_0".into(),
                        role: freeFOAMProtocol::PatchRole::Wall,
                        color: [78, 174, 186, 255],
                        visible: true,
                        suppressed: false,
                        isNamedPatch: false,
                        triCount: 2,
                        areaM2: 0.10,
                        bc: Default::default(),
                    });
                }
                self.history.push(freeFOAMProtocol::HistoryOp {
                    id: 900,
                    opKind: "SketchGroup".into(),
                    label: "Sketch 1".into(),
                    summary: "1 curve".into(),
                    suppressed: false,
                    chainHash: String::new(),
                    snapshotName: String::new(),
                    paramsFbs: Vec::new(),
                    parentGroupId: None,
                    isGroup: true,
                    expanded: true,
                });
                self.history.push(freeFOAMProtocol::HistoryOp {
                    id: 901,
                    opKind: "SketchCurve".into(),
                    label: "SketchLine".into(),
                    summary: "Line (0.000,0.000)->(0.500,0.000) L=0.500 m".into(),
                    suppressed: false,
                    chainHash: String::new(),
                    snapshotName: String::new(),
                    paramsFbs: Vec::new(),
                    parentGroupId: Some(900),
                    isGroup: false,
                    expanded: true,
                });
                self.history.push(freeFOAMProtocol::HistoryOp {
                    id: 902,
                    opKind: "SketchSolidify".into(),
                    label: "SketchSolidify".into(),
                    summary: "Auto-Surface (3 closed curves -> Surface_1)".into(),
                    suppressed: false,
                    chainHash: String::new(),
                    snapshotName: String::new(),
                    paramsFbs: Vec::new(),
                    parentGroupId: None,
                    isGroup: false,
                    expanded: true,
                });
                self.rollbackIndex = self.history.len();
                4
            }
            57 => {
                self.settings.darkMode = true;
                self.cadTool.sketchSession.clear();
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                let surfFaceId = self
                    .patches
                    .iter()
                    .find(|p| p.name.starts_with("Surface"))
                    .map(|p| p.faceId)
                    .unwrap_or_else(|| {
                        let nextId = self.bodies.iter().map(|b| b.bodyId).max().unwrap_or(0) + 1;
                        self.bodies.push(freeFOAMProtocol::BodyRecord {
                            bodyId: nextId,
                            name: "Surface_1".into(),
                            sourcePath: None,
                            sourceHash: None,
                            chainHash: "audit-surface-1".into(),
                            faceIdOffset: 100,
                            faceCount: 1,
                            triCount: 2,
                            visible: true,
                            suppressed: false,
                        });
                        self.patches.push(freeFOAMProtocol::PatchInfo {
                            faceId: 100,
                            bodyId: nextId,
                            name: "Surface_1_Face_0".into(),
                            role: freeFOAMProtocol::PatchRole::Wall,
                            color: [78, 174, 186, 255],
                            visible: true,
                            suppressed: false,
                            isNamedPatch: false,
                            triCount: 2,
                            areaM2: 0.10,
                            bc: Default::default(),
                        });
                        100
                    });
                self.selectedFace = surfFaceId;
                self.selectedFaces.clear();
                self.selectedFaces.insert(surfFaceId);
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Pull);
                self.cadTool.pullOpts.kind = crate::cadToolState::PullKind::OffsetSolid;
                self.cadTool.pullOpts.distanceM = 0.25;
                self.cadTool.pullOpts.extrudeType = crate::cadToolState::PullExtrudeType::Auto;
                self.cadTool.pullOpts.bothSides = true;
                4
            }
            58 => {
                self.settings.darkMode = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Move);
                self.cadTool.moveOpts.kind = crate::cadToolState::MoveKind::Translate;
                self.cadTool.moveOpts.copyOnDrag = true;
                self.cadTool.moveOpts.distanceM = 0.15;
                self.cadTool.moveOpts.angleDeg = 30.0;
                4
            }
            59 => {
                self.settings.darkMode = true;
                self.selectedFaces.clear();
                self.selectedFace = 0;
                self.lastNonEmptySelection.clear();
                self.lastNonEmptySelection.insert(1);
                self.lastNonEmptySelection.insert(2);
                self.lastNonEmptySelection.insert(3);
                ctx.data_mut(|d| {
                    d.insert_temp(
                        egui::Id::NULL.with("ffAuditViewportCtxPos"),
                        egui::pos2(560.0, 260.0),
                    );
                    d.insert_temp(
                        egui::Id::NULL.with("ffAuditOpenSubMenu"),
                        "Select Mode".to_string(),
                    );
                });
                6
            }
            60 => {
                self.settings.darkMode = true;
                self.selectedFaces.clear();
                self.selectedFaces.insert(1);
                self.selectedFaces.insert(2);
                self.selectedFace = 1;
                self.lastNonEmptySelection.clear();
                self.lastNonEmptySelection.insert(5);
                ctx.data_mut(|d| {
                    d.insert_temp(
                        egui::Id::NULL.with("ffAuditViewportCtxPos"),
                        egui::pos2(540.0, 250.0),
                    );
                    d.insert_temp(
                        egui::Id::NULL.with("ffAuditOpenSubMenu"),
                        "Power Select".to_string(),
                    );
                });
                6
            }
            61 => {
                self.settings.darkMode = true;
                self.treeState.solveCtrlOpen = true;
                self.treeState.runOpen = true;
                self.telemetry.clear();
                for it in 1..=600 {
                    let t = it as f64;
                    let dec = (-t / 120.0).exp();
                    let osc = (t * 0.11).sin() * 0.08 + 1.0;
                    self.telemetry.push(freeFOAMProtocol::TelemetrySample {
                        iteration: t,
                        residuals: vec![
                            freeFOAMProtocol::ResidualEntryDto { field: "Ux".into(), initial: (0.42 * dec + 2.45e-4) * osc, finalVal: (0.04 * dec + 2.1e-5) * osc },
                            freeFOAMProtocol::ResidualEntryDto { field: "Uy".into(), initial: (0.48 * dec + 5.02e-4) * osc, finalVal: (0.05 * dec + 4.3e-5) * osc },
                            freeFOAMProtocol::ResidualEntryDto { field: "Uz".into(), initial: (0.55 * dec + 9.55e-4) * osc, finalVal: (0.06 * dec + 8.1e-5) * osc },
                            freeFOAMProtocol::ResidualEntryDto { field: "p_rgh".into(), initial: (0.85 * (-t / 80.0).exp() + 1.11e-2) * osc, finalVal: (0.09 * dec + 1.1e-3) * osc },
                            freeFOAMProtocol::ResidualEntryDto { field: "h".into(), initial: (0.62 * (-t / 95.0).exp() + 5.87e-5) * osc, finalVal: (0.03 * dec + 5.2e-6) * osc },
                            freeFOAMProtocol::ResidualEntryDto { field: "k".into(), initial: (0.52 * dec + 3.27e-4) * osc, finalVal: (0.04 * dec + 3.0e-5) * osc },
                            freeFOAMProtocol::ResidualEntryDto { field: "epsilon".into(), initial: (0.58 * dec + 3.71e-4) * osc, finalVal: (0.05 * dec + 3.2e-5) * osc },
                        ],
                        ..freeFOAMProtocol::TelemetrySample::default()
                    });
                }
                self.caseMonitors = vec![freeFOAMProtocol::CaseMonitorEntryDto {
                    name: "outlet_massFlow".into(),
                    series: vec![freeFOAMProtocol::CaseMonitorSeriesDto {
                        name: "outlet_sum".into(),
                        times: (1..=100).map(|i| i as f64 * 6.0).collect(),
                        values: (1..=100).map(|i| 1.069 * (1.0 - (-(i as f64) / 22.0).exp())).collect(),
                    }],
                }];
                self.plotTab = crate::ui::bottomDock::PlotTab::Residuals;
                self.plotState.selectedMonitor = "Residuals".into();
                self.plotState.canvasTint = crate::ui::bottomDock::PlotCanvasTint::MatteGray;
                self.plotState.autoFollow = true;
                self.showPlotWin = true;
                self.popupBringToFront = Some("residuals_monitor");
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                8
            }
            62 => {
                self.settings.darkMode = true;
                self.solverRunning = true;
                let mut childRanks = Vec::new();
                for r in 0..8u32 {
                    childRanks.push(freeFOAMProtocol::ActiveProcessRankDto {
                        pid: 30792 + r,
                        rankIdx: r,
                        cpuPct: 99.4 + (r as f64 % 3.0) * 0.1,
                        ramMb: 238.0 + (r as f64) * 1.5,
                    });
                }
                self.activeProcesses = vec![
                    freeFOAMProtocol::ActiveProcessDto {
                        pid: 30788,
                        pgid: 30788,
                        source: "wsl2".into(),
                        name: "buoyantSimpleFoam".into(),
                        command: "mpirun -np 16 buoyantSimpleFoam -parallel".into(),
                        cpuPct: 1595.0,
                        ramMb: 3952.0,
                        elapsed: "00:14:22".into(),
                        ranks: 16,
                        childRanks,
                    },
                    freeFOAMProtocol::ActiveProcessDto {
                        pid: 24108,
                        pgid: 0,
                        source: "wsl2_vm".into(),
                        name: "vmmemWSL".into(),
                        command: "vmmemWSL".into(),
                        cpuPct: 0.0,
                        ramMb: 4526.0,
                        elapsed: String::new(),
                        ranks: 1,
                        childRanks: Vec::new(),
                    },
                    freeFOAMProtocol::ActiveProcessDto {
                        pid: 29900,
                        pgid: 0,
                        source: "windows".into(),
                        name: "freeFOAMStudio.exe".into(),
                        command: "freeFOAMStudio.exe".into(),
                        cpuPct: 0.4,
                        ramMb: 277.0,
                        elapsed: String::new(),
                        ranks: 1,
                        childRanks: Vec::new(),
                    },
                    freeFOAMProtocol::ActiveProcessDto {
                        pid: 24984,
                        pgid: 0,
                        source: "windows".into(),
                        name: "freeFOAMEngine.exe".into(),
                        command: "freeFOAMEngine.exe".into(),
                        cpuPct: 0.1,
                        ramMb: 48.0,
                        elapsed: String::new(),
                        ranks: 1,
                        childRanks: Vec::new(),
                    },
                ];
                self.totalHostRamMb = 325.0;
                self.totalWslRamMb = 4526.0;
                self.totalWslCpuPct = 1595.0;
                self.plotTab = crate::ui::bottomDock::PlotTab::Processes;
                self.plotState.expandedJobPids.clear();
                self.plotState.expandedJobPids.insert(30788);
                self.showPlotWin = true;
                self.popupBringToFront = Some("residuals_monitor");
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                8
            }
            63 => {
                self.settings.darkMode = true;
                self.solverRunning = true;
                self.meshDiskOutdated = true;
                self.physicsSetup.solverId = "buoyantSimpleFoam".into();
                self.physicsSetup.controlDict.runTimeModifiable = true;
                self.treeState.geomOpen = false;
                self.treeState.meshOpen = true;
                self.treeState.physicsOpen = true;
                self.treeState.solveCtrlOpen = true;
                self.treeState.solveSchemesSubOpen = true;
                self.treeState.solveSolutionSubOpen = true;
                self.treeState.runOpen = true;
                self.treeState.solveControlSubOpen = true;
                self.treeState.solveParallelSubOpen = true;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                8
            }
            64 => {
                self.settings.darkMode = true;
                self.solverRunning = false;
                self.meshDiskOutdated = false;
                if let Some(tc) = std::env::var_os("FREEFOAM_AUDIT_TEST_CASE").map(PathBuf::from)
                    && tc.is_dir()
                {
                    self.openLocalCaseDir(tc);
                }
                self.treeState.geomOpen = true;
                self.treeState.meshOpen = true;
                self.treeState.physicsOpen = true;
                self.treeState.solveCtrlOpen = true;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                30
            }
            65 => {
                self.settings.darkMode = true;
                self.showGrid = true;
                self.showOriginTriad = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Sketch;
                self.cadTool.compass = crate::cadToolState::CompassUcs::worldXy();
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Sketch2D);
                self.cadTool.sketchOpts.shape = crate::cadToolState::SketchShapeKind::Rectangle;
                self.cadTool.sketchOpts.autoLookAt = true;
                self.cadTool.sketchOpts.construction = false;
                self.cadTool.sketchOpts.sliceModel = false;
                self.cadTool.sketchOpts.compassOffsetM = 0.0;
                self.cadTool.sketchSession.clear();
                self.cadTool.sketchSession.offsetDistM = 0.025;
                self.cadTool.sketchSession.filletRadiusM = 0.015;
                self.cadTool.sketchSession.filletChamfer = true;
                self.cadTool.sketchSession.boolMode = "difference".into();
                self.cadTool.sketchSession.pushEntity(
                    crate::cadToolState::SketchEntity2D::Rectangle {
                        a: [-0.30, -0.20],
                        b: [0.30, 0.20],
                    },
                    false,
                );
                self.cadTool.sketchSession.pushEntity(
                    crate::cadToolState::SketchEntity2D::Circle {
                        center: [0.05, 0.0],
                        radius: 0.11,
                    },
                    false,
                );
                self.cadTool.sketchSession.pushEntity(
                    crate::cadToolState::SketchEntity2D::Line {
                        a: [-0.45, 0.0],
                        b: [0.45, 0.0],
                    },
                    true,
                );
                self.cadTool.sketchSession.draftPts = vec![[-0.12, -0.10]];
                self.cadTool.sketchSession.closedLoopDetected = true;
                self.cadTool.sketchSession.hoverSnap = Some(crate::cadToolState::SnapHit {
                    uv: [0.28, 0.14],
                    world: [0.28, 0.14, 0.0],
                    screenPos: [820.0, 400.0],
                    kind: crate::cadToolState::SnapKind::Grid,
                });
                self.cadTool.liveDim.active = true;
                self.cadTool.liveDim.activeField = 0;
                self.cadTool.liveDim.label = "W =".into();
                self.cadTool.liveDim.buffer = "0.400".into();
                self.cadTool.liveDim.bufferSecondary = "0.240".into();
                self.camera.lookAtCompass(glam::Vec3::new(-0.18, 0.0, 0.0), glam::Vec3::Y, glam::Vec3::Z);
                self.camera.distance = 1.75;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                14
            }
            66 => {
                self.settings.darkMode = true;
                self.showGrid = true;
                self.showOriginTriad = true;
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.activeTab = ToolPaletteTab::Sketch;
                self.cadTool.compass = crate::cadToolState::CompassUcs::worldXy();
                self.cadTool.activate(crate::cadToolState::ActiveCadTool::Sketch2D);
                self.cadTool.sketchOpts.shape = crate::cadToolState::SketchShapeKind::Arc;
                self.cadTool.sketchOpts.construction = false;
                self.cadTool.sketchSession.clear();
                self.cadTool.sketchSession.pushEntity(
                    crate::cadToolState::SketchEntity2D::Rectangle {
                        a: [-0.36, -0.22],
                        b: [0.16, 0.18],
                    },
                    false,
                );
                self.cadTool.sketchSession.pushEntity(
                    crate::cadToolState::SketchEntity2D::Circle {
                        center: [0.22, 0.02],
                        radius: 0.14,
                    },
                    false,
                );
                self.cadTool.sketchSession.pushEntity(
                    crate::cadToolState::SketchEntity2D::Ellipse {
                        center: [-0.14, -0.02],
                        rx: 0.12,
                        ry: 0.07,
                    },
                    false,
                );
                self.cadTool.sketchSession.pushEntity(
                    crate::cadToolState::SketchEntity2D::Spline {
                        points: vec![[-0.36, 0.24], [-0.12, 0.36], [0.14, 0.26], [0.38, 0.34]],
                    },
                    false,
                );
                self.cadTool.sketchSession.draftPts = vec![[-0.22, 0.18], [0.0, 0.31]];
                self.cadTool.sketchSession.closedLoopDetected = true;
                self.cadTool.sketchSession.alignGuideU = Some(0.16);
                self.cadTool.sketchSession.alignGuideV = Some(0.18);
                self.cadTool.sketchSession.hoverSnap = Some(crate::cadToolState::SnapHit {
                    uv: [0.16, 0.18],
                    world: [0.16, 0.18, 0.0],
                    screenPos: [780.0, 380.0],
                    kind: crate::cadToolState::SnapKind::Intersection,
                });
                self.cadTool.liveDim.clear();
                self.camera.lookAtCompass(glam::Vec3::new(-0.18, 0.08, 0.0), glam::Vec3::Y, glam::Vec3::Z);
                self.camera.distance = 1.75;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                14
            }
            67 | 68 => {
                self.settings.darkMode = step == 67;
                let auditCaseDir = std::env::temp_dir().join("freefoamAuditCase");
                self.activeCaseDir = Some(auditCaseDir.to_string_lossy().into_owned());
                self.projectName = "freefoamAuditCase".into();
                self.solverCfg.solver = "buoyantSimpleFoam".into();
                self.physicsSetup.solverId = "buoyantSimpleFoam".into();
                self.caseDirtyMask = crate::app::CaseDirtyMask {
                    controlDict: true,
                    ..Default::default()
                };
                self.activeDock = Some(WorkspaceTab::Geometry);
                self.toolPalette.open = true;
                self.toolPalette.minimized = false;
                self.toolPalette.activeTab = ToolPaletteTab::Geometry;
                self.fileMenuOpen = true;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                10
            }
            69 | 70 | 71 => {
                self.settings.darkMode = step != 71;
                self.showCaseBrowser = step != 69;
                let auditCaseDir = std::env::temp_dir().join("freefoamAuditCase");
                let _ = fs::create_dir_all(auditCaseDir.join("0"));
                let _ = fs::create_dir_all(auditCaseDir.join("constant").join("polyMesh"));
                let _ = fs::create_dir_all(auditCaseDir.join("system"));
                for rel in [
                    "0/U",
                    "0/p",
                    "constant/transportProperties",
                    "system/controlDict",
                    "system/fvSchemes",
                    "system/fvSolution",
                    "Allrun",
                    "case.foam",
                ] {
                    let p = auditCaseDir.join(rel);
                    if !p.exists() {
                        let _ = fs::write(&p, "");
                    }
                }
                let caseDirStr = auditCaseDir.to_string_lossy().into_owned();
                self.activeCaseDir = Some(caseDirStr.clone());
                self.projectName = "freefoamAuditCase".into();
                self.solverCfg.solver = "buoyantSimpleFoam".into();
                self.physicsSetup.solverId = "buoyantSimpleFoam".into();
                self.caseBrowser.syncCaseDir(self.activeCaseDir.as_deref(), false);
                let entries = vec![
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "0".into(), isDir: true, bytes: 0 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "0/U".into(), isDir: false, bytes: 1420 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "0/p".into(), isDir: false, bytes: 980 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "constant".into(), isDir: true, bytes: 0 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "constant/polyMesh".into(), isDir: true, bytes: 0 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "constant/transportProperties".into(), isDir: false, bytes: 640 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "system".into(), isDir: true, bytes: 0 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "system/controlDict".into(), isDir: false, bytes: 1280 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "system/fvSchemes".into(), isDir: false, bytes: 1050 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "system/fvSolution".into(), isDir: false, bytes: 1510 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "Allrun".into(), isDir: false, bytes: 420 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "case.foam".into(), isDir: false, bytes: 0 },
                ];
                self.caseBrowser.applyRemoteTree(&caseDirStr, &entries);
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                10
            }
            72 | 73 | 74 | 75 => {
                self.settings.darkMode = step != 75;
                self.showCaseBrowser = step == 73 || step == 75;
                self.showPtyBar = true;
                let caseName = if step == 73 { "freefoamAuditCase28" } else { "freefoamAuditCase" };
                let auditCaseDir = std::env::temp_dir().join(caseName);
                let caseDirStr = auditCaseDir.to_string_lossy().into_owned();
                self.activeCaseDir = Some(caseDirStr.clone());
                self.projectName = caseName.into();
                self.solverCfg.solver = "buoyantSimpleFoam".into();
                self.physicsSetup.solverId = "buoyantSimpleFoam".into();
                self.caseBrowser.syncCaseDir(self.activeCaseDir.as_deref(), false);
                let mut entries = vec![
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "0".into(), isDir: true, bytes: 0 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "0/U".into(), isDir: false, bytes: 1420 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "0/p".into(), isDir: false, bytes: 980 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "constant".into(), isDir: true, bytes: 0 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "constant/polyMesh".into(), isDir: true, bytes: 0 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "constant/transportProperties".into(), isDir: false, bytes: 640 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "system".into(), isDir: true, bytes: 0 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "system/controlDict".into(), isDir: false, bytes: 1280 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "system/fvSchemes".into(), isDir: false, bytes: 1050 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "system/fvSolution".into(), isDir: false, bytes: 1510 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "Allrun".into(), isDir: false, bytes: 420 },
                    freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "case.foam".into(), isDir: false, bytes: 0 },
                ];
                if step == 73 {
                    for t in ["100", "200", "300", "400", "500", "600", "700", "800", "900", "1000"] {
                        entries.push(freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: t.into(), isDir: true, bytes: 0 });
                    }
                    for i in 0..8 {
                        entries.push(freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: format!("processor{i}"), isDir: true, bytes: 0 });
                    }
                    entries.push(freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "postProcessing".into(), isDir: true, bytes: 0 });
                    entries.push(freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "Allclean".into(), isDir: false, bytes: 280 });
                    entries.push(freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "log.blockMesh".into(), isDir: false, bytes: 4210 });
                    entries.push(freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "log.snappyHexMesh".into(), isDir: false, bytes: 18420 });
                    entries.push(freeFOAMProtocol::caseArchive::RemoteCaseEntry { relPath: "log.simpleFoam".into(), isDir: false, bytes: 9630 });
                }
                self.caseBrowser.applyRemoteTree(&caseDirStr, &entries);
                if step == 74 {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::NULL.with("ffAuditOpenMousePreset"), true);
                    });
                }
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                10
            }
            76 | 77 => {
                self.settings.darkMode = step == 77;
                self.showPtyBar = true;
                self.wslConsole.collapsedLines = 5;
                self.wslConsole.clearScreenAndHome();
                let sample = concat!(
                    "\x1b[1;32muser@workstation\x1b[0m:\x1b[1;34m/home/user/cases/pitzDaily\x1b[0m$ ls -la --color=always\r\n",
                    "drwxrwxrwx 1 user user 4096 Dec 26 08:40 \x1b[34;42m.\x1b[0m   \x1b[34;42m..\x1b[0m   \x1b[34;42m0\x1b[0m   \x1b[34;42mconstant\x1b[0m   \x1b[34;42msystem\x1b[0m\r\n",
                    "-rwxrwxrwx 1 user user 1420 Dec 26 08:40 \x1b[1;32mAllrun\x1b[0m   \x1b[33mcase.foam\x1b[0m   \x1b[36mlog.simpleFoam\x1b[0m\r\n",
                    "\x1b[32m[OK]\x1b[0m Mesh check passed · \x1b[33mWARN\x1b[0m maxSkewness=2.14 · \x1b[31mERR\x1b[0m demo line\r\n",
                    "\x1b[1;32muser@workstation\x1b[0m:\x1b[1;34m/home/user/cases/pitzDaily\x1b[0m$ "
                );
                self.wslConsole.pushPtyBytes(sample.as_bytes());
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                10
            }
            78 => {
                self.settings.darkMode = true;
                self.solverRunning = false;
                self.meshDiskOutdated = false;
                if let Some(tc) = std::env::var_os("FREEFOAM_AUDIT_TEST_CASE").map(PathBuf::from)
                    && tc.is_dir()
                {
                    self.openLocalCaseDir(tc);
                }
                let (mn, mx) = self.activeFitBbox();
                self.camera.fitBbox(mn, mx);
                if self.namedGroups.is_empty() && self.patches.len() == 7 {
                    self.populateShowcaseNamedGroups();
                }
                self.quickNamedPatch.open = true;
                self.quickNamedPatch.name = "inlet".into();
                self.quickNamedPatch.roleId = "inlet".into();
                self.quickNamedPatch.roleLockedByUser = true;
                self.quickNamedPatch.focusRequested = true;
                self.wslConsole.expanded = false;
                self.showPtyBar = false;
                self.treeState.geomOpen = true;
                self.treeState.physicsOpen = true;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                25
            }
            79 => {
                self.settings.darkMode = true;
                self.solverRunning = false;
                self.meshDiskOutdated = false;
                if let Some(tc) = std::env::var_os("FREEFOAM_AUDIT_TEST_CASE").map(PathBuf::from)
                    && tc.is_dir()
                {
                    self.openLocalCaseDir(tc.clone());
                    self.meshLoadPending = true;
                    self.showSkinMesh = true;
                    self.showCad = false;
                    self.skinWireframeOnly = false;
                    self.displayMode = freeFOAMGpu::DisplayMode::ShadedWithEdges;
                    self.section.enabled = true;
                    self.section.normal = [0.0, 0.0, 1.0];
                    self.section.offset = 0.0;
                    self.section.flip = false;
                    self.crinkleMode = true;
                    self.net.send(crate::net::NetCmd::MeshLoad {
                        path: tc.display().to_string(),
                        caseType: "auto".into(),
                    });
                    self.showPtyBar = true;
                    self.wslConsole.expanded = true;
                    self.wslConsole.collapsedLines = 7;
                    self.wslConsole.clearScreenAndHome();
                    let ansiLog = formatShowcaseCheckMeshAnsi(&tc.join("log.checkMesh"));
                    self.wslConsole.pushPtyBytes(ansiLog.as_bytes());
                }
                self.treeState.geomOpen = false;
                self.treeState.meshOpen = true;
                self.treeState.physicsOpen = false;
                self.treeState.solveCtrlOpen = false;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                120
            }
            80 => {
                self.settings.darkMode = true;
                self.solverRunning = false;
                self.meshDiskOutdated = false;
                self.telemetry.clear();
                if let Some(tc) = std::env::var_os("FREEFOAM_AUDIT_TEST_CASE").map(PathBuf::from)
                    && tc.is_dir()
                {
                    self.openLocalCaseDir(tc.clone());
                    let (mn, mx) = self.activeFitBbox();
                    self.camera.fitBbox(mn, mx);
                    loadSolverInfoTelemetry(&tc.join("postProcessing/solverInfo/0/solverInfo.dat"), &mut self.telemetry);
                }
                self.plotTab = crate::ui::bottomDock::PlotTab::Residuals;
                self.plotState.selectedMonitor = "Residuals".into();
                self.plotState.canvasTint = crate::ui::bottomDock::PlotCanvasTint::MatteGray;
                self.plotState.autoFollow = true;
                self.showPlotWin = true;
                self.popupBringToFront = Some("residuals_monitor");
                self.wslConsole.expanded = false;
                self.showPtyBar = false;
                self.treeState.geomOpen = true;
                self.treeState.solveCtrlOpen = true;
                self.treeState.runOpen = true;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(1440.0, 880.0)));
                25
            }
            _ => 2,
        }
    }

    fn populateShowcaseNamedGroups(&mut self) {
        let outletColor = self
            .schema
            .role("outlet")
            .map(|r| r.color)
            .unwrap_or([220, 84, 68, 255]);
        let wallColor = self
            .schema
            .role("wall")
            .map(|r| r.color)
            .unwrap_or([128, 138, 152, 255]);
        self.namedGroups = vec![
            NamedPatchGroup {
                id: 1,
                name: "outlet".into(),
                roleId: "outlet".into(),
                faceIds: [1].into_iter().collect(),
                faceSignatures: Vec::new(),
                color: outletColor,
                visible: true,
                suppressed: false,
                fieldBcs: Default::default(),
            },
            NamedPatchGroup {
                id: 2,
                name: "wall".into(),
                roleId: "wall".into(),
                faceIds: [2, 3, 4, 5, 6].into_iter().collect(),
                faceSignatures: Vec::new(),
                color: wallColor,
                visible: true,
                suppressed: false,
                fieldBcs: Default::default(),
            },
        ];
        self.selectedFace = 7;
        self.selectedFaces.clear();
        self.selectedFaces.insert(7);
        self.syncPaletteToGpu();
    }

    pub(super) fn tickUiAudit(&mut self, ctx: &egui::Context) {
        let Some(mut runner) = self.uiAudit.take() else {
            return;
        };
        if runner.done {
            self.uiAudit = Some(runner);
            return;
        }

        ctx.global_style_mut(|s| s.animation_time = 0.0);
        ctx.request_repaint();

        if let Some(ref flag) = runner.pending {
            if flag.load(Ordering::Acquire) {
                runner.pending = None;
                runner.step += 1;
                runner.configuredStep = None;
            } else {
                self.uiAudit = Some(runner);
                return;
            }
        }

        let Some(&sceneIdx) = runner.selectedSteps.get(runner.step) else {
            ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::NULL.with("ffAuditOpenGuide")));
            self.resetAuditOverlays();
            self.settings.darkMode = runner.originalDark;
            runner.done = true;
            self.exitRequested = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            self.uiAudit = Some(runner);
            return;
        };

        if runner.configuredStep != Some(sceneIdx) {
            runner.sliceRequested = false;
            runner.settleFrames = self.applyAuditScene(ctx, sceneIdx);
            runner.configuredStep = Some(sceneIdx);
            self.uiAudit = Some(runner);
            return;
        }

        if sceneIdx == 78 && self.patches.len() == 7 {
            if self.namedGroups.is_empty() {
                self.populateShowcaseNamedGroups();
            }
            if self.selectedFace != 7 || self.selectedFaces.len() != 1 || !self.selectedFaces.contains(&7) {
                self.selectedFace = 7;
                self.selectedFaces.clear();
                self.selectedFaces.insert(7);
                self.syncPaletteToGpu();
            }
        }
        if sceneIdx == 79 && self.engineMeshLoaded && self.section.enabled && !runner.sliceRequested {
            self.showCad = false;
            self.showSkinMesh = true;
            self.skinWireframeOnly = false;
            self.displayMode = freeFOAMGpu::DisplayMode::ShadedWithEdges;
            self.section.normal = [0.0, 0.0, 1.0];
            self.section.flip = false;
            self.crinkleMode = true;
            self.camera.fitBbox([0.10, -0.055, -0.055], [0.70, 0.055, 0.055]);
            self.camera.target[2] -= 0.05;
            self.recomputeSectionSlice();
            runner.sliceRequested = true;
        }
        if sceneIdx == 79
            && runner.settleFrames == 2
            && let Some(tc) = std::env::var_os("FREEFOAM_AUDIT_TEST_CASE").map(PathBuf::from)
            && tc.is_dir()
        {
            self.wslConsole.clearScreenAndHome();
            let ansiLog = formatShowcaseCheckMeshAnsi(&tc.join("log.checkMesh"));
            self.wslConsole.pushPtyBytes(ansiLog.as_bytes());
        }

        if runner.settleFrames > 0 {
            runner.settleFrames -= 1;
            self.uiAudit = Some(runner);
            return;
        }

        let sceneName = AUDIT_SCENES[sceneIdx];
        let outPath = runner.outDir.join(format!("{sceneName}.png"));
        let doneFlag = Arc::new(AtomicBool::new(false));
        let cbFlag = Arc::clone(&doneFlag);
        let repaintCtx = ctx.clone();
        ctx.request_screenshot(move |img| {
            if let Err(err) = writeColorImagePng(&outPath, &img) {
                tracing::error!("UI audit screenshot failed ({}): {err}", outPath.display());
            } else {
                tracing::info!(
                    "UI audit captured {} ({}x{})",
                    outPath.display(),
                    img.resolution()[0],
                    img.resolution()[1]
                );
            }
            cbFlag.store(true, Ordering::Release);
            repaintCtx.request_repaint();
        });
        runner.pending = Some(doneFlag);
        self.uiAudit = Some(runner);
    }
}
