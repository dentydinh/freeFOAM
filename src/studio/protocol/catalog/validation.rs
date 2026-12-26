use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogDiagnosis {
    pub code: String,
    pub title: String,
    pub suggestion: String,
}

pub struct LogDiagnosisEngine;

impl LogDiagnosisEngine {
    pub fn diagnoseLog(lines: &[String]) -> Vec<LogDiagnosis> {
        let mut results = Vec::new();
        let mut seen: HashSet<&'static str> = HashSet::new();

        for line in lines {
            let lower = line.to_ascii_lowercase();

            let isSigfpeBanner = lower.contains("enabling floating point exception trapping")
                || lower.contains("foam_sigfpe");
            if !seen.contains("FloatingPointException")
                && !isSigfpeBanner
                && (lower.contains("floating point exception")
                    || lower.contains("sigfpe")
                    || (lower.contains("foam") && lower.contains("fpe")))
            {
                seen.insert("FloatingPointException");
                results.push(LogDiagnosis {
                    code: "FloatingPointException".to_string(),
                    title: "Floating Point Exception (SIGFPE)".to_string(),
                    suggestion: "Check initial fields, reduce relaxation factors or deltaT, and verify non-zero viscosity/density and mesh quality.".to_string(),
                });
            }

            if !seen.contains("CourantNumberBlowup")
                && lower.contains("courant number")
                && let Some(maxCo) = extractNumberAfter(&lower, "max:")
                && (!maxCo.is_finite() || maxCo > 50.0)
            {
                seen.insert("CourantNumberBlowup");
                results.push(LogDiagnosis {
                    code: "CourantNumberBlowup".to_string(),
                    title: format!("Courant Number Blowup (max Co = {maxCo:.2})"),
                    suggestion: "Reduce deltaT or enable adjustTimeStep with maxCo <= 0.8 in controlDict.".to_string(),
                });
            }

            if !seen.contains("ContinuityDivergence")
                && isContinuityDivergence(&lower)
            {
                seen.insert("ContinuityDivergence");
                results.push(LogDiagnosis {
                    code: "ContinuityDivergence".to_string(),
                    title: "Continuity / Pressure-Velocity Divergence".to_string(),
                    suggestion: "Switch to steadyRobust1st (1st-order upwind), lower pressure/velocity under-relaxation, or verify outlet pressure BCs.".to_string(),
                });
            }

            if !seen.contains("WallDistMissing")
                && lower.contains("walldist")
                && (lower.contains("not found")
                    || lower.contains("cannot")
                    || lower.contains("missing")
                    || lower.contains("unknown")
                    || lower.contains("lookup")
                    || lower.contains("fatal"))
            {
                seen.insert("WallDistMissing");
                results.push(LogDiagnosis {
                    code: "WallDistMissing".to_string(),
                    title: "Missing wallDist Configuration".to_string(),
                    suggestion: "Add 'wallDist { method meshWave; }' to system/fvSchemes for turbulence models requiring wall distance.".to_string(),
                });
            }

            if !seen.contains("PatchMissing")
                && (lower.contains("cannot find patchfield entry")
                    || (lower.contains("patch")
                        && (lower.contains("not found")
                            || lower.contains("does not exist")
                            || lower.contains("missing"))))
            {
                seen.insert("PatchMissing");
                results.push(LogDiagnosis {
                    code: "PatchMissing".to_string(),
                    title: "Missing Boundary Patch Entry".to_string(),
                    suggestion: "Ensure every physical patch in constant/polyMesh/boundary has a matching entry in every 0/* field boundaryField.".to_string(),
                });
            }

            if !seen.contains("FatalIoError") && lower.contains("foam fatal io error") {
                seen.insert("FatalIoError");
                results.push(LogDiagnosis {
                    code: "FatalIoError".to_string(),
                    title: "OpenFOAM Fatal IO Error".to_string(),
                    suggestion: "Inspect the dictionary path and keyword reported near the FOAM FATAL IO ERROR block for syntax or missing entries.".to_string(),
                });
            }
        }

        results
    }
}

fn extractNumberAfter(text: &str, marker: &str) -> Option<f64> {
    let idx = text.find(marker)?;
    let rest = text[idx + marker.len()..].trim_start();
    let tok = rest.split_whitespace().next()?;
    let clean = tok.trim_matches(|c: char| matches!(c, ',' | ';' | '.' | ')'));
    clean.parse::<f64>().ok()
}

fn isContinuityDivergence(lower: &str) -> bool {
    if lower.contains("solution diverged") || lower.contains("continuity") && lower.contains("diverg")
    {
        return true;
    }
    if lower.contains("time step continuity errors") {
        for marker in ["sum local =", "global =", "cumulative ="] {
            if let Some(val) = extractNumberAfter(lower, marker)
                && (!val.is_finite() || val.abs() > 1e2)
            {
                return true;
            }
        }
        if lower.contains("nan") || lower.contains("inf") {
            return true;
        }
    }
    false
}



#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationSeverity {
    Error,
    Warning,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub severity: ValidationSeverity,
    pub code: String,
    pub message: String,
    pub patchName: Option<String>,
    pub targetGroupId: Option<u32>,
}

pub fn validateSetupInMemory(
    setup: &crate::rpc::PhysicsSetupState,
    groups: &[crate::rpc::NamedPatchGroup],
    unassignedFaces: usize,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    if setup.solverId.trim().is_empty() {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            code: "NO_SOLVER".into(),
            message: "No OpenFOAM solver selected.".into(),
            patchName: None,
            targetGroupId: None,
        });
    }
    if setup.deltaT <= 0.0 || !setup.deltaT.is_finite() {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            code: "BAD_DELTA_T".into(),
            message: "Time step deltaT must be strictly positive.".into(),
            patchName: None,
            targetGroupId: None,
        });
    }
    if setup.endTime <= 0.0 || !setup.endTime.is_finite() {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Error,
            code: "BAD_END_TIME".into(),
            message: "endTime must be strictly positive.".into(),
            patchName: None,
            targetGroupId: None,
        });
    }
    if unassignedFaces > 0 && !groups.is_empty() {
        issues.push(ValidationIssue {
            severity: ValidationSeverity::Warning,
            code: "UNASSIGNED_FACES".into(),
            message: format!("{unassignedFaces} CAD face(s) are not assigned to any named patch."),
            patchName: None,
            targetGroupId: None,
        });
    }
    issues
}
