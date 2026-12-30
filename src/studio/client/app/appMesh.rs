use super::*;

impl FreeFoamApp {
    pub(super) fn syncMeshPatchesFromCad(&mut self) {
        let mut existing: HashMap<String, PatchRefinementConfig> = HashMap::new();
        for pr in self.meshSetup.patchRefinements.drain(..) {
            let key = sanitizeSolidName(&pr.patchName);
            existing.entry(key).or_insert(pr);
        }

        let hiddenBodies: BTreeSet<u32> = self
            .bodies
            .iter()
            .filter(|b| b.suppressed)
            .map(|b| b.bodyId)
            .collect();
        let activeFaces: BTreeSet<u32> = self
            .patches
            .iter()
            .filter(|p| !p.suppressed && !hiddenBodies.contains(&p.bodyId))
            .map(|p| p.faceId)
            .collect();

        let mut assignedFaces: BTreeSet<u32> = BTreeSet::new();
        let mut rebuilt: Vec<PatchRefinementConfig> = Vec::new();
        let mut seenNames: BTreeSet<String> = BTreeSet::new();

        for g in &self.namedGroups {
            if g.suppressed {
                continue;
            }
            let mut hasActiveFace = false;
            for &fid in &g.faceIds {
                if activeFaces.contains(&fid) {
                    assignedFaces.insert(fid);
                    hasActiveFace = true;
                }
            }
            if !hasActiveFace {
                continue;
            }
            let sname = sanitizeSolidName(&g.name);
            if !seenNames.insert(sname.clone()) {
                continue;
            }
            if let Some(mut prev) = existing.remove(&sname) {
                prev.patchName = g.name.clone();
                rebuilt.push(prev);
            } else {
                let diskPatchType = self
                    .meshObject
                    .as_ref()
                    .and_then(|mo| {
                        mo.patches
                            .iter()
                            .find(|mp| sanitizeSolidName(&mp.name) == sname)
                            .map(|mp| mp.patchType.as_str())
                    })
                    .unwrap_or("");
                let roleLo = g.roleId.to_ascii_lowercase();
                let initRole = match diskPatchType {
                    "wall" => SurfaceZoneRole::Wall,
                    "symmetry" | "symmetryPlane" => SurfaceZoneRole::Symmetry,
                    "cyclicAMI" | "cyclicACMI" => SurfaceZoneRole::CyclicAmi,
                    "patch" => SurfaceZoneRole::Patch,
                    _ => {
                        if roleLo == "wall" || roleLo == "solidbody" {
                            SurfaceZoneRole::Wall
                        } else if roleLo.contains("sym") {
                            SurfaceZoneRole::Symmetry
                        } else {
                            SurfaceZoneRole::Patch
                        }
                    }
                };
                rebuilt.push(PatchRefinementConfig {
                    patchName: g.name.clone(),
                    minLevel: self.meshSetup.minRefinementLevel,
                    maxLevel: self.meshSetup.maxRefinementLevel,
                    cfCellSizeM: 0.0,
                    layersEnabled: initRole == SurfaceZoneRole::Wall && self.meshSetup.nSurfaceLayers > 0,
                    nLayers: self.meshSetup.nSurfaceLayers,
                    surfaceRole: initRole,
                    amiNeighbourPatch: String::new(),
                    cfRefinementThicknessM: 0.0,
                    cfLayerRatioOverride: 0.0,
                    cfFirstLayerOverrideM: 0.0,
                    cfPatchCellRetention: CfPatchCellRetention::Auto,
                });
            }
        }

        let hasUnassignedWall = activeFaces.iter().any(|fid| !assignedFaces.contains(fid));
        if hasUnassignedWall && !seenNames.contains("wall") {
            if let Some(mut prev) = existing.remove("wall") {
                prev.patchName = "wall".to_string();
                rebuilt.push(prev);
            } else {
                rebuilt.push(PatchRefinementConfig {
                    patchName: "wall".to_string(),
                    minLevel: self.meshSetup.minRefinementLevel,
                    maxLevel: self.meshSetup.maxRefinementLevel,
                    cfCellSizeM: 0.0,
                    layersEnabled: self.meshSetup.nSurfaceLayers > 0,
                    nLayers: self.meshSetup.nSurfaceLayers,
                    surfaceRole: SurfaceZoneRole::Wall,
                    amiNeighbourPatch: String::new(),
                    cfRefinementThicknessM: 0.0,
                    cfLayerRatioOverride: 0.0,
                    cfFirstLayerOverrideM: 0.0,
                    cfPatchCellRetention: CfPatchCellRetention::Auto,
                });
            }
        }

        self.meshSetup.patchRefinements = rebuilt;
    }

    pub(super) fn reportMeshPrepError(&mut self, err: String) {
        self.wslConsole.pushLine(ConsoleLine::systemErr(format!(
            "[freeFOAM] Mesh dict preparation failed: {err}"
        )));
        self.pushConsoleLine(format!("Command: Mesh dict preparation failed: {err}"));
        self.log(err);
    }

    pub(super) fn hasPolyMeshFilesOnDisk(&self) -> bool {
        self.meshObject.as_ref().is_some_and(|m| m.hasPolymesh)
    }

    pub(super) fn clearLoadedMeshState(&mut self) {
        self.meshObject = None;
        self.skinPatches.clear();
        self.associativity.clear();
        self.topology.removeBody(SKIN_BODY_ID);
        self.selectedMeshPatch = None;
        self.treeState.selectedMeshPatches.clear();
        self.treeState.meshPatchAnchor = None;
        self.showCad = true;
        self.showSkinMesh = false;
        self.skinWireframeOnly = false;
        self.showCadEdgesOverMesh = false;
        self.meshLoadPending = false;
        self.engineMeshLoaded = false;
        self.hasMeshBbox = false;
        self.blockMeshFresh = false;
        self.sliceBusyStarted = None;
        self.loadedMeshKind = LoadedMeshKind::None;
        if let Ok(mut shared) = self.gpuShared.lock() {
            shared.pendingSkinUpload = None;
            shared.pendingSliceOverlayUpload = None;
            shared.clearSkinMesh = true;
            shared.clearSliceOverlay = true;
        }
        self.net.send(NetCmd::MeshUnload);
        self.syncPaletteToGpu();
        self.refreshValidationAndBadges();
    }

    pub(super) fn recomputeBgCellsFromDeltaH(&mut self) {
        self.meshSetup.bgCells = computeGridDivisions(
            self.meshSetup.bgBoundsMin,
            self.meshSetup.bgBoundsMax,
            self.meshSetup.baseCellSizeM,
        );
    }

    fn niceCellSize(raw: f64) -> f64 {
        if !raw.is_finite() || raw <= 0.0 {
            return 0.05;
        }
        let clamped = raw.clamp(1e-5, 10.0);
        let exp = clamped.log10().floor();
        let base = 10f64.powf(exp);
        let mant = clamped / base;
        let snapped = if mant <= 1.25 {
            1.0
        } else if mant <= 2.25 {
            2.0
        } else if mant <= 3.5 {
            2.5
        } else if mant <= 7.0 {
            5.0
        } else {
            10.0
        };
        (snapped * base).clamp(1e-5, 10.0)
    }

    pub(super) fn recomputeDomainBoundsFromMode(&mut self, resetDeltaH: bool) {
        let mode = match self.meshSetup.flowDomainMode {
            FlowDomainMode::Unselected => return,
            FlowDomainMode::Internal => FlowDomainMode::Internal,
            FlowDomainMode::External => FlowDomainMode::External,
        };
        let tris = self.activeCadTriangles();
        let bbox = computeTrisBbox(&tris).or_else(|| {
            (!self.bodies.is_empty()).then_some((
                [
                    self.cadBboxMin[0] as f64,
                    self.cadBboxMin[1] as f64,
                    self.cadBboxMin[2] as f64,
                ],
                [
                    self.cadBboxMax[0] as f64,
                    self.cadBboxMax[1] as f64,
                    self.cadBboxMax[2] as f64,
                ],
            ))
        });
        let (cmin, cmax) = bbox.unwrap_or(([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]));
        if resetDeltaH || !self.meshSetup.baseGridConfigured {
            let maxSpan = (cmax[0] - cmin[0])
                .abs()
                .max((cmax[1] - cmin[1]).abs())
                .max((cmax[2] - cmin[2]).abs())
                .max(1e-3);
            self.meshSetup.baseCellSizeM = Self::niceCellSize(maxSpan / 20.0);
            self.meshSetup.bgGrading = [1.0, 1.0, 1.0];
        }
        let tm = self.meshSetup.tunnelMargins;
        let (bmin, bmax) = computeDomainBoundsFromBbox(
            cmin,
            cmax,
            mode,
            [tm[0], tm[2], tm[3]],
            [tm[1], tm[2], tm[3]],
            self.meshSetup.baseCellSizeM * 1.5,
        );
        let cells = computeGridDivisions(bmin, bmax, self.meshSetup.baseCellSizeM);
        self.meshSetup.bgBoundsMin = bmin;
        self.meshSetup.bgBoundsMax = bmax;
        self.meshSetup.bgCells = cells;
        self.meshSetup.baseGridConfigured = true;
    }

    pub(super) fn autoPlaceLocationInMeshFromCad(&mut self) {
        if self.meshSetup.flowDomainMode == FlowDomainMode::Unselected {
            return;
        }
        let tris = self.activeCadTriangles();
        let bbox = computeTrisBbox(&tris).or_else(|| {
            (!self.bodies.is_empty()).then_some((
                [
                    self.cadBboxMin[0] as f64,
                    self.cadBboxMin[1] as f64,
                    self.cadBboxMin[2] as f64,
                ],
                [
                    self.cadBboxMax[0] as f64,
                    self.cadBboxMax[1] as f64,
                    self.cadBboxMax[2] as f64,
                ],
            ))
        });
        let Some((cmin, cmax)) = bbox else {
            let bmin = self.meshSetup.bgBoundsMin;
            let bmax = self.meshSetup.bgBoundsMax;
            self.meshSetup.locationInMesh = if self.meshSetup.flowDomainMode == FlowDomainMode::External {
                [
                    bmin[0] + (bmax[0] - bmin[0]) * 0.1,
                    (bmin[1] + bmax[1]) * 0.5,
                    (bmin[2] + bmax[2]) * 0.5,
                ]
            } else {
                [
                    (bmin[0] + bmax[0]) * 0.5,
                    (bmin[1] + bmax[1]) * 0.5,
                    (bmin[2] + bmax[2]) * 0.5,
                ]
            };
            self.meshLocCache = None;
            return;
        };
        let minV = glam::DVec3::from_array(cmin);
        let maxV = glam::DVec3::from_array(cmax);
        let span = maxV - minV;
        let center = (minV + maxV) * 0.5;
        if self.meshSetup.flowDomainMode == FlowDomainMode::External {
            let bmin = glam::DVec3::from_array(self.meshSetup.bgBoundsMin);
            let bmax = glam::DVec3::from_array(self.meshSetup.bgBoundsMax);
            let extPt = glam::DVec3::new(
                bmin.x + (minV.x - bmin.x).max((bmax.x - bmin.x) * 0.08) * 0.5,
                center.y,
                center.z,
            );
            let chosen = if tris.is_empty() || !isPointInsideTris(extPt.to_array(), &tris) {
                extPt
            } else {
                bmin + (bmax - bmin) * 0.08
            };
            self.meshSetup.locationInMesh = chosen.to_array();
            self.meshLocCache = None;
            return;
        }
        if tris.is_empty() {
            self.meshSetup.locationInMesh = center.to_array();
            self.meshLocCache = None;
            return;
        }
        let triStep = (tris.len() / 2048).max(1);
        let sampleCentroids: Vec<glam::DVec3> = tris
            .iter()
            .step_by(triStep)
            .map(|t| {
                glam::DVec3::new(
                    ((t[0][0] + t[1][0] + t[2][0]) / 3.0) as f64,
                    ((t[0][1] + t[1][1] + t[2][1]) / 3.0) as f64,
                    ((t[0][2] + t[1][2] + t[2][2]) / 3.0) as f64,
                )
            })
            .collect();
        let clearanceSq = |p: glam::DVec3| -> f64 {
            let mut m = f64::INFINITY;
            for &c in &sampleCentroids {
                let d2 = p.distance_squared(c);
                if d2 < m {
                    m = d2;
                }
            }
            m
        };
        let mut bestPt = center;
        let mut bestClearSq = -1.0f64;
        if isPointInsideTris(center.to_array(), &tris) {
            bestClearSq = clearanceSq(center);
        }
        for ix in 1..=9 {
            for iy in 1..=9 {
                for iz in 1..=9 {
                    let t = glam::DVec3::new(ix as f64 / 10.0, iy as f64 / 10.0, iz as f64 / 10.0);
                    let cand = minV + span * t;
                    if isPointInsideTris(cand.to_array(), &tris) {
                        let cl = clearanceSq(cand);
                        if cl > bestClearSq {
                            bestClearSq = cl;
                            bestPt = cand;
                        }
                    }
                }
            }
        }
        self.meshSetup.locationInMesh = bestPt.to_array();
        self.meshLocCache = None;
    }

    pub(super) fn autoComputeCfMeshSizing(&mut self) {
        if self.meshSetup.cfDomainMode == CfDomainMode::Unselected {
            return;
        }
        let tris = self.activeCadTriangles();
        let bbox = computeTrisBbox(&tris).or_else(|| {
            (!self.bodies.is_empty()).then_some((
                [
                    self.cadBboxMin[0] as f64,
                    self.cadBboxMin[1] as f64,
                    self.cadBboxMin[2] as f64,
                ],
                [
                    self.cadBboxMax[0] as f64,
                    self.cadBboxMax[1] as f64,
                    self.cadBboxMax[2] as f64,
                ],
            ))
        });
        let (cmin, cmax) = bbox.unwrap_or(([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]));
        let dx = (cmax[0] - cmin[0]).abs();
        let dy = (cmax[1] - cmin[1]).abs();
        let dz = (cmax[2] - cmin[2]).abs();
        let maxSpan = dx.max(dy).max(dz).max(1e-3);
        let maxCell = Self::niceCellSize(maxSpan / 25.0);
        let bndCell = maxCell * 0.5;
        self.meshSetup.cfMaxCellSizeM = maxCell;
        self.meshSetup.cfBoundaryCellSizeM = bndCell;
        self.meshSetup.cfMinCellSizeM = bndCell;
        self.meshSetup.cfBoundaryRefinementThicknessM = Self::niceCellSize(bndCell * 3.0);
        self.meshSetup.cfFirstLayerThicknessM = (bndCell * 0.1).clamp(1e-4, 2e-3);
        if self.meshSetup.cfDomainMode == CfDomainMode::ExternalBoundingBox {
            let roundOffset = |v: f64| -> f64 {
                let c = v.max(1e-4);
                let base = 10f64.powf(c.log10().floor());
                ((c / base * 2.0).round() / 2.0) * base
            };
            let side = roundOffset(maxSpan * 2.0);
            let wake = roundOffset(maxSpan * 4.0);
            self.meshSetup.cfBoundingBoxOffsets = [side, wake, side, side, side, side];
        }
        self.meshSetup.cfConfigured = true;
    }

    pub(super) fn autoWriteMeshDictsIfReady(&mut self) {
        if self.activeCaseDir.is_some() {
            self.meshSyncDirtyAt = Some(Instant::now());
        }
    }

    pub(super) fn runBlockMeshAction(&mut self) {
        self.meshSyncDirtyAt = None;
        if let Err(e) = self.prepareMeshingDictsWithOverride(true, Some("blockMesh")) {
            self.reportMeshPrepError(e);
            return;
        }
        self.blockMeshFresh = false;
        self.pendingMeshJobAfterDicts = Some(("blockMesh".into(), "blockMesh".into(), 1));
    }

    pub(super) fn runExtrudeMeshAction(&mut self) {
        let Some(caseStr) = self.activeCaseDir.clone() else {
            self.reportMeshPrepError("No active Case directory selected.".into());
            return;
        };
        let cfg = &self.meshSetup;
        let extrudeModeStr = match cfg.extrude2DMode {
            Extrude2DMode::WedgeAxisymmetric => "wedge",
            _ => "planar",
        };
        let srcP = sanitizeSolidName(&cfg.extrudeSourcePatch);
        let expP = sanitizeSolidName(&cfg.extrudeExposedPatch);
        let extra: Vec<(String, String)> = vec![
            ("extrude2DMode".into(), extrudeModeStr.into()),
            ("extrudeSourcePatch".into(), srcP.clone()),
            ("extrudeExposedPatch".into(), expP.clone()),
            ("extrudeThicknessM".into(), format!("{}", cfg.extrudeThicknessM)),
            ("extrudeWedgeAngleDeg".into(), format!("{}", cfg.extrudeWedgeAngleDeg)),
            ("extrudeAxisPtX".into(), format!("{}", cfg.extrudeAxisPt[0])),
            ("extrudeAxisPtY".into(), format!("{}", cfg.extrudeAxisPt[1])),
            ("extrudeAxisPtZ".into(), format!("{}", cfg.extrudeAxisPt[2])),
            ("extrudeAxisDirX".into(), format!("{}", cfg.extrudeAxisDir[0])),
            ("extrudeAxisDirY".into(), format!("{}", cfg.extrudeAxisDir[1])),
            ("extrudeAxisDirZ".into(), format!("{}", cfg.extrudeAxisDir[2])),
        ];
        let spec = CaseMesherSpecDto {
            mesherKind: "extrudeMesh".into(),
            bboxMin: cfg.bgBoundsMin,
            bboxMax: cfg.bgBoundsMax,
            cellSize: cfg.baseCellSizeM.max(1e-5),
            nProcs: 1,
            decomposeMethod: "scotch".into(),
            decomposeDivisions: [1, 1, 1],
            stlNames: Vec::new(),
            locationInMesh: cfg.locationInMesh,
            nSurfaceLayers: 0,
            extraEntries: extra,
        };
        let ptype = if cfg.extrude2DMode == Extrude2DMode::WedgeAxisymmetric {
            "wedge"
        } else {
            "empty"
        };
        let cmd = format!(
            "extrudeMesh && foamDictionary constant/polyMesh/boundary -entry entry0/{srcP}/type -set {ptype} && foamDictionary constant/polyMesh/boundary -entry entry0/{expP}/type -set {ptype}"
        );
        self.pendingMeshJobAfterDicts = Some(("extrudeMesh".into(), cmd, 2));
        self.net.send(NetCmd::CaseMesher {
            caseDir: caseStr,
            spec,
        });
    }

    pub(super) fn locationInsideCadCached(&mut self) -> Option<bool> {
        let tris = self.activeCadTriangles();
        if tris.is_empty() {
            self.meshLocCache = None;
            return None;
        }
        let loc = self.meshSetup.locationInMesh;
        let triCount = tris.len();
        if let Some((cached_loc, cached_count, cachedIn)) = self.meshLocCache
            && cached_count == triCount
            && (cached_loc[0] - loc[0]).abs() <= 1e-9
            && (cached_loc[1] - loc[1]).abs() <= 1e-9
            && (cached_loc[2] - loc[2]).abs() <= 1e-9
        {
            return Some(cachedIn);
        }
        let inside = isPointInsideTris(loc, &tris);
        self.meshLocCache = Some((loc, triCount, inside));
        Some(inside)
    }

    pub(super) fn prepareMeshingDicts(
        &mut self,
        exportStlAndLog: bool,
    ) -> Result<(Vec<String>, Option<String>), String> {
        self.prepareMeshingDictsWithOverride(exportStlAndLog, None)
    }

    pub(super) fn prepareMeshingDictsWithOverride(
        &mut self,
        exportStlAndLog: bool,
        mesherOverride: Option<&str>,
    ) -> Result<(Vec<String>, Option<String>), String> {
        self.meshSyncDirtyAt = None;
        let Some(caseStr) = self.activeCaseDir.clone() else {
            return Err("No active Case directory selected.".into());
        };
        let mut stlExportPending = false;
        if exportStlAndLog && !self.bodies.is_empty() {
            stlExportPending = self.exportNamedPatchesStlIfChanged();
        }
        if !self.bodies.is_empty() && !self.meshSetup.baseGridConfigured {
            if self.meshSetup.flowDomainMode == FlowDomainMode::Unselected {
                self.meshSetup.flowDomainMode = FlowDomainMode::Internal;
            }
            self.recomputeDomainBoundsFromMode(true);
            self.autoPlaceLocationInMeshFromCad();
        }
        self.syncMeshPatchesFromCad();
        self.meshSetup.mesher = self.meshSetup.mesher.canonical();
        self.physicsSetup.decomposeMethod = self.meshSetup.decompMethod;
        self.dumpSetupTomlMirrors();
        let cfg = &self.meshSetup;
        let mesherKind = if let Some(ov) = mesherOverride {
            ov
        } else {
            match cfg.mesher {
                MesherKind::None => return Err("Select a Mesher (snappyHexMesh or cfMesh) first.".into()),
                MesherKind::CfMesh => "cfMesh",
                MesherKind::BlockMesh => "blockMesh",
                _ => "snappyHexMesh",
            }
        };
        let decMethod = cfg.decompMethod.label();
        let mut stlName = format!("{}.stl", sanitizeSolidName(&self.projectName));
        if self.bodies.is_empty()
            && !self.caseStlFiles.iter().any(|f| f.eq_ignore_ascii_case(&stlName))
            && let Some(firstStl) = self.caseStlFiles.first()
        {
            stlName = firstStl.clone();
        }
        let ofFlavorStr = match self.physicsSetup.ofFlavor {
            OpenFoamFlavor::OpenFoamOrg => "org",
            OpenFoamFlavor::OpenFoamCom => "com",
        };
        let gapModeStr = match cfg.gapMode {
            freeFOAMProtocol::rpc::GapMode::Off => "none",
            other => other.dictValue(),
        };
        let thickModelStr = match cfg.layerThicknessModel {
            freeFOAMProtocol::rpc::LayerThicknessModel::FirstAndExpansion => "first",
            freeFOAMProtocol::rpc::LayerThicknessModel::FinalAndExpansion => "final",
        };
        let extrudeModeStr = match cfg.extrude2DMode {
            Extrude2DMode::Planar2D => "planar",
            Extrude2DMode::WedgeAxisymmetric => "wedge",
            Extrude2DMode::None => "none",
        };
        let cfDomStr = match cfg.cfDomainMode {
            CfDomainMode::ExternalBoundingBox => "externalBox",
            _ => "internal",
        };
        let cfStopStr = cfg.cfStopAfter.dictValue().unwrap_or("none");
        let mut extra: Vec<(String, String)> = vec![
            ("ofFlavor".into(), ofFlavorStr.into()),
            ("bgCellsX".into(), cfg.bgCells[0].max(1).to_string()),
            ("bgCellsY".into(), cfg.bgCells[1].max(1).to_string()),
            ("bgCellsZ".into(), cfg.bgCells[2].max(1).to_string()),
            ("bgGradX".into(), format!("{}", cfg.bgGrading[0])),
            ("bgGradY".into(), format!("{}", cfg.bgGrading[1])),
            ("bgGradZ".into(), format!("{}", cfg.bgGrading[2])),
            ("doCastellated".into(), if cfg.doCastellated { "1" } else { "0" }.into()),
            ("doSnap".into(), if cfg.doSnap { "1" } else { "0" }.into()),
            ("doLayers".into(), if cfg.doLayers { "1" } else { "0" }.into()),
            ("extractFeatures".into(), if cfg.extractFeatures { "1" } else { "0" }.into()),
            ("featureAngleDeg".into(), format!("{}", cfg.snappyIncludedAngleDeg)),
            ("minRefinementLevel".into(), cfg.minRefinementLevel.to_string()),
            ("maxRefinementLevel".into(), cfg.maxRefinementLevel.to_string()),
            ("maxLocalCells".into(), cfg.maxLocalCells.to_string()),
            ("maxGlobalCells".into(), cfg.maxGlobalCells.to_string()),
            ("minRefinementCells".into(), cfg.minRefinementCells.to_string()),
            ("maxLoadUnbalance".into(), format!("{}", cfg.maxLoadUnbalance)),
            ("nCellsBetweenLevels".into(), cfg.nCellsBetweenLevels.to_string()),
            ("resolveFeatureAngleDeg".into(), format!("{}", cfg.resolveFeatureAngleDeg)),
            ("allowFreeStandingZoneFaces".into(), if cfg.allowFreeStandingZoneFaces { "1" } else { "0" }.into()),
            ("gapMode".into(), gapModeStr.into()),
            ("gapCells".into(), cfg.gapCells.to_string()),
            ("gapMaxLevel".into(), cfg.gapMaxLevel.to_string()),
            ("nSmoothPatch".into(), cfg.nSmoothPatch.to_string()),
            ("snapTolerance".into(), format!("{}", cfg.snapTolerance)),
            ("nSolveIter".into(), cfg.nSolveIter.to_string()),
            ("nRelaxIter".into(), cfg.nRelaxIter.to_string()),
            ("nFeatureSnapIter".into(), cfg.nFeatureSnapIter.to_string()),
            ("implicitFeatureSnap".into(), if cfg.implicitFeatureSnap { "1" } else { "0" }.into()),
            ("explicitFeatureSnap".into(), if cfg.explicitFeatureSnap { "1" } else { "0" }.into()),
            ("multiRegionFeatureSnap".into(), if cfg.multiRegionFeatureSnap { "1" } else { "0" }.into()),
            ("featureEdgeLevel".into(), cfg.featureEdgeLevel.to_string()),
            ("avoidDiagonal".into(), if cfg.avoidDiagonal { "1" } else { "0" }.into()),
            ("strictRegionSnap".into(), if cfg.strictRegionSnap { "1" } else { "0" }.into()),
            ("relaxedBoundarySkewness".into(), format!("{}", cfg.relaxedBoundarySkewness)),
            ("relativeSizes".into(), if cfg.relativeSizes { "1" } else { "0" }.into()),
            ("layerThicknessModel".into(), thickModelStr.into()),
            ("expansionRatio".into(), format!("{}", cfg.expansionRatio)),
            ("finalLayerThickness".into(), format!("{}", cfg.finalLayerThickness)),
            ("firstLayerThicknessM".into(), format!("{}", cfg.firstLayerThicknessM)),
            ("minThickness".into(), format!("{}", cfg.minThickness)),
            ("nGrow".into(), cfg.nGrow.to_string()),
            ("layerFeatureAngleDeg".into(), format!("{}", cfg.layerFeatureAngleDeg)),
            ("slipFeatureAngleDeg".into(), format!("{}", cfg.slipFeatureAngleDeg)),
            ("nSmoothSurfaceNormals".into(), cfg.nSmoothSurfaceNormals.to_string()),
            ("nSmoothNormals".into(), cfg.nSmoothNormals.to_string()),
            ("nSmoothThickness".into(), cfg.nSmoothThickness.to_string()),
            ("maxFaceThicknessRatio".into(), format!("{}", cfg.maxFaceThicknessRatio)),
            ("maxThicknessToMedialRatio".into(), format!("{}", cfg.maxThicknessToMedialRatio)),
            ("minMedialAxisAngle".into(), format!("{}", cfg.minMedialAxisAngle)),
            ("nBufferCellsNoExtrude".into(), cfg.nBufferCellsNoExtrude.to_string()),
            ("nLayerIter".into(), cfg.nLayerIter.to_string()),
            ("nRelaxedIter".into(), cfg.nRelaxedIter.to_string()),
            ("maxNonOrtho".into(), format!("{}", cfg.maxNonOrtho)),
            ("relaxedMaxNonOrtho".into(), format!("{}", cfg.relaxedMaxNonOrtho)),
            ("maxBoundarySkewness".into(), format!("{}", cfg.maxBoundarySkewness)),
            ("maxInternalSkewness".into(), format!("{}", cfg.maxInternalSkewness)),
            ("maxConcave".into(), format!("{}", cfg.maxConcave)),
            ("minVol".into(), format!("{:e}", cfg.minVol)),
            ("minDeterminant".into(), format!("{}", cfg.minDeterminant)),
            ("minFaceWeight".into(), format!("{}", cfg.minFaceWeight)),
            ("extrude2DMode".into(), extrudeModeStr.into()),
            ("extrudeSourcePatch".into(), sanitizeSolidName(&cfg.extrudeSourcePatch)),
            ("extrudeExposedPatch".into(), sanitizeSolidName(&cfg.extrudeExposedPatch)),
            ("extrudeThicknessM".into(), format!("{}", cfg.extrudeThicknessM)),
            ("extrudeWedgeAngleDeg".into(), format!("{}", cfg.extrudeWedgeAngleDeg)),
            ("extrudeAxisPtX".into(), format!("{}", cfg.extrudeAxisPt[0])),
            ("extrudeAxisPtY".into(), format!("{}", cfg.extrudeAxisPt[1])),
            ("extrudeAxisPtZ".into(), format!("{}", cfg.extrudeAxisPt[2])),
            ("extrudeAxisDirX".into(), format!("{}", cfg.extrudeAxisDir[0])),
            ("extrudeAxisDirY".into(), format!("{}", cfg.extrudeAxisDir[1])),
            ("extrudeAxisDirZ".into(), format!("{}", cfg.extrudeAxisDir[2])),
            ("cfDomainMode".into(), cfDomStr.into()),
            ("cfExtractFeatures".into(), if cfg.cfExtractFeatures { "1" } else { "0" }.into()),
            ("cfBoundaryCellSizeM".into(), format!("{}", cfg.cfBoundaryCellSizeM)),
            ("cfBoundaryRefinementThicknessM".into(), format!("{}", cfg.cfBoundaryRefinementThicknessM)),
            ("cfMinCellSizeM".into(), format!("{}", cfg.cfMinCellSizeM)),
            ("cfDoLayers".into(), if cfg.cfDoLayers { "1" } else { "0" }.into()),
            ("cfThicknessRatio".into(), format!("{}", cfg.cfThicknessRatio)),
            ("cfFirstLayerThicknessM".into(), format!("{}", cfg.cfFirstLayerThicknessM)),
            ("cfKeepCellsIntersectingBoundary".into(), if cfg.cfKeepCellsIntersectingBoundary { "1" } else { "0" }.into()),
            ("cfCheckForGluedMesh".into(), if cfg.cfCheckForGluedMesh { "1" } else { "0" }.into()),
            ("cfAllowDiscontinuity".into(), if cfg.cfAllowDiscontinuity { "1" } else { "0" }.into()),
            ("cfUntangleLayers".into(), if cfg.cfUntangleLayers { "1" } else { "0" }.into()),
            ("cfStopAfter".into(), cfStopStr.into()),
            ("cfOptimiseLayer".into(), if cfg.cfOptimiseLayer { "1" } else { "0" }.into()),
            ("cfOptSmoothNormals".into(), cfg.cfOptSmoothNormals.to_string()),
            ("cfOptMaxIterations".into(), cfg.cfOptMaxIterations.to_string()),
            ("cfOptFeatureSizeFactor".into(), format!("{}", cfg.cfOptFeatureSizeFactor)),
            ("cfOptRecalcNormals".into(), if cfg.cfOptRecalcNormals { "1" } else { "0" }.into()),
            ("cfOptRelThicknessTol".into(), format!("{}", cfg.cfOptRelThicknessTol)),
            ("cfRenameBoundary".into(), if cfg.cfRenameBoundary { "1" } else { "0" }.into()),
            ("cfDefaultBoundaryName".into(), sanitizeSolidName(&cfg.cfDefaultBoundaryName)),
            ("cfDefaultBoundaryType".into(), cfg.cfDefaultBoundaryType.clone()),
            ("cfImproveQuality".into(), if cfg.cfImproveQuality { "1" } else { "0" }.into()),
            ("cfMaxNonOrtho".into(), format!("{}", cfg.cfMaxNonOrtho)),
            ("cfMaxSkewness".into(), format!("{}", cfg.cfMaxSkewness)),
        ];
        extra.push(("patchRefCount".into(), cfg.patchRefinements.len().to_string()));
        for (i, pr) in cfg.patchRefinements.iter().enumerate() {
            let pType = pr.surfaceRole.polyPatchType();
            let sRole = pr.surfaceRole.dictRole();
            let retStr = match pr.cfPatchCellRetention {
                CfPatchCellRetention::Keep => "keep",
                CfPatchCellRetention::Remove => "remove",
                CfPatchCellRetention::Auto => "auto",
            };
            extra.push((
                format!("patchRef_{i}"),
                format!(
                    "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                    sanitizeSolidName(&pr.patchName),
                    pr.minLevel,
                    pr.maxLevel,
                    if pr.layersEnabled { 1 } else { 0 },
                    pr.nLayers,
                    pType,
                    pr.cfCellSizeM,
                    sRole,
                    sanitizeSolidName(&pr.amiNeighbourPatch),
                    pr.cfRefinementThicknessM,
                    pr.cfLayerRatioOverride,
                    pr.cfFirstLayerOverrideM,
                    retStr,
                ),
            ));
        }
        extra.push(("refBoxCount".into(), cfg.refinementBoxes.len().to_string()));
        for (i, b) in cfg.refinementBoxes.iter().enumerate() {
            let shapeStr = match b.shape {
                freeFOAMProtocol::rpc::RefinementShape::Sphere => "sphere",
                freeFOAMProtocol::rpc::RefinementShape::Cylinder => "cylinder",
                _ => "box",
            };
            let zRole = match b.zoneRole {
                VolumeZoneRole::CellZone => "cellZone",
                VolumeZoneRole::FaceZone => "faceZone",
                VolumeZoneRole::RefinementOnly => "refinement",
            };
            extra.push((
                format!("refBox_{i}"),
                format!(
                    "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                    sanitizeSolidName(&b.name),
                    shapeStr,
                    b.mode,
                    b.level,
                    b.minPt[0],
                    b.minPt[1],
                    b.minPt[2],
                    b.maxPt[0],
                    b.maxPt[1],
                    b.maxPt[2],
                    b.radius,
                    b.distanceM,
                    zRole,
                ),
            ));
        }
        extra.push(("extraRegionCount".into(), cfg.extraRegions.len().to_string()));
        for (i, r) in cfg.extraRegions.iter().enumerate() {
            extra.push((
                format!("extraRegion_{i}"),
                format!("{}|{}|{}|{}", sanitizeSolidName(&r.name), r.point[0], r.point[1], r.point[2]),
            ));
        }
        extra.push(("cfObjCount".into(), cfg.cfObjects.len().to_string()));
        for (i, o) in cfg.cfObjects.iter().enumerate() {
            let kStr = match o.kind {
                CfObjectKind::Plane => "plane",
                CfObjectKind::Sphere => "sphere",
                CfObjectKind::Cone => "cone",
                CfObjectKind::HollowCone => "hollowCone",
                CfObjectKind::Line => "line",
                CfObjectKind::Box => "box",
            };
            let zRole = match o.zoneRole {
                VolumeZoneRole::CellZone => "cellZone",
                VolumeZoneRole::FaceZone => "faceZone",
                VolumeZoneRole::RefinementOnly => "refinement",
            };
            let p1x = if o.kind == CfObjectKind::Plane { o.planeNormal[0] } else { o.p1[0] };
            let p1y = if o.kind == CfObjectKind::Plane { o.planeNormal[1] } else { o.p1[1] };
            let p1z = if o.kind == CfObjectKind::Plane { o.planeNormal[2] } else { o.p1[2] };
            let scx = if o.kind == CfObjectKind::Plane { o.planeScalingFactor } else { o.scale[0] };
            extra.push((
                format!("cfObj_{i}"),
                format!(
                    "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
                    sanitizeSolidName(&o.name),
                    kStr,
                    o.cellSizeM,
                    o.p0[0],
                    o.p0[1],
                    o.p0[2],
                    p1x,
                    p1y,
                    p1z,
                    o.radius0,
                    o.radius1,
                    o.radius0Inner,
                    o.radius1Inner,
                    o.length[0],
                    o.length[1],
                    o.length[2],
                    if o.anisotropic { 1 } else { 0 },
                    scx,
                    o.scale[1],
                    o.scale[2],
                    o.refinementThicknessM,
                    zRole,
                ),
            ));
        }
        extra.push(("cfFileRefCount".into(), cfg.cfFileRefinements.len().to_string()));
        for (i, fr) in cfg.cfFileRefinements.iter().enumerate() {
            let kindStr = match fr.kind {
                freeFOAMProtocol::rpc::CfFileRefinementKind::EdgeMesh => "edge",
                freeFOAMProtocol::rpc::CfFileRefinementKind::SurfaceMesh => "surface",
            };
            extra.push((
                format!("cfFileRef_{i}"),
                format!(
                    "{}|{}|{}|{}|{kindStr}",
                    sanitizeSolidName(&fr.name),
                    fr.filePath,
                    fr.cellSizeM,
                    fr.refinementThicknessM
                ),
            ));
        }
        let activeCellSize = if mesherKind == "cfMesh" {
            cfg.cfMaxCellSizeM.max(1e-5)
        } else {
            cfg.baseCellSizeM.max(1e-5)
        };
        let activeLayers = if mesherKind == "cfMesh" {
            cfg.cfNLayers
        } else {
            cfg.nSurfaceLayers
        };
        let spec = CaseMesherSpecDto {
            mesherKind: mesherKind.into(),
            bboxMin: cfg.bgBoundsMin,
            bboxMax: cfg.bgBoundsMax,
            cellSize: activeCellSize,
            nProcs: self.physicsSetup.nProcs.max(1) as u32,
            decomposeMethod: decMethod.into(),
            decomposeDivisions: self.physicsSetup.decomposeDivisions.unwrap_or([2, 1, 1]),
            stlNames: vec![stlName.clone()],
            locationInMesh: cfg.locationInMesh,
            nSurfaceLayers: activeLayers,
            extraEntries: extra,
        };
        if stlExportPending {
            self.pendingMesherSpecAfterStl = Some((caseStr, spec));
        } else {
            self.net.send(NetCmd::CaseMesher {
                caseDir: caseStr,
                spec,
            });
        }
        Ok((vec!["system/blockMeshDict".into(), "system/snappyHexMeshDict".into()], Some(stlName)))
    }

    pub(super) fn cadStlSignature(&self) -> u64 {
        let mut buf: Vec<u8> = Vec::with_capacity(512);
        if let Some(ref ch) = self.chainHash {
            buf.extend_from_slice(ch.as_bytes());
        }
        buf.push(0x1f);
        for b in &self.bodies {
            buf.extend_from_slice(&b.bodyId.to_le_bytes());
            buf.push(if b.suppressed { 1 } else { 0 });
            buf.extend_from_slice(b.chainHash.as_bytes());
            buf.push(0x1e);
        }
        buf.push(0x1d);
        for g in &self.namedGroups {
            buf.extend_from_slice(g.name.as_bytes());
            buf.push(if g.suppressed { 1 } else { 0 });
            buf.extend_from_slice(&(g.faceIds.len() as u64).to_le_bytes());
            for &fid in &g.faceIds {
                buf.extend_from_slice(&fid.to_le_bytes());
            }
            buf.push(0x1c);
        }
        freeFOAMProtocol::xxh3Digest64(&buf)
    }

    pub(super) fn exportNamedPatchesStlIfChanged(&mut self) -> bool {
        if self.activeCaseDir.is_none() || self.bodies.is_empty() {
            return false;
        }
        let curSig = self.cadStlSignature();
        let sigHex = format!("{curSig:016x}");
        self.dispatchAsyncMeshingStl(sigHex, None)
    }

    pub(super) fn shouldRunFeatureExtract(
        &self,
        outRelPath: &str,
        stlRelPath: &str,
        angleKey: &str,
        angleDeg: f64,
    ) -> bool {
        if self.pendingMesherSpecAfterStl.is_some() {
            return true;
        }
        let angleChanged = match self.lastFeatureAngleByKey.get(angleKey) {
            Some(&prevAng) => (prevAng - angleDeg).abs() > 1e-3,
            None => true,
        };
        if angleChanged || self.settings.connectionMode.isRemote() {
            return true;
        }
        let Some(ref caseDir) = self.activeCaseDir else {
            return true;
        };
        let outPath = Path::new(caseDir).join(outRelPath);
        let stlPath = Path::new(caseDir).join(stlRelPath);
        let (Ok(outMeta), Ok(stlMeta)) = (std::fs::metadata(&outPath), std::fs::metadata(&stlPath)) else {
            return true;
        };
        if !outMeta.is_file() || outMeta.len() == 0 {
            return true;
        }
        let (Ok(outTime), Ok(stlTime)) = (outMeta.modified(), stlMeta.modified()) else {
            return true;
        };
        outTime < stlTime
    }

    pub(super) fn recordFeatureExtractAngle(&mut self, angleKey: &str, angleDeg: f64) {
        self.lastFeatureAngleByKey.insert(angleKey.to_string(), angleDeg);
    }

    pub(super) fn detectLoadedMeshKind(&mut self, nCells: u64) -> LoadedMeshKind {
        if self.blockMeshFresh {
            return LoadedMeshKind::BlockMesh;
        }
        if let Some((bmin, bmax, cells, bmTotal)) = self.engineBlockMeshSummary
            && nCells > 0
            && bmTotal == nCells
        {
            if !self.meshSetup.baseGridConfigured {
                self.meshSetup.bgBoundsMin = bmin;
                self.meshSetup.bgBoundsMax = bmax;
                self.meshSetup.bgCells = cells;
                let span = ((bmax[0] - bmin[0]).abs() / cells[0].max(1) as f64)
                    .max((bmax[1] - bmin[1]).abs() / cells[1].max(1) as f64)
                    .max((bmax[2] - bmin[2]).abs() / cells[2].max(1) as f64);
                if span.is_finite() && span > 1e-6 {
                    self.meshSetup.baseCellSizeM = span;
                }
                self.meshSetup.flowDomainMode = FlowDomainMode::Internal;
                self.meshSetup.baseGridConfigured = true;
            }
            return LoadedMeshKind::BlockMesh;
        }
        if self.meshSetup.mesher.canonical() == MesherKind::CfMesh {
            LoadedMeshKind::CfMesh
        } else {
            LoadedMeshKind::SnappyHexMesh
        }
    }
}

pub(super) fn sanitizeSolidName(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
            out.push(ch);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "geometry".into()
    } else {
        trimmed.to_string()
    }
}

pub(super) fn computeGridDivisions(bmin: [f64; 3], bmax: [f64; 3], cellSize: f64) -> [u32; 3] {
    let h = cellSize.max(1e-5);
    [
        ((bmax[0] - bmin[0]).abs() / h).ceil().max(1.0) as u32,
        ((bmax[1] - bmin[1]).abs() / h).ceil().max(1.0) as u32,
        ((bmax[2] - bmin[2]).abs() / h).ceil().max(1.0) as u32,
    ]
}

pub(super) fn computeDomainBoundsFromBbox(
    bmin: [f64; 3],
    bmax: [f64; 3],
    mode: FlowDomainMode,
    padNeg: [f64; 3],
    padPos: [f64; 3],
    internalPadM: f64,
) -> ([f64; 3], [f64; 3]) {
    let ext = [
        (bmax[0] - bmin[0]).abs().max(1e-3),
        (bmax[1] - bmin[1]).abs().max(1e-3),
        (bmax[2] - bmin[2]).abs().max(1e-3),
    ];
    match mode {
        FlowDomainMode::External => (
            [
                bmin[0] - ext[0] * padNeg[0].max(0.0),
                bmin[1] - ext[1] * padNeg[1].max(0.0),
                bmin[2] - ext[2] * padNeg[2].max(0.0),
            ],
            [
                bmax[0] + ext[0] * padPos[0].max(0.0),
                bmax[1] + ext[1] * padPos[1].max(0.0),
                bmax[2] + ext[2] * padPos[2].max(0.0),
            ],
        ),
        _ => {
            let p = internalPadM.max(1e-4);
            (
                [bmin[0] - p, bmin[1] - p, bmin[2] - p],
                [bmax[0] + p, bmax[1] + p, bmax[2] + p],
            )
        }
    }
}

pub(super) fn computeTrisBbox(tris: &[[[f32; 3]; 3]]) -> Option<([f64; 3], [f64; 3])> {
    if tris.is_empty() {
        return None;
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for t in tris {
        for v in t {
            for k in 0..3 {
                let c = v[k] as f64;
                if c < lo[k] {
                    lo[k] = c;
                }
                if c > hi[k] {
                    hi[k] = c;
                }
            }
        }
    }
    Some((lo, hi))
}

pub(super) fn isPointInsideTris(pt: [f64; 3], tris: &[[[f32; 3]; 3]]) -> bool {
    let dir = [1.0_f64, 0.137_f64, 0.271_f64];
    let mut hits: usize = 0;
    for t in tris {
        let v0 = [t[0][0] as f64, t[0][1] as f64, t[0][2] as f64];
        let v1 = [t[1][0] as f64, t[1][1] as f64, t[1][2] as f64];
        let v2 = [t[2][0] as f64, t[2][1] as f64, t[2][2] as f64];
        let e1 = [v1[0] - v0[0], v1[1] - v0[1], v1[2] - v0[2]];
        let e2 = [v2[0] - v0[0], v2[1] - v0[1], v2[2] - v0[2]];
        let h = [
            dir[1] * e2[2] - dir[2] * e2[1],
            dir[2] * e2[0] - dir[0] * e2[2],
            dir[0] * e2[1] - dir[1] * e2[0],
        ];
        let a = e1[0] * h[0] + e1[1] * h[1] + e1[2] * h[2];
        if a.abs() < 1e-12 {
            continue;
        }
        let f = 1.0 / a;
        let s = [pt[0] - v0[0], pt[1] - v0[1], pt[2] - v0[2]];
        let u = f * (s[0] * h[0] + s[1] * h[1] + s[2] * h[2]);
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = [
            s[1] * e1[2] - s[2] * e1[1],
            s[2] * e1[0] - s[0] * e1[2],
            s[0] * e1[1] - s[1] * e1[0],
        ];
        let v = f * (dir[0] * q[0] + dir[1] * q[1] + dir[2] * q[2]);
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let dist = f * (e2[0] * q[0] + e2[1] * q[1] + e2[2] * q[2]);
        if dist > 1e-9 {
            hits += 1;
        }
    }
    hits % 2 == 1
}
