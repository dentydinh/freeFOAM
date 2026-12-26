use crate::selection::SceneTopologyCache;
use crate::ui::fonts;
use crate::ui::schemaForm::showDictParamsForm;
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::Tokens;
use crate::ui::uiKit::{self, ChipTone, DropdownWidth, SectionHeaderControl, UiDensity, UiMetrics};
use egui::{RichText, Sense, Ui};
use freeFOAMProtocol::{
    ColorPaletteRegistry, ConstraintOrigin, DimensionSet,
    DisplayUnitConverter, MaterialSchema, PhysicsSchemaRegistry,
    SolverConstraintEngine, ValidationIssue, ValidationSeverity, autoFactorizeDecomp,
};
use freeFOAMProtocol::{
    BcParamValue, DecomposeMethod, FunctionObjectSpec, InitMethod,
    LinearSolverConfig, MeshObjectState, NamedPatchGroup, OpenFoamCapabilities, OpenFoamInstall,
    PatchInfo, PhysicsSetupState, SetFieldRegionConfig, SetFieldShape,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTarget {
    None,
    NamedGroup(u32),
    MeshPatch(u32),
    MultiFaceSelection,
    SingleFace(u32),
    SolverSchemes,
    SolverSolution,
    SolverResidual,
    RunControl,
    RunParallel,
    ReconstructPar,
    FunctionObjects,
    InitialConditions,
    MaterialEditor,
    ValidationReport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialPhaseFilter {
    #[default]
    All,
    Fluid,
    Solid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MaterialEditorTab {
    #[default]
    Library,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InitEditorTab {
    #[default]
    Fields,
    Potential,
    SetFields,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReconstructMode {
    #[default]
    LatestTime,
    AllTimes,
    CustomRange,
}

impl ReconstructMode {
    pub const ALL: [Self; 3] = [Self::LatestTime, Self::AllTimes, Self::CustomRange];

    pub fn label(self) -> &'static str {
        match self {
            Self::LatestTime => "Latest Time (-latestTime)",
            Self::AllTimes => "All Written Times",
            Self::CustomRange => "Custom Range & Keep Every",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ReconstructConfig {
    pub mode: ReconstructMode,
    pub startTime: f64,
    pub endTime: f64,
    pub keepEvery: usize,
    pub newTimes: bool,
}

impl Default for ReconstructConfig {
    fn default() -> Self {
        Self {
            mode: ReconstructMode::LatestTime,
            startTime: 0.0,
            endTime: 1000.0,
            keepEvery: 1,
            newTimes: true,
        }
    }
}

pub struct InspectorState {
    pub matTab: MaterialEditorTab,
    pub matFilter: MaterialPhaseFilter,
    pub matSearch: String,
    pub initTab: InitEditorTab,
    pub initStatusMsg: Option<(String, bool)>,
    pub activeSolverField: String,
    pub reconstructCfg: ReconstructConfig,
    pub expandedFoId: Option<String>,
    pub customMatDraft: MaterialSchema,
    pub patchFaceFilterGroupId: Option<u32>,
    pub patchFaceFilter: String,
}

impl Default for InspectorState {
    fn default() -> Self {
        Self {
            matTab: MaterialEditorTab::Library,
            matFilter: MaterialPhaseFilter::All,
            matSearch: String::new(),
            initTab: InitEditorTab::Fields,
            initStatusMsg: None,
            activeSolverField: "p".into(),
            reconstructCfg: ReconstructConfig::default(),
            expandedFoId: None,
            patchFaceFilterGroupId: None,
            patchFaceFilter: String::new(),
            customMatDraft: MaterialSchema {
                id: "customFluid".into(),
                name: "Custom Fluid".into(),
                phase: "Fluid".into(),
                category: "Custom".into(),
                formula: String::new(),
                description: String::new(),
                provenance: "UserSupplied".into(),
                rho: 1.2,
                nu: 1.5e-5,
                mu: 1.8e-5,
                cp: 1005.0,
                k: 0.026,
                pr: 0.71,
                mw: 28.96,
                beta: 0.0034,
                tRef: 300.0,
                tempTable: Vec::new(),
            },
        }
    }
}

#[derive(Default)]
pub struct InspectorEvents {
    pub paletteChanged: bool,
    pub physicsChanged: bool,
    pub openQuickNamedPatch: bool,
    pub appendSelectedToGroup: Option<u32>,
    pub addSelectedToGroup: Option<u32>,
    pub removeSelectedFromGroup: Option<u32>,
    pub removeFaceFromGroup: Option<(u32, u32)>,
    pub hoveredInspectorFace: Option<u32>,
    pub selectGroupFaces: Option<u32>,
    pub selectByAngle: bool,
    pub growSelection: bool,
    pub shrinkSelection: bool,
    pub clearSelection: bool,
    pub saveCustomMaterial: Option<MaterialSchema>,
    pub focusValidationGroup: Option<u32>,
    pub computeInitFromInlet: bool,
    pub runPotentialFoam: bool,
    pub runSetFields: bool,
    pub runReconstructPar: bool,
    pub openBcPopupPatch: Option<String>,
}

fn inspCard(ui: &mut Ui, tokens: Tokens, title: &str, add: impl FnOnce(&mut Ui)) {
    uiKit::card(ui, tokens, |ui| {
        let m = UiMetrics::forUi(ui, UiDensity::Form);
        uiKit::row(ui, UiDensity::Inline, |ui, im| {
            uiKit::rowLabel(ui, tokens, im, title, tokens.accent, true, false, false);
        });
        ui.add_space(m.gapY);
        add(ui);
    });
}

fn metricRow(ui: &mut Ui, tokens: Tokens, label: &str, value: &str) {
    uiKit::splitRow(
        ui,
        UiDensity::Inline,
        |ui, m| {
            uiKit::rowLabel(ui, tokens, m, label, tokens.textMuted, false, false, false);
        },
        |ui, m| {
            uiKit::rowLabel(ui, tokens, m, value, tokens.textPrimary, true, false, false);
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub fn showInspector(
    ui: &mut Ui,
    tokens: Tokens,
    target: InspectorTarget,
    patches: &mut [PatchInfo],
    groups: &mut [NamedPatchGroup],
    selectedFaces: &BTreeSet<u32>,
    topo: &SceneTopologyCache,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    palettes: &ColorPaletteRegistry,
    validationIssues: &[ValidationIssue],
    meshObject: Option<&mut MeshObjectState>,
    selectedMeshPatches: &BTreeSet<u32>,
    angleSelectDeg: &mut f32,
    discoveredOfInstalls: &[OpenFoamInstall],
    ofCapabilities: &OpenFoamCapabilities,
    ofInstallsProbed: bool,
    state: &mut InspectorState,
) -> InspectorEvents {
    let mut events = InspectorEvents::default();

    match target {
        InspectorTarget::NamedGroup(gid) => showNamedGroupInspector(
            ui,
            tokens,
            gid,
            patches,
            groups,
            selectedFaces,
            topo,
            setup,
            schema,
            palettes,
            state,
            &mut events,
        ),
        InspectorTarget::MeshPatch(mpId) => showMeshPatchInspector(
            ui,
            tokens,
            mpId,
            selectedMeshPatches,
            meshObject,
            setup,
            schema,
            palettes,
            state,
            &mut events,
        ),
        InspectorTarget::MultiFaceSelection => showFaceSelectionInspector(
            ui,
            tokens,
            None,
            patches,
            groups,
            selectedFaces,
            topo,
            angleSelectDeg,
            &mut events,
        ),
        InspectorTarget::SingleFace(fid) => showFaceSelectionInspector(
            ui,
            tokens,
            Some(fid),
            patches,
            groups,
            selectedFaces,
            topo,
            angleSelectDeg,
            &mut events,
        ),
        InspectorTarget::SolverSchemes => {
            showSolverSchemesInspector(ui, tokens, setup, schema, ofCapabilities, &mut events)
        }
        InspectorTarget::SolverSolution => showSolverSolutionInspector(
            ui,
            tokens,
            setup,
            schema,
            ofCapabilities,
            state,
            &mut events,
        ),
        InspectorTarget::SolverResidual => {
            showSolverResidualInspector(ui, tokens, setup, schema, &mut events)
        }
        InspectorTarget::RunControl => showRunControlInspector(
            ui,
            tokens,
            setup,
            schema,
            discoveredOfInstalls,
            ofCapabilities,
            ofInstallsProbed,
            &mut events,
        ),
        InspectorTarget::RunParallel => {
            showRunParallelInspector(ui, tokens, setup, schema, ofCapabilities, &mut events)
        }
        InspectorTarget::ReconstructPar => {
            showReconstructParInspector(ui, tokens, setup, schema, state, &mut events)
        }
        InspectorTarget::FunctionObjects => {
            showFunctionObjectsInspector(ui, tokens, setup, schema, state, &mut events)
        }
        InspectorTarget::InitialConditions => {
            showInitialConditionsInspector(ui, tokens, setup, schema, state, &mut events)
        }
        InspectorTarget::MaterialEditor => {
            showMaterialEditorInspector(ui, tokens, setup, schema, state, &mut events)
        }
        InspectorTarget::ValidationReport => {
            showValidationReportInspector(ui, tokens, validationIssues, groups, &mut events)
        }
        InspectorTarget::None => {
            inspCard(ui, tokens, "SELECTION INSPECTOR", |ui| {
                let m = UiMetrics::forUi(ui, UiDensity::Form);
                ui.label(
                    RichText::new(
                        "Click a surface in the 3D viewport or select a Named Patch, Mesh Patch, or Physics item in the Model Tree.",
                    )
                    .size(m.fontSz)
                    .color(tokens.textMuted),
                );
            });
        }
    }

    events
}

pub fn showCalculatorsWindow(
    ui: &mut Ui,
    tokens: Tokens,
    _setup: &PhysicsSetupState,
    _schema: &PhysicsSchemaRegistry,
    _state: &mut InspectorState,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    inspCard(ui, tokens, "CFD ANALYTICAL CALCULATORS", |ui| {
        uiKit::chip(ui, tokens, m, "Coming Soon", ChipTone::Accent);
        ui.add_space(m.gapY);
        ui.label(
            RichText::new("Engine-native C++ / Eigen3 calculators (mesh-aware y+, Re, Mach, boundary layer prism) are coming soon.")
                .color(tokens.textMuted),
        );
    });
}

#[allow(clippy::too_many_arguments)]
fn showNamedGroupInspector(
    ui: &mut Ui,
    tokens: Tokens,
    gid: u32,
    patches: &mut [PatchInfo],
    groups: &mut [NamedPatchGroup],
    selectedFaces: &BTreeSet<u32>,
    topo: &SceneTopologyCache,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    palettes: &ColorPaletteRegistry,
    state: &mut InspectorState,
    events: &mut InspectorEvents,
) {
    let Some(group) = groups.iter_mut().find(|g| g.id == gid) else {
        inspCard(ui, tokens, "NAMED PATCH", |ui| {
            let m = UiMetrics::forUi(ui, UiDensity::Form);
            ui.label(
                RichText::new("Selected named patch no longer exists.")
                    .size(m.fontSz)
                    .color(tokens.textMuted),
            );
        });
        return;
    };

    let faceSet: BTreeSet<u32> = group.faceIds.iter().copied().collect();
    let totalArea: f64 = faceSet
        .iter()
        .map(|fid| {
            topo.faceAreas
                .get(fid)
                .copied()
                .unwrap_or_else(|| {
                    patches
                        .iter()
                        .find(|p| p.faceId == *fid)
                        .map(|p| p.areaM2)
                        .unwrap_or(0.0)
                })
        })
        .sum::<f64>()
        .max(0.0);

    let m = UiMetrics::forUi(ui, UiDensity::Form);
    inspCard(ui, tokens, "NAMED PATCH", |ui| {
        uiKit::formGrid(ui, &format!("group_hdr_grid_{gid}"), |ui| {
            uiKit::formRow(ui, tokens, "Name", "", |ui, fm| {
                if uiKit::textInput(ui, tokens, fm, &mut group.name, ui.available_width(), "")
                    .changed()
                {
                    events.physicsChanged = true;
                }
            });

            uiKit::formRow(ui, tokens, "CFD Role", "", |ui, fm| {
                let curRoleLabel = schema
                    .role(&group.roleId)
                    .map(|r| r.label.clone())
                    .unwrap_or_else(|| group.roleId.clone());
                let mut roleChanged = false;
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    ("group_role_dd", gid),
                    &curRoleLabel,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for role in &schema.roles {
                            if uiKit::dropdownItem(
                                ui,
                                tokens,
                                dm,
                                group.roleId == role.id,
                                &role.label,
                            ) {
                                group.roleId = role.id.clone();
                                group.fieldBcs.clear();
                                roleChanged = true;
                            }
                        }
                    },
                );
                if roleChanged {
                    for p in patches.iter_mut().filter(|p| faceSet.contains(&p.faceId)) {
                        p.color = group.color;
                    }
                    events.paletteChanged = true;
                    events.physicsChanged = true;
                }
            });

            uiKit::formRow(ui, tokens, "Color (GPU)", "", |ui, fm| {
                if uiKit::colorSwatchPicker(
                    ui,
                    tokens,
                    fm,
                    ("insp_ng_swatch", gid),
                    &mut group.color,
                    palettes,
                    "Choose color from asset palette or custom picker",
                ) {
                    for p in patches.iter_mut().filter(|p| faceSet.contains(&p.faceId)) {
                        p.color = group.color;
                    }
                    events.paletteChanged = true;
                }
                let hex = ColorPaletteRegistry::formatHex(group.color);
                uiKit::monoChip(ui, tokens, fm, &hex);
            });

            uiKit::formRow(ui, tokens, "Visibility", "", |ui, fm| {
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    "Visible",
                    group.visible,
                    tokens.accent,
                    "Toggle group visibility on GPU",
                )
                .clicked()
                {
                    group.visible = !group.visible;
                    for p in patches.iter_mut().filter(|p| faceSet.contains(&p.faceId)) {
                        p.visible = group.visible;
                    }
                    events.paletteChanged = true;
                }
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    "Suppress",
                    group.suppressed,
                    tokens.warn,
                    "Exclude group from Mesher and Solver",
                )
                .clicked()
                {
                    group.suppressed = !group.suppressed;
                    for p in patches.iter_mut().filter(|p| faceSet.contains(&p.faceId)) {
                        p.suppressed = group.suppressed;
                    }
                    events.paletteChanged = true;
                    events.physicsChanged = true;
                }
            });

            uiKit::formRowReadonly(
                ui,
                tokens,
                "Geometry",
                &format!("{} faces · {:.4} m²", group.faceIds.len(), totalArea),
                None,
                false,
            );
        });

        ui.add_space(m.gapY);
        uiKit::row(ui, UiDensity::Form, |ui, fm| {
            if uiKit::pillBtn(ui, tokens, fm, "Select Faces", None, None, "").clicked() {
                events.selectGroupFaces = Some(gid);
            }
            if ui
                .add_enabled_ui(!selectedFaces.is_empty(), |ui| {
                    uiKit::pillBtn(ui, tokens, fm, "+ Add Selected", None, None, "")
                })
                .inner
                .clicked()
            {
                events.addSelectedToGroup = Some(gid);
            }
            if ui
                .add_enabled_ui(!selectedFaces.is_empty(), |ui| {
                    uiKit::pillBtn(ui, tokens, fm, "- Remove Selected", None, None, "")
                })
                .inner
                .clicked()
            {
                events.removeSelectedFromGroup = Some(gid);
            }
        });
    });

    if state.patchFaceFilterGroupId != Some(gid) {
        state.patchFaceFilterGroupId = Some(gid);
        state.patchFaceFilter.clear();
    }

    let faceCount = group.faceIds.len();
    let badgeTxt = if faceCount > 20 {
        format!("{faceCount} · virtual")
    } else {
        format!("{faceCount} faces")
    };
    ui.add_space(m.gapY);
    uiKit::collapsibleSection(
        ui,
        tokens,
        ("ng_assigned_faces", gid),
        SvgIcon::Layers,
        "Assigned Faces",
        SectionHeaderControl::Badge(&badgeTxt, ChipTone::Muted),
        faceCount <= 20,
        |ui| {
            let im = UiMetrics::forUi(ui, UiDensity::Inline);
            let q = state.patchFaceFilter.trim().trim_start_matches('#').to_string();
            let filtered: Vec<u32> = if q.is_empty() {
                group.faceIds.clone()
            } else {
                group
                    .faceIds
                    .iter()
                    .copied()
                    .filter(|fid| fid.to_string().contains(&q))
                    .collect()
            };
            let shownBadge = format!("{} shown", filtered.len());
            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                let filtW = (ui.available_width() - rm.ctrlH * 3.8).max(rm.ctrlH * 4.5);
                uiKit::textInput(
                    ui,
                    tokens,
                    rm,
                    &mut state.patchFaceFilter,
                    filtW,
                    "Filter #faceId...",
                );
                uiKit::chip(ui, tokens, rm, &shownBadge, ChipTone::Muted);
            });
            ui.add_space(im.gapY);
            if filtered.is_empty() {
                uiKit::rowLabel(
                    ui,
                    tokens,
                    im,
                    "No matching faces",
                    tokens.textMuted,
                    false,
                    false,
                    false,
                );
                return;
            }
            let rowH = im.rowH.max(24.0);
            let maxH = (rowH * 8.0).min(210.0);
            egui::ScrollArea::vertical()
                .id_salt(("ng_face_list_scroll", gid))
                .max_height(maxH)
                .auto_shrink([false, true])
                .show_rows(ui, rowH, filtered.len(), |ui, rowRange| {
                    for idx in rowRange {
                        let fid = filtered[idx];
                        let area = topo
                            .faceAreas
                            .get(&fid)
                            .copied()
                            .unwrap_or_else(|| {
                                patches
                                    .iter()
                                    .find(|p| p.faceId == fid)
                                    .map(|p| p.areaM2)
                                    .unwrap_or(0.0)
                            })
                            .max(0.0);
                        let areaStr = format!(
                            "{} m²",
                            freeFOAMProtocol::formatOpenFoamScalar((area * 1e4).round() / 1e4)
                        );
                        let rowResp = ui.scope(|ui| {
                            uiKit::splitRow(
                                ui,
                                UiDensity::Inline,
                                |ui, rm| {

                                    uiKit::rowLabel(
                                        ui,
                                        tokens,
                                        rm,
                                        &format!("Face #{fid}"),
                                        tokens.textPrimary,
                                        false,
                                        false,
                                        false,
                                    );
                                    uiKit::monoChip(ui, tokens, rm, &areaStr);
                                },
                                |ui, rm| {
                                    if uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        rm,
                                        SvgIcon::X,
                                        false,
                                        Some(tokens.err),
                                        "",
                                    )
                                    .clicked()
                                    {
                                        events.removeFaceFromGroup = Some((gid, fid));
                                    }
                                },
                            );
                        }).response;
                        if rowResp.hovered() {
                            events.hoveredInspectorFace = Some(fid);
                        }
                    }
                });
        },
    );

    let _ = setup;
}

#[allow(clippy::too_many_arguments)]
fn showMeshPatchInspector(
    ui: &mut Ui,
    tokens: Tokens,
    mpId: u32,
    selectedMeshPatches: &BTreeSet<u32>,
    meshObject: Option<&mut MeshObjectState>,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    palettes: &ColorPaletteRegistry,
    state: &mut InspectorState,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let Some(mo) = meshObject else {
        inspCard(ui, tokens, "MESH PATCH", |ui| {
            ui.label(
                RichText::new("No active polyMesh loaded.")
                    .size(m.fontSz)
                    .color(tokens.textMuted),
            );
        });
        return;
    };

    let isBatch = selectedMeshPatches.len() > 1 && selectedMeshPatches.contains(&mpId);
    let targetIds: Vec<u32> = if isBatch {
        mo.patches
            .iter()
            .filter(|p| selectedMeshPatches.contains(&p.id))
            .map(|p| p.id)
            .collect()
    } else {
        vec![mpId]
    };

    if targetIds.len() > 1 {
        let count = targetIds.len();
        let firstName = mo
            .patches
            .iter()
            .find(|p| p.id == targetIds[0])
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let lastName = mo
            .patches
            .iter()
            .find(|p| Some(&p.id) == targetIds.last())
            .map(|p| p.name.clone())
            .unwrap_or_default();
        let mut polyTypes: BTreeSet<String> = BTreeSet::new();
        let mut roles: BTreeSet<String> = BTreeSet::new();
        let mut totalFaces: u64 = 0;
        let mut totalArea: f64 = 0.0;
        let mut hasArea = false;
        let mut allVisible = true;
        let mut allSuppressed = true;
        for p in mo.patches.iter().filter(|p| targetIds.contains(&p.id)) {
            if !p.patchType.is_empty() {
                polyTypes.insert(p.patchType.clone());
            }
            roles.insert(p.roleId.clone());
            totalFaces = totalFaces.saturating_add(p.nMeshFaces as u64);
            if let Some(a) = p.areaM2
                && a > 0.0
            {
                totalArea += a;
                hasArea = true;
            }
            if !p.visible {
                allVisible = false;
            }
            if !p.suppressed {
                allSuppressed = false;
            }
        }
        let typeDisplay = if polyTypes.len() == 1 {
            polyTypes.into_iter().next().unwrap_or_default()
        } else if polyTypes.is_empty() {
            "patch".to_string()
        } else {
            "Mixed".to_string()
        };
        let commonRoleId = if roles.len() == 1 {
            roles.iter().next().cloned()
        } else {
            None
        };
        let roleLabel = commonRoleId
            .as_deref()
            .and_then(|rid| schema.role(rid).map(|r| r.label.clone()))
            .unwrap_or_else(|| format!("Mixed ({count} patches)"));

        inspCard(ui, tokens, &format!("MESH PATCHES · {count} SELECTED"), |ui| {
            uiKit::formGrid(ui, &format!("mesh_patch_batch_grid_{mpId}"), |ui| {
                uiKit::formRowReadonly(
                    ui,
                    tokens,
                    "Selection",
                    &format!("{firstName} ... {lastName} ({count})"),
                    Some(tokens.textPrimary),
                    false,
                );
                uiKit::formRowReadonly(ui, tokens, "polyMesh Type", &typeDisplay, None, true);

                uiKit::formRow(ui, tokens, "CFD Role", "", |ui, fm| {
                    uiKit::dropdown(
                        ui,
                        tokens,
                        fm,
                        ("mesh_patch_batch_role_dd", mpId),
                        &roleLabel,
                        DropdownWidth::Fill,
                        |ui, dm| {
                            for role in &schema.roles {
                                let sel = commonRoleId.as_deref() == Some(role.id.as_str());
                                if uiKit::dropdownItem(ui, tokens, dm, sel, &role.label) {
                                    let preset = match role.id.as_str() {
                                        "inlet" => Some(crate::ui::dialogs::bcPopup::BcBoundaryKind::VelocityInlet),
                                        "outlet" => Some(crate::ui::dialogs::bcPopup::BcBoundaryKind::PressureOutlet),
                                        "wall" => Some(crate::ui::dialogs::bcPopup::BcBoundaryKind::Wall),
                                        "symmetry" => Some(crate::ui::dialogs::bcPopup::BcBoundaryKind::Symmetry),
                                        _ => None,
                                    };
                                    for p in mo.patches.iter_mut().filter(|p| targetIds.contains(&p.id)) {
                                        if let Some(k) = preset {
                                            crate::ui::dialogs::bcPopup::applyBoundaryKindPresetForSetup(
                                                k,
                                                &mut p.roleId,
                                                &mut p.fieldBcs,
                                                setup,
                                                schema,
                                            );
                                        } else {
                                            p.roleId = role.id.clone();
                                            p.fieldBcs.clear();
                                        }
                                        p.patchType = freeFOAMProtocol::expectedPolyMeshPatchType(
                                            &p.roleId,
                                            &p.fieldBcs,
                                        )
                                        .to_string();
                                    }
                                    events.paletteChanged = true;
                                    events.physicsChanged = true;
                                }
                            }
                        },
                    );
                });

                uiKit::formRow(ui, tokens, "Boundary Type", "", |ui, fm| {
                    uiKit::dropdown(
                        ui,
                        tokens,
                        fm,
                        ("mesh_patch_batch_bckind_dd", mpId),
                        "Batch Apply BC Preset...",
                        DropdownWidth::Fill,
                        |ui, dm| {
                            for &kind in &crate::ui::dialogs::bcPopup::BcBoundaryKind::ALL {
                                if uiKit::dropdownItem(ui, tokens, dm, false, kind.label()) {
                                    for p in mo.patches.iter_mut().filter(|p| targetIds.contains(&p.id)) {
                                        crate::ui::dialogs::bcPopup::applyBoundaryKindPresetForSetup(
                                            kind,
                                            &mut p.roleId,
                                            &mut p.fieldBcs,
                                            setup,
                                            schema,
                                        );
                                    }
                                    events.paletteChanged = true;
                                    events.physicsChanged = true;
                                }
                            }
                        },
                    );
                });

                uiKit::formRow(ui, tokens, "Visibility", "", |ui, fm| {
                    if uiKit::toggleChip(
                        ui,
                        tokens,
                        fm,
                        if allVisible { "All Visible" } else { "Show All" },
                        allVisible,
                        tokens.accent,
                        "Toggle visibility for all selected mesh patches",
                    )
                    .clicked()
                    {
                        let next = !allVisible;
                        for p in mo.patches.iter_mut().filter(|p| targetIds.contains(&p.id)) {
                            p.visible = next;
                        }
                        events.paletteChanged = true;
                    }
                    if uiKit::toggleChip(
                        ui,
                        tokens,
                        fm,
                        if allSuppressed { "All Suppressed" } else { "Suppress All" },
                        allSuppressed,
                        tokens.warn,
                        "Exclude all selected mesh patches from Solver",
                    )
                    .clicked()
                    {
                        let next = !allSuppressed;
                        for p in mo.patches.iter_mut().filter(|p| targetIds.contains(&p.id)) {
                            p.suppressed = next;
                        }
                        events.paletteChanged = true;
                        events.physicsChanged = true;
                    }
                });

                let stats = if hasArea {
                    format!("{totalFaces} faces · {totalArea:.4} m²")
                } else {
                    format!("{totalFaces} faces")
                };
                uiKit::formRowReadonly(ui, tokens, "Total Faces", &stats, None, false);
            });
            ui.add_space(m.gapY);
            if uiKit::pillBtn(
                ui,
                tokens,
                m,
                "Boundary Conditions Setup...",
                Some(SvgIcon::Wind),
                Some(tokens.accent),
                "Open Boundary Conditions Setup for the selected patches",
            )
            .clicked()
            {
                events.openBcPopupPatch = Some(firstName);
            }
        });
        let _ = state;
        return;
    }

    let Some(mp) = mo.patches.iter_mut().find(|p| p.id == mpId) else {
        inspCard(ui, tokens, "MESH PATCH", |ui| {
            ui.label(
                RichText::new("Selected mesh patch no longer exists.")
                    .size(m.fontSz)
                    .color(tokens.textMuted),
            );
        });
        return;
    };

    inspCard(ui, tokens, "MESH PATCH", |ui| {
        uiKit::formGrid(ui, &format!("mesh_patch_hdr_grid_{mpId}"), |ui| {
            uiKit::formRowReadonly(ui, tokens, "Name", &mp.name, Some(tokens.textPrimary), false);
            if !mp.patchType.is_empty() {
                uiKit::formRowReadonly(ui, tokens, "polyMesh Type", &mp.patchType, None, true);
            }

            uiKit::formRow(ui, tokens, "CFD Role", "", |ui, fm| {
                let curRoleLabel = schema
                    .role(&mp.roleId)
                    .map(|r| r.label.clone())
                    .unwrap_or_else(|| mp.roleId.clone());
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    ("mesh_patch_role_dd", mpId),
                    &curRoleLabel,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for role in &schema.roles {
                            if uiKit::dropdownItem(
                                ui,
                                tokens,
                                dm,
                                mp.roleId == role.id,
                                &role.label,
                            ) {
                                let preset = match role.id.as_str() {
                                    "inlet" => Some(crate::ui::dialogs::bcPopup::BcBoundaryKind::VelocityInlet),
                                    "outlet" => Some(crate::ui::dialogs::bcPopup::BcBoundaryKind::PressureOutlet),
                                    "wall" => Some(crate::ui::dialogs::bcPopup::BcBoundaryKind::Wall),
                                    "symmetry" => Some(crate::ui::dialogs::bcPopup::BcBoundaryKind::Symmetry),
                                    _ => None,
                                };
                                if let Some(k) = preset {
                                    crate::ui::dialogs::bcPopup::applyBoundaryKindPresetForSetup(
                                        k,
                                        &mut mp.roleId,
                                        &mut mp.fieldBcs,
                                        setup,
                                        schema,
                                    );
                                } else {
                                    mp.roleId = role.id.clone();
                                    mp.fieldBcs.clear();
                                }
                                mp.patchType = freeFOAMProtocol::expectedPolyMeshPatchType(
                                    &mp.roleId,
                                    &mp.fieldBcs,
                                )
                                .to_string();
                                events.paletteChanged = true;
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            uiKit::formRow(ui, tokens, "Color", "", |ui, fm| {
                if uiKit::colorSwatchPicker(
                    ui,
                    tokens,
                    fm,
                    ("insp_mp_swatch", mpId),
                    &mut mp.color,
                    palettes,
                    "Choose Mesh Patch color from asset palette or custom picker",
                ) {
                    events.paletteChanged = true;
                }
                let hex = ColorPaletteRegistry::formatHex(mp.color);
                uiKit::monoChip(ui, tokens, fm, &hex);
            });

            uiKit::formRow(ui, tokens, "Visibility", "", |ui, fm| {
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    "Visible",
                    mp.visible,
                    tokens.accent,
                    "Toggle mesh patch visibility on GPU",
                )
                .clicked()
                {
                    mp.visible = !mp.visible;
                    events.paletteChanged = true;
                }
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    "Suppress",
                    mp.suppressed,
                    tokens.warn,
                    "Exclude mesh patch from Solver",
                )
                .clicked()
                {
                    mp.suppressed = !mp.suppressed;
                    events.paletteChanged = true;
                    events.physicsChanged = true;
                }
            });

            let stats = match mp.areaM2 {
                Some(a) if a > 0.0 => format!("{} faces · {:.4} m²", mp.nMeshFaces, a),
                _ => format!("{} faces", mp.nMeshFaces),
            };
            uiKit::formRowReadonly(ui, tokens, "Mesh Faces", &stats, None, false);

            if let Some(fid) = mp.faceId {
                uiKit::formRowReadonly(ui, tokens, "CAD Link", &format!("Face #{fid}"), None, true);
            }
        });
        ui.add_space(m.gapY);
        if uiKit::pillBtn(
            ui,
            tokens,
            m,
            "Boundary Conditions Setup...",
            Some(SvgIcon::Wind),
            Some(tokens.accent),
            "Open Boundary Conditions Setup for this patch",
        )
        .clicked()
        {
            events.openBcPopupPatch = Some(mp.name.clone());
        }
    });

    let _ = state;
}

fn showSelectionToolsBar(
    ui: &mut Ui,
    tokens: Tokens,
    angleSelectDeg: &mut f32,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    ui.horizontal_wrapped(|ui| {
        ui.set_min_height(m.rowH);
        ui.spacing_mut().item_spacing = egui::vec2(m.gapX, m.gapY);
        let mut ang = *angleSelectDeg as f64;
        if uiKit::dragF64(ui, tokens, m, &mut ang, 0.5, 1.0..=90.0, "Angle", "°", 1, "") {
            *angleSelectDeg = ang as f32;
        }
        if uiKit::pillBtn(ui, tokens, m, "By Angle (A)", None, None, "").clicked() {
            events.selectByAngle = true;
        }
        if uiKit::pillBtn(ui, tokens, m, "Grow (+)", None, None, "").clicked() {
            events.growSelection = true;
        }
        if uiKit::pillBtn(ui, tokens, m, "Shrink (-)", None, None, "").clicked() {
            events.shrinkSelection = true;
        }
        if uiKit::pillBtn(ui, tokens, m, "Clear (Esc)", None, None, "").clicked() {
            events.clearSelection = true;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn showFaceSelectionInspector(
    ui: &mut Ui,
    tokens: Tokens,
    singleFid: Option<u32>,
    patches: &[PatchInfo],
    groups: &[NamedPatchGroup],
    selectedFaces: &BTreeSet<u32>,
    topo: &SceneTopologyCache,
    angleSelectDeg: &mut f32,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let effSingleFid = singleFid.or_else(|| {
        if selectedFaces.len() == 1 {
            selectedFaces.iter().next().copied()
        } else {
            None
        }
    });
    let title = if effSingleFid.is_some() {
        "SINGLE FACE"
    } else {
        "MULTI-FACE SELECTION"
    };

    inspCard(ui, tokens, title, |ui| {
        let mut ownerGroup: Option<&NamedPatchGroup> = None;
        if let Some(fid) = effSingleFid {
            let patch = patches.iter().find(|p| p.faceId == fid);
            let tris = patch.map(|p| p.triCount).unwrap_or(0);
            let area = topo
                .faceAreas
                .get(&fid)
                .copied()
                .unwrap_or_else(|| patch.map(|p| p.areaM2).unwrap_or(0.0))
                .max(0.0);
            let normal = topo.faceNormals.get(&fid).copied().unwrap_or([0.0, 0.0, 0.0]);
            ownerGroup = groups.iter().find(|g| g.faceIds.contains(&fid));

            metricRow(ui, tokens, "Face ID", &format!("#{fid}"));
            metricRow(ui, tokens, "Triangles", &format!("{tris} tris"));
            metricRow(ui, tokens, "Area [m²]", &format!("{area:.5} m²"));
            metricRow(
                ui,
                tokens,
                "Avg. Normal",
                &format!("({:.3}, {:.3}, {:.3})", normal[0], normal[1], normal[2]),
            );
            ui.separator();
            metricRow(
                ui,
                tokens,
                "Named Patch",
                ownerGroup.map(|g| g.name.as_str()).unwrap_or("Unassigned"),
            );
        } else {
            let totalArea: f64 = selectedFaces
                .iter()
                .map(|fid| {
                    topo.faceAreas
                        .get(fid)
                        .copied()
                        .unwrap_or_else(|| {
                            patches
                                .iter()
                                .find(|p| p.faceId == *fid)
                                .map(|p| p.areaM2)
                                .unwrap_or(0.0)
                        })
                })
                .sum::<f64>()
                .max(0.0);
            let mut bmin = [f32::INFINITY; 3];
            let mut bmax = [f32::NEG_INFINITY; 3];
            let mut hasBbox = false;
            for fid in selectedFaces {
                if let Some((mn, mx)) = topo.faceBboxes.get(fid) {
                    hasBbox = true;
                    for k in 0..3 {
                        bmin[k] = bmin[k].min(mn[k]);
                        bmax[k] = bmax[k].max(mx[k]);
                    }
                }
            }
            let span = if hasBbox {
                [
                    (bmax[0] - bmin[0]).max(0.0),
                    (bmax[1] - bmin[1]).max(0.0),
                    (bmax[2] - bmin[2]).max(0.0),
                ]
            } else {
                [0.0; 3]
            };
            metricRow(ui, tokens, "Selected Faces", &format!("{}", selectedFaces.len()));
            metricRow(ui, tokens, "Total Area [m²]", &format!("{totalArea:.5} m²"));
            metricRow(
                ui,
                tokens,
                "BBox Span (dx, dy, dz)",
                &format!("{:.3} × {:.3} × {:.3} m", span[0], span[1], span[2]),
            );
        }

        ui.add_space(m.gapY * 1.2);
        if let Some(g) = ownerGroup {
            uiKit::row(ui, UiDensity::Form, |ui, fm| {
                if uiKit::pillBtn(ui, tokens, fm, "Open Group", None, Some(tokens.accent), "")
                    .clicked()
                {
                    events.focusValidationGroup = Some(g.id);
                }
                if uiKit::pillBtn(ui, tokens, fm, "Create Named Patch (N)", None, None, "").clicked()
                {
                    events.openQuickNamedPatch = true;
                }
            });
        } else {
            uiKit::row(ui, UiDensity::Form, |ui, fm| {
                if uiKit::pillBtn(
                    ui,
                    tokens,
                    fm,
                    "+ Create Named Patch (N)",
                    None,
                    Some(tokens.accent),
                    "",
                )
                .clicked()
                {
                    events.openQuickNamedPatch = true;
                }
            });
            if !groups.is_empty() {
                ui.add_space(m.gapY);
                uiKit::dropdown(
                    ui,
                    tokens,
                    m,
                    ("face_append_group_dd", effSingleFid.unwrap_or(0)),
                    "Append to Existing Patch...",
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for g in groups {
                            if uiKit::dropdownItem(ui, tokens, dm, false, &g.name) {
                                events.appendSelectedToGroup = Some(g.id);
                            }
                        }
                    },
                );
            }
        }

        ui.add_space(m.gapY);
        showSelectionToolsBar(ui, tokens, angleSelectDeg, events);
    });
}

fn naturalDivTermLabel(term: &str) -> String {
    match term {
        "div(phi,U)" => "Velocity (U)".into(),
        "div(phi,k)" => "Turbulence Energy (k)".into(),
        "div(phi,omega)" => "Specific Dissipation (ω)".into(),
        "div(phi,epsilon)" => "Dissipation Rate (ε)".into(),
        "div(phi,nuTilda)" => "Modified Viscosity (ν̃)".into(),
        "div(phi,alpha)" => "Phase Fraction (α)".into(),
        "div(phirb,alpha)" => "Interface Compression".into(),
        "div(phi,h)" => "Enthalpy (h)".into(),
        "div(phi,e)" => "Internal Energy (e)".into(),
        "div(phi,K)" => "Kinetic Energy (K)".into(),
        "div(phi,T)" => "Temperature (T)".into(),
        other => other.to_string(),
    }
}

fn showSolverSchemesInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    ofCapabilities: &OpenFoamCapabilities,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let solver = schema.solver(&setup.solverId);
    let isTransient = solver.is_some_and(|s| s.timeMode == "transient");
    let isComp = solver.is_some_and(|s| s.pressureMode == "static" || s.requiresThermo);
    let isVof = solver.is_some_and(|s| s.requiresVof);
    let activeIds: Vec<String> = schema
        .resolveActiveFields(&setup.solverId, &setup.turbulenceId)
        .into_iter()
        .map(|f| f.id.clone())
        .collect();
    let cat = &schema.solveCatalog;

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::FileCode, "Core Discretization");
        uiKit::formGrid(ui, "sc_fvs_core_grid", |ui| {
            uiKit::formRow(ui, tokens, "Time Derivative", "solve.schemes.ddt", |ui, fm| {
                let cur = setup.fvSchemes.ddtDefault.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_ddt_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.ddtSchemes {
                            let allowed = SolverConstraintEngine::isDdtAllowed(isTransient, opt);
                            if uiKit::dropdownItemEnabled(
                                ui,
                                tokens,
                                dm,
                                setup.fvSchemes.ddtDefault == *opt,
                                allowed,
                                opt,
                            ) {
                                setup.fvSchemes.ddtDefault = opt.clone();
                                SolverConstraintEngine::propagate(
                                    setup,
                                    schema,
                                    Some(ofCapabilities),
                                    ConstraintOrigin::DdtChanged,
                                );
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            uiKit::formRow(ui, tokens, "Gradient", "solve.schemes.grad", |ui, fm| {
                let cur = setup.fvSchemes.gradDefault.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_grad_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.gradSchemes {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.fvSchemes.gradDefault == *opt, opt) {
                                setup.fvSchemes.gradDefault = opt.clone();
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            uiKit::formRow(ui, tokens, "Laplacian", "solve.schemes.laplacian", |ui, fm| {
                let cur = setup.fvSchemes.laplacianDefault.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_lap_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.laplacianSchemes {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.fvSchemes.laplacianDefault == *opt, opt) {
                                setup.fvSchemes.laplacianDefault = opt.clone();
                                SolverConstraintEngine::propagate(
                                    setup,
                                    schema,
                                    Some(ofCapabilities),
                                    ConstraintOrigin::LaplacianChanged,
                                );
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            uiKit::formRow(ui, tokens, "Interpolation", "solve.schemes.interpolation", |ui, fm| {
                let cur = setup.fvSchemes.interpolationDefault.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_interp_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.interpolationSchemes {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.fvSchemes.interpolationDefault == *opt, opt) {
                                setup.fvSchemes.interpolationDefault = opt.clone();
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            uiKit::formRow(ui, tokens, "Surface Normal", "solve.schemes.snGrad", |ui, fm| {
                let cur = setup.fvSchemes.snGradDefault.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_sngrad_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.snGradSchemes {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.fvSchemes.snGradDefault == *opt, opt) {
                                setup.fvSchemes.snGradDefault = opt.clone();
                                SolverConstraintEngine::propagate(
                                    setup,
                                    schema,
                                    Some(ofCapabilities),
                                    ConstraintOrigin::SnGradChanged,
                                );
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            uiKit::formRow(ui, tokens, "Wall Distance", "solve.schemes.wallDist", |ui, fm| {
                let cur = setup.wallDistMethod.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_walldist_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.wallDistMethods {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.wallDistMethod == *opt, opt) {
                                setup.wallDistMethod = opt.clone();
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });
        });
    });

    ui.add_space(m.gapY);
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Wind, "Convection Schemes");
        let mut divTerms: Vec<String> = Vec::new();
        if activeIds.iter().any(|x| x == "U") {
            divTerms.push("div(phi,U)".into());
        }
        for fid in ["k", "omega", "epsilon", "nuTilda"] {
            if activeIds.iter().any(|x| x == fid) {
                divTerms.push(format!("div(phi,{fid})"));
            }
        }
        if isVof || activeIds.iter().any(|x| x == "alpha.water") {
            divTerms.push("div(phi,alpha)".into());
            divTerms.push("div(phirb,alpha)".into());
        }
        if isComp || solver.is_some_and(|s| s.requiresThermo) {
            divTerms.push("div(phi,h)".into());
            divTerms.push("div(phi,K)".into());
        } else if activeIds.iter().any(|x| x == "T") || solver.is_some_and(|s| s.requiresEnergy) {
            divTerms.push("div(phi,T)".into());
        }

        uiKit::formGrid(ui, "sc_fvs_div_grid", |ui| {
            for term in &divTerms {
                let opts: &[String] = if term == "div(phi,U)" {
                    &cat.divVelocitySchemes
                } else if term.contains("alpha") {
                    &cat.divAlphaSchemes
                } else {
                    &cat.divScalarSchemes
                };
                let cur = setup
                    .fvSchemes
                    .divSchemes
                    .get(term)
                    .cloned()
                    .unwrap_or_else(|| opts.first().cloned().unwrap_or_default());
                let label = naturalDivTermLabel(term);
                uiKit::formRow(ui, tokens, &label, "solve.schemes.div", |ui, fm| {
                    uiKit::dropdown(
                        ui,
                        tokens,
                        fm,
                        ("sc_div_dd", term),
                        &cur,
                        DropdownWidth::Fill,
                        |ui, dm| {
                            for opt in opts {
                                if uiKit::dropdownItem(ui, tokens, dm, cur == *opt, opt) {
                                    setup.fvSchemes.divSchemes.insert(term.clone(), opt.clone());
                                    events.physicsChanged = true;
                                }
                            }
                        },
                    );
                });
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn showSolverSolutionInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    ofCapabilities: &OpenFoamCapabilities,
    state: &mut InspectorState,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let solver = schema.solver(&setup.solverId);
    let isVof = solver.is_some_and(|s| s.requiresVof);
    let algo = solver
        .map(|s| s.algorithm.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("SIMPLE");
    let activeIds: Vec<String> = schema
        .resolveActiveFields(&setup.solverId, &setup.turbulenceId)
        .into_iter()
        .map(|f| f.id.clone())
        .collect();
    let cat = &schema.solveCatalog;


    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Cpu, "Linear Solvers");
        let pKey = solver.map(|s| s.pressureField.as_str()).unwrap_or("p");
        let isThermo = solver.is_some_and(|s| s.requiresThermo);
        let mut solFields: Vec<String> = activeIds
            .iter()
            .filter(|id| {
                !matches!(id.as_str(), "nut" | "alphat")
                    && !(pKey == "p_rgh" && id.as_str() == "p")
                    && !(isThermo && id.as_str() == "T")
            })
            .cloned()
            .collect();
        if isThermo && !solFields.iter().any(|x| x == "h") {
            solFields.push("h".to_string());
        }
        if !solFields.iter().any(|x| x == "Phi") {
            solFields.push("Phi".to_string());
        }
        if !solFields.iter().any(|x| x == &state.activeSolverField) {
            state.activeSolverField = solFields.first().cloned().unwrap_or_else(|| "p".into());
        }

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(m.gapX, m.gapY);
            for fid in &solFields {
                let active = state.activeSolverField == *fid;
                if uiKit::toggleChip(ui, tokens, m, fid, active, tokens.accent, "").clicked() {
                    state.activeSolverField = fid.clone();
                }
            }
        });

        ui.add_space(m.gapY);
        let fieldKey = state.activeSolverField.clone();
        let mut lcfg = setup
            .fvSolution
            .solvers
            .get(&fieldKey)
            .cloned()
            .unwrap_or_else(|| {
                if fieldKey == "Phi" {
                    LinearSolverConfig::defaultPhi()
                } else if SolverConstraintEngine::isFieldSymmetric(&fieldKey, &setup.solverId) {
                    LinearSolverConfig::defaultPressure()
                } else {
                    LinearSolverConfig::defaultTransport()
                }
            });
        let mut originToRun: Option<ConstraintOrigin> = None;
        let mut lcfgChanged = false;

        uiKit::formGrid(ui, &format!("sc_linsol_grid_{fieldKey}"), |ui| {
            uiKit::formRow(ui, tokens, "Solver", "solve.solution.solver", |ui, fm| {
                let cur = lcfg.solver.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    ("sc_ls_solver_dd", &fieldKey),
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.linearSolvers {
                            let allowed = SolverConstraintEngine::isLinearSolverAllowed(
                                &fieldKey,
                                &setup.solverId,
                                opt,
                                Some(ofCapabilities),
                            );
                            if uiKit::dropdownItemEnabled(ui, tokens, dm, lcfg.solver == *opt, allowed, opt) {
                                lcfg.solver = opt.clone();
                                lcfgChanged = true;
                                originToRun = Some(ConstraintOrigin::LinearSolverChanged(fieldKey.clone()));
                            }
                        }
                    },
                );
            });

            if matches!(lcfg.solver.as_str(), "GAMG" | "smoothSolver") {
                uiKit::formRow(ui, tokens, "Smoother", "solve.solution.smoother", |ui, fm| {
                    let cur = lcfg.smoother.clone();
                    uiKit::dropdown(
                        ui,
                        tokens,
                        fm,
                        ("sc_ls_sm_dd", &fieldKey),
                        &cur,
                        DropdownWidth::Fill,
                        |ui, dm| {
                            for opt in &cat.smoothers {
                                let allowed = SolverConstraintEngine::isSmootherAllowed(
                                    &fieldKey,
                                    &setup.solverId,
                                    opt,
                                    Some(ofCapabilities),
                                );
                                if uiKit::dropdownItemEnabled(ui, tokens, dm, lcfg.smoother == *opt, allowed, opt) {
                                    lcfg.smoother = opt.clone();
                                    lcfgChanged = true;
                                    originToRun = Some(ConstraintOrigin::SmootherChanged(fieldKey.clone()));
                                }
                            }
                        },
                    );
                });
            } else if matches!(lcfg.solver.as_str(), "PCG" | "FPCG" | "PBiCGStab" | "PBiCG") {
                uiKit::formRow(ui, tokens, "Preconditioner", "solve.solution.preconditioner", |ui, fm| {
                    let cur = lcfg.preconditioner.clone();
                    uiKit::dropdown(
                        ui,
                        tokens,
                        fm,
                        ("sc_ls_pre_dd", &fieldKey),
                        &cur,
                        DropdownWidth::Fill,
                        |ui, dm| {
                            for opt in &cat.preconditioners {
                                let allowed = SolverConstraintEngine::isPreconditionerAllowed(
                                    &fieldKey,
                                    &setup.solverId,
                                    opt,
                                    Some(ofCapabilities),
                                );
                                if uiKit::dropdownItemEnabled(ui, tokens, dm, lcfg.preconditioner == *opt, allowed, opt) {
                                    lcfg.preconditioner = opt.clone();
                                    lcfgChanged = true;
                                    originToRun = Some(ConstraintOrigin::PreconditionerChanged(fieldKey.clone()));
                                }
                            }
                        },
                    );
                });
            }

            if uiKit::formRowF64(
                ui,
                tokens,
                "Absolute Tolerance",
                &mut lcfg.tolerance,
                1e-7,
                1e-15..=1.0,
                "",
                "solve.solution.tolerance",
            ) {
                lcfgChanged = true;
            }
            if uiKit::formRowF64(
                ui,
                tokens,
                "Relative Tolerance",
                &mut lcfg.relTol,
                0.01,
                0.0..=1.0,
                "",
                "solve.solution.tolerance",
            ) {
                lcfgChanged = true;
            }

            if lcfg.solver == "GAMG" {
                let mut coarse = lcfg.nCellsInCoarsestLevel as usize;
                if uiKit::formRowUsize(
                    ui,
                    tokens,
                    "Coarsest Cells",
                    &mut coarse,
                    1..=10_000,
                    "",
                    "solve.solution.gamg",
                ) {
                    lcfg.nCellsInCoarsestLevel = coarse as u32;
                    lcfgChanged = true;
                }
                let mut post = lcfg.nPostSweeps as usize;
                if uiKit::formRowUsize(
                    ui,
                    tokens,
                    "Post-Sweeps",
                    &mut post,
                    0..=10,
                    "",
                    "solve.solution.gamg",
                ) {
                    lcfg.nPostSweeps = post as u32;
                    lcfgChanged = true;
                }
            }
        });

        if lcfgChanged {
            setup.fvSolution.solvers.insert(fieldKey, lcfg);
            if let Some(orig) = originToRun {
                SolverConstraintEngine::propagate(setup, schema, Some(ofCapabilities), orig);
            }
            events.physicsChanged = true;
        }
    });


    ui.add_space(m.gapY);
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Cog, &format!("{algo} Coupling"));
        uiKit::formGrid(ui, "sc_algo_grid", |ui| {
            if uiKit::formRowUsize(
                ui,
                tokens,
                "Non-Ortho Loops",
                &mut setup.nNonOrthoCorrectors,
                0..=10,
                "",
                "solve.solution.nonOrtho",
            ) {
                SolverConstraintEngine::propagate(
                    setup,
                    schema,
                    Some(ofCapabilities),
                    ConstraintOrigin::NonOrthoChanged,
                );
                events.physicsChanged = true;
            }

            if algo == "SIMPLE" {
                uiKit::formRow(ui, tokens, "SIMPLEC Consistent", "solve.solution.consistent", |ui, fm| {
                    let lbl = if setup.fvSolution.consistent { "ON" } else { "OFF" };
                    if uiKit::toggleChip(ui, tokens, fm, lbl, setup.fvSolution.consistent, tokens.accent, "").clicked() {
                        setup.fvSolution.consistent = !setup.fvSolution.consistent;
                        SolverConstraintEngine::propagate(
                            setup,
                            schema,
                            Some(ofCapabilities),
                            ConstraintOrigin::SimpleConsistentChanged,
                        );
                        events.physicsChanged = true;
                    }
                });
            } else if algo == "PIMPLE" {
                let mut nOut = setup.fvSolution.nOuterCorrectors as usize;
                if uiKit::formRowUsize(ui, tokens, "Outer Loops", &mut nOut, 1..=100, "", "solve.solution.pimple") {
                    setup.fvSolution.nOuterCorrectors = nOut as u32;
                    events.physicsChanged = true;
                }
                let mut nCor = setup.fvSolution.nCorrectors as usize;
                if uiKit::formRowUsize(ui, tokens, "Pressure Loops", &mut nCor, 1..=20, "", "solve.solution.pimple") {
                    setup.fvSolution.nCorrectors = nCor as u32;
                    events.physicsChanged = true;
                }
                uiKit::formRow(ui, tokens, "Momentum Predictor", "solve.solution.pimple", |ui, fm| {
                    let lbl = if setup.fvSolution.momentumPredictor { "ON" } else { "OFF" };
                    if uiKit::toggleChip(ui, tokens, fm, lbl, setup.fvSolution.momentumPredictor, tokens.accent, "").clicked() {
                        setup.fvSolution.momentumPredictor = !setup.fvSolution.momentumPredictor;
                        events.physicsChanged = true;
                    }
                });
                uiKit::formRow(ui, tokens, "Turbulence Final Only", "solve.solution.pimple", |ui, fm| {
                    let lbl = if setup.fvSolution.turbOnFinalIterOnly { "ON" } else { "OFF" };
                    if uiKit::toggleChip(ui, tokens, fm, lbl, setup.fvSolution.turbOnFinalIterOnly, tokens.accent, "").clicked() {
                        setup.fvSolution.turbOnFinalIterOnly = !setup.fvSolution.turbOnFinalIterOnly;
                        events.physicsChanged = true;
                    }
                });
            } else if algo == "PISO" {
                let mut nCor = setup.fvSolution.nCorrectors as usize;
                if uiKit::formRowUsize(ui, tokens, "Pressure Loops", &mut nCor, 1..=20, "", "solve.solution.pimple") {
                    setup.fvSolution.nCorrectors = nCor as u32;
                    events.physicsChanged = true;
                }
            }

            uiKit::formRow(ui, tokens, "Reference Pressure", "solve.solution.pRef", |ui, fm| {
                let lbl = if setup.fvSolution.forcePRef { "ON" } else { "OFF" };
                if uiKit::toggleChip(ui, tokens, fm, lbl, setup.fvSolution.forcePRef, tokens.accent, "").clicked() {
                    setup.fvSolution.forcePRef = !setup.fvSolution.forcePRef;
                    events.physicsChanged = true;
                }
            });
            if setup.fvSolution.forcePRef {
                let mut cell = setup.fvSolution.pRefCell as usize;
                if uiKit::formRowUsize(ui, tokens, "Reference Cell", &mut cell, 0..=10_000_000, "", "solve.solution.pRef") {
                    setup.fvSolution.pRefCell = cell as u32;
                    events.physicsChanged = true;
                }
                if uiKit::formRowF64(ui, tokens, "Reference Value", &mut setup.fvSolution.pRefValue, 1.0, -1e9..=1e9, "", "solve.solution.pRef") {
                    events.physicsChanged = true;
                }
            }
        });
    });

    if isVof {
        ui.add_space(m.gapY);
        uiKit::card(ui, tokens, |ui| {
            uiKit::sectionHeader(ui, tokens, SvgIcon::Droplet, "VOF Interface (MULES)");
            uiKit::formGrid(ui, "sc_mules_grid", |ui| {
                let mut nAc = setup.fvSolution.nAlphaCorr as usize;
                if uiKit::formRowUsize(ui, tokens, "Interface Loops", &mut nAc, 1..=20, "", "solve.solution.mules") {
                    setup.fvSolution.nAlphaCorr = nAc as u32;
                    events.physicsChanged = true;
                }
                let mut nSub = setup.fvSolution.nAlphaSubCycles as usize;
                if uiKit::formRowUsize(ui, tokens, "Sub-Cycles", &mut nSub, 1..=20, "", "solve.solution.mules") {
                    setup.fvSolution.nAlphaSubCycles = nSub as u32;
                    events.physicsChanged = true;
                }
                if uiKit::formRowF64(ui, tokens, "Compression Factor", &mut setup.fvSolution.cAlpha, 0.1, 0.0..=4.0, "", "solve.solution.mules") {
                    events.physicsChanged = true;
                }
                uiKit::formRow(ui, tokens, "Semi-Implicit MULES", "solve.solution.mules", |ui, fm| {
                    let lbl = if setup.fvSolution.mulesCorr { "ON" } else { "OFF" };
                    if uiKit::toggleChip(ui, tokens, fm, lbl, setup.fvSolution.mulesCorr, tokens.accent, "").clicked() {
                        setup.fvSolution.mulesCorr = !setup.fvSolution.mulesCorr;
                        events.physicsChanged = true;
                    }
                });
            });
        });
    }
}

fn showSolverResidualInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let solver = schema.solver(&setup.solverId);
    let activeIds: Vec<String> = schema
        .resolveActiveFields(&setup.solverId, &setup.turbulenceId)
        .into_iter()
        .map(|f| f.id.clone())
        .collect();
    let pKey = solver.map(|s| s.pressureField.as_str()).unwrap_or("p");

    let isThermo = solver.is_some_and(|s| s.requiresThermo);
    let mut eqKeys: Vec<String> = activeIds
        .iter()
        .filter(|id| {
            *id != pKey
                && *id != "nut"
                && *id != "alphat"
                && !(pKey == "p_rgh" && id.as_str() == "p")
                && !(isThermo && id.as_str() == "T")
        })
        .cloned()
        .collect();
    if isThermo && !eqKeys.iter().any(|x| x == "h") {
        eqKeys.push("h".to_string());
    }

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Activity, "Under-Relaxation");
        let mut fieldKeys: Vec<String> = vec![pKey.to_string()];
        if isThermo {
            fieldKeys.push("rho".into());
        }

        uiKit::formGrid(ui, "sc_relax_grid", |ui| {
            for key in &fieldKeys {
                let mut val = setup.relaxationFields.get(key).copied().unwrap_or(0.3);
                uiKit::formRow(ui, tokens, key, "solve.solution.relaxation", |ui, fm| {
                    if uiKit::dragF64(ui, tokens, fm, &mut val, 0.02, 0.01..=1.0, "", "", 3, "") {
                        setup.relaxationFields.insert(key.clone(), val);
                        events.physicsChanged = true;
                    }
                });
            }
            for key in &eqKeys {
                let mut val = setup.relaxationEquations.get(key).copied().unwrap_or(0.7);
                uiKit::formRow(ui, tokens, key, "solve.solution.relaxation", |ui, fm| {
                    if uiKit::dragF64(ui, tokens, fm, &mut val, 0.02, 0.01..=1.0, "", "", 3, "") {
                        setup.relaxationEquations.insert(key.clone(), val);
                        events.physicsChanged = true;
                    }
                });
            }
        });
    });

    ui.add_space(m.gapY);
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::CheckSquare, "Residual Targets");
        let mut resKeys: Vec<String> = vec![pKey.to_string()];
        for k in &eqKeys {
            if !resKeys.iter().any(|x| x == k) {
                resKeys.push(k.clone());
            }
        }
        uiKit::formGrid(ui, "sc_res_grid", |ui| {
            for key in &resKeys {
                let mut val = setup.residualTargets.get(key).copied().unwrap_or(1e-4);
                let step = (val * 0.1).max(1e-8);
                uiKit::formRow(ui, tokens, key, "solve.solution.residualControl", |ui, fm| {
                    if uiKit::dragF64(ui, tokens, fm, &mut val, step, 1e-12..=1.0, "", "", 8, "") {
                        setup.residualTargets.insert(key.clone(), val);
                        events.physicsChanged = true;
                    }
                });
            }
        });
    });
}

#[allow(clippy::too_many_arguments)]
fn showRunControlInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    discoveredOfInstalls: &[OpenFoamInstall],
    ofCapabilities: &OpenFoamCapabilities,
    ofInstallsProbed: bool,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let solver = schema.solver(&setup.solverId);
    let isTransient = solver.is_some_and(|s| s.timeMode == "transient");
    let isVof = solver.is_some_and(|s| s.requiresVof);
    let cat = &schema.solveCatalog;

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Clock, "Time Control");
        uiKit::formGrid(ui, "sc_ctrl_time_grid", |ui| {
            uiKit::formRow(ui, tokens, "Start", "solve.control.startFrom", |ui, fm| {
                let cur = setup.controlDict.startFrom.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_startfrom_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.startFromOptions {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.controlDict.startFrom == *opt, opt) {
                                setup.controlDict.startFrom = opt.clone();
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            if setup.controlDict.startFrom == "startTime"
                && uiKit::formRowF64(
                    ui,
                    tokens,
                    "Start Time",
                    &mut setup.controlDict.startTime,
                    0.1,
                    0.0..=1e7,
                    if isTransient { "s" } else { "it" },
                    "solve.control.startFrom",
                )
            {
                events.physicsChanged = true;
            }

            uiKit::formRow(ui, tokens, "Stop", "solve.control.stopAt", |ui, fm| {
                let cur = setup.controlDict.stopAt.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_stopat_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.stopAtOptions {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.controlDict.stopAt == *opt, opt) {
                                setup.controlDict.stopAt = opt.clone();
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            if uiKit::formRowF64(
                ui,
                tokens,
                "End Time",
                &mut setup.endTime,
                if isTransient { 0.1 } else { 10.0 },
                1e-6..=1e7,
                if isTransient { "s" } else { "it" },
                "solve.control.endTime",
            ) {
                events.physicsChanged = true;
            }

            if uiKit::formRowF64(
                ui,
                tokens,
                "Time Step",
                &mut setup.deltaT,
                if isTransient { 0.001 } else { 0.1 },
                1e-9..=1e4,
                if isTransient { "s" } else { "" },
                "solve.control.deltaT",
            ) {
                events.physicsChanged = true;
            }

            if isTransient {
                uiKit::formRow(
                    ui,
                    tokens,
                    "Adaptive Step",
                    "solve.control.adjustTimeStep",
                    |ui, fm| {
                        let lbl = if setup.controlDict.adjustTimeStep { "ON" } else { "OFF" };
                        if uiKit::toggleChip(
                            ui,
                            tokens,
                            fm,
                            lbl,
                            setup.controlDict.adjustTimeStep,
                            tokens.accent,
                            "",
                        )
                        .clicked()
                        {
                            setup.controlDict.adjustTimeStep = !setup.controlDict.adjustTimeStep;
                            SolverConstraintEngine::propagate(
                                setup,
                                schema,
                                Some(ofCapabilities),
                                ConstraintOrigin::AdaptiveStepChanged,
                            );
                            events.physicsChanged = true;
                        }
                    },
                );
                if setup.controlDict.adjustTimeStep {
                    if uiKit::formRowF64(
                        ui,
                        tokens,
                        "Max Courant",
                        &mut setup.controlDict.maxCo,
                        0.05,
                        0.01..=20.0,
                        "",
                        "solve.control.maxCo",
                    ) {
                        events.physicsChanged = true;
                    }
                    if isVof
                        && uiKit::formRowF64(
                            ui,
                            tokens,
                            "Max Alpha Courant",
                            &mut setup.controlDict.maxAlphaCo,
                            0.05,
                            0.01..=5.0,
                            "",
                            "solve.control.maxCo",
                        )
                    {
                        events.physicsChanged = true;
                    }
                    if uiKit::formRowF64(
                        ui,
                        tokens,
                        "Max Time Step",
                        &mut setup.controlDict.maxDeltaT,
                        0.01,
                        1e-9..=1e4,
                        "s",
                        "solve.control.maxCo",
                    ) {
                        events.physicsChanged = true;
                    }
                }
            }

            let mut allVersions = OpenFoamInstall::standardCatalog();
            for det in discoveredOfInstalls {
                if !allVersions.iter().any(|x| x.id == det.id) {
                    allVersions.push(det.clone());
                }
            }
            let curVerLabel = allVersions
                .iter()
                .find(|v| v.id == setup.ofVersion)
                .map(|v| v.label.clone())
                .or_else(|| discoveredOfInstalls.first().map(|v| v.label.clone()))
                .unwrap_or_else(|| setup.ofFlavor.label().to_string());

            uiKit::formRow(ui, tokens, "OpenFOAM Version", "solve.control.flavor", |ui, fm| {
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_of_version_dd",
                    &curVerLabel,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for ver in &allVersions {
                            let installed = discoveredOfInstalls.iter().any(|d| d.id == ver.id);
                            let isSel = setup.ofVersion == ver.id;
                            let itemLbl = if installed {
                                ver.label.clone()
                            } else {
                                format!("{} · not installed", ver.label)
                            };
                            if uiKit::dropdownItemEnabled(ui, tokens, dm, isSel, installed, &itemLbl) {
                                setup.ofVersion = ver.id.clone();
                                setup.ofFlavor = ver.flavor;
                                events.physicsChanged = true;
                            }
                        }
                        if !ofInstallsProbed {
                            uiKit::dropdownItemEnabled(
                                ui,
                                tokens,
                                dm,
                                false,
                                false,
                                "Detecting WSL OpenFOAM installations...",
                            );
                        }
                    },
                );
            });
        });
    });

    ui.add_space(m.gapY);
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Save, "Write & Format");
        uiKit::formGrid(ui, "sc_ctrl_write_grid", |ui| {
            uiKit::formRow(ui, tokens, "Write Trigger", "solve.control.writeControl", |ui, fm| {
                let cur = setup.controlDict.writeControl.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_wctrl_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.writeControlOptions {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.controlDict.writeControl == *opt, opt) {
                                setup.controlDict.writeControl = opt.clone();
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            if uiKit::formRowF64(
                ui,
                tokens,
                "Write Interval",
                &mut setup.writeInterval,
                if isTransient { 0.05 } else { 10.0 },
                1e-6..=1e7,
                "",
                "solve.control.writeInterval",
            ) {
                events.physicsChanged = true;
            }

            if uiKit::formRowUsize(
                ui,
                tokens,
                "Keep Last Writes",
                &mut setup.purgeWrite,
                0..=1000,
                "",
                "solve.control.purgeWrite",
            ) {
                events.physicsChanged = true;
            }

            uiKit::formRow(ui, tokens, "File Format", "solve.control.writeFormat", |ui, fm| {
                let cur = setup.controlDict.writeFormat.clone();
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_wfmt_dd",
                    &cur,
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for opt in &cat.writeFormatOptions {
                            if uiKit::dropdownItem(ui, tokens, dm, setup.controlDict.writeFormat == *opt, opt) {
                                setup.controlDict.writeFormat = opt.clone();
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });

            uiKit::formRow(ui, tokens, "Compression", "solve.control.writeFormat", |ui, fm| {
                let lbl = if setup.controlDict.writeCompression { "ON" } else { "OFF" };
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    lbl,
                    setup.controlDict.writeCompression,
                    tokens.accent,
                    "",
                )
                .clicked()
                {
                    setup.controlDict.writeCompression = !setup.controlDict.writeCompression;
                    events.physicsChanged = true;
                }
            });

            uiKit::formRow(ui, tokens, "Live Reload", "solve.control.runTimeModifiable", |ui, fm| {
                let lbl = if setup.controlDict.runTimeModifiable { "ON" } else { "OFF" };
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    lbl,
                    setup.controlDict.runTimeModifiable,
                    tokens.accent,
                    "",
                )
                .clicked()
                {
                    setup.controlDict.runTimeModifiable = !setup.controlDict.runTimeModifiable;
                    events.physicsChanged = true;
                }
            });
        });
    });
}

fn showRunParallelInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    ofCapabilities: &OpenFoamCapabilities,
    events: &mut InspectorEvents,
) {
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Layers, "Parallel Decomposition");
        uiKit::formGrid(ui, "sc_parallel_grid", |ui| {
            if uiKit::formRowUsize(
                ui,
                tokens,
                "MPI Cores",
                &mut setup.nProcs,
                1..=2048,
                "",
                "solve.parallel.nProcs",
            ) {
                SolverConstraintEngine::propagate(
                    setup,
                    schema,
                    Some(ofCapabilities),
                    ConstraintOrigin::NProcsChanged,
                );
                events.physicsChanged = true;
            }

            uiKit::formRow(ui, tokens, "Method", "solve.parallel.method", |ui, fm| {
                if let Some(nextM) = uiKit::enumDropdown(
                    ui,
                    tokens,
                    fm,
                    "sc_decomp_method_dd",
                    setup.decomposeMethod,
                    &DecomposeMethod::ALL,
                    DecomposeMethod::label,
                    DropdownWidth::Fill,
                ) {
                    setup.decomposeMethod = nextM;
                    SolverConstraintEngine::propagate(
                        setup,
                        schema,
                        Some(ofCapabilities),
                        ConstraintOrigin::DecomposeMethodChanged,
                    );
                    events.physicsChanged = true;
                }
            });

            if matches!(
                setup.decomposeMethod,
                DecomposeMethod::Hierarchical | DecomposeMethod::Simple
            ) {
                let fDef = autoFactorizeDecomp(setup.nProcs.max(1));
                let mut divs = setup
                    .decomposeDivisions
                    .unwrap_or([fDef[0] as u32, fDef[1] as u32, fDef[2] as u32]);
                uiKit::formRow(ui, tokens, "Divisions", "solve.parallel.divisions", |ui, fm| {
                    let mut nx = divs[0] as usize;
                    let mut ny = divs[1] as usize;
                    let mut nz = divs[2] as usize;
                    let c0 = uiKit::dragUsize(ui, tokens, fm, &mut nx, 1..=256, "nx", "", "");
                    let c1 = uiKit::dragUsize(ui, tokens, fm, &mut ny, 1..=256, "ny", "", "");
                    let c2 = uiKit::dragUsize(ui, tokens, fm, &mut nz, 1..=256, "nz", "", "");
                    if c0 || c1 || c2 {
                        divs = [nx as u32, ny as u32, nz as u32];
                        setup.decomposeDivisions = Some(divs);
                        SolverConstraintEngine::propagate(
                            setup,
                            schema,
                            Some(ofCapabilities),
                            ConstraintOrigin::DecomposeDivisionsChanged,
                        );
                        events.physicsChanged = true;
                    }
                });
            }
        });
    });
}

fn showReconstructParInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    state: &mut InspectorState,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let isTransient = schema
        .solver(&setup.solverId)
        .is_some_and(|s| s.timeMode == "transient");
    let unit = if isTransient { "s" } else { "it" };

    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Layers, "Reconstruct Parallel Results");
        uiKit::formGrid(ui, "run_reconstruct_grid", |ui| {
            uiKit::formRow(ui, tokens, "Time Selection", "run.reconstruct.mode", |ui, fm| {
                if let Some(nextMode) = uiKit::enumDropdown(
                    ui,
                    tokens,
                    fm,
                    "run_reconstruct_mode_dd",
                    state.reconstructCfg.mode,
                    &ReconstructMode::ALL,
                    ReconstructMode::label,
                    DropdownWidth::Fill,
                ) {
                    state.reconstructCfg.mode = nextMode;
                    if nextMode == ReconstructMode::CustomRange
                        && state.reconstructCfg.endTime <= state.reconstructCfg.startTime
                    {
                        state.reconstructCfg.startTime = setup.controlDict.startTime;
                        state.reconstructCfg.endTime = setup.endTime;
                    }
                }
            });

            if state.reconstructCfg.mode == ReconstructMode::CustomRange {
                uiKit::formRowF64(
                    ui,
                    tokens,
                    "Start Time",
                    &mut state.reconstructCfg.startTime,
                    if isTransient { 0.1 } else { 10.0 },
                    0.0..=1e7,
                    unit,
                    "run.reconstruct.range",
                );
                uiKit::formRowF64(
                    ui,
                    tokens,
                    "End Time",
                    &mut state.reconstructCfg.endTime,
                    if isTransient { 0.1 } else { 10.0 },
                    0.0..=1e7,
                    unit,
                    "run.reconstruct.range",
                );
                uiKit::formRowUsize(
                    ui,
                    tokens,
                    "Keep Every",
                    &mut state.reconstructCfg.keepEvery,
                    1..=1000,
                    "steps",
                    "run.reconstruct.range",
                );
            }

            uiKit::formRow(ui, tokens, "Skip Existing", "run.reconstruct.newTimes", |ui, fm| {
                let lbl = if state.reconstructCfg.newTimes { "ON" } else { "OFF" };
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    lbl,
                    state.reconstructCfg.newTimes,
                    tokens.accent,
                    "",
                )
                .clicked()
                {
                    state.reconstructCfg.newTimes = !state.reconstructCfg.newTimes;
                }
            });
        });

        ui.add_space(m.gapY);
        uiKit::splitRow(
            ui,
            UiDensity::Form,
            |ui, fm| {
                let summary = match state.reconstructCfg.mode {
                    ReconstructMode::LatestTime => "reconstructPar -latestTime".to_string(),
                    ReconstructMode::AllTimes => "reconstructPar (all times)".to_string(),
                    ReconstructMode::CustomRange => format!(
                        "{}..{} {unit} · every {} step(s)",
                        state.reconstructCfg.startTime,
                        state.reconstructCfg.endTime,
                        state.reconstructCfg.keepEvery.max(1)
                    ),
                };
                uiKit::monoChip(ui, tokens, fm, &summary);
            },
            |ui, fm| {
                if uiKit::pillBtn(
                    ui,
                    tokens,
                    fm,
                    "Run Reconstruct",
                    Some(SvgIcon::Play),
                    Some(tokens.accent),
                    "",
                )
                .clicked()
                {
                    events.runReconstructPar = true;
                }
            },
        );
    });
}

fn showFunctionObjectsInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    state: &mut InspectorState,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    uiKit::card(ui, tokens, |ui| {
        uiKit::sectionHeader(ui, tokens, SvgIcon::Activity, "Runtime Monitors");
        uiKit::formGrid(ui, "run_fo_add_grid", |ui| {
            uiKit::formRow(ui, tokens, "Add Monitor", "solve.control.functions", |ui, fm| {
                uiKit::dropdown(
                    ui,
                    tokens,
                    fm,
                    "run_add_fo_dd",
                    "+ Select Function Object",
                    DropdownWidth::Fill,
                    |ui, dm| {
                        for fos in &schema.functionObjects {
                            if uiKit::dropdownItem(ui, tokens, dm, false, &fos.label) {
                                let idx = setup.functionObjects.len() + 1;
                                let mut params = BTreeMap::new();
                                for p in &fos.parameters {
                                    params.insert(p.key.clone(), p.default.clone());
                                }
                                let newId = format!("{}_{idx}", fos.id);
                                setup.functionObjects.push(FunctionObjectSpec {
                                    id: newId.clone(),
                                    kind: fos.id.clone(),
                                    active: true,
                                    params,
                                });
                                state.expandedFoId = Some(newId);
                                events.physicsChanged = true;
                            }
                        }
                    },
                );
            });
        });

        if setup.functionObjects.is_empty() {
            ui.add_space(m.gapY);
            ui.label(
                RichText::new("No function objects configured. Add forces, surfaceFieldValue, yPlus, probes, or fieldAverage above.")
                    .size(m.fontSz)
                    .color(tokens.textMuted),
            );
        }
    });

    let mut rmFo: Option<usize> = None;
    for (idx, fo) in setup.functionObjects.iter_mut().enumerate() {
        ui.add_space(m.gapY);
        let defaultOpen = state.expandedFoId.as_deref() == Some(fo.id.as_str()) || idx == 0;
        let foSchema = schema
            .functionObjects
            .iter()
            .find(|s| s.id == fo.kind || s.ofType == fo.kind);
        let headerTitle = format!("{} · {}", fo.id, fo.kind);

        if uiKit::collapsibleSection(
            ui,
            tokens,
            ("post_fo_sec", idx),
            SvgIcon::Activity,
            &headerTitle,
            SectionHeaderControl::Toggle(&mut fo.active),
            defaultOpen,
            |ui| {
                uiKit::splitRow(
                    ui,
                    UiDensity::Form,
                    |ui, fm| {
                        uiKit::rowLabel(ui, tokens, fm, "Name", tokens.textMuted, false, false, false);
                        let nameW = (ui.available_width() - fm.ctrlH - fm.gapX * 2.0).max(fm.ctrlH * 5.0);
                        if uiKit::textInput(ui, tokens, fm, &mut fo.id, nameW, "monitor_name").changed() {
                            let clean: String = fo
                                .id
                                .chars()
                                .map(|c| {
                                    if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                                        c
                                    } else {
                                        '_'
                                    }
                                })
                                .collect();
                            if clean != fo.id {
                                fo.id = clean;
                            }
                            events.physicsChanged = true;
                        }
                    },
                    |ui, fm| {
                        if uiKit::iconBtn(ui, tokens, fm, SvgIcon::Trash, false, Some(tokens.err), "").clicked() {
                            rmFo = Some(idx);
                        }
                    },
                );

                if let Some(s) = foSchema
                    && !s.parameters.is_empty()
                {
                    ui.add_space(m.gapY);
                    if showDictParamsForm(
                        ui,
                        tokens,
                        &format!("fo_params_{idx}"),
                        &s.parameters,
                        &mut fo.params,
                    ) {
                        events.physicsChanged = true;
                    }
                }
            },
        ) {
            events.physicsChanged = true;
        }
    }
    if let Some(i) = rmFo {
        setup.functionObjects.remove(i);
        events.physicsChanged = true;
    }
}

fn showInitialConditionsInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    state: &mut InspectorState,
    events: &mut InspectorEvents,
) {
    let solver = schema.solver(&setup.solverId);
    let isComp = solver.is_some_and(|s| s.pressureMode == "static" || s.requiresThermo);
    let isStaticP = solver.is_some_and(|s| s.pressureMode == "static");
    let isVof = solver.is_some_and(|s| s.requiresVof);
    let isThermal = solver.is_some_and(|s| s.requiresEnergy || s.requiresThermo);
    let activeFields = schema.resolveActiveFields(&setup.solverId, &setup.turbulenceId);
    let rho = schema
        .material(&setup.materialId)
        .map(|mat| mat.evaluateAtTemp(setup.operatingTempK).rho)
        .unwrap_or(1.204);
    let m = UiMetrics::forUi(ui, UiDensity::Form);

    let sfCount = setup.setFieldRegions.len();
    let sfTabLbl = if sfCount == 0 {
        "setFields".to_string()
    } else {
        format!("setFields ({sfCount})")
    };
    uiKit::segmentedTabs(
        ui,
        tokens,
        m,
        &[
            (InitEditorTab::Fields, "0/* Fields"),
            (InitEditorTab::Potential, "potentialFoam"),
            (InitEditorTab::SetFields, sfTabLbl.as_str()),
        ],
        &mut state.initTab,
        true,
    );

    if let Some((ref msg, isOk)) = state.initStatusMsg {
        ui.add_space(m.gapY);
        uiKit::row(ui, UiDensity::Inline, |ui, im| {
            uiKit::chip(
                ui,
                tokens,
                im,
                msg,
                if isOk { ChipTone::Ok } else { ChipTone::Warn },
            );
        });
    }

    ui.add_space(m.gapY);

    match state.initTab {
        InitEditorTab::Fields => {
            uiKit::card(ui, tokens, |ui| {
                uiKit::row(ui, UiDensity::Form, |ui, fm| {
                    if uiKit::pillBtn(
                        ui,
                        tokens,
                        fm,
                        "Compute from Inlet",
                        Some(SvgIcon::RefreshCw),
                        Some(tokens.accent),
                        "",
                    )
                    .clicked()
                    {
                        events.computeInitFromInlet = true;
                    }
                    if uiKit::pillBtn(ui, tokens, fm, "Reset Defaults", None, None, "").clicked() {
                        setup.initialFields.clear();
                        state.initStatusMsg = Some(("Reset 0/* to schema defaults".into(), true));
                        events.physicsChanged = true;
                    }
                    uiKit::guideButton(
                        ui,
                        tokens,
                        fm,
                        "ic_internal_guide",
                        "physics.init.internalField",
                    );
                });

                ui.add_space(m.gapY);
                if activeFields.is_empty() {
                    ui.label(
                        RichText::new("No active fields resolved.")
                            .size(m.fontSz)
                            .color(tokens.textMuted),
                    );
                    return;
                }

                uiKit::formGrid(ui, "ic_fields_grid", |ui| {
                    for field in &activeFields {
                        let dims = if isComp {
                            field.dimensionsCompressible
                        } else {
                            field.dimensionsIncompressible
                        };
                        let unit = DimensionSet(dims).siSymbol();

                        uiKit::row(ui, UiDensity::Form, |ui, fm| {
                            let _ = uiKit::rowLabel(
                                ui,
                                tokens,
                                fm,
                                &field.id,
                                tokens.textPrimary,
                                true,
                                false,
                                false,
                            );
                            uiKit::monoChip(ui, tokens, fm, &unit);
                        });

                        let defaultVal = if isComp {
                            &field.defaultInternalCompressible
                        } else {
                            &field.defaultInternalIncompressible
                        };
                        let curVal = setup
                            .initialFields
                            .get(&field.id)
                            .cloned()
                            .unwrap_or_else(|| defaultVal.clone());

                        uiKit::row(ui, UiDensity::Form, |ui, fm| {
                            if field.valueKind == "vector3" {
                                let mut v = curVal.asVec3().unwrap_or([0.0, 0.0, 0.0]);
                                let step = v.iter().map(|x| x.abs() * 0.02).fold(0.05, f64::max);
                                if uiKit::vec3Input(ui, tokens, fm, &mut v, step, -1e6..=1e6, "", 4) {
                                    setup
                                        .initialFields
                                        .insert(field.id.clone(), BcParamValue::Vector3(v));
                                    events.physicsChanged = true;
                                }
                            } else {
                                let mut scalar = curVal.asF64().unwrap_or(0.0);
                                let isKinP = solver.is_some_and(|s| {
                                    s.pressureMode == "kinematic" && field.id == s.pressureField
                                });
                                if isKinP && setup.pressureDisplayInPa {
                                    let mut pa = DisplayUnitConverter::kinematicPToPa(scalar, rho);
                                    let step = (pa.abs() * 0.02).max(0.1);
                                    if uiKit::dragF64(
                                        ui,
                                        tokens,
                                        fm,
                                        &mut pa,
                                        step,
                                        -1e9..=1e9,
                                        "",
                                        "Pa",
                                        4,
                                        "",
                                    ) {
                                        let kin = DisplayUnitConverter::paToKinematicP(pa, rho);
                                        setup
                                            .initialFields
                                            .insert(field.id.clone(), BcParamValue::Scalar(kin));
                                        events.physicsChanged = true;
                                    }
                                } else {
                                    let step = (scalar.abs() * 0.02).max(1e-4);
                                    if uiKit::dragF64(
                                        ui,
                                        tokens,
                                        fm,
                                        &mut scalar,
                                        step,
                                        -1e9..=1e9,
                                        "",
                                        "",
                                        6,
                                        "",
                                    ) {
                                        setup
                                            .initialFields
                                            .insert(field.id.clone(), BcParamValue::Scalar(scalar));
                                        events.physicsChanged = true;
                                    }
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
            });
        }
        InitEditorTab::Potential => {
            let pField = solver.map(|s| s.pressureField.as_str()).unwrap_or("p");
            uiKit::card(ui, tokens, |ui| {
                uiKit::formGrid(ui, "ic_potential_grid", |ui| {
                    uiKit::formRow(ui, tokens, "Init Method", "physics.init.mode", |ui, fm| {
                        if let Some(nextMode) = uiKit::enumDropdown(
                            ui,
                            tokens,
                            fm,
                            "ic_init_mode_dd",
                            setup.initMethod,
                            &InitMethod::ALL,
                            InitMethod::label,
                            DropdownWidth::Fill,
                        ) {
                            setup.initMethod = nextMode;
                            events.physicsChanged = true;
                        }
                    });

                    uiKit::formRowReadonly(ui, tokens, "Pressure Field", pField, None, true);

                    uiKit::formRow(
                        ui,
                        tokens,
                        "Init U BCs",
                        "physics.init.initialiseUBCs",
                        |ui, fm| {
                            let lbl = if setup.potentialInitUBCs { "ON" } else { "OFF" };
                            if uiKit::toggleChip(
                                ui,
                                tokens,
                                fm,
                                lbl,
                                setup.potentialInitUBCs,
                                tokens.accent,
                                "",
                            )
                            .clicked()
                            {
                                setup.potentialInitUBCs = !setup.potentialInitUBCs;
                                events.physicsChanged = true;
                            }
                        },
                    );

                    uiKit::formRow(
                        ui,
                        tokens,
                        "Write Flux (phi)",
                        "physics.init.writePhi",
                        |ui, fm| {
                            let lbl = if setup.potentialWritePhi { "ON" } else { "OFF" };
                            if uiKit::toggleChip(
                                ui,
                                tokens,
                                fm,
                                lbl,
                                setup.potentialWritePhi,
                                tokens.accent,
                                "",
                            )
                            .clicked()
                            {
                                setup.potentialWritePhi = !setup.potentialWritePhi;
                                events.physicsChanged = true;
                            }
                        },
                    );

                    uiKit::formRow(
                        ui,
                        tokens,
                        "Write Pressure",
                        "physics.init.writeP",
                        |ui, fm| {
                            if isStaticP {
                                uiKit::chip(ui, tokens, fm, "Disabled (Static p)", ChipTone::Muted);
                            } else {
                                let lbl = if setup.potentialWriteP { "ON" } else { "OFF" };
                                if uiKit::toggleChip(
                                    ui,
                                    tokens,
                                    fm,
                                    lbl,
                                    setup.potentialWriteP,
                                    tokens.accent,
                                    "",
                                )
                                .clicked()
                                {
                                    setup.potentialWriteP = !setup.potentialWriteP;
                                    events.physicsChanged = true;
                                }
                            }
                        },
                    );

                    uiKit::formRow(
                        ui,
                        tokens,
                        "Non-Ortho Corr.",
                        "physics.init.nonOrthoCorrectors",
                        |ui, fm| {
                            let mut nCorr = setup.potentialNonOrthoCorrectors as usize;
                            if uiKit::dragUsize(ui, tokens, fm, &mut nCorr, 0..=10, "", "", "") {
                                setup.potentialNonOrthoCorrectors = nCorr as u32;
                                events.physicsChanged = true;
                            }
                        },
                    );
                });

                ui.add_space(m.gapY);
                uiKit::row(ui, UiDensity::Form, |ui, fm| {
                    if uiKit::pillBtn(
                        ui,
                        tokens,
                        fm,
                        "Run potentialFoam",
                        Some(SvgIcon::Play),
                        Some(tokens.accent),
                        "",
                    )
                    .clicked()
                    {
                        events.runPotentialFoam = true;
                    }
                });
            });
        }
        InitEditorTab::SetFields => {
            let regBadge = if sfCount == 1 {
                "1 region".to_string()
            } else {
                format!("{sfCount} regions")
            };
            uiKit::card(ui, tokens, |ui| {
                uiKit::splitRow(
                    ui,
                    UiDensity::Form,
                    |ui, fm| {
                        if uiKit::pillBtn(
                            ui,
                            tokens,
                            fm,
                            "+ Add Region",
                            Some(SvgIcon::FilePlus),
                            None,
                            "",
                        )
                        .clicked()
                        {
                            let idx = setup.setFieldRegions.len() + 1;
                            let defaultField = if isVof {
                                "alpha.water".to_string()
                            } else if isThermal {
                                "T".to_string()
                            } else {
                                activeFields
                                    .first()
                                    .map(|f| f.id.clone())
                                    .unwrap_or_else(|| "U".into())
                            };
                            let defaultVal = if defaultField == "U" {
                                BcParamValue::Vector3([1.0, 0.0, 0.0])
                            } else if defaultField == "T" {
                                BcParamValue::Scalar(setup.operatingTempK + 20.0)
                            } else {
                                BcParamValue::Scalar(1.0)
                            };
                            setup.setFieldRegions.push(SetFieldRegionConfig {
                                name: format!("region_{idx}"),
                                shape: SetFieldShape::Box,
                                fieldName: defaultField,
                                value: defaultVal,
                                minPt: [0.0, 0.0, 0.0],
                                maxPt: [1.0, 1.0, 0.5],
                                radius: 0.25,
                            });
                            events.physicsChanged = true;
                        }

                        ui.add_enabled_ui(!setup.setFieldRegions.is_empty(), |ui| {
                            if uiKit::pillBtn(
                                ui,
                                tokens,
                                fm,
                                "Run setFields",
                                Some(SvgIcon::Play),
                                Some(tokens.accent),
                                "",
                            )
                            .clicked()
                            {
                                events.runSetFields = true;
                            }
                        });
                    },
                    |ui, fm| {
                        uiKit::chip(
                            ui,
                            tokens,
                            fm,
                            &regBadge,
                            if sfCount == 0 {
                                ChipTone::Muted
                            } else {
                                ChipTone::Accent
                            },
                        );
                        uiKit::guideButton(
                            ui,
                            tokens,
                            fm,
                            "ic_setfields_guide",
                            "physics.init.setFields",
                        );
                    },
                );

                if setup.setFieldRegions.is_empty() {
                    ui.add_space(m.gapY);
                    ui.add(
                        egui::Label::new(
                            RichText::new("Add a Box or Sphere region to patch local initial fields (e.g. VOF alpha.water or thermal hot zones).")
                                .size(m.fontSz)
                                .color(tokens.textMuted),
                        )
                        .wrap(),
                    );
                    return;
                }

                let fieldIds: Vec<String> = if activeFields.is_empty() {
                    vec!["alpha.water".into(), "T".into(), "U".into(), "p".into()]
                } else {
                    activeFields.iter().map(|f| f.id.clone()).collect()
                };

                let mut removeIdx: Option<usize> = None;
                for (idx, reg) in setup.setFieldRegions.iter_mut().enumerate() {
                    ui.add_space(m.gapY);
                    uiKit::card(ui, tokens, |ui| {
                        uiKit::splitRow(
                            ui,
                            UiDensity::Form,
                            |ui, fm| {
                                if uiKit::textInput(
                                    ui,
                                    tokens,
                                    fm,
                                    &mut reg.name,
                                    fm.ctrlH * 5.2,
                                    "name",
                                )
                                .changed()
                                {
                                    events.physicsChanged = true;
                                }
                                if let Some(sh) = uiKit::enumDropdown(
                                    ui,
                                    tokens,
                                    fm,
                                    ("sf_shape_dd", idx),
                                    reg.shape,
                                    &SetFieldShape::ALL,
                                    SetFieldShape::label,
                                    DropdownWidth::FitContent {
                                        maxW: fm.ctrlH * 4.5,
                                    },
                                ) {
                                    reg.shape = sh;
                                    events.physicsChanged = true;
                                }
                            },
                            |ui, fm| {
                                if uiKit::iconBtn(
                                    ui,
                                    tokens,
                                    fm,
                                    SvgIcon::Trash,
                                    false,
                                    Some(tokens.err),
                                    "",
                                )
                                .clicked()
                                {
                                    removeIdx = Some(idx);
                                }
                            },
                        );

                        ui.add_space(m.gapY);
                        uiKit::formGrid(ui, &format!("sf_reg_grid_{idx}"), |ui| {
                            uiKit::formRow(ui, tokens, "Field", "", |ui, fm| {
                                let curField = reg.fieldName.clone();
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    fm,
                                    ("sf_field_dd", idx),
                                    &curField,
                                    DropdownWidth::Fill,
                                    |ui, dm| {
                                        for fid in &fieldIds {
                                            if uiKit::dropdownItem(
                                                ui,
                                                tokens,
                                                dm,
                                                reg.fieldName == *fid,
                                                fid,
                                            ) && reg.fieldName != *fid
                                            {
                                                reg.fieldName = fid.clone();
                                                let isVec = schema
                                                    .field(fid)
                                                    .is_some_and(|f| f.valueKind == "vector3");
                                                reg.value = if isVec {
                                                    BcParamValue::Vector3([0.0, 0.0, 0.0])
                                                } else {
                                                    BcParamValue::Scalar(1.0)
                                                };
                                                events.physicsChanged = true;
                                            }
                                        }
                                    },
                                );
                            });

                            let isVec = schema
                                .field(&reg.fieldName)
                                .is_some_and(|f| f.valueKind == "vector3")
                                || matches!(reg.value, BcParamValue::Vector3(_));

                            uiKit::formRow(ui, tokens, "Value", "", |ui, fm| {
                                if isVec {
                                    let mut v = reg.value.asVec3().unwrap_or([0.0, 0.0, 0.0]);
                                    if uiKit::vec3Input(
                                        ui,
                                        tokens,
                                        fm,
                                        &mut v,
                                        0.1,
                                        -1e6..=1e6,
                                        "",
                                        3,
                                    ) {
                                        reg.value = BcParamValue::Vector3(v);
                                        events.physicsChanged = true;
                                    }
                                } else {
                                    let mut s = reg.value.asF64().unwrap_or(1.0);
                                    if uiKit::dragF64(
                                        ui,
                                        tokens,
                                        fm,
                                        &mut s,
                                        0.05,
                                        -1e9..=1e9,
                                        "",
                                        "",
                                        4,
                                        "",
                                    ) {
                                        reg.value = BcParamValue::Scalar(s);
                                        events.physicsChanged = true;
                                    }
                                }
                            });

                            match reg.shape {
                                SetFieldShape::Box => {
                                    uiKit::formRow(ui, tokens, "Box Min", "", |ui, fm| {
                                        if uiKit::vec3Input(
                                            ui,
                                            tokens,
                                            fm,
                                            &mut reg.minPt,
                                            0.05,
                                            -1e6..=1e6,
                                            "m",
                                            3,
                                        ) {
                                            events.physicsChanged = true;
                                        }
                                    });
                                    uiKit::formRow(ui, tokens, "Box Max", "", |ui, fm| {
                                        if uiKit::vec3Input(
                                            ui,
                                            tokens,
                                            fm,
                                            &mut reg.maxPt,
                                            0.05,
                                            -1e6..=1e6,
                                            "m",
                                            3,
                                        ) {
                                            events.physicsChanged = true;
                                        }
                                    });
                                }
                                SetFieldShape::Sphere => {
                                    uiKit::formRow(ui, tokens, "Centre", "", |ui, fm| {
                                        if uiKit::vec3Input(
                                            ui,
                                            tokens,
                                            fm,
                                            &mut reg.minPt,
                                            0.05,
                                            -1e6..=1e6,
                                            "m",
                                            3,
                                        ) {
                                            events.physicsChanged = true;
                                        }
                                    });
                                    if uiKit::formRowF64(
                                        ui,
                                        tokens,
                                        "Radius",
                                        &mut reg.radius,
                                        0.01,
                                        1e-6..=1e6,
                                        "m",
                                        "",
                                    ) {
                                        events.physicsChanged = true;
                                    }
                                }
                            }
                        });
                    });
                }

                if let Some(rmIdx) = removeIdx {
                    setup.setFieldRegions.remove(rmIdx);
                    events.physicsChanged = true;
                }
            });
        }
    }
}

fn showMaterialEditorInspector(
    ui: &mut Ui,
    tokens: Tokens,
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    state: &mut InspectorState,
    events: &mut InspectorEvents,
) {
    let m = UiMetrics::forUi(ui, UiDensity::Form);
    let isVof = schema.solver(&setup.solverId).is_some_and(|s| s.requiresVof);

    let libTabLbl = format!("Library ({})", schema.materials.len());
    uiKit::segmentedTabs(
        ui,
        tokens,
        m,
        &[
            (MaterialEditorTab::Library, libTabLbl.as_str()),
            (MaterialEditorTab::Custom, "Custom Material"),
        ],
        &mut state.matTab,
        true,
    );
    ui.add_space(m.gapY);

    match state.matTab {
        MaterialEditorTab::Library => {
            uiKit::card(ui, tokens, |ui| {
                uiKit::segmentedTabs(
                    ui,
                    tokens,
                    m,
                    &[
                        (MaterialPhaseFilter::All, "All"),
                        (MaterialPhaseFilter::Fluid, "Fluid"),
                        (MaterialPhaseFilter::Solid, "Solid"),
                    ],
                    &mut state.matFilter,
                    true,
                );
                ui.add_space(m.gapY);
                uiKit::textInput(
                    ui,
                    tokens,
                    m,
                    &mut state.matSearch,
                    ui.available_width(),
                    "Search material, formula, category...",
                );
                ui.add_space(m.gapY);

                let query = state.matSearch.trim().to_ascii_lowercase();
                let listMaxH = m.rowH * 5.2;
                egui::ScrollArea::vertical()
                    .id_salt("mat_list_scroll")
                    .max_height(listMaxH)
                    .show(ui, |ui| {
                        let mut shown = 0usize;
                        for mat in &schema.materials {
                            let phaseOk = match state.matFilter {
                                MaterialPhaseFilter::All => true,
                                MaterialPhaseFilter::Fluid => {
                                    mat.phase.eq_ignore_ascii_case("Fluid")
                                }
                                MaterialPhaseFilter::Solid => {
                                    mat.phase.eq_ignore_ascii_case("Solid")
                                }
                            };
                            if !phaseOk {
                                continue;
                            }
                            if !query.is_empty() {
                                let hit = mat.name.to_ascii_lowercase().contains(&query)
                                    || mat.formula.to_ascii_lowercase().contains(&query)
                                    || mat.category.to_ascii_lowercase().contains(&query)
                                    || mat.id.to_ascii_lowercase().contains(&query);
                                if !hit {
                                    continue;
                                }
                            }
                            shown += 1;
                            let selected = setup.materialId == mat.id;
                            let tag = if mat.category.is_empty() {
                                mat.phase.as_str()
                            } else {
                                mat.category.as_str()
                            };
                            let lbl = format!("{}  [{}]", mat.name, tag);
                            if uiKit::selectableRow(ui, tokens, m, selected, &lbl) {
                                setup.materialId = mat.id.clone();
                                events.physicsChanged = true;
                            }
                        }
                        if shown == 0 {
                            ui.label(
                                RichText::new("No matching materials.")
                                    .size(m.fontSz)
                                    .color(tokens.textMuted),
                            );
                        }
                    });

                if let Some(baseMat) = schema.material(&setup.materialId) {
                    ui.add_space(m.gapY);
                    ui.separator();
                    ui.add_space(m.gapY);

                    let isClamped = baseMat.tempRangeK().is_some_and(|(lo, hi)| {
                        setup.operatingTempK < lo || setup.operatingTempK > hi
                    });

                    uiKit::formGrid(ui, "mat_op_temp_grid", |ui| {
                        uiKit::formRow(
                            ui,
                            tokens,
                            "Operating Temp",
                            "physics.material.operatingTemp",
                            |ui, fm| {
                                if uiKit::dragF64(
                                    ui,
                                    tokens,
                                    fm,
                                    &mut setup.operatingTempK,
                                    1.0,
                                    50.0..=3000.0,
                                    "",
                                    "K",
                                    2,
                                    "",
                                ) {
                                    events.physicsChanged = true;
                                }
                                if isClamped {
                                    uiKit::chip(ui, tokens, fm, "Clamped", ChipTone::Warn);
                                }
                            },
                        );

                        if uiKit::formRowF64(
                            ui,
                            tokens,
                            "Operating P",
                            &mut setup.operatingPressurePa,
                            100.0,
                            0.0..=1e8,
                            "Pa",
                            "physics.material.operatingTemp",
                        ) {
                            events.physicsChanged = true;
                        }

                        if baseMat.phase.eq_ignore_ascii_case("Fluid") {
                            uiKit::formRow(ui, tokens, "Rheology", "physics.material.operatingTemp", |ui, fm| {
                                let curRheo = schema
                                    .rheologyModels
                                    .iter()
                                    .find(|r| r.id == setup.rheologyId)
                                    .map(|r| r.label.clone())
                                    .unwrap_or_else(|| setup.rheologyId.clone());
                                uiKit::dropdown(
                                    ui,
                                    tokens,
                                    fm,
                                    "mat_rheo_dd",
                                    &curRheo,
                                    DropdownWidth::Fill,
                                    |ui, dm| {
                                        for r in &schema.rheologyModels {
                                            if uiKit::dropdownItem(ui, tokens, dm, setup.rheologyId == r.id, &r.label) {
                                                setup.rheologyId = r.id.clone();
                                                events.physicsChanged = true;
                                            }
                                        }
                                    },
                                );
                            });
                        }

                        if isVof {
                            let secName = schema
                                .material(&setup.secondaryMaterialId)
                                .map(|s| s.name.clone())
                                .unwrap_or_else(|| setup.secondaryMaterialId.clone());
                            uiKit::formRow(
                                ui,
                                tokens,
                                "Phase 2 (VOF)",
                                "physics.material.vofPhase2",
                                |ui, fm| {
                                    uiKit::dropdown(
                                        ui,
                                        tokens,
                                        fm,
                                        "mat_vof_sec_dd",
                                        &secName,
                                        DropdownWidth::Fill,
                                        |ui, dm| {
                                            for cand in schema
                                                .materials
                                                .iter()
                                                .filter(|x| x.phase.eq_ignore_ascii_case("Fluid"))
                                            {
                                                if uiKit::dropdownItem(
                                                    ui,
                                                    tokens,
                                                    dm,
                                                    setup.secondaryMaterialId == cand.id,
                                                    &cand.name,
                                                ) {
                                                    setup.secondaryMaterialId = cand.id.clone();
                                                    events.physicsChanged = true;
                                                }
                                            }
                                        },
                                    );
                                },
                            );
                            if uiKit::formRowF64(
                                ui,
                                tokens,
                                "Surface Tension",
                                &mut setup.surfaceTensionNPerM,
                                0.002,
                                0.0..=2.0,
                                "N/m",
                                "physics.material.vofPhase2",
                            ) {
                                events.physicsChanged = true;
                            }
                        }
                    });

                    let evalMat = baseMat.evaluateAtTemp(setup.operatingTempK);
                    ui.add_space(m.gapY);
                    let mut cloneToCustom = false;
                    uiKit::splitRow(
                        ui,
                        UiDensity::Inline,
                        |ui, im| {
                            ui.label(fonts::semibold(&evalMat.name, im.fontSz, tokens.accent));
                        },
                        |ui, im| {
                            let editLbl = if baseMat.provenance.eq_ignore_ascii_case("Custom") {
                                "Edit"
                            } else {
                                "Customize"
                            };
                            if uiKit::pillBtn(
                                ui,
                                tokens,
                                im,
                                editLbl,
                                Some(SvgIcon::Wrench),
                                None,
                                "",
                            )
                            .clicked()
                            {
                                cloneToCustom = true;
                            }
                        },
                    );
                    uiKit::row(ui, UiDensity::Inline, |ui, im| {
                        uiKit::chip(ui, tokens, im, &evalMat.provenance, ChipTone::Accent);
                        if let Some((tMin, tMax)) = baseMat.tempRangeK() {
                            let rangeTxt = format!("{:.0}-{:.0} K", tMin, tMax);
                            uiKit::chip(
                                ui,
                                tokens,
                                im,
                                &rangeTxt,
                                if isClamped {
                                    ChipTone::Warn
                                } else {
                                    ChipTone::Muted
                                },
                            );
                        }
                    });
                    if cloneToCustom {
                        let mut draft = evalMat.clone();
                        draft.tempTable.clear();
                        if !baseMat.provenance.eq_ignore_ascii_case("Custom") {
                            draft.id = format!("{}_custom", baseMat.id);
                            draft.name = format!("{} (Custom)", baseMat.name);
                        }
                        state.customMatDraft = draft;
                        state.matTab = MaterialEditorTab::Custom;
                    }
                    if !evalMat.description.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(&evalMat.description)
                                    .size(m.fontSz)
                                    .color(tokens.textMuted),
                            )
                            .wrap(),
                        );
                    }
                    ui.add_space(m.gapY);
                    let phaseCat = if evalMat.category.is_empty() {
                        evalMat.phase.clone()
                    } else {
                        format!("{} · {}", evalMat.phase, evalMat.category)
                    };
                    metricRow(ui, tokens, "Phase", &phaseCat);
                    metricRow(ui, tokens, "Formula", &evalMat.formula);
                    metricRow(ui, tokens, "rho [kg/m³]", &format!("{:.4}", evalMat.rho));
                    if evalMat.phase.eq_ignore_ascii_case("Fluid") {
                        metricRow(ui, tokens, "mu [Pa·s]", &format!("{:.4e}", evalMat.mu));
                        metricRow(ui, tokens, "nu [m²/s]", &format!("{:.4e}", evalMat.nu));
                        metricRow(ui, tokens, "Pr [-]", &format!("{:.4}", evalMat.pr));
                    }
                    metricRow(ui, tokens, "Cp [J/(kg·K)]", &format!("{:.2}", evalMat.cp));
                    metricRow(ui, tokens, "k [W/(m·K)]", &format!("{:.4}", evalMat.k));
                    metricRow(ui, tokens, "MW [kg/kmol]", &format!("{:.3}", evalMat.mw));
                    metricRow(ui, tokens, "beta [1/K]", &format!("{:.4e}", evalMat.beta));
                }
            });
        }
        MaterialEditorTab::Custom => {
            uiKit::card(ui, tokens, |ui| {
                let d = &mut state.customMatDraft;
                uiKit::formGrid(ui, "custom_mat_grid", |ui| {
                    uiKit::formRow(ui, tokens, "ID", "physics.material.custom", |ui, fm| {
                        uiKit::textInput(ui, tokens, fm, &mut d.id, ui.available_width(), "");
                    });
                    uiKit::formRow(ui, tokens, "Name", "", |ui, fm| {
                        uiKit::textInput(ui, tokens, fm, &mut d.name, ui.available_width(), "");
                    });
                    uiKit::formRow(ui, tokens, "Phase", "", |ui, fm| {
                        let curPhase = d.phase.clone();
                        if let Some(ph) = uiKit::strDropdown(
                            ui,
                            tokens,
                            fm,
                            "custom_mat_phase_dd",
                            &curPhase,
                            &["Fluid", "Solid"],
                            DropdownWidth::Fill,
                        ) {
                            d.phase = ph.to_string();
                        }
                    });
                    uiKit::formRowF64(ui, tokens, "rho [kg/m³]", &mut d.rho, 0.5, 1e-4..=50_000.0, "", "");
                    uiKit::formRow(ui, tokens, "nu [m²/s]", "", |ui, fm| {
                        if uiKit::dragF64(ui, tokens, fm, &mut d.nu, 1e-7, 0.0..=100.0, "", "", 8, "") {
                            d.mu = d.nu * d.rho;
                        }
                    });
                    uiKit::formRow(ui, tokens, "mu [Pa·s]", "", |ui, fm| {
                        if uiKit::dragF64(ui, tokens, fm, &mut d.mu, 1e-7, 0.0..=1000.0, "", "", 8, "")
                            && d.rho > 0.0
                        {
                            d.nu = d.mu / d.rho;
                        }
                    });
                    uiKit::formRowF64(ui, tokens, "cp [J/(kg·K)]", &mut d.cp, 5.0, 0.0..=50_000.0, "", "");
                    uiKit::formRowF64(ui, tokens, "k [W/(m·K)]", &mut d.k, 0.01, 0.0..=5000.0, "", "");
                    uiKit::formRowF64(ui, tokens, "Pr [-]", &mut d.pr, 0.01, 0.0..=100_000.0, "", "");
                    uiKit::formRowF64(ui, tokens, "MW [kg/kmol]", &mut d.mw, 0.1, 0.1..=1000.0, "", "");
                    uiKit::formRowF64(ui, tokens, "beta [1/K]", &mut d.beta, 1e-4, 0.0..=1.0, "", "");
                    uiKit::formRowF64(ui, tokens, "T_ref [K]", &mut d.tRef, 1.0, 1.0..=5000.0, "", "");
                });

                ui.add_space(m.gapY * 1.5);
                if uiKit::pillBtn(
                    ui,
                    tokens,
                    m,
                    "Save Custom Material",
                    Some(SvgIcon::Save),
                    Some(tokens.accent),
                    "",
                )
                .clicked()
                {
                    d.category = "Custom".into();
                    d.provenance = "Custom".into();
                    events.saveCustomMaterial = Some(state.customMatDraft.clone());
                    events.physicsChanged = true;
                    state.matTab = MaterialEditorTab::Library;
                }
            });
        }
    }
}

fn showValidationReportInspector(
    ui: &mut Ui,
    tokens: Tokens,
    issues: &[ValidationIssue],
    groups: &[NamedPatchGroup],
    events: &mut InspectorEvents,
) {
    let errors = issues
        .iter()
        .filter(|i| i.severity == ValidationSeverity::Error)
        .count();
    let warnings = issues
        .iter()
        .filter(|i| i.severity == ValidationSeverity::Warning)
        .count();
    let m = UiMetrics::forUi(ui, UiDensity::Form);

    inspCard(ui, tokens, "CASE VALIDATION REPORT", |ui| {
        if issues.is_empty() {
            ui.label(
                RichText::new("✓ Case Ready — zero errors or warnings.")
                    .strong()
                    .size(m.fontSz)
                    .color(tokens.ok),
            );
            return;
        }

        ui.label(
            RichText::new(format!("{errors} errors · {warnings} warnings · {} total", issues.len()))
                .size(m.fontSz)
                .color(if errors > 0 { tokens.err } else { tokens.warn }),
        );
        ui.separator();

        for issue in issues {
            let (sevLbl, sevTone) = match issue.severity {
                ValidationSeverity::Error => ("ERROR", ChipTone::Err),
                ValidationSeverity::Warning => ("WARN", ChipTone::Warn),
                ValidationSeverity::Info => ("INFO", ChipTone::Accent),
            };

            uiKit::card(ui, tokens, |ui| {
                uiKit::row(ui, UiDensity::Inline, |ui, im| {
                    uiKit::chip(ui, tokens, im, sevLbl, sevTone);
                    uiKit::monoChip(ui, tokens, im, &issue.code);
                });
                ui.add_space(m.gapY * 0.5);
                let msgResp = ui.add(
                    egui::Label::new(RichText::new(&issue.message).size(m.fontSz))
                        .wrap()
                        .sense(Sense::click()),
                );
                if issue.targetGroupId.is_some() && msgResp.clicked() {
                    events.focusValidationGroup = issue.targetGroupId;
                }
                if let Some(gid) = issue.targetGroupId {
                    let gname = groups
                        .iter()
                        .find(|g| g.id == gid)
                        .map(|g| g.name.as_str())
                        .unwrap_or("Patch");
                    ui.add_space(m.gapY * 0.5);
                    if uiKit::pillBtn(ui, tokens, m, &format!("Focus '{gname}'"), None, None, "")
                        .clicked()
                    {
                        events.focusValidationGroup = Some(gid);
                    }
                }
            });
            ui.add_space(m.gapY);
        }
    });
}




