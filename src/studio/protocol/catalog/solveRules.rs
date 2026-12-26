pub fn autoFactorizeDecomp(nProcs: usize) -> [usize; 3] {
    let n = nProcs.max(1);
    let mut best = [n, 1, 1];
    let mut bestScore = usize::MAX;
    let cbrt = (n as f64).cbrt().ceil() as usize;
    for z in 1..=cbrt {
        if n % z != 0 {
            continue;
        }
        let rem = n / z;
        let sq = (rem as f64).sqrt().ceil() as usize;
        for y in z..=sq {
            if rem % y != 0 {
                continue;
            }
            let x = rem / y;
            let score = x + y + z;
            if score < bestScore {
                bestScore = score;
                best = [x, y, z];
            }
        }
    }
    best
}
use crate::catalog::physicsCatalog::PhysicsSchemaRegistry;
use crate::assetsCatalogGenerated::ff::assets as fb;
use crate::{
    DecomposeMethod, LinearSolverConfig, OpenFoamCapabilities, PhysicsSetupState,
};
use std::sync::OnceLock;

const DEFAULT_SOLVE_RULES_FFB: &[u8] = include_bytes!("../../../../assets/physics/solveRules.ffb");

#[derive(Debug, Clone)]
struct NonOrthoTuple {
    snGrad: String,
    laplacian: String,
    nonOrtho: usize,
}

#[derive(Debug, Clone)]
struct SolveRulesFile {
    symmetricFields: Vec<String>,
    symSolvers: Vec<String>,
    asymSolvers: Vec<String>,
    symPreconditioners: Vec<String>,
    asymPreconditioners: Vec<String>,
    symSmoothers: Vec<String>,
    asymSmoothers: Vec<String>,
    steadyDdtSchemes: Vec<String>,
    transientDdtSchemes: Vec<String>,
    nonOrthoCoupling: Vec<NonOrthoTuple>,
}

fn readStrings(vec: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>) -> Vec<String> {
    vec.map(|v| v.iter().map(str::to_string).collect()).unwrap_or_default()
}

fn baselineRules() -> &'static SolveRulesFile {
    static RULES: OnceLock<SolveRulesFile> = OnceLock::new();
    RULES.get_or_init(|| {
        let root = flatbuffers::root::<fb::AssetsCatalogRoot>(DEFAULT_SOLVE_RULES_FFB)
            .expect("valid solveRules.ffb");
        let r = root.solveRules().expect("solveRules bundle present");
        SolveRulesFile {
            symmetricFields: readStrings(r.symmetricFields()),
            symSolvers: readStrings(r.symSolvers()),
            asymSolvers: readStrings(r.asymSolvers()),
            symPreconditioners: readStrings(r.symPreconditioners()),
            asymPreconditioners: readStrings(r.asymPreconditioners()),
            symSmoothers: readStrings(r.symSmoothers()),
            asymSmoothers: readStrings(r.asymSmoothers()),
            steadyDdtSchemes: readStrings(r.steadyDdtSchemes()),
            transientDdtSchemes: readStrings(r.transientDdtSchemes()),
            nonOrthoCoupling: r
                .nonOrthoCoupling()
                .map(|v| {
                    v.iter()
                        .map(|t| NonOrthoTuple {
                            snGrad: t.snGrad().unwrap_or_default().to_string(),
                            laplacian: t.laplacian().unwrap_or_default().to_string(),
                            nonOrtho: t.nonOrtho() as usize,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        }
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstraintOrigin {
    ApplicationChanged,
    DdtChanged,
    SnGradChanged,
    LaplacianChanged,
    NonOrthoChanged,
    LinearSolverChanged(String),
    TransportSolverChanged(String),
    PreconditionerChanged(String),
    SmootherChanged(String),
    SimpleConsistentChanged,
    AdaptiveStepChanged,
    NProcsChanged,
    DecomposeMethodChanged,
    DecomposeDivisionsChanged,
}

pub struct SolverConstraintEngine;

impl SolverConstraintEngine {
    pub fn isFieldSymmetric(fieldId: &str, solverId: &str) -> bool {
        let rules = baselineRules();
        if rules.symmetricFields.iter().any(|f| f == fieldId) {
            return true;
        }
        fieldId == "T" && solverId == "laplacianFoam"
    }

    pub fn isDdtAllowed(isTransient: bool, ddt: &str) -> bool {
        let rules = baselineRules();
        if isTransient {
            rules.transientDdtSchemes.iter().any(|x| x == ddt)
                || !rules.steadyDdtSchemes.iter().any(|x| x == ddt)
        } else {
            rules.steadyDdtSchemes.iter().any(|x| x == ddt)
        }
    }

    pub fn isLinearSolverAllowed(
        fieldId: &str,
        solverId: &str,
        linSolver: &str,
        caps: Option<&OpenFoamCapabilities>,
    ) -> bool {
        let sym = Self::isFieldSymmetric(fieldId, solverId);
        if let Some(c) = caps.filter(|c| !c.isEmpty()) {
            let list = if sym { &c.symSolvers } else { &c.asymSolvers };
            if !list.is_empty() {
                return list.iter().any(|s| s == linSolver);
            }
        }
        let rules = baselineRules();
        let list = if sym {
            &rules.symSolvers
        } else {
            &rules.asymSolvers
        };
        list.iter().any(|s| s == linSolver)
    }

    pub fn isPreconditionerAllowed(
        fieldId: &str,
        solverId: &str,
        precond: &str,
        caps: Option<&OpenFoamCapabilities>,
    ) -> bool {
        let sym = Self::isFieldSymmetric(fieldId, solverId);
        if let Some(c) = caps.filter(|c| !c.isEmpty()) {
            let list = if sym {
                &c.symPreconditioners
            } else {
                &c.asymPreconditioners
            };
            if !list.is_empty() {
                return list.iter().any(|s| s == precond);
            }
        }
        let rules = baselineRules();
        let list = if sym {
            &rules.symPreconditioners
        } else {
            &rules.asymPreconditioners
        };
        list.iter().any(|s| s == precond)
    }

    pub fn isSmootherAllowed(
        fieldId: &str,
        solverId: &str,
        smoother: &str,
        caps: Option<&OpenFoamCapabilities>,
    ) -> bool {
        let sym = Self::isFieldSymmetric(fieldId, solverId);
        if let Some(c) = caps.filter(|c| !c.isEmpty()) {
            let list = if sym {
                &c.symSmoothers
            } else {
                &c.asymSmoothers
            };
            if !list.is_empty() {
                return list.iter().any(|s| s == smoother);
            }
        }
        let rules = baselineRules();
        let list = if sym {
            &rules.symSmoothers
        } else {
            &rules.asymSmoothers
        };
        list.iter().any(|s| s == smoother)
    }

    fn repairLinearSolverEntry(
        fieldId: &str,
        solverId: &str,
        entry: &mut LinearSolverConfig,
        caps: Option<&OpenFoamCapabilities>,
    ) {
        let sym = Self::isFieldSymmetric(fieldId, solverId);
        if !Self::isLinearSolverAllowed(fieldId, solverId, &entry.solver, caps) {
            entry.solver = if sym {
                "GAMG".into()
            } else {
                "PBiCGStab".into()
            };
        }
        match entry.solver.as_str() {
            "PCG" | "FPCG" => {
                if !Self::isPreconditionerAllowed(fieldId, solverId, &entry.preconditioner, caps)
                    || entry.preconditioner == "DILU"
                {
                    entry.preconditioner = "DIC".into();
                }
            }
            "PBiCGStab" | "PBiCG" => {
                if !Self::isPreconditionerAllowed(fieldId, solverId, &entry.preconditioner, caps)
                    || matches!(entry.preconditioner.as_str(), "DIC" | "FDIC")
                {
                    entry.preconditioner = "DILU".into();
                }
            }
            "GAMG" => {
                if !Self::isSmootherAllowed(fieldId, solverId, &entry.smoother, caps) {
                    entry.smoother = if sym {
                        "DICGaussSeidel".into()
                    } else {
                        "symGaussSeidel".into()
                    };
                }
            }
            "smoothSolver" => {
                if !Self::isSmootherAllowed(fieldId, solverId, &entry.smoother, caps) {
                    entry.smoother = "symGaussSeidel".into();
                }
            }
            _ => {}
        }
    }


    pub fn propagate(
        setup: &mut PhysicsSetupState,
        schema: &PhysicsSchemaRegistry,
        caps: Option<&OpenFoamCapabilities>,
        origin: ConstraintOrigin,
    ) {
        let rules = baselineRules();
        let solverSchema = schema.solver(&setup.solverId);
        let isTransient = solverSchema.is_some_and(|s| s.timeMode == "transient");
        let pKey = solverSchema
            .map(|s| s.pressureField.as_str())
            .unwrap_or("p")
            .to_string();

        match origin {
            ConstraintOrigin::ApplicationChanged => {
                setup.syncForTimeMode(isTransient);
                if solverSchema.is_some_and(|s| s.requiresVof) && setup.materialId == "air" {
                    setup.materialId = "water".into();
                }
                let solverId = setup.solverId.clone();
                for (fid, cfg) in setup.fvSolution.solvers.iter_mut() {
                    Self::repairLinearSolverEntry(fid, &solverId, cfg, caps);
                }
            }
            ConstraintOrigin::DdtChanged => {
                if !Self::isDdtAllowed(isTransient, &setup.fvSchemes.ddtDefault) {
                    setup.fvSchemes.ddtDefault = if isTransient {
                        "Euler".into()
                    } else {
                        "steadyState".into()
                    };
                }
            }
            ConstraintOrigin::SnGradChanged => {
                if let Some(pair) = rules
                    .nonOrthoCoupling
                    .iter()
                    .find(|t| t.snGrad == setup.fvSchemes.snGradDefault)
                {
                    setup.fvSchemes.laplacianDefault = pair.laplacian.clone();
                    setup.nNonOrthoCorrectors = pair.nonOrtho;
                }
            }
            ConstraintOrigin::LaplacianChanged => {
                if let Some(pair) = rules
                    .nonOrthoCoupling
                    .iter()
                    .find(|t| t.laplacian == setup.fvSchemes.laplacianDefault)
                {
                    setup.fvSchemes.snGradDefault = pair.snGrad.clone();
                    setup.nNonOrthoCorrectors = pair.nonOrtho;
                }
            }
            ConstraintOrigin::NonOrthoChanged => {
                let targetSnGrad = match setup.nNonOrthoCorrectors {
                    0 => "corrected",
                    1 => "limited 0.5",
                    _ => "limited 0.333",
                };
                if let Some(pair) = rules
                    .nonOrthoCoupling
                    .iter()
                    .find(|t| t.snGrad == targetSnGrad)
                {
                    setup.fvSchemes.snGradDefault = pair.snGrad.clone();
                    setup.fvSchemes.laplacianDefault = pair.laplacian.clone();
                }
            }
            ConstraintOrigin::LinearSolverChanged(fid) => {
                let solverId = setup.solverId.clone();
                let entry = setup
                    .fvSolution
                    .solvers
                    .entry(fid.clone())
                    .or_insert_with(|| {
                        if fid == "Phi" {
                            LinearSolverConfig::defaultPhi()
                        } else if Self::isFieldSymmetric(&fid, &solverId) {
                            LinearSolverConfig::defaultPressure()
                        } else {
                            LinearSolverConfig::defaultTransport()
                        }
                    });
                Self::repairLinearSolverEntry(&fid, &solverId, entry, caps);
            }
            ConstraintOrigin::TransportSolverChanged(newSolver) => {
                let solverId = setup.solverId.clone();
                let activeFields = schema.resolveActiveFields(&setup.solverId, &setup.turbulenceId);
                let mut asymFields: Vec<String> = activeFields
                    .iter()
                    .map(|f| f.id.clone())
                    .filter(|id| {
                        !matches!(id.as_str(), "nut" | "alphat")
                            && !Self::isFieldSymmetric(id, &solverId)
                    })
                    .collect();
                if solverSchema.is_some_and(|s| s.requiresThermo) {
                    for f in ["h", "e"] {
                        if !asymFields.iter().any(|x| x == f) {
                            asymFields.push(f.to_string());
                        }
                    }
                }
                if !asymFields.iter().any(|x| x == "U") {
                    asymFields.push("U".into());
                }
                for fid in asymFields {
                    let entry = setup
                        .fvSolution
                        .solvers
                        .entry(fid.clone())
                        .or_insert_with(LinearSolverConfig::defaultTransport);
                    entry.solver = newSolver.clone();
                    Self::repairLinearSolverEntry(&fid, &solverId, entry, caps);
                }
            }
            ConstraintOrigin::PreconditionerChanged(fid) => {
                let solverId = setup.solverId.clone();
                let sym = Self::isFieldSymmetric(&fid, &solverId);
                if let Some(entry) = setup.fvSolution.solvers.get_mut(&fid) {
                    if matches!(entry.preconditioner.as_str(), "DIC" | "FDIC") && sym {
                        entry.solver = "PCG".into();
                    } else if entry.preconditioner == "DILU" && !sym {
                        entry.solver = "PBiCGStab".into();
                    }
                    Self::repairLinearSolverEntry(&fid, &solverId, entry, caps);
                }
            }
            ConstraintOrigin::SmootherChanged(fid) => {
                let solverId = setup.solverId.clone();
                if let Some(entry) = setup.fvSolution.solvers.get_mut(&fid) {
                    if !matches!(entry.solver.as_str(), "GAMG" | "smoothSolver") {
                        entry.solver = "smoothSolver".into();
                    }
                    Self::repairLinearSolverEntry(&fid, &solverId, entry, caps);
                }
            }
            ConstraintOrigin::SimpleConsistentChanged => {
                if setup.fvSolution.consistent {
                    setup.relaxationFields.insert(pKey, 1.0);
                    setup.relaxationEquations.insert("U".into(), 0.9);
                } else {
                    setup.relaxationFields.insert(pKey, 0.3);
                    setup.relaxationEquations.insert("U".into(), 0.7);
                }
            }
            ConstraintOrigin::AdaptiveStepChanged => {
                if setup.controlDict.adjustTimeStep {
                    setup.controlDict.writeControl = "adjustableRunTime".into();
                } else if isTransient && setup.controlDict.writeControl == "adjustableRunTime" {
                    setup.controlDict.writeControl = "runTime".into();
                }
            }
            ConstraintOrigin::NProcsChanged | ConstraintOrigin::DecomposeMethodChanged => {
                if matches!(
                    setup.decomposeMethod,
                    DecomposeMethod::Hierarchical | DecomposeMethod::Simple
                ) {
                    let f = autoFactorizeDecomp(setup.nProcs.max(1));
                    setup.decomposeDivisions = Some([f[0] as u32, f[1] as u32, f[2] as u32]);
                }
            }
            ConstraintOrigin::DecomposeDivisionsChanged => {
                if let Some([nx, ny, nz]) = setup.decomposeDivisions {
                    let prod = (nx as usize)
                        .saturating_mul(ny as usize)
                        .saturating_mul(nz as usize)
                        .clamp(1, 2048);
                    setup.nProcs = prod;
                }
            }
        }
    }
}
