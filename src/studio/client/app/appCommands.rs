use super::*;
use crate::app::appMesh::sanitizeSolidName;
use freeFOAMProtocol::{BcParamValue, CaseSnapshotDto, FieldBcConfig, MeshPatchRecord};

impl FreeFoamApp {
    pub(super) fn markCaseDirty(&mut self) {
        self.markCaseDirtyDomain(CaseDirtyMask::all());
    }

    pub(super) fn markCaseDirtyDomain(&mut self, mask: CaseDirtyMask) {
        self.caseDirtyMask.merge(mask);
        if mask.decomposePar || mask.turbulence || mask.initialFields {
            self.decompStale = true;
            if mask.turbulence || mask.initialFields {
                self.caseIntegrity.decompDictsHash = 0;
            }
        }
        if self.activeCaseDir.is_some() {
            self.caseSyncDirtyAt = Some(Instant::now());
        }
    }

    pub(super) fn selectedOfBashrc(&self) -> Option<String> {
        if !self.physicsSetup.ofVersion.is_empty()
            && let Some(inst) = self
                .discoveredOfInstalls
                .iter()
                .find(|i| i.id == self.physicsSetup.ofVersion && !i.bashrc.trim().is_empty())
        {
            return Some(inst.bashrc.trim().to_string());
        }
        None
    }

    pub(super) fn collectCasePatchEdits(&self) -> Vec<CaseDictEditDto> {
        let mut edits = Vec::new();
        let mask = if self.caseDirtyMask.any() {
            self.caseDirtyMask
        } else {
            CaseDirtyMask {
                controlDict: true,
                decomposePar: true,
                ..CaseDirtyMask::default()
            }
        };
        let mut pushKv = |rel: &str, kp: Vec<&str>, val: String| {
            edits.push(CaseDictEditDto {
                relPath: rel.to_string(),
                keyPath: kp.into_iter().map(str::to_string).collect(),
                value: val,
                ..CaseDictEditDto::default()
            });
        };
        let fmtF = freeFOAMProtocol::formatOpenFoamScalar;
        let solverMeta = self.schema.solver(&self.physicsSetup.solverId);
        let isTransient = solverMeta.is_some_and(|s| s.timeMode == "transient");

        if mask.controlDict {
            let cd = &self.physicsSetup.controlDict;
            pushKv("system/controlDict", vec!["application"], self.physicsSetup.solverId.clone());
            if !cd.startFrom.is_empty() {
                pushKv("system/controlDict", vec!["startFrom"], cd.startFrom.clone());
            }
            if !cd.stopAt.is_empty() {
                pushKv("system/controlDict", vec!["stopAt"], cd.stopAt.clone());
            }
            pushKv("system/controlDict", vec!["endTime"], fmtF(self.physicsSetup.endTime));
            pushKv("system/controlDict", vec!["deltaT"], fmtF(self.physicsSetup.deltaT));
            if !cd.writeControl.is_empty() {
                pushKv("system/controlDict", vec!["writeControl"], cd.writeControl.clone());
            }
            pushKv("system/controlDict", vec!["writeInterval"], fmtF(self.physicsSetup.writeInterval));
            pushKv("system/controlDict", vec!["purgeWrite"], self.physicsSetup.purgeWrite.to_string());
            if !cd.writeFormat.is_empty() {
                pushKv("system/controlDict", vec!["writeFormat"], cd.writeFormat.clone());
            }
            if cd.writePrecision > 0 {
                pushKv("system/controlDict", vec!["writePrecision"], cd.writePrecision.to_string());
            }
            pushKv(
                "system/controlDict",
                vec!["writeCompression"],
                if cd.writeCompression { "on".into() } else { "off".into() },
            );
            if !cd.timeFormat.is_empty() {
                pushKv("system/controlDict", vec!["timeFormat"], cd.timeFormat.clone());
            }
            if isTransient {
                pushKv(
                    "system/controlDict",
                    vec!["adjustTimeStep"],
                    if cd.adjustTimeStep { "yes".into() } else { "no".into() },
                );
                if cd.maxCo > 0.0 {
                    pushKv("system/controlDict", vec!["maxCo"], fmtF(cd.maxCo));
                }
                if cd.maxDeltaT > 0.0 {
                    pushKv("system/controlDict", vec!["maxDeltaT"], fmtF(cd.maxDeltaT));
                }
            }
        }

        if mask.decomposePar {
            let nProcs = self.physicsSetup.nProcs.max(1);
            let method = self.physicsSetup.decomposeMethod.label();
            pushKv("system/decomposeParDict", vec!["numberOfSubdomains"], nProcs.to_string());
            pushKv("system/decomposeParDict", vec!["method"], method.to_string());
            if matches!(
                self.physicsSetup.decomposeMethod,
                freeFOAMProtocol::DecomposeMethod::Simple | freeFOAMProtocol::DecomposeMethod::Hierarchical
            ) {
                let divs = self
                    .physicsSetup
                    .decomposeDivisions
                    .unwrap_or_else(|| {
                        let d = freeFOAMProtocol::autoFactorizeDecomp(nProcs);
                        [d[0] as u32, d[1] as u32, d[2] as u32]
                    });
                let coeffKey = if self.physicsSetup.decomposeMethod == freeFOAMProtocol::DecomposeMethod::Simple {
                    "simpleCoeffs"
                } else {
                    "hierarchicalCoeffs"
                };
                pushKv(
                    "system/decomposeParDict",
                    vec![coeffKey, "n"],
                    format!("({} {} {})", divs[0].max(1), divs[1].max(1), divs[2].max(1)),
                );
            }
        }

        if mask.turbulence {
            let turbRel = if self.physicsSetup.ofFlavor == freeFOAMProtocol::OpenFoamFlavor::OpenFoamOrg {
                "constant/momentumTransport"
            } else {
                "constant/turbulenceProperties"
            };
            let tid = self.physicsSetup.turbulenceId.trim();
            if tid.eq_ignore_ascii_case("laminar") {
                pushKv(turbRel, vec!["simulationType"], "laminar".into());
            } else if !tid.is_empty() {
                let isLes = self
                    .schema
                    .turbulence(tid)
                    .is_some_and(|t| t.simulationType.eq_ignore_ascii_case("LES"));
                if isLes {
                    pushKv(turbRel, vec!["simulationType"], "LES".into());
                    pushKv(turbRel, vec!["LES", "LESModel"], tid.to_string());
                    pushKv(turbRel, vec!["LES", "turbulence"], "on".into());
                    pushKv(turbRel, vec!["LES", "printCoeffs"], "on".into());
                    pushKv(turbRel, vec!["LES", "delta"], "cubeRootVol".into());
                    pushKv(
                        turbRel,
                        vec!["LES", "cubeRootVolCoeffs", "deltaCoeff"],
                        "1".into(),
                    );
                } else {
                    pushKv(turbRel, vec!["simulationType"], "RAS".into());
                    pushKv(turbRel, vec!["RAS", "RASModel"], tid.to_string());
                }
            }
        }

        if mask.gravity && solverMeta.is_some_and(|s| s.requiresGravity) {
            let g = self.physicsSetup.gravity;
            pushKv(
                "constant/g",
                vec!["value"],
                format!("({} {} {})", fmtF(g[0]), fmtF(g[1]), fmtF(g[2])),
            );
        }

        if mask.fvSchemes {
            let fvs = &self.physicsSetup.fvSchemes;
            if !fvs.ddtDefault.is_empty() {
                pushKv("system/fvSchemes", vec!["ddtSchemes", "default"], fvs.ddtDefault.clone());
            }
            if !fvs.gradDefault.is_empty() {
                pushKv("system/fvSchemes", vec!["gradSchemes", "default"], fvs.gradDefault.clone());
            }
            if !fvs.laplacianDefault.is_empty() {
                pushKv("system/fvSchemes", vec!["laplacianSchemes", "default"], fvs.laplacianDefault.clone());
            }
            if !fvs.interpolationDefault.is_empty() {
                pushKv("system/fvSchemes", vec!["interpolationSchemes", "default"], fvs.interpolationDefault.clone());
            }
            if !fvs.snGradDefault.is_empty() {
                pushKv("system/fvSchemes", vec!["snGradSchemes", "default"], fvs.snGradDefault.clone());
            }
            if !self.physicsSetup.wallDistMethod.is_empty() {
                pushKv("system/fvSchemes", vec!["wallDist", "method"], self.physicsSetup.wallDistMethod.clone());
            }
            for (term, scheme) in &fvs.divSchemes {
                if !term.is_empty() && !scheme.is_empty() {
                    pushKv("system/fvSchemes", vec!["divSchemes", term.as_str()], scheme.clone());
                }
            }
        }

        if mask.fvSolution {
            let algo = solverMeta
                .map(|s| s.algorithm.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("SIMPLE");
            let sol = &self.physicsSetup.fvSolution;
            pushKv(
                "system/fvSolution",
                vec![algo, "nNonOrthogonalCorrectors"],
                self.physicsSetup.nNonOrthoCorrectors.to_string(),
            );
            if algo == "SIMPLE" {
                pushKv(
                    "system/fvSolution",
                    vec!["SIMPLE", "consistent"],
                    if sol.consistent { "yes".into() } else { "no".into() },
                );
            } else if algo == "PIMPLE" {
                pushKv("system/fvSolution", vec!["PIMPLE", "nOuterCorrectors"], sol.nOuterCorrectors.max(1).to_string());
                pushKv("system/fvSolution", vec!["PIMPLE", "nCorrectors"], sol.nCorrectors.max(1).to_string());
            } else if algo == "PISO" {
                pushKv("system/fvSolution", vec!["PISO", "nCorrectors"], sol.nCorrectors.max(1).to_string());
            }
            for (k, v) in &self.physicsSetup.relaxationFields {
                edits.push(CaseDictEditDto {
                    relPath: "system/fvSolution".into(),
                    keyPath: vec!["relaxationFactors".into(), "fields".into(), k.clone()],
                    value: fmtF(*v),
                    ..CaseDictEditDto::default()
                });
            }
            for (k, v) in &self.physicsSetup.relaxationEquations {
                edits.push(CaseDictEditDto {
                    relPath: "system/fvSolution".into(),
                    keyPath: vec!["relaxationFactors".into(), "equations".into(), k.clone()],
                    value: fmtF(*v),
                    ..CaseDictEditDto::default()
                });
            }
            if matches!(algo, "SIMPLE" | "PIMPLE") {
                for (k, v) in &self.physicsSetup.residualTargets {
                    edits.push(CaseDictEditDto {
                        relPath: "system/fvSolution".into(),
                        keyPath: vec![algo.into(), "residualControl".into(), k.clone()],
                        value: fmtF(*v),
                        ..CaseDictEditDto::default()
                    });
                }
            }
            for (field, lcfg) in &sol.solvers {
                if lcfg.solver.is_empty() {
                    continue;
                }
                edits.push(CaseDictEditDto {
                    relPath: "system/fvSolution".into(),
                    keyPath: vec!["solvers".into(), field.clone(), "solver".into()],
                    value: lcfg.solver.clone(),
                    ..CaseDictEditDto::default()
                });
                if matches!(lcfg.solver.as_str(), "GAMG" | "smoothSolver") && !lcfg.smoother.is_empty() {
                    edits.push(CaseDictEditDto {
                        relPath: "system/fvSolution".into(),
                        keyPath: vec!["solvers".into(), field.clone(), "smoother".into()],
                        value: lcfg.smoother.clone(),
                        ..CaseDictEditDto::default()
                    });
                } else if !lcfg.preconditioner.is_empty() {
                    edits.push(CaseDictEditDto {
                        relPath: "system/fvSolution".into(),
                        keyPath: vec!["solvers".into(), field.clone(), "preconditioner".into()],
                        value: lcfg.preconditioner.clone(),
                        ..CaseDictEditDto::default()
                    });
                }
                edits.push(CaseDictEditDto {
                    relPath: "system/fvSolution".into(),
                    keyPath: vec!["solvers".into(), field.clone(), "tolerance".into()],
                    value: fmtF(lcfg.tolerance),
                    ..CaseDictEditDto::default()
                });
                edits.push(CaseDictEditDto {
                    relPath: "system/fvSolution".into(),
                    keyPath: vec!["solvers".into(), field.clone(), "relTol".into()],
                    value: fmtF(lcfg.relTol),
                    ..CaseDictEditDto::default()
                });
            }
        }

        if mask.initialFields {
            let activeFields = self
                .schema
                .resolveActiveFields(&self.physicsSetup.solverId, &self.physicsSetup.turbulenceId);
            let activeSet: std::collections::BTreeSet<&str> =
                activeFields.iter().map(|f| f.id.as_str()).collect();
            for (fid, val) in &self.physicsSetup.initialFields {
                if matches!(fid.as_str(), "k" | "epsilon" | "omega" | "nuTilda" | "nut")
                    && !activeSet.contains(fid.as_str())
                {
                    continue;
                }
                let formatted = match val {
                    BcParamValue::Scalar(s) => Some(format!("uniform {}", fmtF(*s))),
                    BcParamValue::Vector3(v) => Some(format!(
                        "uniform ({} {} {})",
                        fmtF(v[0]),
                        fmtF(v[1]),
                        fmtF(v[2])
                    )),
                    BcParamValue::Text(t) if !t.starts_with("nonuniform") && !t.trim().is_empty() => {
                        Some(t.clone())
                    }
                    _ => None,
                };
                if let Some(fv) = formatted {
                    edits.push(CaseDictEditDto {
                        relPath: format!("0/{fid}"),
                        keyPath: vec!["internalField".into()],
                        value: fv,
                        ..CaseDictEditDto::default()
                    });
                }
            }
        }

        if mask.turbulence {
            self.appendTurbulenceSyncEdits(&mut edits);
        }

        edits
    }

    pub(super) fn computeDefaultTurbulenceScalar(&self, fieldId: &str) -> f64 {
        let kVal = self
            .physicsSetup
            .initialFields
            .get("k")
            .and_then(|v| v.asF64())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.375);
        let mut mixLenOpt: Option<f64> = None;
        if let Some(ref mo) = self.meshObject {
            for mp in &mo.patches {
                if mp.suppressed {
                    continue;
                }
                for fk in ["omega", "epsilon"] {
                    if let Some(cfg) = mp.fieldBcs.get(fk)
                        && let Some(ml) = cfg.params.get("mixingLength").and_then(|v| v.asF64())
                        && ml.is_finite()
                        && ml > 0.0
                    {
                        mixLenOpt = Some(ml);
                        break;
                    }
                }
                if mixLenOpt.is_some() {
                    break;
                }
            }
        }
        let mixLen = mixLenOpt.unwrap_or_else(|| {
            let spanOpt = if !self.bodies.is_empty() {
                let dx = (self.cadBboxMax[0] - self.cadBboxMin[0]).abs() as f64;
                let dy = (self.cadBboxMax[1] - self.cadBboxMin[1]).abs() as f64;
                let dz = (self.cadBboxMax[2] - self.cadBboxMin[2]).abs() as f64;
                let maxSpan = dx.max(dy).max(dz);
                (maxSpan.is_finite() && maxSpan > 1e-4).then_some(maxSpan)
            } else if self.meshSetup.baseGridConfigured {
                let dx = (self.meshSetup.bgBoundsMax[0] - self.meshSetup.bgBoundsMin[0]).abs();
                let dy = (self.meshSetup.bgBoundsMax[1] - self.meshSetup.bgBoundsMin[1]).abs();
                let dz = (self.meshSetup.bgBoundsMax[2] - self.meshSetup.bgBoundsMin[2]).abs();
                let maxSpan = dx.max(dy).max(dz);
                (maxSpan.is_finite() && maxSpan > 1e-4).then_some(maxSpan)
            } else {
                None
            };
            match spanOpt {
                Some(maxSpan) => (0.07 * maxSpan).clamp(1e-3, 1.0),
                None => 0.07,
            }
        });
        let cMu = 0.09_f64;
        match fieldId {
            "k" => kVal,
            "omega" => (kVal.sqrt() / (cMu.powf(0.25) * mixLen)).max(1e-6),
            "epsilon" => (cMu.powf(0.75) * kVal.powf(1.5) / mixLen).max(1e-6),
            "nut" | "nuTilda" => {
                let w = kVal.sqrt() / (cMu.powf(0.25) * mixLen);
                if w > 1e-12 {
                    (kVal / w).max(1e-8)
                } else {
                    1e-5
                }
            }
            _ => 0.0,
        }
    }

    pub(super) fn appendTurbulenceSyncEdits(&self, edits: &mut Vec<CaseDictEditDto>) {
        let activeFields = self
            .schema
            .resolveActiveFields(&self.physicsSetup.solverId, &self.physicsSetup.turbulenceId);
        let activeSet: std::collections::BTreeSet<&str> =
            activeFields.iter().map(|f| f.id.as_str()).collect();
        for tf in ["k", "epsilon", "omega", "nuTilda", "nut"] {
            if !activeSet.contains(tf) {
                edits.push(CaseDictEditDto {
                    relPath: format!("0/{tf}"),
                    bcType: "__archiveUnusedField__".into(),
                    ..CaseDictEditDto::default()
                });
            }
        }
        let activeListStr = activeFields
            .iter()
            .map(|f| f.id.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        if !activeListStr.is_empty() {
            edits.push(CaseDictEditDto {
                relPath: "system/controlDict".into(),
                keyPath: vec!["functions".into()],
                value: activeListStr,
                bcType: "__syncControlDictResiduals__".into(),
                ..CaseDictEditDto::default()
            });
        }
    }

    pub(super) fn appendBoundaryCaseEdits(&self, edits: &mut Vec<CaseDictEditDto>, includeDefaults: bool) {
        let activeSolver = self.schema.solver(&self.physicsSetup.solverId);
        let isCompressible = activeSolver.is_some_and(|s| s.pressureMode != "kinematic" || s.requiresThermo);
        let rhoDefault = self
            .schema
            .material(&self.physicsSetup.materialId)
            .map(|mat| mat.evaluateAtTemp(self.physicsSetup.operatingTempK).rho)
            .unwrap_or(1.204);
        let activeFields = self
            .schema
            .resolveActiveFields(&self.physicsSetup.solverId, &self.physicsSetup.turbulenceId);

        let Some(ref mo) = self.meshObject else {
            return;
        };
        if includeDefaults && !activeFields.is_empty() {
            let validPatchList: String = mo
                .patches
                .iter()
                .filter(|p| !p.suppressed)
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(",");
            let nCellsStr = mo.nCells.to_string();
            for af in &activeFields {
                let initVal = match self.physicsSetup.initialFields.get(&af.id) {
                    Some(BcParamValue::Vector3(v)) => format!(
                        "uniform ({} {} {})",
                        freeFOAMProtocol::formatOpenFoamScalar(v[0]),
                        freeFOAMProtocol::formatOpenFoamScalar(v[1]),
                        freeFOAMProtocol::formatOpenFoamScalar(v[2])
                    ),
                    Some(BcParamValue::Scalar(s)) => {
                        format!("uniform {}", freeFOAMProtocol::formatOpenFoamScalar(*s))
                    }
                    _ => {
                        if af.id == "U" {
                            "uniform (0 0 0)".into()
                        } else if af.id == "T" {
                            format!(
                                "uniform {}",
                                freeFOAMProtocol::formatOpenFoamScalar(
                                    if self.physicsSetup.operatingTempK > 0.0 {
                                        self.physicsSetup.operatingTempK
                                    } else {
                                        300.0
                                    }
                                )
                            )
                        } else if af.id == "p" || af.id == "p_rgh" {
                            let pOp = if self.physicsSetup.operatingPressurePa > 0.0 {
                                self.physicsSetup.operatingPressurePa
                            } else {
                                101325.0
                            };
                            format!(
                                "uniform {}",
                                if isCompressible {
                                    freeFOAMProtocol::formatOpenFoamScalar(pOp)
                                } else {
                                    "0".into()
                                }
                            )
                        } else if matches!(af.id.as_str(), "k" | "epsilon" | "omega" | "nuTilda") {
                            format!(
                                "uniform {}",
                                freeFOAMProtocol::formatOpenFoamScalar(
                                    self.computeDefaultTurbulenceScalar(&af.id)
                                )
                            )
                        } else {
                            "uniform 0".into()
                        }
                    }
                };
                let dims = if isCompressible {
                    af.dimensionsCompressible
                } else {
                    af.dimensionsIncompressible
                };
                let dimStr = format!(
                    "[{} {} {} {} {} {} {}]",
                    dims[0], dims[1], dims[2], dims[3], dims[4], dims[5], dims[6]
                );
                edits.push(CaseDictEditDto {
                    relPath: format!("0/{}", af.id),
                    keyPath: vec!["dimensions".into()],
                    value: dimStr,
                    isRegexOverride: false,
                    patchName: String::new(),
                    bcType: String::new(),
                    extraParams: Vec::new(),
                });
                edits.push(CaseDictEditDto {
                    relPath: format!("0/{}", af.id),
                    keyPath: vec!["internalField".into()],
                    value: initVal.clone(),
                    isRegexOverride: false,
                    patchName: String::new(),
                    bcType: "__fieldInitIfUniform__".into(),
                    extraParams: Vec::new(),
                });
                edits.push(CaseDictEditDto {
                    relPath: format!("0/{}", af.id),
                    keyPath: vec!["internalField".into()],
                    value: initVal,
                    isRegexOverride: true,
                    patchName: String::new(),
                    bcType: "__cleanInit0__".into(),
                    extraParams: vec![
                        ("nCells".into(), nCellsStr.clone()),
                        ("validPatches".into(), validPatchList.clone()),
                    ],
                });
            }
        }
        for mp in &mo.patches {
            if mp.suppressed {
                continue;
            }
            let fieldIds: Vec<String> = if includeDefaults && !activeFields.is_empty() {
                activeFields.iter().map(|f| f.id.clone()).collect()
            } else {
                mp.fieldBcs.keys().cloned().collect()
            };
            for field in fieldIds {
                let cfgOwned;
                let cfg = if let Some(c) = mp.fieldBcs.get(&field) {
                    c
                } else if includeDefaults {
                    let defId = self.schema.defaultBcId(&mp.roleId, &field, &self.physicsSetup.turbulenceId);
                    let mut pmap = std::collections::BTreeMap::new();
                    if let Some(bcDef) = self.schema.bcType(&defId) {
                        for p in &bcDef.parameters {
                            let mut pv = p.default.clone();
                            if matches!(p.key.as_str(), "inletValue" | "value")
                                && let BcParamValue::Scalar(s) = pv
                                && s <= 0.0
                            {
                                let fallbackVal = match field.as_str() {
                                    "T" => self
                                        .physicsSetup
                                        .initialFields
                                        .get("T")
                                        .and_then(|v| v.asF64())
                                        .filter(|v| *v > 0.0)
                                        .unwrap_or_else(|| self.physicsSetup.operatingTempK.max(293.15)),
                                    "k" | "epsilon" | "omega" | "nuTilda" => self
                                        .physicsSetup
                                        .initialFields
                                        .get(&field)
                                        .and_then(|v| v.asF64())
                                        .filter(|v| v.is_finite() && *v > 0.0)
                                        .unwrap_or_else(|| self.computeDefaultTurbulenceScalar(field.as_str())),
                                    _ => s,
                                };
                                pv = BcParamValue::Scalar(fallbackVal);
                            }
                            let key = if !p.ofKey.is_empty() {
                                p.ofKey.clone()
                            } else {
                                p.key.clone()
                            };
                            pmap.insert(key, pv);
                        }
                    }
                    cfgOwned = FieldBcConfig { bcType: defId, params: pmap };
                    &cfgOwned
                } else {
                    continue;
                };

                let pFieldActive = self
                    .schema
                    .solver(&self.physicsSetup.solverId)
                    .map(|s| s.pressureField.as_str())
                    .unwrap_or("p");
                let pOpVal = if self.physicsSetup.operatingPressurePa > 0.0 {
                    self.physicsSetup.operatingPressurePa
                } else {
                    101325.0
                };
                let pOpUniform = format!("uniform {}", freeFOAMProtocol::formatOpenFoamScalar(pOpVal));
                let targetPatchTypeForField =
                    freeFOAMProtocol::expectedPolyMeshPatchType(&mp.roleId, &mp.fieldBcs);
                let isConstraintPatch = matches!(
                    targetPatchTypeForField,
                    "symmetry" | "symmetryPlane" | "empty" | "wedge" | "cyclic" | "cyclicAMI" | "cyclicACMI"
                );
                if field == "p" && pFieldActive == "p_rgh" && !isConstraintPatch {
                    edits.push(CaseDictEditDto {
                        relPath: "0/p".into(),
                        keyPath: vec!["boundaryField".into(), mp.name.clone()],
                        value: pOpUniform,
                        isRegexOverride: true,
                        patchName: mp.name.clone(),
                        bcType: "calculated".into(),
                        extraParams: Vec::new(),
                    });
                    continue;
                }
                let mut formatted = freeFOAMProtocol::formatOpenFoamBcDict(
                    &cfg.bcType,
                    &cfg.params,
                    &field,
                    isCompressible,
                    rhoDefault,
                );
                if field == "p_rgh"
                    && isCompressible
                    && formatted.ofType == "fixedFluxPressure"
                    && (formatted.mainVal.is_empty() || formatted.mainVal == "uniform 0")
                {
                    formatted.mainVal = pOpUniform;
                }
                if formatted.skipNonUniform {
                    continue;
                }
                if formatted.ofType == "__raw__" && formatted.mainVal.trim().is_empty() {
                    continue;
                }
                edits.push(CaseDictEditDto {
                    relPath: format!("0/{field}"),
                    keyPath: vec!["boundaryField".into(), mp.name.clone()],
                    value: formatted.mainVal,
                    isRegexOverride: true,
                    patchName: mp.name.clone(),
                    bcType: formatted.ofType,
                    extraParams: formatted.extraParams,
                });
            }
            if includeDefaults {
                let targetPatchType =
                    freeFOAMProtocol::expectedPolyMeshPatchType(&mp.roleId, &mp.fieldBcs);
                edits.push(CaseDictEditDto {
                    relPath: "constant/polyMesh/boundary".into(),
                    keyPath: vec![mp.name.clone(), "type".into()],
                    value: targetPatchType.into(),
                    isRegexOverride: true,
                    patchName: mp.name.clone(),
                    bcType: "__polyPatchType__".into(),
                    extraParams: Vec::new(),
                });
            }
        }
    }

    pub(super) fn saveBcDiskCacheToCase(&self) {
        let Some(ref caseStr) = self.activeCaseDir else {
            return;
        };
        let mut entries = Vec::new();
        if let Some(ref mo) = self.meshObject
            && !mo.patches.is_empty()
        {
            for mp in &mo.patches {
                entries.push((mp.name.clone(), mp.roleId.clone(), mp.fieldBcs.clone()));
            }
        } else {
            for g in &self.namedGroups {
                entries.push((g.name.clone(), g.roleId.clone(), g.fieldBcs.clone()));
            }
        }
        let _ = freeFOAMProtocol::saveBcDiskCache(Path::new(caseStr), &entries);
    }

    pub(super) fn applyAllBoundaryConditionsToDisk(&mut self) {
        let Some(caseStr) = self.activeCaseDir.clone() else {
            return;
        };
        self.caseSyncDirtyAt = None;
        let mut edits = self.collectCasePatchEdits();
        self.caseDirtyMask = CaseDirtyMask::default();
        edits.retain(|e| !e.relPath.starts_with("0/") && e.bcType != "__syncControlDictResiduals__");
        self.saveBcDiskCacheToCase();
        self.appendBoundaryCaseEdits(&mut edits, true);
        self.appendTurbulenceSyncEdits(&mut edits);
        self.decompStale = true;
        self.caseIntegrity.decompDictsHash = 0;
        self.saveCaseIntegrityToCache();
        if !edits.is_empty() && self.servers.computeConnected {
            self.net.send(NetCmd::CasePatch {
                caseDir: caseStr,
                distro: (!self.settings.wslDistro.trim().is_empty())
                    .then(|| self.settings.wslDistro.clone()),
                bashrc: self.selectedOfBashrc(),
                edits,
            });
            self.pushConsoleLine("Command: Applied Boundary Conditions to 0/ fields via Engine.".into());
        }
        let _ = self.saveCaseProject();
    }

    pub(super) fn saveMaterialDiskCacheToCase(&self) {
        let Some(ref caseStr) = self.activeCaseDir else {
            return;
        };
        let _ = freeFOAMProtocol::saveMaterialDiskCache(Path::new(caseStr), &self.materialThermo);
    }

    pub(super) fn applyMaterialToDisk(&mut self) {
        let Some(caseStr) = self.activeCaseDir.clone() else {
            return;
        };
        let solverSchema = self.schema.solver(&self.physicsSetup.solverId);
        let mode = freeFOAMProtocol::MaterialSolverMode::fromSolver(
            &self.physicsSetup.solverId,
            solverSchema,
        );
        if mode.isCompressible() {
            self.materialThermo.coerceLegalForSolver(&self.physicsSetup.solverId);
        }
        let targetRel = mode.targetRelPath(self.physicsSetup.ofFlavor);
        let secMat = self.schema.material(&self.physicsSetup.secondaryMaterialId);
        let dictText = freeFOAMProtocol::formatOpenFoamMaterialDict(
            &self.materialThermo,
            mode,
            self.physicsSetup.ofFlavor,
            secMat,
            self.physicsSetup.surfaceTensionNPerM,
            self.physicsSetup.operatingTempK,
        );
        self.decompStale = true;
        self.caseIntegrity.decompDictsHash = 0;
        self.saveCaseIntegrityToCache();
        self.saveMaterialDiskCacheToCase();
        if self.servers.computeConnected {
            let edits = vec![CaseDictEditDto {
                relPath: targetRel.into(),
                keyPath: Vec::new(),
                value: dictText,
                isRegexOverride: true,
                patchName: String::new(),
                bcType: "__foamDictWrite__".into(),
                extraParams: Vec::new(),
            }];
            self.net.send(NetCmd::CasePatch {
                caseDir: caseStr,
                distro: (!self.settings.wslDistro.trim().is_empty())
                    .then(|| self.settings.wslDistro.clone()),
                bashrc: self.selectedOfBashrc(),
                edits,
            });
            self.pushConsoleLine(format!(
                "Command: Applied Material properties to {targetRel} via OpenFOAM foamDictionary."
            ));
        }
        let _ = self.saveCaseProject();
    }

    pub(super) fn flushCaseSyncNow(&mut self) {
        if self.caseSyncDirtyAt.is_some() {
            self.caseSyncDirtyAt = Some(Instant::now() - Duration::from_secs(1));
            self.flushAutoSyncIfReady();
        }
    }

    pub(super) fn runReconstructParWithConfig(&mut self) {
        if !self.settings.connectionMode.isRemote()
            && let Some(ref dir) = self.activeCaseDir
            && !Path::new(dir).join("processor0").is_dir()
        {
            self.showPtyBar = true;
            self.wslConsole.expanded = true;
            self.wslConsole.pushLine(ConsoleLine::systemWarn(
                "[freeFOAM] No processor0/ directory found — run a parallel simulation before reconstructPar.",
            ));
            return;
        }
        let cfg = self.inspectorState.reconstructCfg.clone();
        let newFlag = if cfg.newTimes { " -newTimes" } else { "" };
        let cmd = match cfg.mode {
            crate::ui::inspector::ReconstructMode::LatestTime => {
                format!("reconstructPar -latestTime{newFlag}")
            }
            crate::ui::inspector::ReconstructMode::AllTimes => {
                format!("reconstructPar{newFlag}")
            }
            crate::ui::inspector::ReconstructMode::CustomRange => {
                let s = cfg.startTime.min(cfg.endTime);
                let e = cfg.startTime.max(cfg.endTime);
                let k = cfg.keepEvery.max(1);
                format!(
                    r#"T_LIST=$(foamListTimes -processor 2>/dev/null | awk -v s={s} -v e={e} -v k={k} '$1+0>=s && $1+0<=e {{ if ((c++ % k)==0) {{ printf "%s%s", (out?",":""), $1; out=1 }} }}'); if [ -n "$T_LIST" ]; then reconstructPar -time "$T_LIST"{newFlag}; else echo "[freeFOAM] No processor time directories matched [{s}..{e}] (every {k})."; fi"#
                )
            }
        };
        self.openInspectors.retain(|t| *t != InspectorTarget::ReconstructPar);
        self.showInspectorWin = !self.openInspectors.is_empty();
        self.runOpenfoamUtility("reconstructPar", cmd);
    }

    pub(super) fn flushAutoSyncIfReady(&mut self) {
        if !self.solverRunning
            && let Some(meshAt) = self.meshSyncDirtyAt
            && meshAt.elapsed() >= Duration::from_millis(300)
        {
            self.meshSyncDirtyAt = None;
            if self.activeCaseDir.is_some() {
                let _ = self.prepareMeshingDicts(false);
            }
        }
        let Some(dirtyAt) = self.caseSyncDirtyAt else {
            return;
        };
        if dirtyAt.elapsed() < Duration::from_millis(250) {
            return;
        }
        self.caseSyncDirtyAt = None;
        let Some(caseStr) = self.activeCaseDir.clone() else {
            return;
        };
        let turbDirty = self.caseDirtyMask.turbulence;
        let mut edits = self.collectCasePatchEdits();
        self.caseDirtyMask = CaseDirtyMask::default();
        if turbDirty && self.meshObject.is_some() {
            edits.retain(|e| {
                !(e.bcType == "__archiveUnusedField__" || e.bcType == "__syncControlDictResiduals__")
            });
            self.appendBoundaryCaseEdits(&mut edits, true);
            self.appendTurbulenceSyncEdits(&mut edits);
        }
        if self.solverRunning {
            if self.physicsSetup.controlDict.runTimeModifiable {
                edits.retain(|e| {
                    matches!(
                        e.relPath.as_str(),
                        "system/controlDict" | "system/fvSchemes" | "system/fvSolution"
                    )
                });
            } else {
                edits.clear();
            }
        }
        if !edits.is_empty() && self.servers.computeConnected {
            self.net.send(NetCmd::CasePatch {
                caseDir: caseStr,
                distro: (!self.settings.wslDistro.trim().is_empty())
                    .then(|| self.settings.wslDistro.clone()),
                bashrc: self.selectedOfBashrc(),
                edits,
            });
        } else if let Some(cmd) = self.pendingSolverJobAfterPatch.take()
            && self.servers.computeConnected
        {
            self.net.send(NetCmd::RunJob {
                command: cmd,
                caseDir: self.activeCaseDir.clone(),
                distro: (!self.settings.wslDistro.trim().is_empty())
                    .then(|| self.settings.wslDistro.clone()),
            });
        }
        let _ = self.saveCaseProject();
        self.caseBrowser.forceRefresh();
    }

    pub(super) fn openLocalCaseDir(&mut self, dir: PathBuf) {
        self.resetWorkspace();
                    self.activeCaseDir = Some(dir.display().to_string());
                    if let Some(name) = dir.file_name().and_then(|s| s.to_str()) {
                        self.projectName = name.to_string();
                    }

                    self.schema = PhysicsSchemaRegistry::loadWithOverrides(Some(&dir));
                    let projPath = dir.join("freeFOAM").join("project.ffproj");
                    let hasFfproj = projPath.is_file();
                    if hasFfproj {
                        match ProjectMetadata::loadFromFile(&projPath) {
                            Ok(meta) => {
                                self.projectName = meta.projectName;
                                self.sourceCadPath = meta.sourceCadPath;
                                self.sourceHash = meta.sourceHash;
                                self.chainHash = meta.chainHash;
                                self.bodies = meta.bodies;
                                self.bodies.retain(|b| b.bodyId != SKIN_BODY_ID);
                                self.nextBodyId = self
                                    .bodies
                                    .iter()
                                    .map(|b| b.bodyId)
                                    .max()
                                    .unwrap_or(0)
                                    + 1;
                                self.patches = meta.patches;
                                self.patches.retain(|p| p.bodyId != SKIN_BODY_ID);
                                self.namedGroups = meta.namedGroups;
                                self.namedGroups.retain(|g| {
                                    !g.faceIds.is_empty() || !g.faceSignatures.is_empty()
                                });
                                self.physicsSetup = meta.physicsSetup;
                                self.history = meta.history;
                                self.rollbackIndex = meta.rollbackIndex.min(self.history.len());
                                self.nextOpId = self.history.iter().map(|h| h.id).max().unwrap_or(0) + 1;
                                self.solverCfg = meta.solver;
                                self.syncSolverCfgFromPhysics();
                                self.camera.target = glam::Vec3::from_array(meta.camera.target);
                                self.camera.distance = meta.camera.distance;
                                self.camera.setFromEuler(meta.camera.yaw, meta.camera.pitch);
                                self.camera.orthographic = meta.camera.orthographic;
                                self.displayMode = DisplayMode::fromU32(meta.camera.displayMode);
                                self.section = meta.section;
                                self.showGrid = meta.showGrid;
                                self.showOriginTriad = meta.showOriginTriad;

                                let cacheDir = self.activeCacheDir();
                                if !self.bodies.is_empty() {
                                    let bodiesSnapshot = self.bodies.clone();
                                    let patchesSnapshot = self.patches.clone();
                                    let targetChain = self
                                        .chainHash
                                        .clone()
                                        .filter(|s| !s.is_empty())
                                        .or_else(|| {
                                            bodiesSnapshot
                                                .last()
                                                .map(|b| b.chainHash.clone())
                                                .filter(|s| !s.is_empty())
                                        });
                                    let mut loadedAnyLocal = false;
                                    if let Some(ref ch) = targetChain {
                                        let cadmPath = Path::new(&cacheDir)
                                            .join("cadm")
                                            .join(format!("{ch}.cadm"));
                                        if let Ok(bytes) = std::fs::read(&cadmPath)
                                            && let Ok(chunk) = CadmChunk::decode(&bytes)
                                        {
                                            loadedAnyLocal = true;
                                            self.loadCadmChunk(
                                                self.projectName.clone(),
                                                chunk,
                                                self.sourceCadPath.clone(),
                                                self.sourceHash.clone(),
                                                Some(ch.clone()),
                                                false,
                                                false,
                                                true,
                                                None,
                                            );
                                        }
                                        if loadedAnyLocal {
                                            self.bodies = bodiesSnapshot;
                                            if !patchesSnapshot.is_empty() {
                                                self.patches = patchesSnapshot;
                                            }
                                            self.nextBodyId = self
                                                .bodies
                                                .iter()
                                                .map(|b| b.bodyId)
                                                .max()
                                                .unwrap_or(0)
                                                .saturating_add(1)
                                                .max(1);
                                            for b in &self.bodies {
                                                if b.faceCount > 0 {
                                                    let firstFid = b.faceIdOffset.saturating_add(1);
                                                    let lastFid = b.faceIdOffset.saturating_add(b.faceCount);
                                                    for fid in firstFid..=lastFid {
                                                        self.topology.faceBody.insert(fid, b.bodyId);
                                                    }
                                                }
                                            }
                                        }
                                        let fallbackName = self
                                            .bodies
                                            .last()
                                            .map(|b| b.name.clone())
                                            .unwrap_or_else(|| self.projectName.clone());
                                        self.net.send(NetCmd::CadLoadCache {
                                            cacheDir: cacheDir.clone(),
                                            chainHash: ch.clone(),
                                            restoreName: if loadedAnyLocal {
                                                None
                                            } else {
                                                Some(fallbackName)
                                            },
                                        });
                                    }
                                } else if let Some(ch) = self.chainHash.clone() {
                                    for p in &mut self.patches {
                                        if p.bodyId == 0 {
                                            p.bodyId = 1;
                                        }
                                    }
                                    let cadmPath = Path::new(&cacheDir).join("cadm").join(format!("{ch}.cadm"));
                                    let mut loadedLocal = false;
                                    if let Ok(bytes) = std::fs::read(&cadmPath)
                                        && let Ok(chunk) = CadmChunk::decode(&bytes)
                                    {
                                        loadedLocal = true;
                                        self.loadCadmChunk(
                                            self.projectName.clone(),
                                            chunk,
                                            self.sourceCadPath.clone(),
                                            self.sourceHash.clone(),
                                            Some(ch.clone()),
                                            false,
                                            false,
                                            true,
                                            None,
                                        );
                                    }
                                    self.net.send(NetCmd::CadLoadCache {
                                        cacheDir,
                                        chainHash: ch,
                                        restoreName: if loadedLocal {
                                            None
                                        } else {
                                            Some(self.projectName.clone())
                                        },
                                    });
                                }

                                self.pushConsoleLine(format!(
                                    "Command: Opened Case '{}' (FFPR v2 restored: {} bodies, {} groups, {} patches, {} history ops)",
                                    dir.display(),
                                    self.bodies.len(),
                                    self.namedGroups.len(),
                                    self.patches.len(),
                                    self.history.len()
                                ));
                            }
                            Err(e) => {
                                self.pushConsoleLine(format!("Command: Failed decoding freeFOAM/project.ffproj: {e}"));
                            }
                        }
                    }

                    if self.bodies.is_empty() && self.chainHash.is_none() {
                        let cacheDir = self.activeCacheDir();
                        let cadmDir = Path::new(&cacheDir).join("cadm");
                        if let Ok(entries) = std::fs::read_dir(&cadmDir) {
                            let mut cadmFiles: Vec<(std::time::SystemTime, String, PathBuf)> = entries
                                .flatten()
                                .filter_map(|e| {
                                    let p = e.path();
                                    if p.extension().and_then(|s| s.to_str()).is_some_and(|x| x.eq_ignore_ascii_case("cadm")) {
                                        let stem = p.file_stem()?.to_str()?.to_string();
                                        let mtime = e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                                        Some((mtime, stem, p))
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            cadmFiles.sort_by_key(|item| item.0);
                            if let Some((_, latestHash, latestPath)) = cadmFiles.last() {
                                let restoreName = latestHash.clone();
                                self.chainHash = Some(latestHash.clone());
                                if let Ok(bytes) = std::fs::read(latestPath)
                                    && let Ok(chunk) = CadmChunk::decode(&bytes)
                                {
                                    self.loadCadmChunk(
                                        restoreName.clone(),
                                        chunk,
                                        self.sourceCadPath.clone(),
                                        self.sourceHash.clone(),
                                        Some(latestHash.clone()),
                                        false,
                                        false,
                                        true,
                                        None,
                                    );
                                }
                                self.net.send(NetCmd::CadLoadCache {
                                    cacheDir,
                                    chainHash: latestHash.clone(),
                                    restoreName: Some(restoreName),
                                });
                            }
                        }
                    }

                    if self.servers.computeConnected {
                        self.net.send(NetCmd::CaseSnapshot {
                            caseDir: dir.display().to_string(),
                            distro: (!self.settings.wslDistro.trim().is_empty())
                                .then(|| self.settings.wslDistro.clone()),
                            bashrc: self.selectedOfBashrc(),
                        });
                    }
                    self.syncEngineThreadsFromCase();
                    self.syncPaletteToGpu();
                    self.refreshValidationAndBadges();
                    if self.servers.computeConnected {
                        let wslPath = winToWslPath(&dir);
                        self.net.send(NetCmd::PtyCommand(format!("cd \"{wslPath}\"")));
                        self.syncResidualWatcher(true);
                    }

        let cacheDirOpen = self.activeCacheDir();
        if let Some(integ) = freeFOAMProtocol::CaseIntegrityState::loadFromCache(Path::new(&cacheDirOpen)) {
            self.caseIntegrity = integ;
        }
        if let Some(firstBodySh) = self.bodies.first().and_then(|b| b.sourceHash.clone())
            && !firstBodySh.is_empty()
            && self.sourceHash.as_deref() != Some(firstBodySh.as_str())
        {
            let remounted = self.reconcileGeometryStateByHash(
                Some(firstBodySh.as_str()),
                self.chainHash.clone().as_deref(),
                &self.projectName.clone(),
                false,
                false,
            );
            self.sourceHash = Some(firstBodySh);
            if remounted {
                NamedPatchManager::rematchAfterReload(&mut self.namedGroups, &self.topology);
                self.syncPaletteToGpu();
                self.refreshValidationAndBadges();
            }
        }
        self.refreshCaseIntegrity();
        if !self.bodies.is_empty() {
            self.treeState.geomOpen = true;
        }
        if self.meshObject.as_ref().is_some_and(|m| m.hasPolymesh) {
            self.treeState.meshOpen = true;
        }
    }

    pub(super) fn executeCommand(&mut self, raw: &str) {
        let cmd = raw.trim();
        if cmd.is_empty() {
            return;
        }
        let lower = cmd.to_ascii_lowercase();
        match lower.as_str() {
            "clear" | "cls" => {
                self.wslConsole.clearScreenAndHome();
                if self.servers.computeConnected {
                    self.net.send(NetCmd::PtyCommand("clear".into()));
                }
            }
            "ctrlc" | "^c" => {
                self.net.send(NetCmd::PtyCtrlC);
            }
            _ => {
                if self.servers.computeConnected {
                    self.net.send(NetCmd::PtyCommand(cmd.to_string()));
                    if self.wslConsole.collapsedLines == 0 && !self.wslConsole.poppedOut {
                        self.wslConsole.expanded = true;
                    }
                } else {
                    self.wslConsole.pushLine(ConsoleLine::systemWarn(format!(
                        "[WSL2 Offline] freeFOAMEngine compute ({}) is not connected.",
                        self.servers.computeServerUrl
                    )));
                    self.wslConsole.expanded = true;
                }
            }
        }
    }

    pub(super) fn importCadPaths(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let first = &paths[0];
        let firstName = first
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("geometry")
            .to_string();
        let displayName = if paths.len() > 1 {
            format!("{firstName} (+{} files)", paths.len() - 1)
        } else {
            firstName
        };
        self.sourceCadPath = Some(first.display().to_string());
        let isSingleCadm = paths.len() == 1
            && first
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("cadm"));
        if isSingleCadm {
            match std::fs::read(first).and_then(|bytes| {
                CadmChunk::decode(&bytes)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
            }) {
                Ok(chunk) => {
                    let append = !self.bodies.is_empty();
                    self.loadCadmChunk(
                        displayName,
                        chunk,
                        Some(first.display().to_string()),
                        None,
                        None,
                        append,
                        !append,
                        false,
                        None,
                    );
                }
                Err(e) => {
                    let msg = format!("Command: Failed to decode CADM '{}': {e}", first.display());
                    self.pushConsoleLine(msg.clone());
                    self.log(msg);
                }
            }
        } else {
            let pathStrs: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
            self.preImport = Some(PreImportState::new(
                pathStrs.clone(),
                displayName,
                self.bodies.len(),
            ));
            self.net.send(NetCmd::CadProbe { paths: pathStrs });
        }
    }

    pub(super) fn handleCaseBrowserActions(&mut self, actions: Vec<CaseBrowserAction>, ctx: &egui::Context) {
        for act in actions {
            match act {
                CaseBrowserAction::OpenCaseDialog => {
                    self.handleToolAction(ToolAction::OpenCaseDir);
                }
                CaseBrowserAction::NewCaseDialog => {
                    self.handleToolAction(ToolAction::NewCase);
                }
                CaseBrowserAction::LoadFilesIntoViewport(paths) => {
                    self.importCadPaths(paths);
                }
                CaseBrowserAction::LoadPolyMeshSkin(polyDir) => {
                    let _ = (polyDir, ctx);
                    self.handleToolAction(ToolAction::LoadSkinMesh);
                }
                CaseBrowserAction::RunOpenFoamCommand {
                    label,
                    command,
                    caseDir,
                } => {
                    if self.servers.computeConnected {
                        self.showPtyBar = true;
                        self.wslConsole.expanded = true;
                        self.pushConsoleLine(format!(
                            "Command: Launching OpenFOAM utility '{label}' ({command}) in '{}'",
                            caseDir.display()
                        ));
                        self.net.send(NetCmd::RunJob {
                            command,
                            caseDir: Some(caseDir.display().to_string()),
                            distro: (!self.settings.wslDistro.trim().is_empty())
                                .then(|| self.settings.wslDistro.clone()),
                        });
                    } else {
                        self.pushConsoleLine(format!(
                            "Command: Server 2 offline ({}) — cannot run '{label}'.",
                            self.servers.computeServerUrl
                        ));
                        self.showPtyBar = true;
                        self.wslConsole.expanded = true;
                    }
                }
                CaseBrowserAction::OpenInTerminal(dir) => {
                    self.showPtyBar = true;
                    self.wslConsole.expanded = true;
                    let wslPath = winToWslPath(&dir);
                    self.pushConsoleLine(format!("Command: cd \"{wslPath}\""));
                    self.net.send(NetCmd::PtyCommand(format!("cd \"{wslPath}\"")));
                }
                CaseBrowserAction::CaseDiskChanged => {
                    if let Some(dir) = self.activeCaseDir.clone()
                        && !self.solverRunning
                    {
                        self.requestCaseSnapshot(&dir);
                    }
                }
                CaseBrowserAction::RefreshRemoteTree(caseDir) => {
                    self.net.send(NetCmd::RemoteCaseTree { caseDir });
                }
                CaseBrowserAction::ReadRemoteFile { caseDir, relPath } => {
                    self.net.send(NetCmd::RemoteReadFile { caseDir, relPath });
                }
                CaseBrowserAction::WriteRemoteFile { caseDir, relPath, content } => {
                    self.net.send(NetCmd::RemoteWriteFile { caseDir, relPath, content });
                }
                CaseBrowserAction::CaseFileOp { caseDir, opKind, relPath, destRelPath } => {
                    self.net.send(NetCmd::CaseFileOp {
                        caseDir,
                        opKind,
                        relPath,
                        destRelPath,
                    });
                }
                CaseBrowserAction::Log(msg) => {
                    self.pushConsoleLine(msg);
                }
            }
        }
    }

    pub(super) fn computeInitialFieldsFromInlet(&mut self) {
        let activeGroups = self.activeBcGroups();
        let inletOpt = activeGroups.iter().find(|g| {
            !g.suppressed && g.roleId.to_ascii_lowercase().contains("inlet")
        });
        let Some(inlet) = inletOpt else {
            self.inspectorState.initStatusMsg = Some(("No active Inlet patch found".into(), false));
            self.pushConsoleLine(
                "Command: [Init] No active Inlet boundary patch found — assign an Inlet role first."
                    .into(),
            );
            return;
        };

        let inletName = inlet.name.clone();
        let matEval = self
            .schema
            .material(&self.physicsSetup.materialId)
            .map(|m| m.evaluateAtTemp(self.physicsSetup.operatingTempK));
        let rho = matEval.as_ref().map(|m| m.rho).unwrap_or(1.204).max(1e-6);

        let mut uVec = [0.0_f64, 0.0, 0.0];
        let mut uMag = 0.0_f64;
        if let Some(uCfg) = inlet.fieldBcs.get("U") {
            if let Some(v) = uCfg.params.get("value").and_then(|v| v.asVec3()) {
                uVec = v;
                uMag = glam::DVec3::from_array(v).length();
            } else if let Some(sp) = uCfg
                .params
                .get("refValue")
                .or_else(|| uCfg.params.get("speed"))
                .or_else(|| uCfg.params.get("inletValue"))
                .and_then(|v| v.asF64())
            {
                uVec = [sp.abs(), 0.0, 0.0];
                uMag = sp.abs();
            } else if let Some(rate) = uCfg.params.get("flowRate").and_then(|v| v.asF64()) {
                let area: f64 = inlet.faceSignatures.iter().map(|s| s.areaM2).sum();
                let isMass = uCfg
                    .params
                    .get("rateMode")
                    .and_then(|v| v.asStr())
                    .is_some_and(|m| m == "massFlowRate");
                let sp = if area > 1e-12 {
                    if isMass {
                        (rate / (rho * area)).abs()
                    } else {
                        (rate / area).abs()
                    }
                } else {
                    rate.abs()
                };
                uVec = [sp, 0.0, 0.0];
                uMag = sp;
            }
        }
        if uMag > 0.0 {
            self.physicsSetup
                .initialFields
                .insert("U".into(), BcParamValue::Vector3(uVec));
        }

        for fid in ["p", "p_rgh", "T", "alpha.water"] {
            if let Some(cfg) = inlet.fieldBcs.get(fid)
                && let Some(val) = cfg
                    .params
                    .get("value")
                    .or_else(|| cfg.params.get("p0"))
                    .and_then(|v| v.asF64())
            {
                self.physicsSetup
                    .initialFields
                    .insert(fid.into(), BcParamValue::Scalar(val));
            }
        }
        if !self.physicsSetup.initialFields.contains_key("T")
            && self
                .schema
                .solver(&self.physicsSetup.solverId)
                .is_some_and(|s| s.requiresEnergy || s.requiresThermo)
        {
            self.physicsSetup.initialFields.insert(
                "T".into(),
                BcParamValue::Scalar(self.physicsSetup.operatingTempK),
            );
        }

        if !self.physicsSetup.turbulenceId.eq_ignore_ascii_case("laminar") && uMag > 0.0 {
            let intensity = inlet
                .fieldBcs
                .get("k")
                .and_then(|c| c.params.get("intensity"))
                .and_then(|v| v.asF64())
                .unwrap_or(0.05);
            let mixingLen = inlet
                .fieldBcs
                .get("omega")
                .or_else(|| inlet.fieldBcs.get("epsilon"))
                .and_then(|c| c.params.get("mixingLength"))
                .and_then(|v| v.asF64())
                .unwrap_or(0.07);
            let kVal = 1.5 * (uMag * intensity).powi(2);
            let lVal = mixingLen.max(1e-6);
            let epsVal = 0.09_f64.powf(0.75) * kVal.powf(1.5) / lVal;
            let omegaVal = kVal.sqrt() / (0.09_f64.powf(0.25) * lVal);
            let nutVal = if omegaVal > 1e-12 { kVal / omegaVal } else { 0.0 };
            let activeFields = self
                .schema
                .resolveActiveFields(&self.physicsSetup.solverId, &self.physicsSetup.turbulenceId);
            for f in activeFields {
                let tv = match f.id.as_str() {
                    "k" => Some(kVal),
                    "omega" => Some(omegaVal),
                    "epsilon" => Some(epsVal),
                    "nut" | "nuTilda" => Some(nutVal),
                    _ => None,
                };
                if let Some(v) = tv
                    && v.is_finite()
                    && v > 0.0
                {
                    self.physicsSetup
                        .initialFields
                        .insert(f.id.clone(), BcParamValue::Scalar(v));
                }
            }
        }

        self.markCaseDirty();
        self.refreshValidationAndBadges();
        let nPop = self.physicsSetup.initialFields.len();
        self.inspectorState.initStatusMsg = Some((
            format!("Populated {nPop} field(s) from '{inletName}' (|U|={uMag:.2} m/s)"),
            true,
        ));
        self.pushConsoleLine(format!(
            "Command: [Init] Computed initial internalField from inlet '{inletName}' (|U| = {uMag:.3} m/s, {nPop} field(s) populated)."
        ));
    }

    pub(super) fn formatOpenFoamSetFieldsDict(&self) -> String {
        let fmtF = freeFOAMProtocol::formatOpenFoamScalar;
        let activeFields = self
            .schema
            .resolveActiveFields(&self.physicsSetup.solverId, &self.physicsSetup.turbulenceId);
        let activeSet: std::collections::BTreeSet<&str> =
            activeFields.iter().map(|f| f.id.as_str()).collect();
        let mut out = String::from(
            "FoamFile\n{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    location    \"system\";\n    object      setFieldsDict;\n}\n\ndefaultFieldValues\n(\n",
        );
        for (fid, val) in &self.physicsSetup.initialFields {
            if !activeSet.is_empty() && !activeSet.contains(fid.as_str()) {
                continue;
            }
            match val {
                BcParamValue::Scalar(s) => {
                    out.push_str(&format!("    volScalarFieldValue {fid} {}\n", fmtF(*s)));
                }
                BcParamValue::Vector3(v) => {
                    out.push_str(&format!(
                        "    volVectorFieldValue {fid} ({} {} {})\n",
                        fmtF(v[0]),
                        fmtF(v[1]),
                        fmtF(v[2])
                    ));
                }
                _ => {}
            }
        }
        out.push_str(");\n\nregions\n(\n");
        for reg in &self.physicsSetup.setFieldRegions {
            let fvLine = match &reg.value {
                BcParamValue::Scalar(s) => {
                    format!("volScalarFieldValue {} {}", reg.fieldName, fmtF(*s))
                }
                BcParamValue::Vector3(v) => {
                    format!(
                        "volVectorFieldValue {} ({} {} {})",
                        reg.fieldName,
                        fmtF(v[0]),
                        fmtF(v[1]),
                        fmtF(v[2])
                    )
                }
                BcParamValue::Text(t) if !t.trim().is_empty() => {
                    format!("volScalarFieldValue {} {}", reg.fieldName, t.trim())
                }
                _ => continue,
            };
            match reg.shape {
                freeFOAMProtocol::SetFieldShape::Box => {
                    let x0 = reg.minPt[0].min(reg.maxPt[0]);
                    let y0 = reg.minPt[1].min(reg.maxPt[1]);
                    let z0 = reg.minPt[2].min(reg.maxPt[2]);
                    let x1 = reg.minPt[0].max(reg.maxPt[0]);
                    let y1 = reg.minPt[1].max(reg.maxPt[1]);
                    let z1 = reg.minPt[2].max(reg.maxPt[2]);
                    out.push_str(&format!(
                        "    boxToCell\n    {{\n        box ({} {} {}) ({} {} {});\n        fieldValues\n        (\n            {fvLine}\n        );\n    }}\n",
                        fmtF(x0),
                        fmtF(y0),
                        fmtF(z0),
                        fmtF(x1),
                        fmtF(y1),
                        fmtF(z1)
                    ));
                }
                freeFOAMProtocol::SetFieldShape::Sphere => {
                    out.push_str(&format!(
                        "    sphereToCell\n    {{\n        origin ({} {} {});\n        radius {};\n        fieldValues\n        (\n            {fvLine}\n        );\n    }}\n",
                        fmtF(reg.minPt[0]),
                        fmtF(reg.minPt[1]),
                        fmtF(reg.minPt[2]),
                        fmtF(reg.radius.max(1e-6))
                    ));
                }
            }
        }
        out.push_str(");\n");
        out
    }

    pub(super) fn runPotentialFoamInit(&mut self) {
        let solver = self.schema.solver(&self.physicsSetup.solverId);
        let pField = solver.map(|s| s.pressureField.as_str()).unwrap_or("p");
        let isStaticP = solver.is_some_and(|s| s.pressureMode == "static");
        let mut args = vec!["potentialFoam".to_string()];
        if pField != "p" {
            args.push("-pName".to_string());
            args.push(pField.to_string());
        }
        if self.physicsSetup.potentialInitUBCs {
            args.push("-initialiseUBCs".to_string());
        }
        if self.physicsSetup.potentialWritePhi {
            args.push("-writePhi".to_string());
        }
        if self.physicsSetup.potentialWriteP && !isStaticP {
            args.push("-writep".to_string());
        }
        let cmdStr = args.join(" ");
        self.inspectorState.initStatusMsg = Some((format!("Dispatched: {cmdStr}"), true));
        if self.caseSyncDirtyAt.is_some() && self.servers.computeConnected {
            self.showPtyBar = true;
            self.wslConsole.expanded = true;
            self.recentJobLogs.clear();
            self.pendingSolverJobAfterPatch = Some(cmdStr.clone());
            self.pushConsoleLine(format!("Command: Flushing pending dicts before '{cmdStr}'."));
            self.flushCaseSyncNow();
        } else {
            self.runOpenfoamUtility("potentialFoam", cmdStr);
        }
    }

    pub(super) fn runSetFieldsInit(&mut self) {
        if self.physicsSetup.setFieldRegions.is_empty() {
            self.inspectorState.initStatusMsg = Some(("Add at least 1 setFields region first".into(), false));
            self.pushConsoleLine(
                "Command: [setFields] Add at least one Box or Sphere region first.".into(),
            );
            return;
        }
        let Some(caseStr) = self.activeCaseDir.clone() else {
            self.inspectorState.initStatusMsg = Some(("No active case directory".into(), false));
            self.runOpenfoamUtility("setFields", "setFields".to_string());
            return;
        };
        if !self.servers.computeConnected {
            self.inspectorState.initStatusMsg = Some(("Compute server offline".into(), false));
            self.runOpenfoamUtility("setFields", "setFields".to_string());
            return;
        }
        self.decompStale = true;
        self.caseIntegrity.decompDictsHash = 0;
        self.saveCaseIntegrityToCache();
        let dictText = self.formatOpenFoamSetFieldsDict();
        self.caseSyncDirtyAt = None;
        let mut edits = if self.caseDirtyMask.any() {
            let e = self.collectCasePatchEdits();
            self.caseDirtyMask = CaseDirtyMask::default();
            e
        } else {
            Vec::new()
        };
        edits.push(CaseDictEditDto {
            relPath: "system/setFieldsDict".into(),
            keyPath: Vec::new(),
            value: dictText,
            isRegexOverride: true,
            patchName: String::new(),
            bcType: "__foamDictWrite__".into(),
            extraParams: Vec::new(),
        });
        self.pendingSolverJobAfterPatch = Some("setFields".to_string());
        self.showPtyBar = true;
        self.wslConsole.expanded = true;
        self.recentJobLogs.clear();
        self.inspectorState.initStatusMsg = Some((
            format!("Dispatched setFields ({} region(s))", self.physicsSetup.setFieldRegions.len()),
            true,
        ));
        self.pushConsoleLine(format!(
            "Command: Writing system/setFieldsDict ({} region(s)) and queuing 'setFields'.",
            self.physicsSetup.setFieldRegions.len()
        ));
        self.net.send(NetCmd::CasePatch {
            caseDir: caseStr,
            distro: (!self.settings.wslDistro.trim().is_empty())
                .then(|| self.settings.wslDistro.clone()),
            bashrc: self.selectedOfBashrc(),
            edits,
        });
    }

    pub(super) fn runOpenfoamUtility(&mut self, label: &str, cmd: String) {
        self.showPtyBar = true;
        self.wslConsole.expanded = true;
        if self.activeCaseDir.is_none() {
            self.wslConsole.pushLine(ConsoleLine::systemWarn(format!(
                "[freeFOAM] No active case directory — open or export a case before running '{label}'."
            )));
            return;
        }
        if !self.servers.computeConnected {
            self.wslConsole.pushLine(ConsoleLine::systemWarn(format!(
                "[WSL2 Offline] Server 2 ({}) is not connected — cannot run '{label}'.",
                self.servers.computeServerUrl
            )));
            return;
        }
        self.recentJobLogs.clear();
        self.pushConsoleLine(format!("Command: Launching '{label}' ({cmd})"));
        self.net.send(NetCmd::RunJob {
            command: cmd,
            caseDir: self.activeCaseDir.clone(),
            distro: (!self.settings.wslDistro.trim().is_empty())
                .then(|| self.settings.wslDistro.clone()),
        });
    }

    pub(super) fn activeSketchEntities(&self) -> Vec<SketchEntityInput> {
        self.cadTool.sketchSession.toFbEntities()
    }

    pub(super) fn dispatchSketchCurveOp(
        &mut self,
        label: &str,
        entity: SketchEntityInput,
        summary: String,
    ) {
        self.history.truncate(self.rollbackIndex);
        let groupId = match self.activeSketchGroupId {
            Some(gid) if self.history.iter().any(|op| op.id == gid && op.isGroup) => gid,
            _ => {
                let gid = self.nextOpId;
                self.nextOpId += 1;
                let sketchNum = self.history.iter().filter(|op| op.isGroup).count() + 1;
                self.history.push(HistoryOp {
                    id: gid,
                    opKind: "SketchGroup".into(),
                    label: format!("Sketch {sketchNum}"),
                    summary: "1 curve".into(),
                    suppressed: false,
                    chainHash: self.chainHash.clone().unwrap_or_default(),
                    snapshotName: self.projectName.clone(),
                    paramsFbs: Vec::new(),
                    parentGroupId: None,
                    isGroup: true,
                    expanded: true,
                });
                self.activeSketchGroupId = Some(gid);
                gid
            }
        };
        let wireLabel = if self.cadTool.sketchOpts.construction && !label.starts_with("construction:") {
            format!("construction:{label}")
        } else {
            label.to_string()
        };
        let ucs = &self.cadTool.compass;
        let cacheDir = self.activeCacheDir();
        let params = CadOpParamsSpec {
            origin: Some(ucs.origin),
            normal: Some(ucs.zAxis),
            xAxis: Some(ucs.xAxis),
            groupId,
            label: wireLabel.clone(),
            entities: vec![entity],
            ..Default::default()
        };
        let storedBytes = encodeCadRpcRequest(&CadRpcRequestSpec {
            kind: CadRpcKindSpec::Op,
            opCode: CadOpCodeSpec::SketchAddCurve,
            livePhase: LivePhaseSpec::None,
            cacheDir: String::new(),
            chainHash: String::new(),
            paths: Vec::new(),
            importOpts: None,
            params: Some(params.clone()),
        });
        let reqBytes = encodeCadRpcRequest(&CadRpcRequestSpec {
            kind: CadRpcKindSpec::Op,
            opCode: CadOpCodeSpec::SketchAddCurve,
            livePhase: LivePhaseSpec::None,
            cacheDir,
            chainHash: String::new(),
            paths: Vec::new(),
            importOpts: None,
            params: Some(params),
        });
        let id = self.nextOpId;
        self.nextOpId += 1;
        self.history.push(HistoryOp {
            id,
            opKind: "SketchAddCurve".into(),
            label: label.into(),
            summary,
            suppressed: false,
            chainHash: String::new(),
            snapshotName: String::new(),
            paramsFbs: storedBytes,
            parentGroupId: Some(groupId),
            isGroup: false,
            expanded: true,
        });
        let childCount = self
            .history
            .iter()
            .filter(|op| op.parentGroupId == Some(groupId))
            .count();
        if let Some(grp) = self.history.iter_mut().find(|op| op.id == groupId) {
            grp.summary = if childCount == 1 {
                "1 curve".into()
            } else {
                format!("{childCount} curves")
            };
        }
        self.rollbackIndex = self.history.len();
        self.cadBusy = Some((
            format!("Running 'SketchAddCurve' ({label}) on NVIDIA SMLib kernel..."),
            Instant::now(),
        ));
        self.net.send(NetCmd::CadOperationRaw {
            opCode: CadOpCodeSpec::SketchAddCurve,
            reqBytes,
        });
    }

    pub(super) fn clearEngineSketchCurves(&mut self) {
        self.cadTool.sketchSession.clear();
        self.activeSketchGroupId = None;
        self.dispatchCadOp(
            CadOpCodeSpec::SketchClearCurves,
            CadOpParamsSpec::default(),
            "Clear sketch curves".into(),
            true,
        );
    }

    pub(super) fn solidifyActiveSketch(&mut self, nextTool: Option<ActiveCadTool>) {
        let engineCurves = self
            .cadTool
            .massReport
            .as_ref()
            .map(|r| (r.curveCount, r.curvesClosed))
            .unwrap_or((0, false));
        let localClosed = self
            .cadTool
            .sketchSession
            .entities
            .iter()
            .enumerate()
            .any(|(i, e)| !self.cadTool.sketchSession.isEntityConstruction(i) && e.isClosed());
        let isClosed = engineCurves.1 || self.cadTool.sketchSession.closedLoopDetected || localClosed;
        let count = engineCurves.0.max(self.cadTool.sketchSession.entities.len());
        if isClosed && count > 0 {
            self.cadTool.autoSelectPendingSurface = true;
            self.dispatchCadOp(
                CadOpCodeSpec::SketchSolidify,
                CadOpParamsSpec {
                    fromSessionCurves: true,
                    ..Default::default()
                },
                format!("Surface ({count} curves)"),
                true,
            );
        }
        if nextTool != Some(ActiveCadTool::Sketch2D) {
            self.activeSketchGroupId = None;
        }
        if let Some(tool) = nextTool {
            self.cadTool.activate(tool);
        } else {
            self.cadTool.resetToSelect();
        }
    }

    pub(super) fn projectImprintActiveSketch(&mut self) {
        let ucs = &self.cadTool.compass;
        let entities = self.activeSketchEntities();
        self.dispatchCadOp(
            CadOpCodeSpec::ProjectImprint,
            CadOpParamsSpec {
                origin: Some(ucs.origin),
                normal: Some(ucs.zAxis),
                xAxis: Some(ucs.xAxis),
                fromSessionCurves: entities.is_empty(),
                entities,
                ..CadOpParamsSpec::default()
            },
            "Project / Imprint Sketch".into(),
            true,
        );
    }

    pub(super) fn commitActiveSplineDraft(&mut self) {
        if self.cadTool.sketchSession.draftPts.len() < 2 {
            self.cadTool.sketchSession.draftPts.clear();
            return;
        }
        let isConstruction = self.cadTool.sketchOpts.construction;
        let pts = std::mem::take(&mut self.cadTool.sketchSession.draftPts);
        let n = pts.len();
        let ent = SketchEntity2D::Spline { points: pts };
        let fbEnt = ent.toFbInput();
        self.cadTool.sketchSession.pushEntity(ent, isConstruction);
        self.cadTool.liveDim.clear();
        self.dispatchSketchCurveOp("SketchSpline", fbEnt, format!("{n} pts"));
    }

    pub(super) fn commitSketchPoint(&mut self, uv: [f64; 2]) {
        let shape = self.cadTool.sketchOpts.shape;
        let sides = self.cadTool.sketchOpts.sides;
        let isConstruction = self.cadTool.sketchOpts.construction;
        const LOOP_CLOSE_EPS_M: f64 = 1e-4;
        let mut committed: Option<(&'static str, SketchEntityInput, String)> = None;
        {
            let sess = &mut self.cadTool.sketchSession;
            match shape {
                SketchShapeKind::Line => {
                    if let Some(&first) = sess.draftPts.first()
                        && let Some(&prev) = sess.draftPts.last()
                        && sess.draftPts.len() >= 3
                        && (uv[0] - first[0]).hypot(uv[1] - first[1]) < LOOP_CLOSE_EPS_M
                    {
                        let len = (first[0] - prev[0]).hypot(first[1] - prev[1]);
                        if len > 1e-6 {
                            let ent = SketchEntity2D::Line { a: prev, b: first };
                            let fbEnt = ent.toFbInput();
                            sess.pushEntity(ent, isConstruction);
                            committed = Some(("SketchLine", fbEnt, format!("close L={len:.3} m")));
                        }
                        sess.draftPts.clear();
                    } else {
                        if let Some(&prev) = sess.draftPts.last() {
                            let len = (uv[0] - prev[0]).hypot(uv[1] - prev[1]);
                            if len <= 1e-6 {
                                return;
                            }
                            let ent = SketchEntity2D::Line { a: prev, b: uv };
                            let fbEnt = ent.toFbInput();
                            sess.pushEntity(ent, isConstruction);
                            committed = Some(("SketchLine", fbEnt, format!("L={len:.3} m")));
                        }
                        sess.draftPts.push(uv);
                    }
                }
                SketchShapeKind::Rectangle => {
                    if let Some(a) = sess.draftPts.pop() {
                        let w = (uv[0] - a[0]).abs();
                        let h = (uv[1] - a[1]).abs();
                        let ent = SketchEntity2D::Rectangle { a, b: uv };
                        let fbEnt = ent.toFbInput();
                        sess.pushEntity(ent, isConstruction);
                        committed = Some(("SketchRect", fbEnt, format!("{w:.3} x {h:.3} m")));
                    } else {
                        sess.draftPts.push(uv);
                    }
                }
                SketchShapeKind::Circle => {
                    if let Some(c) = sess.draftPts.pop() {
                        let r = (uv[0] - c[0]).hypot(uv[1] - c[1]).max(1e-4);
                        let ent = SketchEntity2D::Circle { center: c, radius: r };
                        let fbEnt = ent.toFbInput();
                        sess.pushEntity(ent, isConstruction);
                        committed = Some(("SketchCircle", fbEnt, format!("R={r:.3} m")));
                    } else {
                        sess.draftPts.push(uv);
                    }
                }
                SketchShapeKind::Ellipse => {
                    if let Some(c) = sess.draftPts.pop() {
                        let rx = (uv[0] - c[0]).abs().max(1e-4);
                        let ry = (uv[1] - c[1]).abs().max(1e-4);
                        let ent = SketchEntity2D::Ellipse { center: c, rx, ry };
                        let fbEnt = ent.toFbInput();
                        sess.pushEntity(ent, isConstruction);
                        committed = Some(("SketchEllipse", fbEnt, format!("Rx={rx:.3} Ry={ry:.3} m")));
                    } else {
                        sess.draftPts.push(uv);
                    }
                }
                SketchShapeKind::Polygon => {
                    if let Some(c) = sess.draftPts.pop() {
                        let r = (uv[0] - c[0]).hypot(uv[1] - c[1]).max(1e-4);
                        let n = sides.clamp(3, 64);
                        let ent = SketchEntity2D::Polygon { center: c, radius: r, sides: n };
                        let fbEnt = ent.toFbInput();
                        sess.pushEntity(ent, isConstruction);
                        committed = Some(("SketchPolygon", fbEnt, format!("{n}-gon R={r:.3} m")));
                    } else {
                        sess.draftPts.push(uv);
                    }
                }
                SketchShapeKind::Arc => {
                    sess.draftPts.push(uv);
                    if sess.draftPts.len() >= 3 {
                        let p0 = sess.draftPts[0];
                        let p1 = sess.draftPts[1];
                        let p2 = sess.draftPts[2];
                        sess.draftPts.clear();
                        let ent = SketchEntity2D::Arc3Pt { start: p0, mid: p1, end: p2 };
                        let fbEnt = ent.toFbInput();
                        sess.pushEntity(ent, isConstruction);
                        committed = Some(("SketchArc", fbEnt, "3-pt arc".into()));
                    }
                }
                SketchShapeKind::Spline => {
                    if let Some(&first) = sess.draftPts.first()
                        && sess.draftPts.len() >= 3
                        && (uv[0] - first[0]).hypot(uv[1] - first[1]) < LOOP_CLOSE_EPS_M
                    {
                        let mut pts = std::mem::take(&mut sess.draftPts);
                        pts.push(first);
                        let n = pts.len();
                        let ent = SketchEntity2D::Spline { points: pts };
                        let fbEnt = ent.toFbInput();
                        sess.pushEntity(ent, isConstruction);
                        committed = Some(("SketchSpline", fbEnt, format!("closed {n} pts")));
                    } else {
                        sess.draftPts.push(uv);
                    }
                }
            }
        }
        if let Some((lbl, fbEnt, sum)) = committed {
            self.dispatchSketchCurveOp(lbl, fbEnt, sum);
        }
    }

    pub(super) fn alignCompassToPickedFace(&mut self, faceId: u32) {
        if faceId == 0 {
            return;
        }
        self.cadTool.pickFaceUcsPending = false;
        self.cadTool.pickOriginPending = false;
        self.cadTool.pendingCompassFaceId = Some(faceId);
        self.net.send(NetCmd::CadOperation {
            opCode: CadOpCodeSpec::QueryHandleFrame,
            params: CadOpParamsSpec {
                faceId,
                ..Default::default()
            },
            cacheDir: self.activeCacheDir(),
        });
    }

    pub(super) fn syncToolsWithCompass(&mut self) {
        let ucs = &self.cadTool.compass;
        self.cadTool.splitOpts.preset = SplitPlanePreset::PickedFace;
        self.cadTool.splitOpts.origin = ucs.origin;
        self.cadTool.splitOpts.normal = ucs.zAxis;
        self.cadTool.splitOpts.offsetM = 0.0;
        self.cadTool.primitiveOpts.origin = [0.0, 0.0, 0.0];
        self.cadTool.sketchSession.draftPts.clear();
        self.cadTool.liveDim.clear();
    }

    pub(super) fn handleToolAction(&mut self, action: ToolAction) {
        match action {
            ToolAction::CompassWorld => {
                self.cadTool.compass = CompassUcs::worldXy();
                self.cadTool.resetCompassBase();
                self.cadTool.pickOriginPending = false;
                self.cadTool.pickFaceUcsPending = false;
                self.syncToolsWithCompass();
                self.showGrid = true;
                self.showOriginTriad = true;
                self.pushConsoleLine("Compass: Reset to World UCS (Oxy +Z)".into());
            }
            ToolAction::CompassByFace => {
                if self.selectedFace != 0 {
                    self.alignCompassToPickedFace(self.selectedFace);
                } else {
                    self.cadTool.pickFaceUcsPending = true;
                    self.cadTool.pickOriginPending = false;
                    self.pushConsoleLine("Compass: Click a planar CAD face to align UCS.".into());
                }
            }
            ToolAction::CompassMoveOrigin => {
                self.cadTool.pickOriginPending = true;
                self.cadTool.pickFaceUcsPending = false;
                self.showGrid = true;
                self.showOriginTriad = true;
                self.pushConsoleLine("Compass: Click a point on the viewport to relocate UCS origin.".into());
            }
            ToolAction::CompassXPlus => {
                let orig = self.cadTool.compass.origin;
                self.cadTool.compass = CompassUcs::planeYzXPlus(orig);
                self.cadTool.resetCompassBase();
                self.cadTool.pickOriginPending = false;
                self.cadTool.pickFaceUcsPending = false;
                self.syncToolsWithCompass();
                self.showGrid = true;
                self.showOriginTriad = true;
                self.pushConsoleLine("Compass: Plane Oyz (+X normal)".into());
            }
            ToolAction::CompassYPlus => {
                let orig = self.cadTool.compass.origin;
                self.cadTool.compass = CompassUcs::planeXzYPlus(orig);
                self.cadTool.resetCompassBase();
                self.cadTool.pickOriginPending = false;
                self.cadTool.pickFaceUcsPending = false;
                self.syncToolsWithCompass();
                self.showGrid = true;
                self.showOriginTriad = true;
                self.pushConsoleLine("Compass: Plane Oxz (+Y normal)".into());
            }
            ToolAction::CompassZPlus => {
                let orig = self.cadTool.compass.origin;
                self.cadTool.compass = CompassUcs::planeXyZPlus(orig);
                self.cadTool.resetCompassBase();
                self.cadTool.pickOriginPending = false;
                self.cadTool.pickFaceUcsPending = false;
                self.syncToolsWithCompass();
                self.showGrid = true;
                self.showOriginTriad = true;
                self.pushConsoleLine("Compass: Plane Oxy (+Z normal)".into());
            }
            ToolAction::CompassFlip => {
                self.cadTool.compass.flipNormal();
                self.cadTool.resetCompassBase();
                self.syncToolsWithCompass();
                self.pushConsoleLine(format!("Compass: Flipped -> {}", self.cadTool.compass.label));
            }
            ToolAction::ViewOnCompass => {
                self.pushCameraHistory();
                let ucs = &self.cadTool.compass;
                self.camera.lookAtCompass(
                    glam::Vec3::new(ucs.origin[0] as f32, ucs.origin[1] as f32, ucs.origin[2] as f32),
                    glam::Vec3::new(ucs.yAxis[0] as f32, ucs.yAxis[1] as f32, ucs.yAxis[2] as f32),
                    glam::Vec3::new(ucs.zAxis[0] as f32, ucs.zAxis[1] as f32, ucs.zAxis[2] as f32),
                );
            }
            ToolAction::ActivateSketchShape(shape) => {
                if self.liveTxnActive {
                    self.abortLiveCadOp();
                }
                let enteringFresh = self.cadTool.activeTool != ActiveCadTool::Sketch2D;
                self.cadTool.activate(ActiveCadTool::Sketch2D);
                self.cadTool.sketchOpts.shape = shape;
                self.cadTool.sketchOpts.subOp = crate::cadToolState::SketchSubOp::Draw;
                self.cadTool.sketchSession.draftPts.clear();
                self.cadTool.liveDim.clear();
                self.syncToolsWithCompass();
                self.showGrid = true;
                if enteringFresh && self.cadTool.sketchOpts.autoLookAt {
                    self.handleToolAction(ToolAction::ViewOnCompass);
                }
                self.pushConsoleLine(format!("Sketch 2D: {} on {}", shape.label(), self.cadTool.compass.label));
            }
            ToolAction::SketchOffset2D => {
                if self.cadTool.activeTool != ActiveCadTool::Sketch2D
                    || self.cadTool.sketchOpts.subOp != crate::cadToolState::SketchSubOp::Offset2D
                {
                    self.cadTool.activeTool = ActiveCadTool::Sketch2D;
                    self.cadTool.sketchOpts.subOp = crate::cadToolState::SketchSubOp::Offset2D;
                    self.cadTool.sketchSession.draftPts.clear();
                    self.cadTool.liveDim.clear();
                    return;
                }
                let ucs = &self.cadTool.compass;
                let dist = if self.cadTool.sketchSession.offsetDistM.abs() > 1e-6 {
                    self.cadTool.sketchSession.offsetDistM
                } else {
                    0.02
                };
                let params = CadOpParamsSpec {
                    origin: Some(ucs.origin),
                    normal: Some(ucs.zAxis),
                    xAxis: Some(ucs.xAxis),
                    entities: self.activeSketchEntities(),
                    offsetM: dist,
                    buildFace: false,
                    ..Default::default()
                };
                self.dispatchCadOp(CadOpCodeSpec::SketchOffset2D, params, format!("Offset 2D {dist:.3} m"), true);
            }
            ToolAction::SketchFillet2D => {
                if self.cadTool.activeTool != ActiveCadTool::Sketch2D
                    || self.cadTool.sketchOpts.subOp != crate::cadToolState::SketchSubOp::Corner2D
                {
                    self.cadTool.activeTool = ActiveCadTool::Sketch2D;
                    self.cadTool.sketchOpts.subOp = crate::cadToolState::SketchSubOp::Corner2D;
                    self.cadTool.sketchSession.draftPts.clear();
                    self.cadTool.liveDim.clear();
                    return;
                }
                let ucs = &self.cadTool.compass;
                let r = if self.cadTool.sketchSession.filletRadiusM > 1e-5 {
                    self.cadTool.sketchSession.filletRadiusM
                } else {
                    0.015
                };
                let mode = if self.cadTool.sketchSession.filletChamfer { "chamfer" } else { "fillet" };
                let params = CadOpParamsSpec {
                    origin: Some(ucs.origin),
                    normal: Some(ucs.zAxis),
                    xAxis: Some(ucs.xAxis),
                    entities: self.activeSketchEntities(),
                    radiusM: Some(r),
                    mode: mode.into(),
                    buildFace: false,
                    ..Default::default()
                };
                self.dispatchCadOp(CadOpCodeSpec::SketchFillet2D, params, format!("2D {mode} R={r:.3} m"), true);
            }
            ToolAction::SketchTrim2D => {
                if self.cadTool.activeTool != ActiveCadTool::Sketch2D
                    || self.cadTool.sketchOpts.subOp != crate::cadToolState::SketchSubOp::Trim2D
                {
                    self.cadTool.activeTool = ActiveCadTool::Sketch2D;
                    self.cadTool.sketchOpts.subOp = crate::cadToolState::SketchSubOp::Trim2D;
                    self.cadTool.sketchSession.draftPts.clear();
                    self.cadTool.liveDim.clear();
                    return;
                }
                let ucs = &self.cadTool.compass;
                let params = CadOpParamsSpec {
                    origin: Some(ucs.origin),
                    normal: Some(ucs.zAxis),
                    xAxis: Some(ucs.xAxis),
                    entities: self.activeSketchEntities(),
                    keepLongest: false,
                    ..Default::default()
                };
                self.dispatchCadOp(CadOpCodeSpec::SketchTrim2D, params, "Trim / Intersect 2D".into(), true);
            }
            ToolAction::SketchSectionFromBrep => {
                let ucs = &self.cadTool.compass;
                let bodyId = self.activeTargetBodySummary().map(|b| b.bodyId).unwrap_or(0);
                let params = CadOpParamsSpec {
                    bodyId,
                    origin: Some(ucs.origin),
                    normal: Some(ucs.zAxis),
                    xAxis: Some(ucs.xAxis),
                    ..Default::default()
                };
                self.dispatchCadOp(CadOpCodeSpec::SketchSectionFromBrep, params, "Section -> 2D Sketch".into(), true);
            }
            ToolAction::SketchBoolean2D => {
                if self.cadTool.activeTool != ActiveCadTool::Sketch2D
                    || self.cadTool.sketchOpts.subOp != crate::cadToolState::SketchSubOp::Boolean2D
                {
                    self.cadTool.activeTool = ActiveCadTool::Sketch2D;
                    self.cadTool.sketchOpts.subOp = crate::cadToolState::SketchSubOp::Boolean2D;
                    self.cadTool.sketchSession.draftPts.clear();
                    self.cadTool.liveDim.clear();
                    return;
                }
                let ucs = &self.cadTool.compass;
                let mode = if self.cadTool.sketchSession.boolMode.is_empty() {
                    "union".to_string()
                } else {
                    self.cadTool.sketchSession.boolMode.clone()
                };
                let closedProfiles: Vec<SketchEntityInput> = self
                    .cadTool
                    .sketchSession
                    .entities
                    .iter()
                    .enumerate()
                    .filter(|(i, e)| !self.cadTool.sketchSession.isEntityConstruction(*i) && e.isClosed())
                    .map(|(_, e)| e.toFbInput())
                    .collect();
                let engineHasClosed = self
                    .cadTool
                    .massReport
                    .as_ref()
                    .is_some_and(|r| r.curvesClosed && r.curveCount >= 2);
                if closedProfiles.len() < 2 && !engineHasClosed {
                    self.pushConsoleLine(
                        "Warning: Boolean 2D requires at least 2 closed sketch profiles.".into(),
                    );
                    return;
                }
                let params = if closedProfiles.len() >= 2 {
                    CadOpParamsSpec {
                        origin: Some(ucs.origin),
                        normal: Some(ucs.zAxis),
                        xAxis: Some(ucs.xAxis),
                        mode: mode.clone(),
                        profileA: vec![closedProfiles[0].clone()],
                        profileB: vec![closedProfiles[1].clone()],
                        buildFace: false,
                        ..Default::default()
                    }
                } else {
                    CadOpParamsSpec {
                        origin: Some(ucs.origin),
                        normal: Some(ucs.zAxis),
                        xAxis: Some(ucs.xAxis),
                        mode: mode.clone(),
                        fromSessionCurves: true,
                        buildFace: false,
                        ..Default::default()
                    }
                };
                self.dispatchCadOp(CadOpCodeSpec::SketchBoolean2D, params, format!("2D Boolean ({mode})"), true);
            }
            ToolAction::ActivateRotateModel => {
                if self.liveTxnActive {
                    self.abortLiveCadOp();
                }
                self.cadTool.activate(ActiveCadTool::Move);
                self.cadTool.moveOpts.kind = MoveKind::Rotate;
                self.cadTool.moveOpts.axis = MoveAxisMode::AxisZ;
                self.cadTool.moveOpts.angleDeg = 0.0;
                self.pushConsoleLine("Geometry: Rotate Model (SmApiRotate around Compass axis)".into());
            }
            ToolAction::NewCase => {
                let defaultParent = self
                    .activeCaseDir
                    .as_deref()
                    .and_then(|p| Path::new(p).parent())
                    .and_then(|p| p.to_str())
                    .map(str::to_string);
                self.newCaseWizard.openFresh(
                    defaultParent.as_deref(),
                    self.physicsSetup.nProcs,
                    self.physicsSetup.decomposeMethod,
                    &self.schema,
                );
            }
            ToolAction::OpenCaseDir => {
                if let Some(dir) = rfd::FileDialog::new().set_title("Open freeFOAM / OpenFOAM Case").pick_folder() {
                    if self.settings.connectionMode.isRemote() {
                        let hostLbl = if self.settings.connectionMode == freeFOAMProtocol::ConnectionMode::RemoteSsh {
                            self.settings.remoteSshTarget.clone()
                        } else {
                            self.settings.remoteLanHost.clone()
                        };
                        self.remoteSyncDialog.openForLocalDir(
                            dir,
                            hostLbl,
                            "~/freeFOAM_cases".into(),
                        );
                    } else {
                        self.openLocalCaseDir(dir);
                    }
                }
            }
            ToolAction::ExportCaseArchive => {
                let Some(caseDir) = self.activeCaseDir.clone() else {
                    self.pushConsoleLine("Command: No active case directory to export.".into());
                    return;
                };
                let defaultName = format!("{}.ffca.zst", self.projectName);
                if let Some(dest) = rfd::FileDialog::new()
                    .set_title("Export Case Archive (.ffca.zst)")
                    .set_file_name(&defaultName)
                    .save_file()
                {
                    let filter = freeFOAMProtocol::caseArchive::CaseSyncFilter::default();
                    if self.settings.connectionMode.isRemote() {
                        self.net.send(NetCmd::RemoteExportArchive {
                            caseDir,
                            destFile: dest,
                            filter,
                        });
                    } else {
                        match freeFOAMProtocol::caseArchive::packCaseArchive(
                            Path::new(&caseDir),
                            &filter,
                        )
                        .and_then(|bytes| {
                            std::fs::write(&dest, &bytes)?;
                            Ok(bytes.len())
                        }) {
                            Ok(n) => self.pushConsoleLine(format!(
                                "Command: Exported case archive '{}' ({n} B zstd).",
                                dest.display()
                            )),
                            Err(e) => self.pushConsoleLine(format!(
                                "Command: Archive export failed: {e}"
                            )),
                        }
                    }
                }
            }
            ToolAction::SaveSession => {
                if self.activeCaseDir.is_none()
                    && let Some(dir) = rfd::FileDialog::new().set_title("Save Case Directory").pick_folder()
                {
                    self.activeCaseDir = Some(dir.display().to_string());
                    if let Some(name) = dir.file_name().and_then(|s| s.to_str()) {
                        self.projectName = name.to_string();
                    }
                }
                match self.saveCaseProject() {
                    Ok(bytes) => {
                        self.pushConsoleLine(format!(
                            "Command: Saved binary freeFOAM/project.ffproj ({bytes} B, zstd+xxh3, {} patches, {} ops).",
                            self.patches.len(),
                            self.history.len()
                        ));
                    }
                    Err(e) => {
                        self.pushConsoleLine(format!("Command: Save failed: {e}"));
                    }
                }
            }
            ToolAction::ImportCadFile => {
                if let Some(paths) = rfd::FileDialog::new()
                    .set_title("Import CAD or Single / Multi-File STL")
                    .add_filter(
                        "CAD & Mesh",
                        &["cadm", "stl", "smb", "usda", "usdc", "usd", "brep", "stp", "step", "igs", "iges"],
                    )
                    .pick_files()
                {
                    self.importCadPaths(paths);
                }
            }
            ToolAction::ActivateCadTool(tool) => {
                if self.liveTxnActive {
                    self.abortLiveCadOp();
                }
                let closedEngine = self
                    .cadTool
                    .massReport
                    .as_ref()
                    .is_some_and(|r| r.curvesClosed && r.curveCount > 0);
                if self.cadTool.activeTool == ActiveCadTool::Sketch2D
                    && tool != ActiveCadTool::Sketch2D
                    && tool != ActiveCadTool::PipeSweep
                    && (closedEngine || self.cadTool.sketchSession.closedLoopDetected)
                {
                    self.solidifyActiveSketch(Some(tool));
                } else {
                    let enteringFreshSketch =
                        tool == ActiveCadTool::Sketch2D && self.cadTool.activeTool != ActiveCadTool::Sketch2D;
                    self.cadTool.activate(tool);
                    if enteringFreshSketch && self.cadTool.sketchOpts.autoLookAt {
                        self.showGrid = true;
                        self.handleToolAction(ToolAction::ViewOnCompass);
                    }
                    if matches!(tool, ActiveCadTool::Pull | ActiveCadTool::Move) {
                        self.queryKernelHandleFrame(false, None);
                    }
                }
                if tool == ActiveCadTool::Combine {
                    self.cadTool.combineOpts.useMultiBody = self.bodies.len() >= 2;
                    if self.bodies.len() >= 2 {
                        if self.cadTool.combineOpts.targetBodyId == 0 {
                            self.cadTool.combineOpts.targetBodyId = self.bodies[0].bodyId;
                        }
                        if self.cadTool.combineOpts.toolBodyId == 0
                            || self.cadTool.combineOpts.toolBodyId == self.cadTool.combineOpts.targetBodyId
                        {
                            self.cadTool.combineOpts.toolBodyId = self.bodies[1].bodyId;
                        }
                    }
                }
                if tool == ActiveCadTool::Move
                    && self.cadTool.moveOpts.kind == crate::cadToolState::MoveKind::Rotate
                {
                    self.cadTool.moveOpts.kind = crate::cadToolState::MoveKind::Translate;
                }
                if tool == ActiveCadTool::Enclosure && !self.bodies.is_empty() {
                    let (bmin, bmax) = self.activeFitBbox();
                    let dx = ((bmax[0] - bmin[0]).abs() as f64).max(0.2);
                    let dy = ((bmax[1] - bmin[1]).abs() as f64).max(0.2);
                    let dz = ((bmax[2] - bmin[2]).abs() as f64).max(0.2);
                    self.cadTool.enclosureOpts.padding = [dx * 0.5, dx * 1.5, dy * 0.5, dy * 0.5, dz * 0.5, dz * 0.5];
                } else if matches!(
                    tool,
                    ActiveCadTool::CheckGeom
                        | ActiveCadTool::InterferenceCheck
                        | ActiveCadTool::ExactMeasure
                ) && !self.bodies.is_empty()
                {
                    self.dispatchActiveCadTool();
                }
                self.pushConsoleLine(format!("Command: CAD Tool -> {}", tool.title()));
            }
            ToolAction::ToggleSection => {
                self.section.enabled = !self.section.enabled;
                if self.section.enabled {
                    let (mn, mx) = self.activeFitBbox();
                    let ax = if self.section.normal[0].abs() > 0.5 {
                        0
                    } else if self.section.normal[1].abs() > 0.5 {
                        1
                    } else {
                        2
                    };
                    if self.section.offset < mn[ax] || self.section.offset > mx[ax] {
                        self.section.offset = 0.5 * (mn[ax] + mx[ax]);
                    }
                }
                self.recomputeSectionSlice();
                self.pushConsoleLine(format!(
                    "Command: <Section {} ({})>",
                    if self.section.enabled { "on" } else { "off" },
                    if self.crinkleMode && self.hasSkinMesh() { "Crinkle" } else { "Planar" }
                ));
            }
            ToolAction::GenerateMesh => {
                self.meshSetup.mesher = self.meshSetup.mesher.canonical();
                match self.meshSetup.mesher {
                    MesherKind::None => {
                        self.pushConsoleLine("Command: Select a Mesher (snappyHexMesh or cfMesh) first.".into());
                        return;
                    }
                    MesherKind::SnappyHexMesh | MesherKind::BlockMesh | MesherKind::FfMeshing => {
                        let stlOpt = match self.prepareMeshingDicts(true) {
                            Ok((_, s)) => s,
                            Err(e) => {
                                self.reportMeshPrepError(e);
                                return;
                            }
                        };
                        let mut cmds = Vec::new();
                        let hasFreshBm =
                            self.blockMeshFresh && self.hasPolyMeshFilesOnDisk();
                        if !hasFreshBm {
                            cmds.push("blockMesh".to_string());
                        }
                        cmds.push(
                            "test -f constant/polyMesh/points && test -f constant/polyMesh/faces"
                                .to_string(),
                        );
                        if self.meshSetup.extractFeatures {
                            let stlName = stlOpt.unwrap_or_else(|| format!("{}.stl", sanitizeSolidName(&self.projectName)));
                            let stem = Path::new(&stlName).file_stem().and_then(|s| s.to_str()).unwrap_or("geometry");
                            let emeshRel = format!("constant/triSurface/{stem}.eMesh");
                            let stlRel = format!("constant/triSurface/{stlName}");
                            let featCmd = match self.physicsSetup.ofFlavor {
                                OpenFoamFlavor::OpenFoamCom => "surfaceFeatureExtract",
                                OpenFoamFlavor::OpenFoamOrg => "surfaceFeatures",
                            };
                            if self.shouldRunFeatureExtract(&emeshRel, &stlRel, "snappyIncludedAngleDeg", self.meshSetup.snappyIncludedAngleDeg) {
                                cmds.push(featCmd.to_string());
                                self.recordFeatureExtractAngle("snappyIncludedAngleDeg", self.meshSetup.snappyIncludedAngleDeg);
                            } else {
                                cmds.push(format!(
                                    "if [ ! -s constant/triSurface/{stem}.eMesh ] || [ constant/triSurface/{stlName} -nt constant/triSurface/{stem}.eMesh ]; then {featCmd}; fi"
                                ));
                            }
                        }
                        let nProcs = self.physicsSetup.nProcs.max(1);
                        if nProcs > 1 {
                            cmds.push(format!(
                                "decomposePar -force -noZero && mpirun --allow-run-as-root -np {nProcs} snappyHexMesh -parallel -overwrite && reconstructParMesh -constant && rm -rf processor*"
                            ));
                        } else {
                            cmds.push("snappyHexMesh -overwrite".to_string());
                        }
                        let hasSymPatch = self.meshSetup.patchRefinements.iter().any(|pr| {
                            self.namedGroups.iter().any(|g| {
                                sanitizeSolidName(&g.name) == sanitizeSolidName(&pr.patchName)
                                    && g.roleId.to_ascii_lowercase().contains("sym")
                            })
                        });
                        if hasSymPatch {
                            cmds.push("changeDictionary -constant -noZero".to_string());
                        }
                        if !self.meshSetup.extraRegions.is_empty() && self.meshSetup.autoSplitRegions {
                            cmds.push("splitMeshRegions -cellZones -overwrite".to_string());
                        }
                        self.pendingMeshJobAfterDicts =
                            Some(("snappyHexMesh".into(), cmds.join(" && "), 2));
                    }
                    MesherKind::CfMesh => {
                        let stlOpt = match self.prepareMeshingDicts(true) {
                            Ok((_, stlOpt)) => stlOpt,
                            Err(e) => {
                                self.reportMeshPrepError(e);
                                return;
                            }
                        };
                        let Some(stlName) = stlOpt else {
                            self.reportMeshPrepError(
                                "No STL surface found in constant/triSurface/ for cfMesh.".into(),
                            );
                            return;
                        };
                        let rawStem = Path::new(&stlName)
                            .file_stem()
                            .and_then(|s| s.to_str())
                            .unwrap_or(&stlName);
                        let mut stemOwned = rawStem.to_string();
                        for ext in [".igs", ".iges", ".stp", ".step", ".brep", ".obj", ".IGS", ".IGES", ".STP", ".STEP"] {
                            if let Some(stripped) = stemOwned.strip_suffix(ext) {
                                stemOwned = stripped.to_string();
                                break;
                            }
                        }
                        let stem = stemOwned.as_str();
                        let mut cmds = Vec::new();
                        let activeStem = if self.meshSetup.cfDomainMode == CfDomainMode::ExternalBoundingBox {
                            let o = self.meshSetup.cfBoundingBoxOffsets;
                            cmds.push(format!(
                                "surfaceGenerateBoundingBox constant/triSurface/{stlName} constant/triSurface/{stem}_box.stl {} {} {} {} {} {}",
                                o[0].max(0.0), o[1].max(0.0), o[2].max(0.0), o[3].max(0.0), o[4].max(0.0), o[5].max(0.0)
                            ));
                            format!("{stem}_box")
                        } else {
                            stem.to_string()
                        };
                        let activeStl = if self.meshSetup.cfDomainMode == CfDomainMode::ExternalBoundingBox {
                            format!("{activeStem}.stl")
                        } else {
                            stlName.clone()
                        };
                        if self.meshSetup.cfExtractFeatures {
                            let fmsRel = format!("constant/triSurface/{activeStem}.fms");
                            let stlRel = format!("constant/triSurface/{activeStl}");
                            if self.shouldRunFeatureExtract(&fmsRel, &stlRel, "cfFeatureAngleDeg", self.meshSetup.cfFeatureAngleDeg) {
                                cmds.push(format!(
                                    "surfaceFeatureEdges -angle {:.1} constant/triSurface/{activeStl} constant/triSurface/{activeStem}.fms",
                                    self.meshSetup.cfFeatureAngleDeg
                                ));
                                self.recordFeatureExtractAngle("cfFeatureAngleDeg", self.meshSetup.cfFeatureAngleDeg);
                            } else {
                                cmds.push(format!(
                                    "if [ ! -s constant/triSurface/{activeStem}.fms ] || [ constant/triSurface/{activeStl} -nt constant/triSurface/{activeStem}.fms ]; then surfaceFeatureEdges -angle {:.1} constant/triSurface/{activeStl} constant/triSurface/{activeStem}.fms; fi",
                                    self.meshSetup.cfFeatureAngleDeg
                                ));
                            }
                        }
                        let nProcs = self.physicsSetup.nProcs.max(1);
                        if nProcs > 1 {
                            cmds.push(format!("export OMP_NUM_THREADS={nProcs}"));
                        }
                        cmds.push(self.meshSetup.cfWorkflow.label().to_string());
                        let hasCellZones = self.meshSetup.cfObjects.iter().any(|obj| {
                            obj.zoneRole == VolumeZoneRole::CellZone
                                && matches!(obj.kind, CfObjectKind::Box | CfObjectKind::Sphere | CfObjectKind::Cone | CfObjectKind::HollowCone)
                        });
                        if hasCellZones {
                            cmds.push("topoSet".to_string());
                        }
                        if self.meshSetup.cfImproveQuality {
                            cmds.push("improveMeshQuality".to_string());
                        }
                        self.pendingMeshJobAfterDicts =
                            Some(("cfMesh".into(), cmds.join(" && "), 3));
                    }
                }
            }
            ToolAction::CheckMesh => {
                self.runOpenfoamUtility("checkMesh", "checkMesh -allGeometry -allTopology".into());
            }
            ToolAction::LoadSkinMesh => {
                if self.servers.cadConnected && self.servers.vtkEnabled {
                    let targetPath = self.activeCaseDir.clone().or_else(|| {
                        rfd::FileDialog::new()
                            .set_title("Select OpenFOAM Case Folder or Mesh File")
                            .pick_folder()
                            .map(|d| d.display().to_string())
                    });
                    if let Some(path) = targetPath {
                        self.meshLoadPending = true;
                        self.showSkinMesh = true;
                        self.cadBusy = Some((format!("Loading VTK/OpenMP mesh ({path})..."), Instant::now()));
                        self.net.send(NetCmd::MeshLoad {
                            path,
                            caseType: "auto".into(),
                        });
                    }
                } else {
                    self.pushConsoleLine("Command: Engine VTK offline — cannot load skin mesh.".into());
                }
            }
            ToolAction::OpenMeshSetup => {
                self.showMeshSetupWin = true;
                self.popupBringToFront = Some("ffMeshEditorDialog");
            }
            ToolAction::OpenExtrudeMesh => {
                if self.meshSetup.extrude2DMode == Extrude2DMode::None {
                    self.meshSetup.extrude2DMode = Extrude2DMode::Planar2D;
                }
                self.showExtrudeMeshWin = true;
                self.popupBringToFront = Some("ffExtrudeMeshDialog");
            }
            ToolAction::StlCheck => {
                self.dispatchStlPolyOp(CadOpCodeSpec::StlCheck, "Check STL (SmPolyBrep)");
            }
            ToolAction::StlAutoFix => {
                self.dispatchStlPolyOp(CadOpCodeSpec::StlAutoFix, "Auto-Fix STL (SmPolyBrep)");
            }
            ToolAction::StlSplitShells => {
                self.dispatchStlPolyOp(CadOpCodeSpec::StlSplitShells, "Split STL Shells (SmPolyBrep)");
            }
            ToolAction::StlDecimate => {
                self.dispatchStlPolyOp(CadOpCodeSpec::StlDecimate, "Decimate STL (SmPolyBrep)");
            }
            ToolAction::StlSmooth => {
                self.dispatchStlPolyOp(CadOpCodeSpec::StlSmooth, "Smooth STL (SmPolyBrep)");
            }
            ToolAction::ExportOpenFoamCase => {
                let caseDir = self.activeCaseDir.clone().or_else(|| {
                    rfd::FileDialog::new()
                        .set_title("Select OpenFOAM Case Folder to Export")
                        .pick_folder()
                        .map(|d| d.display().to_string())
                });
                if let Some(dir) = caseDir {
                    if self.activeCaseDir.is_none() {
                        self.activeCaseDir = Some(dir.clone());
                        self.caseBrowser.syncCaseDir(self.activeCaseDir.as_deref(), self.settings.connectionMode.isRemote());
                    }
                    self.refreshValidationAndBadges();
                    for issue in &self.validationIssues {
                        match issue.severity {
                            ValidationSeverity::Error => {
                                self.wslConsole.pushLine(ConsoleLine::systemErr(format!(
                                    "[{}] {}",
                                    issue.code, issue.message
                                )));
                            }
                            ValidationSeverity::Warning => {
                                self.wslConsole.pushLine(ConsoleLine::systemWarn(format!(
                                    "[{}] {}",
                                    issue.code, issue.message
                                )));
                            }
                            ValidationSeverity::Info => {}
                        }
                    }
                    let edits = self.collectCasePatchEdits();
                    self.net.send(NetCmd::CasePatch {
                        caseDir: dir,
                        distro: (!self.settings.wslDistro.trim().is_empty())
                            .then(|| self.settings.wslDistro.clone()),
                        bashrc: self.selectedOfBashrc(),
                        edits,
                    });
                }
            }
            ToolAction::RunSolver => {
                self.refreshValidationAndBadges();
                if self
                    .validationIssues
                    .iter()
                    .any(|i| i.severity == ValidationSeverity::Error)
                {
                    for issue in &self.validationIssues {
                        if issue.severity == ValidationSeverity::Error {
                            self.wslConsole.pushLine(ConsoleLine::systemErr(format!(
                                "[Validation Error: {}] {}",
                                issue.code, issue.message
                            )));
                        }
                    }
                    self.openInspectorWindow(InspectorTarget::ValidationReport);
                    self.showPtyBar = true;
                    self.wslConsole.expanded = true;
                    return;
                }
                let mut preRunErrors: Vec<String> = Vec::new();
                if let Some(ref mo) = self.meshObject {
                    for mp in &mo.patches {
                        if mp.suppressed {
                            continue;
                        }
                        for (fid, cfg) in &mp.fieldBcs {
                            if cfg.bcType.ends_with("Vector")
                                || cfg.bcType.ends_with("Scalar")
                                || cfg.bcType.ends_with("Temp")
                            {
                                preRunErrors.push(format!(
                                    "Patch '{}' field '{}' uses unmapped catalog BC '{}'.",
                                    mp.name, fid, cfg.bcType
                                ));
                            }
                            if matches!(fid.as_str(), "T" | "epsilon" | "omega") {
                                for pk in ["value", "inletValue", "T0"] {
                                    if let Some(v) = cfg.params.get(pk).and_then(|x| x.asF64())
                                        && v <= 0.0
                                    {
                                        preRunErrors.push(format!(
                                            "Patch '{}' field '{}' has invalid {} = {} (must be > 0).",
                                            mp.name, fid, pk, v
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                if !preRunErrors.is_empty() {
                    for errLine in preRunErrors {
                        self.pushEngineError(format!("[Pre-Run Check] {errLine}"));
                    }
                    self.showPtyBar = true;
                    self.wslConsole.expanded = true;
                    return;
                }
                let hadDirtyEdits = self.caseSyncDirtyAt.is_some();
                self.recentJobLogs.clear();
                self.refreshCaseIntegrity();
                let nProcs = self.physicsSetup.nProcs.max(1);
                let isResumeLatest = self.physicsSetup.controlDict.startFrom == "latestTime";
                let existingProcCount = self
                    .meshObject
                    .as_ref()
                    .map(|m| m.processorCount)
                    .unwrap_or(0);
                let canPreserveProcs = isResumeLatest
                    && !self.decompStale
                    && self.hasProcessorDirs
                    && (existingProcCount == 0 || existingProcCount == nProcs);
                let forceDecomp = (self.decompStale || !self.hasProcessorDirs) && !canPreserveProcs;
                let cmd = if nProcs > 1 {
                    if forceDecomp {
                        self.stampDecomposeCompleted();
                        format!(
                            r#"decomposePar -force && mpirun --allow-run-as-root -np {nProcs} {} -parallel"#,
                            self.physicsSetup.solverId
                        )
                    } else {
                        self.stampDecomposeCompleted();
                        format!(
                            r#"([ "$(ls -d processor* 2>/dev/null | wc -l)" -eq {nProcs} ] && [ -d processor0/constant/polyMesh ]) || decomposePar -force && mpirun --allow-run-as-root -np {nProcs} {} -parallel"#,
                            self.physicsSetup.solverId
                        )
                    }
                } else {
                    self.physicsSetup.solverId.clone()
                };
                if self.gracefulStopPending || self.physicsSetup.controlDict.stopAt == "writeNow" {
                    self.gracefulStopPending = false;
                    self.physicsSetup.controlDict.stopAt = "endTime".into();
                    self.caseDirtyMask.controlDict = true;
                }
                let hadDirtyEdits = hadDirtyEdits || self.caseDirtyMask.any();
                if self.servers.computeConnected {
                    self.telemetry.clear();
                    self.showPlotWin = true;
                    self.plotTab = PlotTab::Residuals;
                    if hadDirtyEdits {
                        self.pendingSolverJobAfterPatch = Some(cmd);
                        self.caseSyncDirtyAt = Some(Instant::now() - Duration::from_secs(1));
                        self.flushAutoSyncIfReady();
                    } else {
                        self.net.send(NetCmd::RunJob {
                            command: cmd,
                            caseDir: self.activeCaseDir.clone(),
                            distro: (!self.settings.wslDistro.trim().is_empty())
                                .then(|| self.settings.wslDistro.clone()),
                        });
                    }
                } else {
                    self.pushConsoleLine(format!(
                        "Command: Remote compute offline ({}) — check connection in Settings",
                        self.servers.computeServerUrl
                    ));
                    self.showPtyBar = true;
                }
            }
            ToolAction::GracefulStopSolver => {
                if let Some(ref dir) = self.activeCaseDir
                    && self.servers.computeConnected
                {
                    self.gracefulStopPending = true;
                    self.net.send(NetCmd::CasePatch {
                        caseDir: dir.clone(),
                        distro: (!self.settings.wslDistro.trim().is_empty())
                            .then(|| self.settings.wslDistro.clone()),
                        bashrc: self.selectedOfBashrc(),
                        edits: vec![CaseDictEditDto {
                            relPath: "system/controlDict".into(),
                            keyPath: vec!["stopAt".into()],
                            value: "writeNow".into(),
                            ..CaseDictEditDto::default()
                        }],
                    });
                    self.pushConsoleLine(
                        "Command: Signaled OpenFOAM graceful Write & Stop (system/controlDict stopAt = writeNow).".into(),
                    );
                } else {
                    self.net.send(NetCmd::StopJob);
                }
            }
            ToolAction::StopSolver => {
                self.net.send(NetCmd::StopJob);
            }
            ToolAction::ReconstructPar => {
                self.openInspectorWindow(InspectorTarget::ReconstructPar);
                self.popupBringToFront = Some("inspector");
            }
            ToolAction::RunPostProcess => {
                let nProcs = self.physicsSetup.nProcs.max(1);
                let solverId = &self.physicsSetup.solverId;
                let cmd = format!(
                    "if [ -d processor0 ]; then mpirun --allow-run-as-root -np {nProcs} {solverId} -parallel -postProcess -latestTime; else {solverId} -postProcess -latestTime; fi"
                );
                if self.caseSyncDirtyAt.is_some() && self.servers.computeConnected {
                    self.showPtyBar = true;
                    self.wslConsole.expanded = true;
                    self.recentJobLogs.clear();
                    self.pendingSolverJobAfterPatch = Some(cmd);
                    self.pushConsoleLine("Command: Flushing pending dicts before 'postProcess'.".into());
                    self.flushCaseSyncNow();
                } else {
                    self.runOpenfoamUtility("postProcess", cmd);
                }
            }
            ToolAction::ToggleResiduals => {
                self.showPlotWin = !self.showPlotWin;
                self.plotTab = PlotTab::Residuals;
                if self.showPlotWin {
                    self.popupBringToFront = Some("residuals_monitor");
                }
            }
            ToolAction::OpenParaView => {
                let pvPath = self.settings.paraviewPath.trim().to_string();
                if pvPath.is_empty() {
                    self.pushConsoleLine(
                        "Command: ParaView path not configured — set it in Settings -> ParaView".into(),
                    );
                    self.settingsCat = SettingsCategory::ParaView;
                    self.showSettingsWin = true;
                } else if let Some(ref dir) = self.activeCaseDir {
                    let casePath = Path::new(dir);
                    let stem = casePath
                        .file_name()
                        .and_then(|s| s.to_str())
                        .filter(|s| !s.is_empty())
                        .unwrap_or("case");
                    let foamFile = casePath.join(format!("{stem}.foam"));
                    if !foamFile.exists() {
                        let _ = std::fs::File::create(&foamFile);
                    }
                    match std::process::Command::new(&pvPath).arg(&foamFile).spawn() {
                        Ok(_) => self.pushConsoleLine(format!(
                            "Command: Launched ParaView with '{}'",
                            foamFile.display()
                        )),
                        Err(e) => self.pushConsoleLine(format!(
                            "Command: Failed to launch ParaView ('{pvPath}'): {e}"
                        )),
                    }
                } else {
                    self.pushConsoleLine(
                        "Command: No active OpenFOAM case directory to open in ParaView.".into(),
                    );
                }
            }
            ToolAction::UnifyNormals => {
                self.dispatchCadOp(CadOpCodeSpec::UnifyNormals, CadOpParamsSpec::default(), "Unify Face Normals".into(), true);
            }
            ToolAction::ToggleBoxSelect => {
                self.cadTool.boxSelectMode = !self.cadTool.boxSelectMode;
                if self.cadTool.boxSelectMode {
                    self.boxZoomMode = false;
                    self.measureMode = false;
                    self.probeMode = false;
                }
                self.pushConsoleLine(format!(
                    "Command: <Box Select {}> (Drag L->R Window / R->L Crossing)",
                    if self.cadTool.boxSelectMode { "on" } else { "off" }
                ));
            }
            ToolAction::ExitApp => {
                self.exitRequested = true;
            }
        }
    }
}

impl FreeFoamApp {

    pub(super) fn requestCaseSnapshot(&mut self, caseDir: &str) {
        if self.servers.computeConnected {
            self.net.send(NetCmd::CaseSnapshot {
                caseDir: caseDir.to_string(),
                distro: (!self.settings.wslDistro.trim().is_empty())
                    .then(|| self.settings.wslDistro.clone()),
                bashrc: self.selectedOfBashrc(),
            });
        }
    }

    pub(super) fn applyCaseSnapshot(&mut self, caseDir: &str, snap: CaseSnapshotDto) {
        if self.activeCaseDir.as_deref() != Some(caseDir) {
            return;
        }
        let dirtyCtrl = self.caseDirtyMask.controlDict;
        let dirtyDecomp = self.caseDirtyMask.decomposePar;
        let dirtyInit = self.caseDirtyMask.initialFields;
        let dirtyMesh = self.meshSyncDirtyAt.is_some();
        if !dirtyCtrl && !snap.solverId.is_empty() {
            self.physicsSetup.solverId = snap.solverId.clone();
        }
        if !snap.turbulenceId.is_empty() {
            self.physicsSetup.turbulenceId = snap.turbulenceId.clone();
        }
        if !snap.materialId.is_empty() {
            self.physicsSetup.materialId = snap.materialId.clone();
        }
        if snap.hasOperatingTemp && snap.operatingTempK > 0.0 {
            self.physicsSetup.operatingTempK = snap.operatingTempK;
        }
        if snap.hasGravity {
            self.physicsSetup.gravity = snap.gravity;
        }
        if !dirtyDecomp && snap.nProcs > 0 {
            self.physicsSetup.nProcs = snap.nProcs as usize;
        }
        if !dirtyCtrl {
            if snap.endTime > 0.0 {
                self.physicsSetup.endTime = snap.endTime;
            }
            if snap.deltaT > 0.0 {
                self.physicsSetup.deltaT = snap.deltaT;
            }
            if snap.writeInterval > 0.0 {
                self.physicsSetup.writeInterval = snap.writeInterval;
            }
            if !snap.startFrom.is_empty() {
                self.physicsSetup.controlDict.startFrom = snap.startFrom.clone();
            }
            if !snap.stopAt.is_empty() {
                self.physicsSetup.controlDict.stopAt = snap.stopAt.clone();
            }
            if !snap.writeControl.is_empty() {
                self.physicsSetup.controlDict.writeControl = snap.writeControl.clone();
            }
            if !snap.writeFormat.is_empty() {
                self.physicsSetup.controlDict.writeFormat = snap.writeFormat.clone();
            }
            if snap.writePrecision > 0 {
                self.physicsSetup.controlDict.writePrecision = snap.writePrecision;
            }
            self.physicsSetup.controlDict.writeCompression = snap.writeCompression;
            if !snap.timeFormat.is_empty() {
                self.physicsSetup.controlDict.timeFormat = snap.timeFormat.clone();
            }
        }
        let sysMap: std::collections::BTreeMap<&str, &str> = snap
            .systemEntries
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let parseF64Opt = |k: &str| -> Option<f64> {
            sysMap
                .get(k)
                .and_then(|v| v.trim().split_whitespace().next())
                .and_then(|t| t.parse::<f64>().ok())
                .filter(|x| x.is_finite())
        };
        let parseBoolOpt = |k: &str| -> Option<bool> {
            sysMap.get(k).map(|v| {
                let lo = v.trim().to_ascii_lowercase();
                matches!(lo.as_str(), "1" | "true" | "yes" | "on")
            })
        };
        let parseVec3Opt = |k: &str| -> Option<[f64; 3]> {
            let raw = sysMap.get(k)?;
            let nums: Vec<f64> = raw
                .trim()
                .trim_matches(|c| c == '(' || c == ')')
                .split_whitespace()
                .filter_map(|t| t.parse::<f64>().ok())
                .collect();
            if nums.len() >= 3 {
                Some([nums[0], nums[1], nums[2]])
            } else {
                None
            }
        };
        if let Some(pw) = parseF64Opt("controlDict/purgeWrite") {
            self.physicsSetup.purgeWrite = pw.max(0.0) as usize;
        }
        if let Some(adj) = parseBoolOpt("controlDict/adjustTimeStep") {
            self.physicsSetup.controlDict.adjustTimeStep = adj;
        }
        if let Some(mc) = parseF64Opt("controlDict/maxCo") {
            self.physicsSetup.controlDict.maxCo = mc;
        }
        if let Some(md) = parseF64Opt("controlDict/maxDeltaT") {
            self.physicsSetup.controlDict.maxDeltaT = md;
        }
        if let Some(dm) = sysMap.get("decomposeParDict/method") {
            self.physicsSetup.decomposeMethod = match dm.trim() {
                "simple" => freeFOAMProtocol::DecomposeMethod::Simple,
                "hierarchical" => freeFOAMProtocol::DecomposeMethod::Hierarchical,
                _ => freeFOAMProtocol::DecomposeMethod::Scotch,
            };
            self.meshSetup.decompMethod = self.physicsSetup.decomposeMethod;
        }
        if let Some(nVec) = parseVec3Opt("decomposeParDict/simpleCoeffs/n")
            .or_else(|| parseVec3Opt("decomposeParDict/hierarchicalCoeffs/n"))
        {
            self.physicsSetup.decomposeDivisions = Some([
                nVec[0].max(1.0) as u32,
                nVec[1].max(1.0) as u32,
                nVec[2].max(1.0) as u32,
            ]);
        }
        if let Some(v) = sysMap.get("fvSchemes/ddtSchemes/default") {
            self.physicsSetup.fvSchemes.ddtDefault = (*v).to_string();
        }
        if let Some(v) = sysMap.get("fvSchemes/gradSchemes/default") {
            self.physicsSetup.fvSchemes.gradDefault = (*v).to_string();
        }
        if let Some(v) = sysMap.get("fvSchemes/laplacianSchemes/default") {
            self.physicsSetup.fvSchemes.laplacianDefault = (*v).to_string();
        }
        if let Some(v) = sysMap.get("fvSchemes/interpolationSchemes/default") {
            self.physicsSetup.fvSchemes.interpolationDefault = (*v).to_string();
        }
        if let Some(v) = sysMap.get("fvSchemes/snGradSchemes/default") {
            self.physicsSetup.fvSchemes.snGradDefault = (*v).to_string();
        }
        if let Some(v) = sysMap.get("fvSchemes/wallDist/method") {
            self.physicsSetup.wallDistMethod = (*v).to_string();
        }
        if !self.caseDirtyMask.fvSchemes {
            for (k, v) in &sysMap {
                if let Some(divKey) = k.strip_prefix("fvSchemes/divSchemes/") {
                    if divKey == "default" {
                        self.physicsSetup.fvSchemes.divDefault = v.trim().to_string();
                    } else {
                        self.physicsSetup
                            .fvSchemes
                            .divSchemes
                            .insert(divKey.to_string(), v.trim().to_string());
                    }
                }
            }
        }
        if !self.caseDirtyMask.fvSolution {
            for (k, v) in &sysMap {
                if let Some(rest) = k.strip_prefix("fvSolution/solvers/")
                    && let Some((fld, prop)) = rest.split_once('/')
                {
                    let cleanFld = fld.trim_matches('"');
                    let entry = self
                        .physicsSetup
                        .fvSolution
                        .solvers
                        .entry(cleanFld.to_string())
                        .or_insert_with(freeFOAMProtocol::LinearSolverConfig::defaultTransport);
                    let tv = v.trim();
                    match prop {
                        "solver" => entry.solver = tv.to_string(),
                        "preconditioner" => entry.preconditioner = tv.to_string(),
                        "smoother" => entry.smoother = tv.to_string(),
                        "tolerance" => {
                            if let Ok(x) = tv.parse::<f64>()
                                && x.is_finite()
                            {
                                entry.tolerance = x;
                            }
                        }
                        "relTol" => {
                            if let Ok(x) = tv.parse::<f64>()
                                && x.is_finite()
                            {
                                entry.relTol = x;
                            }
                        }
                        _ => {}
                    }
                } else if let Some(fld) = k.strip_prefix("fvSolution/relaxationFactors/fields/") {
                    if let Ok(x) = v.trim().parse::<f64>()
                        && x.is_finite()
                    {
                        self.physicsSetup
                            .relaxationFields
                            .insert(fld.trim_matches('"').to_string(), x);
                    }
                } else if let Some(eqName) = k.strip_prefix("fvSolution/relaxationFactors/equations/") {
                    if let Ok(x) = v.trim().parse::<f64>()
                        && x.is_finite()
                    {
                        self.physicsSetup
                            .relaxationEquations
                            .insert(eqName.trim_matches('"').to_string(), x);
                    }
                } else if let Some(fld) = k
                    .strip_prefix("fvSolution/SIMPLE/residualControl/")
                    .or_else(|| k.strip_prefix("fvSolution/PIMPLE/residualControl/"))
                {
                    if let Ok(x) = v.trim().parse::<f64>()
                        && x.is_finite()
                    {
                        self.physicsSetup
                            .residualTargets
                            .insert(fld.trim_matches('"').to_string(), x);
                    }
                }
            }
        }
        for (k, v) in &snap.systemEntries {
            if let Some(term) = k.strip_prefix("fvSchemes/divSchemes/") {
                if term != "default" && !v.is_empty() {
                    self.physicsSetup.fvSchemes.divSchemes.insert(term.to_string(), v.clone());
                }
            } else if let Some(rf) = k.strip_prefix("fvSolution/relaxationFactors/fields/") {
                if let Ok(val) = v.trim().parse::<f64>() {
                    self.physicsSetup.relaxationFields.insert(rf.to_string(), val);
                }
            } else if let Some(re) = k.strip_prefix("fvSolution/relaxationFactors/equations/") {
                if let Ok(val) = v.trim().parse::<f64>() {
                    self.physicsSetup.relaxationEquations.insert(re.to_string(), val);
                }
            } else if let Some(rc) = k
                .strip_prefix("fvSolution/SIMPLE/residualControl/")
                .or_else(|| k.strip_prefix("fvSolution/PIMPLE/residualControl/"))
            {
                if let Ok(val) = v.trim().parse::<f64>() {
                    self.physicsSetup.residualTargets.insert(rc.to_string(), val);
                }
            }
        }
        if let Some(nno) = parseF64Opt("fvSolution/SIMPLE/nNonOrthogonalCorrectors")
            .or_else(|| parseF64Opt("fvSolution/PIMPLE/nNonOrthogonalCorrectors"))
            .or_else(|| parseF64Opt("fvSolution/PISO/nNonOrthogonalCorrectors"))
        {
            self.physicsSetup.nNonOrthoCorrectors = nno.max(0.0) as usize;
        }
        if let Some(cons) = parseBoolOpt("fvSolution/SIMPLE/consistent") {
            self.physicsSetup.fvSolution.consistent = cons;
        }
        if let Some(no) = parseF64Opt("fvSolution/PIMPLE/nOuterCorrectors") {
            self.physicsSetup.fvSolution.nOuterCorrectors = no.max(1.0) as u32;
        }
        if let Some(nc) = parseF64Opt("fvSolution/PIMPLE/nCorrectors")
            .or_else(|| parseF64Opt("fvSolution/PISO/nCorrectors"))
        {
            self.physicsSetup.fvSolution.nCorrectors = nc.max(1.0) as u32;
        }
        if let Some(v) = parseF64Opt("meshDict/maxCellSize") {
            self.meshSetup.cfMaxCellSizeM = v;
            self.meshSetup.cfConfigured = true;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryCellSize") {
            self.meshSetup.cfBoundaryCellSizeM = v;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryCellSizeRefinementThickness") {
            self.meshSetup.cfBoundaryRefinementThicknessM = v;
        }
        if let Some(v) = parseF64Opt("meshDict/minCellSize") {
            self.meshSetup.cfMinCellSizeM = v;
        }
        if let Some(b) = parseBoolOpt("meshDict/keepCellsIntersectingBoundary") {
            self.meshSetup.cfKeepCellsIntersectingBoundary = b;
        }
        if let Some(b) = parseBoolOpt("meshDict/checkForGluedMesh") {
            self.meshSetup.cfCheckForGluedMesh = b;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryLayers/nLayers") {
            self.meshSetup.cfNLayers = v.max(0.0) as u32;
            self.meshSetup.cfDoLayers = v > 0.0;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryLayers/thicknessRatio") {
            self.meshSetup.cfThicknessRatio = v;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryLayers/maxFirstLayerThickness") {
            self.meshSetup.cfFirstLayerThicknessM = v;
        }
        if let Some(b) = parseBoolOpt("meshDict/boundaryLayers/allowDiscontinuity") {
            self.meshSetup.cfAllowDiscontinuity = b;
        }
        if let Some(b) = parseBoolOpt("meshDict/boundaryLayers/optimiseLayer") {
            self.meshSetup.cfOptimiseLayer = b;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryLayers/optimisationParameters/nSmoothNormals") {
            self.meshSetup.cfOptSmoothNormals = v.max(1.0) as u32;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryLayers/optimisationParameters/maxNumIterations") {
            self.meshSetup.cfOptMaxIterations = v.max(1.0) as u32;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryLayers/optimisationParameters/featureSizeFactor") {
            self.meshSetup.cfOptFeatureSizeFactor = v;
        }
        if let Some(b) = parseBoolOpt("meshDict/boundaryLayers/optimisationParameters/reCalculateNormals") {
            self.meshSetup.cfOptRecalcNormals = b;
        }
        if let Some(v) = parseF64Opt("meshDict/boundaryLayers/optimisationParameters/relThicknessTol") {
            self.meshSetup.cfOptRelThicknessTol = v;
        }
        if let (Some(bmin), Some(bmax), Some(cvec)) = (
            parseVec3Opt("blockMeshDict/bboxMin"),
            parseVec3Opt("blockMeshDict/bboxMax"),
            parseVec3Opt("blockMeshDict/cells"),
        ) {
            let cells = [cvec[0].max(1.0) as u32, cvec[1].max(1.0) as u32, cvec[2].max(1.0) as u32];
            let total = cells[0] as u64 * cells[1] as u64 * cells[2] as u64;
            self.engineBlockMeshSummary = Some((bmin, bmax, cells, total));
        }
        if !dirtyMesh {
            if let Some(b) = parseBoolOpt("meshDict/checkForGluedMesh") {
                self.meshSetup.cfCheckForGluedMesh = b;
            }
            if let Some(v) = sysMap.get("meshDict/renameBoundary/defaultName") {
                self.meshSetup.cfDefaultBoundaryName = v.trim().trim_matches('"').to_string();
                self.meshSetup.cfRenameBoundary = true;
            }
            if let Some(v) = sysMap.get("meshDict/renameBoundary/defaultType") {
                self.meshSetup.cfDefaultBoundaryType = v.trim().trim_matches('"').to_string();
            }
            if let Some(v) = sysMap.get("meshDict/workflowControls/stopAfter") {
                self.meshSetup.cfStopAfter = match v.trim() {
                    "templateGeneration" => freeFOAMProtocol::rpc::CfStopAfterStage::TemplateGeneration,
                    "surfaceTopology" => freeFOAMProtocol::rpc::CfStopAfterStage::SurfaceTopology,
                    "surfaceProjection" => freeFOAMProtocol::rpc::CfStopAfterStage::SurfaceProjection,
                    "patchAssignment" => freeFOAMProtocol::rpc::CfStopAfterStage::PatchAssignment,
                    "edgeExtraction" => freeFOAMProtocol::rpc::CfStopAfterStage::EdgeExtraction,
                    "boundaryLayerGeneration" => freeFOAMProtocol::rpc::CfStopAfterStage::BoundaryLayerGeneration,
                    "meshOptimisation" => freeFOAMProtocol::rpc::CfStopAfterStage::MeshOptimisation,
                    _ => freeFOAMProtocol::rpc::CfStopAfterStage::None,
                };
            }
            for (k, v) in &sysMap {
                if let Some(rest) = k.strip_prefix("meshDict/localRefinement/")
                    && let Some((pname, prop)) = rest.split_once('/')
                {
                    let cleanName = pname.trim_matches('"');
                    let pr = if let Some(existing) = self
                        .meshSetup
                        .patchRefinements
                        .iter_mut()
                        .find(|p| p.patchName == cleanName)
                    {
                        existing
                    } else {
                        self.meshSetup
                            .patchRefinements
                            .push(freeFOAMProtocol::rpc::PatchRefinementConfig {
                                patchName: cleanName.to_string(),
                                minLevel: 0,
                                maxLevel: 0,
                                cfCellSizeM: 0.0,
                                layersEnabled: false,
                                nLayers: 0,
                                surfaceRole: Default::default(),
                                amiNeighbourPatch: String::new(),
                                cfRefinementThicknessM: 0.0,
                                cfLayerRatioOverride: 0.0,
                                cfFirstLayerOverrideM: 0.0,
                                cfPatchCellRetention: Default::default(),
                            });
                        self.meshSetup.patchRefinements.last_mut().unwrap()
                    };
                    if let Ok(x) = v.trim().parse::<f64>()
                        && x.is_finite()
                    {
                        match prop {
                            "additionalRefinementLevels" => pr.maxLevel = x.max(0.0) as u32,
                            "cellSize" => pr.cfCellSizeM = x.max(0.0),
                            "refinementThickness" => pr.cfRefinementThicknessM = x.max(0.0),
                            _ => {}
                        }
                    }
                } else if let Some(rest) = k.strip_prefix("meshDict/boundaryLayers/patchBoundaryLayers/")
                    && let Some((pname, prop)) = rest.split_once('/')
                {
                    let cleanName = pname.trim_matches('"');
                    let pr = if let Some(existing) = self
                        .meshSetup
                        .patchRefinements
                        .iter_mut()
                        .find(|p| p.patchName == cleanName)
                    {
                        existing
                    } else {
                        self.meshSetup
                            .patchRefinements
                            .push(freeFOAMProtocol::rpc::PatchRefinementConfig {
                                patchName: cleanName.to_string(),
                                minLevel: 0,
                                maxLevel: 0,
                                cfCellSizeM: 0.0,
                                layersEnabled: true,
                                nLayers: 0,
                                surfaceRole: Default::default(),
                                amiNeighbourPatch: String::new(),
                                cfRefinementThicknessM: 0.0,
                                cfLayerRatioOverride: 0.0,
                                cfFirstLayerOverrideM: 0.0,
                                cfPatchCellRetention: Default::default(),
                            });
                        self.meshSetup.patchRefinements.last_mut().unwrap()
                    };
                    if let Ok(x) = v.trim().parse::<f64>()
                        && x.is_finite()
                    {
                        match prop {
                            "nLayers" => {
                                pr.nLayers = x.max(0.0) as u32;
                                pr.layersEnabled = pr.nLayers > 0;
                            }
                            "thicknessRatio" => pr.cfLayerRatioOverride = x.max(0.0),
                            "maxFirstLayerThickness" => pr.cfFirstLayerOverrideM = x.max(0.0),
                            _ => {}
                        }
                    }
                }
            }
            if let Some(b) = parseBoolOpt("snappyHexMeshDict/castellatedMesh") {
                self.meshSetup.doCastellated = b;
            }
            if let Some(b) = parseBoolOpt("snappyHexMeshDict/snap") {
                self.meshSetup.doSnap = b;
            }
            if let Some(b) = parseBoolOpt("snappyHexMeshDict/addLayers") {
                self.meshSetup.doLayers = b;
            }
            if let Some(loc) = parseVec3Opt("snappyHexMeshDict/castellatedMeshControls/locationInMesh") {
                self.meshSetup.locationInMesh = loc;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/castellatedMeshControls/maxLocalCells") {
                self.meshSetup.maxLocalCells = v.max(1000.0) as usize;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/castellatedMeshControls/maxGlobalCells") {
                self.meshSetup.maxGlobalCells = v.max(1000.0) as usize;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/castellatedMeshControls/minRefinementCells") {
                self.meshSetup.minRefinementCells = v.max(0.0) as usize;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/castellatedMeshControls/nCellsBetweenLevels") {
                self.meshSetup.nCellsBetweenLevels = v.max(1.0) as u32;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/castellatedMeshControls/resolveFeatureAngle") {
                self.meshSetup.resolveFeatureAngleDeg = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/snapControls/nSmoothPatch") {
                self.meshSetup.nSmoothPatch = v.max(0.0) as u32;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/snapControls/tolerance") {
                self.meshSetup.snapTolerance = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/snapControls/nSolveIter") {
                self.meshSetup.nSolveIter = v.max(0.0) as u32;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/snapControls/nRelaxIter") {
                self.meshSetup.nRelaxIter = v.max(0.0) as u32;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/snapControls/nFeatureSnapIter") {
                self.meshSetup.nFeatureSnapIter = v.max(0.0) as u32;
            }
            if let Some(b) = parseBoolOpt("snappyHexMeshDict/snapControls/implicitFeatureSnap") {
                self.meshSetup.implicitFeatureSnap = b;
            }
            if let Some(b) = parseBoolOpt("snappyHexMeshDict/snapControls/explicitFeatureSnap") {
                self.meshSetup.explicitFeatureSnap = b;
            }
            if let Some(b) = parseBoolOpt("snappyHexMeshDict/addLayersControls/relativeSizes") {
                self.meshSetup.relativeSizes = b;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/addLayersControls/expansionRatio") {
                self.meshSetup.expansionRatio = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/addLayersControls/finalLayerThickness") {
                self.meshSetup.finalLayerThickness = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/addLayersControls/minThickness") {
                self.meshSetup.minThickness = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/addLayersControls/featureAngle") {
                self.meshSetup.layerFeatureAngleDeg = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/meshQualityControls/maxNonOrtho") {
                self.meshSetup.maxNonOrtho = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/meshQualityControls/maxBoundarySkewness") {
                self.meshSetup.maxBoundarySkewness = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/meshQualityControls/maxInternalSkewness") {
                self.meshSetup.maxInternalSkewness = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/meshQualityControls/maxConcave") {
                self.meshSetup.maxConcave = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/meshQualityControls/minVol") {
                self.meshSetup.minVol = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/meshQualityControls/minDeterminant") {
                self.meshSetup.minDeterminant = v;
            }
            if let Some(v) = parseF64Opt("snappyHexMeshDict/meshQualityControls/minFaceWeight") {
                self.meshSetup.minFaceWeight = v;
            }
        }
        if snap.dictsHash != 0 {
            self.lastAppliedDictsHash = snap.dictsHash;
            self.lastEngineDictsHash = snap.dictsHash;
            self.caseIntegrity.dictsHash = snap.dictsHash;
        }
        self.lastServerPolyMeshHash = snap.polyMeshHash;
        if snap.polyMeshHash != 0 {
            self.lastLoadedPolyMeshHash = Some(snap.polyMeshHash);
        } else if !snap.hasPolymesh {
            self.lastLoadedPolyMeshHash = None;
            self.loadedGpuPolyMeshHash = None;
            self.meshDiskOutdated = false;
        }
        self.caseStlFiles = snap.stlFiles.clone();
        if !dirtyInit {
            for f in &snap.fields {
                if f.isNonUniform {
                    self.physicsSetup.initialFields.insert(
                        f.name.clone(),
                        BcParamValue::Text(format!("nonuniform ({})", f.nonUniformCount)),
                    );
                } else if !f.internalFieldRaw.is_empty() {
                    let raw = f.internalFieldRaw.trim();
                    let cleaned = raw.strip_prefix("uniform").unwrap_or(raw).trim();
                    if let Ok(v) = cleaned.parse::<f64>() {
                        self.physicsSetup
                            .initialFields
                            .insert(f.name.clone(), BcParamValue::Scalar(v));
                    } else if cleaned.starts_with('(') && cleaned.ends_with(')') {
                        let nums: Vec<f64> = cleaned[1..cleaned.len() - 1]
                            .split_whitespace()
                            .filter_map(|t| t.parse::<f64>().ok())
                            .collect();
                        if nums.len() >= 3 {
                            self.physicsSetup.initialFields.insert(
                                f.name.clone(),
                                BcParamValue::Vector3([nums[0], nums[1], nums[2]]),
                            );
                        } else {
                            self.physicsSetup
                                .initialFields
                                .insert(f.name.clone(), BcParamValue::Text(raw.to_string()));
                        }
                    } else {
                        self.physicsSetup
                            .initialFields
                            .insert(f.name.clone(), BcParamValue::Text(raw.to_string()));
                    }
                }
            }
        }
        if !self.materialPopup.dictDirty {
            if let Some(bm) = self.schema.material(&self.physicsSetup.materialId) {
                freeFOAMProtocol::populateMaterialConfigFromSchema(
                    &mut self.materialThermo,
                    bm,
                    self.physicsSetup.operatingTempK,
                    self.physicsSetup.operatingPressurePa,
                    &self.physicsSetup.solverId,
                );
            }
            if let Some(cachedMat) = freeFOAMProtocol::loadMaterialDiskCache(Path::new(caseDir)) {
                self.materialThermo = cachedMat;
            }
            let constMap: std::collections::BTreeMap<String, String> =
                snap.constantEntries.iter().cloned().collect();
            freeFOAMProtocol::hydrateMaterialFromConstantEntries(
                &mut self.materialThermo,
                &constMap,
                &self.physicsSetup.solverId,
            );
            self.materialPopup.dictDirty = false;
            self.materialPopup.dictDraft.clear();
        }
        if snap.hasPolymesh {
            let caseName = Path::new(caseDir)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("polyMesh")
                .to_string();
            let mut patches = Vec::with_capacity(snap.patches.len());
            let pField = self
                .schema
                .solver(&self.physicsSetup.solverId)
                .map(|s| s.pressureField.as_str())
                .unwrap_or("p");
            let prevPatchesByName: std::collections::HashMap<String, MeshPatchRecord> = self
                .meshObject
                .as_ref()
                .map(|m| m.patches.iter().map(|p| (p.name.clone(), p.clone())).collect())
                .unwrap_or_default();
            let bcDiskCache = freeFOAMProtocol::loadBcDiskCache(Path::new(caseDir));
            for (idx, mp) in snap.patches.iter().enumerate() {
                let prev = prevPatchesByName.get(&mp.name);
                let mut fieldBcs = std::collections::BTreeMap::new();
                if dirtyInit && let Some(pp) = prev {
                    fieldBcs = pp.fieldBcs.clone();
                } else {
                    for f in &snap.fields {
                        if let Some(pbc) = f.patchBcs.iter().find(|b| b.patchName == mp.name) {
                            let mut params = std::collections::BTreeMap::new();
                            for (k, v) in &pbc.params {
                                params.insert(k.clone(), freeFOAMProtocol::parseOpenFoamParamValue(v));
                            }
                            if pbc.isNonUniform && !params.contains_key("value") {
                                params.insert(
                                    "value".into(),
                                    BcParamValue::Text(format!("nonuniform ({})", pbc.nonUniformCount)),
                                );
                            }
                            fieldBcs.insert(
                                f.name.clone(),
                                FieldBcConfig {
                                    bcType: pbc.bcType.clone(),
                                    params,
                                },
                            );
                        }
                    }
                    if let Some((_, cachedBcs)) = bcDiskCache.get(&mp.name) {
                        for (fid, cfg) in cachedBcs {
                            fieldBcs.entry(fid.clone()).or_insert_with(|| cfg.clone());
                        }
                    }
                }
                let inferredRole = freeFOAMProtocol::inferRoleFromDiskBcs(&mp.patchType, &fieldBcs, pField);
                let roleId = if dirtyInit && let Some(pp) = prev {
                    pp.roleId.clone()
                } else if !fieldBcs.is_empty() {
                    inferredRole
                } else if let Some((cachedRole, _)) = bcDiskCache.get(&mp.name)
                    && !cachedRole.is_empty()
                {
                    cachedRole.clone()
                } else {
                    inferredRole
                };
                let col = prev
                    .map(|pp| pp.color)
                    .or_else(|| {
                        self.namedGroups
                            .iter()
                            .find(|g| g.name.eq_ignore_ascii_case(&mp.name))
                            .map(|g| g.color)
                    })
                    .unwrap_or([0, 0, 0, 255]);
                patches.push(MeshPatchRecord {
                    id: prev.map(|pp| pp.id).unwrap_or((idx + 1) as u32),
                    faceId: prev.and_then(|pp| pp.faceId),
                    name: mp.name.clone(),
                    patchType: mp.patchType.clone(),
                    roleId,
                    nMeshFaces: mp.nFaces,
                    areaM2: prev.and_then(|pp| pp.areaM2),
                    color: col,
                    visible: prev.map(|pp| pp.visible).unwrap_or(true),
                    suppressed: prev.map(|pp| pp.suppressed).unwrap_or(false),
                    fieldBcs,
                });
            }
            let mut colorSlots: Vec<(bool, [u8; 4])> = patches
                .iter()
                .map(|p| {
                    let isDefWall = p.name.eq_ignore_ascii_case("wall")
                        || p.name.eq_ignore_ascii_case("defaultFaces");
                    (isDefWall, p.color)
                })
                .collect();
            freeFOAMProtocol::deduplicatePatchColors(&mut colorSlots);
            for (p, (_, col)) in patches.iter_mut().zip(colorSlots.into_iter()) {
                p.color = col;
            }
            let skinAlready = self.meshObject.as_ref().is_some_and(|m| m.skinLoaded);
            let prevKind = self.meshObject.as_ref().map(|m| m.loadedKind).unwrap_or(LoadedMeshKind::None);
            let loadedKind = if prevKind != LoadedMeshKind::None {
                prevKind
            } else {
                self.detectLoadedMeshKind(snap.nCells)
            };
            let prevSummary = self.meshObject.as_ref().and_then(|m| m.checkSummary.clone());
            let prevOk = self.meshObject.as_ref().and_then(|m| m.checkOk);
            self.meshObject = Some(MeshObjectState {
                name: caseName,
                nPoints: snap.nPoints,
                nFaces: snap.nFaces,
                nInternalFaces: snap.nInternalFaces,
                nCells: snap.nCells,
                hasPolymesh: true,
                decomposed: snap.decomposed,
                processorCount: snap.processorCount as usize,
                patches,
                visible: skinAlready,
                skinLoaded: skinAlready,
                loadedKind,
                checkSummary: prevSummary,
                checkOk: prevOk,
            });
            let diskOutdated = snap.polyMeshHash != 0
                && self
                    .loadedGpuPolyMeshHash
                    .is_some_and(|loadedH| loadedH != snap.polyMeshHash);
            if diskOutdated && !self.meshDiskOutdated {
                self.pushConsoleLine(
                    "Command: constant/polyMesh updated on disk — click 'Outdated · Reload' on Mesh node to load.".into(),
                );
            }
            self.meshDiskOutdated = diskOutdated;
        } else if self.meshObject.is_some() || self.engineMeshLoaded || !self.skinPatches.is_empty() {
            self.clearLoadedMeshState();
        }
        self.syncSolverCfgFromPhysics();
        self.refreshValidationAndBadges();
        self.pushConsoleLine(format!(
            "Command: [CaseSnapshot] Loaded {} ({} cells, {} patches, {} fields).",
            snap.solverId,
            snap.nCells,
            snap.patches.len(),
            snap.fields.len()
        ));
    }

    pub(super) fn dispatchStlPolyOp(&mut self, opCode: CadOpCodeSpec, label: &str) {
        let mut params = CadOpParamsSpec::default();
        let hasActiveStl = self
            .cadTool
            .massReport
            .as_ref()
            .is_some_and(|r| r.stlTriCount > 0);
        if !hasActiveStl
            && let Some(ref p) = self.sourceCadPath
            && p.to_ascii_lowercase().ends_with(".stl")
        {
            params.path = p.clone();
        }
        if opCode == CadOpCodeSpec::StlDecimate {
            params.targetRatio = 0.5;
        } else if opCode == CadOpCodeSpec::StlSmooth {
            params.iterations = 2;
        }
        self.cadBusy = Some((format!("{label}..."), Instant::now()));
        self.net.send(NetCmd::CadOperation {
            opCode,
            params,
            cacheDir: self.activeCacheDir(),
        });
    }
}
