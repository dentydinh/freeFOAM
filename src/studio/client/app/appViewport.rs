use super::*;

impl FreeFoamApp {
    pub(super) fn triggerUndo(&mut self) -> bool {
        if self.liveTxnActive {
            self.abortLiveCadOp();
            return true;
        }
        if self.cadTool.activeTool == ActiveCadTool::Sketch2D
            && !self.cadTool.sketchSession.draftPts.is_empty()
        {
            if self.cadTool.sketchOpts.shape == crate::cadToolState::SketchShapeKind::Line
                && self.cadTool.sketchSession.draftPts.len() >= 2
            {
                self.cadTool.sketchSession.draftPts.pop();
                self.cadTool.liveDim.clear();
                let mut target = self.rollbackIndex.saturating_sub(1);
                while target > 0
                    && self
                        .history
                        .get(target)
                        .is_some_and(|op| op.isGroup)
                {
                    target = target.saturating_sub(1);
                }
                if self.rollbackIndex > 0 && !self.history.is_empty() {
                    self.rollbackHistoryTo(target);
                }
                return true;
            }
            self.cadTool.sketchSession.draftPts.pop();
            self.cadTool.liveDim.clear();
            return false;
        }
        if self.rollbackIndex > 0 && !self.history.is_empty() {
            let mut target = self.rollbackIndex.saturating_sub(1);
            while target > 0
                && self
                    .history
                    .get(target)
                    .is_some_and(|op| op.isGroup)
            {
                target = target.saturating_sub(1);
            }
            self.rollbackHistoryTo(target);
            return true;
        }
        false
    }

    pub(super) fn triggerRedo(&mut self) -> bool {
        if self.liveTxnActive {
            self.abortLiveCadOp();
        }
        if self.rollbackIndex < self.history.len() {
            let mut target = (self.rollbackIndex + 1).min(self.history.len());
            while target < self.history.len()
                && self
                    .history
                    .get(target.saturating_sub(1))
                    .is_some_and(|op| op.isGroup)
            {
                target = (target + 1).min(self.history.len());
            }
            self.rollbackHistoryTo(target);
            return true;
        }
        false
    }

    pub(super) fn formatStatusTelemetry(&self) -> String {
        if let Some(gid) = self.selectedGroup
            && let Some(g) = self.namedGroups.iter().find(|g| g.id == gid)
        {
            let roleLbl = self
                .schema
                .role(&g.roleId)
                .map(|r| r.label.as_str())
                .unwrap_or(&g.roleId);
            if let Some(sz) = self.topology.computeFacesSizing(&g.faceIds) {
                return format!(
                    "Group: {} ({}) · {}f · A = {:.4} m² · Box {:.4} × {:.4} × {:.4} m · Deq = {:.4} m",
                    g.name,
                    roleLbl,
                    g.faceIds.len(),
                    sz.areaM2,
                    sz.size.x,
                    sz.size.y,
                    sz.size.z,
                    sz.deqM
                );
            }
            let totalArea: f64 = self
                .patches
                .iter()
                .filter(|p| g.faceIds.contains(&p.faceId))
                .map(|p| p.areaM2)
                .sum();
            let deq = (4.0 * totalArea.max(0.0) / std::f64::consts::PI).sqrt();
            return format!(
                "Group: {} ({}) · {}f · A = {:.4} m² · Deq = {:.4} m",
                g.name,
                roleLbl,
                g.faceIds.len(),
                totalArea.max(0.0),
                deq
            );
        }
        if let Some(mpId) = self.selectedMeshPatch
            && let Some(mp) = self
                .meshObject
                .as_ref()
                .and_then(|m| m.patches.iter().find(|p| p.id == mpId))
        {
            let roleLbl = self
                .schema
                .role(&mp.roleId)
                .map(|r| r.label.as_str())
                .unwrap_or(&mp.roleId);
            return format!("Mesh Patch: {} ({}) · {} faces", mp.name, roleLbl, mp.nMeshFaces);
        }
        if self.selectedFaces.len() > 1 {
            let fids: Vec<u32> = self.selectedFaces.iter().copied().collect();
            if let Some(sz) = self.topology.computeFacesSizing(&fids) {
                return format!(
                    "Selected: {} faces · A = {:.4} m² · Box {:.4} × {:.4} × {:.4} m · Deq = {:.4} m",
                    fids.len(),
                    sz.areaM2,
                    sz.size.x,
                    sz.size.y,
                    sz.size.z,
                    sz.deqM
                );
            }
            let totalArea: f64 = self
                .patches
                .iter()
                .filter(|p| self.selectedFaces.contains(&p.faceId))
                .map(|p| p.areaM2)
                .sum();
            let deq = (4.0 * totalArea.max(0.0) / std::f64::consts::PI).sqrt();
            return format!(
                "Selected: {} faces · A = {:.4} m² · Deq = {:.4} m",
                fids.len(),
                totalArea.max(0.0),
                deq
            );
        }
        if let Some(p) = self.patches.iter().find(|p| p.faceId == self.selectedFace) {
            if let Some(sz) = self.topology.computeFacesSizing(&[p.faceId]) {
                return format!(
                    "#{} {} ({}) · A = {:.4} m² · Box {:.4} × {:.4} × {:.4} m · Deq = {:.4} m",
                    p.faceId,
                    p.name,
                    p.role.label(),
                    sz.areaM2,
                    sz.size.x,
                    sz.size.y,
                    sz.size.z,
                    sz.deqM
                );
            }
            let area = p.areaM2.max(0.0);
            let deq = (4.0 * area / std::f64::consts::PI).sqrt();
            return format!(
                "#{} {} ({}) · A = {:.4} m² · Deq = {:.4} m",
                p.faceId,
                p.name,
                p.role.label(),
                area,
                deq
            );
        }
        let proj = if self.camera.orthographic { "Ortho" } else { "Persp" };
        let dist = self.camera.distance as f64;
        let viewSpan = self.camera.viewHeightAtTarget() as f64;
        if let Some(c) = self.lastCursorWorld {
            format!(
                "{proj} · Dist: {dist:.3} m · View: {viewSpan:.3} m · Cursor: ({:.3}, {:.3}, {:.3}) m",
                c[0], c[1], c[2]
            )
        } else {
            let t = self.camera.target;
            format!(
                "{proj} · Dist: {dist:.3} m · View: {viewSpan:.3} m · Target: ({:.3}, {:.3}, {:.3}) m",
                t.x, t.y, t.z
            )
        }
    }
}

impl eframe::App for FreeFoamApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let mut sawPaste = false;
        for ev in &mut raw_input.events {
            if let egui::Event::Paste(existing) = ev {
                sawPaste = true;
                if let Some(clipText) = crate::ui::screenCapture::getClipboardText() {
                    let norm = clipText.replace("\r\n", "\n");
                    if !norm.is_empty() {
                        *existing = norm;
                    }
                }
            }
        }
        if !sawPaste {
            let wantsPaste = raw_input.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::V,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.ctrl && !modifiers.alt
                ) || matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Insert,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.shift && !modifiers.ctrl && !modifiers.alt
                )
            });
            if wantsPaste
                && let Some(clipText) = crate::ui::screenCapture::getClipboardText()
            {
                let norm = clipText.replace("\r\n", "\n");
                if !norm.is_empty() {
                    raw_input.events.push(egui::Event::Paste(norm));
                }
            }
        }
        let canCadTabSpace = !ctx.egui_wants_keyboard_input() && !self.dialogs.hasModal();
        let cadOwnsTab = canCadTabSpace
            && ((self.cadTool.activeTool == ActiveCadTool::Sketch2D
                && !self.cadTool.sketchSession.draftPts.is_empty())
                || (matches!(
                    self.cadTool.activeTool,
                    ActiveCadTool::Pull
                        | ActiveCadTool::Move
                        | ActiveCadTool::Revolve
                        | ActiveCadTool::ShellOffset
                ) && (self.selectedFace != 0
                    || !self.cadTool.selectedEdgeIndices.is_empty()
                    || !self.bodies.is_empty()
                    || self.cadTool.gizmo.dragging
                    || self.cadTool.liveDim.active)));
        let cadOwnsSpace = canCadTabSpace
            && ((self.cadTool.activeTool == ActiveCadTool::Sketch2D
                && !self.cadTool.sketchSession.draftPts.is_empty())
                || self.cadTool.gizmo.dragging
                || self.cadTool.liveDim.active);
        if cadOwnsTab || cadOwnsSpace {
            let mut strippedTab = false;
            let mut shiftTab = false;
            let mut strippedSpace = false;
            raw_input.events.retain(|ev| {
                if cadOwnsTab
                    && let egui::Event::Key {
                        key: egui::Key::Tab,
                        pressed: true,
                        modifiers,
                        ..
                    } = ev
                {
                    if !modifiers.ctrl && !modifiers.alt {
                        strippedTab = true;
                        shiftTab = modifiers.shift;
                        return false;
                    }
                }
                if cadOwnsSpace
                    && let egui::Event::Key {
                        key: egui::Key::Space,
                        pressed: true,
                        modifiers,
                        ..
                    } = ev
                {
                    if !modifiers.ctrl && !modifiers.alt {
                        strippedSpace = true;
                        return false;
                    }
                }
                true
            });
            if strippedTab {
                self.pendingCadTab = true;
                self.pendingCadShiftTab = shiftTab;
            }
            if strippedSpace {
                self.pendingCadSpace = true;
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.drainNetEvents();
        self.flushAutoSyncIfReady();

        let ctx = ui.ctx().clone();
        let dtSec = ctx.input(|i| i.stable_dt);
        if dtSec > 0.0 && dtSec.is_finite() {
            self.lastFrameMs = self.lastFrameMs * 0.85 + (dtSec * 1000.0) * 0.15;
        }
        if self.exitRequested {
            self.exitRequested = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        let activeThemeTab = self.activeDock.unwrap_or(WorkspaceTab::Geometry);
        let tokens = Tokens::forTab(self.settings.darkMode, activeThemeTab);
        let styleKey = (
            self.settings.darkMode,
            activeThemeTab,
            self.settings.uiZoom.to_bits(),
        );
        uiKit::setUiDensityK(&ctx, self.settings.uiDensityK);
        if self.appliedStyleKey != Some(styleKey) {
            ctx.set_zoom_factor(self.settings.uiZoom);
            tokens.applyToCtx(&ctx);
            crate::ui::i18n::setActiveLocale(&ctx, &self.settings.language);
            self.appliedStyleKey = Some(styleKey);
        }

        if let Some(started) = self.splashStartedAt {
            let elapsed = started.elapsed().as_secs_f32();
            let progress = (elapsed / 5.0_f32).clamp(0.0, 1.0);
            let statusText = if elapsed < 0.9 {
                "Initializing wgpu 30 GPU pipeline..."
            } else if !self.servers.cadConnected {
                "Starting freeFOAMEngine (NVIDIA SMLib v1.0.2 & VTK 9.4)..."
            } else if !self.servers.computeConnected {
                "Starting WSL2 OpenFOAM v2412 compute bridge..."
            } else if !self.ofInstallsProbed && elapsed < 4.3 {
                "Probing OpenFOAM solvers & WSL2 environment..."
            } else if elapsed < 4.7 {
                "Preparing 3D viewport & UI workspace..."
            } else {
                "Workspace ready — launching freeFOAM Studio"
            };
            let gpuName = if self.gpuDiag.activeName.is_empty() {
                "wgpu 30"
            } else {
                self.gpuDiag.activeName.as_str()
            };
            let splashInfo = uiKit::StartupSplashInfo {
                version: concat!("v", env!("CARGO_PKG_VERSION")),
                gpuName,
                cadReady: self.servers.cadConnected,
                computeReady: self.servers.computeConnected,
                progress,
                statusText,
            };
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    uiKit::startupSplashPanel(ui, tokens, &splashInfo);
                });
            if elapsed >= 5.0 {
                self.splashStartedAt = None;
                let monitorSize = ctx.input(|i| i.viewport().monitor_size);
                let (targetW, targetH) = if let Some(ms) = monitorSize {
                    (
                        1440.0_f32.min((ms.x - 40.0).max(960.0)),
                        900.0_f32.min((ms.y - 60.0).max(600.0)),
                    )
                } else {
                    (1440.0, 900.0)
                };
                ctx.send_viewport_cmd(egui::ViewportCommand::MaxInnerSize(egui::vec2(16384.0, 16384.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::Resizable(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(egui::vec2(960.0, 600.0)));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(targetW, targetH)));
                if let Some(ms) = monitorSize {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        ((ms.x - targetW) * 0.5).max(0.0),
                        ((ms.y - targetH) * 0.5).max(0.0),
                    )));
                }
            }
            ctx.request_repaint();
            return;
        }

        let mut paletteDirty = false;

        let (pickedOpt, boxPickedOpt) = self
            .gpuShared
            .lock()
            .ok()
            .map(|mut s| (s.pickResult.take(), s.boxPickResult.take()))
            .unwrap_or((None, None));

        if let Some(picked) = pickedOpt {
            let mut handledByCadTool = false;
            if picked != 0 {
                match self.cadTool.activeTool {
                    ActiveCadTool::SeedAndBound => {
                        handledByCadTool = true;
                        match self.cadTool.bucket {
                            SelectionBucket::Secondary => {
                                if !self.cadTool.secondaryFaces.remove(&picked) {
                                    self.cadTool.secondaryFaces.insert(picked);
                                }
                            }
                            SelectionBucket::Primary => {
                                self.cadTool.seedFace = Some(picked);
                                let allowed = self.allowedPickFaces();
                                let (filled, _) = self.topology.seedAndBoundFloodFill(
                                    picked,
                                    &self.cadTool.secondaryFaces,
                                    &allowed,
                                );
                                self.selectedFaces = filled;
                                self.selectedFace = picked;
                                self.selectedGroup = None;
                                self.syncInspectorTargetFromSelection();
                            }
                        }
                    }
                    ActiveCadTool::VolumeExtract => {
                        handledByCadTool = true;
                        let allowed = self.allowedPickFaces();
                        match self.cadTool.bucket {
                            SelectionBucket::Secondary => {
                                if !self.cadTool.volumeOpts.capFaces.remove(&picked) {
                                    self.cadTool.volumeOpts.capFaces.insert(picked);
                                }
                                if let Some(seedFid) = self.cadTool.volumeOpts.seedFace {
                                    let (filled, leak) = self.topology.seedAndBoundFloodFill(
                                        seedFid,
                                        &self.cadTool.volumeOpts.capFaces,
                                        &allowed,
                                    );
                                    self.cadTool.volumeOpts.leakDetected = leak;
                                    self.cadTool.volumeOpts.cavityFaceIds = filled.clone();
                                    self.selectedFaces = filled;
                                }
                            }
                            SelectionBucket::Primary => {
                                self.cadTool.volumeOpts.seedFace = Some(picked);
                                self.cadTool.volumeOpts.highlightCavityFaces = true;
                                let (filled, leak) = self.topology.seedAndBoundFloodFill(
                                    picked,
                                    &self.cadTool.volumeOpts.capFaces,
                                    &allowed,
                                );
                                self.cadTool.volumeOpts.leakDetected = leak;
                                self.cadTool.volumeOpts.cavityFaceIds = filled.clone();
                                self.selectedFaces = filled;
                                self.selectedFace = picked;
                            }
                        }
                    }
                    ActiveCadTool::SplitBody | ActiveCadTool::SplitFace => {
                        if self.cadTool.splitOpts.preset == SplitPlanePreset::PickedFace
                            && let (Some(&c), Some(&n)) = (
                                self.topology.faceCentroids.get(&picked),
                                self.topology.faceNormals.get(&picked),
                            )
                        {
                            self.cadTool.splitOpts.origin = [c[0] as f64, c[1] as f64, c[2] as f64];
                            self.cadTool.splitOpts.normal = [n[0] as f64, n[1] as f64, n[2] as f64];
                            self.cadTool.splitOpts.offsetM = 0.0;
                        }
                    }
                    _ => {}
                }
            }

            if !handledByCadTool && picked != 0 && self.selectMode == SelectMode::Face && self.pendingPickOp == 0 {
                let now = ctx.input(|i| i.time);
                if self.cadTool.lastClickFaceId == picked && (now - self.cadTool.lastClickTimeSec) < 0.42 {
                    self.cadTool.clickStreak = (self.cadTool.clickStreak + 1).min(3);
                } else {
                    self.cadTool.clickStreak = 1;
                    self.cadTool.lastClickFaceId = picked;
                }
                self.cadTool.lastClickTimeSec = now;
                if self.cadTool.clickStreak == 2 {
                    let allowed = self.allowedPickFaces();
                    self.selectedFaces = self.topology.powerSelectTangent(picked, self.angleSelectDeg, &allowed);
                    self.selectedFace = picked;
                    self.selectedGroup = None;
                    self.syncInspectorTargetFromSelection();
                    handledByCadTool = true;
                } else if self.cadTool.clickStreak >= 3 {
                    let allowed = self.allowedPickFaces();
                    self.selectedFaces = self.topology.selectBodyFaces(picked, &allowed);
                    self.selectedFace = picked;
                    self.selectedGroup = None;
                    self.syncInspectorTargetFromSelection();
                    handledByCadTool = true;
                }
            }

            if handledByCadTool {
            } else if self.selectMode == SelectMode::Body {
                if picked != 0 {
                    let targetBid = self
                        .patches
                        .iter()
                        .find(|p| p.faceId == picked)
                        .map(|p| p.bodyId);
                    match self.pendingPickOp {
                        2 => {
                            if let Some(bid) = targetBid {
                                let removeIds: BTreeSet<u32> = self
                                    .patches
                                    .iter()
                                    .filter(|p| p.bodyId == bid)
                                    .map(|p| p.faceId)
                                    .collect();
                                self.selectedFaces.retain(|id| !removeIds.contains(id));
                            } else {
                                self.selectedFaces.clear();
                            }
                        }
                        1 => {
                            for p in &self.patches {
                                if p.visible && !p.suppressed && targetBid.is_none_or(|bid| p.bodyId == bid) {
                                    self.selectedFaces.insert(p.faceId);
                                }
                            }
                        }
                        _ => {
                            self.selectedFaces.clear();
                            for p in &self.patches {
                                if p.visible && !p.suppressed && targetBid.is_none_or(|bid| p.bodyId == bid) {
                                    self.selectedFaces.insert(p.faceId);
                                }
                            }
                        }
                    }
                    self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
                    self.selectedGroup = None;
                    self.syncInspectorTargetFromSelection();
                    self.log(format!("[pick] Solid Body selected ({} faces)", self.selectedFaces.len()));
                } else if self.pendingPickOp == 0 {
                    self.clearSelectionSavingPrevious();
                }
            } else if self.selectMode == SelectMode::NamedPatch {
                if picked != 0 {
                    if let Some(gid) = NamedPatchManager::groupForFace(&self.namedGroups, picked) {
                        let groupFids: Vec<u32> = self
                            .namedGroups
                            .iter()
                            .find(|g| g.id == gid)
                            .map(|g| g.faceIds.clone())
                            .unwrap_or_default();
                        match self.pendingPickOp {
                            1 => {
                                for fid in &groupFids {
                                    self.selectedFaces.insert(*fid);
                                }
                                self.selectedFace = picked;
                                self.selectedGroup = Some(gid);
                            }
                            2 => {
                                if self.selectedFaces.contains(&picked) {
                                    for fid in &groupFids {
                                        self.selectedFaces.remove(fid);
                                    }
                                    if self.selectedGroup == Some(gid) {
                                        self.selectedGroup = None;
                                    }
                                    self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
                                } else {
                                    for fid in &groupFids {
                                        self.selectedFaces.insert(*fid);
                                    }
                                    self.selectedFace = picked;
                                    self.selectedGroup = Some(gid);
                                }
                            }
                            _ => {
                                self.selectGroup(gid);
                            }
                        }
                        self.syncInspectorTargetFromSelection();
                        self.log(format!(
                            "[pick] Named Patch #{} selected ({} faces)",
                            gid,
                            self.selectedFaces.len()
                        ));
                    } else {
                        match self.pendingPickOp {
                            1 => {
                                self.selectedFaces.insert(picked);
                                self.selectedFace = picked;
                            }
                            2 => {
                                if !self.selectedFaces.remove(&picked) {
                                    self.selectedFaces.insert(picked);
                                    self.selectedFace = picked;
                                } else {
                                    self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
                                }
                            }
                            _ => {
                                self.selectedFaces.clear();
                                self.selectedFaces.insert(picked);
                                self.selectedFace = picked;
                            }
                        }
                        self.selectedGroup = None;
                        self.syncInspectorTargetFromSelection();
                    }
                } else if self.pendingPickOp == 0 {
                    self.clearSelectionSavingPrevious();
                }
            } else if picked != 0 {
                let assocCadFid = if self.selectMode == SelectMode::Face {
                    self.associativity.cadFaceForMesh(picked)
                } else {
                    None
                };
                match self.pendingPickOp {
                    1 => {
                        self.selectedFaces.insert(picked);
                        if let Some(cf) = assocCadFid {
                            self.selectedFaces.insert(cf);
                        }
                        self.selectedFace = assocCadFid.unwrap_or(picked);
                    }
                    2 => {
                        if !self.selectedFaces.remove(&picked) {
                            self.selectedFaces.insert(picked);
                            if let Some(cf) = assocCadFid {
                                self.selectedFaces.insert(cf);
                            }
                            self.selectedFace = assocCadFid.unwrap_or(picked);
                        } else {
                            if let Some(cf) = assocCadFid {
                                self.selectedFaces.remove(&cf);
                            }
                            self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
                        }
                    }
                    _ => {
                        self.selectedFaces.clear();
                        self.selectedFaces.insert(picked);
                        if let Some(cf) = assocCadFid {
                            self.selectedFaces.insert(cf);
                        }
                        self.selectedFace = assocCadFid.unwrap_or(picked);
                    }
                }
                self.selectedGroup = None;
                self.selectedMeshPatch = None;
                self.syncInspectorTargetFromSelection();
                let name = self
                    .patches
                    .iter()
                    .chain(self.skinPatches.iter())
                    .find(|p| p.faceId == self.selectedFace)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "unnamed".into());
                self.log(format!(
                    "[pick] GPU R32Uint hit face #{} ('{name}') — {} selected",
                    self.selectedFace,
                    self.selectedFaces.len()
                ));
            } else if self.pendingPickOp == 0 {
                self.clearSelectionSavingPrevious();
            }
            if picked != 0
                && self.cadTool.hoveredEdgeIdx.is_none()
                && matches!(self.cadTool.activeTool, ActiveCadTool::Pull | ActiveCadTool::Move)
            {
                self.cadTool.selectedEdgeIndices.clear();
                let pickPt = self
                    .pendingFacePickPoint
                    .take()
                    .and_then(|(fid, pt)| (fid == picked).then_some(pt));
                self.queryKernelHandleFrame(false, pickPt);
            } else {
                self.pendingFacePickPoint = None;
            }
            paletteDirty = true;
        }

        if let Some(rawIds) = boxPickedOpt {
            let ids = self.expandFacesBySelectMode(&rawIds);
            match self.boxDragOp {
                1 => {
                    for id in ids {
                        self.selectedFaces.insert(id);
                    }
                }
                2 => {
                    for id in ids {
                        self.selectedFaces.remove(&id);
                    }
                }
                _ => {
                    self.selectedFaces.clear();
                    for id in ids {
                        self.selectedFaces.insert(id);
                    }
                }
            }
            self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
            self.selectedGroup = None;
            self.syncInspectorTargetFromSelection();
            self.log(format!(
                "[box-pick] GPU marquee selected {} face(s)",
                self.selectedFaces.len()
            ));
            paletteDirty = true;
        }

        self.dialogs.setModalOpen(DialogId::PreImport, self.preImport.is_some());
        self.dialogs.setPoppedOut(DialogId::WslConsole, self.wslConsole.poppedOut);

        if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
            if !self.showPtyBar {
                self.showPtyBar = true;
                self.wslConsole.expanded = true;
            } else {
                self.wslConsole.expanded = !self.wslConsole.expanded;
            }
        }
        if !ctx.egui_wants_keyboard_input() {
            let kbMods = ctx.input(|i| i.modifiers);
            let typingOrSketchDraft = self.cadTool.liveDim.active
                || (self.cadTool.activeTool == ActiveCadTool::Sketch2D
                    && !self.cadTool.sketchSession.draftPts.is_empty());
            if !typingOrSketchDraft {
                if ctx.input(|i| i.key_pressed(egui::Key::Num1)) {
                    self.selectMode = SelectMode::Face;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Num2)) {
                    self.selectMode = SelectMode::NamedPatch;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Num3)) {
                    self.selectMode = SelectMode::Body;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Num4)) {
                    self.selectMode = SelectMode::Edge;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Num5)) {
                    self.selectMode = SelectMode::Vertex;
                }
                if ctx.input(|i| i.key_pressed(egui::Key::Num6)) {
                    self.selectMode = SelectMode::MeshPatch;
                }
            }
            if !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::A)) && !self.selectedFaces.is_empty() {
                self.applyAngleSelect();
                paletteDirty = true;
            }
            if !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::U))
                && self.cadTool.activeTool != ActiveCadTool::Move
            {
                self.applySelectUnassigned();
                paletteDirty = true;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Plus) || i.key_pressed(egui::Key::Equals))
                && !self.selectedFaces.is_empty()
            {
                self.applyGrowSelection();
                paletteDirty = true;
            }
            if !typingOrSketchDraft && ctx.input(|i| i.key_pressed(egui::Key::Minus)) && !self.selectedFaces.is_empty() {
                self.applyShrinkSelection();
                paletteDirty = true;
            }
            if !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::F)) {
                self.fitSelectedOrAll(kbMods.shift);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::H)) {
                if kbMods.ctrl {
                    self.showAllFaces();
                } else if kbMods.shift {
                    self.isolateSelectedFaces();
                } else {
                    self.hideSelectedFaces();
                }
                paletteDirty = true;
            }
            if !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::T)) && !self.selectedFaces.is_empty() {
                self.toggleTranslucentSelected();
                paletteDirty = true;
            }
            let cadSingleKeyMode = !self.bodies.is_empty() && !self.hasSkinMesh() && !kbMods.shift;
            if !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::P)) && !cadSingleKeyMode {
                self.probeMode = !self.probeMode;
                if self.probeMode {
                    self.measureMode = false;
                    self.boxZoomMode = false;
                }
            }
            if !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::M)) && !cadSingleKeyMode {
                self.measureMode = !self.measureMode;
                self.measurePickA = None;
                if self.measureMode {
                    self.probeMode = false;
                    self.boxZoomMode = false;
                }
            }
            if !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::O)) {
                self.pushCameraHistory();
                self.camera.orthographic = !self.camera.orthographic;
            }
            if !self.pendingCadSpace && !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                if self.cadTool.activeTool == ActiveCadTool::Sketch2D {
                    self.handleToolAction(ToolAction::ViewOnCompass);
                } else {
                    self.lookAtSelectedFace();
                }
            }
            if kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                if let Some(snap) = self.cameraHistory.undo(self.camera.snapshot()) {
                    self.camera.applySnapshot(snap);
                }
            }
            if kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                if let Some(snap) = self.cameraHistory.redo() {
                    self.camera.applySnapshot(snap);
                }
            }
            if kbMods.alt && !kbMods.ctrl && ctx.input(|i| i.key_pressed(egui::Key::Z)) {
                if self.restorePreviousSelection() {
                    paletteDirty = true;
                }
            }
            if !self.cadTool.activeTool.isInteractive()
                && ctx.input(|i| i.key_pressed(egui::Key::Z))
                && !kbMods.ctrl
                && !kbMods.alt
            {
                self.boxZoomMode = !self.boxZoomMode;
                if self.boxZoomMode {
                    self.probeMode = false;
                    self.measureMode = false;
                }
            }
            if kbMods.ctrl && ctx.input(|i| i.key_pressed(egui::Key::I)) {
                self.applyInvertSelection();
                paletteDirty = true;
            }
            if kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::Q)) {
                self.openScreenCaptureDialog();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
                let os = &mut self.cadTool.osnap;
                let anyOn = os.grid
                    || os.endpoint
                    || os.midpoint
                    || os.center
                    || os.intersection
                    || os.tangent
                    || os.perpendicular;
                let next = !anyOn;
                os.grid = next;
                os.endpoint = next;
                os.midpoint = next;
                os.center = next;
                os.intersection = next;
                os.tangent = next;
                os.perpendicular = next;
                self.pushConsoleLine(format!(
                    "Command: <OSNAP {}>",
                    if next { "on" } else { "off" }
                ));
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F4)) {
                self.showCaseBrowser = !self.showCaseBrowser;
                self.pushConsoleLine(format!(
                    "Command: <Case Browser {}>",
                    if self.showCaseBrowser { "on" } else { "off" }
                ));
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F6)) {
                self.handleToolAction(ToolAction::ToggleSection);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F7)) {
                self.showGrid = !self.showGrid;
                self.pushConsoleLine(format!(
                    "Command: <Grid {}>",
                    if self.showGrid { "on" } else { "off" }
                ));
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F8)) {
                self.showOriginTriad = !self.showOriginTriad;
                self.pushConsoleLine(format!(
                    "Command: <Coordinate Origin {}>",
                    if self.showOriginTriad { "on" } else { "off" }
                ));
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F9)) {
                self.showBcBadges = !self.showBcBadges;
                self.pushConsoleLine(format!(
                    "Command: <Boundary Labels {}>",
                    if self.showBcBadges { "on" } else { "off" }
                ));
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F10)) {
                self.showGraphicsWin = !self.showGraphicsWin;
            }
            if !kbMods.ctrl && !kbMods.alt && ctx.input(|i| i.key_pressed(egui::Key::N)) && !self.selectedFaces.is_empty() {
                self.openQuickNamedPatch();
            }
            if !self.cadTool.activeTool.isInteractive() && ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                if !self.treeState.selectedGroups.is_empty() {
                    let gids: Vec<u32> = self.treeState.selectedGroups.iter().copied().collect();
                    self.deleteNamedGroupsClean(&gids);
                    paletteDirty = true;
                } else if !self.treeState.selectedBodies.is_empty() {
                    let bids: Vec<u32> = self.treeState.selectedBodies.iter().copied().collect();
                    for bid in bids {
                        self.removeBody(bid);
                    }
                    self.treeState.selectedBodies.clear();
                    self.treeState.bodyAnchor = None;
                    paletteDirty = true;
                }
            }
        }

        if !self.dialogs.hasModal()
            && !self.quickNamedPatch.open
            && !self.fileMenuOpen
            && (!self.showCaseBrowser || self.cadTool.activeTool.isInteractive() || self.liveTxnActive)
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.handleEscapeKey(&ctx, &mut paletteDirty);
        }

        if self.exitRequested {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let mut pendingTitlebarAction = None;
        let mut pendingTitlebarUndo = false;
        let mut pendingTitlebarRedo = false;
        let canUndo = (self.cadTool.activeTool == ActiveCadTool::Sketch2D
            && !self.cadTool.sketchSession.draftPts.is_empty())
            || (self.rollbackIndex > 0 && !self.history.is_empty());
        let canRedo = self.rollbackIndex < self.history.len();
        let hasCase = self.activeCaseDir.is_some();
        let caseName = self
            .activeCaseDir
            .as_deref()
            .and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if hasCase && !self.projectName.trim().is_empty() {
                    self.projectName.as_str()
                } else {
                    "No Case"
                }
            });
        let tbCtx = crate::ui::titlebar::TitlebarContext {
            caseName,
            solverLabel: self.solverCfg.solver.as_str(),
            hasCase,
            caseDirty: self.caseDirtyMask.any(),
            canUndo,
            canRedo,
            toolsOpen: self.toolPalette.open,
            caseBrowserOpen: self.showCaseBrowser,
            settingsOpen: self.showSettingsWin,
        };
        egui::Panel::top("ff_titlebar")
            .exact_size(TITLEBAR_H)
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let tbEv = showTitlebar(
                    ui,
                    tokens,
                    &tbCtx,
                    &mut self.fileMenuOpen,
                );
                if let Some(act) = tbEv.fileAction {
                    pendingTitlebarAction = Some(act);
                }
                if tbEv.triggerUndo {
                    pendingTitlebarUndo = true;
                }
                if tbEv.triggerRedo {
                    pendingTitlebarRedo = true;
                }
                if tbEv.toggleTools {
                    if self.toolPalette.open {
                        self.toolPalette.open = false;
                        self.activeDock = None;
                    } else {
                        self.toolPalette.open = true;
                        self.toolPalette.minimized = false;
                        self.activeDock = Some(self.toolPalette.activeTab.toWorkspaceTab());
                    }
                }
                if tbEv.toggleCaseBrowser {
                    self.showCaseBrowser = !self.showCaseBrowser;
                }
                if tbEv.toggleTheme {
                    self.settings.darkMode = !self.settings.darkMode;
                }
                if tbEv.toggleSettings {
                    self.showSettingsWin = !self.showSettingsWin;
                }
            });
        if let Some(act) = pendingTitlebarAction {
            self.handleToolAction(act);
        }
        if pendingTitlebarUndo && self.triggerUndo() {
            paletteDirty = true;
        }
        if pendingTitlebarRedo && self.triggerRedo() {
            paletteDirty = true;
        }

        let selectedLabel = self.formatStatusTelemetry();

        let bodyFontSz = ctx
            .global_style()
            .text_styles
            .get(&egui::TextStyle::Body)
            .map(|f| f.size)
            .unwrap_or(13.0);
        let x = uiKit::uiUnit(bodyFontSz);
        let barH = (bodyFontSz * 2.6).clamp(8.5 * x, 10.0 * x);
        let chipH = (barH - 2.5 * x).max(5.5 * x);
        let chipFont = UiMetrics::fromBodyH(bodyFontSz, UiDensity::Inline).fontSz;
        let mut caseBarBtnRect: Option<egui::Rect> = None;

        egui::Panel::bottom("ff_status_bar")
            .exact_size(barH)
            .frame(
                egui::Frame::new()
                    .fill(tokens.appBar)
                    .inner_margin(Margin::symmetric((3.0 * x).round() as i8, x.round() as i8))
                    .stroke(Stroke::new(1.0, tokens.borderSubtle)),
            )
            .show(ui, |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), chipH),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        let m = UiMetrics::forUi(ui, UiDensity::Inline);
                        let barW = ui.available_width();
                        let compactBar = barW < 1260.0;
                        let ultraCompactBar = barW < 1140.0;
                        ui.spacing_mut().interact_size.y = chipH;
                        let (leftText, leftCol) = if compactBar {
                            let proj = if self.camera.orthographic { "Ortho" } else { "Persp" };
                            (format!("{proj} · {:.2} m", self.camera.distance), tokens.textPrimary)
                        } else {
                            (selectedLabel.clone(), tokens.textPrimary)
                        };
                        let maxLeftW = if ultraCompactBar {
                            (barW * 0.14).clamp(90.0, 140.0)
                        } else if compactBar {
                            (barW * 0.18).clamp(110.0, 190.0)
                        } else {
                            (barW * 0.34).clamp(240.0, 440.0)
                        };
                        ui.allocate_ui_with_layout(
                            egui::vec2(maxLeftW, chipH),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&leftText)
                                            .size(chipFont)
                                            .color(leftCol),
                                    )
                                    .truncate(),
                                );
                                let _ = &selectedLabel;
                            },
                        );

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.spacing_mut().interact_size.y = m.ctrlH;

                            let caseBtnLabel = self
                                .activeCaseDir
                                .as_deref()
                                .and_then(|p| Path::new(p).file_name().and_then(|s| s.to_str()))
                                .filter(|s| !s.is_empty())
                                .unwrap_or("Case Folder");
                            let caseChildCount = self.caseBrowser.rootChildCount();
                            let countStr = (caseChildCount > 0).then(|| caseChildCount.to_string());
                            let labelMaxW = if ultraCompactBar {
                                24.0 * x
                            } else if compactBar {
                                30.0 * x
                            } else {
                                40.0 * x
                            };
                            let labelCol = if self.showCaseBrowser || hasCase {
                                tokens.textPrimary
                            } else {
                                tokens.textMuted
                            };
                            let folderCol = if self.showCaseBrowser {
                                tokens.accent
                            } else if hasCase {
                                tokens.warn
                            } else {
                                tokens.textMuted
                            };
                            let chvIcon = if self.showCaseBrowser {
                                SvgIcon::ChevronDown
                            } else {
                                SvgIcon::ChevronsUp
                            };
                            let casePillResp = uiKit::statusTriggerPill(
                                ui,
                                tokens,
                                m,
                                SvgIcon::FolderOpen,
                                folderCol,
                                caseBtnLabel,
                                labelCol,
                                labelMaxW,
                                countStr.as_deref(),
                                chvIcon,
                                self.showCaseBrowser,
                            );
                            caseBarBtnRect = Some(casePillResp.rect);
                            if casePillResp.clicked() {
                                self.showCaseBrowser = !self.showCaseBrowser;
                            }

                            ui.add_space(2.0 * x);

                            if uiKit::dragUsize(
                                ui,
                                tokens,
                                m,
                                &mut self.physicsSetup.nProcs,
                                1..=1024,
                                "MPI: ",
                                "",
                                "MPI parallel core count (1..1024) — click to type directly",
                            ) {
                                self.solverCfg.nProcs = self.physicsSetup.nProcs;
                                self.refreshValidationAndBadges();
                                self.markCaseDirty();
                            }

                            ui.add_space(2.0 * x);

                            let stripMaxW = if ultraCompactBar {
                                (barW * 0.28).clamp(m.ctrlH * 8.0, m.ctrlH * 14.0)
                            } else if compactBar {
                                (barW * 0.36).clamp(m.ctrlH * 12.0, m.ctrlH * 19.0)
                            } else {
                                (barW * 0.42).clamp(m.ctrlH * 12.0, m.ctrlH * 24.0)
                            };
                            let mut hoverPopup: Option<(egui::Rect, String)> = None;
                            uiKit::scrollableBtnStrip(
                                ui,
                                tokens,
                                m,
                                "ffStatusBarBtnStrip",
                                stripMaxW,
                                |ui, m| {
                                    let anyOsnap = self.cadTool.osnap.grid
                                        || self.cadTool.osnap.endpoint
                                        || self.cadTool.osnap.midpoint
                                        || self.cadTool.osnap.center
                                        || self.cadTool.osnap.intersection
                                        || self.cadTool.osnap.tangent
                                        || self.cadTool.osnap.perpendicular;
                                    let osnapResp = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::CheckSquare,
                                        anyOsnap,
                                        Some(tokens.accent),
                                        "OSNAP [F3]",
                                    );
                                    if osnapResp.hovered() {
                                        hoverPopup = Some((osnapResp.rect, "OSNAP [F3] — Object Snap Settings".into()));
                                    }
                                    let auditOpenOsnap = ui.ctx().data(|d| {
                                        d.get_temp::<bool>(egui::Id::NULL.with("ffAuditOpenOsnap"))
                                            .unwrap_or(false)
                                    });
                                    let _ = uiKit::anchorPopover(
                                        ui,
                                        m,
                                        &osnapResp,
                                        "ffStatusOsnapPopover",
                                        true,
                                        (m.ctrlH * 7.6).round(),
                                        auditOpenOsnap,
                                        |ui, pm| {
                                            uiKit::rowLabel(
                                                ui,
                                                tokens,
                                                pm,
                                                "OSNAP",
                                                tokens.textPrimary,
                                                true,
                                                false,
                                                false,
                                            );
                                            ui.separator();
                                            uiKit::checkboxRow(
                                                ui,
                                                tokens,
                                                pm,
                                                "Endpoint",
                                                &mut self.cadTool.osnap.endpoint,
                                            );
                                            uiKit::checkboxRow(
                                                ui,
                                                tokens,
                                                pm,
                                                "Midpoint",
                                                &mut self.cadTool.osnap.midpoint,
                                            );
                                            uiKit::checkboxRow(
                                                ui,
                                                tokens,
                                                pm,
                                                "Center",
                                                &mut self.cadTool.osnap.center,
                                            );
                                            uiKit::checkboxRow(
                                                ui,
                                                tokens,
                                                pm,
                                                "Intersection",
                                                &mut self.cadTool.osnap.intersection,
                                            );
                                            uiKit::checkboxRow(
                                                ui,
                                                tokens,
                                                pm,
                                                "Tangent",
                                                &mut self.cadTool.osnap.tangent,
                                            );
                                            uiKit::checkboxRow(
                                                ui,
                                                tokens,
                                                pm,
                                                "Perpendicular",
                                                &mut self.cadTool.osnap.perpendicular,
                                            );
                                            uiKit::checkboxRow(
                                                ui,
                                                tokens,
                                                pm,
                                                "Grid Snap",
                                                &mut self.cadTool.osnap.grid,
                                            );
                                        },
                                    );

                                    let rGrid = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::GridMesh,
                                        self.showGrid,
                                        Some(tokens.accent),
                                        "Grid [F7]",
                                    );
                                    if rGrid.hovered() {
                                        hoverPopup = Some((rGrid.rect, "Coordinate Grid [F7]".into()));
                                    }
                                    if rGrid.clicked() {
                                        self.showGrid = !self.showGrid;
                                    }

                                    let rOrig = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::UcsOrigin,
                                        self.showOriginTriad,
                                        Some(tokens.accent),
                                        "Origin Triad [F8]",
                                    );
                                    if rOrig.hovered() {
                                        hoverPopup = Some((rOrig.rect, "3D Origin Triad [F8]".into()));
                                    }
                                    if rOrig.clicked() {
                                        self.showOriginTriad = !self.showOriginTriad;
                                    }

                                    let rLbl = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::Tag,
                                        self.showBcBadges,
                                        Some(tokens.accent),
                                        "BC Labels [F9]",
                                    );
                                    if rLbl.hovered() {
                                        hoverPopup = Some((rLbl.rect, "Boundary Condition Badges [F9]".into()));
                                    }
                                    if rLbl.clicked() {
                                        self.showBcBadges = !self.showBcBadges;
                                    }

                                    let cadActive = self.showCad && (!self.bodies.is_empty() || self.hasSkinMesh());
                                    let rCad = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::Box,
                                        cadActive,
                                        Some(tokens.accent),
                                        "Geometry B-Rep Overlay",
                                    );
                                    if rCad.hovered() {
                                        hoverPopup = Some((rCad.rect, "Geometry B-Rep Layer".into()));
                                    }
                                    if rCad.clicked() {
                                        self.showCad = !self.showCad;
                                        self.refreshValidationAndBadges();
                                    }

                                    let skinActive = self.showSkinMesh && self.hasSkinMesh();
                                    let rSkin = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::Layers,
                                        skinActive,
                                        Some(tokens.ok),
                                        "OpenFOAM Skin Mesh",
                                    );
                                    if rSkin.hovered() {
                                        hoverPopup = Some((rSkin.rect, "OpenFOAM Skin Mesh Layer".into()));
                                    }
                                    if rSkin.clicked() {
                                        self.showSkinMesh = !self.showSkinMesh;
                                        self.refreshValidationAndBadges();
                                    }

                                    let rPty = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::Terminal,
                                        self.showPtyBar,
                                        Some(tokens.accent),
                                        "WSL2 Console [F2]",
                                    );
                                    if rPty.hovered() {
                                        hoverPopup = Some((rPty.rect, "WSL2 Console [F2]".into()));
                                    }
                                    if rPty.clicked() {
                                        self.showPtyBar = !self.showPtyBar;
                                    }

                                    let rPlot = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::Activity,
                                        self.showPlotWin,
                                        Some(tokens.accent),
                                        "Residuals & Activity Plot",
                                    );
                                    if rPlot.hovered() {
                                        hoverPopup = Some((rPlot.rect, "Residuals & Activity Plot".into()));
                                    }
                                    if rPlot.clicked() {
                                        self.showPlotWin = !self.showPlotWin;
                                        if self.showPlotWin {
                                            self.popupBringToFront = Some("residuals_monitor");
                                        }
                                    }

                                    let unreadErrs = self
                                        .engineErrors
                                        .iter()
                                        .filter(|e| e.severity == EngineLogSeverity::Error && e.unread)
                                        .count();
                                    let totalErrs = self
                                        .engineErrors
                                        .iter()
                                        .filter(|e| e.severity == EngineLogSeverity::Error)
                                        .count();
                                    let rErr = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::Ban,
                                        unreadErrs > 0,
                                        Some(if totalErrs > 0 { tokens.err } else { tokens.textMuted }),
                                        "",
                                    );
                                    if unreadErrs > 0 {
                                        let badge = format!("{unreadErrs}");
                                        uiKit::chip(ui, tokens, m, &badge, uiKit::ChipTone::Err);
                                    }
                                    if rErr.hovered() {
                                        let tip = if self.engineErrors.is_empty() {
                                            "Engine & Command Log (0 errors)".to_string()
                                        } else {
                                            format!(
                                                "Engine & Command Log ({totalErrs} errors · {} entries)",
                                                self.engineErrors.len()
                                            )
                                        };
                                        hoverPopup = Some((rErr.rect, tip));
                                    }
                                    let mut clearErrs = false;
                                    let mut copyAllErrs = false;
                                    let mut markRead = false;
                                    let _ = uiKit::anchorPopover(
                                        ui,
                                        m,
                                        &rErr,
                                        "ffStatusErrorLogPopover",
                                        true,
                                        (m.x * 96.0).clamp(340.0, 520.0),
                                        false,
                                        |ui, pm| {
                                            markRead = true;
                                            uiKit::splitRow(
                                                ui,
                                                UiDensity::Inline,
                                                |ui, rm| {
                                                    uiKit::rowLabel(
                                                        ui,
                                                        tokens,
                                                        rm,
                                                        "ENGINE & COMMAND LOG",
                                                        if totalErrs > 0 {
                                                            tokens.err
                                                        } else {
                                                            tokens.textPrimary
                                                        },
                                                        true,
                                                        false,
                                                        false,
                                                    );
                                                },
                                                |ui, rm| {
                                                    if uiKit::pillBtn(ui, tokens, rm, "Clear", None, None, "").clicked() {
                                                        clearErrs = true;
                                                    }
                                                    if uiKit::pillBtn(ui, tokens, rm, "Copy All", None, None, "").clicked() {
                                                        copyAllErrs = true;
                                                    }
                                                },
                                            );
                                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                                for (filt, label) in [
                                                    (EngineLogFilter::All, "All"),
                                                    (EngineLogFilter::Errors, "Errors"),
                                                    (EngineLogFilter::Smlib, "SMLib"),
                                                    (EngineLogFilter::Commands, "Commands"),
                                                ] {
                                                    if uiKit::toggleChip(
                                                        ui,
                                                        tokens,
                                                        rm,
                                                        label,
                                                        self.engineLogFilter == filt,
                                                        tokens.accent,
                                                        "",
                                                    )
                                                    .clicked()
                                                    {
                                                        self.engineLogFilter = filt;
                                                    }
                                                }
                                            });
                                            ui.separator();
                                            let filtered: Vec<&EngineErrorItem> = self
                                                .engineErrors
                                                .iter()
                                                .filter(|e| match self.engineLogFilter {
                                                    EngineLogFilter::All => true,
                                                    EngineLogFilter::Errors => e.severity == EngineLogSeverity::Error,
                                                    EngineLogFilter::Smlib => e.source == "SMLib",
                                                    EngineLogFilter::Commands => e.source == "Command",
                                                })
                                                .collect();
                                            if filtered.is_empty() {
                                                uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                                    uiKit::rowLabel(
                                                        ui,
                                                        tokens,
                                                        rm,
                                                        "No matching engine or command log entries.",
                                                        tokens.textMuted,
                                                        false,
                                                        false,
                                                        false,
                                                    );
                                                });
                                            } else {
                                                egui::ScrollArea::vertical()
                                                    .max_height(pm.rowH * 12.0)
                                                    .show(ui, |ui| {
                                                        for errItem in filtered {
                                                            let tone = match errItem.severity {
                                                                EngineLogSeverity::Error => uiKit::ChipTone::Err,
                                                                EngineLogSeverity::Warn => uiKit::ChipTone::Warn,
                                                                EngineLogSeverity::Info => uiKit::ChipTone::Accent,
                                                            };
                                                            uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                                                uiKit::chip(ui, tokens, rm, &errItem.source, tone);
                                                                uiKit::monoChip(ui, tokens, rm, &errItem.timestamp);
                                                            });
                                                            ui.label(
                                                                egui::RichText::new(&errItem.message)
                                                                    .font(pm.font())
                                                                    .color(tokens.textPrimary),
                                                            );
                                                            ui.separator();
                                                        }
                                                    });
                                            }
                                            if let Some(ref cdir) = self.activeCaseDir {
                                                let logNote = format!(r"Saved to {cdir}\freeFOAM\logs\engine.log");
                                                uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                                    uiKit::rowLabel(ui, tokens, rm, &logNote, tokens.textMuted, false, false, false);
                                                });
                                            }
                                        },
                                    );
                                    if markRead {
                                        for e in &mut self.engineErrors {
                                            e.unread = false;
                                        }
                                        self.errorToastUntil = None;
                                    }
                                    if copyAllErrs {
                                        let joined: String = self
                                            .engineErrors
                                            .iter()
                                            .map(|e| format!("[{}] [{}] {}", e.timestamp, e.source, e.message))
                                            .collect::<Vec<_>>()
                                            .join("\n");
                                        ctx.copy_text(joined);
                                    }
                                    if clearErrs {
                                        self.engineErrors.clear();
                                        self.errorToastUntil = None;
                                    }

                                    let gpuChipColor = match self.gpuDiag.activeDeviceKind {
                                        0 => tokens.ok,
                                        1 => tokens.accent,
                                        _ => tokens.warn,
                                    };
                                    let rGpu = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::Cpu,
                                        self.showGraphicsWin,
                                        Some(gpuChipColor),
                                        "Graphics [F10]",
                                    );
                                    if rGpu.hovered() {
                                        hoverPopup = Some((rGpu.rect, format!("Graphics [F10] — {}", self.gpuDiag.activeName)));
                                    }
                                    if rGpu.clicked() {
                                        self.showGraphicsWin = !self.showGraphicsWin;
                                    }

                                    let rMouse = uiKit::iconBtn(
                                        ui,
                                        tokens,
                                        m,
                                        SvgIcon::Mouse,
                                        false,
                                        Some(tokens.accent),
                                        "",
                                    );
                                    if rMouse.hovered() {
                                        hoverPopup = Some((
                                            rMouse.rect,
                                            format!("Mouse Preset: {}", self.settings.mousePreset.label()),
                                        ));
                                    }
                                    let auditOpenMouse = ui.ctx().data(|d| {
                                        d.get_temp::<bool>(egui::Id::NULL.with("ffAuditOpenMousePreset"))
                                            .unwrap_or(false)
                                    });
                                    let popW = (m.x * 94.0).clamp(360.0, 410.0);
                                    let _ = uiKit::anchorPopover(
                                        ui,
                                        m,
                                        &rMouse,
                                        "ffStatusMousePresetPopover",
                                        true,
                                        popW,
                                        auditOpenMouse,
                                        |ui, pm| {
                                            uiKit::splitRow(
                                                ui,
                                                UiDensity::Inline,
                                                |ui, rm| {
                                                    uiKit::rowLabel(
                                                        ui,
                                                        tokens,
                                                        rm,
                                                        "MOUSE NAVIGATION",
                                                        tokens.textPrimary,
                                                        true,
                                                        false,
                                                        false,
                                                    );
                                                },
                                                |ui, rm| {
                                                    uiKit::chip(
                                                        ui,
                                                        tokens,
                                                        rm,
                                                        self.settings.mousePreset.label(),
                                                        uiKit::ChipTone::Accent,
                                                    );
                                                },
                                            );
                                            ui.separator();
                                            let mut chosenPreset: Option<MousePreset> = None;
                                            for preset in MousePreset::ALL {
                                                let active = self.settings.mousePreset == preset;
                                                if uiKit::selectOptionRow(
                                                    ui,
                                                    tokens,
                                                    pm,
                                                    preset.label(),
                                                    preset.hint(),
                                                    active,
                                                ) {
                                                    chosenPreset = Some(preset);
                                                }
                                            }
                                            if let Some(nextPreset) = chosenPreset {
                                                self.settings.mousePreset = nextPreset;
                                                ui.close();
                                            }
                                        },
                                    );
                                },
                            );
                            if let Some((anchorRect, hint)) = hoverPopup {
                                uiKit::hoverPill(&ctx, tokens, anchorRect, &hint);
                            }
                        });
                    },
                );
            });

        let prevHoveredFaces = std::mem::take(&mut self.hoveredFaces);
        self.hoveredFace = 0;

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                let rect = ui.available_rect_before_wrap();
                let resp = ui.allocate_rect(rect, Sense::click_and_drag());
                ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("ffViewportRespId"), resp.id));

                let (secPlanesTop, secPlaneCountTop) = self.packSectionUniforms();
                let activeSec = &secPlanesTop[..secPlaneCountTop as usize];
                let cadTabPressed = std::mem::take(&mut self.pendingCadTab);
                let _cadShiftTabPressed = std::mem::take(&mut self.pendingCadShiftTab);
                let cadSpacePressed = std::mem::take(&mut self.pendingCadSpace);

                if !ctx.egui_wants_keyboard_input()
                    && !(self.cadTool.activeTool == ActiveCadTool::Sketch2D
                        && !self.cadTool.sketchSession.draftPts.is_empty())
                    && !matches!(
                        self.cadTool.activeTool,
                        ActiveCadTool::Pull
                            | ActiveCadTool::Move
                            | ActiveCadTool::Revolve
                            | ActiveCadTool::ShellOffset
                    )
                    && ctx.input(|i| i.key_pressed(egui::Key::Tab))
                    && let Some(pos) = ctx.input(|i| i.pointer.hover_pos())
                    && rect.contains(pos)
                    && let Some((rayO, rayD)) = self.pointerWorldRay(pos, rect)
                {
                    let allowed = self.allowedPickFaces();
                    let hits = self.topology.rayDepthPeel(rayO, rayD, &allowed, activeSec);
                    if !hits.is_empty() {
                        if hits != self.depthPeelHits {
                            self.depthPeelHits = hits;
                            self.depthPeelCursor = if self.depthPeelHits.len() > 1
                                && self.depthPeelHits[0] == self.selectedFace
                            {
                                1
                            } else {
                                0
                            };
                        } else {
                            self.depthPeelCursor =
                                (self.depthPeelCursor + 1) % self.depthPeelHits.len();
                        }
                        let fid = self.depthPeelHits[self.depthPeelCursor];
                        self.selectedFaces.clear();
                        self.selectedFaces.insert(fid);
                        self.selectedFace = fid;
                        self.selectedGroup = None;
                        self.syncInspectorTargetFromSelection();
                        paletteDirty = true;
                    }
                }

                if let Some(hp) = resp.hover_pos() {
                    if !self.cadTool.gizmo.dragging
                        && !resp.dragged()
                        && self.cadTool.activeTool != ActiveCadTool::Sketch2D
                        && !self.topology.faceBboxes.is_empty()
                        && let Some((ro, rd)) = self.pointerWorldRay(hp, rect)
                    {
                        let allowed = self.allowedPickFaces();
                        if let Some((hfid, _)) = self.topology.rayHitPoint(ro, rd, &allowed, activeSec) {
                            self.hoveredFace = hfid;
                            self.hoveredFaces.insert(hfid);
                        }
                    }
                    if self.hoveredFace != 0
                        && let Some(&c) = self.topology.faceCentroids.get(&self.hoveredFace)
                    {
                        self.lastCursorWorld = Some(c);
                    } else if let Some(wp) = self.camera.rayIntersectTargetPlane(
                        [hp.x, hp.y],
                        [rect.left(), rect.top()],
                        [rect.width(), rect.height()],
                    ) {
                        self.lastCursorWorld = Some(wp.to_array());
                    }
                } else {
                    self.lastCursorWorld = None;
                }
                if self.hoveredFaces != prevHoveredFaces {
                    paletteDirty = true;
                }
                let allowEdgeHover = self.cadTool.activeTool == ActiveCadTool::Pull
                    || (self.cadTool.activeTool == ActiveCadTool::Select
                        && self.selectMode == SelectMode::Edge);
                if allowEdgeHover && !self.topology.edgeSegments.is_empty() {
                    if let Some(pos) = resp.hover_pos() {
                        let vp = self.camera.viewProjReversedZ(rect.width() / rect.height().max(1.0));
                        let allowed = self.allowedPickFaces();
                        let frontZ = self
                            .pointerWorldRay(pos, rect)
                            .and_then(|(ro, rd)| self.topology.rayHitPoint(ro, rd, &allowed, activeSec))
                            .and_then(|(_, pt)| {
                                let clip = vp * glam::Vec3::from(pt).extend(1.0);
                                (clip.w > 1e-6).then_some(clip.z / clip.w)
                            });
                        self.cadTool.hoveredEdgeIdx = self.topology.pickEdge(
                            [pos.x, pos.y],
                            vp,
                            [rect.left(), rect.top()],
                            [rect.width(), rect.height()],
                            8.0,
                            &allowed,
                            activeSec,
                            frontZ,
                        );
                    } else {
                        self.cadTool.hoveredEdgeIdx = None;
                    }
                } else {
                    self.cadTool.hoveredEdgeIdx = None;
                }
                let sens = self.settings.orbitSensitivity;
                let mut interacting = false;
                let mods = ui.input(|i| i.modifiers);
                let spec = self.settings.mousePreset.spec();

                let ppp = ctx.pixels_per_point();
                let vpW = (rect.width() * ppp).round().max(1.0) as u32;
                let vpH = (rect.height() * ppp).round().max(1.0) as u32;

                if resp.double_clicked_by(spec.fitDoubleClick) {
                    self.fitSelectedOrAll(true);
                    interacting = true;
                }

                let isPanning = (resp.dragged_by(spec.pan.button) && spec.pan.modsMatch(mods))
                    || spec
                        .panAlt
                        .is_some_and(|b| resp.dragged_by(b.button) && b.modsMatch(mods));
                let isZoomDragging = spec
                    .zoomDrag
                    .is_some_and(|b| resp.dragged_by(b.button) && b.modsMatch(mods));
                let isOrbiting = resp.dragged_by(spec.orbit.button) && spec.orbit.modsMatch(mods);

                let pickModsOk = if spec.pickAllowsSelectionMods {
                    !mods.alt
                } else {
                    spec.pick.modsMatch(mods)
                };

                if isPanning {
                    let delta = resp.drag_delta();
                    if delta.length_sq() > 0.0 {
                        self.camera.pan(delta.x, delta.y, rect.height());
                        interacting = true;
                    }
                    self.boxDragStart = None;
                    self.boxDragCurrent = None;
                } else if isZoomDragging {
                    let delta = resp.drag_delta();
                    if delta.y.abs() > 0.0 {
                        let factor = (1.0 - delta.y * 0.006).clamp(0.85, 1.15);
                        self.camera.zoomFactor(factor);
                        interacting = true;
                    }
                    self.boxDragStart = None;
                    self.boxDragCurrent = None;
                } else if isOrbiting {
                    if resp.drag_started_by(spec.orbit.button) {
                        self.pushCameraHistory();
                        self.activeOrbitPivot = resp
                            .interact_pointer_pos()
                            .and_then(|pos| self.pointerWorldRay(pos, rect))
                            .and_then(|(ro, rd)| {
                                let allowed = self.allowedPickFaces();
                                self.topology.rayHitPoint(ro, rd, &allowed, activeSec).map(|(_, pt)| glam::Vec3::from(pt))
                            });
                    }
                    let delta = resp.drag_delta();
                    if delta.length_sq() > 0.0 {
                        if let Some(pivot) = self.activeOrbitPivot {
                            self.camera.orbitAround(pivot, delta.x * sens, delta.y * sens);
                        } else {
                            self.camera.orbit(delta.x * sens, delta.y * sens);
                        }
                        interacting = true;
                    }
                    self.boxDragStart = None;
                    self.boxDragCurrent = None;
                } else if self.boxZoomMode {
                    self.activeOrbitPivot = None;
                    let zBtn = spec.pick.button;
                    if resp.drag_started_by(zBtn) && let Some(pos) = resp.interact_pointer_pos() {
                        self.boxZoomDrag = Some((pos, pos));
                    }
                    if let Some((start, ref mut cur)) = self.boxZoomDrag {
                        if resp.dragged_by(zBtn) && let Some(pos) = resp.interact_pointer_pos() {
                            *cur = pos;
                        }
                        if resp.drag_stopped_by(zBtn) {
                            let end = *cur;
                            self.boxZoomDrag = None;
                            if (end - start).length() >= 8.0 {
                                self.pushCameraHistory();
                                self.camera.zoomToScreenRect(
                                    [start.x.min(end.x), start.y.min(end.y)],
                                    [start.x.max(end.x), start.y.max(end.y)],
                                    [rect.left(), rect.top()],
                                    [rect.width(), rect.height()],
                                );
                                self.boxZoomMode = false;
                            }
                        } else if !ui.input(|i| i.pointer.button_down(zBtn)) {
                            self.boxZoomDrag = None;
                        }
                    }
                } else {
                    self.activeOrbitPivot = None;
                    let pullDirectFaceDragReady = self.cadTool.activeTool == ActiveCadTool::Pull
                        && self.selectedFace != 0
                        && self.cadTool.selectedEdgeIndices.is_empty()
                        && (self.isTargetBodySurface()
                            || self.cadTool.pullOpts.kind == crate::cadToolState::PullKind::OffsetSolid)
                        && self.cadTool.hoveredEdgeIdx.is_none()
                        && resp.hover_pos().is_some_and(|hp| {
                            self.pointerWorldRay(hp, rect).is_some_and(|(ro, rd)| {
                                self.topology
                                    .rayHitPoint(ro, rd, &self.allowedPickFaces(), activeSec)
                                    .is_some_and(|(hf, _)| hf == self.selectedFace)
                            })
                        });
                    let lmbOwnedByCad = (self.cadTool.activeTool == ActiveCadTool::Sketch2D
                        && !self.cadTool.pickFaceUcsPending)
                        || self.cadTool.pickOriginPending
                        || self.cadTool.moveOpts.anchorPickPending
                        || pullDirectFaceDragReady
                        || (self.cadTool.activeTool == ActiveCadTool::Pull && self.cadTool.hoveredEdgeIdx.is_some())
                        || self.probeMode
                        || self.measureMode
                        || self.pickLocationInMeshMode
                        || matches!(self.selectMode, SelectMode::Edge | SelectMode::Vertex);
                    let forceBoxMode = self.cadTool.boxSelectMode;
                    let boxBtn = if forceBoxMode {
                        egui::PointerButton::Primary
                    } else {
                        spec.pick.button
                    };
                    if !lmbOwnedByCad
                        && (forceBoxMode || pickModsOk)
                        && resp.drag_started_by(boxBtn)
                        && let Some(pos) = resp.interact_pointer_pos()
                    {
                        self.boxDragStart = Some(pos);
                        self.boxDragCurrent = Some(pos);
                        if forceBoxMode {
                            self.cadTool.boxSelectStart = Some([pos.x, pos.y]);
                            self.cadTool.boxSelectCur = Some([pos.x, pos.y]);
                        }
                        self.boxDragOp = if mods.shift {
                            1
                        } else if mods.ctrl && spec.pickAllowsSelectionMods {
                            2
                        } else {
                            0
                        };
                    }
                    if self.boxDragStart.is_some() {
                        if resp.dragged_by(boxBtn)
                            && let Some(pos) = resp.interact_pointer_pos()
                        {
                            self.boxDragCurrent = Some(pos);
                            if forceBoxMode {
                                self.cadTool.boxSelectCur = Some([pos.x, pos.y]);
                            }
                        }
                        if resp.drag_stopped_by(boxBtn) {
                            if forceBoxMode {
                                self.cadTool.boxSelectStart = None;
                                self.cadTool.boxSelectCur = None;
                            }
                            if let (Some(a), Some(b)) = (self.boxDragStart.take(), self.boxDragCurrent.take()) {
                                if (a - b).length() >= 4.0 {
                                    let boxSel = BoxSel::fromDrag([a.x, a.y], [b.x, b.y]);
                                    if boxSel.mode == BoxSelMode::Window || self.pickThroughXray {
                                        let aspect = rect.width().max(1.0) / rect.height().max(1.0);
                                        let vp = self.camera.viewProjReversedZ(aspect);
                                        let allowed = self.allowedPickFaces();
                                        let rawHits = self.topology.frustumBoxPick(
                                            &boxSel,
                                            vp,
                                            [rect.left(), rect.top()],
                                            [rect.width(), rect.height()],
                                            &allowed,
                                            activeSec,
                                        );
                                        let hits = self.expandFacesBySelectMode(&rawHits);
                                        match self.boxDragOp {
                                            1 => {
                                                for id in hits {
                                                    self.selectedFaces.insert(id);
                                                }
                                            }
                                            2 => {
                                                for id in hits {
                                                    self.selectedFaces.remove(&id);
                                                }
                                            }
                                            _ => {
                                                self.selectedFaces.clear();
                                                for id in hits {
                                                    self.selectedFaces.insert(id);
                                                }
                                            }
                                        }
                                        self.selectedFace =
                                            self.selectedFaces.iter().next().copied().unwrap_or(0);
                                        self.selectedGroup = None;
                                        self.syncInspectorTargetFromSelection();
                                        paletteDirty = true;
                                        self.log(format!(
                                            "[box-pick] Frustum marquee selected {} face(s)",
                                            self.selectedFaces.len()
                                        ));
                                    } else {
                                        let lx0 = ((a.x.min(b.x) - rect.left()) * ppp).round().clamp(0.0, (vpW - 1) as f32) as u32;
                                        let ly0 = ((a.y.min(b.y) - rect.top()) * ppp).round().clamp(0.0, (vpH - 1) as f32) as u32;
                                        let lx1 = ((a.x.max(b.x) - rect.left()) * ppp).round().clamp(0.0, (vpW - 1) as f32) as u32;
                                        let ly1 = ((a.y.max(b.y) - rect.top()) * ppp).round().clamp(0.0, (vpH - 1) as f32) as u32;
                                        if let Ok(mut shared) = self.gpuShared.lock() {
                                            shared.boxPickRequest = Some([lx0, ly0, lx1, ly1]);
                                        }
                                        ctx.request_repaint();
                                    }
                                } else {
                                    let lx = ((b.x - rect.left()) * ppp).round().clamp(0.0, (vpW - 1) as f32) as u32;
                                    let ly = ((b.y - rect.top()) * ppp).round().clamp(0.0, (vpH - 1) as f32) as u32;
                                    self.pendingPickOp = self.boxDragOp;
                                    if let Ok(mut shared) = self.gpuShared.lock() {
                                        shared.pickRequest = Some([lx, ly]);
                                    }
                                    ctx.request_repaint();
                                }
                            }
                        } else if !ui.input(|i| i.pointer.button_down(boxBtn)) {
                            self.boxDragStart = None;
                            self.boxDragCurrent = None;
                            if forceBoxMode {
                                self.cadTool.boxSelectStart = None;
                                self.cadTool.boxSelectCur = None;
                            }
                        }
                    }
                }

                if resp.hovered() {
                    let mut scroll = ui.input(|i| {
                        let mut rawY = 0.0_f32;
                        for ev in &i.events {
                            if let egui::Event::MouseWheel { unit, delta, .. } = ev {
                                rawY += match unit {
                                    egui::MouseWheelUnit::Point => delta.y,
                                    egui::MouseWheelUnit::Line => delta.y * 40.0,
                                    egui::MouseWheelUnit::Page => delta.y * 120.0,
                                };
                            }
                        }
                        rawY
                    });
                    if self.settings.invertZoom {
                        scroll = -scroll;
                    }
                    if scroll.abs() > 0.01 {
                        self.camera.zoom(scroll);
                        interacting = true;
                    }
                }

                let activeTool = self.cadTool.activeTool;
                let mut selIds: Vec<u32> = self.selectedFaces.iter().copied().collect();
                if selIds.is_empty() && self.selectedFace != 0 {
                    selIds.push(self.selectedFace);
                }
                let hasHidden = self.patches.iter().any(|p| !p.visible)
                    || self.namedGroups.iter().any(|g| !g.visible)
                    || !self.translucentFaces.is_empty();
                let canRestoreSel = !self.lastNonEmptySelection.is_empty()
                    && self.selectedFaces != self.lastNonEmptySelection;
                let prevSelCount = self.lastNonEmptySelection.len();
                let prevSelLbl = format!(
                    "Restore Previous Selection ({prevSelCount} {})",
                    if prevSelCount == 1 { "face" } else { "faces" }
                );

                uiKit::contextMenu(&resp, tokens, |ui, cm| {
                    if activeTool == ActiveCadTool::Sketch2D {
                        let curveCount = self
                            .cadTool
                            .massReport
                            .as_ref()
                            .map(|r| r.curveCount)
                            .unwrap_or(0);
                        let curveBadge = format!("{curveCount} curves");
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            uiKit::rowLabel(ui, tokens, rm, "2D SKETCH", tokens.accent, true, false, false);
                            uiKit::chip(ui, tokens, rm, &curveBadge, uiKit::ChipTone::Muted);
                        });
                        ui.separator();
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::CheckSquare),
                                shortcut: "Enter",
                                enabled: curveCount > 0,
                                ..uiKit::MenuItem::new("Finish Sketch & Solidify")
                            },
                        ) {
                            self.solidifyActiveSketch(None);
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::CompassUcs),
                                shortcut: "Space",
                                ..uiKit::MenuItem::new("Look At Sketch Plane")
                            },
                        ) {
                            self.handleToolAction(ToolAction::ViewOnCompass);
                        }
                        ui.separator();
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::UndoCad),
                                shortcut: "Ctrl+Z",
                                enabled: self.rollbackIndex > 0 || !self.cadTool.sketchSession.draftPts.is_empty(),
                                ..uiKit::MenuItem::new("Undo Last Segment")
                            },
                        ) {
                            self.triggerUndo();
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Trash),
                                enabled: curveCount > 0,
                                danger: true,
                                ..uiKit::MenuItem::new("Clear Sketch Curves")
                            },
                        ) {
                            self.clearEngineSketchCurves();
                        }
                        ui.separator();
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::X),
                                shortcut: "Esc",
                                ..uiKit::MenuItem::new("Exit Sketch Mode")
                            },
                        ) {
                            self.cadTool.resetToSelect();
                            self.activeSketchGroupId = None;
                            paletteDirty = true;
                        }
                    } else if activeTool.isInteractive() {
                        let toolTitle = activeTool.title().to_uppercase();
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            uiKit::rowLabel(ui, tokens, rm, &toolTitle, tokens.accent, true, false, false);
                            if !selIds.is_empty() {
                                let b = format!("{}f", selIds.len());
                                uiKit::chip(ui, tokens, rm, &b, uiKit::ChipTone::Muted);
                            }
                        });
                        ui.separator();
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::CheckSquare),
                                shortcut: "Enter",
                                ..uiKit::MenuItem::new("Complete Operation")
                            },
                        ) {
                            self.dispatchActiveCadTool();
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::X),
                                shortcut: "Esc",
                                ..uiKit::MenuItem::new("Cancel Tool")
                            },
                        ) {
                            self.abortLiveCadOp();
                            self.cadTool.resetToSelect();
                            paletteDirty = true;
                        }
                        ui.separator();
                        if canRestoreSel {
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::UndoCad),
                                    shortcut: "Alt+Z",
                                    ..uiKit::MenuItem::new(&prevSelLbl)
                                },
                            ) && self.restorePreviousSelection()
                            {
                                paletteDirty = true;
                            }
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Eye),
                                shortcut: "Ctrl+H",
                                enabled: hasHidden,
                                ..uiKit::MenuItem::new("Show All Faces")
                            },
                        ) {
                            self.showAllFaces();
                            paletteDirty = true;
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::ViewFit),
                                shortcut: "F",
                                ..uiKit::MenuItem::new("Fit Selected / All")
                            },
                        ) {
                            self.fitSelectedOrAll(false);
                        }
                    } else if !selIds.is_empty() {
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            if selIds.len() == 1 {
                                let fid = selIds[0];
                                let pname = self
                                    .patches
                                    .iter()
                                    .chain(self.skinPatches.iter())
                                    .find(|p| p.faceId == fid)
                                    .map(|p| p.name.as_str())
                                    .unwrap_or("face");
                                let hdr = format!("FACE #{fid} · {pname}");
                                uiKit::rowLabel(ui, tokens, rm, &hdr, tokens.accent, true, false, false);
                            } else {
                                let cnt = format!("{} faces", selIds.len());
                                uiKit::rowLabel(ui, tokens, rm, "SELECTION", tokens.accent, true, false, false);
                                uiKit::chip(ui, tokens, rm, &cnt, uiKit::ChipTone::Accent);
                            }
                        });
                        ui.separator();

                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::FilePlus),
                                shortcut: "N",
                                ..uiKit::MenuItem::new("Create Named Patch")
                            },
                        ) {
                            self.openQuickNamedPatch();
                        }
                        ui.separator();

                        uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::BoxSelect), "Select Mode", |ui, smm| {
                            for (idx, sm) in SelectMode::ALL.iter().copied().enumerate() {
                                let name = sm.label().split(" (").next().unwrap_or(sm.label());
                                let key = format!("{}", idx + 1);
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    smm,
                                    uiKit::MenuItem {
                                        checked: Some(self.selectMode == sm),
                                        shortcut: &key,
                                        ..uiKit::MenuItem::new(name)
                                    },
                                ) {
                                    self.selectMode = sm;
                                }
                            }
                        });
                        uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::Search), "Power Select", |ui, smm| {
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                smm,
                                uiKit::MenuItem {
                                    checked: Some(self.pickThroughXray),
                                    ..uiKit::MenuItem::new("Select Through (Back Faces)")
                                },
                            ) {
                                self.pickThroughXray = !self.pickThroughXray;
                            }
                            ui.separator();
                            let angLbl = format!("By Angle ({:.0}°)", self.angleSelectDeg);
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                smm,
                                uiKit::MenuItem {
                                    shortcut: "A",
                                    ..uiKit::MenuItem::new(&angLbl)
                                },
                            ) {
                                self.applyAngleSelect();
                                paletteDirty = true;
                            }
                            if uiKit::menuItem(ui, tokens, smm, uiKit::MenuItem::new("Coplanar Faces")) {
                                self.applySelectCoplanar();
                                paletteDirty = true;
                            }
                            if uiKit::menuItem(ui, tokens, smm, uiKit::MenuItem::new("Equal Area Faces")) {
                                self.applySelectEqualArea();
                                paletteDirty = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                smm,
                                uiKit::MenuItem {
                                    shortcut: "+",
                                    ..uiKit::MenuItem::new("Grow Selection")
                                },
                            ) {
                                self.applyGrowSelection();
                                paletteDirty = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                smm,
                                uiKit::MenuItem {
                                    shortcut: "-",
                                    ..uiKit::MenuItem::new("Shrink Selection")
                                },
                            ) {
                                self.applyShrinkSelection();
                                paletteDirty = true;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                smm,
                                uiKit::MenuItem {
                                    shortcut: "U",
                                    ..uiKit::MenuItem::new("Select Unassigned")
                                },
                            ) {
                                self.applySelectUnassigned();
                                paletteDirty = true;
                            }
                        });
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Layers),
                                shortcut: "Ctrl+I",
                                ..uiKit::MenuItem::new("Invert Selection")
                            },
                        ) {
                            self.applyInvertSelection();
                            paletteDirty = true;
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::X),
                                shortcut: "Esc",
                                ..uiKit::MenuItem::new("Clear Selection")
                            },
                        ) {
                            self.clearSelectionSavingPrevious();
                            paletteDirty = true;
                        }
                        ui.separator();

                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::CompassUcs),
                                shortcut: "Space",
                                ..uiKit::MenuItem::new("Look At Face")
                            },
                        ) {
                            self.lookAtSelectedFace();
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::EyeOff),
                                shortcut: "H",
                                ..uiKit::MenuItem::new("Hide Selected")
                            },
                        ) {
                            self.hideSelectedFaces();
                            paletteDirty = true;
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::BoxSelect),
                                shortcut: "Shift+H",
                                ..uiKit::MenuItem::new("Isolate Selected")
                            },
                        ) {
                            self.isolateSelectedFaces();
                            paletteDirty = true;
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Layers),
                                shortcut: "T",
                                checked: Some(!self.translucentFaces.is_empty()),
                                ..uiKit::MenuItem::new("Translucent 28%")
                            },
                        ) {
                            self.toggleTranslucentSelected();
                            paletteDirty = true;
                        }
                        let targetSup = self
                            .patches
                            .iter()
                            .any(|p| selIds.contains(&p.faceId) && !p.suppressed);
                        let supLbl = if targetSup {
                            "Suppress Selected"
                        } else {
                            "Unsuppress Selected"
                        };
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Ban),
                                ..uiKit::MenuItem::new(supLbl)
                            },
                        ) {
                            for p in &mut self.patches {
                                if selIds.contains(&p.faceId) {
                                    p.suppressed = targetSup;
                                }
                            }
                            if let Some(gid) = self.selectedGroup
                                && let Some(g) = self.namedGroups.iter_mut().find(|g| g.id == gid)
                            {
                                g.suppressed = targetSup;
                            }
                            paletteDirty = true;
                            self.refreshValidationAndBadges();
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Eye),
                                shortcut: "Ctrl+H",
                                enabled: hasHidden,
                                ..uiKit::MenuItem::new("Show All Faces")
                            },
                        ) {
                            self.showAllFaces();
                            paletteDirty = true;
                        }
                        if canRestoreSel {
                            ui.separator();
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::UndoCad),
                                    shortcut: "Alt+Z",
                                    ..uiKit::MenuItem::new(&prevSelLbl)
                                },
                            ) && self.restorePreviousSelection()
                            {
                                paletteDirty = true;
                            }
                        }
                        ui.separator();
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Camera),
                                shortcut: "Ctrl+Q",
                                ..uiKit::MenuItem::new("Screen Capture...")
                            },
                        ) {
                            self.openScreenCaptureDialog();
                        }
                    } else {
                        uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                            uiKit::rowLabel(ui, tokens, rm, "3D VIEWPORT", tokens.textMuted, true, false, false);
                            uiKit::chip(ui, tokens, rm, self.selectMode.shortLabel(), uiKit::ChipTone::Muted);
                        });
                        ui.separator();

                        if canRestoreSel {
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                cm,
                                uiKit::MenuItem {
                                    icon: Some(SvgIcon::UndoCad),
                                    shortcut: "Alt+Z",
                                    ..uiKit::MenuItem::new(&prevSelLbl)
                                },
                            ) && self.restorePreviousSelection()
                            {
                                paletteDirty = true;
                            }
                        }

                        uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::BoxSelect), "Select Mode", |ui, smm| {
                            for (idx, sm) in SelectMode::ALL.iter().copied().enumerate() {
                                let name = sm.label().split(" (").next().unwrap_or(sm.label());
                                let key = format!("{}", idx + 1);
                                if uiKit::menuItem(
                                    ui,
                                    tokens,
                                    smm,
                                    uiKit::MenuItem {
                                        checked: Some(self.selectMode == sm),
                                        shortcut: &key,
                                        ..uiKit::MenuItem::new(name)
                                    },
                                ) {
                                    self.selectMode = sm;
                                }
                            }
                        });
                        uiKit::contextSubMenu(ui, tokens, cm, Some(SvgIcon::Search), "Power Select", |ui, smm| {
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                smm,
                                uiKit::MenuItem {
                                    checked: Some(self.pickThroughXray),
                                    ..uiKit::MenuItem::new("Select Through (Back Faces)")
                                },
                            ) {
                                self.pickThroughXray = !self.pickThroughXray;
                            }
                            if uiKit::menuItem(
                                ui,
                                tokens,
                                smm,
                                uiKit::MenuItem {
                                    shortcut: "U",
                                    ..uiKit::MenuItem::new("Select Unassigned")
                                },
                            ) {
                                self.applySelectUnassigned();
                                paletteDirty = true;
                            }
                        });
                        ui.separator();

                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::ViewFit),
                                shortcut: "F",
                                ..uiKit::MenuItem::new("Fit All")
                            },
                        ) {
                            self.fitSelectedOrAll(false);
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Eye),
                                shortcut: "Ctrl+H",
                                enabled: hasHidden,
                                ..uiKit::MenuItem::new("Show All Faces")
                            },
                        ) {
                            self.showAllFaces();
                            paletteDirty = true;
                        }
                        ui.separator();
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Search),
                                shortcut: "P",
                                checked: Some(self.probeMode),
                                ..uiKit::MenuItem::new("Probe 3D Point")
                            },
                        ) {
                            self.probeMode = !self.probeMode;
                        }
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Ruler),
                                shortcut: "M",
                                checked: Some(self.measureMode),
                                ..uiKit::MenuItem::new("Measure 3D Distance")
                            },
                        ) {
                            self.measureMode = !self.measureMode;
                            self.measurePickA = None;
                        }
                        ui.separator();
                        if uiKit::menuItem(
                            ui,
                            tokens,
                            cm,
                            uiKit::MenuItem {
                                icon: Some(SvgIcon::Camera),
                                shortcut: "Ctrl+Q",
                                ..uiKit::MenuItem::new("Screen Capture...")
                            },
                        ) {
                            self.openScreenCaptureDialog();
                        }
                    }
                });

                if resp.clicked_by(spec.pick.button)
                    && pickModsOk
                    && !self.boxZoomMode
                    && !(self.cadTool.activeTool == ActiveCadTool::Sketch2D && !self.cadTool.pickFaceUcsPending)
                    && !self.cadTool.pickOriginPending
                    && let Some(pos) = resp.interact_pointer_pos()
                {
                    let allowed = self.allowedPickFaces();
                    let frontHitNdcZAt = |screenPt: egui::Pos2, vp: glam::Mat4| -> Option<f32> {
                        self.pointerWorldRay(screenPt, rect)
                            .and_then(|(ro, rd)| self.topology.rayHitPoint(ro, rd, &allowed, activeSec))
                            .and_then(|(_, pt)| {
                                let clip = vp * glam::Vec3::from(pt).extend(1.0);
                                (clip.w > 1e-6).then_some(clip.z / clip.w)
                            })
                    };
                    if self.pickLocationInMeshMode {
                        let hitPt = self
                            .pointerWorldRay(pos, rect)
                            .and_then(|(ro, rd)| self.topology.rayHitPoint(ro, rd, &allowed, activeSec).map(|(_, p)| p))
                            .or_else(|| {
                                self.camera
                                    .rayIntersectTargetPlane(
                                        [pos.x, pos.y],
                                        [rect.left(), rect.top()],
                                        [rect.width(), rect.height()],
                                    )
                                    .map(|v| v.to_array())
                            });
                        if let Some(p) = hitPt {
                            self.meshSetup.locationInMesh = [p[0] as f64, p[1] as f64, p[2] as f64];
                            self.meshSetup.baseGridConfigured = true;
                            self.meshSetup.showRegionPoint = true;
                            self.meshLocCache = None;
                            self.autoWriteMeshDictsIfReady();
                            self.markCaseDirty();
                            self.pushConsoleLine(format!(
                                "Command: Picked Region Point ({:.4}, {:.4}, {:.4}) m",
                                p[0], p[1], p[2]
                            ));
                        }
                        self.pickLocationInMeshMode = false;
                    } else if self.probeMode {
                        if let Some((ro, rd)) = self.pointerWorldRay(pos, rect)
                            && let Some((fid, wpt)) = self.topology.rayHitPoint(ro, rd, &allowed, activeSec)
                        {
                            let isMesh = self.skinPatches.iter().any(|p| p.faceId == fid);
                            let label = self
                                .patches
                                .iter()
                                .chain(self.skinPatches.iter())
                                .find(|p| p.faceId == fid)
                                .map(|p| p.name.clone())
                                .unwrap_or_else(|| format!("face_{fid}"));
                            let areaM2 = self.topology.faceAreas.get(&fid).copied().unwrap_or(0.0);
                            self.probeHit = Some(ProbeHit {
                                worldPos: wpt,
                                faceId: fid,
                                label,
                                areaM2,
                                isMeshPatch: isMesh,
                            });
                        }
                    } else if self.measureMode {
                        let aspect = rect.width().max(1.0) / rect.height().max(1.0);
                        let vp = self.camera.viewProjReversedZ(aspect);
                        let frontZ = frontHitNdcZAt(pos, vp);
                        if self.selectMode == SelectMode::Edge
                            && let Some(eidx) = self.topology.pickEdge(
                                [pos.x, pos.y],
                                vp,
                                [rect.left(), rect.top()],
                                [rect.width(), rect.height()],
                                10.0,
                                &allowed,
                                activeSec,
                                frontZ,
                            )
                        {
                            let seg = self.topology.edgeSegments[eidx];
                            self.selectedEdgeIdx = Some(eidx);
                            let len = (glam::DVec3::new(seg.b[0] as f64, seg.b[1] as f64, seg.b[2] as f64)
                                - glam::DVec3::new(seg.a[0] as f64, seg.a[1] as f64, seg.a[2] as f64))
                                .length();
                            self.measureResult = Some(MeasureResult::SingleEdge {
                                a: seg.a,
                                b: seg.b,
                                length: len,
                            });
                        } else if let Some((ro, rd)) = self.pointerWorldRay(pos, rect)
                            && let Some((fid, wpt)) = self.topology.rayHitPoint(ro, rd, &allowed, activeSec)
                        {
                            if let Some((prevFid, prevPt)) = self.measurePickA.take() {
                                let pa = glam::DVec3::new(prevPt[0] as f64, prevPt[1] as f64, prevPt[2] as f64);
                                let pb = glam::DVec3::new(wpt[0] as f64, wpt[1] as f64, wpt[2] as f64);
                                let d = pb - pa;
                                let mut dist = d.length();
                                if prevFid != 0 && fid != 0 && prevFid != fid
                                    && let (Some(&na), Some(&nb)) = (
                                        self.topology.faceNormals.get(&prevFid),
                                        self.topology.faceNormals.get(&fid),
                                    )
                                {
                                    let va = glam::DVec3::new(na[0] as f64, na[1] as f64, na[2] as f64).normalize_or_zero();
                                    let vb = glam::DVec3::new(nb[0] as f64, nb[1] as f64, nb[2] as f64).normalize_or_zero();
                                    let dotN = va.dot(vb);
                                    if dotN.abs() > 0.999 {
                                        dist = d.dot(va).abs();
                                    }
                                    let ang = dotN.clamp(-1.0, 1.0).acos().to_degrees();
                                    self.measureResult = Some(MeasureResult::FaceToFace {
                                        faceA: prevFid,
                                        faceB: fid,
                                        pointA: prevPt,
                                        pointB: wpt,
                                        distance: dist,
                                        delta: [d.x, d.y, d.z],
                                        angleDeg: ang,
                                    });
                                } else {
                                    self.measureResult = Some(MeasureResult::PointToPoint {
                                        a: prevPt,
                                        b: wpt,
                                        distance: dist,
                                        delta: [d.x, d.y, d.z],
                                    });
                                }
                            } else {
                                self.measurePickA = Some((fid, wpt));
                                self.measureResult = Some(MeasureResult::SingleFace {
                                    faceId: fid,
                                    areaM2: self.topology.faceAreas.get(&fid).copied().unwrap_or(0.0),
                                    centroid: self.topology.faceCentroids.get(&fid).copied().unwrap_or(wpt),
                                    normal: self.topology.faceNormals.get(&fid).copied().unwrap_or([0.0, 0.0, 1.0]),
                                });
                            }
                        }
                    } else if self.selectMode == SelectMode::Edge {
                        let aspect = rect.width().max(1.0) / rect.height().max(1.0);
                        let vp = self.camera.viewProjReversedZ(aspect);
                        let frontZ = frontHitNdcZAt(pos, vp);
                        self.selectedEdgeIdx = self.topology.pickEdge(
                            [pos.x, pos.y],
                            vp,
                            [rect.left(), rect.top()],
                            [rect.width(), rect.height()],
                            10.0,
                            &allowed,
                            activeSec,
                            frontZ,
                        );
                        self.selectedVertexIdx = None;
                    } else if self.selectMode == SelectMode::Vertex {
                        let aspect = rect.width().max(1.0) / rect.height().max(1.0);
                        let vp = self.camera.viewProjReversedZ(aspect);
                        let frontZ = frontHitNdcZAt(pos, vp);
                        self.selectedVertexIdx = self.topology.pickVertex(
                            [pos.x, pos.y],
                            vp,
                            [rect.left(), rect.top()],
                            [rect.width(), rect.height()],
                            12.0,
                            &allowed,
                            activeSec,
                            frontZ,
                        );
                        self.selectedEdgeIdx = None;
                    } else if !(self.cadTool.activeTool == ActiveCadTool::Pull && self.cadTool.hoveredEdgeIdx.is_some()) {
                        self.selectedEdgeIdx = None;
                        self.selectedVertexIdx = None;
                        if let Some((ro, rd)) = self.pointerWorldRay(pos, rect) {
                            let hits = self.topology.rayDepthPeel(ro, rd, &allowed, activeSec);
                            if hits.len() > 1 {
                                self.depthPeelHits = hits;
                                self.depthPeelCursor = 0;
                            } else {
                                self.depthPeelHits.clear();
                            }
                            if let Some((hitFid, hitPt)) = self.topology.rayHitPoint(ro, rd, &allowed, activeSec)
                                && matches!(self.cadTool.activeTool, ActiveCadTool::Pull | ActiveCadTool::Move)
                            {
                                self.selectedFace = hitFid;
                                self.pendingFacePickPoint = Some((
                                    hitFid,
                                    [hitPt[0] as f64, hitPt[1] as f64, hitPt[2] as f64],
                                ));
                            }
                        }
                        let lx = ((pos.x - rect.left()) * ppp).round().clamp(0.0, (vpW - 1) as f32) as u32;
                        let ly = ((pos.y - rect.top()) * ppp).round().clamp(0.0, (vpH - 1) as f32) as u32;
                        self.pendingPickOp = if mods.shift {
                            1
                        } else if mods.ctrl && spec.pickAllowsSelectionMods {
                            2
                        } else {
                            0
                        };
                        if let Ok(mut shared) = self.gpuShared.lock() {
                            shared.pickRequest = Some([lx, ly]);
                        }
                        ctx.request_repaint();
                    }
                }

                self.lastViewportPx = [vpW, vpH];
                let (secPlanes, secPlaneCount) = self.packSectionUniforms();
                let (bmin, bmax) = self.activeFitBbox();
                let bboxCenter = [
                    0.5 * (bmin[0] + bmax[0]),
                    0.5 * (bmin[1] + bmax[1]),
                    0.5 * (bmin[2] + bmax[2]),
                ];
                let bboxRadius = glam::Vec3::new(
                    bmax[0] - bmin[0],
                    bmax[1] - bmin[1],
                    bmax[2] - bmin[2],
                )
                .length()
                .max(0.5)
                    * 0.5;
                let mut facePullDragActive = false;
                if self.cadTool.activeTool == ActiveCadTool::Pull
                    && self.selectedFace != 0
                    && self.cadTool.selectedEdgeIndices.is_empty()
                    && (self.isTargetBodySurface()
                        || self.cadTool.pullOpts.kind == crate::cadToolState::PullKind::OffsetSolid)
                    && self.cadTool.hoveredEdgeIdx.is_none()
                    && !isPanning
                    && !isZoomDragging
                    && !isOrbiting
                    && !self.cadTool.gizmo.dragging
                    && resp.drag_started_by(spec.pick.button)
                    && let Some(pos) = resp.interact_pointer_pos()
                    && let Some((ro, rd)) = self.pointerWorldRay(pos, rect)
                    && let Some((hitFid, _)) = self.topology.rayHitPoint(ro, rd, &self.allowedPickFaces(), activeSec)
                    && hitFid == self.selectedFace
                {
                    let (bminP, bmaxP) = self.activeFitBbox();
                    let (ancP, nrmP, _) = crate::ui::cadToolHud::resolvePullAnchorAndNormal(
                        &self.cadTool,
                        self.selectedFace,
                        &self.topology,
                        bminP,
                        bmaxP,
                    );
                    self.beginLiveDragBaseSnapshot();
                    self.cadTool.gizmo.activeAxis = Some(3);
                    self.cadTool.gizmo.dragging = true;
                    self.cadTool.gizmo.dragStartValue = self.cadTool.pullOpts.distanceM;
                    self.cadTool.gizmo.rawDragVal = self.cadTool.pullOpts.distanceM;
                    if let Some(t0) = crate::ui::cadToolHud::projectRayOntoAxis3d(
                        &self.camera,
                        rect,
                        [pos.x, pos.y],
                        glam::Vec3::from(ancP),
                        glam::Vec3::from(nrmP),
                    ) {
                        self.cadTool.gizmo.dragStartParam = t0;
                        self.cadTool.gizmo.dragHasStartParam = true;
                    } else {
                        self.cadTool.gizmo.dragHasStartParam = false;
                    }
                    facePullDragActive = true;
                    interacting = true;
                } else if self.cadTool.activeTool == ActiveCadTool::Pull
                    && self.cadTool.gizmo.dragging
                    && self.cadTool.gizmo.activeAxis == Some(3)
                    && self.cadTool.gizmo.liveBaseCaptured
                    && resp.dragged_by(spec.pick.button)
                    && let Some(pos) = resp.interact_pointer_pos()
                {
                    let baseOrig = glam::Vec3::from(self.cadTool.gizmo.liveBaseAnchorWorld);
                    let dir3 = glam::Vec3::new(
                        self.cadTool.gizmo.liveBaseNormal[0] as f32,
                        self.cadTool.gizmo.liveBaseNormal[1] as f32,
                        self.cadTool.gizmo.liveBaseNormal[2] as f32,
                    );
                    let (bminP, bmaxP) = self.activeFitBbox();
                    let diagP = (glam::Vec3::from(bmaxP) - glam::Vec3::from(bminP)).length().max(0.25);
                    let step = crate::ui::cadToolHud::niceSnapStep(diagP, ctx.input(|i| i.modifiers.shift));
                    if self.cadTool.gizmo.dragHasStartParam
                        && let Some(tNow) = crate::ui::cadToolHud::projectRayOntoAxis3d(
                            &self.camera,
                            rect,
                            [pos.x, pos.y],
                            baseOrig,
                            dir3,
                        )
                    {
                        let nextVal = ((self.cadTool.gizmo.dragStartValue + (tNow - self.cadTool.gizmo.dragStartParam)) / step).round() * step;
                        if (nextVal - self.cadTool.gizmo.rawDragVal).abs() > 1e-6 {
                            self.cadTool.gizmo.rawDragVal = nextVal;
                            self.cadTool.pullOpts.distanceM = nextVal;
                            self.requestLiveCadUpdate();
                        }
                    }
                    facePullDragActive = true;
                    interacting = true;
                } else if self.cadTool.activeTool == ActiveCadTool::Pull
                    && self.cadTool.gizmo.dragging
                    && self.cadTool.gizmo.activeAxis == Some(3)
                    && resp.drag_stopped_by(spec.pick.button)
                {
                    self.cadTool.gizmo.dragging = false;
                    self.cadTool.gizmo.dragHasStartParam = false;
                    self.commitLiveCadOp();
                    facePullDragActive = true;
                }
                if facePullDragActive {
                    self.boxDragStart = None;
                    self.boxDragCurrent = None;
                }
                let cb = ViewportPaintCallback {
                    shared: Arc::clone(&self.gpuShared),
                    camera: self.camera,
                    sectionPlanes: secPlanes,
                    sectionPlaneCount: secPlaneCount,
                    sliceOverlayFaceId: if self.crinkleFaceId > 0 { self.crinkleFaceId } else { 900_500 },
                    bboxCenter,
                    bboxRadius,
                    displayMode: self.displayMode,
                    selectedFace: self.selectedFace,
                    hoveredFace: self.hoveredFace,
                    darkMode: self.settings.darkMode,
                    showGrid: self.showGrid,
                    showOriginTriad: self.showOriginTriad,
                    showCad: self.showCad && !self.historyCadHidden,
                    showSkinMesh: self.showSkinMesh,
                    skinWireframeOnly: self.skinWireframeOnly,
                    showCadEdgesOverMesh: self.showCadEdgesOverMesh,
                    showOnlyCutLayer: self.showOnlyCutLayer,
                    hasTranslucent: !self.translucentFaces.is_empty(),
                    pickThroughTranslucent: self.pickThroughXray,
                    sliceOverlayActive: !self.sectionDragging && self.sliceBusyStarted.is_none() && self.engineMeshLoaded,
                    crinkleActive: self.crinkleMode && !self.sectionDragging && self.engineMeshLoaded,
                    viewportPx: [vpW, vpH],
                    interacting: interacting || self.cadTool.gizmo.dragging,
                    msaaSamples: if self.gpuDiag.supportsMsaa4 {
                        self.settings.graphics.msaaSamples
                    } else {
                        1
                    },
                    renderScale: self.settings.graphics.renderScale,
                    interactiveScaleDrop: self.settings.graphics.interactiveScaleDrop,
                    interactiveEdgeMode: self.settings.graphics.interactiveEdgeMode.code(),
                    edgeHideThreshold: self.settings.graphics.edgeHideThreshold,
                    fastFlatLighting: self.settings.graphics.lightingMode == LightingMode::FastFlat,
                    ucsOrigin: [
                        self.cadTool.compass.origin[0] as f32,
                        self.cadTool.compass.origin[1] as f32,
                        self.cadTool.compass.origin[2] as f32,
                    ],
                    ucsX: [
                        self.cadTool.compass.xAxis[0] as f32,
                        self.cadTool.compass.xAxis[1] as f32,
                        self.cadTool.compass.xAxis[2] as f32,
                    ],
                    ucsY: [
                        self.cadTool.compass.yAxis[0] as f32,
                        self.cadTool.compass.yAxis[1] as f32,
                        self.cadTool.compass.yAxis[2] as f32,
                    ],
                    ucsZ: [
                        self.cadTool.compass.zAxis[0] as f32,
                        self.cadTool.compass.zAxis[1] as f32,
                        self.cadTool.compass.zAxis[2] as f32,
                    ],
                    ucsIsWorld: self.cadTool.compass.isWorld(),
                };
                ui.painter().add(egui_wgpu::Callback::new_paint_callback(rect, cb));

                if let (Some(a), Some(b)) = (self.boxDragStart, self.boxDragCurrent) {
                    paintMarqueeBox(ui.painter(), a, b);
                }

                self.cadTool.liveDim.committedThisFrame = false;
                let sketchInteractive = (self.cadTool.activeTool == ActiveCadTool::Sketch2D
                    && !self.cadTool.pickFaceUcsPending)
                    || self.cadTool.pickOriginPending;
                if sketchInteractive {
                    if let Some(pos) = resp.hover_pos() {
                        let (altDown, shiftDown) = ctx.input(|i| (i.modifiers.alt, i.modifiers.shift));
                        let snapRadiusPx =
                            (UiMetrics::forCtx(&ctx, UiDensity::Inline).ctrlH * 0.5).clamp(10.0, 16.0);
                        let allowedFaces = self.allowedPickFaces();
                        let slicePlane = (self.cadTool.activeTool == ActiveCadTool::Sketch2D
                            && self.cadTool.sketchOpts.sliceModel)
                            .then_some((self.cadTool.compass.origin, self.cadTool.compass.zAxis));
                        if self.cadTool.pickOriginPending {
                            self.cadTool.sketchSession.hoverSnap = OsnapEngine::resolvePickOrigin3D(
                                &self.camera,
                                rect,
                                [pos.x, pos.y],
                                &self.cadTool.compass,
                                &self.topology,
                                &allowedFaces,
                                slicePlane,
                                snapRadiusPx,
                            );
                            self.cadTool.sketchSession.alignGuideU = None;
                            self.cadTool.sketchSession.alignGuideV = None;
                        } else if !self.cadTool.liveDim.frozen {
                            let res = OsnapEngine::resolveSnap(
                                &self.camera,
                                rect,
                                [pos.x, pos.y],
                                &self.cadTool.compass,
                                &self.cadTool.osnap,
                                &self.cadTool.sketchSession.entities,
                                &self.cadTool.sketchSession.draftPts,
                                &self.topology,
                                &allowedFaces,
                                slicePlane,
                                snapRadiusPx,
                                altDown,
                                shiftDown,
                            );
                            let mut hitOpt = res.hit;
                            if let Some(ref mut hit) = hitOpt
                                && let Some(&anchor) = self.cadTool.sketchSession.draftPts.last()
                            {
                                let l0 = self.cadTool.liveDim.lockedVal0;
                                let l1 = self.cadTool.liveDim.lockedVal1;
                                if l0.is_some() || l1.is_some() {
                                    let du = hit.uv[0] - anchor[0];
                                    let dv = hit.uv[1] - anchor[1];
                                    let nextUv = match self.cadTool.sketchOpts.shape {
                                        crate::cadToolState::SketchShapeKind::Line => {
                                            let curLen = du.hypot(dv).max(1e-4);
                                            let curAng = dv.atan2(du);
                                            let lenM = l0.unwrap_or(curLen);
                                            let angRad = l1.map(|d| d.to_radians()).unwrap_or(curAng);
                                            [anchor[0] + lenM * angRad.cos(), anchor[1] + lenM * angRad.sin()]
                                        }
                                        crate::cadToolState::SketchShapeKind::Rectangle
                                        | crate::cadToolState::SketchShapeKind::Ellipse => {
                                            let su = if du < 0.0 { -1.0 } else { 1.0 };
                                            let sv = if dv < 0.0 { -1.0 } else { 1.0 };
                                            let nu = l0.map(|w| if w < 0.0 { anchor[0] + w } else { anchor[0] + su * w }).unwrap_or(hit.uv[0]);
                                            let nv = l1.map(|h| if h < 0.0 { anchor[1] + h } else { anchor[1] + sv * h }).unwrap_or(hit.uv[1]);
                                            [nu, nv]
                                        }
                                        crate::cadToolState::SketchShapeKind::Circle
                                        | crate::cadToolState::SketchShapeKind::Polygon => {
                                            let r = l0.unwrap_or_else(|| du.hypot(dv).max(1e-4));
                                            let d = du.hypot(dv);
                                            let (ux, uy) = if d > 1e-6 { (du / d, dv / d) } else { (1.0, 0.0) };
                                            [anchor[0] + ux * r, anchor[1] + uy * r]
                                        }
                                        _ => hit.uv,
                                    };
                                    hit.uv = nextUv;
                                    hit.world = self.cadTool.compass.localToWorld(nextUv[0], nextUv[1]);
                                    let aspect = (rect.width() / rect.height()).max(0.01);
                                    let vpMat = self.camera.viewProjReversedZ(aspect);
                                    if let Some(sp) = OrbitCamera::projectWithViewProj(
                                        glam::Vec3::new(hit.world[0] as f32, hit.world[1] as f32, hit.world[2] as f32),
                                        vpMat,
                                        [rect.left(), rect.top()],
                                        [rect.width(), rect.height()],
                                    ) {
                                        hit.screenPos = sp;
                                    }
                                }
                            }
                            self.cadTool.sketchSession.hoverSnap = hitOpt;
                            self.cadTool.sketchSession.alignGuideU = res.alignGuideU;
                            self.cadTool.sketchSession.alignGuideV = res.alignGuideV;
                        }
                    } else if !self.cadTool.liveDim.active {
                        self.cadTool.sketchSession.hoverSnap = None;
                        self.cadTool.sketchSession.alignGuideU = None;
                        self.cadTool.sketchSession.alignGuideV = None;
                    }
                    if self.cadTool.activeTool == ActiveCadTool::Sketch2D
                        && resp.double_clicked_by(egui::PointerButton::Primary)
                    {
                        if self.cadTool.sketchOpts.shape == crate::cadToolState::SketchShapeKind::Spline
                            && self.cadTool.sketchSession.draftPts.len() >= 2
                        {
                            self.commitActiveSplineDraft();
                        } else {
                            self.cadTool.sketchSession.draftPts.clear();
                            self.cadTool.liveDim.clear();
                        }
                    } else if resp.clicked_by(egui::PointerButton::Primary)
                        && let Some(hit) = self.cadTool.sketchSession.hoverSnap
                    {
                        if self.cadTool.pickOriginPending {
                            self.cadTool.compass.moveOrigin(hit.world);
                            self.cadTool.resetCompassBase();
                            self.cadTool.pickOriginPending = false;
                            self.syncToolsWithCompass();
                            self.pushConsoleLine(format!(
                                "Compass: Origin moved to ({:.3}, {:.3}, {:.3}) m",
                                hit.world[0], hit.world[1], hit.world[2]
                            ));
                        } else if self.cadTool.activeTool == ActiveCadTool::Sketch2D {
                            self.commitSketchPoint(hit.uv);
                            self.cadTool.liveDim.clear();
                        }
                    }
                    if self.cadTool.activeTool == ActiveCadTool::Sketch2D
                        && !ctx.egui_wants_keyboard_input()
                    {
                        let toggleConst = ctx.input(|i| {
                            !i.modifiers.ctrl && !i.modifiers.alt && i.key_pressed(egui::Key::X)
                        });
                        if toggleConst {
                            self.cadTool.sketchOpts.construction = !self.cadTool.sketchOpts.construction;
                            self.pushConsoleLine(format!(
                                "Sketch 2D: Construction mode {}",
                                if self.cadTool.sketchOpts.construction { "ON" } else { "OFF" }
                            ));
                        }
                        if !self.cadTool.sketchSession.draftPts.is_empty() {
                            let (typed, back, enter) = ctx.input(|i| {
                                let mut s = String::new();
                                for ev in &i.events {
                                    if let egui::Event::Text(t) = ev {
                                        for ch in t.chars() {
                                            if ch.is_ascii_digit() || ch == '.' || ch == '-' {
                                                s.push(ch);
                                            }
                                        }
                                    }
                                }
                                (
                                    s,
                                    i.key_pressed(egui::Key::Backspace),
                                    i.key_pressed(egui::Key::Enter),
                                )
                            });
                            let shape = self.cadTool.sketchOpts.shape;
                            let isDual = matches!(
                                shape,
                                crate::cadToolState::SketchShapeKind::Rectangle
                                    | crate::cadToolState::SketchShapeKind::Ellipse
                                    | crate::cadToolState::SketchShapeKind::Line
                            );
                            let shapeLabel = match shape {
                                crate::cadToolState::SketchShapeKind::Rectangle => "W =",
                                crate::cadToolState::SketchShapeKind::Ellipse => "Rx =",
                                crate::cadToolState::SketchShapeKind::Circle
                                | crate::cadToolState::SketchShapeKind::Polygon => "R =",
                                _ => "L =",
                            };
                            if cadSpacePressed {
                                self.cadTool.liveDim.active = true;
                                self.cadTool.liveDim.frozen = true;
                                self.cadTool.liveDim.label = shapeLabel.into();
                                if let Some(&anchor) = self.cadTool.sketchSession.draftPts.last()
                                    && let Some(hit) = self.cadTool.sketchSession.hoverSnap
                                {
                                    let du = hit.uv[0] - anchor[0];
                                    let dv = hit.uv[1] - anchor[1];
                                    match shape {
                                        crate::cadToolState::SketchShapeKind::Line => {
                                            self.cadTool.liveDim.buffer = format!("{:.3}", du.hypot(dv));
                                            self.cadTool.liveDim.bufferSecondary = format!("{:.1}", dv.atan2(du).to_degrees());
                                        }
                                        crate::cadToolState::SketchShapeKind::Rectangle
                                        | crate::cadToolState::SketchShapeKind::Ellipse => {
                                            self.cadTool.liveDim.buffer = format!("{:.3}", du);
                                            self.cadTool.liveDim.bufferSecondary = format!("{:.3}", dv);
                                        }
                                        _ => {
                                            self.cadTool.liveDim.buffer = format!("{:.3}", du.hypot(dv));
                                        }
                                    }
                                }
                            }
                            if cadTabPressed && isDual {
                                self.cadTool.liveDim.active = true;
                                if self.cadTool.liveDim.label.is_empty() {
                                    self.cadTool.liveDim.label = shapeLabel.into();
                                }
                                if self.cadTool.liveDim.activeField == 0 {
                                    if let Ok(v) = self.cadTool.liveDim.buffer.trim().parse::<f64>()
                                        && v.is_finite()
                                        && v.abs() > 1e-6
                                    {
                                        self.cadTool.liveDim.lockedVal0 = Some(v);
                                    }
                                    self.cadTool.liveDim.activeField = 1;
                                    self.cadTool.liveDim.lockedVal1 = None;
                                } else {
                                    if let Ok(v) = self.cadTool.liveDim.bufferSecondary.trim().parse::<f64>()
                                        && v.is_finite()
                                    {
                                        self.cadTool.liveDim.lockedVal1 = Some(v);
                                    }
                                    self.cadTool.liveDim.activeField = 0;
                                    self.cadTool.liveDim.lockedVal0 = None;
                                }
                            }
                            if !typed.is_empty() {
                                self.cadTool.liveDim.active = true;
                                self.cadTool.liveDim.label = shapeLabel.into();
                                if self.cadTool.liveDim.activeField == 0 || !isDual {
                                    if self.cadTool.liveDim.frozen && !self.cadTool.liveDim.buffer.is_empty() {
                                        self.cadTool.liveDim.buffer.clear();
                                        self.cadTool.liveDim.frozen = false;
                                    }
                                    self.cadTool.liveDim.buffer.push_str(&typed);
                                } else {
                                    if self.cadTool.liveDim.frozen && !self.cadTool.liveDim.bufferSecondary.is_empty() {
                                        self.cadTool.liveDim.bufferSecondary.clear();
                                        self.cadTool.liveDim.frozen = false;
                                    }
                                    self.cadTool.liveDim.bufferSecondary.push_str(&typed);
                                }
                            }
                            if back && self.cadTool.liveDim.active {
                                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace));
                                if self.cadTool.liveDim.activeField == 0 || !isDual {
                                    self.cadTool.liveDim.buffer.pop();
                                } else {
                                    self.cadTool.liveDim.bufferSecondary.pop();
                                }
                                if self.cadTool.liveDim.buffer.is_empty()
                                    && self.cadTool.liveDim.bufferSecondary.is_empty()
                                    && self.cadTool.liveDim.lockedVal0.is_none()
                                    && self.cadTool.liveDim.lockedVal1.is_none()
                                {
                                    self.cadTool.liveDim.active = false;
                                    self.cadTool.liveDim.activeField = 0;
                                    self.cadTool.liveDim.frozen = false;
                                }
                            }
                            if enter && self.cadTool.liveDim.active {
                                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                                self.cadTool.liveDim.committedThisFrame = true;
                                if let Some(&anchor) = self.cadTool.sketchSession.draftPts.last() {
                                    let (dx, dy) = if let Some(hit) = self.cadTool.sketchSession.hoverSnap {
                                        (hit.uv[0] - anchor[0], hit.uv[1] - anchor[1])
                                    } else {
                                        (1.0, 0.0)
                                    };
                                    let p0 = self
                                        .cadTool
                                        .liveDim
                                        .buffer
                                        .trim()
                                        .parse::<f64>()
                                        .ok()
                                        .or(self.cadTool.liveDim.lockedVal0);
                                    let p1 = self
                                        .cadTool
                                        .liveDim
                                        .bufferSecondary
                                        .trim()
                                        .parse::<f64>()
                                        .ok()
                                        .or(self.cadTool.liveDim.lockedVal1);
                                    match shape {
                                        crate::cadToolState::SketchShapeKind::Rectangle
                                        | crate::cadToolState::SketchShapeKind::Ellipse => {
                                            let signU = if dx < 0.0 { -1.0 } else { 1.0 };
                                            let signV = if dy < 0.0 { -1.0 } else { 1.0 };
                                            let wVal = p0
                                                .filter(|v| v.abs() > 1e-6)
                                                .map(|v| if v < 0.0 { v } else { signU * v })
                                                .unwrap_or_else(|| signU * dx.abs().max(1e-4));
                                            let hVal = p1
                                                .filter(|v| v.abs() > 1e-6)
                                                .map(|v| if v < 0.0 { v } else { signV * v })
                                                .unwrap_or_else(|| {
                                                    if dy.abs() > 1e-5 {
                                                        signV * dy.abs()
                                                    } else {
                                                        signV * wVal.abs()
                                                    }
                                                });
                                            self.commitSketchPoint([anchor[0] + wVal, anchor[1] + hVal]);
                                        }
                                        crate::cadToolState::SketchShapeKind::Line => {
                                            let curLen = dx.hypot(dy).max(1e-4);
                                            let curAng = dy.atan2(dx);
                                            let lenM = p0.filter(|v| v.abs() > 1e-6).unwrap_or(curLen);
                                            let angRad = p1.map(|deg| deg.to_radians()).unwrap_or(curAng);
                                            self.commitSketchPoint([
                                                anchor[0] + lenM * angRad.cos(),
                                                anchor[1] + lenM * angRad.sin(),
                                            ]);
                                        }
                                        _ => {
                                            if let Some(lenM) = p0 && lenM.abs() > 1e-6 {
                                                let d = dx.hypot(dy);
                                                let (du, dv) = if d > 1e-6 { (dx / d, dy / d) } else { (1.0, 0.0) };
                                                self.commitSketchPoint([anchor[0] + du * lenM, anchor[1] + dv * lenM]);
                                            }
                                        }
                                    }
                                }
                                self.cadTool.liveDim.clear();
                            } else if enter
                                && !self.cadTool.liveDim.active
                                && shape == crate::cadToolState::SketchShapeKind::Line
                                && !self.cadTool.sketchSession.draftPts.is_empty()
                            {
                                ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                                self.cadTool.liveDim.committedThisFrame = true;
                                self.cadTool.sketchSession.draftPts.clear();
                                self.cadTool.liveDim.clear();
                            }
                        }
                    }
                } else {
                    self.cadTool.sketchSession.hoverSnap = None;
                    self.cadTool.sketchSession.alignGuideU = None;
                    self.cadTool.sketchSession.alignGuideV = None;
                }

                if matches!(
                    self.cadTool.activeTool,
                    ActiveCadTool::Pull
                        | ActiveCadTool::Move
                        | ActiveCadTool::Revolve
                        | ActiveCadTool::ShellOffset
                ) && !ctx.egui_wants_keyboard_input()
                {
                    if cadSpacePressed {
                        self.cadTool.liveDim.active = true;
                        self.cadTool.liveDim.frozen = true;
                        match self.cadTool.activeTool {
                            ActiveCadTool::Pull => {
                                self.cadTool.liveDim.label = match self.cadTool.pullOpts.kind {
                                    crate::cadToolState::PullKind::OffsetSolid => "D =".into(),
                                    crate::cadToolState::PullKind::Fillet => "R =".into(),
                                    crate::cadToolState::PullKind::Chamfer => "C =".into(),
                                };
                                self.cadTool.liveDim.buffer = format!("{:.4}", self.cadTool.pullOpts.distanceM);
                            }
                            ActiveCadTool::Move => {
                                if self.cadTool.moveOpts.kind == crate::cadToolState::MoveKind::Rotate {
                                    self.cadTool.liveDim.label = "θ =".into();
                                    self.cadTool.liveDim.buffer = format!("{:.1}", self.cadTool.moveOpts.angleDeg);
                                } else {
                                    self.cadTool.liveDim.label = "D =".into();
                                    self.cadTool.liveDim.buffer = format!("{:.4}", self.cadTool.moveOpts.distanceM);
                                }
                            }
                            ActiveCadTool::Revolve => {
                                self.cadTool.liveDim.label = "θ =".into();
                                self.cadTool.liveDim.buffer = format!("{:.1}", self.cadTool.sketchOpts.revolveAngleDeg);
                            }
                            ActiveCadTool::ShellOffset => {
                                self.cadTool.liveDim.label = "t =".into();
                                self.cadTool.liveDim.buffer = format!("{:.4}", self.cadTool.shellOpts.thicknessM);
                            }
                            _ => {}
                        }
                    }
                    if cadTabPressed {
                        self.cadTool.liveDim.active = true;
                        self.cadTool.liveDim.activeField = 1 - self.cadTool.liveDim.activeField;
                        if self.cadTool.activeTool == ActiveCadTool::Move {
                            if self.cadTool.liveDim.activeField == 0 {
                                self.cadTool.moveOpts.kind = crate::cadToolState::MoveKind::Translate;
                                self.cadTool.liveDim.label = "D =".into();
                                self.cadTool.liveDim.buffer = format!("{:.4}", self.cadTool.moveOpts.distanceM);
                            } else {
                                self.cadTool.moveOpts.kind = crate::cadToolState::MoveKind::Rotate;
                                self.cadTool.liveDim.label = "θ =".into();
                                self.cadTool.liveDim.buffer = format!("{:.1}", self.cadTool.moveOpts.angleDeg);
                            }
                        } else if self.cadTool.activeTool == ActiveCadTool::Pull {
                            if self.cadTool.selectedEdgeIndices.is_empty() {
                                self.cadTool.pullOpts.kind = match self.cadTool.pullOpts.kind {
                                    crate::cadToolState::PullKind::OffsetSolid => crate::cadToolState::PullKind::Fillet,
                                    _ => crate::cadToolState::PullKind::OffsetSolid,
                                };
                            } else {
                                self.cadTool.pullOpts.kind = match self.cadTool.pullOpts.kind {
                                    crate::cadToolState::PullKind::Chamfer => crate::cadToolState::PullKind::Fillet,
                                    _ => crate::cadToolState::PullKind::Chamfer,
                                };
                            }
                            self.cadTool.liveDim.label = match self.cadTool.pullOpts.kind {
                                crate::cadToolState::PullKind::OffsetSolid => "D =".into(),
                                crate::cadToolState::PullKind::Fillet => "R =".into(),
                                crate::cadToolState::PullKind::Chamfer => "C =".into(),
                            };
                            self.cadTool.liveDim.buffer = format!("{:.4}", self.cadTool.pullOpts.distanceM);
                        }
                    }
                    if self.cadTool.liveDim.active {
                        let (typed3d, back3d, enter3d) = ctx.input(|i| {
                            let mut s = String::new();
                            for ev in &i.events {
                                if let egui::Event::Text(t) = ev {
                                    for ch in t.chars() {
                                        if ch.is_ascii_digit() || ch == '.' || ch == '-' {
                                            s.push(ch);
                                        }
                                    }
                                }
                            }
                            (s, i.key_pressed(egui::Key::Backspace), i.key_pressed(egui::Key::Enter))
                        });
                        if !typed3d.is_empty() {
                            if self.cadTool.liveDim.frozen {
                                self.cadTool.liveDim.buffer.clear();
                                self.cadTool.liveDim.frozen = false;
                            }
                            self.cadTool.liveDim.buffer.push_str(&typed3d);
                        }
                        if back3d {
                            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace));
                            self.cadTool.liveDim.buffer.pop();
                        }
                        if enter3d {
                            ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                            self.cadTool.liveDim.committedThisFrame = true;
                            if let Ok(val) = self.cadTool.liveDim.buffer.trim().parse::<f64>()
                                && val.is_finite()
                            {
                                match self.cadTool.activeTool {
                                    ActiveCadTool::Pull => {
                                        let isFilletOrChamfer = self.cadTool.pullOpts.kind
                                            != crate::cadToolState::PullKind::OffsetSolid
                                            || !self.cadTool.selectedEdgeIndices.is_empty();
                                        self.cadTool.pullOpts.distanceM = if isFilletOrChamfer {
                                            val.abs()
                                        } else {
                                            val
                                        };
                                        self.requestLiveCadUpdate();
                                    }
                                    ActiveCadTool::Move => {
                                        if self.cadTool.moveOpts.kind == crate::cadToolState::MoveKind::Rotate {
                                            self.cadTool.moveOpts.angleDeg = val;
                                        } else {
                                            self.cadTool.moveOpts.distanceM = val;
                                        }
                                        self.requestLiveCadUpdate();
                                    }
                                    ActiveCadTool::Revolve => {
                                        self.cadTool.sketchOpts.revolveAngleDeg = val.clamp(1.0, 360.0);
                                    }
                                    ActiveCadTool::ShellOffset => {
                                        self.cadTool.shellOpts.thicknessM = val;
                                        self.requestLiveCadUpdate();
                                    }
                                    _ => {}
                                }
                            }
                            self.cadTool.liveDim.clear();
                        }
                    }
                }

                if self.cadTool.pickFaceUcsPending && self.selectedFace != 0 {
                    self.alignCompassToPickedFace(self.selectedFace);
                }

                let pctx = ToolPaletteContext {
                    activeTool: self.cadTool.activeTool,
                    moveKind: self.cadTool.moveOpts.kind,
                    sketchShape: self.cadTool.sketchOpts.shape,
                    sketchSubOp: self.cadTool.sketchOpts.subOp,
                    boxSelectMode: self.cadTool.boxSelectMode,
                    pickOriginPending: self.cadTool.pickOriginPending,
                    pickFaceUcsPending: self.cadTool.pickFaceUcsPending,
                    compass: &self.cadTool.compass,
                    caseBrowserOpen: self.showCaseBrowser,
                    gridCols: self.settings.paletteGridCols,
                    maxVisibleRows: self.settings.paletteMaxVisibleRows,
                };
                if let Some(act) = showToolPalette(
                    &ctx,
                    rect,
                    tokens,
                    &mut self.toolPalette,
                    &pctx,
                ) {
                    self.handleToolAction(act);
                }
                if !self.toolPalette.open {
                    self.activeDock = None;
                } else {
                    self.activeDock = Some(self.toolPalette.activeTab.toWorkspaceTab());
                }

                if self.showBcBadges && !self.bcBadgesCache.is_empty() {
                    let onlyCutActive = self.showOnlyCutLayer
                        && self.crinkleMode
                        && self.section.enabled
                        && self.sliceBusyStarted.is_none();
                    let hideMeshBadges = !self.showSkinMesh || onlyCutActive;
                    let hideCadBadges = !self.showCad || self.historyCadHidden || onlyCutActive;
                    let badgeEv = showBcBadges(
                        &ctx,
                        rect,
                        tokens,
                        &self.camera,
                        &self.bcBadgesCache,
                        &secPlanes[..secPlaneCount as usize],
                        hideMeshBadges,
                        hideCadBadges,
                    );
                    if let Some(gid) = badgeEv.clickedGroupId {
                        self.selectedMeshPatch = None;
                        self.selectGroup(gid);
                        self.openInspectorWindow(InspectorTarget::NamedGroup(gid));
                        paletteDirty = true;
                    }
                    if let Some(mpId) = badgeEv.clickedMeshPatchId {
                        self.selectedMeshPatch = Some(mpId);
                        self.selectedGroup = None;
                        self.openInspectorWindow(InspectorTarget::MeshPatch(mpId));
                        if let Some(fid) = self
                            .meshObject
                            .as_ref()
                            .and_then(|m| m.patches.iter().find(|p| p.id == mpId))
                            .and_then(|p| p.faceId)
                        {
                            self.selectedFaces.clear();
                            self.selectedFaces.insert(fid);
                            self.selectedFace = fid;
                        }
                        paletteDirty = true;
                    }
                    if let Some(hgid) = badgeEv.hoveredGroupId {
                        if let Some(g) = self.namedGroups.iter().find(|g| g.id == hgid) {
                            for &fid in &g.faceIds {
                                self.hoveredFaces.insert(fid);
                            }
                        } else if let Some(fid) = self
                            .meshObject
                            .as_ref()
                            .and_then(|m| m.patches.iter().find(|p| p.id == hgid))
                            .and_then(|p| p.faceId)
                        {
                            self.hoveredFaces.insert(fid);
                        }
                    }
                }

                if self.quickNamedPatch.open {
                    let selArea: f64 = self
                        .patches
                        .iter()
                        .filter(|p| self.selectedFaces.contains(&p.faceId))
                        .map(|p| p.areaM2)
                        .sum();
                    let existingNames: Vec<String> =
                        self.namedGroups.iter().map(|g| g.name.clone()).collect();
                    let quickTop = 12.0;
                    if let QuickNamedPatchOutcome::Confirmed { name, roleId } =
                        showQuickNamedPatchPopup(
                            &ctx,
                            rect,
                            tokens,
                            quickTop,
                            &mut self.quickNamedPatch,
                            &self.schema,
                            self.selectedFaces.len(),
                            selArea,
                            &existingNames,
                        )
                    {
                        match NamedPatchManager::createOrAppendGroup(
                            &mut self.namedGroups,
                            &name,
                            &roleId,
                            &self.selectedFaces,
                            &self.topology,
                            &self.schema,
                        ) {
                            Ok((gid, appended)) => {
                                self.selectGroup(gid);
                                self.syncPaletteToGpu();
                                self.refreshValidationAndBadges();
                                paletteDirty = true;
                                let faceCount = self
                                    .namedGroups
                                    .iter()
                                    .find(|g| g.id == gid)
                                    .map(|g| g.faceIds.len())
                                    .unwrap_or(0);
                                let actionLbl = if appended { "Appended" } else { "Created" };
                                self.pushConsoleLine(format!(
                                    "Command: {actionLbl} Named Patch '{name}' ({faceCount} faces)"
                                ));
                            }
                            Err(e) => {
                                self.pushConsoleLine(format!(
                                    "Command: Failed Named Patch '{name}': {e}"
                                ));
                            }
                        }
                    }
                }

                let mut hoverBlockMeshRow = false;
                let mut hoverLocationRow = false;
                let mut treeLocInside = None;
                if self.showTree {
                    let unassignedCount =
                        NamedPatchManager::unassignedFaces(&self.patches, &self.namedGroups)
                            .len();
                    treeLocInside = if self.treeState.meshOpen
                        && self.meshSetup.mesher.canonical() == MesherKind::SnappyHexMesh
                    {
                        self.locationInsideCadCached()
                    } else {
                        None
                    };
                    let hasBmPoly = self.hasPolyMeshFilesOnDisk();
                    let meshCtx = MeshTreeContext {
                        hasCaseDir: self.activeCaseDir.is_some(),
                        locationInsideCad: treeLocInside,
                        hasBlockMeshPoly: self.blockMeshFresh && hasBmPoly,
                        blockMeshOutdated: !self.blockMeshFresh && hasBmPoly,
                        meshLoadPending: self.meshLoadPending,
                        hasPolyMesh: hasBmPoly,
                        meshStaleVsCad: self.meshStaleVsCad,
                        meshDiskOutdated: self.meshDiskOutdated,
                        decompStale: self.decompStale,
                        hasProcessorDirs: self.hasProcessorDirs,
                        hasPrevCadCache: !self.caseIntegrity.prevSourceHash.is_empty(),
                        prevCadName: self.caseIntegrity.prevSourceName.clone(),
                    };
                    let tev = showFloatingTree(
                        &ctx,
                        rect,
                        tokens,
                        &self.projectName,
                        &mut self.bodies,
                        &mut self.patches,
                        &mut self.namedGroups,
                        unassignedCount,
                        self.selectedFace,
                        self.selectedGroup,
                        &mut self.hoveredFaces,
                        &mut self.physicsSetup,
                        &self.schema,
                        &self.colorPalettes,
                        &self.validationIssues,
                        &self.history,
                        self.rollbackIndex,
                        self.meshObject.as_mut(),
                        &mut self.meshSetup,
                        &meshCtx,
                        self.showSkinMesh,
                        self.solverRunning,
                        self.selectedMeshPatch,
                        &self.ofCapabilities,
                        self.cadTool
                            .massReport
                            .as_ref()
                            .map(|r| r.curveCount)
                            .unwrap_or(0),
                        &mut self.treeState,
                    );
                    if tev.solidifySketch {
                        self.solidifyActiveSketch(Some(crate::cadToolState::ActiveCadTool::Select));
                    }
                    if tev.projectImprintSketch {
                        self.projectImprintActiveSketch();
                    }
                    if tev.clearSketchCurves {
                        self.clearEngineSketchCurves();
                    }
                    hoverBlockMeshRow = tev.hoverBlockMeshRow;
                    hoverLocationRow = tev.hoverLocationRow;
                    if self.hoveredFaces != prevHoveredFaces {
                        paletteDirty = true;
                    }
                    if let Some(fid) = tev.selectedFace {
                        self.selectedFace = fid;
                        self.selectedFaces.clear();
                        self.selectedFaces.insert(fid);
                        self.selectedGroup = None;
                        self.selectedMeshPatch = None;
                        self.syncInspectorTargetFromSelection();
                        paletteDirty = true;
                    }
                    if let Some((bid, ctrl, shift)) = tev.selectedBodyClick {
                        self.applyBodyTreeClick(bid, ctrl, shift);
                        paletteDirty = true;
                    }
                    if let Some((ids, vis)) = tev.setBodiesVisibleMany {
                        for b in &mut self.bodies {
                            if ids.contains(&b.bodyId) {
                                b.visible = vis;
                            }
                        }
                        paletteDirty = true;
                        self.refreshValidationAndBadges();
                    }
                    if let Some((ids, sup)) = tev.setBodiesSuppressedMany {
                        for b in &mut self.bodies {
                            if ids.contains(&b.bodyId) {
                                b.suppressed = sup;
                            }
                        }
                        paletteDirty = true;
                        self.refreshValidationAndBadges();
                    }
                    if let Some(ids) = tev.deleteBodiesMany {
                        for bid in ids {
                            self.removeBody(bid);
                        }
                        self.treeState.selectedBodies.clear();
                        self.treeState.bodyAnchor = None;
                        paletteDirty = true;
                    }
                    if tev.importCadFile {
                        self.handleToolAction(ToolAction::ImportCadFile);
                    }
                    if tev.showAllGeometry {
                        for b in &mut self.bodies {
                            b.visible = true;
                        }
                        self.showAllFaces();
                        paletteDirty = true;
                    }
                    if tev.hideAllGeometry {
                        for b in &mut self.bodies {
                            b.visible = false;
                        }
                        for g in &mut self.namedGroups {
                            g.visible = false;
                        }
                        paletteDirty = true;
                        self.refreshValidationAndBadges();
                    }
                    if tev.rematchFromPrevCad {
                        self.rematchNamedPatchesFromPreviousCad();
                        paletteDirty = true;
                    }
                    if tev.loadSkinMesh {
                        self.handleToolAction(ToolAction::LoadSkinMesh);
                    }
                    if tev.cleanPolyMesh {
                        self.cleanPolyMeshAction(false);
                        paletteDirty = true;
                    }
                    if tev.cleanPolyMeshWithProcs {
                        self.cleanPolyMeshAction(true);
                        paletteDirty = true;
                    }
                    if tev.cleanTimeDirs {
                        self.cleanTimeDirsAction();
                    }
                    if tev.cleanPostProcessing {
                        self.cleanPostProcessingAction();
                    }
                    if let Some(gid) = tev.selectedGroup {
                        self.selectGroup(gid);
                        paletteDirty = true;
                    }
                    if let Some((gid, ctrl, shift)) = tev.selectedGroupClick {
                        self.applyGroupTreeClick(gid, ctrl, shift);
                        paletteDirty = true;
                    }
                    if let Some(mpId) = tev.selectedMeshPatch {
                        self.applyMeshPatchTreeClick(mpId, false, false);
                        paletteDirty = true;
                        self.refreshValidationAndBadges();
                    }
                    if let Some((mpId, ctrl, shift)) = tev.selectedMeshPatchClick {
                        self.applyMeshPatchTreeClick(mpId, ctrl, shift);
                        paletteDirty = true;
                        self.refreshValidationAndBadges();
                    }
                    if tev.toggleSkinMesh {
                        let needsLazyLoad = self
                            .meshObject
                            .as_ref()
                            .is_some_and(|mo| mo.hasPolymesh && !mo.skinLoaded);
                        if needsLazyLoad {
                            if !self.meshLoadPending {
                                self.handleToolAction(ToolAction::LoadSkinMesh);
                            }
                        } else {
                            self.showSkinMesh = !self.showSkinMesh;
                            if let Some(ref mut mo) = self.meshObject {
                                mo.visible = self.showSkinMesh;
                            }
                            self.refreshValidationAndBadges();
                        }
                    }
                    if let Some(mpId) = tev.toggleMeshPatchVisible {
                        if let Some(ref mut mo) = self.meshObject
                            && let Some(mp) = mo.patches.iter_mut().find(|p| p.id == mpId)
                        {
                            mp.visible = !mp.visible;
                            if let Some(fid) = mp.faceId
                                && let Some(sp) =
                                    self.skinPatches.iter_mut().find(|p| p.faceId == fid)
                            {
                                sp.visible = mp.visible;
                            }
                        }
                        paletteDirty = true;
                        self.refreshValidationAndBadges();
                    }
                    if tev.exportNamedPatchesStl {
                        self.exportNamedPatchesStlAction();
                    }
                    if let Some(tab) = tev.openMeshEditorTab {
                        if !self.bodies.is_empty()
                            && self.meshSetup.flowDomainMode != FlowDomainMode::Unselected
                            && !self.meshSetup.baseGridConfigured
                        {
                            self.recomputeDomainBoundsFromMode(true);
                            self.autoPlaceLocationInMeshFromCad();
                        }
                        self.syncMeshPatchesFromCad();
                        self.meshEditorTab = tab;
                        self.showMeshSetupWin = true;
                        self.popupBringToFront = Some("ffMeshEditorDialog");
                    }
                    if tev.deltaHChanged {
                        self.recomputeBgCellsFromDeltaH();
                    }
                    if tev.domainModeChanged {
                        self.recomputeDomainBoundsFromMode(true);
                        self.autoPlaceLocationInMeshFromCad();
                    }
                    if tev.autoLocationInMesh {
                        self.autoPlaceLocationInMeshFromCad();
                        self.autoWriteMeshDictsIfReady();
                        self.markCaseDirty();
                    }
                    if tev.pickLocationInMesh {
                        self.pickLocationInMeshMode = true;
                        self.meshSetup.showRegionPoint = true;
                        self.pushConsoleLine("Command: Click anywhere on CAD/viewport to pick Region Point (Esc to cancel).".into());
                    }
                    if tev.autoCfMeshSizing {
                        self.autoComputeCfMeshSizing();
                        self.autoWriteMeshDictsIfReady();
                        self.markCaseDirty();
                    }
                    if tev.meshConfigChanged {
                        self.autoWriteMeshDictsIfReady();
                        self.markCaseDirty();
                    }
                    if tev.generateMesh {
                        self.handleToolAction(ToolAction::GenerateMesh);
                    }
                    if tev.checkMesh {
                        self.handleToolAction(ToolAction::CheckMesh);
                    }
                    if tev.renumberMesh {
                        let isDecomp = self.meshObject.as_ref().is_some_and(|mo| mo.decomposed && mo.processorCount > 1);
                        let cmd = if isDecomp {
                            let np = self.meshObject.as_ref().map(|mo| mo.processorCount).unwrap_or(self.physicsSetup.nProcs.max(2) as usize);
                            format!("mpirun -np {np} renumberMesh -parallel -no-fields -overwrite")
                        } else {
                            "renumberMesh -no-fields -overwrite".to_string()
                        };
                        self.runOpenfoamUtility("renumberMesh", cmd);
                    }
                    if let Some(srcPatch) = tev.openCopyBcPopupForPatch {
                        self.bcPopup.selectedPatchName = srcPatch.clone();
                        self.bcPopup.rawDraftKey.clear();
                        self.bcPopup.open = true;
                        self.bcPopup.copySrcPatch = srcPatch;
                        self.bcPopup.copyDstPatches.clear();
                        self.bcPopup.copyLastDst = None;
                        self.bcPopup.copyDlgOpen = true;
                        self.popupBringToFront = Some("ffBoundaryConditionsPopup");
                    }
                    if let Some((mpIds, bcKind)) = tev.batchChangeMeshPatchBcKind {
                        let mut changed = 0usize;
                        if let Some(ref mut mo) = self.meshObject {
                            for mp in &mut mo.patches {
                                if mpIds.contains(&mp.id) {
                                    crate::ui::dialogs::bcPopup::applyBoundaryKindPresetForSetup(
                                        bcKind,
                                        &mut mp.roleId,
                                        &mut mp.fieldBcs,
                                        &self.physicsSetup,
                                        &self.schema,
                                    );
                                    mp.patchType = freeFOAMProtocol::expectedPolyMeshPatchType(
                                        &mp.roleId,
                                        &mp.fieldBcs,
                                    )
                                    .to_string();
                                    changed += 1;
                                }
                            }
                        }
                        if changed > 0 {
                            self.bcPopup.rawDraftKey.clear();
                            self.bcPopup.fieldDrafts.clear();
                            self.bcPopup.fieldLintErrors.clear();
                            paletteDirty = true;
                            self.refreshValidationAndBadges();
                            self.markCaseDirtyDomain(CaseDirtyMask {
                                initialFields: true,
                                ..CaseDirtyMask::default()
                            });
                            self.pushConsoleLine(format!(
                                "Command: Set {} mesh patch(es) -> {}",
                                changed,
                                bcKind.label()
                            ));
                        }
                    }
                    if tev.exportCase {
                        self.handleToolAction(ToolAction::ExportOpenFoamCase);
                    }
                    if tev.runSolver {
                        self.handleToolAction(ToolAction::RunSolver);
                    }
                    if tev.gracefulStopSolver {
                        self.handleToolAction(ToolAction::GracefulStopSolver);
                    }
                    if tev.stopSolver {
                        self.handleToolAction(ToolAction::StopSolver);
                    }
                    if tev.reconstructPar {
                        self.handleToolAction(ToolAction::ReconstructPar);
                    }
                    if tev.runPostProcess {
                        self.handleToolAction(ToolAction::RunPostProcess);
                    }
                    if let Some(foId) = tev.openFoId {
                        self.inspectorState.expandedFoId = Some(foId);
                    }
                    if tev.openResiduals {
                        self.handleToolAction(ToolAction::ToggleResiduals);
                    }
                    if tev.openParaview {
                        self.handleToolAction(ToolAction::OpenParaView);
                    }
                    if let Some(gact) = tev.groupAction {
                        match gact {
                            TreeGroupAction::Inspect(gid) => {
                            self.selectGroup(gid);
                            self.openInspectorWindow(InspectorTarget::NamedGroup(gid));
                            paletteDirty = true;
                        }
                        TreeGroupAction::Select(gid) => {
                                self.selectGroup(gid);
                                paletteDirty = true;
                            }
                            TreeGroupAction::SelectMany(gids) => {
                                self.selectedFaces.clear();
                                self.selectedGroup = gids.first().copied();
                                self.treeState.selectedGroups.clear();
                                for &gid in &gids {
                                    self.treeState.selectedGroups.insert(gid);
                                    if let Some(g) = self.namedGroups.iter().find(|g| g.id == gid) {
                                        for &fid in &g.faceIds {
                                            self.selectedFaces.insert(fid);
                                        }
                                    }
                                }
                                paletteDirty = true;
                            }
                            TreeGroupAction::SetRoleMany(gids, newRoleId) => {
                                let mut changedNames: Vec<String> = Vec::new();
                                for g in &mut self.namedGroups {
                                    if gids.contains(&g.id) {
                                        g.roleId = newRoleId.clone();
                                        g.fieldBcs.clear();
                                        changedNames.push(g.name.clone());
                                    }
                                }
                                let targetSurfaceRole = match newRoleId.as_str() {
                                    "wall" => SurfaceZoneRole::Wall,
                                    "symmetry" => SurfaceZoneRole::Symmetry,
                                    "cyclicAMI" => SurfaceZoneRole::CyclicAmi,
                                    _ => SurfaceZoneRole::Patch,
                                };
                                for pr in &mut self.meshSetup.patchRefinements {
                                    if changedNames.iter().any(|n| n.eq_ignore_ascii_case(&pr.patchName)) {
                                        pr.surfaceRole = targetSurfaceRole;
                                        pr.layersEnabled = targetSurfaceRole == SurfaceZoneRole::Wall;
                                    }
                                }
                                self.syncMeshPatchesFromCad();
                                self.autoWriteMeshDictsIfReady();
                                self.refreshValidationAndBadges();
                                self.markCaseDirty();
                                let _ = self.saveCaseProject();
                                paletteDirty = true;
                                self.pushConsoleLine(format!(
                                    "Command: Set CFD role '{}' on {} named patch(es)",
                                    newRoleId,
                                    changedNames.len()
                                ));
                            }
                            TreeGroupAction::Rename(gid) => {
                                if let Some(g) = self.namedGroups.iter().find(|g| g.id == gid) {
                                    self.renameGroupModal = Some((gid, g.name.clone()));
                                }
                            }
                            TreeGroupAction::AddSelected(gid) => {
                                if !self.selectedFaces.is_empty()
                                    && let Some((name, roleId)) = self
                                        .namedGroups
                                        .iter()
                                        .find(|g| g.id == gid)
                                        .map(|g| (g.name.clone(), g.roleId.clone()))
                                    && NamedPatchManager::createOrAppendGroup(
                                        &mut self.namedGroups,
                                        &name,
                                        &roleId,
                                        &self.selectedFaces,
                                        &self.topology,
                                        &self.schema,
                                    )
                                    .is_ok()
                                {
                                    self.selectGroup(gid);
                                    paletteDirty = true;
                                    self.refreshValidationAndBadges();
                                }
                            }
                            TreeGroupAction::RemoveSelected(gid) => {
                                NamedPatchManager::removeFacesFromGroup(
                                    &mut self.namedGroups,
                                    gid,
                                    &self.selectedFaces,
                                );
                                if let Some(selGid) = self.selectedGroup
                                    && !self.namedGroups.iter().any(|g| g.id == selGid)
                                {
                                    self.selectedGroup = None;
                                }
                                self.syncInspectorTargetFromSelection();
                                paletteDirty = true;
                                self.refreshValidationAndBadges();
                            }
                            TreeGroupAction::MergeInto { sourceId, targetId } => {
                                NamedPatchManager::mergeGroups(
                                    &mut self.namedGroups,
                                    targetId,
                                    &[sourceId],
                                    &self.topology,
                                );
                                self.syncMeshPatchesFromCad();
                                self.autoWriteMeshDictsIfReady();
                                self.selectGroup(targetId);
                                paletteDirty = true;
                                self.refreshValidationAndBadges();
                                self.markCaseDirty();
                                let _ = self.saveCaseProject();
                            }
                            TreeGroupAction::MergeManyInto { sourceIds, targetId } => {
                                NamedPatchManager::mergeGroups(
                                    &mut self.namedGroups,
                                    targetId,
                                    &sourceIds,
                                    &self.topology,
                                );
                                self.treeState.selectedGroups.clear();
                                self.treeState.selectedGroups.insert(targetId);
                                self.syncMeshPatchesFromCad();
                                self.autoWriteMeshDictsIfReady();
                                self.selectGroup(targetId);
                                paletteDirty = true;
                                self.refreshValidationAndBadges();
                                self.markCaseDirty();
                                let _ = self.saveCaseProject();
                                self.pushConsoleLine(format!(
                                    "Command: Merged {} patch(es) into target group",
                                    sourceIds.len()
                                ));
                            }
                            TreeGroupAction::RequestMergeIntoNew(sourceIds) => {
                                if sourceIds.len() >= 2 {
                                    let (baseName, baseRole) = self
                                        .namedGroups
                                        .iter()
                                        .find(|g| sourceIds.contains(&g.id))
                                        .map(|g| {
                                            let trimmed = g.name.trim_end_matches(|c: char| c.is_ascii_digit());
                                            let stem = if trimmed.is_empty() { g.name.as_str() } else { trimmed };
                                            (format!("{stem}_merged"), g.roleId.clone())
                                        })
                                        .unwrap_or_else(|| ("merged_patch".to_string(), "patch".to_string()));
                                    self.mergeGroupsModal = Some((sourceIds, baseName, baseRole));
                                }
                            }
                            TreeGroupAction::Delete(gid) => {
                                self.deleteNamedGroupsClean(&[gid]);
                                paletteDirty = true;
                            }
                            TreeGroupAction::DeleteMany(gids) => {
                                self.deleteNamedGroupsClean(&gids);
                                paletteDirty = true;
                            }
                            TreeGroupAction::ToggleVisible(gid) => {
                                if let Some(g) = self.namedGroups.iter_mut().find(|g| g.id == gid) {
                                    g.visible = !g.visible;
                                    let vis = g.visible;
                                    let fids = g.faceIds.clone();
                                    for p in &mut self.patches {
                                        if fids.contains(&p.faceId) {
                                            p.visible = vis;
                                        }
                                    }
                                }
                                paletteDirty = true;
                                self.refreshValidationAndBadges();
                            }
                            TreeGroupAction::SetVisibleMany(gids, vis) => {
                                let mut affected = BTreeSet::new();
                                for g in &mut self.namedGroups {
                                    if gids.contains(&g.id) {
                                        g.visible = vis;
                                        for &fid in &g.faceIds {
                                            affected.insert(fid);
                                        }
                                    }
                                }
                                for p in &mut self.patches {
                                    if affected.contains(&p.faceId) {
                                        p.visible = vis;
                                    }
                                }
                                paletteDirty = true;
                                self.refreshValidationAndBadges();
                            }
                            TreeGroupAction::ToggleSuppress(gid) => {
                                if let Some(g) = self.namedGroups.iter_mut().find(|g| g.id == gid) {
                                    g.suppressed = !g.suppressed;
                                }
                                paletteDirty = true;
                                self.refreshValidationAndBadges();
                            }
                            TreeGroupAction::SetSuppressMany(gids, sup) => {
                                for g in &mut self.namedGroups {
                                    if gids.contains(&g.id) {
                                        g.suppressed = sup;
                                    }
                                }
                                paletteDirty = true;
                                self.refreshValidationAndBadges();
                            }
                        }
                    }
                    if tev.selectUnassigned {
                        self.applySelectUnassigned();
                        paletteDirty = true;
                    }
                    if tev.quickCreateWallFromUnassigned {
                        let unassigned =
                            NamedPatchManager::unassignedFaces(&self.patches, &self.namedGroups);
                        if !unassigned.is_empty()
                            && let Ok((gid, _)) = NamedPatchManager::createOrAppendGroup(
                                &mut self.namedGroups,
                                "wall",
                                "wall",
                                &unassigned,
                                &self.topology,
                                &self.schema,
                            )
                        {
                            self.selectGroup(gid);
                            paletteDirty = true;
                            self.refreshValidationAndBadges();
                        }
                    }
                    if let Some(bid) = tev.renameBodyId
                        && let Some(b) = self.bodies.iter().find(|b| b.bodyId == bid)
                    {
                        self.renameBodyModal = Some((bid, b.name.clone()));
                    }
                    if let Some(bid) = tev.deleteBodyId {
                        self.removeBody(bid);
                        paletteDirty = true;
                    }
                    if let Some((metric, threshold)) = tev.inspectMeshQuality {
                        self.net.send(NetCmd::MeshQuality {
                            metric: metric.into(),
                            threshold,
                        });
                        self.pushConsoleLine(format!(
                            "Command: Inspecting mesh quality ({metric} > {threshold}) via VTK..."
                        ));
                    }
                    if let Some(bcPatch) = tev.openBcPopupPatch {
                        if !bcPatch.is_empty() {
                            self.bcPopup.selectedPatchName = bcPatch;
                        }
                        self.bcPopup.rawDraftKey.clear();
                        self.bcPopup.open = true;
                        self.popupBringToFront = Some("ffBoundaryConditionsPopup");
                    }
                    if let Some(target) = tev.openInspectorTarget {
                        if target == InspectorTarget::MaterialEditor {
                            if self.materialThermo.materialId != self.physicsSetup.materialId
                                && !self.materialThermo.useRawOverride
                                && let Some(bm) = self.schema.material(&self.physicsSetup.materialId)
                            {
                                freeFOAMProtocol::populateMaterialConfigFromSchema(
                                    &mut self.materialThermo,
                                    bm,
                                    self.physicsSetup.operatingTempK,
                                    self.physicsSetup.operatingPressurePa,
                                    &self.physicsSetup.solverId,
                                );
                            }
                            self.materialPopup.dictDirty = false;
                            self.materialPopup.dictDraft.clear();
                            self.materialPopup.open = true;
                            self.popupBringToFront = Some("ffMaterialSetupPopup");
                        } else {
                            self.openInspectorWindow(target);
                        }
                    }

                    if tev.openCalculators {
                        self.showCalculatorsWin = true;
                        self.popupBringToFront = Some("calculators");
                    }
                    if tev.materialChanged && !self.solverRunning {
                        if let Some(bm) = self.schema.material(&self.physicsSetup.materialId) {
                            freeFOAMProtocol::populateMaterialConfigFromSchema(
                                &mut self.materialThermo,
                                bm,
                                self.physicsSetup.operatingTempK,
                                self.physicsSetup.operatingPressurePa,
                                &self.physicsSetup.solverId,
                            );
                        }
                        self.saveMaterialDiskCacheToCase();
                        self.applyMaterialToDisk();
                        self.refreshValidationAndBadges();
                    }
                    if tev.dirtyMask.any() {
                        self.syncSolverCfgFromPhysics();
                        self.refreshValidationAndBadges();
                        self.markCaseDirtyDomain(tev.dirtyMask);
                    }
                    if tev.runInit {
                        match self.physicsSetup.initMethod {
                            freeFOAMProtocol::InitMethod::Standard => {
                                self.computeInitialFieldsFromInlet();
                            }
                            freeFOAMProtocol::InitMethod::PotentialFlow => {
                                self.runPotentialFoamInit();
                            }
                        }
                    }
                    if tev.paletteChanged {
                        paletteDirty = true;
                        self.refreshValidationAndBadges();
                    }

                    if let Some(hact) = tev.historyAction {
                        match hact {
                            HistoryAction::ToggleGroupExpand(id) => {
                                if let Some(op) = self.history.iter_mut().find(|o| o.id == id && o.isGroup) {
                                    op.expanded = !op.expanded;
                                }
                            }
                            HistoryAction::ToggleSuppress(id) => {
                                if let Some(pos) = self.history.iter().position(|o| o.id == id) {
                                    if pos == 0 && self.history[0].opKind == "Import" {
                                        self.pushConsoleLine("Command: Cannot suppress StartBlock import step.".into());
                                    } else {
                                        let isGrp = self.history[pos].isGroup;
                                        let nextSup = !self.history[pos].suppressed;
                                        self.history[pos].suppressed = nextSup;
                                        if isGrp {
                                            for child in &mut self.history {
                                                if child.parentGroupId == Some(id) {
                                                    child.suppressed = nextSup;
                                                }
                                            }
                                        }
                                        for downstream in &mut self.history[pos..] {
                                            downstream.chainHash.clear();
                                            downstream.snapshotName.clear();
                                        }
                                        let st = if nextSup { "suppressed" } else { "active" };
                                        let lbl = self.history[pos].label.clone();
                                        self.pushConsoleLine(format!(
                                            "Command: History step '{lbl}' -> {st}"
                                        ));
                                        if pos < self.rollbackIndex {
                                            self.replayHistoryFrom(pos);
                                        } else {
                                            self.applyActiveHistoryState(false);
                                        }
                                        paletteDirty = true;
                                    }
                                }
                            }
                            HistoryAction::RollbackTo(idx) => {
                                self.rollbackHistoryTo(idx);
                                paletteDirty = true;
                            }
                            HistoryAction::Delete(id) => {
                                if let Some(pos) = self.history.iter().position(|o| o.id == id) {
                                    if pos == 0 && self.history[0].opKind == "Import" {
                                        self.pushConsoleLine("Command: Cannot delete StartBlock import step.".into());
                                    } else {
                                        let oldRollback = self.rollbackIndex;
                                        let removed = self.history.remove(pos);
                                        let mut removedBeforeRollback = usize::from(pos < oldRollback);
                                        if removed.isGroup {
                                            let mut keep = Vec::with_capacity(self.history.len());
                                            for (i, item) in self.history.drain(..).enumerate() {
                                                let origIdx = if i >= pos { i + 1 } else { i };
                                                if item.parentGroupId == Some(id) {
                                                    if origIdx < oldRollback {
                                                        removedBeforeRollback += 1;
                                                    }
                                                } else {
                                                    keep.push(item);
                                                }
                                            }
                                            self.history = keep;
                                            if self.activeSketchGroupId == Some(id) {
                                                self.activeSketchGroupId = None;
                                            }
                                        }
                                        self.rollbackIndex = oldRollback
                                            .saturating_sub(removedBeforeRollback)
                                            .min(self.history.len());
                                        let replayIdx = pos.min(self.history.len());
                                        for downstream in &mut self.history[replayIdx..] {
                                            downstream.chainHash.clear();
                                            downstream.snapshotName.clear();
                                        }
                                        self.pushConsoleLine(format!(
                                            "Command: Deleted history step '{}'",
                                            removed.label
                                        ));
                                        if replayIdx < self.rollbackIndex {
                                            self.replayHistoryFrom(replayIdx);
                                        } else {
                                            self.applyActiveHistoryState(false);
                                        }
                                        paletteDirty = true;
                                    }
                                }
                            }
                        }
                    }
                }

                let hasVol = self.hasSkinMesh();
                let (fitMin, fitMax) = self.activeFitBbox();
                let depthPeelItems: Vec<(u32, String)> = self
                    .depthPeelHits
                    .iter()
                    .take(6)
                    .map(|&fid| {
                        let lbl = self
                            .patches
                            .iter()
                            .chain(self.skinPatches.iter())
                            .find(|p| p.faceId == fid)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| format!("face_{fid}"));
                        (fid, lbl)
                    })
                    .collect();
                let hud = showViewportHuds(
                    &ctx,
                    rect,
                    tokens,
                    &mut self.camera,
                    &mut self.displayMode,
                    &mut self.section,
                    &mut self.crinkleMode,
                    hasVol,
                    &mut self.showGrid,
                    &mut self.showOriginTriad,
                    &mut self.showBcBadges,
                    fitMin,
                    fitMax,
                    self.showPtyBar,
                    HudExtras {
                        hasSelectedFace: self.selectedFace != 0 || !self.selectedFaces.is_empty(),
                        showOnlyCutLayer: &mut self.showOnlyCutLayer,
                        primarySectionMuted: &mut self.primarySectionMuted,
                        extraSections: &mut self.extraSections,
                        sectionHudDrag: &mut self.sectionHudDrag,
                        sliceBusySecs: self.sliceBusyStarted.map(|t| t.elapsed().as_secs_f32()),
                        depthPeelItems: &depthPeelItems,
                        activeFaceId: self.selectedFace,
                        measureResult: self.measureResult.as_ref(),
                        probeHit: self.probeHit.as_ref(),
                    },
                );
                self.sectionHudBottomY = hud.sectionHudBottomY;
                if hud.fitView {
                    self.fitSelectedOrAll(true);
                }
                if let Some(preset) = hud.preset {
                    self.pushCameraHistory();
                    self.camera.setPreset(preset);
                }
                if let Some(planeIdx) = hud.alignSectionToFace {
                    self.alignSectionToSelectedFace(planeIdx);
                }
                if let Some(dpFid) = hud.depthPeelPick {
                    self.selectedFaces.clear();
                    self.selectedFaces.insert(dpFid);
                    self.selectedFace = dpFid;
                    self.selectedGroup = None;
                    self.syncInspectorTargetFromSelection();
                    paletteDirty = true;
                }
                if hud.clearMeasure {
                    self.measureResult = None;
                    self.measurePickA = None;
                    self.measureMode = false;
                }
                if hud.clearProbe {
                    self.probeHit = None;
                    self.probeMode = false;
                }
                self.sectionDragging = hud.sectionDragging;
                if hud.sectionCommitted {
                    self.recomputeSectionSlice();
                }

                let isSnappyOrBlock = matches!(
                    self.meshSetup.mesher.canonical(),
                    MesherKind::SnappyHexMesh | MesherKind::BlockMesh | MesherKind::FfMeshing
                );
                let meshWinVisible = self.showMeshSetupWin
                    && !crate::ui::dialogs::DialogShell::isDialogCollapsed(&ctx, "ffMeshEditorDialog");
                let domainActive = isSnappyOrBlock
                    && self.meshSetup.baseGridConfigured
                    && self.meshSetup.flowDomainMode != FlowDomainMode::Unselected;
                let showBlockBounds = domainActive
                    && (self.meshSetup.showBaseGrid
                        || (meshWinVisible && self.meshEditorTab == MeshEditorTab::BaseGrid)
                        || hoverBlockMeshRow);
                let showLocation = domainActive
                    && (self.meshSetup.showRegionPoint || hoverLocationRow || meshWinVisible);
                let refBoxes: Vec<([f32; 3], [f32; 3], String)> = self
                    .meshSetup
                    .refinementBoxes
                    .iter()
                    .filter(|b| b.visible)
                    .map(|b| (b.minPt.map(|v| v as f32), b.maxPt.map(|v| v as f32), b.name.clone()))
                    .collect();
                let selectedEdge = self
                    .selectedEdgeIdx
                    .and_then(|idx| self.topology.edgeSegments.get(idx))
                    .map(|e| (e.a, e.b));
                let selectedVertex = self
                    .selectedVertexIdx
                    .and_then(|idx| self.topology.cornerVertices.get(idx))
                    .map(|v| v.pos);
                let measureLine = self.measureResult.as_ref().and_then(|r| match r {
                    MeasureResult::SingleEdge { a, b, length } => Some((*a, *b, format!("{length:.4} m"))),
                    MeasureResult::PointToPoint { a, b, distance, .. } => Some((*a, *b, format!("{distance:.4} m"))),
                    MeasureResult::FaceToFace { pointA, pointB, distance, angleDeg, .. } => {
                        Some((*pointA, *pointB, format!("{distance:.4} m · {angleDeg:.1}°")))
                    }
                    MeasureResult::SingleFace { .. } => None,
                });
                let probePoint = self.probeHit.as_ref().map(|h| (h.worldPos, h.label.clone()));
                let locationInside = if treeLocInside.is_some() {
                    treeLocInside
                } else if showLocation {
                    self.locationInsideCadCached()
                } else {
                    None
                };
                let guide = MeshingGuideOverlay {
                    showBlockBounds,
                    bgMin: self.meshSetup.bgBoundsMin.map(|v| v as f32),
                    bgMax: self.meshSetup.bgBoundsMax.map(|v| v as f32),
                    showLocation,
                    location: self.meshSetup.locationInMesh.map(|v| v as f32),
                    locationInside,
                    refinementBoxes: refBoxes,
                    activePivot: self.activeOrbitPivot.map(|v| v.to_array()),
                    selectedEdge,
                    selectedVertex,
                    measureLine,
                    probePoint,
                    boxZoomRect: self.boxZoomDrag,
                };
                drawMeshingGuidesOverlay(&ctx, tokens, &self.camera, rect, &guide);

                if allowEdgeHover && !self.topology.edgeSegments.is_empty() {
                    if self.cadTool.activeTool == ActiveCadTool::Pull
                        && resp.double_clicked_by(egui::PointerButton::Primary)
                        && let Some(eIdx) = self.cadTool.hoveredEdgeIdx
                    {
                        self.cadTool.selectedEdgeIndices.insert(eIdx);
                        self.selectedEdgeIdx = Some(eIdx);
                        self.queryKernelHandleFrame(true, None);
                    } else if self.cadTool.activeTool == ActiveCadTool::Pull
                        && resp.clicked_by(egui::PointerButton::Primary)
                        && let Some(eIdx) = self.cadTool.hoveredEdgeIdx
                    {
                        let shiftHeld = ctx.input(|i| i.modifiers.shift || i.modifiers.ctrl);
                        if !shiftHeld {
                            self.cadTool.selectedEdgeIndices.clear();
                        }
                        if !self.cadTool.selectedEdgeIndices.insert(eIdx) && shiftHeld {
                            self.cadTool.selectedEdgeIndices.remove(&eIdx);
                        }
                        self.selectedEdgeIdx = self.cadTool.selectedEdgeIndices.iter().next().copied();
                        self.queryKernelHandleFrame(false, None);
                    }
                }

                if self.cadTool.activeTool == ActiveCadTool::Move
                    && self.cadTool.moveOpts.anchorPickPending
                    && resp.clicked_by(spec.pick.button)
                    && let Some(pos) = resp.interact_pointer_pos()
                {
                    let allowed = self.allowedPickFaces();
                    let anchorPt = self
                        .pointerWorldRay(pos, rect)
                        .and_then(|(ro, rd)| self.topology.rayHitPoint(ro, rd, &allowed, activeSec).map(|(_, pt)| pt))
                        .or_else(|| {
                            self.camera
                                .rayIntersectTargetPlane(
                                    [pos.x, pos.y],
                                    [rect.left(), rect.top()],
                                    [rect.width(), rect.height()],
                                )
                                .map(|v| v.to_array())
                        });
                    if let Some(pt) = anchorPt {
                        self.cadTool.moveAnchorWorld = Some(pt);
                        self.cadTool.gizmo.anchorWorld = pt;
                        self.cadTool.moveOpts.anchorPickPending = false;
                        self.pushConsoleLine(format!(
                            "Move Anchor relocated to ({:.3}, {:.3}, {:.3}) m",
                            pt[0], pt[1], pt[2]
                        ));
                    }
                }

                if !ctx.egui_wants_keyboard_input() && !ctx.input(|i| i.modifiers.ctrl || i.modifiers.alt) {
                    let cadSingleKeyMode = !self.bodies.is_empty() && !self.hasSkinMesh() && !ctx.input(|i| i.modifiers.shift);
                    let (kP, kM, kU) = ctx.input(|i| {
                        (
                            i.key_pressed(egui::Key::P),
                            i.key_pressed(egui::Key::M),
                            i.key_pressed(egui::Key::U),
                        )
                    });
                    if cadSingleKeyMode && kP {
                        self.handleToolAction(ToolAction::ActivateCadTool(ActiveCadTool::Pull));
                    } else if cadSingleKeyMode && kM {
                        self.handleToolAction(ToolAction::ActivateCadTool(ActiveCadTool::Move));
                    } else if kU && self.cadTool.activeTool == ActiveCadTool::Move {
                        self.cadTool.moveOpts.anchorPickPending = !self.cadTool.moveOpts.anchorPickPending;
                    }
                }

                let (cadMin, cadMax) = self.activeFitBbox();
                let isTargetSurface = self.isTargetBodySurface();
                let bodyLabels: Vec<(u32, String)> = self
                    .bodies
                    .iter()
                    .map(|b| (b.bodyId, b.name.clone()))
                    .collect();
                let estM = UiMetrics::forCtx(&ctx, UiDensity::Inline);
                let paletteReserve = if self.toolPalette.open {
                    let cbReserve = if self.showCaseBrowser {
                        (rect.width() * 0.25).clamp(estM.tileSide * 6.0, estM.tileSide * 9.0)
                    } else {
                        0.0
                    };
                    let pw = crate::ui::toolPalette::computeToolPaletteWidth(
                        &ctx,
                        rect,
                        self.toolPalette.activeTab,
                        self.settings.paletteGridCols,
                        self.settings.paletteMaxVisibleRows,
                    );
                    cbReserve + pw + estM.x * 5.0
                } else {
                    estM.x * 3.0
                };
                let cadHudCtx = CadHudContext {
                    hasGeometry: !self.bodies.is_empty(),
                    isTargetSurface,
                    selectedFace: self.selectedFace,
                    selectedFaceCount: self.selectedFaces.len(),
                    bodies: &bodyLabels,
                    modelBboxMin: cadMin,
                    modelBboxMax: cadMax,
                    hasModal: self.dialogs.hasModal(),
                    toolPaletteRightReserve: paletteReserve,
                    topology: &self.topology,
                };
                let cadEv = showCadToolHuds(
                    &ctx,
                    rect,
                    tokens,
                    &self.camera,
                    &mut self.cadTool,
                    &cadHudCtx,
                );
                let _ = cadEv.gizmoInteracting;
                if cadEv.liveDragStarted {
                    self.beginLiveDragBaseSnapshot();
                }
                if cadEv.liveDragChanged || cadEv.liveValueEdited {
                    self.requestLiveCadUpdate();
                }
                if cadEv.liveDragCommitted {
                    self.commitLiveCadOp();
                }
                if cadEv.cancelTool {
                    if self.liveTxnActive {
                        self.abortLiveCadOp();
                    }
                    self.cadTool.resetToSelect();
                    self.activeSketchGroupId = None;
                    paletteDirty = true;
                }
                if cadEv.compassOffsetDelta.abs() > 1e-9 {
                    self.cadTool.applyCompassOffset();
                    self.syncToolsWithCompass();
                }
                if cadEv.lookAtCompass {
                    self.handleToolAction(ToolAction::ViewOnCompass);
                }
                if cadEv.clearSketch {
                    self.clearEngineSketchCurves();
                }
                if cadEv.sketchOffset2D {
                    self.handleToolAction(ToolAction::SketchOffset2D);
                }
                if cadEv.sketchFillet2D {
                    self.handleToolAction(ToolAction::SketchFillet2D);
                }
                if cadEv.sketchTrim2D {
                    self.handleToolAction(ToolAction::SketchTrim2D);
                }
                if cadEv.sketchBoolean2D {
                    self.handleToolAction(ToolAction::SketchBoolean2D);
                }
                if cadEv.sketchSectionFromBrep {
                    self.handleToolAction(ToolAction::SketchSectionFromBrep);
                }
                if cadEv.finishSolidifySketch {
                    self.solidifyActiveSketch(None);
                }
                if cadEv.completeTool || (!self.cadTool.liveDim.committedThisFrame && self.cadTool.activeTool.isInteractive() && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) && (self.cadTool.canComplete(!self.bodies.is_empty()) || self.liveTxnActive || (self.cadTool.activeTool == ActiveCadTool::Sketch2D && self.cadTool.sketchOpts.shape == crate::cadToolState::SketchShapeKind::Spline && self.cadTool.sketchSession.draftPts.len() >= 2))) {
                    if self.liveTxnActive {
                        self.commitLiveCadOp();
                    } else if self.cadTool.activeTool == ActiveCadTool::Sketch2D {
                        if self.cadTool.sketchOpts.shape == crate::cadToolState::SketchShapeKind::Spline
                            && self.cadTool.sketchSession.draftPts.len() >= 2
                        {
                            self.commitActiveSplineDraft();
                        } else if self.cadTool.sketchSession.closedLoopDetected
                            || self.cadTool.massReport.as_ref().is_some_and(|r| r.curvesClosed && r.curveCount > 0)
                        {
                            self.solidifyActiveSketch(Some(ActiveCadTool::Pull));
                        } else {
                            self.dispatchActiveCadTool();
                        }
                    } else if self.cadTool.activeTool == ActiveCadTool::SeedAndBound {
                        if let Some(sf) = self.cadTool.seedFace {
                            let allowed = self.allowedPickFaces();
                            let (filled, _) = self.topology.seedAndBoundFloodFill(sf, &self.cadTool.secondaryFaces, &allowed);
                            self.selectedFaces = filled;
                            self.selectedFace = sf;
                            paletteDirty = true;
                        }
                        self.cadTool.resetToSelect();
                    } else {
                        self.dispatchActiveCadTool();
                    }
                }
                if cadEv.applySeedBoundToSelection {
                    if let Some(sf) = self.cadTool.seedFace {
                        let allowed = self.allowedPickFaces();
                        let (filled, _) = self.topology.seedAndBoundFloodFill(sf, &self.cadTool.secondaryFaces, &allowed);
                        self.selectedFaces = filled;
                        self.selectedFace = sf;
                        paletteDirty = true;
                    }
                    self.cadTool.resetToSelect();
                }
                if cadEv.runCheckGeom {
                    self.dispatchCadOp(CadOpCodeSpec::CheckGeometry, CadOpParamsSpec::default(), "SMLib check".into(), false);
                }
                if cadEv.recomputeCavityFaces {
                    if self.cadTool.volumeOpts.highlightCavityFaces
                        && let Some(sf) = self.cadTool.volumeOpts.seedFace
                    {
                        let allowed = self.allowedPickFaces();
                        let (filled, leak) = self.topology.seedAndBoundFloodFill(
                            sf,
                            &self.cadTool.volumeOpts.capFaces,
                            &allowed,
                        );
                        self.cadTool.volumeOpts.leakDetected = leak;
                        self.cadTool.volumeOpts.cavityFaceIds = filled.clone();
                        self.selectedFaces = filled;
                        paletteDirty = true;
                    } else {
                        self.cadTool.volumeOpts.cavityFaceIds.clear();
                    }
                }
                if cadEv.useSelectedFaceForSplit
                    && self.selectedFace != 0
                    && let (Some(&c), Some(&n)) = (
                        self.topology.faceCentroids.get(&self.selectedFace),
                        self.topology.faceNormals.get(&self.selectedFace),
                    )
                {
                    self.cadTool.splitOpts.preset = SplitPlanePreset::PickedFace;
                    self.cadTool.splitOpts.origin = [c[0] as f64, c[1] as f64, c[2] as f64];
                    self.cadTool.splitOpts.normal = [n[0] as f64, n[1] as f64, n[2] as f64];
                    self.cadTool.splitOpts.offsetM = 0.0;
                }
                if cadEv.autoFitEnclosure {
                    let dx = ((cadMax[0] - cadMin[0]).abs() as f64).max(0.2);
                    let dy = ((cadMax[1] - cadMin[1]).abs() as f64).max(0.2);
                    let dz = ((cadMax[2] - cadMin[2]).abs() as f64).max(0.2);
                    self.cadTool.enclosureOpts.symmetric = false;
                    self.cadTool.enclosureOpts.padding = [dx * 0.5, dx * 1.5, dy * 0.5, dy * 0.5, dz * 0.5, dz * 0.5];
                }
                if !ctx.egui_wants_keyboard_input() {
                    let scAltTool = ctx.input(|i| {
                        if !i.modifiers.alt || i.modifiers.ctrl || i.modifiers.command {
                            return None;
                        }
                        if i.key_pressed(egui::Key::P) {
                            Some(ActiveCadTool::Pull)
                        } else if i.key_pressed(egui::Key::M) {
                            Some(ActiveCadTool::Move)
                        } else if i.key_pressed(egui::Key::F) {
                            Some(ActiveCadTool::Fill)
                        } else if i.key_pressed(egui::Key::E) {
                            Some(ActiveCadTool::Enclosure)
                        } else if i.key_pressed(egui::Key::S) {
                            Some(ActiveCadTool::SplitBody)
                        } else if i.key_pressed(egui::Key::B) {
                            Some(ActiveCadTool::SeedAndBound)
                        } else if i.key_pressed(egui::Key::K) {
                            Some(ActiveCadTool::Sketch2D)
                        } else if i.key_pressed(egui::Key::R) {
                            Some(ActiveCadTool::Revolve)
                        } else if i.key_pressed(egui::Key::I) {
                            Some(ActiveCadTool::CreatePrimitive)
                        } else {
                            None
                        }
                    });
                    if let Some(tool) = scAltTool {
                        self.handleToolAction(ToolAction::ActivateCadTool(tool));
                        paletteDirty = true;
                    }
                    let (wantUndo, wantRedo) = ctx.input(|i| {
                        let c = i.modifiers.ctrl || i.modifiers.command;
                        (c && i.key_pressed(egui::Key::Z), c && i.key_pressed(egui::Key::Y))
                    });
                    if wantUndo {
                        if self.triggerUndo() {
                            paletteDirty = true;
                        }
                    } else if wantRedo && self.triggerRedo() {
                        paletteDirty = true;
                    }
                }

                let wslEv = showWslConsole(
                    &ctx,
                    rect,
                    tokens,
                    self.showPtyBar,
                    self.servers.computeConnected,
                    &mut self.wslConsole,
                );
                for raw in wslEv.rawInput {
                    self.net.send(NetCmd::PtyInput(raw));
                }
                if let Some((cols, rows)) = wslEv.resize {
                    self.net.send(NetCmd::PtyResize { cols, rows });
                }
                if let Some(cmd) = wslEv.submittedCmd {
                    self.executeCommand(&cmd);
                }
                if wslEv.sendCtrlC {
                    self.net.send(NetCmd::PtyCtrlC);
                    if self.solverRunning {
                        self.net.send(NetCmd::StopJob);
                    }
                }
                if wslEv.hideRequested {
                    self.showPtyBar = false;
                }
                if wslEv.exportConsoleLog {
                    let dump = self.wslConsole.dumpScrollbackText();
                    let rawTs = localTimestampString();
                    let stamp = if let Some((d, t)) = rawTs.split_once(' ') {
                        format!("{}_{}", t.replace(':', "-"), d)
                    } else {
                        rawTs.replace(':', "-").replace(' ', "_")
                    };
                    let relPath = format!("freeFOAM/logs/console_{stamp}.log");
                    if let Some(ref cdir) = self.activeCaseDir {
                        self.net.send(NetCmd::RemoteWriteFile {
                            caseDir: cdir.clone(),
                            relPath: relPath.clone(),
                            content: dump,
                        });
                        self.pushConsoleLine(format!(
                            "Command: Exporting console log -> '{relPath}' via Engine..."
                        ));
                    } else {
                        self.pushConsoleLine(
                            "Command: Open a case folder first to export console log.".into(),
                        );
                    }
                }

                self.caseBrowser.syncCaseDir(
                    self.activeCaseDir.as_deref(),
                    self.settings.connectionMode.isRemote(),
                );
                let caseActions = showFloatingCaseBrowser(
                    &ctx,
                    rect,
                    tokens,
                    &mut self.showCaseBrowser,
                    &mut self.caseBrowser,
                    caseBarBtnRect,
                );
                if !caseActions.is_empty() {
                    self.handleCaseBrowserActions(caseActions, &ctx);
                }

                if let Some(until) = self.errorToastUntil {
                    if Instant::now() < until {
                        if let Some(latest) = self
                            .engineErrors
                            .iter()
                            .find(|e| e.severity == EngineLogSeverity::Error)
                            .cloned()
                        {
                            ctx.request_repaint_after(Duration::from_millis(250));
                            let mut dismissToast = false;
                            let mut copyToast = false;
                            let toastW = (rect.width() * 0.34).clamp(300.0, 440.0);
                            let rightOffset = if self.showCaseBrowser {
                                -(rect.width() * 0.22).clamp(240.0, 340.0) - 14.0
                            } else {
                                -14.0
                            };
                            egui::Area::new(egui::Id::unique("ffEngineErrorToast"))
                                .order(egui::Order::Foreground)
                                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(rightOffset, -14.0))
                                .show(&ctx, |ui| {
                                    let tm = UiMetrics::forUi(ui, UiDensity::Inline);
                                    uiKit::floatingPanel(ui, tokens, tm, toastW, None, 15, |ui| {
                                        uiKit::splitRow(
                                            ui,
                                            UiDensity::Inline,
                                            |ui, rm| {
                                                uiKit::chip(ui, tokens, rm, &latest.source, uiKit::ChipTone::Err);
                                                uiKit::rowLabel(
                                                    ui,
                                                    tokens,
                                                    rm,
                                                    "Engine Error",
                                                    tokens.err,
                                                    true,
                                                    false,
                                                    false,
                                                );
                                            },
                                            |ui, rm| {
                                                if uiKit::iconBtn(ui, tokens, rm, SvgIcon::X, false, None, "").clicked() {
                                                    dismissToast = true;
                                                }
                                                if uiKit::pillBtn(ui, tokens, rm, "Copy", None, None, "").clicked() {
                                                    copyToast = true;
                                                }
                                            },
                                        );
                                        ui.label(
                                            egui::RichText::new(&latest.message)
                                                .font(tm.font())
                                                .color(tokens.textPrimary),
                                        );
                                    });
                                });
                            if copyToast {
                                ctx.copy_text(format!("[{}] [{}] {}", latest.timestamp, latest.source, latest.message));
                            }
                            if dismissToast {
                                self.errorToastUntil = None;
                            }
                        }
                    } else {
                        self.errorToastUntil = None;
                    }
                }

                if let Some((ref label, started)) = self.cadBusy {
                    let secs = started.elapsed().as_secs_f32();
                    ctx.request_repaint_after(Duration::from_millis(120));
                    let toastTop = if self.section.enabled && self.sectionHudBottomY > rect.top() {
                        self.sectionHudBottomY + 8.0
                    } else {
                        rect.top() + 14.0
                    };
                    egui::Area::new(egui::Id::unique("ffCadBusyToast"))
                        .order(egui::Order::Foreground)
                        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, toastTop))
                        .show(&ctx, |ui| {
                            let bm = UiMetrics::forUi(ui, UiDensity::Inline);
                            uiKit::floatingPanel(ui, tokens, bm, 320.0, None, 15, |ui| {
                                uiKit::row(ui, UiDensity::Inline, |ui, rm| {
                                    uiKit::spinner(ui, tokens, rm, tokens.accent);
                                    uiKit::rowLabel(
                                        ui,
                                        tokens,
                                        rm,
                                        &format!("{label}  ({secs:.1}s)"),
                                        tokens.textPrimary,
                                        false,
                                        false,
                                        false,
                                    );
                                });
                            });
                        });
                }
            });

        if self.showMeshSetupWin {
            if self.meshSetup.patchRefinements.is_empty() && !self.namedGroups.is_empty() {
                self.syncMeshPatchesFromCad();
            }
            let locationInsideCad = self.locationInsideCadCached();
            let mctx = MeshPopupContext {
                namedGroups: &self.namedGroups,
                hasCaseDir: self.activeCaseDir.is_some(),
                solverRunning: self.solverRunning,
                nProcs: self.physicsSetup.nProcs.max(1),
                locationInsideCad,
                ofFlavor: self.physicsSetup.ofFlavor,
                checkOk: self.meshObject.as_ref().and_then(|m| m.checkOk),
                checkSummary: self.meshObject.as_ref().and_then(|m| m.checkSummary.as_deref()),
                forceFront: self.popupBringToFront == Some("ffMeshEditorDialog"),
            };
            let mev = showMeshEditorDialog(
                &ctx,
                tokens,
                &mut self.showMeshSetupWin,
                &mut self.meshEditorTab,
                &mut self.meshSetup,
                &mctx,
            );
            if mev.deltaHChanged {
                self.recomputeBgCellsFromDeltaH();
            }
            if mev.domainModeChanged {
                self.recomputeDomainBoundsFromMode(mev.resetDeltaH);
                self.autoPlaceLocationInMeshFromCad();
            }
            if mev.pickLocation {
                self.pickLocationInMeshMode = true;
                self.meshSetup.showRegionPoint = true;
            }
            if mev.autoCfSizing {
                self.autoComputeCfMeshSizing();
            }
            if mev.syncPatchesFromCad {
                self.syncMeshPatchesFromCad();
            }
            if mev.configChanged || mev.syncPatchesFromCad || mev.domainModeChanged || mev.autoCfSizing {
                for pr in &self.meshSetup.patchRefinements {
                    let key = sanitizeSolidName(&pr.patchName);
                    if let Some(g) = self
                        .namedGroups
                        .iter_mut()
                        .find(|g| sanitizeSolidName(&g.name) == key)
                    {
                        match pr.surfaceRole {
                            SurfaceZoneRole::Wall | SurfaceZoneRole::Baffle => {
                                g.roleId = "wall".into();
                            }
                            SurfaceZoneRole::Symmetry => {
                                g.roleId = "symmetry".into();
                            }
                            SurfaceZoneRole::Patch | SurfaceZoneRole::Internal | SurfaceZoneRole::CyclicAmi => {
                                if g.roleId == "wall" || g.roleId == "solidBody" || g.roleId == "symmetry" {
                                    g.roleId = "patch".into();
                                }
                            }
                        }
                    }
                }
                self.blockMeshFresh = false;
                self.autoWriteMeshDictsIfReady();
                self.markCaseDirty();
                let _ = self.saveCaseProject();
            }
            if mev.runBlockMesh {
                self.runBlockMeshAction();
            }
            if mev.generateMesh {
                self.handleToolAction(ToolAction::GenerateMesh);
            }
            if mev.checkMesh {
                self.handleToolAction(ToolAction::CheckMesh);
            }
            if mev.loadSkinMesh {
                self.handleToolAction(ToolAction::LoadSkinMesh);
            }
            if let Some(ref hoveredPatch) = mev.hoveredPatchName
                && let Some(g) = self.namedGroups.iter().find(|g| {
                    g.name == *hoveredPatch
                        || sanitizeSolidName(&g.name) == sanitizeSolidName(hoveredPatch)
                })
            {
                for &fid in &g.faceIds {
                    self.hoveredFaces.insert(fid);
                }
            }
        }

        if self.bcPopup.open {
            let bcev = showBoundaryConditionsPopup(
                &ctx,
                tokens,
                &mut self.bcPopup,
                self.meshObject.as_mut(),
                &mut self.namedGroups,
                &mut self.physicsSetup,
                &self.schema,
                self.activeCaseDir.is_some(),
                self.solverRunning,
                self.popupBringToFront == Some("ffBoundaryConditionsPopup"),
            );
            if bcev.paletteChanged {
                paletteDirty = true;
            }
            if bcev.physicsChanged {
                self.saveBcDiskCacheToCase();
            }
            if bcev.applyToDisk {
                self.applyAllBoundaryConditionsToDisk();
            }
        }

        if self.materialPopup.open {
            let mev = showMaterialSetupPopup(
                &ctx,
                tokens,
                &mut self.materialPopup,
                &mut self.materialThermo,
                &mut self.physicsSetup,
                &self.schema,
                self.activeCaseDir.is_some(),
                self.solverRunning,
                self.popupBringToFront == Some("ffMaterialSetupPopup"),
            );
            if let Some(mat) = mev.saveCustomMaterial {
                let matId = mat.id.clone();
                match self.schema.saveCustomMaterial(mat) {
                    Ok(path) => {
                        self.physicsSetup.materialId = matId;
                        if let Some(bm) = self.schema.material(&self.physicsSetup.materialId) {
                            freeFOAMProtocol::populateMaterialConfigFromSchema(
                                &mut self.materialThermo,
                                bm,
                                self.physicsSetup.operatingTempK,
                                self.physicsSetup.operatingPressurePa,
                                &self.physicsSetup.solverId,
                            );
                        }
                        self.refreshValidationAndBadges();
                        self.pushConsoleLine(format!(
                            "Command: Saved custom material to '{}'",
                            path.display()
                        ));
                    }
                    Err(e) => {
                        self.pushConsoleLine(format!(
                            "Command Error: Failed saving custom material: {e}"
                        ));
                    }
                }
            }
            if mev.physicsChanged {
                self.saveMaterialDiskCacheToCase();
                self.refreshValidationAndBadges();
            }
            if mev.applyToDisk {
                self.applyMaterialToDisk();
            }
        }

        if self.showExtrudeMeshWin {
            let (extChanged, runExt) = showExtrudeMeshDialog(
                &ctx,
                tokens,
                &mut self.showExtrudeMeshWin,
                &mut self.meshSetup,
                self.activeCaseDir.is_some(),
                self.solverRunning,
                self.popupBringToFront == Some("ffExtrudeMeshDialog"),
            );
            if extChanged {
                self.markCaseDirty();
            }
            if runExt {
                self.runExtrudeMeshAction();
            }
        }

        if self.hoveredFaces != prevHoveredFaces {
            paletteDirty = true;
        }

        if self.showInspectorWin && self.openInspectors.is_empty() && self.inspectorTarget != InspectorTarget::None {
            self.openInspectors.push(self.inspectorTarget);
        }
        let activeInspectorTargets = self.openInspectors.clone();
        let mut closedTargets: Vec<InspectorTarget> = Vec::new();
        let inspMetrics = UiMetrics::forCtx(&ctx, UiDensity::Form);
        let screenRect = ctx.content_rect();
        for (winIdx, target) in activeInspectorTargets.into_iter().enumerate() {
            let mut open = true;
            let mut iev = InspectorEvents::default();
            let (winIdStr, inspTitle, inspIcon) = match target {
                InspectorTarget::MaterialEditor => ("insp_material".to_string(), "Material Library".to_string(), SvgIcon::Database),
                InspectorTarget::InitialConditions => ("insp_init".to_string(), "Initialization".to_string(), SvgIcon::Droplet),
                InspectorTarget::SolverSchemes => ("insp_schemes".to_string(), "Schemes".to_string(), SvgIcon::FileCode),
                InspectorTarget::SolverSolution => ("insp_solution".to_string(), "Solution".to_string(), SvgIcon::Cpu),
                InspectorTarget::SolverResidual => ("insp_residual".to_string(), "Relaxation & Residual".to_string(), SvgIcon::Activity),
                InspectorTarget::RunControl => ("insp_runControl".to_string(), "Run Control".to_string(), SvgIcon::Clock),
                InspectorTarget::RunParallel => ("insp_parallel".to_string(), "Parallel Decomposition".to_string(), SvgIcon::Layers),
                InspectorTarget::ReconstructPar => ("insp_reconstruct".to_string(), "Reconstruct Parallel Case".to_string(), SvgIcon::Layers),
                InspectorTarget::FunctionObjects => ("insp_funcObj".to_string(), "Function Objects".to_string(), SvgIcon::Activity),
                InspectorTarget::ValidationReport => ("insp_validation".to_string(), "Case Validation".to_string(), SvgIcon::CheckSquare),
                InspectorTarget::NamedGroup(gid) => {
                    let gname = self
                        .namedGroups
                        .iter()
                        .find(|g| g.id == gid)
                        .map(|g| g.name.as_str())
                        .unwrap_or("Patch");
                    (format!("insp_group_{gid}"), format!("Boundary \u{00B7} {gname}"), SvgIcon::Wind)
                }
                InspectorTarget::MeshPatch(mpId) => {
                    if self.treeState.selectedMeshPatches.len() > 1
                        && self.treeState.selectedMeshPatches.contains(&mpId)
                    {
                        let n = self.treeState.selectedMeshPatches.len();
                        (
                            format!("insp_meshPatch_{mpId}"),
                            format!("Mesh Patches \u{00B7} {n} selected"),
                            SvgIcon::GridMesh,
                        )
                    } else {
                        let mname = self
                            .meshObject
                            .as_ref()
                            .and_then(|mo| mo.patches.iter().find(|p| p.id == mpId))
                            .map(|p| p.name.as_str())
                            .unwrap_or("Patch");
                        (format!("insp_meshPatch_{mpId}"), format!("Mesh Patch \u{00B7} {mname}"), SvgIcon::GridMesh)
                    }
                }
                _ => ("insp_default".to_string(), "Inspector".to_string(), SvgIcon::Tag),
            };
            let isWide = matches!(
                target,
                InspectorTarget::SolverSchemes
                    | InspectorTarget::SolverSolution
                    | InspectorTarget::RunControl
            );
            let rightRes = if self.showCaseBrowser {
                let cx = uiKit::uiUnit(14.0);
                (screenRect.width() * 0.22).clamp(50.0 * cx, 80.0 * cx) + 6.0 * cx
            } else {
                0.0
            };
            let cascadeOffset = if winIdx > 0 {
                let step = inspMetrics.ctrlH * 1.4;
                let wEst = (screenRect.width() * if isWide { 0.31 } else { 0.27 })
                    .clamp(inspMetrics.ctrlH * 15.0, inspMetrics.ctrlH * 21.0);
                Some(egui::pos2(
                    (screenRect.right() - rightRes - wEst - inspMetrics.padX * 3.0 - step * winIdx as f32)
                        .max(screenRect.left() + inspMetrics.padX * 4.0),
                    screenRect.top() + inspMetrics.ctrlH * 2.5 + step * winIdx as f32,
                ))
            } else {
                None
            };
            let spec = ToolWindowSpec {
                id: &winIdStr,
                title: &inspTitle,
                icon: inspIcon,
                widthFrac: if isWide { 0.31 } else { 0.27 },
                minW: if isWide { inspMetrics.ctrlH * 16.5 } else { inspMetrics.ctrlH * 14.5 },
                maxW: if isWide { inspMetrics.ctrlH * 21.0 } else { inspMetrics.ctrlH * 18.5 },
                maxHFrac: 0.78,
                anchorRight: true,
                rightReserve: rightRes,
                defaultPos: cascadeOffset,
                forceFront: self.inspectorBringToFront == Some(target),
                resizable: false,
            };
            uiKit::toolWindow(&ctx, tokens, &mut open, &spec, |ui| {
                iev = showInspector(
                    ui,
                    tokens,
                    target,
                    &mut self.patches,
                    &mut self.namedGroups,
                    &self.selectedFaces,
                    &self.topology,
                    &mut self.physicsSetup,
                    &self.schema,
                    &self.colorPalettes,
                    &self.validationIssues,
                    self.meshObject.as_mut(),
                    &self.treeState.selectedMeshPatches,
                    &mut self.angleSelectDeg,
                    &self.discoveredOfInstalls,
                    &self.ofCapabilities,
                    self.ofInstallsProbed,
                    &mut self.inspectorState,
                );
            });
            if !open {
                closedTargets.push(target);
            }
            if iev.paletteChanged {
                paletteDirty = true;
                self.refreshValidationAndBadges();
            }
            if iev.physicsChanged {
                self.syncSolverCfgFromPhysics();
                self.refreshValidationAndBadges();
                let domMask = match target {
                    InspectorTarget::RunControl => CaseDirtyMask { controlDict: true, ..CaseDirtyMask::default() },
                    InspectorTarget::RunParallel => CaseDirtyMask { decomposePar: true, ..CaseDirtyMask::default() },
                    InspectorTarget::SolverSchemes => CaseDirtyMask { fvSchemes: true, ..CaseDirtyMask::default() },
                    InspectorTarget::SolverSolution | InspectorTarget::SolverResidual => {
                        CaseDirtyMask { fvSolution: true, ..CaseDirtyMask::default() }
                    }
                    InspectorTarget::InitialConditions
                    | InspectorTarget::MeshPatch(_)
                    | InspectorTarget::NamedGroup(_) => {
                        CaseDirtyMask { initialFields: true, ..CaseDirtyMask::default() }
                    }
                    _ => CaseDirtyMask::all(),
                };
                self.markCaseDirtyDomain(domMask);
            }
            if let Some(patchName) = iev.openBcPopupPatch {
                self.bcPopup.selectedPatchName = patchName;
                self.bcPopup.rawDraftKey.clear();
                self.bcPopup.open = true;
                self.popupBringToFront = Some("ffBoundaryConditionsPopup");
            }
            if iev.openQuickNamedPatch && !self.selectedFaces.is_empty() {
                self.openQuickNamedPatch();
            }
            if let Some(gid) = iev.appendSelectedToGroup.or(iev.addSelectedToGroup)
                && !self.selectedFaces.is_empty()
                && let Some((name, roleId)) = self
                    .namedGroups
                    .iter()
                    .find(|g| g.id == gid)
                    .map(|g| (g.name.clone(), g.roleId.clone()))
                && NamedPatchManager::createOrAppendGroup(
                    &mut self.namedGroups,
                    &name,
                    &roleId,
                    &self.selectedFaces,
                    &self.topology,
                    &self.schema,
                )
                .is_ok()
            {
                self.selectGroup(gid);
                paletteDirty = true;
                self.refreshValidationAndBadges();
            }
            if let Some(fid) = iev.hoveredInspectorFace {
                if self.hoveredFaces.insert(fid) {
                    paletteDirty = true;
                }
            }
            if let Some((gid, fid)) = iev.removeFaceFromGroup {
                let mut single = BTreeSet::new();
                single.insert(fid);
                NamedPatchManager::removeFacesFromGroup(
                    &mut self.namedGroups,
                    gid,
                    &single,
                );
                self.selectedFaces.remove(&fid);
                if self.selectedFace == fid {
                    self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
                }
                if let Some(selGid) = self.selectedGroup
                    && !self.namedGroups.iter().any(|g| g.id == selGid)
                {
                    self.selectedGroup = None;
                }
                self.syncMeshPatchesFromCad();
                self.syncInspectorTargetFromSelection();
                self.saveCurrentGeomStateSnapshot();
                paletteDirty = true;
                self.refreshValidationAndBadges();
            }
            if let Some(gid) = iev.removeSelectedFromGroup {
                NamedPatchManager::removeFacesFromGroup(
                    &mut self.namedGroups,
                    gid,
                    &self.selectedFaces,
                );
                if let Some(selGid) = self.selectedGroup
                    && !self.namedGroups.iter().any(|g| g.id == selGid)
                {
                    self.selectedGroup = None;
                }
                self.syncMeshPatchesFromCad();
                self.syncInspectorTargetFromSelection();
                self.saveCurrentGeomStateSnapshot();
                paletteDirty = true;
                self.refreshValidationAndBadges();
            }
            if let Some(gid) = iev.selectGroupFaces.or(iev.focusValidationGroup) {
                self.selectGroup(gid);
                paletteDirty = true;
            }
            if iev.selectByAngle {
                self.applyAngleSelect();
                paletteDirty = true;
            }
            if iev.growSelection {
                self.applyGrowSelection();
                paletteDirty = true;
            }
            if iev.shrinkSelection {
                self.applyShrinkSelection();
                paletteDirty = true;
            }
            if iev.clearSelection {
                self.selectedFaces.clear();
                self.selectedFace = 0;
                self.selectedGroup = None;
                self.syncInspectorTargetFromSelection();
                paletteDirty = true;
            }
            if let Some(mat) = iev.saveCustomMaterial {
                let matId = mat.id.clone();
                match self.schema.saveCustomMaterial(mat) {
                    Ok(path) => {
                        self.physicsSetup.materialId = matId;
                        self.refreshValidationAndBadges();
                        self.pushConsoleLine(format!(
                            "Command: Saved custom material to '{}'",
                            path.display()
                        ));
                    }
                    Err(e) => {
                        self.pushConsoleLine(format!(
                            "Command: Failed saving custom material: {e}"
                        ));
                    }
                }
            }
            if iev.computeInitFromInlet {
                self.computeInitialFieldsFromInlet();
            }
            if iev.runPotentialFoam {
                self.runPotentialFoamInit();
            }
            if iev.runSetFields {
                self.runSetFieldsInit();
            }
            if iev.runReconstructPar {
                self.runReconstructParWithConfig();
            }
        }
        self.inspectorBringToFront = None;
        if !closedTargets.is_empty() {
            self.openInspectors.retain(|t| !closedTargets.contains(t));
            self.showInspectorWin = !self.openInspectors.is_empty();
        }

        if self.showCalculatorsWin {
            let mut open = self.showCalculatorsWin;
            let spec = ToolWindowSpec {
                id: "calculators",
                title: "CFD Analytical Calculators",
                icon: SvgIcon::Calculator,
                widthFrac: 0.24,
                minW: inspMetrics.ctrlH * 12.5,
                maxW: inspMetrics.ctrlH * 17.0,
                maxHFrac: 0.68,
                anchorRight: false,
                rightReserve: 0.0,
                defaultPos: None,
                forceFront: self.popupBringToFront == Some("calculators"),
                resizable: false,
            };
            uiKit::toolWindow(&ctx, tokens, &mut open, &spec, |ui| {
                showCalculatorsWindow(
                    ui,
                    tokens,
                    &self.physicsSetup,
                    &self.schema,
                    &mut self.inspectorState,
                );
            });
            self.showCalculatorsWin = open;
        }

        if self.showPlotWin {
            if self.plotTab == PlotTab::Processes && self.servers.computeConnected {
                let due = self
                    .lastProcessPollAt
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(1500));
                if due {
                    self.lastProcessPollAt = Some(Instant::now());
                    self.net.send(NetCmd::ListActiveProcesses {
                        distro: (!self.settings.wslDistro.trim().is_empty())
                            .then(|| self.settings.wslDistro.clone()),
                    });
                }
            }
            if self.plotTab == PlotTab::Residuals
                && self.plotState.selectedMonitor != "Residuals"
                && self.servers.computeConnected
                && let Some(ref cdir) = self.activeCaseDir
            {
                if self.lastMonitorsPollAt.is_none_or(|t| t.elapsed() >= Duration::from_secs(3)) {
                    self.lastMonitorsPollAt = Some(Instant::now());
                    self.net.send(NetCmd::CaseMonitors {
                        caseDir: cdir.clone(),
                    });
                }
            }
            let mut open = self.showPlotWin;
            let spec = ToolWindowSpec {
                id: "residuals_monitor",
                title: "Residuals & Processes Monitor",
                icon: SvgIcon::Activity,
                widthFrac: 0.52,
                minW: inspMetrics.ctrlH * 24.0,
                maxW: inspMetrics.ctrlH * 44.0,
                maxHFrac: 0.62,
                anchorRight: false,
                rightReserve: 0.0,
                defaultPos: None,
                forceFront: self.popupBringToFront == Some("residuals_monitor"),
                resizable: false,
            };
            self.syncResidualWatcher(self.telemetry.is_empty());
            if self.solverRunning || self.activeProcesses.iter().any(|p| p.source == "wsl2") {
                ctx.request_repaint_after(Duration::from_millis(900));
            }
            let pLbl = if self.resPressureLabel.is_empty() {
                self.schema
                    .solver(&self.physicsSetup.solverId)
                    .map(|s| s.pressureField.as_str())
                    .unwrap_or("p")
            } else {
                self.resPressureLabel.as_str()
            };
            let tLbl = if self.resTurbLabel.is_empty() {
                if self.physicsSetup.turbulenceId.to_ascii_lowercase().contains("epsilon") {
                    "epsilon"
                } else {
                    "omega"
                }
            } else {
                self.resTurbLabel.as_str()
            };
            let eLbl = if self.resEnergyLabel.is_empty() {
                "h"
            } else {
                self.resEnergyLabel.as_str()
            };
            let mut plotAction = None;
            uiKit::toolWindow(&ctx, tokens, &mut open, &spec, |ui| {
                plotAction = showPlotWindow(
                    ui,
                    tokens,
                    &mut self.plotTab,
                    &mut self.plotState,
                    &self.telemetry,
                    &self.physicsSetup.residualTargets,
                    &self.caseMonitors,
                    self.solverRunning,
                    &self.activeProcesses,
                    self.totalHostRamMb,
                    self.totalWslRamMb,
                    self.totalWslCpuPct,
                    pLbl,
                    tLbl,
                    eLbl,
                );
            });
            self.showPlotWin = open;
            if let Some(act) = plotAction {
                match act {
                    PlotWindowAction::ClearResiduals => {
                        self.telemetry.clear();
                        if let Some(ref cdir) = self.activeCaseDir {
                            self.net.send(NetCmd::WatchCaseResiduals {
                                caseDir: cdir.clone(),
                                solverId: self.physicsSetup.solverId.clone(),
                                anchorToEnd: true,
                            });
                        }
                    }
                    PlotWindowAction::ExportCsv => {
                        if let Some(ref dir) = self.activeCaseDir {
                            let mut csv = String::from("iteration,field,initial,final\n");
                            for s in &self.telemetry {
                                for r in &s.residuals {
                                    csv.push_str(&format!("{},{},{},{}\n", s.iteration, r.field, r.initial, r.finalVal));
                                }
                            }
                            self.net.send(NetCmd::RemoteWriteFile {
                                caseDir: dir.clone(),
                                relPath: "freeFOAM/residuals_export.csv".into(),
                                content: csv,
                            });
                            self.pushConsoleLine("Command: Exporting residuals CSV -> freeFOAM/residuals_export.csv via Engine...".into());
                        }
                    }
                    PlotWindowAction::WriteAndStop => {
                        self.handleToolAction(ToolAction::GracefulStopSolver);
                    }
                    PlotWindowAction::KillProcessGroup { pgid, forceKill } => {
                        self.net.send(NetCmd::KillProcessGroup {
                            distro: (!self.settings.wslDistro.trim().is_empty())
                                .then(|| self.settings.wslDistro.clone()),
                            targetPgid: pgid,
                            forceKill,
                        });
                    }
                    PlotWindowAction::RefreshProcesses => {
                        self.lastProcessPollAt = Some(Instant::now());
                        self.net.send(NetCmd::ListActiveProcesses {
                            distro: (!self.settings.wslDistro.trim().is_empty())
                                .then(|| self.settings.wslDistro.clone()),
                        });
                    }
                }
            }
        }

        if self.newCaseWizard.open {
            let isRemote = self.settings.connectionMode.isRemote();
            let hostLbl = if isRemote {
                if self.settings.connectionMode == freeFOAMProtocol::ConnectionMode::RemoteSsh {
                    self.settings.remoteSshTarget.clone()
                } else {
                    self.settings.remoteLanHost.clone()
                }
            } else {
                String::new()
            };
            let ncwEv = showNewCaseWizard(
                &ctx,
                tokens,
                &mut self.newCaseWizard,
                &self.schema,
                isRemote,
                &hostLbl,
            );
            if ncwEv.refreshTutorials {
                let distro = (!self.settings.wslDistro.trim().is_empty())
                    .then(|| self.settings.wslDistro.clone());
                self.net.send(NetCmd::RemoteCaseTutorials { distro });
            }
            if let Some(req) = ncwEv.createRequest {
                if !self.servers.computeConnected {
                    self.newCaseWizard.errorMsg = Some(
                        "Compute Engine is offline — start freeFOAMEngine before creating a case.".into(),
                    );
                    self.newCaseWizard.open = true;
                } else {
                    let distro = (!self.settings.wslDistro.trim().is_empty())
                        .then(|| self.settings.wslDistro.clone());
                    let isLocalClone = req.mode == WizardCreationMode::CloneTutorialOrCase
                        && req.cloneSource == crate::ui::newCaseWizard::CloneSourceKind::LocalFolder;
                    let modeStr = match req.mode {
                        WizardCreationMode::PhysicsGuided => "physics",
                        WizardCreationMode::CloneTutorialOrCase => {
                            if isLocalClone { "localClone" } else { "tutorial" }
                        }
                        WizardCreationMode::MinimalSkeleton => "skeleton",
                    };
                    let refPath = if isLocalClone {
                        (!req.localCloneDir.is_empty()).then(|| req.localCloneDir.clone())
                    } else {
                        (!req.tutorialRelPath.is_empty()).then(|| req.tutorialRelPath.clone())
                    };
                    self.meshSetup.mesher = req.mesher;
                    self.physicsSetup = req.setup.clone();
                    self.syncSolverCfgFromPhysics();
                    self.net.send(NetCmd::RemoteCaseCreate(
                        freeFOAMProtocol::CaseCreatePayload {
                            caseName: req.caseName.clone(),
                            parentDir: (!req.parentDir.trim().is_empty())
                                .then(|| req.parentDir.clone()),
                            mode: modeStr.into(),
                            tutorialRelPath: refPath,
                            distro,
                            setup: req.setup,
                            groups: Vec::new(),
                        },
                    ));
                    if let Some(ref cadSrc) = req.cadFilePath {
                        self.pendingImportCadPaths.push(PathBuf::from(cadSrc));
                    }
                }
            }
        }

        if self.remoteSyncDialog.open {
            let rsdEv = showRemoteSyncDialog(&ctx, tokens, &mut self.remoteSyncDialog);
            if rsdEv.refreshServerCases {
                let root = (!self.remoteSyncDialog.serverWorkspace.trim().is_empty())
                    .then(|| self.remoteSyncDialog.serverWorkspace.clone());
                self.net.send(NetCmd::RemoteCaseList { root });
            }
            if let Some((localDir, caseName, serverWorkspace, filter)) = rsdEv.uploadConfirmed {
                self.net.send(NetCmd::RemoteUploadArchive {
                    localDir,
                    caseName,
                    serverWorkspace,
                    filter,
                });
            }
            if let Some(serverDir) = rsdEv.openServerCase {
                self.remoteSyncDialog.open = false;
                self.resetWorkspace();
                self.activeCaseDir = Some(serverDir.clone());
                self.projectName = Path::new(&serverDir)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("remoteCase")
                    .to_string();
                self.requestCaseSnapshot(&serverDir);
                self.syncResidualWatcher(true);
                self.net.send(NetCmd::RemoteCaseTree { caseDir: serverDir.clone() });
                let wslDir = winToWslPath(Path::new(&serverDir));
                self.net.send(NetCmd::PtyCommand(format!("cd \"{wslDir}\"")));
                self.pushConsoleLine(format!("Command: Opened remote case '{serverDir}'."));
            }
        }

        if let Some((bid, mut draftName)) = self.renameBodyModal.take() {
            let outcome = uiKit::promptModal(
                &ctx,
                tokens,
                "ff_rename_body_modal",
                "Rename Body",
                SvgIcon::PencilSketch,
                Some("Updates both Studio UI and SMLib B-Rep session"),
                "Body Name",
                &mut draftName,
                "e.g. fluidDomain, solidTube",
                "Rename",
            );
            match outcome {
                crate::ui::dialogs::DialogOutcome::Apply => {
                    let clean = sanitizeSolidName(&draftName);
                    if !clean.is_empty() {
                        if let Some(b) = self.bodies.iter_mut().find(|b| b.bodyId == bid) {
                            b.name = clean.clone();
                        }
                        if self.servers.cadConnected {
                            self.dispatchCadOp(
                                CadOpCodeSpec::RenameBody,
                                CadOpParamsSpec {
                                    bodyId: bid,
                                    name: clean.clone(),
                                    ..CadOpParamsSpec::default()
                                },
                                format!("Rename Body #{bid} -> {clean}"),
                                false,
                            );
                        }
                    }
                }
                crate::ui::dialogs::DialogOutcome::None => {
                    self.renameBodyModal = Some((bid, draftName));
                }
                _ => {}
            }
        }

        if let Some((gid, mut draftName)) = self.renameGroupModal.take() {
            let outcome = uiKit::promptModal(
                &ctx,
                tokens,
                "ff_rename_named_patch_modal",
                "Rename Named Patch",
                SvgIcon::PencilSketch,
                Some("Enter a valid OpenFOAM boundary patch name"),
                "Patch Name",
                &mut draftName,
                "e.g. inlet, outlet, wallTube",
                "Rename",
            );
            match outcome {
                crate::ui::dialogs::DialogOutcome::Apply => {
                    let clean = sanitizeSolidName(&draftName);
                    let dup = self
                        .namedGroups
                        .iter()
                        .any(|g| g.id != gid && g.name.eq_ignore_ascii_case(&clean));
                    if !clean.is_empty() && !dup {
                        if let Some(g) = self.namedGroups.iter_mut().find(|g| g.id == gid) {
                            let oldName = g.name.clone();
                            g.name = clean.clone();
                            self.pushConsoleLine(format!(
                                "Command: Renamed Named Patch '{oldName}' -> '{clean}'."
                            ));
                        }
                        self.syncMeshPatchesFromCad();
                        self.refreshValidationAndBadges();
                    } else if dup {
                        self.pushConsoleLine(format!(
                            "Command: Rename rejected — Named Patch '{clean}' already exists."
                        ));
                    }
                }
                crate::ui::dialogs::DialogOutcome::None => {
                    self.renameGroupModal = Some((gid, draftName));
                }
                _ => {}
            }
        }

        if let Some((sourceIds, mut draftName, mut draftRole)) = self.mergeGroupsModal.take() {
            let mut mcfg = crate::ui::dialogs::DialogShellConfig::modal(
                "ffMergeNamedPatchesModal",
                "Merge Selected Patches",
                SvgIcon::Layers,
            );
            let subTxt = format!("Combine {} selected Named Patches into a single boundary patch", sourceIds.len());
            mcfg.subtitle = Some(&subTxt);
            mcfg.width = 430.0;
            mcfg.maxBodyHeight = 220.0;
            mcfg.primaryLabel = "Merge Patches";
            mcfg.primaryIcon = Some(SvgIcon::Layers);
            mcfg.primaryDisabled = draftName.trim().is_empty();
            let schemaRef = &self.schema;
            let outcome = crate::ui::dialogs::DialogShell::show(&ctx, tokens, &mcfg, |ui| {
                uiKit::formGrid(ui, "ffMergePatchForm", |ui| {
                    uiKit::formRow(ui, tokens, "New Patch Name", "", |ui, fm| {
                        let _ = uiKit::textInput(
                            ui,
                            tokens,
                            fm,
                            &mut draftName,
                            fm.ctrlH * 11.0,
                            "e.g. outlets_merged",
                        );
                    });
                    uiKit::formRow(ui, tokens, "CFD Role", "", |ui, fm| {
                        let curRoleLbl = schemaRef
                            .role(&draftRole)
                            .map(|r| r.label.clone())
                            .unwrap_or_else(|| draftRole.clone());
                        uiKit::dropdown(
                            ui,
                            tokens,
                            fm,
                            "ffMergePatchRoleDd",
                            &curRoleLbl,
                            DropdownWidth::Fill,
                            |ui, dm| {
                                for role in &schemaRef.roles {
                                    if uiKit::dropdownItem(
                                        ui,
                                        tokens,
                                        dm,
                                        draftRole == role.id,
                                        &role.label,
                                    ) {
                                        draftRole = role.id.clone();
                                    }
                                }
                            },
                        );
                    });
                });
            });
            match outcome {
                crate::ui::dialogs::DialogOutcome::Apply => {
                    let cleanName = sanitizeSolidName(draftName.trim());
                    if !cleanName.is_empty() && !sourceIds.is_empty() {
                        let targetId = sourceIds[0];
                        let rest: Vec<u32> = sourceIds.iter().copied().skip(1).collect();
                        NamedPatchManager::mergeGroups(
                            &mut self.namedGroups,
                            targetId,
                            &rest,
                            &self.topology,
                        );
                        if let Some(g) = self.namedGroups.iter_mut().find(|g| g.id == targetId) {
                            g.name = cleanName.clone();
                            g.roleId = draftRole.clone();
                            g.fieldBcs.clear();
                        }
                        self.treeState.selectedGroups.clear();
                        self.treeState.selectedGroups.insert(targetId);
                        self.syncMeshPatchesFromCad();
                        self.autoWriteMeshDictsIfReady();
                        self.selectGroup(targetId);
                        self.refreshValidationAndBadges();
                        self.markCaseDirty();
                        let _ = self.saveCaseProject();
                        self.pushConsoleLine(format!(
                            "Command: Merged {} patches into new patch '{}' ({})",
                            sourceIds.len(),
                            cleanName,
                            draftRole
                        ));
                    }
                }
                crate::ui::dialogs::DialogOutcome::None => {
                    self.mergeGroupsModal = Some((sourceIds, draftName, draftRole));
                }
                _ => {}
            }
        }

        if self.screenCapture.open {
            let capEv = showScreenCaptureDialog(&ctx, tokens, &mut self.screenCapture);
            if capEv.confirmCapture {
                let [cw, ch] = self.screenCapture.targetResolution();
                let mut proceed = true;
                let mut savePath = None;
                if self.screenCapture.mode == CaptureOutputMode::CurrentViewPng {
                    let stem = sanitizeCaptureFileName(&self.screenCapture.label);
                    let defaultName = format!("{stem}.png");
                    let mut fd = rfd::FileDialog::new()
                        .set_title("Save Screen Capture (PNG)")
                        .add_filter("PNG Image", &["png"])
                        .set_file_name(&defaultName);
                    if let Some(ref dir) = self.activeCaseDir {
                        fd = fd.set_directory(dir);
                    }
                    if let Some(p) = fd.save_file() {
                        savePath = Some(p);
                    } else {
                        proceed = false;
                    }
                }
                if proceed {
                    let mut capCam = self.camera;
                    if self.screenCapture.wholeModel {
                        let (mn, mx) = self.activeFitBbox();
                        capCam.fitBbox(mn, mx);
                    }
                    let bg = self.screenCapture.background;
                    let darkBanner = match bg {
                        CaptureBackgroundMode::Viewport => self.settings.darkMode,
                        CaptureBackgroundMode::White | CaptureBackgroundMode::Transparent => false,
                    };
                    self.screenCapture.pendingDelivery = Some(PendingCaptureDelivery {
                        label: self.screenCapture.label.clone(),
                        comment: self.screenCapture.comment.clone(),
                        insertDateTime: self.screenCapture.insertDateTime,
                        stampCaption: self.screenCapture.stampCaption,
                        mode: self.screenCapture.mode,
                        background: bg,
                        darkBanner,
                        savePath,
                    });
                    if let Ok(mut shared) = self.gpuShared.lock() {
                        shared.captureRequest = Some(CaptureRequest {
                            width: cw,
                            height: ch,
                            camera: capCam,
                            background: bg,
                            includeGridAndAxes: self.screenCapture.includeGridAndAxes,
                        });
                    }
                    self.screenCapture.open = false;
                    ctx.request_repaint();
                }
            }
        }

        if let Some(capRes) = self.gpuShared.lock().ok().and_then(|mut s| s.captureResult.take()) {
            if let Some(delivery) = self.screenCapture.pendingDelivery.take() {
                match finalizeCaptureDelivery(&delivery, capRes.width, capRes.height, capRes.rgba) {
                    Ok(msg) => self.pushConsoleLine(format!("Command: {msg}")),
                    Err(err) => self.pushConsoleLine(format!("Command: Screen capture failed: {err}")),
                }
            }
        }

        if self.showGraphicsWin {
            let (tris, edges, vramBytes) = self
                .gpuShared
                .lock()
                .map(|s| (s.uploadedTris, s.uploadedEdges, s.uploadedVramBytes))
                .unwrap_or((0, 0, 0));
            let gfxEv = showGraphicsPopup(
                &ctx,
                tokens,
                &mut self.showGraphicsWin,
                &mut self.graphicsTab,
                &mut self.settings.graphics,
                &self.bootGraphics,
                &self.gpuDiag,
                vramBytes,
                tris,
                edges,
                self.lastFrameMs,
            );
            if gfxEv.changed {
                self.settings.graphics = self.settings.graphics.clone().sanitized();
                self.settings.graphics.saveToDisk();
                ctx.request_repaint();
            }
        }

        if self.showSettingsWin {
            let activeCache = self.activeCacheDir();
            let sev: SettingsEvents = showSettingsWindow(
                &ctx,
                tokens,
                &mut self.showSettingsWin,
                &mut self.settingsCat,
                &mut self.settings,
                &mut self.servers,
                &self.etagHex,
                self.activeCaseDir.as_deref(),
                &activeCache,
                &self.discoveredWslDistros,
            );
            if sev.clearCache {
                self.net.send(NetCmd::ClearCache {
                    cacheDir: activeCache.clone(),
                });
                self.pushConsoleLine(format!("Command: Clearing cache directory '{activeCache}' via Engine..."));
            }
            if sev.exportSchemas {
                let targetDir = PhysicsSchemaRegistry::userSchemaDir();
                match PhysicsSchemaRegistry::exportDefaultSchemas(&targetDir) {
                    Ok(count) => {
                        self.pushConsoleLine(format!(
                            "Command: Exported {count} default schema FFB files to '{}'.",
                            targetDir.display()
                        ));
                    }
                    Err(e) => {
                        self.pushConsoleLine(format!(
                            "Command: Failed exporting default schemas: {e}"
                        ));
                    }
                }
            }
        }

        let mut importAction = PreImportAction::None;
        if let Some(ref mut dlg) = self.preImport {
            importAction = showPreImportDialog(&ctx, tokens, dlg);
        }
        match importAction {
            PreImportAction::Confirm => {
                if let Some(dlg) = self.preImport.take() {
                    let cacheDir = self.activeCacheDir();
                    let req = dlg.buildRequest(cacheDir.clone());
                    self.cadBusy = Some((
                        format!(
                            "Importing '{}' -> SI meters ({}) via Server 1...",
                            req.displayName, req.unitMode
                        ),
                        Instant::now(),
                    ));
                    self.pushConsoleLine(format!(
                        "Command: Importing '{}' (unit={}, scale={:.6}, origin={}) -> cache '{cacheDir}'",
                        req.displayName, req.unitMode, req.scale, req.originMode
                    ));
                    self.net.send(NetCmd::CadImport(req));
                }
            }
            PreImportAction::Cancel => {
                self.preImport = None;
            }
            PreImportAction::None => {}
        }

        if paletteDirty {
            self.syncPaletteToGpu();
        }
        if let Some(dirtyAt) = self.caseSyncDirtyAt {
            let rem = Duration::from_millis(260).saturating_sub(dirtyAt.elapsed());
            ctx.request_repaint_after(rem.max(Duration::from_millis(16)));
        }
        if let Some(meshDirtyAt) = self.meshSyncDirtyAt {
            let rem = Duration::from_millis(310).saturating_sub(meshDirtyAt.elapsed());
            ctx.request_repaint_after(rem.max(Duration::from_millis(16)));
        }
        let mut copiedTexts: Vec<String> = Vec::new();
        ctx.output_mut(|o| {
            for cmd in &o.commands {
                if let egui::OutputCommand::CopyText(txt) = cmd {
                    copiedTexts.push(txt.clone());
                }
            }
        });
        if !copiedTexts.is_empty() {
            for txt in copiedTexts {
                let _ = crate::ui::screenCapture::setClipboardText(&txt);
            }
            self.lastOsClipSeq = crate::ui::screenCapture::getClipboardSequenceNumber();
        } else {
            let curSeq = crate::ui::screenCapture::getClipboardSequenceNumber();
            if curSeq != 0 && curSeq != self.lastOsClipSeq {
                self.lastOsClipSeq = curSeq;
                if let Some(osTxt) = crate::ui::screenCapture::getClipboardText()
                    && !osTxt.is_empty()
                {
                    ctx.copy_text(osTxt);
                }
            }
        }
        self.popupBringToFront = None;
        self.tickUiAudit(&ctx);
    }
}
