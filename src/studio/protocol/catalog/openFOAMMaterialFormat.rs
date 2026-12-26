use crate::catalog::openFOAMBcFormat::{formatOpenFoamScalar, sanitizeCleanF64};
use crate::catalog::physicsCatalog::{MaterialSchema, MaterialTempPoint, SolverSchema};
use crate::wire::binCodec;
use crate::wire::rpc::OpenFoamFlavor;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const MAT_CACHE_MAGIC: &[u8; 4] = b"FFMC";
const MAT_CACHE_VERSION: u32 = 1;
const GAS_CONST_R_UNIVERSAL: f64 = 8314.46261815324;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaterialSolverMode {
    CompressibleRho,
    CompressiblePsi,
    IncompressibleSingle,
    IncompressibleBoussinesq,
    IncompressibleVof,
    DiffusionOnly,
}

impl MaterialSolverMode {
    pub fn fromSolver(solverId: &str, solver: Option<&SolverSchema>) -> Self {
        match solverId {
            "rhoCentralFoam" | "sonicFoam" => Self::CompressiblePsi,
            "buoyantBoussinesqSimpleFoam" | "buoyantBoussinesqPimpleFoam" => {
                Self::IncompressibleBoussinesq
            }
            "laplacianFoam" | "scalarTransportFoam" => Self::DiffusionOnly,
            _ => {
                if let Some(s) = solver {
                    if s.requiresThermo {
                        Self::CompressibleRho
                    } else if s.requiresVof {
                        Self::IncompressibleVof
                    } else {
                        Self::IncompressibleSingle
                    }
                } else {
                    Self::IncompressibleSingle
                }
            }
        }
    }

    pub fn isCompressible(self) -> bool {
        matches!(self, Self::CompressibleRho | Self::CompressiblePsi)
    }

    pub fn targetRelPath(self, flavor: OpenFoamFlavor) -> &'static str {
        if self.isCompressible() {
            "constant/thermophysicalProperties"
        } else {
            match flavor {
                OpenFoamFlavor::OpenFoamCom => "constant/transportProperties",
                OpenFoamFlavor::OpenFoamOrg => "constant/physicalProperties",
            }
        }
    }

    pub fn badgeLabel(self) -> &'static str {
        match self {
            Self::CompressibleRho => "heRhoThermo \u{00B7} Compressible",
            Self::CompressiblePsi => "hePsiThermo \u{00B7} High-Speed",
            Self::IncompressibleSingle => "Incompressible \u{00B7} Single-Phase",
            Self::IncompressibleBoussinesq => "Incompressible \u{00B7} Boussinesq",
            Self::IncompressibleVof => "Incompressible \u{00B7} VOF 2-Phase",
            Self::DiffusionOnly => "Scalar Diffusion",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompiledThermoTuple {
    pub thermoType: &'static str,
    pub eos: &'static str,
    pub thermo: &'static str,
    pub transport: &'static str,
    pub energy: &'static str,
}

pub const COMPILED_THERMO_MATRIX: &[CompiledThermoTuple] = &[
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "hConst", transport: "const", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "hConst", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "janaf", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "hPolynomial", transport: "polynomial", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "hTabulated", transport: "tabulated", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "hConst", transport: "const", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "hConst", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "janaf", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "perfectGas", thermo: "eConst", transport: "const", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "incompressiblePerfectGas", thermo: "hConst", transport: "const", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "incompressiblePerfectGas", thermo: "hConst", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "incompressiblePerfectGas", thermo: "janaf", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "incompressiblePerfectGas", thermo: "hPolynomial", transport: "polynomial", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "incompressiblePerfectGas", thermo: "hConst", transport: "const", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "incompressiblePerfectGas", thermo: "hConst", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "incompressiblePerfectGas", thermo: "janaf", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "Boussinesq", thermo: "hConst", transport: "const", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "Boussinesq", thermo: "hConst", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "Boussinesq", thermo: "janaf", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "Boussinesq", thermo: "hConst", transport: "const", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "Boussinesq", thermo: "hConst", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "Boussinesq", thermo: "janaf", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "rhoConst", thermo: "hConst", transport: "const", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "rhoConst", thermo: "hConst", transport: "const", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "rhoConst", thermo: "eConst", transport: "const", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "rhoConst", thermo: "eConst", transport: "WLF", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoPolynomial", thermo: "hPolynomial", transport: "polynomial", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoPolynomial", thermo: "hPolynomial", transport: "tabulated", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoPolynomial", thermo: "hPolynomial", transport: "polynomial", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoPolynomial", thermo: "hPolynomial", transport: "tabulated", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "hTabulated", transport: "tabulated", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "hConst", transport: "const", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "hConst", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "janaf", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "janaf", transport: "tabulated", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "hPolynomial", transport: "polynomial", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "hTabulated", transport: "tabulated", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "hConst", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "janaf", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "icoTabulated", thermo: "hPolynomial", transport: "polynomial", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "PengRobinsonGas", thermo: "hConst", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "PengRobinsonGas", thermo: "hPolynomial", transport: "polynomial", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "heRhoThermo", eos: "PengRobinsonGas", thermo: "janaf", transport: "polynomial", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "perfectGas", thermo: "hConst", transport: "const", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "perfectGas", thermo: "hConst", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "perfectGas", thermo: "janaf", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "perfectGas", thermo: "hConst", transport: "const", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "perfectGas", thermo: "hConst", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "perfectGas", thermo: "eConst", transport: "const", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "perfectGas", thermo: "eConst", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "perfectGas", thermo: "janaf", transport: "sutherland", energy: "sensibleInternalEnergy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "PengRobinsonGas", thermo: "hConst", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "PengRobinsonGas", thermo: "hPolynomial", transport: "polynomial", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "PengRobinsonGas", thermo: "janaf", transport: "polynomial", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "PengRobinsonGas", thermo: "janaf", transport: "sutherland", energy: "sensibleEnthalpy" },
    CompiledThermoTuple { thermoType: "hePsiThermo", eos: "PengRobinsonGas", thermo: "janaf", transport: "sutherland", energy: "sensibleInternalEnergy" },
];

pub fn validThermoTypesForSolver(solverId: &str) -> &'static [&'static str] {
    match solverId {
        "rhoCentralFoam" | "sonicFoam" => &["hePsiThermo"],
        "rhoSimpleFoam" | "rhoPimpleFoam" => &["heRhoThermo", "hePsiThermo"],
        _ => &["heRhoThermo"],
    }
}

fn pushUnique<'a>(out: &mut Vec<&'a str>, s: &'a str) {
    if !out.contains(&s) {
        out.push(s);
    }
}

pub fn validEosFor(thermoType: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for t in COMPILED_THERMO_MATRIX {
        if t.thermoType == thermoType {
            pushUnique(&mut out, t.eos);
        }
    }
    out
}

pub fn validThermosFor(thermoType: &str, eos: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for t in COMPILED_THERMO_MATRIX {
        if t.thermoType == thermoType && t.eos == eos {
            pushUnique(&mut out, t.thermo);
        }
    }
    out
}

pub fn validTransportsFor(thermoType: &str, eos: &str, thermo: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for t in COMPILED_THERMO_MATRIX {
        if t.thermoType == thermoType && t.eos == eos && t.thermo == thermo {
            pushUnique(&mut out, t.transport);
        }
    }
    out
}

pub fn validEnergiesFor(thermoType: &str, eos: &str, thermo: &str, transport: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    for t in COMPILED_THERMO_MATRIX {
        if t.thermoType == thermoType && t.eos == eos && t.thermo == thermo && t.transport == transport {
            pushUnique(&mut out, t.energy);
        }
    }
    out
}

pub fn isCompiledThermoTuple(thermoType: &str, eos: &str, thermo: &str, transport: &str, energy: &str) -> bool {
    COMPILED_THERMO_MATRIX.iter().any(|t| {
        t.thermoType == thermoType
            && t.eos == eos
            && t.thermo == thermo
            && t.transport == transport
            && t.energy == energy
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MaterialThermoConfig {
    pub materialId: String,
    pub thermoType: String,
    pub equationOfState: String,
    pub thermoModel: String,
    pub transportModel: String,
    pub energyModel: String,
    pub molWeight: f64,
    pub pRef: f64,
    pub rhoConst: f64,
    pub rho0: f64,
    pub t0: f64,
    pub beta: f64,
    pub tc: f64,
    pub vc: f64,
    pub pc: f64,
    pub omega: f64,
    pub cp: f64,
    pub cv: f64,
    pub hf: f64,
    pub sf: f64,
    pub tLow: f64,
    pub tHigh: f64,
    pub tCommon: f64,
    pub highCpCoeffs: [f64; 7],
    pub lowCpCoeffs: [f64; 7],
    pub sutherlandAs: f64,
    pub sutherlandTs: f64,
    pub muConst: f64,
    pub prConst: f64,
    pub wlfMu0: f64,
    pub wlfTr: f64,
    pub wlfC1: f64,
    pub wlfC2: f64,
    pub wlfPr: f64,
    pub rhoCoeffs: [f64; 8],
    pub cpCoeffs: [f64; 8],
    pub muCoeffs: [f64; 8],
    pub kappaCoeffs: [f64; 8],
    pub tabulatedRows: Vec<[f64; 5]>,
    pub incompModel: String,
    pub nu: f64,
    pub kPower: f64,
    pub nPower: f64,
    pub nu0: f64,
    pub nuInf: f64,
    pub nuMin: f64,
    pub nuMax: f64,
    pub mCross: f64,
    pub aCarreau: f64,
    pub tau0: f64,
    pub tRefBouss: f64,
    pub betaBouss: f64,
    pub prBouss: f64,
    pub prtBouss: f64,
    pub dtScalar: f64,
    pub useRawOverride: bool,
    pub rawOverride: String,
}

impl Default for MaterialThermoConfig {
    fn default() -> Self {
        Self {
            materialId: "air".into(),
            thermoType: "heRhoThermo".into(),
            equationOfState: "perfectGas".into(),
            thermoModel: "hConst".into(),
            transportModel: "sutherland".into(),
            energyModel: "sensibleEnthalpy".into(),
            molWeight: 28.965,
            pRef: 101325.0,
            rhoConst: 1.204,
            rho0: 1.204,
            t0: 293.15,
            beta: 0.00341,
            tc: 132.63,
            vc: 0.00285,
            pc: 3785800.0,
            omega: 0.0335,
            cp: 1006.1,
            cv: 719.0,
            hf: 0.0,
            sf: 0.0,
            tLow: 200.0,
            tHigh: 5000.0,
            tCommon: 1000.0,
            highCpCoeffs: [3.0879, 0.0012459, -4.2371e-7, 6.7477e-11, -3.9707e-15, -995.26, 5.9596],
            lowCpCoeffs: [3.5683, -6.7872e-4, 1.5537e-6, -3.2993e-12, -4.6639e-13, -1062.3, 3.7158],
            sutherlandAs: 1.458e-6,
            sutherlandTs: 110.4,
            muConst: 1.825e-5,
            prConst: 0.713,
            wlfMu0: 1000.0,
            wlfTr: 400.0,
            wlfC1: 17.44,
            wlfC2: 51.6,
            wlfPr: 10.0,
            rhoCoeffs: [1.204, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            cpCoeffs: [1006.1, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            muCoeffs: [1.825e-5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            kappaCoeffs: [0.0257, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            tabulatedRows: Vec::new(),
            incompModel: "Newtonian".into(),
            nu: 1.516e-5,
            kPower: 0.001,
            nPower: 1.0,
            nu0: 1e-4,
            nuInf: 1e-6,
            nuMin: 1e-7,
            nuMax: 1.0,
            mCross: 1.0,
            aCarreau: 2.0,
            tau0: 0.0,
            tRefBouss: 300.0,
            betaBouss: 0.00333,
            prBouss: 0.71,
            prtBouss: 0.85,
            dtScalar: 1e-5,
            useRawOverride: false,
            rawOverride: String::new(),
        }
    }
}

impl MaterialThermoConfig {
    pub fn coerceLegalForSolver(&mut self, solverId: &str) {
        let allowedTypes = validThermoTypesForSolver(solverId);
        if !allowedTypes.contains(&self.thermoType.as_str()) {
            self.thermoType = allowedTypes[0].to_string();
        }
        let eosList = validEosFor(&self.thermoType);
        if !eosList.contains(&self.equationOfState.as_str()) {
            self.equationOfState = eosList.first().copied().unwrap_or("perfectGas").to_string();
        }
        let thermoList = validThermosFor(&self.thermoType, &self.equationOfState);
        if !thermoList.contains(&self.thermoModel.as_str()) {
            self.thermoModel = thermoList.first().copied().unwrap_or("hConst").to_string();
        }
        let transList = validTransportsFor(&self.thermoType, &self.equationOfState, &self.thermoModel);
        if !transList.contains(&self.transportModel.as_str()) {
            self.transportModel = transList.first().copied().unwrap_or("const").to_string();
        }
        let energyList = validEnergiesFor(
            &self.thermoType,
            &self.equationOfState,
            &self.thermoModel,
            &self.transportModel,
        );
        if !energyList.contains(&self.energyModel.as_str()) {
            self.energyModel = energyList.first().copied().unwrap_or("sensibleEnthalpy").to_string();
        }
    }
}

pub fn sutherlandFromFluent3Coeff(mu0: f64, t0: f64, s: f64) -> (f64, f64) {
    if t0 <= 0.0 || mu0 <= 0.0 || !t0.is_finite() || !mu0.is_finite() || !s.is_finite() {
        return (1.458e-6, 110.4);
    }
    let a = mu0 * (t0 + s) / (t0 * t0.sqrt());
    (sanitizeCleanF64(a), sanitizeCleanF64(s.max(0.0)))
}

pub fn fitSutherlandFromTable(tbl: &[MaterialTempPoint]) -> (f64, f64) {
    let pts: Vec<(f64, f64)> = tbl
        .iter()
        .filter(|p| p.tK > 10.0 && p.mu > 0.0 && p.tK.is_finite() && p.mu.is_finite())
        .map(|p| (p.tK, p.mu))
        .collect();
    if pts.len() < 2 {
        return (1.458e-6, 110.4);
    }
    let mut sumX = 0.0;
    let mut sumY = 0.0;
    let mut sumXX = 0.0;
    let mut sumXY = 0.0;
    let n = pts.len() as f64;
    for &(t, mu) in &pts {
        let x = 1.0 / t;
        let y = t.sqrt() / mu;
        sumX += x;
        sumY += y;
        sumXX += x * x;
        sumXY += x * y;
    }
    let denom = n * sumXX - sumX * sumX;
    if denom.abs() > 1e-30 {
        let b = (n * sumXY - sumX * sumY) / denom;
        let a = (sumY - b * sumX) / n;
        if a > 0.0 && b >= 0.0 {
            let asVal = 1.0 / a;
            let tsVal = b / a;
            if asVal.is_finite() && tsVal.is_finite() && asVal > 1e-9 && tsVal < 5000.0 {
                return (sanitizeCleanF64(asVal), sanitizeCleanF64(tsVal));
            }
        }
    }
    let (t1, mu1) = pts[0];
    let (t2, mu2) = pts[pts.len() - 1];
    let r1 = t1.sqrt();
    let m1r2 = mu1 * t2.sqrt();
    let m2r1 = mu2 * r1;
    let d = m1r2 / t1 - m2r1 / t2;
    if d.abs() > 1e-30 {
        let ts = (m2r1 - m1r2) / d;
        let a = mu1 * (1.0 + ts / t1) / r1;
        if a > 0.0 && ts >= 0.0 && a.is_finite() && ts.is_finite() {
            return (sanitizeCleanF64(a), sanitizeCleanF64(ts));
        }
    }
    (1.458e-6, 110.4)
}

pub fn fitPoly8FromTable(tbl: &[MaterialTempPoint], getter: fn(&MaterialTempPoint) -> f64) -> [f64; 8] {
    let pts: Vec<(f64, f64)> = tbl
        .iter()
        .filter_map(|p| {
            let v = getter(p);
            if p.tK.is_finite() && p.tK > 0.0 && v.is_finite() {
                Some((p.tK, v))
            } else {
                None
            }
        })
        .collect();
    let mut out = [0.0; 8];
    if pts.is_empty() {
        return out;
    }
    if pts.len() == 1 {
        out[0] = sanitizeCleanF64(pts[0].1);
        return out;
    }
    let deg = (pts.len() - 1).min(3);
    let m = deg + 1;
    let mut ata = vec![vec![0.0; m]; m];
    let mut atb = vec![0.0; m];
    let tScale = pts.iter().map(|(t, _)| *t).sum::<f64>() / (pts.len() as f64);
    let invScale = if tScale > 1.0 { 1.0 / tScale } else { 1.0 };
    for &(t, y) in &pts {
        let u = t * invScale;
        let mut pows = vec![1.0; 2 * m];
        for k in 1..pows.len() {
            pows[k] = pows[k - 1] * u;
        }
        for i in 0..m {
            atb[i] += pows[i] * y;
            for j in 0..m {
                ata[i][j] += pows[i + j];
            }
        }
    }
    for i in 0..m {
        ata[i][i] += 1e-12;
    }
    for col in 0..m {
        let mut pivot = col;
        for row in (col + 1)..m {
            if ata[row][col].abs() > ata[pivot][col].abs() {
                pivot = row;
            }
        }
        ata.swap(col, pivot);
        atb.swap(col, pivot);
        let diag = ata[col][col];
        if diag.abs() < 1e-30 {
            continue;
        }
        for j in col..m {
            ata[col][j] /= diag;
        }
        atb[col] /= diag;
        for row in 0..m {
            if row == col {
                continue;
            }
            let f = ata[row][col];
            for j in col..m {
                ata[row][j] -= f * ata[col][j];
            }
            atb[row] -= f * atb[col];
        }
    }
    let mut scalePow = 1.0;
    for i in 0..m {
        if atb[i].is_finite() {
            out[i] = sanitizeCleanF64(atb[i] * scalePow);
        }
        scalePow *= invScale;
    }
    out
}

pub fn populateMaterialConfigFromSchema(
    cfg: &mut MaterialThermoConfig,
    mat: &MaterialSchema,
    opTempK: f64,
    opPressurePa: f64,
    solverId: &str,
) {
    let eval = mat.evaluateAtTemp(opTempK);
    cfg.materialId = mat.id.clone();
    cfg.molWeight = sanitizeCleanF64(if eval.mw > 0.0 { eval.mw } else { 28.965 });
    cfg.pRef = sanitizeCleanF64(if opPressurePa > 0.0 { opPressurePa } else { 101325.0 });
    cfg.rhoConst = sanitizeCleanF64(eval.rho.max(1e-4));
    cfg.rho0 = sanitizeCleanF64(eval.rho.max(1e-4));
    cfg.t0 = sanitizeCleanF64(opTempK.max(50.0));
    cfg.beta = sanitizeCleanF64(if eval.beta > 0.0 { eval.beta } else { 1.0 / opTempK.max(100.0) });
    cfg.cp = sanitizeCleanF64(eval.cp.max(1.0));
    let rSpec = GAS_CONST_R_UNIVERSAL / cfg.molWeight.max(1.0);
    cfg.cv = sanitizeCleanF64((cfg.cp - rSpec).max(1.0));
    cfg.muConst = sanitizeCleanF64(eval.mu.max(1e-9));
    cfg.prConst = sanitizeCleanF64(if eval.pr > 0.0 {
        eval.pr
    } else if eval.k > 0.0 {
        eval.cp * eval.mu / eval.k
    } else {
        0.71
    });
    cfg.nu = sanitizeCleanF64(if eval.nu > 0.0 {
        eval.nu
    } else if eval.rho > 0.0 {
        eval.mu / eval.rho
    } else {
        1.5e-5
    });
    cfg.tRefBouss = sanitizeCleanF64(opTempK.max(50.0));
    cfg.betaBouss = cfg.beta;
    cfg.prBouss = cfg.prConst;

    let isGas = mat.category.to_ascii_lowercase().contains("gas");
    if !mat.tempTable.is_empty() {
        cfg.tabulatedRows = mat
            .tempTable
            .iter()
            .map(|p| [
                sanitizeCleanF64(p.tK),
                sanitizeCleanF64(p.rho),
                sanitizeCleanF64(p.mu),
                sanitizeCleanF64(p.cp),
                sanitizeCleanF64(p.k),
            ])
            .collect();
        if isGas {
            let (asFit, tsFit) = fitSutherlandFromTable(&mat.tempTable);
            cfg.sutherlandAs = asFit;
            cfg.sutherlandTs = tsFit;
        }
        cfg.rhoCoeffs = fitPoly8FromTable(&mat.tempTable, |p| p.rho);
        cfg.cpCoeffs = fitPoly8FromTable(&mat.tempTable, |p| p.cp);
        cfg.muCoeffs = fitPoly8FromTable(&mat.tempTable, |p| p.mu);
        cfg.kappaCoeffs = fitPoly8FromTable(&mat.tempTable, |p| p.k);
    } else {
        cfg.tabulatedRows.clear();
        cfg.rhoCoeffs = [cfg.rhoConst, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        cfg.cpCoeffs = [cfg.cp, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        cfg.muCoeffs = [cfg.muConst, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        cfg.kappaCoeffs = [sanitizeCleanF64(eval.k.max(1e-5)), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    }

    if isGas {
        if cfg.equationOfState == "rhoConst" || cfg.equationOfState == "icoPolynomial" || cfg.equationOfState == "icoTabulated" {
            cfg.equationOfState = "perfectGas".into();
        }
    } else if mat.phase.eq_ignore_ascii_case("Fluid") {
        if cfg.equationOfState == "perfectGas" || cfg.equationOfState == "incompressiblePerfectGas" || cfg.equationOfState == "PengRobinsonGas" {
            cfg.equationOfState = if !cfg.tabulatedRows.is_empty() {
                "icoTabulated".into()
            } else {
                "rhoConst".into()
            };
        }
        if cfg.equationOfState == "icoTabulated" {
            cfg.thermoModel = "hTabulated".into();
            cfg.transportModel = "tabulated".into();
        } else {
            cfg.thermoModel = "hConst".into();
            cfg.transportModel = "const".into();
        }
    }

    cfg.coerceLegalForSolver(solverId);
}

#[derive(Debug, Clone, Copy)]
pub struct MaterialEvalReport {
    pub rho: f64,
    pub mu: f64,
    pub nu: f64,
    pub cp: f64,
    pub kappa: f64,
    pub pr: f64,
    pub soundSpeed: Option<f64>,
}

fn evalPoly8(c: &[f64; 8], t: f64) -> f64 {
    let mut acc = 0.0;
    let mut tp = 1.0;
    for &k in c {
        acc += k * tp;
        tp *= t;
    }
    acc
}

fn evalTabCol(rows: &[[f64; 5]], col: usize, t: f64) -> Option<f64> {
    if rows.is_empty() {
        return None;
    }
    if t <= rows[0][0] {
        return Some(rows[0][col]);
    }
    let last = rows.len() - 1;
    if t >= rows[last][0] {
        return Some(rows[last][col]);
    }
    for w in rows.windows(2) {
        if t >= w[0][0] && t <= w[1][0] {
            let span = (w[1][0] - w[0][0]).max(1e-9);
            let frac = (t - w[0][0]) / span;
            return Some(w[0][col] + (w[1][col] - w[0][col]) * frac);
        }
    }
    Some(rows[0][col])
}

pub fn evaluateActiveMaterialAt(
    cfg: &MaterialThermoConfig,
    mode: MaterialSolverMode,
    tK: f64,
    pPa: f64,
) -> MaterialEvalReport {
    let t = tK.max(50.0);
    let p = pPa.max(1.0);
    let rSpec = GAS_CONST_R_UNIVERSAL / cfg.molWeight.max(1.0);

    if !mode.isCompressible() {
        let rho = cfg.rhoConst.max(1e-4);
        let nu = cfg.nu.max(0.0);
        let mu = nu * rho;
        let cp = cfg.cp.max(1.0);
        let pr = if mode == MaterialSolverMode::IncompressibleBoussinesq {
            cfg.prBouss.max(1e-4)
        } else {
            cfg.prConst.max(1e-4)
        };
        let kappa = cp * mu / pr;
        return MaterialEvalReport { rho, mu, nu, cp, kappa, pr, soundSpeed: None };
    }

    let rho = match cfg.equationOfState.as_str() {
        "perfectGas" | "PengRobinsonGas" => p / (rSpec * t),
        "incompressiblePerfectGas" => cfg.pRef.max(1.0) / (rSpec * t),
        "Boussinesq" => cfg.rho0 * (1.0 - cfg.beta * (t - cfg.t0)),
        "icoPolynomial" => evalPoly8(&cfg.rhoCoeffs, t).max(1e-4),
        "icoTabulated" => evalTabCol(&cfg.tabulatedRows, 1, t).unwrap_or(cfg.rhoConst).max(1e-4),
        _ => cfg.rhoConst.max(1e-4),
    };

    let cp = match cfg.thermoModel.as_str() {
        "eConst" => cfg.cv + rSpec,
        "janaf" => {
            let cs = if t >= cfg.tCommon { &cfg.highCpCoeffs } else { &cfg.lowCpCoeffs };
            let poly = cs[0] + t * (cs[1] + t * (cs[2] + t * (cs[3] + t * cs[4])));
            (poly * rSpec).max(1.0)
        }
        "hPolynomial" => evalPoly8(&cfg.cpCoeffs, t).max(1.0),
        "hTabulated" => evalTabCol(&cfg.tabulatedRows, 3, t).unwrap_or(cfg.cp).max(1.0),
        _ => cfg.cp.max(1.0),
    };
    let cv = if cfg.thermoModel == "eConst" {
        cfg.cv.max(1.0)
    } else {
        (cp - rSpec).max(1.0)
    };

    let (mu, kappa) = match cfg.transportModel.as_str() {
        "sutherland" => {
            let muVal = cfg.sutherlandAs * t.sqrt() / (1.0 + cfg.sutherlandTs / t);
            let kVal = muVal * cv * (1.32 + 1.77 * rSpec / cv);
            (muVal, kVal)
        }
        "polynomial" => (
            evalPoly8(&cfg.muCoeffs, t).max(1e-12),
            evalPoly8(&cfg.kappaCoeffs, t).max(1e-9),
        ),
        "tabulated" => (
            evalTabCol(&cfg.tabulatedRows, 2, t).unwrap_or(cfg.muConst).max(1e-12),
            evalTabCol(&cfg.tabulatedRows, 4, t).unwrap_or(cp * cfg.muConst / cfg.prConst.max(1e-4)).max(1e-9),
        ),
        "WLF" => {
            let denom = (cfg.wlfC2 + (t - cfg.wlfTr)).max(1e-6);
            let muVal = cfg.wlfMu0 * (-cfg.wlfC1 * (t - cfg.wlfTr) / denom).exp();
            let kVal = cp * muVal / cfg.wlfPr.max(1e-4);
            (muVal, kVal)
        }
        _ => {
            let muVal = cfg.muConst.max(1e-12);
            let kVal = cp * muVal / cfg.prConst.max(1e-4);
            (muVal, kVal)
        }
    };

    let nu = if rho > 0.0 { mu / rho } else { 0.0 };
    let pr = if kappa > 0.0 { cp * mu / kappa } else { 0.0 };
    let soundSpeed = if matches!(cfg.equationOfState.as_str(), "perfectGas" | "PengRobinsonGas") && cv > 0.0 {
        let gamma = (cp / cv).clamp(1.01, 2.0);
        Some((gamma * rSpec * t).sqrt())
    } else {
        None
    };

    MaterialEvalReport { rho, mu, nu, cp, kappa, pr, soundSpeed }
}

fn fmtPoly8(c: &[f64; 8]) -> String {
    let parts: Vec<String> = c.iter().map(|v| formatOpenFoamScalar(*v)).collect();
    format!("( {} )", parts.join(" "))
}

fn fmtJanaf7(c: &[f64; 7]) -> String {
    let parts: Vec<String> = c.iter().map(|v| formatOpenFoamScalar(*v)).collect();
    format!("( {} )", parts.join(" "))
}

fn fmtTablePairs(rows: &[[f64; 5]], col: usize, fallbackT: f64, fallbackVal: f64) -> String {
    if rows.is_empty() {
        return format!("( ({} {}) )", formatOpenFoamScalar(fallbackT), formatOpenFoamScalar(fallbackVal));
    }
    let mut s = String::from("\n        (\n");
    for r in rows {
        s.push_str(&format!(
            "            ({} {})\n",
            formatOpenFoamScalar(r[0]),
            formatOpenFoamScalar(r[col])
        ));
    }
    s.push_str("        )");
    s
}

pub fn formatOpenFoamMaterialDict(
    cfg: &MaterialThermoConfig,
    mode: MaterialSolverMode,
    flavor: OpenFoamFlavor,
    secondaryMat: Option<&MaterialSchema>,
    surfaceTensionNPerM: f64,
    opTempK: f64,
) -> String {
    if cfg.useRawOverride && !cfg.rawOverride.trim().is_empty() {
        return cfg.rawOverride.clone();
    }

    let objName = if mode.isCompressible() {
        "thermophysicalProperties"
    } else {
        match flavor {
            OpenFoamFlavor::OpenFoamCom => "transportProperties",
            OpenFoamFlavor::OpenFoamOrg => "physicalProperties",
        }
    };

    let mut out = format!(
        "FoamFile\n{{\n    version     2.0;\n    format      ascii;\n    class       dictionary;\n    location    \"constant\";\n    object      {objName};\n}}\n\n"
    );

    if mode.isCompressible() {
        out.push_str(&format!(
            "thermoType\n{{\n    type            {};\n    mixture         pureMixture;\n    transport       {};\n    thermo          {};\n    equationOfState {};\n    specie          specie;\n    energy          {};\n}}\n\n",
            cfg.thermoType, cfg.transportModel, cfg.thermoModel, cfg.equationOfState, cfg.energyModel
        ));
        out.push_str("mixture\n{\n");
        out.push_str(&format!(
            "    specie\n    {{\n        molWeight       {};\n    }}\n",
            formatOpenFoamScalar(cfg.molWeight)
        ));

        match cfg.equationOfState.as_str() {
            "incompressiblePerfectGas" => {
                out.push_str(&format!(
                    "    equationOfState\n    {{\n        pRef            {};\n    }}\n",
                    formatOpenFoamScalar(cfg.pRef)
                ));
            }
            "rhoConst" => {
                out.push_str(&format!(
                    "    equationOfState\n    {{\n        rho             {};\n    }}\n",
                    formatOpenFoamScalar(cfg.rhoConst)
                ));
            }
            "Boussinesq" => {
                out.push_str(&format!(
                    "    equationOfState\n    {{\n        rho0            {};\n        T0              {};\n        beta            {};\n    }}\n",
                    formatOpenFoamScalar(cfg.rho0),
                    formatOpenFoamScalar(cfg.t0),
                    formatOpenFoamScalar(cfg.beta)
                ));
            }
            "PengRobinsonGas" => {
                out.push_str(&format!(
                    "    equationOfState\n    {{\n        Tc              {};\n        Vc              {};\n        Pc              {};\n        omega           {};\n    }}\n",
                    formatOpenFoamScalar(cfg.tc),
                    formatOpenFoamScalar(cfg.vc),
                    formatOpenFoamScalar(cfg.pc),
                    formatOpenFoamScalar(cfg.omega)
                ));
            }
            "icoPolynomial" => {
                out.push_str(&format!(
                    "    equationOfState\n    {{\n        rhoCoeffs<8>    {};\n    }}\n",
                    fmtPoly8(&cfg.rhoCoeffs)
                ));
            }
            "icoTabulated" => {
                out.push_str(&format!(
                    "    equationOfState\n    {{\n        rho{};\n    }}\n",
                    fmtTablePairs(&cfg.tabulatedRows, 1, opTempK, cfg.rhoConst)
                ));
            }
            _ => {}
        }

        match cfg.thermoModel.as_str() {
            "eConst" => {
                out.push_str(&format!(
                    "    thermodynamics\n    {{\n        Cv              {};\n        Hf              {};\n    }}\n",
                    formatOpenFoamScalar(cfg.cv),
                    formatOpenFoamScalar(cfg.hf)
                ));
            }
            "janaf" => {
                out.push_str(&format!(
                    "    thermodynamics\n    {{\n        Tlow            {};\n        Thigh           {};\n        Tcommon         {};\n        highCpCoeffs    {};\n        lowCpCoeffs     {};\n    }}\n",
                    formatOpenFoamScalar(cfg.tLow),
                    formatOpenFoamScalar(cfg.tHigh),
                    formatOpenFoamScalar(cfg.tCommon),
                    fmtJanaf7(&cfg.highCpCoeffs),
                    fmtJanaf7(&cfg.lowCpCoeffs)
                ));
            }
            "hPolynomial" => {
                out.push_str(&format!(
                    "    thermodynamics\n    {{\n        Hf              {};\n        Sf              {};\n        CpCoeffs<8>     {};\n    }}\n",
                    formatOpenFoamScalar(cfg.hf),
                    formatOpenFoamScalar(cfg.sf),
                    fmtPoly8(&cfg.cpCoeffs)
                ));
            }
            "hTabulated" => {
                out.push_str(&format!(
                    "    thermodynamics\n    {{\n        Hf              {};\n        Sf              {};\n        Cp{};\n    }}\n",
                    formatOpenFoamScalar(cfg.hf),
                    formatOpenFoamScalar(cfg.sf),
                    fmtTablePairs(&cfg.tabulatedRows, 3, opTempK, cfg.cp)
                ));
            }
            _ => {
                out.push_str(&format!(
                    "    thermodynamics\n    {{\n        Cp              {};\n        Hf              {};\n    }}\n",
                    formatOpenFoamScalar(cfg.cp),
                    formatOpenFoamScalar(cfg.hf)
                ));
            }
        }

        match cfg.transportModel.as_str() {
            "sutherland" => {
                out.push_str(&format!(
                    "    transport\n    {{\n        As              {};\n        Ts              {};\n    }}\n",
                    formatOpenFoamScalar(cfg.sutherlandAs),
                    formatOpenFoamScalar(cfg.sutherlandTs)
                ));
            }
            "polynomial" => {
                out.push_str(&format!(
                    "    transport\n    {{\n        muCoeffs<8>     {};\n        kappaCoeffs<8>  {};\n    }}\n",
                    fmtPoly8(&cfg.muCoeffs),
                    fmtPoly8(&cfg.kappaCoeffs)
                ));
            }
            "tabulated" => {
                let fallbackK = cfg.cp * cfg.muConst / cfg.prConst.max(1e-4);
                out.push_str(&format!(
                    "    transport\n    {{\n        mu{};\n        kappa{};\n    }}\n",
                    fmtTablePairs(&cfg.tabulatedRows, 2, opTempK, cfg.muConst),
                    fmtTablePairs(&cfg.tabulatedRows, 4, opTempK, fallbackK)
                ));
            }
            "WLF" => {
                out.push_str(&format!(
                    "    transport\n    {{\n        mu0             {};\n        Tr              {};\n        C1              {};\n        C2              {};\n        Pr              {};\n    }}\n",
                    formatOpenFoamScalar(cfg.wlfMu0),
                    formatOpenFoamScalar(cfg.wlfTr),
                    formatOpenFoamScalar(cfg.wlfC1),
                    formatOpenFoamScalar(cfg.wlfC2),
                    formatOpenFoamScalar(cfg.wlfPr)
                ));
            }
            _ => {
                out.push_str(&format!(
                    "    transport\n    {{\n        mu              {};\n        Pr              {};\n    }}\n",
                    formatOpenFoamScalar(cfg.muConst),
                    formatOpenFoamScalar(cfg.prConst)
                ));
            }
        }
        out.push_str("}\n");
        return out;
    }

    if mode == MaterialSolverMode::DiffusionOnly {
        out.push_str(&format!("DT              {};\n", formatOpenFoamScalar(cfg.dtScalar)));
        return out;
    }

    if mode == MaterialSolverMode::IncompressibleVof {
        let p1 = if cfg.materialId.is_empty() { "water" } else { cfg.materialId.as_str() };
        let (p2, nu2, rho2) = if let Some(sm) = secondaryMat {
            let e = sm.evaluateAtTemp(opTempK);
            let nuVal = if e.nu > 0.0 { e.nu } else if e.rho > 0.0 { e.mu / e.rho } else { 1.48e-5 };
            (sm.id.as_str(), nuVal, e.rho.max(1e-4))
        } else {
            ("air", 1.48e-5, 1.204)
        };
        let p2Name = if p2 == p1 { "phase2" } else { p2 };
        out.push_str(&format!("phases          ({p1} {p2Name});\n\n"));
        out.push_str(&format!(
            "{p1}\n{{\n    transportModel  Newtonian;\n    nu              {};\n    rho             {};\n}}\n\n",
            formatOpenFoamScalar(cfg.nu),
            formatOpenFoamScalar(cfg.rhoConst)
        ));
        out.push_str(&format!(
            "{p2Name}\n{{\n    transportModel  Newtonian;\n    nu              {};\n    rho             {};\n}}\n\n",
            formatOpenFoamScalar(nu2),
            formatOpenFoamScalar(rho2)
        ));
        out.push_str(&format!("sigma           {};\n", formatOpenFoamScalar(surfaceTensionNPerM)));
        return out;
    }

    let modelKey = match flavor {
        OpenFoamFlavor::OpenFoamCom => "transportModel",
        OpenFoamFlavor::OpenFoamOrg => "viscosityModel",
    };
    let modelVal = match (flavor, cfg.incompModel.as_str()) {
        (OpenFoamFlavor::OpenFoamOrg, "Newtonian") => "constant",
        (_, m) => m,
    };
    out.push_str(&format!("{modelKey:<16}{modelVal};\n\n"));
    match cfg.incompModel.as_str() {
        "powerLaw" => {
            out.push_str(&format!(
                "powerLawCoeffs\n{{\n    k               {};\n    n               {};\n    nuMin           {};\n    nuMax           {};\n}}\n",
                formatOpenFoamScalar(cfg.kPower),
                formatOpenFoamScalar(cfg.nPower),
                formatOpenFoamScalar(cfg.nuMin),
                formatOpenFoamScalar(cfg.nuMax)
            ));
        }
        "CrossPowerLaw" => {
            out.push_str(&format!(
                "CrossPowerLawCoeffs\n{{\n    nu0             {};\n    nuInf           {};\n    m               {};\n    n               {};\n}}\n",
                formatOpenFoamScalar(cfg.nu0),
                formatOpenFoamScalar(cfg.nuInf),
                formatOpenFoamScalar(cfg.mCross),
                formatOpenFoamScalar(cfg.nPower)
            ));
        }
        "BirdCarreau" => {
            out.push_str(&format!(
                "BirdCarreauCoeffs\n{{\n    nu0             {};\n    nuInf           {};\n    k               {};\n    n               {};\n    a               {};\n}}\n",
                formatOpenFoamScalar(cfg.nu0),
                formatOpenFoamScalar(cfg.nuInf),
                formatOpenFoamScalar(cfg.kPower),
                formatOpenFoamScalar(cfg.nPower),
                formatOpenFoamScalar(cfg.aCarreau)
            ));
        }
        "HerschelBulkley" => {
            out.push_str(&format!(
                "HerschelBulkleyCoeffs\n{{\n    k               {};\n    n               {};\n    tau0            {};\n    nu0             {};\n}}\n",
                formatOpenFoamScalar(cfg.kPower),
                formatOpenFoamScalar(cfg.nPower),
                formatOpenFoamScalar(cfg.tau0),
                formatOpenFoamScalar(cfg.nu0)
            ));
        }
        "Casson" => {
            out.push_str(&format!(
                "CassonCoeffs\n{{\n    m               {};\n    tau0            {};\n    nuMin           {};\n    nuMax           {};\n}}\n",
                formatOpenFoamScalar(cfg.mCross),
                formatOpenFoamScalar(cfg.tau0),
                formatOpenFoamScalar(cfg.nuMin),
                formatOpenFoamScalar(cfg.nuMax)
            ));
        }
        _ => {
            out.push_str(&format!("nu              {};\n", formatOpenFoamScalar(cfg.nu)));
        }
    }

    if mode == MaterialSolverMode::IncompressibleBoussinesq {
        out.push_str(&format!(
            "\nbeta            {};\nTRef            {};\nPr              {};\nPrt             {};\n",
            formatOpenFoamScalar(cfg.betaBouss),
            formatOpenFoamScalar(cfg.tRefBouss),
            formatOpenFoamScalar(cfg.prBouss),
            formatOpenFoamScalar(cfg.prtBouss)
        ));
    }

    out
}

pub fn hydrateMaterialFromConstantEntries(
    cfg: &mut MaterialThermoConfig,
    entries: &BTreeMap<String, String>,
    solverId: &str,
) -> bool {
    let mut changed = false;
    let getNum = |k: &str| -> Option<f64> {
        entries.get(k).and_then(|raw| {
            let cleaned = raw.trim().trim_end_matches(';');
            cleaned
                .split_whitespace()
                .rev()
                .find_map(|tok| tok.parse::<f64>().ok())
        })
    };
    let getWord = |k: &str| -> Option<String> {
        entries
            .get(k)
            .map(|raw| raw.trim().trim_end_matches(';').trim_matches('"').to_string())
            .filter(|s| !s.is_empty())
    };

    if let Some(v) = getWord("thermophysicalProperties/thermoType/type") {
        cfg.thermoType = v;
        changed = true;
    }
    if let Some(v) = getWord("thermophysicalProperties/thermoType/equationOfState") {
        cfg.equationOfState = v;
        changed = true;
    }
    if let Some(v) = getWord("thermophysicalProperties/thermoType/thermo") {
        cfg.thermoModel = v;
        changed = true;
    }
    if let Some(v) = getWord("thermophysicalProperties/thermoType/transport") {
        cfg.transportModel = v;
        changed = true;
    }
    if let Some(v) = getWord("thermophysicalProperties/thermoType/energy") {
        cfg.energyModel = v;
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/specie/molWeight") {
        cfg.molWeight = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/pRef") {
        cfg.pRef = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/rho") {
        cfg.rhoConst = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/rho0") {
        cfg.rho0 = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/T0") {
        cfg.t0 = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/beta") {
        cfg.beta = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/Tc") {
        cfg.tc = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/Vc") {
        cfg.vc = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/Pc") {
        cfg.pc = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/equationOfState/omega") {
        cfg.omega = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/thermodynamics/Cp") {
        cfg.cp = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/thermodynamics/Cv") {
        cfg.cv = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/thermodynamics/Hf") {
        cfg.hf = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/thermodynamics/Sf") {
        cfg.sf = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/thermodynamics/Tlow") {
        cfg.tLow = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/thermodynamics/Thigh") {
        cfg.tHigh = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/thermodynamics/Tcommon") {
        cfg.tCommon = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/transport/As") {
        cfg.sutherlandAs = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/transport/Ts") {
        cfg.sutherlandTs = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/transport/mu") {
        cfg.muConst = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("thermophysicalProperties/mixture/transport/Pr") {
        cfg.prConst = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getWord("transportProperties/transportModel")
        .or_else(|| getWord("physicalProperties/viscosityModel"))
    {
        cfg.incompModel = if v == "constant" { "Newtonian".into() } else { v };
        changed = true;
    }
    if let Some(v) = getNum("transportProperties/nu").or_else(|| getNum("physicalProperties/nu")) {
        cfg.nu = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("transportProperties/beta") {
        cfg.betaBouss = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("transportProperties/TRef") {
        cfg.tRefBouss = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("transportProperties/Pr") {
        cfg.prBouss = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("transportProperties/Prt") {
        cfg.prtBouss = sanitizeCleanF64(v);
        changed = true;
    }
    if let Some(v) = getNum("transportProperties/DT") {
        cfg.dtScalar = sanitizeCleanF64(v);
        changed = true;
    }
    if changed {
        cfg.coerceLegalForSolver(solverId);
    }
    changed
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct MaterialCachePayload {
    version: u32,
    config: MaterialThermoConfig,
}

pub fn saveMaterialDiskCache(caseDir: &Path, config: &MaterialThermoConfig) -> anyhow::Result<()> {
    let payload = MaterialCachePayload {
        version: MAT_CACHE_VERSION,
        config: config.clone(),
    };
    let encoded = binCodec::toBytes(&payload).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut bytes = Vec::with_capacity(MAT_CACHE_MAGIC.len() + encoded.len());
    bytes.extend_from_slice(MAT_CACHE_MAGIC);
    bytes.extend_from_slice(&encoded);
    let dir = caseDir.join("freeFOAM");
    fs::create_dir_all(&dir)?;
    let target = dir.join("materialCache.ffb");
    let tmp = dir.join("materialCache.ffb.tmp");
    fs::write(&tmp, &bytes)?;
    fs::rename(&tmp, &target)?;
    Ok(())
}

pub fn loadMaterialDiskCache(caseDir: &Path) -> Option<MaterialThermoConfig> {
    let path = caseDir.join("freeFOAM").join("materialCache.ffb");
    let bytes = fs::read(path).ok()?;
    if bytes.len() <= MAT_CACHE_MAGIC.len() || &bytes[..MAT_CACHE_MAGIC.len()] != MAT_CACHE_MAGIC {
        return None;
    }
    let payload = binCodec::fromBytes::<MaterialCachePayload>(&bytes[MAT_CACHE_MAGIC.len()..]).ok()?;
    if payload.version != MAT_CACHE_VERSION {
        return None;
    }
    Some(payload.config)
}
