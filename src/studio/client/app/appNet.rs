use super::*;

impl FreeFoamApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn loadCadmChunk(
        &mut self,
        name: String,
        chunk: CadmChunk,
        sourcePath: Option<String>,
        sourceHash: Option<String>,
        chainHash: Option<String>,
        append: bool,
        resetHistory: bool,
        preservePatches: bool,
        bodyOverride: Option<(u32, u32)>,
    ) -> (u32, u32) {
        let replaceFullScene = bodyOverride.is_none();
        let hadExisting = append && !replaceFullScene && !self.bodies.is_empty();
        self.cadTool.gizmo.kernelFrameValid = false;

        if replaceFullScene {
            self.bodies.clear();
            self.patches.clear();
            self.topology.clear();
            self.nextBodyId = 1;
            if !preservePatches {
                self.selectedFace = 0;
                self.selectedFaces.clear();
            }
        }

        if (!append && (self.activeCaseDir.is_none() || resetHistory))
            || self.projectName == "Untitled"
        {
            self.projectName = name.clone();
        }

        let (bodyId, faceIdOffset) = if let Some((bid, off)) = bodyOverride {
            self.nextBodyId = self.nextBodyId.max(bid + 1);
            (bid, off)
        } else {
            let bid = self.nextBodyId;
            self.nextBodyId += 1;
            (bid, 0)
        };

        if hadExisting {
            self.cadBboxMin = glam::Vec3::from_array(self.cadBboxMin)
                .min(glam::Vec3::from_array(chunk.bboxMin))
                .to_array();
            self.cadBboxMax = glam::Vec3::from_array(self.cadBboxMax)
                .max(glam::Vec3::from_array(chunk.bboxMax))
                .to_array();
        } else {
            self.cadBboxMin = chunk.bboxMin;
            self.cadBboxMax = chunk.bboxMax;
        }

        let resolvedChain = chainHash
            .or_else(|| self.chainHash.clone())
            .unwrap_or_else(|| {
                chunk
                    .contentHash()
                    .map(|h| format!("{h:016x}"))
                    .unwrap_or_else(|_| "0000000000000000".into())
            });
        self.etagHex = resolvedChain.rsplit('_').next().unwrap_or(&resolvedChain).chars().take(8).collect();

        let triCount = chunk.numTris();
        let newPatches = self
            .topology
            .ingestCadmChunkAndExtractPatches(&chunk, bodyId, faceIdOffset);
        let faceCount = newPatches.len() as u32;

        if !preservePatches || self.patches.is_empty() {
            if append && !replaceFullScene {
                self.patches.extend(newPatches);
            } else {
                self.patches = newPatches;
            }
        }

        if preservePatches && bodyOverride.is_none() {
            NamedPatchManager::rematchAfterReload(&mut self.namedGroups, &self.topology);
        }

        let snapChain = resolvedChain.clone();

        if bodyOverride.is_none() && triCount > 0 {
            self.bodies.push(BodyRecord {
                bodyId,
                name: name.clone(),
                sourcePath,
                sourceHash,
                chainHash: resolvedChain,
                faceIdOffset,
                faceCount,
                triCount,
                visible: true,
                suppressed: false,
            });
        }
        self.treeState.geomOpen = true;
        if self.meshSetup.flowDomainMode != FlowDomainMode::Unselected
            && (!append || !self.meshSetup.baseGridConfigured)
        {
            self.recomputeDomainBoundsFromMode(true);
            self.autoPlaceLocationInMeshFromCad();
        }

        self.showCad = true;
        self.historyCadHidden = false;
        self.meshLocCache = None;
        self.blockMeshFresh = false;
        self.activeJobKind = 0;
        if self.history.is_empty() && !self.bodies.is_empty() {
            self.history = vec![HistoryOp {
                id: 1,
                opKind: "Import".into(),
                label: "Import Geometry".into(),
                summary: name.clone(),
                suppressed: false,
                chainHash: snapChain.clone(),
                snapshotName: name.clone(),
                paramsFbs: Vec::new(),
                parentGroupId: None,
                isGroup: false,
                expanded: true,
            }];
            self.activeSketchGroupId = None;
            self.rollbackIndex = 1;
            self.nextOpId = 2;
        }
        if !preservePatches {
            if resetHistory {
                self.history = vec![HistoryOp {
                    id: 1,
                    opKind: "Import".into(),
                    label: "Import Geometry".into(),
                    summary: name.clone(),
                    suppressed: false,
                    chainHash: snapChain.clone(),
                    snapshotName: name.clone(),
                    paramsFbs: Vec::new(),
                    parentGroupId: None,
                    isGroup: false,
                    expanded: true,
                }];
                self.activeSketchGroupId = None;
                self.rollbackIndex = self.history.len();
                self.nextOpId = 2;
            } else if append {
                let id = self.nextOpId;
                self.nextOpId += 1;
                self.history.truncate(self.rollbackIndex);
                self.history.push(HistoryOp {
                    id,
                    opKind: "Import".into(),
                    label: "Append Geometry".into(),
                    summary: name.clone(),
                    suppressed: false,
                    chainHash: snapChain.clone(),
                    snapshotName: name.clone(),
                    paramsFbs: Vec::new(),
                    parentGroupId: None,
                    isGroup: false,
                    expanded: true,
                });
                self.rollbackIndex = self.history.len();
            } else if self.rollbackIndex > 0
                && self.rollbackIndex <= self.history.len()
                && !self.history[self.rollbackIndex - 1].isGroup
                && self.history[self.rollbackIndex - 1].chainHash.is_empty()
            {
                let activeOp = &mut self.history[self.rollbackIndex - 1];
                activeOp.chainHash = snapChain.clone();
                activeOp.snapshotName = name.clone();
            }
            self.selectedFace = 0;
            self.selectedFaces.clear();
            self.selectedEdgeIdx = None;
            self.selectedVertexIdx = None;
            self.cadTool.hoveredEdgeIdx = None;
            self.cadTool.selectedEdgeIndices.clear();
            self.cadTool.volumeOpts.capFaces.clear();
            self.cadTool.volumeOpts.seedFace = None;
            self.cadTool.volumeOpts.cavityFaceIds.clear();
            self.depthPeelHits.clear();
            self.depthPeelCursor = 0;
            self.measureResult = None;
            self.measurePickA = None;
            self.probeHit = None;
            if triCount > 0 && resetHistory {
                self.camera.fitBbox(self.cadBboxMin, self.cadBboxMax);
            }
            self.section.offset = 0.5 * (self.cadBboxMin[2] + self.cadBboxMax[2]);
        }

        if let Ok(mut shared) = self.gpuShared.lock() {
            shared.clearScene = false;
            if replaceFullScene {
                shared.pendingUploads.clear();
                shared.removeBodyIds.clear();
            }
            shared.pendingUploads.push(PendingBodyUpload {
                bodyId,
                faceIdOffset,
                chunk,
                replaceAll: replaceFullScene,
            });
        }
        self.syncPaletteToGpu();
        self.refreshValidationAndBadges();
        let modeLbl = if append { "Appended" } else { "Loaded" };
        let msg = format!(
            "[cadm] {modeLbl} '{}' (body #{bodyId}, {faceCount} faces, total {} bodies / {} faces, ETag:{})",
            name,
            self.bodies.len(),
            self.patches.len(),
            self.etagHex
        );
        self.pushConsoleLine(format!("Command: {msg}"));
        self.log(msg);
        (bodyId, faceIdOffset)
    }

    fn upsertTelemetrySample(&mut self, sample: TelemetrySample) {
        for r in &sample.residuals {
            match r.field.as_str() {
                "p" | "p_rgh" => self.resPressureLabel = r.field.clone(),
                "omega" | "epsilon" => self.resTurbLabel = r.field.clone(),
                "h" | "e" | "T" => self.resEnergyLabel = r.field.clone(),
                _ => {}
            }
        }
        if let Some(last) = self.telemetry.last_mut()
            && (last.iteration - sample.iteration).abs() < 1e-9
        {
            if sample.p > 0.0 { last.p = sample.p; }
            if sample.ux > 0.0 { last.ux = sample.ux; }
            if sample.uy > 0.0 { last.uy = sample.uy; }
            if sample.uz > 0.0 { last.uz = sample.uz; }
            if sample.k > 0.0 { last.k = sample.k; }
            if sample.omega > 0.0 { last.omega = sample.omega; }
            if sample.energy > 0.0 { last.energy = sample.energy; }
            for entry in sample.residuals {
                if let Some(ex) = last.residuals.iter_mut().find(|r| r.field == entry.field) {
                    if ex.initial <= 0.0 && entry.initial > 0.0 {
                        ex.initial = entry.initial;
                    }
                    if entry.finalVal > 0.0 {
                        ex.finalVal = entry.finalVal;
                    }
                } else {
                    last.residuals.push(entry);
                }
            }
            return;
        }
        if let Some(last) = self.telemetry.last()
            && sample.iteration + 1e-9 < last.iteration
        {
            self.telemetry.clear();
        }
        self.telemetry.push(sample);
        if self.telemetry.len() > 25_000 {
            self.telemetry.remove(0);
        }
    }

    pub(super) fn syncResidualWatcher(&mut self, forceReload: bool) {
        if !self.servers.computeConnected {
            return;
        }
        let targetDir = self.activeCaseDir.clone().unwrap_or_default();
        if !forceReload && self.watchedResidualCase == targetDir {
            return;
        }
        self.watchedResidualCase = targetDir.clone();
        self.net.send(NetCmd::WatchCaseResiduals {
            caseDir: targetDir,
            solverId: self.physicsSetup.solverId.clone(),
            anchorToEnd: false,
        });
    }

    pub(super) fn drainNetEvents(&mut self) {
        for ev in self.net.pollEvents() {
            match ev {
                NetEvent::Health {
                    cadConnected,
                    computeConnected,
                    vtkEnabled,
                    vtkParallel,
                    smpThreads,
                    maxThreads,
                    hasEngineMesh,
                    engineMeshCells,
                } => {
                    let computeJustConnected = computeConnected && !self.servers.computeConnected;
                    self.servers.cadConnected = cadConnected;
                    self.servers.computeConnected = computeConnected;
                    self.servers.vtkEnabled = vtkEnabled;
                    self.servers.vtkParallel = vtkParallel;
                    self.servers.smpThreads = smpThreads;
                    self.servers.maxThreads = maxThreads;
                    self.servers.hasEngineMesh = hasEngineMesh;
                    self.servers.engineMeshCells = engineMeshCells;
                    if !computeConnected {
                        self.wslConsole.wslDistroName = None;
                    } else {
                        if !self.discoveredSolversRequested {
                            self.discoveredSolversRequested = true;
                            self.net.send(NetCmd::DiscoverOpenFoamSolvers);
                            self.net.send(NetCmd::ListWslDistros);
                        }
                        if computeJustConnected {
                            if let Some(dir) = self.activeCaseDir.clone() {
                                if self.lastAppliedDictsHash == 0 {
                                    self.requestCaseSnapshot(&dir);
                                }
                                self.syncResidualWatcher(true);
                            }
                        }
                    }
                }
                NetEvent::PtyReady(distro) => {
                    self.wslConsole.wslDistroName = Some(distro);
                    if let Some(ref dir) = self.activeCaseDir {
                        let wslPath = winToWslPath(Path::new(dir));
                        self.net.send(NetCmd::PtyCommand(format!("cd \"{wslPath}\"")));
                    }
                }
                NetEvent::PtyBytes(bytes) => {
                    self.wslConsole.pushPtyBytes(&bytes);
                    for reply in self.wslConsole.takePendingPtyWrites() {
                        self.net.send(NetCmd::PtyInput(reply));
                    }

                }
                NetEvent::PtyExit(message) => {
                    self.wslConsole.pushSemantic(message);
                }
                NetEvent::JobState(running) => {
                    let wasRunning = self.solverRunning;
                    self.solverRunning = running;
                    if wasRunning && !running {
                        let finishedKind = self.activeJobKind;
                        if self.gracefulStopPending {
                            self.gracefulStopPending = false;
                            self.physicsSetup.controlDict.stopAt = "endTime".into();
                            if let Some(ref dir) = self.activeCaseDir
                                && self.servers.computeConnected
                            {
                                self.net.send(NetCmd::CasePatch {
                                    caseDir: dir.clone(),
                                    distro: (!self.settings.wslDistro.trim().is_empty())
                                        .then(|| self.settings.wslDistro.clone()),
                                    bashrc: self.selectedOfBashrc(),
                                    edits: vec![freeFOAMProtocol::CaseDictEditDto {
                                        relPath: "system/controlDict".into(),
                                        keyPath: vec!["stopAt".into()],
                                        value: "endTime".into(),
                                        ..freeFOAMProtocol::CaseDictEditDto::default()
                                    }],
                                });
                            }
                        }
                        if finishedKind == 1 {
                            self.blockMeshFresh = self.hasPolyMeshFilesOnDisk();
                            self.stampMeshCompleted();
                        } else if finishedKind == 2 || finishedKind == 3 {
                            self.blockMeshFresh = false;
                            self.stampMeshCompleted();
                        } else {
                            self.refreshCaseIntegrity();
                        }
                        if matches!(finishedKind, 1 | 2 | 3)
                            && self.autoLoadMeshAfterMeshing
                            && self.servers.cadConnected
                            && !self.meshLoadPending
                            && let Some(ref dir) = self.activeCaseDir
                        {
                            self.meshLoadPending = true;
                            self.net.send(NetCmd::MeshLoad {
                                path: dir.clone(),
                                caseType: "openfoam".into(),
                            });
                        }
                        if let Some(ref dir) = self.activeCaseDir
                            && self.servers.computeConnected
                        {
                            self.requestCaseSnapshot(&dir.clone());
                        }
                        self.activeJobKind = 0;
                        self.caseBrowser.refresh();
                    }
                    if wasRunning && !running && !self.recentJobLogs.is_empty() {
                        let diags = LogDiagnosisEngine::diagnoseLog(&self.recentJobLogs);
                        for d in diags {
                            self.wslConsole.pushLine(ConsoleLine::systemWarn(format!(
                                "[Diagnosis: {}] {} -> {}",
                                d.code, d.title, d.suggestion
                            )));
                            self.wslConsole.expanded = true;
                        }
                    }
                }
                NetEvent::JobLog(line) => {
                    self.recentJobLogs.push(line.clone());
                    if self.recentJobLogs.len() > 500 {
                        let excess = self.recentJobLogs.len() - 500;
                        self.recentJobLogs.drain(0..excess);
                    }
                    let lc = line.to_ascii_lowercase();
                    if lc.contains("mesh ok.") {
                        if let Some(ref mut mo) = self.meshObject {
                            mo.checkOk = Some(true);
                            mo.checkSummary = Some("OK".into());
                        }
                    } else if lc.contains("failed") && lc.contains("mesh check") {
                        if let Some(ref mut mo) = self.meshObject {
                            mo.checkOk = Some(false);
                            mo.checkSummary = Some("Warn".into());
                        }
                    }
                    if lc.contains("fatal error") || lc.contains("foam exiting") {
                        self.wslConsole.pushLine(ConsoleLine::systemErr(line.clone()));
                    } else if lc.contains("warning") {
                        self.wslConsole.pushLine(ConsoleLine::systemWarn(line.clone()));
                    } else {
                        self.wslConsole.pushLine(ConsoleLine::plain(line.clone(), None, false));
                    }
                    self.log(line);
                }
                NetEvent::Telemetry(sample) => {
                    self.upsertTelemetrySample(sample);
                }
                NetEvent::CadProbed(res) => {
                    if let Some(ref mut dlg) = self.preImport {
                        match res {
                            Ok(info) => dlg.applyProbe(info),
                            Err(e) => {
                                dlg.probing = false;
                                dlg.probeError = Some(e);
                            }
                        }
                    }
                }
                NetEvent::CadmLoaded {
                    name,
                    chunk,
                    sourceHash,
                    chainHash,
                    patchNames,
                    stlInfo,
                    cadMeta,
                    append,
                } => {
                    self.cadBusy = None;
                    self.liveDragInFlight = false;
                    self.liveTxnActive = false;
                    let replayTargetId = self.activeReplayTargetOpId.take();
                    let isOp = !append && name.ends_with(".cadm") && !self.history.is_empty();
                    let preserveForReplay = replayTargetId.is_some();
                    let remountedFromCache = self.reconcileGeometryStateByHash(
                        sourceHash.as_deref(),
                        chainHash.as_deref(),
                        &name,
                        append,
                        isOp || preserveForReplay,
                    );
                    if let Some(ref sh) = sourceHash {
                        self.sourceHash = Some(sh.clone());
                    }
                    if let Some(ref ch) = chainHash {
                        self.chainHash = Some(ch.clone());
                    }
                    if let Some(opId) = replayTargetId
                        && let Some(op) = self.history.iter_mut().find(|o| o.id == opId)
                    {
                        op.chainHash = chainHash.clone().unwrap_or_default();
                        op.snapshotName = name.clone();
                    }
                    let srcPath = self.sourceCadPath.clone();
                    if preserveForReplay {
                        self.bodies.clear();
                        self.patches.clear();
                        self.topology.clear();
                        self.nextBodyId = 1;
                    }
                    let isSolidifyOp = name.eq_ignore_ascii_case("SketchSolidify.cadm");
                    let isPullOp = name.eq_ignore_ascii_case("PullModify.cadm");
                    let isMoveOp = name.eq_ignore_ascii_case("MoveTransform.cadm");
                    let (loadedBodyId, faceOffset) = self.loadCadmChunk(
                        name,
                        chunk,
                        srcPath,
                        sourceHash,
                        chainHash,
                        append,
                        !isOp && !append && !preserveForReplay,
                        preserveForReplay,
                        None,
                    );
                    if isSolidifyOp {
                        self.cadTool.sketchSession.clear();
                    }
                    if isPullOp {
                        self.cadTool.pullOpts.distanceM = 0.0;
                    } else if isMoveOp {
                        self.cadTool.moveOpts.distanceM = 0.0;
                        self.cadTool.moveOpts.angleDeg = 0.0;
                        self.cadTool.moveOpts.scaleFactor = 1.0;
                        self.cadTool.gizmo.ctrlCopyActive = false;
                    }
                    if !patchNames.is_empty() {
                        let mut usedCols: Vec<[u8; 4]> = self.patches.iter().map(|x| x.color).collect();
                        for p in &mut self.patches {
                            if p.bodyId != loadedBodyId {
                                continue;
                            }
                            let idx = p.faceId.saturating_sub(faceOffset + 1) as usize;
                            if let Some(pname) = patchNames.get(idx) {
                                p.name = pname.clone();
                                p.isNamedPatch = true;
                                p.role = PatchRole::Wall;
                                let isDefWall = pname.eq_ignore_ascii_case("wall")
                                    || pname.eq_ignore_ascii_case("defaultFaces");
                                let col = freeFOAMProtocol::allocateUniquePatchColor(&usedCols, isDefWall);
                                p.color = col;
                                if !isDefWall {
                                    usedCols.push(col);
                                }
                            }
                        }
                        self.syncPaletteToGpu();
                        self.refreshValidationAndBadges();
                    }
                    if let Some(info) = stlInfo {
                        self.pushConsoleLine(format!("Command: [stl] {info}"));
                    }
                    if let Some(ref meta) = cadMeta {
                        self.ingestCadMeta(meta, true);
                        self.syncBodiesFromCadMeta(meta);
                    }
                    if preserveForReplay || remountedFromCache {
                        NamedPatchManager::rematchAfterReload(&mut self.namedGroups, &self.topology);
                        self.syncMeshPatchesFromCad();
                        self.syncPaletteToGpu();
                        self.refreshValidationAndBadges();
                        if preserveForReplay {
                            self.pumpNextReplayOp();
                        }
                    } else if !append && !isOp {
                        self.syncMeshPatchesFromCad();
                        self.syncPaletteToGpu();
                        self.refreshValidationAndBadges();
                    }
                    if self.pendingReplayQueue.is_empty()
                        && self.settings.autoSaveSession
                        && self.activeCaseDir.is_some()
                    {
                        let _ = self.saveCaseProject();
                    }
                }
                NetEvent::CadmRestored { name, chunk, chainHash, cadMeta } => {
                    self.cadBusy = None;
                    self.liveDragInFlight = false;
                    self.liveTxnActive = false;
                    self.historyCadHidden = false;
                    self.bodies.clear();
                    self.patches.clear();
                    self.topology.clear();
                    self.nextBodyId = 1;
                    self.selectedFace = 0;
                    self.selectedFaces.clear();
                    self.chainHash = Some(chainHash.clone());
                    let srcPath = self.sourceCadPath.clone();
                    let srcHash = self.sourceHash.clone();
                    self.loadCadmChunk(
                        name,
                        chunk,
                        srcPath,
                        srcHash,
                        Some(chainHash),
                        false,
                        false,
                        true,
                        None,
                    );
                    if let Some(ref meta) = cadMeta {
                        self.ingestCadMeta(meta, true);
                        self.syncBodiesFromCadMeta(meta);
                    }
                    NamedPatchManager::rematchAfterReload(&mut self.namedGroups, &self.topology);
                    self.syncPaletteToGpu();
                    self.refreshValidationAndBadges();
                    self.pumpNextReplayOp();
                }
                NetEvent::CadCacheSynced { chainHash, cadMeta } => {
                    self.cadBusy = None;
                    if !chainHash.is_empty() {
                        self.chainHash = Some(chainHash.clone());
                    }
                    let isHandleQuery = cadMeta
                        .as_ref()
                        .is_some_and(|m| m.handleFrame.is_some());
                    if let Some(ref meta) = cadMeta {
                        self.ingestCadMeta(meta, !isHandleQuery);
                        if !isHandleQuery {
                            self.syncBodiesFromCadMeta(meta);
                        }
                    }
                    let emptyEngine = self
                        .cadTool
                        .massReport
                        .as_ref()
                        .is_some_and(|r| r.bodies.is_empty() && r.curveCount == 0 && r.stlTriCount == 0);
                    if emptyEngine {
                        self.bodies.clear();
                        self.patches.clear();
                        self.topology.clear();
                        self.cadTool.gizmo.kernelFrameValid = false;
                        self.historyCadHidden = true;
                        if let Ok(mut shared) = self.gpuShared.lock() {
                            shared.clearScene = true;
                            shared.pendingUploads.clear();
                        }
                        self.syncPaletteToGpu();
                    }
                    if !isHandleQuery {
                        if let Some(rep) = self.cadTool.massReport.as_ref() {
                            if rep.stlTriCount > 0 {
                                self.pushConsoleLine(format!(
                                    "Command: [STL] {} tris · {} open · {} non-manifold · {} shell(s)",
                                    rep.stlTriCount,
                                    rep.stlOpenEdges,
                                    rep.stlNonManifoldEdges,
                                    rep.stlShellCount
                                ));
                            } else if !rep.interferencePairs.is_empty() {
                                self.pushConsoleLine(format!(
                                    "Command: [Interference] {} pair(s), overlap={:.6} m³",
                                    rep.interferencePairs.len(),
                                    rep.overlapVolumeM3
                                ));
                            } else if !rep.bodies.is_empty() {
                                let names = rep
                                    .bodies
                                    .iter()
                                    .map(|b| b.name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                self.appendEngineLog(
                                    "SMLib",
                                    &format!("B-Rep cache synced ({chainHash}) [{names}]."),
                                );
                            } else {
                                self.appendEngineLog("SMLib", &format!("B-Rep cache synced ({chainHash})."));
                            }
                        } else {
                            self.appendEngineLog("SMLib", &format!("B-Rep cache synced ({chainHash})."));
                        }
                    }
                    self.pumpNextReplayOp();
                }
                NetEvent::CadLiveUpdated { opCode, phase, chunk, chainHash, cadMeta } => {
                    self.liveDragInFlight = false;
                    if phase == LivePhaseSpec::Update {
                        if let Some(chunkData) = chunk {
                            self.cadBboxMin = chunkData.bboxMin;
                            self.cadBboxMax = chunkData.bboxMax;
                            self.historyCadHidden = false;
                            if let Ok(mut shared) = self.gpuShared.lock() {
                                shared.clearScene = false;
                                shared.pendingUploads.clear();
                                shared.removeBodyIds.clear();
                                shared.pendingUploads.push(PendingBodyUpload {
                                    bodyId: 1,
                                    faceIdOffset: 0,
                                    chunk: chunkData,
                                    replaceAll: true,
                                });
                            }
                        }
                        if let Some(ref meta) = cadMeta {
                            self.ingestCadMeta(meta, false);
                        }
                        if let Some((cop, cparams, csum)) = self.pendingLiveCommit.take() {
                            self.dispatchLiveCommitNow(cop, cparams, csum);
                        } else if let Some((nop, nparams)) = self.pendingLiveOp.take() {
                            self.liveDragInFlight = true;
                            self.net.send(NetCmd::CadLiveOp {
                                phase: LivePhaseSpec::Update,
                                opCode: nop,
                                params: nparams,
                                cacheDir: self.activeCacheDir(),
                            });
                        }
                    } else if phase == LivePhaseSpec::Commit {
                        self.liveTxnActive = false;
                        self.pendingLiveOp = None;
                        self.pendingLiveCommit = None;
                        self.lastLiveSentBytes.clear();
                        self.cadTool.gizmo.liveBaseCaptured = false;
                        self.cadTool.gizmo.liveBaseIsEdge = false;
                        self.cadTool.gizmo.kernelFrameValid = false;
                        self.cadTool.gizmo.maxClampedVal = None;
                        self.cadTool.selectedEdgeIndices.clear();
                        self.cadTool.pullOpts.kind = crate::cadToolState::PullKind::OffsetSolid;
                        self.cadTool.pullOpts.distanceM = 0.0;
                        self.cadTool.moveOpts.scaleFactor = 1.0;
                        self.cadTool.moveOpts.distanceM = 0.0;
                        self.cadTool.moveOpts.angleDeg = 0.0;
                        self.cadTool.gizmo.ctrlCopyActive = false;
                        self.cadTool.gizmo.dragHasStartParam = false;
                        let opName = format!("{}.cadm", opCode.asStr());
                        self.reconcileGeometryStateByHash(
                            None,
                            chainHash.as_deref(),
                            &opName,
                            false,
                            true,
                        );
                        if let Some(ref ch) = chainHash {
                            self.chainHash = Some(ch.clone());
                        }
                        if let Some(chunkData) = chunk {
                            let srcPath = self.sourceCadPath.clone();
                            let srcHash = self.sourceHash.clone();
                            self.loadCadmChunk(
                                opName,
                                chunkData,
                                srcPath,
                                srcHash,
                                chainHash,
                                false,
                                false,
                                false,
                                None,
                            );
                        }
                        if let Some(ref meta) = cadMeta {
                            self.ingestCadMeta(meta, true);
                            self.syncBodiesFromCadMeta(meta);
                        }
                        NamedPatchManager::rematchAfterReload(&mut self.namedGroups, &self.topology);
                        self.syncMeshPatchesFromCad();
                        self.syncPaletteToGpu();
                        self.refreshValidationAndBadges();
                        if self.selectedFace != 0 {
                            self.queryKernelHandleFrame(false, None);
                        }
                        if self.settings.autoSaveSession && self.activeCaseDir.is_some() {
                            let _ = self.saveCaseProject();
                        }
                    } else {
                        self.liveTxnActive = false;
                        self.pendingLiveOp = None;
                        self.pendingLiveCommit = None;
                        self.lastLiveSentBytes.clear();
                        self.cadTool.gizmo.liveBaseCaptured = false;
                        self.cadTool.gizmo.liveBaseIsEdge = false;
                        self.cadTool.gizmo.kernelFrameValid = false;
                        self.cadTool.gizmo.maxClampedVal = None;
                        if let Some(chunkData) = chunk {
                            let srcPath = self.sourceCadPath.clone();
                            let srcHash = self.sourceHash.clone();
                            self.bodies.clear();
                            self.patches.clear();
                            self.topology.clear();
                            self.nextBodyId = 1;
                            self.loadCadmChunk(
                                "LiveAbort.cadm".into(),
                                chunkData,
                                srcPath,
                                srcHash,
                                chainHash,
                                false,
                                false,
                                true,
                                None,
                            );
                        }
                        if let Some(ref meta) = cadMeta {
                            self.ingestCadMeta(meta, false);
                            self.syncBodiesFromCadMeta(meta);
                        }
                        NamedPatchManager::rematchAfterReload(&mut self.namedGroups, &self.topology);
                        self.syncPaletteToGpu();
                        self.refreshValidationAndBadges();
                    }
                }
                NetEvent::CadLiveError { opCode, phase, message } => {
                    self.liveDragInFlight = false;
                    if message == "superseded" {
                        continue;
                    }
                    if phase == LivePhaseSpec::Commit {
                        self.liveTxnActive = false;
                        self.pendingLiveOp = None;
                        self.pendingLiveCommit = None;
                        self.lastLiveSentBytes.clear();
                        self.cadTool.gizmo.liveBaseCaptured = false;
                        self.cadTool.gizmo.liveBaseIsEdge = false;
                        self.cadTool.gizmo.kernelFrameValid = false;
                        self.cadTool.gizmo.maxClampedVal = None;
                        self.cadTool.selectedEdgeIndices.clear();
                        self.cadTool.pullOpts.distanceM = 0.0;
                        self.cadTool.moveOpts.distanceM = 0.0;
                        self.cadTool.moveOpts.angleDeg = 0.0;
                        if self.history.last().is_some_and(|h| h.chainHash.is_empty() && h.opKind == opCode.asStr()) {
                            self.history.pop();
                            self.rollbackIndex = self.history.len();
                        }
                        self.pushConsoleLine(format!("Command: Live commit '{}' clamped/reverted: {message}", opCode.asStr()));
                        self.applyActiveHistoryState(false);
                    } else {
                        self.pushConsoleLine(format!("Command: Live '{}' ({}) warning: {message}", opCode.asStr(), phase.asStr()));
                        if let Some((cop, cparams, csum)) = self.pendingLiveCommit.take() {
                            self.dispatchLiveCommitNow(cop, cparams, csum);
                        } else if let Some((nop, nparams)) = self.pendingLiveOp.take() {
                            self.liveDragInFlight = true;
                            self.net.send(NetCmd::CadLiveOp {
                                phase: LivePhaseSpec::Update,
                                opCode: nop,
                                params: nparams,
                                cacheDir: self.activeCacheDir(),
                            });
                        }
                    }
                }
                NetEvent::MeshLoaded { chunk, stats } => {
                    self.meshLoadPending = false;
                    self.meshDiskOutdated = false;
                    if self.lastServerPolyMeshHash != 0 {
                        self.loadedGpuPolyMeshHash = Some(self.lastServerPolyMeshHash);
                    }
                    let elapsedMs = self.cadBusy.take().map_or(0, |(_, t0)| t0.elapsed().as_millis());
                    let maxCadFid = self
                        .patches
                        .iter()
                        .map(|p| p.faceId)
                        .max()
                        .unwrap_or(0);
                    let faceIdOffset = maxCadFid.saturating_add(16);
                    self.topology.removeBody(SKIN_BODY_ID);
                    self.topology.ingestCadmChunk(&chunk, SKIN_BODY_ID, faceIdOffset);
                    let skin = cadmToSkinBuffers(chunk, faceIdOffset, &stats.patches);
                    let nTris = skin.numTris();
                    let nEdges = skin.numEdges();
                    self.skinFaceIdOffset = faceIdOffset;
                    self.crinkleFaceId = faceIdOffset + skin.patchStats.len() as u32 + 2;
                    let tag = if stats.decomposed {
                        format!("{} ({}p · {}k cells)", stats.format, stats.processorCount, stats.numCells / 1000)
                    } else {
                        format!("{} ({}k cells)", stats.format, stats.numCells / 1000)
                    };
                    let caseName = self
                        .activeCaseDir
                        .as_deref()
                        .and_then(|d| Path::new(d).file_name().and_then(|s| s.to_str()))
                        .map(str::to_string)
                        .unwrap_or_else(|| format!("VTK Mesh [{tag}]"));
                    self.applyLoadedSkinPatches(
                        &skin.patchStats,
                        &stats.patchDetails,
                        caseName,
                        stats.numCells,
                        stats.numFaces,
                        0,
                        stats.numPoints,
                        stats.decomposed,
                        stats.processorCount.max(0) as usize,
                    );
                    self.meshBboxMin = skin.bboxMin;
                    self.meshBboxMax = skin.bboxMax;
                    self.hasMeshBbox = true;
                    let kind = self.detectLoadedMeshKind(stats.numCells);
                    self.applyLoadedMeshKindVisuals(kind);
                    let (fitMin, fitMax) = self.activeFitBbox();
                    self.camera.fitBbox(fitMin, fitMax);
                    self.section.offset = 0.5 * (fitMin[2] + fitMax[2]);
                    self.engineMeshLoaded = true;
                    if let Ok(mut shared) = self.gpuShared.lock() {
                        shared.pendingSkinUpload = Some(skin);
                        shared.clearSliceOverlay = true;
                    }
                    self.syncPaletteToGpu();
                    self.refreshValidationAndBadges();
                    self.pushEngineActivity(
                        "VTK",
                        EngineLogSeverity::Info,
                        format!(
                            "Loaded {tag}, {} patches, {nTris} tris, {nEdges} N-gon edges in {elapsedMs} ms",
                            stats.patches.len()
                        ),
                    );
                }
                NetEvent::MeshSliceLoaded { chunk, crinkle, sliceGen, skippedStale } => {
                    if sliceGen != self.activeSliceGen {
                        continue;
                    }
                    self.sliceBusyStarted = None;
                    if skippedStale {
                        continue;
                    }
                    if self.section.enabled && crinkle == self.crinkleMode {
                        if let Some(ch) = chunk
                            && ch.numTris() > 0
                        {
                            let fid = if self.crinkleFaceId > 0 { self.crinkleFaceId } else { 900_500 };
                            let tag = if crinkle { "crinkle" } else { "planar_slice" };
                            let buf = cadmToSkinBuffers(ch, fid.saturating_sub(1), &[tag.into()]);
                            if let Ok(mut shared) = self.gpuShared.lock() {
                                shared.pendingSliceOverlayUpload = Some(buf);
                            }
                            self.syncPaletteToGpu();
                        } else if let Ok(mut shared) = self.gpuShared.lock() {
                            shared.clearSliceOverlay = true;
                        }
                    }
                }
                NetEvent::MeshQualityLoaded { chunk, stats } => {
                    self.cadBusy = None;
                    let fid = if self.skinFaceIdOffset > 0 { self.skinFaceIdOffset } else { 900_016 };
                    let buf = cadmToSkinBuffers(chunk, fid, &[format!("quality_{}", stats.metric)]);
                    if let Ok(mut shared) = self.gpuShared.lock() {
                        shared.pendingSkinUpload = Some(buf);
                    }
                    self.pushEngineActivity(
                        "VTK",
                        EngineLogSeverity::Info,
                        format!(
                            "Quality {}: min={:.3} avg={:.3} max={:.3} bad={}/{}",
                            stats.metric, stats.min, stats.avg, stats.max, stats.badCells, stats.totalCells
                        ),
                    );
                }
                NetEvent::CadError(msg) => {
                    self.cadBusy = None;
                    self.liveDragInFlight = false;
                    self.liveTxnActive = false;
                    self.pendingReplayQueue.clear();
                    self.activeReplayTargetOpId = None;
                    if self.history.last().is_some_and(|op| !op.isGroup && op.chainHash.is_empty()) {
                        let popped = self.history.pop();
                        if popped.as_ref().is_some_and(|op| op.opKind == "SketchAddCurve") {
                            self.cadTool.sketchSession.popLastEntity();
                        }
                        self.rollbackIndex = self.rollbackIndex.min(self.history.len());
                    }
                    self.pushEngineError(msg);
                }
                NetEvent::MeshLoadError(msg) => {
                    self.meshLoadPending = false;
                    self.cadBusy = None;
                    self.pushEngineError(msg);
                }
                NetEvent::Notice(msg) => {
                    self.pushConsoleLine(format!("Command: {msg}"));
                    self.log(msg);
                }
                NetEvent::DiscoveredSolvers {
                    solvers,
                    installs,
                    capabilities,
                } => {
                    self.schema.mergeDiscoveredSolvers(&solvers);
                    self.discoveredOfInstalls = installs;
                    self.ofCapabilities = capabilities;
                    self.ofInstallsProbed = true;
                    if !self.discoveredOfInstalls.is_empty()
                        && (self.physicsSetup.ofVersion.is_empty()
                            || !self
                                .discoveredOfInstalls
                                .iter()
                                .any(|i| i.id == self.physicsSetup.ofVersion))
                        && let Some(chosen) = self
                            .discoveredOfInstalls
                            .iter()
                            .find(|i| i.flavor == self.physicsSetup.ofFlavor)
                            .or_else(|| self.discoveredOfInstalls.first())
                    {
                        self.physicsSetup.ofVersion = chosen.id.clone();
                        self.physicsSetup.ofFlavor = chosen.flavor;
                    }
                    let verList = if self.discoveredOfInstalls.is_empty() {
                        "none".to_string()
                    } else {
                        self.discoveredOfInstalls
                            .iter()
                            .map(|i| i.id.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    self.pushConsoleLine(format!(
                        "Command: Discovered {} OpenFOAM solver binaries and WSL installs [{}].",
                        solvers.len(),
                        verList
                    ));
                }
                NetEvent::RemoteCaseCreated(res) => match res {
                    Ok((dir, files)) => {
                        let deferredCad = std::mem::take(&mut self.pendingImportCadPaths);
                        if !self.settings.connectionMode.isRemote() && Path::new(&dir).is_dir() {
                            let keptSetup = self.physicsSetup.clone();
                            let keptMesher = self.meshSetup.mesher;
                            self.openLocalCaseDir(PathBuf::from(&dir));
                            self.physicsSetup = keptSetup;
                            self.meshSetup.mesher = keptMesher;
                            self.syncSolverCfgFromPhysics();
                            let _ = self.saveCaseProject();
                            self.caseBrowser.forceRefresh();
                        } else {
                            let keptSetup = self.physicsSetup.clone();
                            let keptMesher = self.meshSetup.mesher;
                            self.resetWorkspace();
                            self.physicsSetup = keptSetup;
                            self.meshSetup.mesher = keptMesher;
                            self.syncSolverCfgFromPhysics();
                            self.activeCaseDir = Some(dir.clone());
                            self.projectName = Path::new(&dir)
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("remoteCase")
                                .to_string();
                            self.requestCaseSnapshot(&dir);
                            self.syncResidualWatcher(true);
                        }
                        if !deferredCad.is_empty() {
                            self.importCadPaths(deferredCad);
                        }
                        self.pushConsoleLine(format!(
                            "Command: Created OpenFOAM case '{dir}' ({} files written).",
                            files.len()
                        ));
                    }
                    Err(e) => {
                        self.newCaseWizard.errorMsg = Some(e.clone());
                        self.newCaseWizard.open = true;
                        self.pushConsoleLine(format!("Command: Remote case creation failed: {e}"));
                    }
                },
                NetEvent::RemoteCaseListed(res) => match res {
                    Ok((rootDir, cases)) => {
                        if !rootDir.is_empty() {
                            self.remoteSyncDialog.serverWorkspace = rootDir;
                        }
                        self.remoteSyncDialog.serverCases = cases;
                        self.remoteSyncDialog.serverCasesLoaded = true;
                    }
                    Err(e) => {
                        self.remoteSyncDialog.errorMsg = Some(e);
                        self.remoteSyncDialog.serverCasesLoaded = true;
                    }
                },
                NetEvent::RemoteTutorialsLoaded(tuts) => {
                    self.newCaseWizard.tutorials = tuts;
                    self.newCaseWizard.tutorialsLoaded = true;
                }
                NetEvent::CaseSnapshotLoaded(res) => match res {
                    Ok((caseDir, snap)) => {
                        if self.activeCaseDir.as_deref() == Some(caseDir.as_str()) {
                            self.applyCaseSnapshot(&caseDir, snap);
                            self.net.send(NetCmd::CaseValidate { caseDir: caseDir.clone() });
                            self.net.send(NetCmd::CaseMonitors { caseDir });
                        }
                    }
                    Err(e) => {
                        self.pushEngineActivity(
                            "Engine",
                            EngineLogSeverity::Warn,
                            format!("CaseSnapshot: {e}"),
                        );
                    }
                },
                NetEvent::CasePatchDone(res) => match res {
                    Ok((dir, files)) => {
                        if self.activeCaseDir.as_deref() != Some(dir.as_str()) {
                            continue;
                        }
                        self.caseBrowser.forceRefresh();
                        self.appendEngineLog(
                            "Sync",
                            &format!(
                                "Patched {} OpenFOAM file(s) ({}).",
                                files.len(),
                                files.join(", ")
                            ),
                        );
                        if let Some(cmd) = self.pendingSolverJobAfterPatch.take() {
                            self.net.send(NetCmd::RunJob {
                                command: cmd,
                                caseDir: self.activeCaseDir.clone(),
                                distro: (!self.settings.wslDistro.trim().is_empty())
                                    .then(|| self.settings.wslDistro.clone()),
                            });
                        }
                    }
                    Err(e) => {
                        self.pendingSolverJobAfterPatch = None;
                        self.pushEngineError(format!("[CasePatch] {e}"));
                    }
                },
                NetEvent::CaseMesherDone(res) => match res {
                    Ok((dir, files)) => {
                        if self.activeCaseDir.as_deref() != Some(dir.as_str()) {
                            continue;
                        }
                        self.caseBrowser.forceRefresh();
                        self.appendEngineLog(
                            "Sync",
                            &format!("Engine wrote mesher dicts ({}).", files.join(", ")),
                        );
                        if let Some((label, cmd, jobKind)) = self.pendingMeshJobAfterDicts.take() {
                            self.activeJobKind = jobKind;
                            self.runOpenfoamUtility(&label, cmd);
                        }
                    }
                    Err(e) => {
                        self.pendingMeshJobAfterDicts = None;
                        self.pushEngineError(format!("[CaseMesher] {e}"));
                        self.reportMeshPrepError(e);
                    }
                },
                NetEvent::MeshingStlExported(res) => {
                    self.cadBusy = None;
                    match res {
                        Ok((note, _sigHex, _metaPath)) => {
                            self.pushConsoleLine(format!("Command: {note}"));
                            if let Some((caseDir, spec)) = self.pendingMesherSpecAfterStl.take() {
                                self.net.send(NetCmd::CaseMesher { caseDir, spec });
                            }
                        }
                        Err(e) => {
                            self.pendingMesherSpecAfterStl = None;
                            self.pendingMeshJobAfterDicts = None;
                            self.pushEngineError(format!("[SMLib STL Export] {e}"));
                        }
                    }
                }
                NetEvent::ActiveProcessesLoaded(res) => match res {
                    Ok((procs, hostRam, wslRam, wslCpu)) => {
                        self.activeProcesses = procs;
                        self.totalHostRamMb = hostRam;
                        self.totalWslRamMb = wslRam;
                        self.totalWslCpuPct = wslCpu;
                    }
                    Err(_) => {}
                },
                NetEvent::ProcessGroupKilled(res) => match res {
                    Ok(_) => {
                        self.pushConsoleLine("Command: Terminated process group in WSL2.".into());
                        self.lastProcessPollAt = None;
                    }
                    Err(e) => {
                        self.pushEngineError(format!("[KillProcessGroup] {e}"));
                    }
                },
                NetEvent::RemoteArchiveUploaded(res) => {
                    self.remoteSyncDialog.busy = false;
                    match res {
                        Ok((dir, count)) => {
                            self.remoteSyncDialog.open = false;
                            self.resetWorkspace();
                            self.activeCaseDir = Some(dir.clone());
                            self.projectName = Path::new(&dir)
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("remoteCase")
                                .to_string();
                            self.requestCaseSnapshot(&dir);
                            self.net.send(NetCmd::RemoteCaseTree { caseDir: dir.clone() });
                            let wslDir = winToWslPath(Path::new(&dir));
                            self.net.send(NetCmd::PtyCommand(format!("cd \"{wslDir}\"")));
                            self.pushConsoleLine(format!(
                                "Command: Uploaded case to remote '{dir}' ({count} files unpacked)."
                            ));
                        }
                        Err(e) => {
                            self.remoteSyncDialog.errorMsg = Some(e.clone());
                            self.remoteSyncDialog.statusMsg.clear();
                            self.pushConsoleLine(format!("Command: Remote upload failed: {e}"));
                        }
                    }
                }
                NetEvent::RemoteArchiveExported(res) => match res {
                    Ok((dest, bytes)) => {
                        self.pushConsoleLine(format!(
                            "Command: Downloaded remote case archive '{}' ({bytes} B zstd).",
                            dest.display()
                        ));
                    }
                    Err(e) => {
                        self.pushConsoleLine(format!("Command: Remote archive export failed: {e}"));
                    }
                },
                NetEvent::RemoteCaseTreeLoaded(res) => match res {
                    Ok((dir, entries)) => {
                        self.caseBrowser.applyRemoteTree(&dir, &entries);
                    }
                    Err(e) => {
                        self.pushEngineError(format!("[RemoteCaseTree] {e}"));
                    }
                },
                NetEvent::RemoteFileLoaded(res) => match res {
                    Ok((dir, rel, content)) => {
                        self.caseBrowser.applyRemoteFileContent(&dir, &rel, &content);
                    }
                    Err(e) => {
                        self.pushEngineError(format!("[RemoteReadFile] {e}"));
                    }
                },
                NetEvent::RemoteFileSaved(res) => match res {
                    Ok((dir, rel, bytes)) => {
                        self.caseBrowser.markRemoteFileSaved(&dir, &rel, bytes);
                        if self.activeCaseDir.as_deref() == Some(dir.as_str())
                            && (rel.starts_with("system/") || rel.starts_with("constant/") || rel.starts_with("0/"))
                        {
                            self.requestCaseSnapshot(&dir);
                        }
                        self.pushConsoleLine(format!(
                            "Command: Saved '{rel}' ({bytes} B · LF)."
                        ));
                    }
                    Err(e) => {
                        self.pushEngineError(format!("[CaseWriteFile] {e}"));
                    }
                },
                NetEvent::WslDistrosLoaded(distros) => {
                    self.discoveredWslDistros = distros;
                }
                NetEvent::CaseValidated(res) => {
                    if let Ok((dir, issues)) = res
                        && self.activeCaseDir.as_deref() == Some(dir.as_str())
                    {
                        self.engineValidationIssues = issues;
                        self.refreshValidationAndBadges();
                    }
                }
                NetEvent::CaseMonitorsLoaded(res) => {
                    if let Ok((dir, monitors)) = res
                        && self.activeCaseDir.as_deref() == Some(dir.as_str())
                    {
                        self.caseMonitors = monitors;
                    }
                }
                NetEvent::CaseFileOpDone(res) => match res {
                    Ok((dir, opKind)) => {
                        if self.activeCaseDir.as_deref() == Some(dir.as_str()) {
                            self.net.send(NetCmd::RemoteCaseTree { caseDir: dir });
                        }
                        self.pushConsoleLine(format!("Command: Case file op '{opKind}' completed via Engine."));
                    }
                    Err(e) => {
                        self.pushEngineError(format!("[CaseFileOp] {e}"));
                    }
                },
                NetEvent::CheckMeshReported {
                    ok,
                    failedChecks,
                    maxNonOrtho,
                    maxSkewness,
                    maxAspectRatio,
                } => {
                    if let Some(ref mut mo) = self.meshObject {
                        mo.checkOk = Some(ok);
                        mo.checkSummary = Some(if ok {
                            format!("OK \u{00B7} NO {:.1}\u{00B0} \u{00B7} Sk {:.2}", maxNonOrtho, maxSkewness)
                        } else {
                            format!("Warn ({failedChecks}) \u{00B7} NO {:.1}\u{00B0} \u{00B7} Sk {:.2}", maxNonOrtho, maxSkewness)
                        });
                    }
                    self.pushConsoleLine(format!(
                        "Command: [checkMesh] {} (failed={failedChecks}, maxNonOrtho={:.2}\u{00B0}, maxSkew={:.3}, maxAR={:.2})",
                        if ok { "Mesh OK" } else { "Check failed" },
                        maxNonOrtho,
                        maxSkewness,
                        maxAspectRatio
                    ));
                }
            }
        }

        let cur = buildEndpointConfig(&self.settings);
        if cur != self.lastEndpoints {
            self.servers.cadServerUrl = cur.engineUrl.clone();
            self.servers.computeServerUrl = cur.computeUrl.clone();
            self.discoveredSolversRequested = false;
            self.watchedResidualCase.clear();
            self.lastEndpoints = cur.clone();
            self.net.reconfigure(cur);
        }
        let engCfg = (self.settings.engineThreads, self.settings.idleUnloadMin);
        if engCfg != self.lastEngineCfg {
            self.lastEngineCfg = engCfg;
            let effThreads = self.resolveEngineThreads();
            self.net.send(NetCmd::SetEngineConfig {
                threads: Some(effThreads),
                idleUnloadMin: Some(self.settings.idleUnloadMin),
            });
        }
    }

    pub(super) fn resolveEngineThreads(&self) -> usize {
        if self.settings.engineThreads > 0 {
            return self.settings.engineThreads;
        }
        self.physicsSetup.nProcs.max(1)
    }

    pub(super) fn syncEngineThreadsFromCase(&mut self) {
        let t = self.resolveEngineThreads();
        self.net.send(NetCmd::SetEngineConfig {
            threads: Some(t),
            idleUnloadMin: Some(self.settings.idleUnloadMin),
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn applyLoadedSkinPatches(
        &mut self,
        patchStats: &[SkinPatchStats],
        patchDetails: &[freeFOAMProtocol::MeshPatchStats],
        caseName: String,
        nCells: u64,
        nFaces: u64,
        nInternalFaces: u64,
        nPoints: u64,
        decomposed: bool,
        processorCount: usize,
    ) {
        self.skinPatches.clear();
        self.associativity.clear();
        let prevPatches = self
            .meshObject
            .as_ref()
            .map(|m| m.patches.clone())
            .unwrap_or_default();
        let prevInternal = self
            .meshObject
            .as_ref()
            .map(|m| m.nInternalFaces)
            .unwrap_or(0);

        let cadNamed: Vec<(u32, String)> = self
            .patches
            .iter()
            .map(|p| (p.faceId, p.name.to_ascii_lowercase()))
            .collect();

        let mut meshPatches = Vec::with_capacity(patchStats.len());
        for (idx, ps) in patchStats.iter().enumerate() {
            let low = ps.name.to_ascii_lowercase();
            let detail = patchDetails
                .iter()
                .find(|d| d.name.eq_ignore_ascii_case(&ps.name))
                .or_else(|| patchDetails.get(idx));
            let prevMp = prevPatches
                .iter()
                .find(|p| p.name.eq_ignore_ascii_case(&ps.name));

            let (roleId, color, visible, suppressed, fieldBcs) = if let Some(pm) = prevMp {
                (
                    pm.roleId.clone(),
                    pm.color,
                    pm.visible,
                    pm.suppressed,
                    pm.fieldBcs.clone(),
                )
            } else if let Some(cadG) = self
                .namedGroups
                .iter()
                .find(|g| g.name.eq_ignore_ascii_case(&ps.name))
            {
                (
                    cadG.roleId.clone(),
                    cadG.color,
                    true,
                    false,
                    cadG.fieldBcs.clone(),
                )
            } else {
                let rid = freeFOAMProtocol::inferRoleFromDiskBcs(&ps.patchType, &BTreeMap::new(), "p");
                let isDefWall = ps.name.eq_ignore_ascii_case("wall") || ps.name.eq_ignore_ascii_case("defaultFaces");
                let col = if isDefWall { freeFOAMProtocol::DEFAULT_WALL_RGBA } else { [0, 0, 0, 255] };
                (rid, col, true, false, BTreeMap::new())
            };

            let role = Self::roleIdToPatchRole(&roleId);
            if let Some((cadFid, _)) = cadNamed.iter().find(|(_, cn)| *cn == low) {
                self.associativity
                    .bindFace(ps.faceId, *cadFid);
            }

            let topoArea = self.topology.faceAreas.get(&ps.faceId).copied().unwrap_or(0.0);
            let resolvedArea = detail
                .map(|d| d.areaM2)
                .filter(|&a| a > 0.0)
                .or_else(|| (ps.areaM2 > 0.0).then_some(ps.areaM2))
                .or_else(|| (topoArea > 0.0).then_some(topoArea));
            let nMeshFaces = detail
                .map(|d| d.nFaces)
                .filter(|&n| n > 0)
                .unwrap_or(ps.polyFaces as u64);
            let patchType = detail
                .map(|d| d.patchType.clone())
                .filter(|t| !t.is_empty())
                .or_else(|| prevMp.map(|p| p.patchType.clone()).filter(|t| !t.is_empty()))
                .unwrap_or_else(|| ps.patchType.clone());

            let mut bc = PatchBc::default();
            if role == PatchRole::Inlet {
                bc.speed = self.solverCfg.inletVelocity;
            }
            self.skinPatches.push(PatchInfo {
                faceId: ps.faceId,
                bodyId: SKIN_BODY_ID,
                name: ps.name.clone(),
                role,
                color,
                visible,
                suppressed,
                isNamedPatch: true,
                triCount: ps.triCount,
                areaM2: resolvedArea.unwrap_or(0.0),
                bc,
            });
            meshPatches.push(MeshPatchRecord {
                id: (idx + 1) as u32,
                faceId: Some(ps.faceId),
                name: ps.name.clone(),
                patchType,
                roleId,
                nMeshFaces,
                areaM2: resolvedArea,
                color,
                visible,
                suppressed,
                fieldBcs,
            });
        }

        let mut dedupSlots: Vec<(bool, [u8; 4])> = meshPatches
            .iter()
            .map(|mp| {
                let isDefWall = mp.name.eq_ignore_ascii_case("wall")
                    || mp.name.eq_ignore_ascii_case("defaultFaces");
                (isDefWall, mp.color)
            })
            .collect();
        freeFOAMProtocol::deduplicatePatchColors(&mut dedupSlots);
        for (i, (_, col)) in dedupSlots.into_iter().enumerate() {
            meshPatches[i].color = col;
            if let Some(sp) = self.skinPatches.get_mut(i) {
                sp.color = col;
            }
        }

        self.meshObject = Some(MeshObjectState {
            name: caseName,
            nCells,
            nFaces,
            nInternalFaces: if nInternalFaces > 0 {
                nInternalFaces
            } else {
                prevInternal
            },
            nPoints,
            hasPolymesh: true,
            skinLoaded: true,
            visible: true,
            decomposed,
            processorCount,
            loadedKind: self.loadedMeshKind,
            checkSummary: None,
            checkOk: None,
            patches: meshPatches,
        });
        self.selectedMeshPatch = None;
    }


    pub(super) fn recomputeSectionSlice(&mut self) {
        let active = self.activeSectionPlanes();
        if !self.engineMeshLoaded || active.is_empty() {
            self.sliceBusyStarted = None;
            if let Ok(mut shared) = self.gpuShared.lock() {
                shared.clearSliceOverlay = true;
            }
            return;
        }
        let mut planes = Vec::with_capacity(active.len());
        for p in active {
            let nv = glam::Vec3::from(p.normal).normalize_or_zero();
            if nv.length_squared() < 1e-6 {
                continue;
            }
            let n = [nv.x as f64, nv.y as f64, nv.z as f64];
            let off = p.offset as f64;
            planes.push(freeFOAMProtocol::SectionPlaneRpcSpec {
                origin: [n[0] * off, n[1] * off, n[2] * off],
                normal: n,
                flip: p.flip,
            });
        }
        if planes.is_empty() {
            self.sliceBusyStarted = None;
            if let Ok(mut shared) = self.gpuShared.lock() {
                shared.clearSliceOverlay = true;
            }
            return;
        }
        self.activeSliceGen = self.activeSliceGen.wrapping_add(1).max(1);
        self.sliceBusyStarted = Some(Instant::now());
        if let Ok(mut shared) = self.gpuShared.lock() {
            shared.clearSliceOverlay = true;
        }
        self.net.send(NetCmd::MeshSectionSlice {
            planes,
            sliceGen: self.activeSliceGen,
            crinkle: self.crinkleMode,
        });
    }

    pub(super) fn applyLoadedMeshKindVisuals(&mut self, kind: LoadedMeshKind) {
        self.loadedMeshKind = kind;
        if let Some(ref mut mo) = self.meshObject {
            mo.loadedKind = kind;
        }
        match kind {
            LoadedMeshKind::BlockMesh => {
                self.showCad = !self.bodies.is_empty();
                self.showSkinMesh = true;
                self.skinWireframeOnly = !self.bodies.is_empty();
                self.showCadEdgesOverMesh = false;
            }
            LoadedMeshKind::SnappyHexMesh | LoadedMeshKind::CfMesh => {
                self.showCad = false;
                self.showSkinMesh = true;
                self.skinWireframeOnly = false;
                self.showCadEdgesOverMesh = !self.bodies.is_empty();
            }
            LoadedMeshKind::None => {
                self.showCad = false;
                self.showSkinMesh = true;
                self.skinWireframeOnly = false;
                self.showCadEdgesOverMesh = !self.bodies.is_empty();
            }
        }
    }

    pub(super) fn clearSkinMesh(&mut self) {
        self.loadedMeshKind = LoadedMeshKind::None;
        self.skinWireframeOnly = false;
        self.showCadEdgesOverMesh = false;
        self.hasMeshBbox = false;
        if self.engineMeshLoaded {
            self.engineMeshLoaded = false;
            self.net.send(NetCmd::MeshUnload);
        }
        self.associativity.clear();
        self.topology.removeBody(SKIN_BODY_ID);
        self.skinPatches.clear();
        if let Some(mo) = &mut self.meshObject {
            mo.skinLoaded = false;
            for mp in &mut mo.patches {
                mp.faceId = None;
            }
        }
        self.selectedMeshPatch = None;
        self.skinFaceIdOffset = 0;
        self.crinkleFaceId = 0;
        self.showCad = true;
        if let Ok(mut shared) = self.gpuShared.lock() {
            shared.clearSkinMesh = true;
        }
        self.syncPaletteToGpu();
        self.refreshValidationAndBadges();
        self.pushConsoleLine("Command: Cleared SkinMesh & volume topology.".into());
    }

}
