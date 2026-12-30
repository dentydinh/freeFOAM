use super::*;
use freeFOAMProtocol::{
    GeomStateSnapshot,
};

impl FreeFoamApp {
    pub(super) fn saveCurrentGeomStateSnapshot(&self) {
        let Some(ref sh) = self.sourceHash else {
            return;
        };
        if sh.is_empty() || self.activeCaseDir.is_none() {
            return;
        }
        let cacheDir = self.activeCacheDir();
        if cacheDir.is_empty() {
            return;
        }
        let snap = GeomStateSnapshot {
            sourceHash: sh.clone(),
            chainHash: self.chainHash.clone().unwrap_or_default(),
            sourceName: self.projectName.clone(),
            namedGroups: self.namedGroups.clone(),
            patchRefinements: self.meshSetup.patchRefinements.clone(),
            history: self.history.clone(),
            rollbackIndex: self.rollbackIndex,
        };
        let _ = snap.saveToCache(Path::new(&cacheDir));
    }

    pub(super) fn saveCaseIntegrityToCache(&self) {
        if self.activeCaseDir.is_none() {
            return;
        }
        let cacheDir = self.activeCacheDir();
        if !cacheDir.is_empty() {
            let _ = self.caseIntegrity.saveToCache(Path::new(&cacheDir));
        }
    }

    pub(super) fn reconcileGeometryStateByHash(
        &mut self,
        nextSourceHash: Option<&str>,
        nextChainHash: Option<&str>,
        nextSourceName: &str,
        append: bool,
        isInternalCadOp: bool,
    ) -> bool {
        let nextSh = nextSourceHash.unwrap_or_default();
        let nextCh = nextChainHash.unwrap_or_default();
        let prevSh = self.sourceHash.clone().unwrap_or_default();

        if append || isInternalCadOp {
            if !nextCh.is_empty() {
                self.caseIntegrity.activeChainHash = nextCh.to_string();
            }
            self.saveCaseIntegrityToCache();
            self.refreshCaseIntegrity();
            return false;
        }

        if nextSh.is_empty() || nextSh == prevSh {
            if !nextSh.is_empty() {
                self.caseIntegrity.activeSourceHash = nextSh.to_string();
            }
            if !nextCh.is_empty() {
                self.caseIntegrity.activeChainHash = nextCh.to_string();
            }
            self.saveCaseIntegrityToCache();
            self.refreshCaseIntegrity();
            return false;
        }

        let cacheDir = self.activeCacheDir();
        if !prevSh.is_empty() && (!self.namedGroups.is_empty() || !self.history.is_empty()) {
            let prevSnap = GeomStateSnapshot {
                sourceHash: prevSh.clone(),
                chainHash: self.chainHash.clone().unwrap_or_default(),
                sourceName: self.projectName.clone(),
                namedGroups: self.namedGroups.clone(),
                patchRefinements: self.meshSetup.patchRefinements.clone(),
                history: self.history.clone(),
                rollbackIndex: self.rollbackIndex,
            };
            if !cacheDir.is_empty() {
                let _ = prevSnap.saveToCache(Path::new(&cacheDir));
            }
            self.caseIntegrity.prevSourceHash = prevSh.clone();
            self.caseIntegrity.prevSourceName = self.projectName.clone();
        }

        let prevCount = self.namedGroups.len();
        self.namedGroups.clear();
        self.selectedGroup = None;
        self.treeState.selectedGroups.clear();
        self.treeState.groupAnchor = None;
        self.treeState.selectedBodies.clear();
        self.treeState.bodyAnchor = None;
        self.treeState.namedPatchesOpen = false;
        self.bcBadgesCache.clear();
        self.meshSetup.patchRefinements.clear();

        let mut remounted = false;
        if !cacheDir.is_empty()
            && let Ok(cached) = GeomStateSnapshot::loadFromCache(Path::new(&cacheDir), nextSh)
        {
            let restCount = cached.namedGroups.len();
            self.namedGroups = cached.namedGroups;
            self.meshSetup.patchRefinements = cached.patchRefinements;
            if !cached.history.is_empty() {
                self.history = cached.history;
                self.rollbackIndex = cached.rollbackIndex.min(self.history.len());
                self.nextOpId = self.history.iter().map(|h| h.id).max().unwrap_or(0) + 1;
            }
            remounted = !self.namedGroups.is_empty();
            self.pushConsoleLine(format!(
                "Command: [HashGate] Cache HIT '{}' ({nextSourceName}) -> mounted {restCount} Named Patch(es), {} history op(s).",
                &nextSh[..nextSh.len().min(8)],
                self.history.len()
            ));
        } else if prevCount > 0 {
            self.pushConsoleLine(format!(
                "Command: [HashGate] New CAD '{}' ({nextSourceName}) -> detached {prevCount} previous Named Patch(es) to geomState/{}.ffb (non-destructive).",
                &nextSh[..nextSh.len().min(8)],
                &prevSh[..prevSh.len().min(8)]
            ));
        }

        self.caseIntegrity.activeSourceHash = nextSh.to_string();
        self.caseIntegrity.activeChainHash = nextCh.to_string();
        self.saveCaseIntegrityToCache();
        self.refreshCaseIntegrity();
        remounted
    }

    pub(super) fn rematchNamedPatchesFromPreviousCad(&mut self) {
        let prevSh = self.caseIntegrity.prevSourceHash.clone();
        if prevSh.is_empty() {
            self.pushConsoleLine("Command: [HashGate] No previous CAD cache available for rematch.".into());
            return;
        }
        let cacheDir = self.activeCacheDir();
        let Ok(mut snap) = GeomStateSnapshot::loadFromCache(Path::new(&cacheDir), &prevSh) else {
            self.pushConsoleLine(format!("Command: [HashGate] Previous geomState/{prevSh}.ffb not found."));
            return;
        };
        let totalBefore = snap.namedGroups.len();
        for g in &mut snap.namedGroups {
            g.faceIds.clear();
        }
        NamedPatchManager::rematchAfterReload(&mut snap.namedGroups, &self.topology);
        snap.namedGroups.retain(|g| !g.faceIds.is_empty());
        let matchedCount = snap.namedGroups.len();
        if matchedCount == 0 {
            self.pushConsoleLine(format!(
                "Command: [HashGate] Rematch from '{}' matched 0/{totalBefore} groups (geometry differs too much).",
                snap.sourceName
            ));
            return;
        }
        self.namedGroups = snap.namedGroups;
        self.syncMeshPatchesFromCad();
        self.syncPaletteToGpu();
        self.refreshValidationAndBadges();
        self.saveCurrentGeomStateSnapshot();
        self.pushConsoleLine(format!(
            "Command: [HashGate] Rematched {matchedCount}/{totalBefore} Named Patch(es) from '{}'.",
            snap.sourceName
        ));
    }

    pub(super) fn refreshCaseIntegrity(&mut self) {
        if self.activeCaseDir.is_none() {
            self.meshStaleVsCad = false;
            self.decompStale = false;
            self.hasProcessorDirs = false;
            return;
        }
        let liveMeshHash = (self.lastServerPolyMeshHash != 0).then_some(self.lastServerPolyMeshHash);
        self.hasProcessorDirs = self
            .meshObject
            .as_ref()
            .is_some_and(|m| m.decomposed || m.processorCount > 0);

        if let Some(mh) = liveMeshHash {
            self.caseIntegrity.meshHash = mh;
            self.meshStaleVsCad = !self.caseIntegrity.meshSourceHash.is_empty()
                && self
                    .sourceHash
                    .as_deref()
                    .is_some_and(|sh| !sh.is_empty() && sh != self.caseIntegrity.meshSourceHash);
            let nProcs = self.physicsSetup.nProcs.max(1);
            let methodStr = self.physicsSetup.decomposeMethod.label();
            self.decompStale = nProcs > 1
                && self.hasProcessorDirs
                && ((self.caseIntegrity.decompMeshHash != 0 && self.caseIntegrity.decompMeshHash != mh)
                    || (self.caseIntegrity.dictsHash != 0
                        && self.caseIntegrity.dictsHash != self.caseIntegrity.decompDictsHash)
                    || (self.caseIntegrity.decompNProcs != 0 && self.caseIntegrity.decompNProcs != nProcs)
                    || (!self.caseIntegrity.decompMethod.is_empty()
                        && self.caseIntegrity.decompMethod != methodStr));
        } else {
            self.caseIntegrity.meshHash = 0;
            self.meshStaleVsCad = false;
            self.decompStale = false;
        }
    }

    pub(super) fn stampMeshCompleted(&mut self) {
        if self.activeCaseDir.is_none() {
            return;
        }
        let mh = self.lastServerPolyMeshHash;
        if mh != 0 {
            self.caseIntegrity.meshHash = mh;
            if let Some(ref sh) = self.sourceHash {
                self.caseIntegrity.meshSourceHash = sh.clone();
            }
            if let Some(ref ch) = self.chainHash {
                self.caseIntegrity.meshChainHash = ch.clone();
            }
            self.saveCaseIntegrityToCache();
        }
        self.refreshCaseIntegrity();
    }

    pub(super) fn stampDecomposeCompleted(&mut self) {
        if self.activeCaseDir.is_none() {
            return;
        }
        let mh = self.lastServerPolyMeshHash;
        if mh != 0 {
            self.caseIntegrity.meshHash = mh;
            self.caseIntegrity.decompMeshHash = mh;
            self.caseIntegrity.decompDictsHash = self.caseIntegrity.dictsHash;
            self.caseIntegrity.decompNProcs = self.physicsSetup.nProcs.max(1);
            self.caseIntegrity.decompMethod = self.physicsSetup.decomposeMethod.label().to_string();
            self.saveCaseIntegrityToCache();
        }
        self.refreshCaseIntegrity();
    }

    pub(super) fn cleanPolyMeshAction(&mut self, includeProcessors: bool) {
        if self.activeCaseDir.is_none() {
            return;
        }
        let cmd = if includeProcessors {
            r#"foamCleanPolyMesh; [ -f "$WM_PROJECT_DIR/bin/tools/CleanFunctions" ] && . "$WM_PROJECT_DIR/bin/tools/CleanFunctions" && cleanSnappyFiles; rm -rf processor*"#.to_string()
        } else {
            r#"foamCleanPolyMesh; [ -f "$WM_PROJECT_DIR/bin/tools/CleanFunctions" ] && . "$WM_PROJECT_DIR/bin/tools/CleanFunctions" && cleanSnappyFiles"#.to_string()
        };
        self.clearLoadedMeshState();
        self.caseIntegrity.meshHash = 0;
        self.caseIntegrity.meshSourceHash.clear();
        self.caseIntegrity.meshChainHash.clear();
        if includeProcessors {
            self.caseIntegrity.decompMeshHash = 0;
            self.caseIntegrity.decompDictsHash = 0;
            self.caseIntegrity.decompNProcs = 0;
            self.hasProcessorDirs = false;
        }
        self.meshStaleVsCad = false;
        self.decompStale = false;
        self.saveCaseIntegrityToCache();
        self.runOpenfoamUtility(
            if includeProcessors { "foamCleanPolyMesh + processors" } else { "foamCleanPolyMesh" },
            cmd,
        );
    }

    pub(super) fn cleanTimeDirsAction(&mut self) {
        if self.activeCaseDir.is_none() {
            return;
        }
        self.telemetry.clear();
        self.runOpenfoamUtility(
            "foamListTimes -rm",
            "foamListTimes -rm; [ -d processor0 ] && foamListTimes -rm -processor || true".into(),
        );
    }

    pub(super) fn cleanPostProcessingAction(&mut self) {
        if self.activeCaseDir.is_none() {
            return;
        }
        self.runOpenfoamUtility(
            "cleanPostProcessing",
            r#"[ -f "$WM_PROJECT_DIR/bin/tools/CleanFunctions" ] && . "$WM_PROJECT_DIR/bin/tools/CleanFunctions" && cleanPostProcessing || rm -rf postProcessing VTK Ensight cuttingPlane surfaceSampling"#.into(),
        );
    }

    pub(super) fn applyBodyTreeClick(&mut self, bid: u32, ctrl: bool, shift: bool) {
        self.selectedGroup = None;
        self.treeState.selectedGroups.clear();
        self.treeState.groupAnchor = None;
        self.selectedMeshPatch = None;
        self.treeState.selectedMeshPatches.clear();
        self.treeState.meshPatchAnchor = None;
        if shift {
            let anchorId = self.treeState.bodyAnchor.unwrap_or(bid);
            let posA = self.bodies.iter().position(|b| b.bodyId == anchorId);
            let posB = self.bodies.iter().position(|b| b.bodyId == bid);
            if let (Some(ia), Some(ib)) = (posA, posB) {
                if !ctrl {
                    self.treeState.selectedBodies.clear();
                }
                let (lo, hi) = if ia <= ib { (ia, ib) } else { (ib, ia) };
                for b in &self.bodies[lo..=hi] {
                    self.treeState.selectedBodies.insert(b.bodyId);
                }
            } else {
                if !ctrl {
                    self.treeState.selectedBodies.clear();
                }
                self.treeState.selectedBodies.insert(bid);
            }
            if self.treeState.bodyAnchor.is_none() {
                self.treeState.bodyAnchor = Some(anchorId);
            }
        } else if ctrl {
            if !self.treeState.selectedBodies.remove(&bid) {
                self.treeState.selectedBodies.insert(bid);
            }
            self.treeState.bodyAnchor = Some(bid);
        } else {
            self.treeState.selectedBodies.clear();
            self.treeState.selectedBodies.insert(bid);
            self.treeState.bodyAnchor = Some(bid);
        }
        self.selectedFaces.clear();
        for p in &self.patches {
            if self.treeState.selectedBodies.contains(&p.bodyId) && p.visible && !p.suppressed {
                self.selectedFaces.insert(p.faceId);
            }
        }
        self.selectedFace = self.selectedFaces.iter().next().copied().unwrap_or(0);
        self.syncInspectorTargetFromSelection();
    }
}
