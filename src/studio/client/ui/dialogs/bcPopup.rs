use crate::ui::dialogs::dialogShell::DialogMode;
use crate::ui::dialogs::{DialogFooterAction, DialogOutcome, DialogShell, DialogShellConfig};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::Tokens;
use crate::ui::uiKit::{self, BannerKind, ChipTone, DropdownWidth, UiDensity, UiMetrics};
use freeFOAMProtocol::{
    BcParamValue, FieldBcConfig, MeshObjectState, NamedPatchGroup, PhysicsSchemaRegistry,
    BcLintDiag, PhysicsSetupState, formatOpenFoamBcBlock, lintOpenFoamFieldBlock,
    parseOpenFoamFieldBlock, summarizePatchBcCompact,
};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BcPhysicsTab {
    #[default]
    Flow,
    Thermal,
    Turbulence,
    PhaseVof,
    OpenFoamDict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TurbFamily {
    Laminar,
    KEpsilon,
    KOmega,
    SpalartAllmaras,
    Les { hasK: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BcBoundaryKind {
    VelocityInlet,
    FlowRateInlet,
    PressureInlet,
    PressureOutlet,
    FlowRateOutlet,
    Outflow,
    OpenAtmosphere,
    Freestream,
    Wall,
    Symmetry,
    EmptyWedge,
    CyclicAmi,
}

impl BcBoundaryKind {
    pub const ALL: [Self; 12] = [
        Self::VelocityInlet,
        Self::FlowRateInlet,
        Self::PressureInlet,
        Self::PressureOutlet,
        Self::FlowRateOutlet,
        Self::Outflow,
        Self::OpenAtmosphere,
        Self::Freestream,
        Self::Wall,
        Self::Symmetry,
        Self::EmptyWedge,
        Self::CyclicAmi,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::VelocityInlet => "Velocity Inlet",
            Self::FlowRateInlet => "Flow-Rate Inlet (Mass / Vol)",
            Self::PressureInlet => "Pressure Inlet",
            Self::PressureOutlet => "Pressure Outlet",
            Self::FlowRateOutlet => "Flow-Rate Outlet",
            Self::Outflow => "Outflow (Zero Gradient)",
            Self::OpenAtmosphere => "Open / Atmosphere",
            Self::Freestream => "Freestream / Far-Field",
            Self::Wall => "Wall",
            Self::Symmetry => "Symmetry / SymmetryPlane",
            Self::EmptyWedge => "Empty (2D) / Wedge",
            Self::CyclicAmi => "Cyclic / AMI Interface",
        }
    }

    pub fn roleId(self) -> &'static str {
        match self {
            Self::VelocityInlet
            | Self::FlowRateInlet
            | Self::PressureInlet
            | Self::OpenAtmosphere
            | Self::Freestream => "inlet",
            Self::PressureOutlet | Self::FlowRateOutlet | Self::Outflow => "outlet",
            Self::Wall => "wall",
            Self::Symmetry | Self::EmptyWedge | Self::CyclicAmi => "symmetry",
        }
    }

    fn categoryIndex(self) -> usize {
        match self {
            Self::VelocityInlet | Self::FlowRateInlet | Self::PressureInlet => 0,
            Self::PressureOutlet | Self::FlowRateOutlet | Self::Outflow => 1,
            Self::OpenAtmosphere | Self::Freestream => 2,
            Self::Wall => 3,
            Self::Symmetry | Self::EmptyWedge | Self::CyclicAmi => 4,
        }
    }

    fn isConstraint(self) -> bool {
        matches!(self, Self::Symmetry | Self::EmptyWedge | Self::CyclicAmi)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VelocitySpecMode {
    Normal,
    Components,
    CylindricalSwirl,
}

impl VelocitySpecMode {
    const ALL: [Self; 3] = [Self::Normal, Self::Components, Self::CylindricalSwirl];
    fn label(self) -> &'static str {
        match self {
            Self::Normal => "Magnitude, Normal to Boundary",
            Self::Components => "Cartesian Components (Ux, Uy, Uz)",
            Self::CylindricalSwirl => "Cylindrical / Swirl Velocity",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlowRateInletMode {
    MassFlow,
    VolumetricFlow,
    SwirlFlowRate,
}

impl FlowRateInletMode {
    const ALL: [Self; 3] = [Self::MassFlow, Self::VolumetricFlow, Self::SwirlFlowRate];
    fn label(self) -> &'static str {
        match self {
            Self::MassFlow => "Mass Flow Rate (kg/s)",
            Self::VolumetricFlow => "Volumetric Flow Rate (m\u{00B3}/s)",
            Self::SwirlFlowRate => "Swirl Flow-Rate (swirlFlowRateInletVelocity)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlowRateOutletMode {
    MassFlow,
    VolumetricFlow,
    MatchedInlet,
}

impl FlowRateOutletMode {
    const ALL: [Self; 3] = [Self::MassFlow, Self::VolumetricFlow, Self::MatchedInlet];
    fn label(self) -> &'static str {
        match self {
            Self::MassFlow => "Mass Flow Rate (kg/s)",
            Self::VolumetricFlow => "Volumetric Flow Rate (m\u{00B3}/s)",
            Self::MatchedInlet => "Matched Inlet (matchedFlowRateOutletVelocity)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PressureOutletMode {
    FixedGauge,
    TotalPressure,
    HydrostaticPrgh,
    Advective,
    WaveTransmissive,
}

impl PressureOutletMode {
    const INCOMP: [Self; 3] = [Self::FixedGauge, Self::TotalPressure, Self::Advective];
    const COMP: [Self; 4] = [
        Self::FixedGauge,
        Self::TotalPressure,
        Self::Advective,
        Self::WaveTransmissive,
    ];
    const PRGH_INCOMP: [Self; 4] = [
        Self::FixedGauge,
        Self::TotalPressure,
        Self::HydrostaticPrgh,
        Self::Advective,
    ];
    const PRGH_COMP: [Self; 5] = [
        Self::FixedGauge,
        Self::TotalPressure,
        Self::HydrostaticPrgh,
        Self::Advective,
        Self::WaveTransmissive,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::FixedGauge => "Fixed Static Pressure (fixedValue)",
            Self::TotalPressure => "Total Stagnation Pressure (p0)",
            Self::HydrostaticPrgh => "Hydrostatic Pressure (prghPressure)",
            Self::Advective => "Advective Outflow (advective)",
            Self::WaveTransmissive => "Wave Transmissive (compressible)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WallMotionMode {
    NoSlip,
    Slip,
    PartialSlip,
    Translating,
    MovingWall,
    Rotating,
    FixedShearStress,
}

impl WallMotionMode {
    const ALL: [Self; 7] = [
        Self::NoSlip,
        Self::Slip,
        Self::PartialSlip,
        Self::Translating,
        Self::MovingWall,
        Self::Rotating,
        Self::FixedShearStress,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::NoSlip => "Stationary (noSlip)",
            Self::Slip => "Slip (Zero Shear)",
            Self::PartialSlip => "Partial Slip (valueFraction)",
            Self::Translating => "Translating Wall (translatingWallVelocity)",
            Self::MovingWall => "Moving Mesh Wall (movingWallVelocity)",
            Self::Rotating => "Rotating Wall (rotatingWallVelocity)",
            Self::FixedShearStress => "Fixed Shear Stress (fixedShearStress)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WallThermalMode {
    Adiabatic,
    FixedTemperature,
    TotalPower,
    HeatFlux,
    Convection,
    FixedGradient,
    CoupledCht,
    CoupledChtRad,
}

impl WallThermalMode {
    const ALL: [Self; 8] = [
        Self::Adiabatic,
        Self::FixedTemperature,
        Self::TotalPower,
        Self::HeatFlux,
        Self::Convection,
        Self::FixedGradient,
        Self::CoupledCht,
        Self::CoupledChtRad,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::Adiabatic => "Adiabatic (zeroGradient)",
            Self::FixedTemperature => "Fixed Temperature (fixedValue)",
            Self::TotalPower => "Total Heat Power (W)",
            Self::HeatFlux => "Fixed Heat Flux (W/m\u{00B2})",
            Self::Convection => "Convection (h, T\u{221E})",
            Self::FixedGradient => "Fixed Temperature Gradient (K/m)",
            Self::CoupledCht => "Coupled CHT Baffle",
            Self::CoupledChtRad => "Coupled CHT + Radiation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WallFunctionPreset {
    Standard,
    LowRe,
    Spalding,
    RoughWall,
}

impl WallFunctionPreset {
    const ALL: [Self; 4] = [Self::Standard, Self::LowRe, Self::Spalding, Self::RoughWall];
    fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard (kqR + nutkWallFunction)",
            Self::LowRe => "Low-Re / y+<1 (kLowRe + nutLowReWallFunction)",
            Self::Spalding => "All-y+ Spalding (nutUSpaldingWallFunction)",
            Self::RoughWall => "Rough Wall (nutkRoughWallFunction: Ks, Cs)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TurbSpecMethod {
    IntensityDh,
    IntensityLength,
    IntensityViscRatio,
    Direct,
}

impl TurbSpecMethod {
    const ALL: [Self; 4] = [
        Self::IntensityDh,
        Self::IntensityLength,
        Self::IntensityViscRatio,
        Self::Direct,
    ];
    fn label(self) -> &'static str {
        match self {
            Self::IntensityDh => "Intensity and Hydraulic Diameter",
            Self::IntensityLength => "Intensity and Length Scale",
            Self::IntensityViscRatio => "Intensity and Viscosity Ratio",
            Self::Direct => "Direct Values (k, \u{03B5} / \u{03C9})",
        }
    }
}

#[derive(Default)]
pub struct BcPopupState {
    pub open: bool,
    pub selectedPatchName: String,
    pub filterText: String,
    pub activeTab: BcPhysicsTab,
    pub collapsedGroups: [bool; 5],
    pub rawDraftKey: String,
    pub fieldDrafts: BTreeMap<String, String>,
    pub fieldLintErrors: BTreeMap<String, Vec<BcLintDiag>>,
    pub collapsedFields: BTreeSet<String>,
    pub copyDlgOpen: bool,
    pub copySrcPatch: String,
    pub copyDstPatches: BTreeSet<String>,
    pub copyLastDst: Option<String>,
    pub copyCollapsedGroups: [bool; 5],
    pub copyAllowAllFamilies: bool,
}

#[derive(Default)]
pub struct BcPopupEvents {
    pub physicsChanged: bool,
    pub paletteChanged: bool,
    pub applyToDisk: bool,
}

fn resolveTurbFamily(setup: &PhysicsSetupState, activeFields: &[&freeFOAMProtocol::FieldSchema]) -> TurbFamily {
    if setup.turbulenceId.eq_ignore_ascii_case("laminar") {
        return TurbFamily::Laminar;
    }
    if activeFields.iter().any(|f| f.id == "nuTilda") {
        return TurbFamily::SpalartAllmaras;
    }
    if activeFields.iter().any(|f| f.id == "omega") {
        return TurbFamily::KOmega;
    }
    if activeFields.iter().any(|f| f.id == "epsilon") {
        return TurbFamily::KEpsilon;
    }
    if activeFields.iter().any(|f| f.id == "nut") {
        return TurbFamily::Les {
            hasK: activeFields.iter().any(|f| f.id == "k"),
        };
    }
    TurbFamily::Laminar
}

fn classifyBoundaryKind(
    roleId: &str,
    fieldBcs: &BTreeMap<String, FieldBcConfig>,
    pField: &str,
) -> BcBoundaryKind {
    if let Some(u) = fieldBcs.get("U") {
        match u.bcType.as_str() {
            "symmetry" | "symmetryPlane" => return BcBoundaryKind::Symmetry,
            "empty" | "wedge" => return BcBoundaryKind::EmptyWedge,
            "cyclic" | "cyclicAMI" | "cyclicACMI" => return BcBoundaryKind::CyclicAmi,
            "flowRateInletVelocity" | "swirlFlowRateInletVelocity" => {
                return BcBoundaryKind::FlowRateInlet;
            }
            "surfaceNormalFixedValue" | "cylindricalInletVelocity" => {
                return BcBoundaryKind::VelocityInlet;
            }
            "pressureInletVelocity" | "pressureDirectedInletVelocity" => {
                return BcBoundaryKind::PressureInlet;
            }
            "flowRateOutletVelocity" | "matchedFlowRateOutletVelocity" => {
                return BcBoundaryKind::FlowRateOutlet;
            }
            "pressureInletOutletVelocity" => return BcBoundaryKind::OpenAtmosphere,
            "freestreamVelocity" | "freestream" => return BcBoundaryKind::Freestream,
            "noSlip"
            | "slip"
            | "partialSlip"
            | "translatingWallVelocity"
            | "movingWallVelocity"
            | "rotatingWallVelocity"
            | "fixedShearStress" => return BcBoundaryKind::Wall,
            "inletOutlet" => return BcBoundaryKind::PressureOutlet,
            "zeroGradient" if roleId == "outlet" => return BcBoundaryKind::Outflow,
            "fixedValue" | "fixedValueVector" => {
                if roleId == "wall" {
                    return BcBoundaryKind::Wall;
                }
                return BcBoundaryKind::VelocityInlet;
            }
            _ => {}
        }
    }
    match roleId {
        "symmetry" => BcBoundaryKind::Symmetry,
        "empty" | "wedge" => BcBoundaryKind::EmptyWedge,
        "cyclicAMI" | "interface" => BcBoundaryKind::CyclicAmi,
        "outlet" => {
            if fieldBcs.get(pField).is_some_and(|p| p.bcType == "zeroGradient") {
                BcBoundaryKind::Outflow
            } else {
                BcBoundaryKind::PressureOutlet
            }
        }
        "inlet" => {
            if fieldBcs
                .get(pField)
                .is_some_and(|p| matches!(p.bcType.as_str(), "totalPressure" | "prghTotalPressure"))
            {
                BcBoundaryKind::PressureInlet
            } else {
                BcBoundaryKind::VelocityInlet
            }
        }
        _ => BcBoundaryKind::Wall,
    }
}

fn defaultAlphatWallType(isCompressible: bool, jayatilleke: bool) -> &'static str {
    if isCompressible {
        if jayatilleke {
            "compressible::alphatJayatillekeWallFunction"
        } else {
            "compressible::alphatWallFunction"
        }
    } else {
        "alphatJayatillekeWallFunction"
    }
}

fn applyWallFunctionPreset(
    preset: WallFunctionPreset,
    turbFamily: TurbFamily,
    ks: f64,
    cs: f64,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
) {
    let nutBc = match preset {
        WallFunctionPreset::Standard => "nutkWallFunction",
        WallFunctionPreset::LowRe => "nutLowReWallFunction",
        WallFunctionPreset::Spalding => "nutUSpaldingWallFunction",
        WallFunctionPreset::RoughWall => "nutkRoughWallFunction",
    };
    let mut nP = BTreeMap::new();
    if preset == WallFunctionPreset::RoughWall {
        nP.insert("Ks".into(), BcParamValue::Scalar(ks.max(0.0)));
        nP.insert("Cs".into(), BcParamValue::Scalar(cs.clamp(0.5, 1.0)));
    }
    nP.insert("value".into(), BcParamValue::Scalar(0.0));
    fieldBcs.insert("nut".into(), FieldBcConfig { bcType: nutBc.into(), params: nP });

    match turbFamily {
        TurbFamily::KEpsilon | TurbFamily::KOmega => {
            let (f2, wf2) = if turbFamily == TurbFamily::KOmega {
                ("omega", "omegaWallFunction")
            } else {
                ("epsilon", "epsilonWallFunction")
            };
            let mut t2P = BTreeMap::new();
            t2P.insert("value".into(), BcParamValue::Scalar(0.1));
            fieldBcs.insert(f2.into(), FieldBcConfig { bcType: wf2.into(), params: t2P });
            let (kBc, kInit) = if preset == WallFunctionPreset::LowRe {
                ("kLowReWallFunction", 1e-6)
            } else {
                ("kqRWallFunction", 0.01)
            };
            let mut kP = BTreeMap::new();
            kP.insert("value".into(), BcParamValue::Scalar(kInit));
            fieldBcs.insert("k".into(), FieldBcConfig { bcType: kBc.into(), params: kP });
        }
        TurbFamily::SpalartAllmaras => {
            let mut sP = BTreeMap::new();
            sP.insert("value".into(), BcParamValue::Scalar(0.0));
            fieldBcs.insert("nuTilda".into(), FieldBcConfig { bcType: "fixedValue".into(), params: sP });
        }
        TurbFamily::Les { hasK: true } => {
            let mut kP = BTreeMap::new();
            kP.insert("value".into(), BcParamValue::Scalar(1e-6));
            fieldBcs.insert("k".into(), FieldBcConfig { bcType: "kLowReWallFunction".into(), params: kP });
        }
        _ => {}
    }
}

fn applyConstraintKeyword(
    kw: &str,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    pField: &str,
    hasThermal: bool,
    hasVof: bool,
    turbFamily: TurbFamily,
) {
    fieldBcs.clear();
    let mut fids: Vec<&str> = vec!["U", pField];
    if hasThermal {
        fids.push("T");
        fids.push("alphat");
    }
    if hasVof {
        fids.push("alpha.water");
    }
    match turbFamily {
        TurbFamily::KEpsilon => fids.extend(["k", "epsilon", "nut"]),
        TurbFamily::KOmega => fids.extend(["k", "omega", "nut"]),
        TurbFamily::SpalartAllmaras => fids.extend(["nuTilda", "nut"]),
        TurbFamily::Les { hasK } => {
            if hasK {
                fids.push("k");
            }
            fids.push("nut");
        }
        TurbFamily::Laminar => {}
    }
    for fid in fids {
        fieldBcs.insert(fid.into(), FieldBcConfig { bcType: kw.into(), params: BTreeMap::new() });
    }
}

pub fn applyBoundaryKindPresetForSetup(
    kind: BcBoundaryKind,
    roleId: &mut String,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    setup: &PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
) {
    let solver = schema.solver(&setup.solverId);
    let pField = solver.map(|s| s.pressureField.as_str()).unwrap_or("p");
    let isCompressible = solver.is_some_and(|s| s.requiresThermo || s.pressureMode != "kinematic");
    let hasThermal = solver.is_some_and(|s| s.requiresEnergy) || setup.initialFields.contains_key("T");
    let hasVof = solver.is_some_and(|s| s.requiresVof) || setup.initialFields.contains_key("alpha.water");
    let activeFields = schema.resolveActiveFields(&setup.solverId, &setup.turbulenceId);
    let turbFamily = resolveTurbFamily(setup, &activeFields);
    let rhoDefault = schema
        .material(&setup.materialId)
        .map(|m| m.rho)
        .unwrap_or(1.225)
        .max(0.01);
    let tempDefault = setup
        .initialFields
        .get("T")
        .and_then(|v| match v {
            BcParamValue::Scalar(x) => Some(*x),
            _ => None,
        })
        .unwrap_or_else(|| if setup.operatingTempK > 0.0 { setup.operatingTempK } else { 300.0 })
        .max(1.0);
    applyBoundaryKindDefaults(
        kind,
        roleId,
        fieldBcs,
        pField,
        hasThermal,
        hasVof,
        turbFamily,
        isCompressible,
        rhoDefault,
        tempDefault,
    );
}

#[allow(clippy::too_many_arguments)]
fn applyBoundaryKindDefaults(
    kind: BcBoundaryKind,
    roleId: &mut String,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    pField: &str,
    hasThermal: bool,
    hasVof: bool,
    turbFamily: TurbFamily,
    isCompressible: bool,
    rhoDefault: f64,
    tempDefault: f64,
) {
    *roleId = kind.roleId().to_string();
    fieldBcs.clear();
    let pRef = if isCompressible { 101325.0 } else { 0.0 };
    let pFlux = if pField == "p_rgh" {
        "fixedFluxPressure"
    } else {
        "zeroGradient"
    };

    if kind.isConstraint() {
        let kw = match kind {
            BcBoundaryKind::Symmetry => "symmetry",
            BcBoundaryKind::EmptyWedge => "empty",
            BcBoundaryKind::CyclicAmi => "cyclicAMI",
            _ => "symmetry",
        };
        applyConstraintKeyword(kw, fieldBcs, pField, hasThermal, hasVof, turbFamily);
        return;
    }

    let insertFluxP = |bcs: &mut BTreeMap<String, FieldBcConfig>| {
        let mut pP = BTreeMap::new();
        if pFlux == "fixedFluxPressure" {
            pP.insert("value".into(), BcParamValue::Scalar(pRef));
        }
        bcs.insert(pField.into(), FieldBcConfig { bcType: pFlux.into(), params: pP });
    };

    let insertInletThermalVof = |bcs: &mut BTreeMap<String, FieldBcConfig>| {
        if hasThermal {
            let mut tP = BTreeMap::new();
            tP.insert("value".into(), BcParamValue::Scalar(tempDefault));
            bcs.insert("T".into(), FieldBcConfig { bcType: "fixedValue".into(), params: tP });
            let mut aP = BTreeMap::new();
            aP.insert("value".into(), BcParamValue::Scalar(0.0));
            bcs.insert("alphat".into(), FieldBcConfig { bcType: "calculated".into(), params: aP });
        }
        if hasVof {
            let mut vP = BTreeMap::new();
            vP.insert("value".into(), BcParamValue::Scalar(0.0));
            bcs.insert("alpha.water".into(), FieldBcConfig { bcType: "fixedValue".into(), params: vP });
        }
    };

    match kind {
        BcBoundaryKind::VelocityInlet => {
            let mut uP = BTreeMap::new();
            uP.insert("speed".into(), BcParamValue::Scalar(1.0));
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "surfaceNormalFixedValue".into(), params: uP });
            insertFluxP(fieldBcs);
            insertInletThermalVof(fieldBcs);
        }
        BcBoundaryKind::FlowRateInlet => {
            let mut uP = BTreeMap::new();
            uP.insert("rateMode".into(), BcParamValue::Text("massFlowRate".into()));
            uP.insert("massFlowRate".into(), BcParamValue::Scalar(0.5));
            uP.insert("rho".into(), BcParamValue::Text("rho".into()));
            uP.insert("rhoInlet".into(), BcParamValue::Scalar(rhoDefault));
            uP.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "flowRateInletVelocity".into(), params: uP });
            insertFluxP(fieldBcs);
            insertInletThermalVof(fieldBcs);
        }
        BcBoundaryKind::PressureInlet => {
            let mut uP = BTreeMap::new();
            uP.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "pressureInletVelocity".into(), params: uP });
            let pBc = if pField == "p_rgh" { "prghTotalPressure" } else { "totalPressure" };
            let mut pP = BTreeMap::new();
            pP.insert("p0".into(), BcParamValue::Scalar(pRef));
            pP.insert("value".into(), BcParamValue::Scalar(pRef));
            fieldBcs.insert(pField.into(), FieldBcConfig { bcType: pBc.into(), params: pP });
            insertInletThermalVof(fieldBcs);
        }
        BcBoundaryKind::PressureOutlet => {
            let mut uP = BTreeMap::new();
            uP.insert("inletValue".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
            uP.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "inletOutlet".into(), params: uP });
            let mut pP = BTreeMap::new();
            pP.insert("value".into(), BcParamValue::Scalar(pRef));
            fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "fixedValue".into(), params: pP });
            if hasThermal {
                let mut tP = BTreeMap::new();
                tP.insert("inletValue".into(), BcParamValue::Scalar(tempDefault));
                tP.insert("value".into(), BcParamValue::Scalar(tempDefault));
                fieldBcs.insert("T".into(), FieldBcConfig { bcType: "inletOutlet".into(), params: tP });
                let mut aP = BTreeMap::new();
                aP.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert("alphat".into(), FieldBcConfig { bcType: "calculated".into(), params: aP });
            }
            if hasVof {
                let mut vP = BTreeMap::new();
                vP.insert("inletValue".into(), BcParamValue::Scalar(0.0));
                vP.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "inletOutlet".into(), params: vP });
            }
        }
        BcBoundaryKind::FlowRateOutlet => {
            let mut uP = BTreeMap::new();
            uP.insert("rateMode".into(), BcParamValue::Text("massFlowRate".into()));
            uP.insert("massFlowRate".into(), BcParamValue::Scalar(0.5));
            uP.insert("rho".into(), BcParamValue::Text("rho".into()));
            uP.insert("rhoOutlet".into(), BcParamValue::Scalar(rhoDefault));
            uP.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "flowRateOutletVelocity".into(), params: uP });
            fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            if hasThermal {
                fieldBcs.insert("T".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            }
            if hasVof {
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            }
        }
        BcBoundaryKind::Outflow => {
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            if hasThermal {
                fieldBcs.insert("T".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            }
            if hasVof {
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            }
            match turbFamily {
                TurbFamily::KEpsilon => {
                    fieldBcs.insert("k".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
                    fieldBcs.insert("epsilon".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
                }
                TurbFamily::KOmega => {
                    fieldBcs.insert("k".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
                    fieldBcs.insert("omega".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
                }
                TurbFamily::SpalartAllmaras => {
                    fieldBcs.insert("nuTilda".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
                }
                _ => {}
            }
        }
        BcBoundaryKind::OpenAtmosphere => {
            let mut uP = BTreeMap::new();
            uP.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "pressureInletOutletVelocity".into(), params: uP });
            let pBc = if pField == "p_rgh" { "prghTotalPressure" } else { "totalPressure" };
            let mut pP = BTreeMap::new();
            pP.insert("p0".into(), BcParamValue::Scalar(pRef));
            pP.insert("value".into(), BcParamValue::Scalar(pRef));
            fieldBcs.insert(pField.into(), FieldBcConfig { bcType: pBc.into(), params: pP });
            if hasThermal {
                let mut tP = BTreeMap::new();
                tP.insert("inletValue".into(), BcParamValue::Scalar(tempDefault));
                tP.insert("value".into(), BcParamValue::Scalar(tempDefault));
                fieldBcs.insert("T".into(), FieldBcConfig { bcType: "inletOutlet".into(), params: tP });
            }
            if hasVof {
                let mut vP = BTreeMap::new();
                vP.insert("inletValue".into(), BcParamValue::Scalar(0.0));
                vP.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "inletOutlet".into(), params: vP });
            }
        }
        BcBoundaryKind::Freestream => {
            let mut uP = BTreeMap::new();
            uP.insert("freestreamValue".into(), BcParamValue::Vector3([10.0, 0.0, 0.0]));
            uP.insert("value".into(), BcParamValue::Vector3([10.0, 0.0, 0.0]));
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "freestreamVelocity".into(), params: uP });
            let mut pP = BTreeMap::new();
            pP.insert("freestreamValue".into(), BcParamValue::Scalar(pRef));
            pP.insert("value".into(), BcParamValue::Scalar(pRef));
            fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "freestreamPressure".into(), params: pP });
            if hasThermal {
                let mut tP = BTreeMap::new();
                tP.insert("freestreamValue".into(), BcParamValue::Scalar(tempDefault));
                tP.insert("value".into(), BcParamValue::Scalar(tempDefault));
                fieldBcs.insert("T".into(), FieldBcConfig { bcType: "freestream".into(), params: tP });
            }
        }
        BcBoundaryKind::Wall => {
            fieldBcs.insert("U".into(), FieldBcConfig { bcType: "noSlip".into(), params: BTreeMap::new() });
            insertFluxP(fieldBcs);
            if hasThermal {
                fieldBcs.insert("T".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
                let mut aP = BTreeMap::new();
                aP.insert("Prt".into(), BcParamValue::Scalar(0.85));
                aP.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert(
                    "alphat".into(),
                    FieldBcConfig {
                        bcType: defaultAlphatWallType(isCompressible, false).into(),
                        params: aP,
                    },
                );
            }
            if hasVof {
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            }
            if turbFamily != TurbFamily::Laminar {
                applyWallFunctionPreset(WallFunctionPreset::Standard, turbFamily, 0.0, 0.5, fieldBcs);
            }
        }
        _ => {}
    }
}

struct PatchView {
    name: String,
    kind: BcBoundaryKind,
    color: [u8; 4],
    summary: String,
    nFaces: u64,
    areaM2: f64,
    fromMesh: bool,
    idx: usize,
}

#[allow(clippy::too_many_arguments)]
pub fn showBoundaryConditionsPopup(
    ctx: &egui::Context,
    tokens: Tokens,
    state: &mut BcPopupState,
    meshObject: Option<&mut MeshObjectState>,
    namedGroups: &mut [NamedPatchGroup],
    setup: &mut PhysicsSetupState,
    schema: &PhysicsSchemaRegistry,
    hasCaseDir: bool,
    solverRunning: bool,
    forceFront: bool,
) -> BcPopupEvents {
    let mut events = BcPopupEvents::default();
    if !state.open {
        return events;
    }

    let activeFields = schema.resolveActiveFields(&setup.solverId, &setup.turbulenceId);
    let activeSolver = schema.solver(&setup.solverId);
    let pField = activeSolver.map(|s| s.pressureField.as_str()).unwrap_or("p");
    let isThermophysical = activeSolver.is_some_and(|s| s.requiresThermo);
    let isCompressible = activeSolver
        .is_some_and(|s| s.requiresThermo || s.pressureMode != "kinematic");
    let hasThermal = activeSolver.is_some_and(|s| s.requiresEnergy)
        || activeFields.iter().any(|f| f.id == "T")
        || setup.initialFields.contains_key("T");
    let hasVof = activeSolver.is_some_and(|s| s.requiresVof)
        || activeFields.iter().any(|f| f.id == "alpha.water");
    let turbFamily = resolveTurbFamily(setup, &activeFields);
    let rhoDefault = schema
        .material(&setup.materialId)
        .map(|m| m.evaluateAtTemp(setup.operatingTempK).rho)
        .unwrap_or(1.204);
    let tempDefault = if setup.operatingTempK > 0.0 {
        setup.operatingTempK
    } else {
        300.0
    };

    let mut meshObjOpt = meshObject;
    let useMesh = meshObjOpt.as_deref().is_some_and(|mo| !mo.patches.is_empty());

    let mut patchList: Vec<PatchView> = Vec::new();
    if useMesh {
        if let Some(mo) = meshObjOpt.as_deref() {
            for (idx, mp) in mo.patches.iter().enumerate() {
                if !mp.suppressed && schema.role(&mp.roleId).map(|r| r.isBoundary).unwrap_or(true) {
                    let kind = classifyBoundaryKind(&mp.roleId, &mp.fieldBcs, pField);
                    let summary = summarizePatchBcCompact(&mp.roleId, &mp.fieldBcs, pField, hasThermal, hasVof);
                    patchList.push(PatchView {
                        name: mp.name.clone(),
                        kind,
                        color: mp.color,
                        summary,
                        nFaces: mp.nMeshFaces,
                        areaM2: mp.areaM2.unwrap_or(0.0),
                        fromMesh: true,
                        idx,
                    });
                }
            }
        }
    } else {
        for (idx, g) in namedGroups.iter().enumerate() {
            if !g.suppressed && schema.role(&g.roleId).is_some_and(|r| r.isBoundary) {
                let kind = classifyBoundaryKind(&g.roleId, &g.fieldBcs, pField);
                let summary = summarizePatchBcCompact(&g.roleId, &g.fieldBcs, pField, hasThermal, hasVof);
                patchList.push(PatchView {
                    name: g.name.clone(),
                    kind,
                    color: g.color,
                    summary,
                    nFaces: g.faceIds.len() as u64,
                    areaM2: 0.0,
                    fromMesh: false,
                    idx,
                });
            }
        }
    }

    if state.selectedPatchName.is_empty() || !patchList.iter().any(|p| p.name == state.selectedPatchName) {
        if let Some(first) = patchList.first() {
            state.selectedPatchName = first.name.clone();
            state.rawDraftKey.clear();
        }
    }


    let filterLow = state.filterText.trim().to_ascii_lowercase();
    let mut orderedVisibleNames: Vec<String> = Vec::new();
    for catIdx in 0..5 {
        for pv in &patchList {
            if pv.kind.categoryIndex() == catIdx
                && (filterLow.is_empty() || pv.name.to_ascii_lowercase().contains(&filterLow))
            {
                orderedVisibleNames.push(pv.name.clone());
            }
        }
    }
    if !orderedVisibleNames.is_empty() && !ctx.egui_wants_keyboard_input() {
        let up = ctx.input(|i| i.key_pressed(egui::Key::ArrowUp));
        let dn = ctx.input(|i| i.key_pressed(egui::Key::ArrowDown));
        if up || dn {
            let curPos = orderedVisibleNames
                .iter()
                .position(|n| n == &state.selectedPatchName)
                .unwrap_or(0);
            let nextPos = if up {
                curPos.saturating_sub(1)
            } else {
                (curPos + 1).min(orderedVisibleNames.len() - 1)
            };
            if nextPos != curPos {
                state.selectedPatchName = orderedVisibleNames[nextPos].clone();
                state.rawDraftKey.clear();
            }
        }
    }

    let allPatchNames: Vec<String> = patchList.iter().map(|p| p.name.clone()).collect();
    let subtitle = format!(
        "{} \u{00B7} {} \u{00B7} {} patches",
        setup.solverId, setup.turbulenceId, patchList.len()
    );
    let m = UiMetrics::forCtx(ctx, UiDensity::Form);
    let screen = ctx.content_rect();
    let dlgW = (screen.width() * 0.66).clamp(m.ctrlH * 26.0, m.ctrlH * 38.0);
    let dlgH = (screen.height() * 0.56).clamp(m.ctrlH * 14.0, m.ctrlH * 22.0);
    let totalLintErrors: usize = state.fieldLintErrors.values().map(Vec::len).sum();
    let hasLintErr = totalLintErrors > 0;
    let disabledReason = if !hasCaseDir {
        Some("Open a case directory first to write 0/ field files.")
    } else if solverRunning {
        Some("Stop the running solver before overwriting 0/ boundary conditions.")
    } else if hasLintErr {
        Some("Fix OpenFOAM syntax errors in OpenFOAM Dict before applying.")
    } else {
        None
    };
    let footerActs = [DialogFooterAction {
        label: "Copy...",
        icon: Some(SvgIcon::Layers),
        enabled: patchList.len() >= 2,
        tip: "",
        disabledTip: None,
    }];

    let cfg = DialogShellConfig {
        subtitle: Some(&subtitle),
        width: dlgW,
        maxBodyHeight: dlgH,
        mode: DialogMode::FloatingHud,
        allowPopout: false,
        showFooter: true,
        primaryLabel: "Apply to 0/",
        primaryIcon: Some(SvgIcon::Save),
        primaryDisabled: !hasCaseDir || solverRunning || hasLintErr,
        primaryDisabledReason: disabledReason,
        cancelLabel: "Close",
        showCancel: true,
        footerActions: &footerActs,
        forceFront,
        resizable: false,
        guideKey: Some("physics.bc.dialog"),
        disableBodyScroll: true,
        ..DialogShellConfig::floating(
            "ffBoundaryConditionsPopup",
            "Boundary Conditions Setup",
            SvgIcon::Wind,
        )
    };

    let outcome = if patchList.is_empty() {
        DialogShell::show(ctx, tokens, &cfg, |ui| {
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Info,
                "No boundary patches found",
                Some("Import geometry or load a mesh first."),
            );
        })
    } else {
        DialogShell::showMasterDetail(
            ctx,
            tokens,
            &cfg,
            0.36,
            state,
            |ui, state, leftW, bodyH| {
                uiKit::row(ui, UiDensity::Inline, |ui, im| {
                    uiKit::textInput(ui, tokens, im, &mut state.filterText, leftW, "Filter patches...");
                });
                ui.add_space(m.gapY * 0.4);

                let listH = (bodyH - m.ctrlH * 1.5).max(m.ctrlH * 7.5);
                let catNames = ["Inlets", "Outlets", "Open / Far-Field", "Walls", "Constraints & Interfaces"];

                egui::ScrollArea::vertical()
                    .id_salt("ffBcPopupPatchList")
                    .max_height(listH)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(leftW);
                        for (catIdx, catTitle) in catNames.iter().enumerate() {
                            let catPatches: Vec<&PatchView> = patchList
                                .iter()
                                .filter(|pv| {
                                    pv.kind.categoryIndex() == catIdx
                                        && (filterLow.is_empty()
                                            || pv.name.to_ascii_lowercase().contains(&filterLow))
                                })
                                .collect();
                            if catPatches.is_empty() {
                                continue;
                            }
                            let mut isOpen = !state.collapsedGroups[catIdx];
                            uiKit::collapsibleGroupHeader(ui, tokens, m, &mut isOpen, catTitle, catPatches.len());
                            state.collapsedGroups[catIdx] = !isOpen;
                            if isOpen {
                                for pv in catPatches {
                                    let isSel = state.selectedPatchName == pv.name;
                                    let pCol = crate::ui::theme::rgbBytes(pv.color);
                                    let mut clickedRow = false;
                                    uiKit::row(ui, UiDensity::Inline, |ui, im| {
                                        if uiKit::patchListRow(ui, tokens, im, isSel, pCol, &pv.name, &pv.summary)
                                            .clicked()
                                        {
                                            clickedRow = true;
                                        }
                                    });
                                    if clickedRow {
                                        state.selectedPatchName = pv.name.clone();
                                        state.rawDraftKey.clear();
                                        state.fieldDrafts.clear();
                                        state.fieldLintErrors.clear();
                                    }
                                }
                            }
                            ui.add_space(m.gapY * 0.3);
                        }
                    });
            },
            |ui, state, _rightW, bodyH| {
                let Some(selPv) = patchList.iter().find(|p| p.name == state.selectedPatchName) else {
                    return;
                };
                let patchIdx = selPv.idx;
                let fromMesh = selPv.fromMesh;
                let patchName = selPv.name.clone();
                let patchColor = crate::ui::theme::rgbBytes(selPv.color);
                let metaChip = if selPv.areaM2 > 0.0 {
                    format!("{} faces \u{00B7} {:.3} m\u{00B2}", selPv.nFaces, selPv.areaM2)
                } else {
                    format!("{} faces", selPv.nFaces)
                };

                let (roleIdRef, fieldBcsRef, patchTypeRef): (
                    &mut String,
                    &mut BTreeMap<String, FieldBcConfig>,
                    Option<&mut String>,
                ) = if fromMesh {
                    let mp = &mut meshObjOpt.as_deref_mut().unwrap().patches[patchIdx];
                    (&mut mp.roleId, &mut mp.fieldBcs, Some(&mut mp.patchType))
                } else {
                    let ng = &mut namedGroups[patchIdx];
                    (&mut ng.roleId, &mut ng.fieldBcs, None)
                };

                let mut curKind = classifyBoundaryKind(roleIdRef, fieldBcsRef, pField);
                let mut kindChanged = false;
                uiKit::card(ui, tokens, |ui| {
                    uiKit::splitRow(
                        ui,
                        UiDensity::Form,
                        |ui, fm| {
                            uiKit::colorDot(ui, fm, patchColor, false);
                            uiKit::marqueeLabel(
                                ui,
                                tokens,
                                fm,
                                &patchName,
                                tokens.textPrimary,
                                true,
                                fm.ctrlH * 6.5,
                                false,
                            );
                            if let Some(nextKind) = uiKit::enumDropdown(
                                ui,
                                tokens,
                                fm,
                                ("bcPopupKindDd", &patchName),
                                curKind,
                                &BcBoundaryKind::ALL,
                                BcBoundaryKind::label,
                                DropdownWidth::FitContent { maxW: fm.ctrlH * 9.5 },
                            ) && nextKind != curKind
                            {
                                curKind = nextKind;
                                kindChanged = true;
                            }
                        },
                        |ui, fm| {
                            uiKit::chip(ui, tokens, fm, &metaChip, ChipTone::Muted);
                        },
                    );
                });

                if kindChanged {
                    applyBoundaryKindDefaults(
                        curKind,
                        roleIdRef,
                        fieldBcsRef,
                        pField,
                        hasThermal,
                        hasVof,
                        turbFamily,
                        isCompressible,
                        rhoDefault,
                        tempDefault,
                    );
                    if let Some(pt) = patchTypeRef {
                        *pt = freeFOAMProtocol::expectedPolyMeshPatchType(roleIdRef, fieldBcsRef).to_string();
                    }
                    state.rawDraftKey.clear();
                    events.physicsChanged = true;
                    events.paletteChanged = true;
                }

                ui.add_space(m.gapY * 0.5);

                let mut tabs: Vec<(BcPhysicsTab, &'static str)> = Vec::new();
                if curKind.isConstraint() {
                    tabs.push((BcPhysicsTab::Flow, "Constraint"));
                } else {
                    tabs.push((BcPhysicsTab::Flow, "Flow"));
                    if hasThermal {
                        tabs.push((BcPhysicsTab::Thermal, "Thermal"));
                    }
                    if turbFamily != TurbFamily::Laminar {
                        let turbLbl = if curKind == BcBoundaryKind::Wall {
                            "Wall Functions"
                        } else {
                            "Turbulence"
                        };
                        tabs.push((BcPhysicsTab::Turbulence, turbLbl));
                    }
                    if hasVof {
                        tabs.push((BcPhysicsTab::PhaseVof, "Phase (VOF)"));
                    }
                }
                tabs.push((BcPhysicsTab::OpenFoamDict, "OpenFOAM Dict"));

                if !tabs.iter().any(|(t, _)| *t == state.activeTab) {
                    state.activeTab = tabs[0].0;
                }

                let prevTab = state.activeTab;
                uiKit::row(ui, UiDensity::Form, |ui, fm| {
                    uiKit::segmentedTabs(ui, tokens, fm, &tabs, &mut state.activeTab, false);
                });
                if state.activeTab != prevTab {
                    state.rawDraftKey.clear();
                }

                ui.add_space(m.gapY * 0.5);

                let innerH = (bodyH - m.ctrlH * 3.9).max(m.ctrlH * 6.5);
                match state.activeTab {
                    BcPhysicsTab::Flow => {
                        egui::ScrollArea::vertical()
                            .id_salt(("ffBcFlowScroll", &patchName))
                            .max_height(innerH)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                uiKit::card(ui, tokens, |ui| {
                                    renderFlowTab(
                                        ui,
                                        tokens,
                                        m,
                                        &patchName,
                                        curKind,
                                        pField,
                                        isCompressible,
                                        hasThermal,
                                        hasVof,
                                        turbFamily,
                                        rhoDefault,
                                        &allPatchNames,
                                        fieldBcsRef,
                                        &mut events,
                                        &mut state.rawDraftKey,
                                    );
                                });
                            });
                    }
                    BcPhysicsTab::Thermal => {
                        egui::ScrollArea::vertical()
                            .id_salt(("ffBcThermalScroll", &patchName))
                            .max_height(innerH)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                uiKit::card(ui, tokens, |ui| {
                                    renderThermalTab(
                                        ui,
                                        tokens,
                                        m,
                                        &patchName,
                                        curKind,
                                        isCompressible,
                                        isThermophysical,
                                        tempDefault,
                                        fieldBcsRef,
                                        &mut events,
                                        &mut state.rawDraftKey,
                                    );
                                });
                            });
                    }
                    BcPhysicsTab::Turbulence => {
                        egui::ScrollArea::vertical()
                            .id_salt(("ffBcTurbScroll", &patchName))
                            .max_height(innerH)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                uiKit::card(ui, tokens, |ui| {
                                    if curKind == BcBoundaryKind::Wall {
                                        renderWallFunctionsTab(
                                            ui,
                                            tokens,
                                            m,
                                            &patchName,
                                            turbFamily,
                                            hasThermal,
                                            isCompressible,
                                            fieldBcsRef,
                                            &mut events,
                                            &mut state.rawDraftKey,
                                        );
                                    } else {
                                        renderTurbulenceTab(
                                            ui,
                                            tokens,
                                            m,
                                            &patchName,
                                            turbFamily,
                                            fieldBcsRef,
                                            &mut events,
                                            &mut state.rawDraftKey,
                                        );
                                    }
                                });
                            });
                    }
                    BcPhysicsTab::PhaseVof => {
                        egui::ScrollArea::vertical()
                            .id_salt(("ffBcVofScroll", &patchName))
                            .max_height(innerH)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                uiKit::card(ui, tokens, |ui| {
                                    renderVofTab(
                                        ui,
                                        tokens,
                                        m,
                                        &patchName,
                                        curKind,
                                        fieldBcsRef,
                                        &mut events,
                                        &mut state.rawDraftKey,
                                    );
                                });
                            });
                    }
                    BcPhysicsTab::OpenFoamDict => {
                        renderBcDictTab(
                            ui,
                            tokens,
                            m,
                            innerH,
                            &patchName,
                            roleIdRef,
                            &activeFields,
                            isCompressible,
                            rhoDefault,
                            &setup.turbulenceId,
                            schema,
                            fieldBcsRef,
                            state,
                            &mut events,
                        );
                    }
                }
            },
        )
    };

    match outcome {
        DialogOutcome::Apply => {
            events.applyToDisk = true;
        }
        DialogOutcome::FooterAction(0) => {
            state.copyDlgOpen = true;
            state.copySrcPatch = state.selectedPatchName.clone();
            state.copyDstPatches.clear();
            state.copyLastDst = None;
        }
        DialogOutcome::Cancel | DialogOutcome::Closed => {
            state.open = false;
            state.copyDlgOpen = false;
        }
        _ => {}
    }

    if state.copyDlgOpen {
        showCopyConditionsDialog(
            ctx,
            tokens,
            state,
            &patchList,
            useMesh,
            meshObjOpt.as_deref_mut(),
            namedGroups,
            &mut events,
        );
    }

    events
}

#[allow(clippy::too_many_arguments)]
fn renderFlowTab(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    patchName: &str,
    kind: BcBoundaryKind,
    pField: &str,
    isCompressible: bool,
    hasThermal: bool,
    hasVof: bool,
    turbFamily: TurbFamily,
    rhoDefault: f64,
    allPatchNames: &[String],
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    events: &mut BcPopupEvents,
    rawDraftKey: &mut String,
) {
    let mut changed = false;
    let pUnit = if isCompressible { "Pa" } else { "m\u{00B2}/s\u{00B2}" };
    let pDef = if isCompressible { 101325.0 } else { 0.0 };

    match kind {
        BcBoundaryKind::Symmetry | BcBoundaryKind::EmptyWedge | BcBoundaryKind::CyclicAmi => {
            let curKw = fieldBcs
                .get("U")
                .map(|c| c.bcType.as_str())
                .unwrap_or("symmetry");
            let opts: &[&str] = match kind {
                BcBoundaryKind::Symmetry => &["symmetry", "symmetryPlane"],
                BcBoundaryKind::EmptyWedge => &["empty", "wedge"],
                BcBoundaryKind::CyclicAmi => &["cyclicAMI", "cyclic", "cyclicACMI"],
                _ => &["symmetry"],
            };
            let mut nextKw: Option<String> = None;
            uiKit::formGrid(ui, &format!("bcConstraint_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Constraint Keyword", "physics.bc.kind", |ui, fm| {
                    if let Some(picked) = uiKit::strDropdown(
                        ui,
                        tokens,
                        fm,
                        ("bcConstraintDd", patchName),
                        curKw,
                        opts,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 8.0 },
                    ) && picked != curKw
                    {
                        nextKw = Some(picked.to_string());
                    }
                });
            });
            if let Some(kw) = nextKw {
                applyConstraintKeyword(&kw, fieldBcs, pField, hasThermal, hasVof, turbFamily);
                changed = true;
            }
            ui.add_space(m.gapY * 0.4);
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Info,
                kind.label(),
                Some("Applies identical geometric constraint keyword across all active 0/* fields. Must match constant/polyMesh/boundary type."),
            );
        }
        BcBoundaryKind::VelocityInlet => {
            uiKit::rowLabel(ui, tokens, m, "Velocity Specification", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let curU = fieldBcs.get("U").cloned();
            let mut specMode = match curU.as_ref().map(|c| c.bcType.as_str()) {
                Some("fixedValue" | "fixedValueVector") => VelocitySpecMode::Components,
                Some("cylindricalInletVelocity") => VelocitySpecMode::CylindricalSwirl,
                _ => VelocitySpecMode::Normal,
            };
            let mut spd = curU
                .as_ref()
                .and_then(|c| {
                    c.params
                        .get("speed")
                        .and_then(|v| v.asF64())
                        .or_else(|| c.params.get("refValue").and_then(|v| v.asF64()).map(|n| n.abs()))
                })
                .unwrap_or(1.0);
            let mut vec = curU
                .as_ref()
                .and_then(|c| c.params.get("value").and_then(|v| v.asVec3()))
                .unwrap_or([1.0, 0.0, 0.0]);
            let mut origin = curU.as_ref().and_then(|c| c.params.get("origin").and_then(|v| v.asVec3())).unwrap_or([0.0, 0.0, 0.0]);
            let mut axis = curU.as_ref().and_then(|c| c.params.get("axis").and_then(|v| v.asVec3())).unwrap_or([0.0, 0.0, 1.0]);
            let mut axialV = curU.as_ref().and_then(|c| c.params.get("axialVelocity").and_then(|v| v.asF64())).unwrap_or(1.0);
            let mut radialV = curU.as_ref().and_then(|c| c.params.get("radialVelocity").and_then(|v| v.asF64())).unwrap_or(0.0);
            let mut rpm = curU.as_ref().and_then(|c| c.params.get("rpm").and_then(|v| v.asF64())).unwrap_or(100.0);

            uiKit::formGrid(ui, &format!("bcFlowVel_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Method", "physics.bc.velocity", |ui, fm| {
                    if let Some(nextMode) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        ("bcVelSpecDd", patchName),
                        specMode,
                        &VelocitySpecMode::ALL,
                        VelocitySpecMode::label,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 10.5 },
                    ) && nextMode != specMode
                    {
                        specMode = nextMode;
                        changed = true;
                    }
                });
                match specMode {
                    VelocitySpecMode::Normal => {
                        if uiKit::formRowF64(ui, tokens, "Velocity Magnitude", &mut spd, 0.1, 0.0..=1e5, "m/s", "physics.bc.velocity") {
                            changed = true;
                        }
                    }
                    VelocitySpecMode::Components => {
                        uiKit::formRow(ui, tokens, "Velocity Vector", "physics.bc.velocity", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut vec, 0.1, -1e5..=1e5, "m/s", 2) {
                                changed = true;
                            }
                        });
                    }
                    VelocitySpecMode::CylindricalSwirl => {
                        uiKit::formRow(ui, tokens, "Axis Origin", "physics.bc.velocity", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut origin, 0.01, -1e5..=1e5, "m", 3) {
                                changed = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Axis Direction", "physics.bc.velocity", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut axis, 0.1, -1.0..=1.0, "", 2) {
                                changed = true;
                            }
                        });
                        if uiKit::formRowF64(ui, tokens, "Axial Velocity", &mut axialV, 0.1, -1e5..=1e5, "m/s", "physics.bc.velocity") {
                            changed = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Radial Velocity", &mut radialV, 0.1, -1e5..=1e5, "m/s", "physics.bc.velocity") {
                            changed = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Swirl Speed", &mut rpm, 10.0, -1e6..=1e6, "rpm", "physics.bc.velocity") {
                            changed = true;
                        }
                    }
                }
            });
            if changed {
                match specMode {
                    VelocitySpecMode::Normal => {
                        let mut np = BTreeMap::new();
                        np.insert("speed".into(), BcParamValue::Scalar(spd));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "surfaceNormalFixedValue".into(), params: np });
                    }
                    VelocitySpecMode::Components => {
                        let mut np = BTreeMap::new();
                        np.insert("value".into(), BcParamValue::Vector3(vec));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "fixedValue".into(), params: np });
                    }
                    VelocitySpecMode::CylindricalSwirl => {
                        let mut np = BTreeMap::new();
                        np.insert("origin".into(), BcParamValue::Vector3(origin));
                        np.insert("axis".into(), BcParamValue::Vector3(axis));
                        np.insert("axialVelocity".into(), BcParamValue::Scalar(axialV));
                        np.insert("radialVelocity".into(), BcParamValue::Scalar(radialV));
                        np.insert("rpm".into(), BcParamValue::Scalar(rpm));
                        np.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "cylindricalInletVelocity".into(), params: np });
                    }
                }
            }
        }
        BcBoundaryKind::FlowRateInlet => {
            uiKit::rowLabel(ui, tokens, m, "Flow-Rate Inlet (flowRateInletVelocity)", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let curU = fieldBcs.get("U").cloned();
            let params = curU.as_ref().map(|c| c.params.clone()).unwrap_or_default();
            let mut mode = if curU.as_ref().is_some_and(|c| c.bcType == "swirlFlowRateInletVelocity") {
                FlowRateInletMode::SwirlFlowRate
            } else {
                let isMass = params
                    .get("rateMode")
                    .and_then(|v| v.asStr())
                    .map(|s| s == "massFlowRate")
                    .unwrap_or_else(|| params.contains_key("massFlowRate"));
                if isMass {
                    FlowRateInletMode::MassFlow
                } else {
                    FlowRateInletMode::VolumetricFlow
                }
            };
            let mut massVal = params
                .get("massFlowRate")
                .and_then(|v| v.asF64())
                .or_else(|| params.get("flowRate").and_then(|v| v.asF64()))
                .unwrap_or(0.5);
            let mut volVal = params
                .get("volumetricFlowRate")
                .and_then(|v| v.asF64())
                .or_else(|| params.get("flowRate").and_then(|v| v.asF64()))
                .unwrap_or(0.01);
            let mut rhoField = params.get("rho").and_then(|v| v.asStr()).unwrap_or("rho").to_string();
            let mut rhoInlet = params.get("rhoInlet").and_then(|v| v.asF64()).unwrap_or(rhoDefault);
            let mut extrap = params.get("extrapolateProfile").and_then(|v| v.asBool()).unwrap_or(false);
            let mut initVec = params.get("value").and_then(|v| v.asVec3()).unwrap_or([0.0, 0.0, 0.0]);
            let mut origin = params.get("origin").and_then(|v| v.asVec3()).unwrap_or([0.0, 0.0, 0.0]);
            let mut axis = params.get("axis").and_then(|v| v.asVec3()).unwrap_or([0.0, 0.0, 1.0]);
            let mut rpm = params.get("rpm").and_then(|v| v.asF64()).unwrap_or(100.0);

            uiKit::formGrid(ui, &format!("bcFlowRateIn_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Flow Mode", "physics.bc.flowRate", |ui, fm| {
                    if let Some(nextM) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        ("bcFlowRateInDd", patchName),
                        mode,
                        &FlowRateInletMode::ALL,
                        FlowRateInletMode::label,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 11.0 },
                    ) && nextM != mode
                    {
                        mode = nextM;
                        changed = true;
                    }
                });
                match mode {
                    FlowRateInletMode::MassFlow => {
                        if uiKit::formRowF64(ui, tokens, "Mass Flow Rate", &mut massVal, 0.01, 0.0..=1e6, "kg/s", "physics.bc.flowRate") {
                            changed = true;
                        }
                        uiKit::formRow(ui, tokens, "Density Field (rho)", "physics.bc.flowRate", |ui, fm| {
                            if uiKit::textInput(ui, tokens, fm, &mut rhoField, fm.ctrlH * 5.5, "rho").changed() {
                                changed = true;
                            }
                        });
                        if uiKit::formRowF64(ui, tokens, "Inlet Density (rhoInlet)", &mut rhoInlet, 0.01, 1e-4..=1e5, "kg/m\u{00B3}", "physics.bc.flowRate") {
                            changed = true;
                        }
                        if uiKit::formRowCheckbox(ui, tokens, "Extrapolate Profile", &mut extrap, "Extrapolate internal velocity profile") {
                            changed = true;
                        }
                    }
                    FlowRateInletMode::VolumetricFlow => {
                        if uiKit::formRowF64(ui, tokens, "Volumetric Flow Rate", &mut volVal, 0.001, 0.0..=1e6, "m\u{00B3}/s", "physics.bc.flowRate") {
                            changed = true;
                        }
                        if uiKit::formRowCheckbox(ui, tokens, "Extrapolate Profile", &mut extrap, "Extrapolate internal velocity profile") {
                            changed = true;
                        }
                    }
                    FlowRateInletMode::SwirlFlowRate => {
                        if uiKit::formRowF64(ui, tokens, "Volumetric Flow Rate", &mut volVal, 0.001, 0.0..=1e6, "m\u{00B3}/s", "physics.bc.flowRate") {
                            changed = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Swirl Speed", &mut rpm, 10.0, -1e6..=1e6, "rpm", "physics.bc.flowRate") {
                            changed = true;
                        }
                        uiKit::formRow(ui, tokens, "Axis Origin", "physics.bc.flowRate", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut origin, 0.01, -1e5..=1e5, "m", 3) {
                                changed = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Axis Direction", "physics.bc.flowRate", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut axis, 0.1, -1.0..=1.0, "", 2) {
                                changed = true;
                            }
                        });
                    }
                }
                uiKit::formRow(ui, tokens, "Initial Velocity", "physics.bc.flowRate", |ui, fm| {
                    if uiKit::vec3Input(ui, tokens, fm, &mut initVec, 0.1, -1e5..=1e5, "m/s", 2) {
                        changed = true;
                    }
                });
            });
            if changed {
                let mut np = BTreeMap::new();
                match mode {
                    FlowRateInletMode::MassFlow => {
                        np.insert("rateMode".into(), BcParamValue::Text("massFlowRate".into()));
                        np.insert("massFlowRate".into(), BcParamValue::Scalar(massVal));
                        np.insert("rho".into(), BcParamValue::Text(if rhoField.trim().is_empty() { "rho".into() } else { rhoField }));
                        np.insert("rhoInlet".into(), BcParamValue::Scalar(rhoInlet));
                        if extrap {
                            np.insert("extrapolateProfile".into(), BcParamValue::Bool(true));
                        }
                        np.insert("value".into(), BcParamValue::Vector3(initVec));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "flowRateInletVelocity".into(), params: np });
                    }
                    FlowRateInletMode::VolumetricFlow => {
                        np.insert("rateMode".into(), BcParamValue::Text("volumetricFlowRate".into()));
                        np.insert("volumetricFlowRate".into(), BcParamValue::Scalar(volVal));
                        if extrap {
                            np.insert("extrapolateProfile".into(), BcParamValue::Bool(true));
                        }
                        np.insert("value".into(), BcParamValue::Vector3(initVec));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "flowRateInletVelocity".into(), params: np });
                    }
                    FlowRateInletMode::SwirlFlowRate => {
                        np.insert("origin".into(), BcParamValue::Vector3(origin));
                        np.insert("axis".into(), BcParamValue::Vector3(axis));
                        np.insert("flowRate".into(), BcParamValue::Scalar(volVal));
                        np.insert("rpm".into(), BcParamValue::Scalar(rpm));
                        np.insert("value".into(), BcParamValue::Vector3(initVec));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "swirlFlowRateInletVelocity".into(), params: np });
                    }
                }
            }
        }
        BcBoundaryKind::PressureInlet => {
            uiKit::rowLabel(ui, tokens, m, "Total Pressure Inlet", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut directed = fieldBcs
                .get("U")
                .is_some_and(|c| c.bcType == "pressureDirectedInletVelocity");
            let mut inletDir = fieldBcs
                .get("U")
                .and_then(|c| c.params.get("inletDirection").and_then(|v| v.asVec3()))
                .unwrap_or([1.0, 0.0, 0.0]);
            let mut p0 = fieldBcs
                .get(pField)
                .and_then(|c| c.params.get("p0").or_else(|| c.params.get("value")).and_then(|v| v.asF64()))
                .unwrap_or(pDef);

            uiKit::formGrid(ui, &format!("bcFlowPIn_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Inlet Direction Mode", "physics.bc.pressure", |ui, fm| {
                    let prev = directed;
                    uiKit::segmentedTabs(
                        ui,
                        tokens,
                        fm,
                        &[(false, "Normal"), (true, "Directed Vector")],
                        &mut directed,
                        false,
                    );
                    if directed != prev {
                        changed = true;
                    }
                });
                if directed {
                    uiKit::formRow(ui, tokens, "Flow Direction", "physics.bc.pressure", |ui, fm| {
                        if uiKit::vec3Input(ui, tokens, fm, &mut inletDir, 0.1, -1.0..=1.0, "", 2) {
                            changed = true;
                        }
                    });
                }
                if uiKit::formRowF64(ui, tokens, "Total Pressure (p0)", &mut p0, 100.0, -1e9..=1e9, pUnit, "physics.bc.pressure") {
                    changed = true;
                }
            });
            if changed {
                let pBc = if pField == "p_rgh" { "prghTotalPressure" } else { "totalPressure" };
                let mut pP = BTreeMap::new();
                pP.insert("p0".into(), BcParamValue::Scalar(p0));
                pP.insert("value".into(), BcParamValue::Scalar(p0));
                fieldBcs.insert(pField.into(), FieldBcConfig { bcType: pBc.into(), params: pP });
                let mut uP = BTreeMap::new();
                if directed {
                    uP.insert("inletDirection".into(), BcParamValue::Vector3(inletDir));
                }
                uP.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                let uBc = if directed {
                    "pressureDirectedInletVelocity"
                } else {
                    "pressureInletVelocity"
                };
                fieldBcs.insert("U".into(), FieldBcConfig { bcType: uBc.into(), params: uP });
            }
        }
        BcBoundaryKind::OpenAtmosphere => {
            uiKit::rowLabel(ui, tokens, m, "Open / Atmosphere Entrainment", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut p0 = fieldBcs
                .get(pField)
                .and_then(|c| c.params.get("p0").or_else(|| c.params.get("value")).and_then(|v| v.asF64()))
                .unwrap_or(pDef);
            uiKit::formGrid(ui, &format!("bcFlowOpen_{patchName}"), |ui| {
                if uiKit::formRowF64(ui, tokens, "Ambient Total Pressure (p0)", &mut p0, 100.0, -1e9..=1e9, pUnit, "physics.bc.pressure") {
                    changed = true;
                }
            });
            if changed {
                let pBc = if pField == "p_rgh" { "prghTotalPressure" } else { "totalPressure" };
                let mut pP = BTreeMap::new();
                pP.insert("p0".into(), BcParamValue::Scalar(p0));
                pP.insert("value".into(), BcParamValue::Scalar(p0));
                fieldBcs.insert(pField.into(), FieldBcConfig { bcType: pBc.into(), params: pP });
                let mut uP = BTreeMap::new();
                uP.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                fieldBcs.insert("U".into(), FieldBcConfig { bcType: "pressureInletOutletVelocity".into(), params: uP });
            }
        }
        BcBoundaryKind::PressureOutlet => {
            uiKit::rowLabel(ui, tokens, m, "Pressure Outlet", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let curP = fieldBcs.get(pField).cloned();
            let allowed: &[PressureOutletMode] = match (pField == "p_rgh", isCompressible) {
                (true, true) => &PressureOutletMode::PRGH_COMP,
                (true, false) => &PressureOutletMode::PRGH_INCOMP,
                (false, true) => &PressureOutletMode::COMP,
                (false, false) => &PressureOutletMode::INCOMP,
            };
            let mut pMode = match curP.as_ref().map(|c| c.bcType.as_str()) {
                Some("totalPressure" | "prghTotalPressure") => PressureOutletMode::TotalPressure,
                Some("prghPressure" | "prghTotalHydrostaticPressure") if pField == "p_rgh" => {
                    PressureOutletMode::HydrostaticPrgh
                }
                Some("waveTransmissive") if isCompressible => PressureOutletMode::WaveTransmissive,
                Some("advective") => PressureOutletMode::Advective,
                _ => PressureOutletMode::FixedGauge,
            };
            let mut pVal = curP
                .as_ref()
                .and_then(|c| {
                    c.params
                        .get("value")
                        .or_else(|| c.params.get("p0"))
                        .or_else(|| c.params.get("p"))
                        .or_else(|| c.params.get("fieldInf"))
                        .and_then(|v| v.asF64())
                })
                .unwrap_or(pDef);
            let mut lInf = curP.as_ref().and_then(|c| c.params.get("lInf").and_then(|v| v.asF64())).unwrap_or(1.0);
            let mut gamma = curP.as_ref().and_then(|c| c.params.get("gamma").and_then(|v| v.asF64())).unwrap_or(1.4);

            uiKit::formGrid(ui, &format!("bcFlowPOut_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Pressure Model", "physics.bc.pressure", |ui, fm| {
                    if let Some(nextM) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        ("bcPOutModeDd", patchName),
                        pMode,
                        allowed,
                        PressureOutletMode::label,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 10.5 },
                    ) && nextM != pMode
                    {
                        pMode = nextM;
                        changed = true;
                    }
                });
                if uiKit::formRowF64(ui, tokens, "Static / Far-Field Pressure", &mut pVal, 100.0, -1e9..=1e9, pUnit, "physics.bc.pressure") {
                    changed = true;
                }
                if matches!(pMode, PressureOutletMode::WaveTransmissive | PressureOutletMode::Advective)
                    && uiKit::formRowF64(ui, tokens, "Relaxation Length (lInf)", &mut lInf, 0.1, 1e-4..=1e4, "m", "physics.bc.pressure")
                {
                    changed = true;
                }
                if pMode == PressureOutletMode::WaveTransmissive
                    && uiKit::formRowF64(ui, tokens, "Specific Heat Ratio (gamma)", &mut gamma, 0.05, 1.0..=2.0, "", "physics.bc.pressure")
                {
                    changed = true;
                }
            });
            if changed {
                match pMode {
                    PressureOutletMode::FixedGauge => {
                        let mut pP = BTreeMap::new();
                        pP.insert("value".into(), BcParamValue::Scalar(pVal));
                        fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "fixedValue".into(), params: pP });
                    }
                    PressureOutletMode::TotalPressure => {
                        let pBc = if pField == "p_rgh" { "prghTotalPressure" } else { "totalPressure" };
                        let mut pP = BTreeMap::new();
                        pP.insert("p0".into(), BcParamValue::Scalar(pVal));
                        pP.insert("value".into(), BcParamValue::Scalar(pVal));
                        fieldBcs.insert(pField.into(), FieldBcConfig { bcType: pBc.into(), params: pP });
                    }
                    PressureOutletMode::HydrostaticPrgh => {
                        let mut pP = BTreeMap::new();
                        pP.insert("p".into(), BcParamValue::Scalar(pVal));
                        pP.insert("value".into(), BcParamValue::Scalar(pVal));
                        fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "prghPressure".into(), params: pP });
                    }
                    PressureOutletMode::WaveTransmissive => {
                        let mut pP = BTreeMap::new();
                        pP.insert("phi".into(), BcParamValue::Text("phi".into()));
                        pP.insert("rho".into(), BcParamValue::Text("rho".into()));
                        pP.insert("psi".into(), BcParamValue::Text("thermo:psi".into()));
                        pP.insert("gamma".into(), BcParamValue::Scalar(gamma));
                        pP.insert("fieldInf".into(), BcParamValue::Scalar(pVal));
                        pP.insert("lInf".into(), BcParamValue::Scalar(lInf));
                        pP.insert("value".into(), BcParamValue::Scalar(pVal));
                        fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "waveTransmissive".into(), params: pP });
                    }
                    PressureOutletMode::Advective => {
                        let mut pP = BTreeMap::new();
                        pP.insert("phi".into(), BcParamValue::Text("phi".into()));
                        pP.insert("fieldInf".into(), BcParamValue::Scalar(pVal));
                        pP.insert("lInf".into(), BcParamValue::Scalar(lInf));
                        pP.insert("value".into(), BcParamValue::Scalar(pVal));
                        fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "advective".into(), params: pP });
                    }
                }
                let mut uP = BTreeMap::new();
                uP.insert("inletValue".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                uP.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                fieldBcs.insert("U".into(), FieldBcConfig { bcType: "inletOutlet".into(), params: uP });
            }
        }
        BcBoundaryKind::FlowRateOutlet => {
            uiKit::rowLabel(ui, tokens, m, "Flow-Rate Outlet", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let curU = fieldBcs.get("U").cloned();
            let params = curU.as_ref().map(|c| c.params.clone()).unwrap_or_default();
            let mut mode = if curU.as_ref().is_some_and(|c| c.bcType == "matchedFlowRateOutletVelocity") {
                FlowRateOutletMode::MatchedInlet
            } else {
                let isMass = params
                    .get("rateMode")
                    .and_then(|v| v.asStr())
                    .map(|s| s == "massFlowRate")
                    .unwrap_or_else(|| params.contains_key("massFlowRate"));
                if isMass {
                    FlowRateOutletMode::MassFlow
                } else {
                    FlowRateOutletMode::VolumetricFlow
                }
            };
            let mut massVal = params.get("massFlowRate").and_then(|v| v.asF64()).unwrap_or(0.5);
            let mut volVal = params.get("volumetricFlowRate").and_then(|v| v.asF64()).unwrap_or(0.01);
            let mut rhoField = params.get("rho").and_then(|v| v.asStr()).unwrap_or("rho").to_string();
            let mut rhoOutlet = params
                .get("rhoOutlet")
                .or_else(|| params.get("rhoInlet"))
                .and_then(|v| v.asF64())
                .unwrap_or(rhoDefault);
            let mut inletPatch = params
                .get("inletPatch")
                .and_then(|v| v.asStr())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    allPatchNames
                        .iter()
                        .find(|n| n.as_str() != patchName)
                        .cloned()
                        .unwrap_or_default()
                });
            let mut matchedVol = params.get("volumetric").and_then(|v| v.asBool()).unwrap_or(!isCompressible);

            uiKit::formGrid(ui, &format!("bcFlowRateOut_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Outlet Mode", "physics.bc.flowRate", |ui, fm| {
                    if let Some(nextM) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        ("bcFlowRateOutDd", patchName),
                        mode,
                        &FlowRateOutletMode::ALL,
                        FlowRateOutletMode::label,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 11.0 },
                    ) && nextM != mode
                    {
                        mode = nextM;
                        changed = true;
                    }
                });
                match mode {
                    FlowRateOutletMode::MassFlow => {
                        if uiKit::formRowF64(ui, tokens, "Mass Flow Rate", &mut massVal, 0.01, 0.0..=1e6, "kg/s", "physics.bc.flowRate") {
                            changed = true;
                        }
                        uiKit::formRow(ui, tokens, "Density Field (rho)", "physics.bc.flowRate", |ui, fm| {
                            if uiKit::textInput(ui, tokens, fm, &mut rhoField, fm.ctrlH * 5.5, "rho").changed() {
                                changed = true;
                            }
                        });
                        if uiKit::formRowF64(ui, tokens, "Outlet Density (rhoOutlet)", &mut rhoOutlet, 0.01, 1e-4..=1e5, "kg/m\u{00B3}", "physics.bc.flowRate") {
                            changed = true;
                        }
                    }
                    FlowRateOutletMode::VolumetricFlow => {
                        if uiKit::formRowF64(ui, tokens, "Volumetric Flow Rate", &mut volVal, 0.001, 0.0..=1e6, "m\u{00B3}/s", "physics.bc.flowRate") {
                            changed = true;
                        }
                    }
                    FlowRateOutletMode::MatchedInlet => {
                        let otherRefs: Vec<&str> = allPatchNames
                            .iter()
                            .filter(|n| n.as_str() != patchName)
                            .map(String::as_str)
                            .collect();
                        uiKit::formRow(ui, tokens, "Matched Inlet Patch", "physics.bc.flowRate", |ui, fm| {
                            if let Some(picked) = uiKit::strDropdown(
                                ui,
                                tokens,
                                fm,
                                ("bcMatchInletDd", patchName),
                                &inletPatch,
                                &otherRefs,
                                DropdownWidth::FitContent { maxW: fm.ctrlH * 8.5 },
                            ) && picked != inletPatch
                            {
                                inletPatch = picked.to_string();
                                changed = true;
                            }
                        });
                        if uiKit::formRowCheckbox(ui, tokens, "Volumetric Match", &mut matchedVol, "Match volumetric flow rate instead of mass") {
                            changed = true;
                        }
                    }
                }
            });
            if changed {
                let mut np = BTreeMap::new();
                match mode {
                    FlowRateOutletMode::MassFlow => {
                        np.insert("rateMode".into(), BcParamValue::Text("massFlowRate".into()));
                        np.insert("massFlowRate".into(), BcParamValue::Scalar(massVal));
                        np.insert("rho".into(), BcParamValue::Text(if rhoField.trim().is_empty() { "rho".into() } else { rhoField }));
                        np.insert("rhoOutlet".into(), BcParamValue::Scalar(rhoOutlet));
                        np.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "flowRateOutletVelocity".into(), params: np });
                    }
                    FlowRateOutletMode::VolumetricFlow => {
                        np.insert("rateMode".into(), BcParamValue::Text("volumetricFlowRate".into()));
                        np.insert("volumetricFlowRate".into(), BcParamValue::Scalar(volVal));
                        np.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "flowRateOutletVelocity".into(), params: np });
                    }
                    FlowRateOutletMode::MatchedInlet => {
                        np.insert("inletPatch".into(), BcParamValue::Text(inletPatch));
                        np.insert("volumetric".into(), BcParamValue::Bool(matchedVol));
                        np.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "matchedFlowRateOutletVelocity".into(), params: np });
                    }
                }
            }
        }
        BcBoundaryKind::Outflow => {
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Info,
                "Fully Developed Outflow (zeroGradient)",
                Some("Applies zeroGradient on U, pressure, temperature, and turbulence fields. Ensure at least one Dirichlet pressure patch or pRefCell."),
            );
        }
        BcBoundaryKind::Freestream => {
            uiKit::rowLabel(ui, tokens, m, "Freestream / Far-Field", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut uInf = fieldBcs
                .get("U")
                .and_then(|c| c.params.get("freestreamValue").and_then(|v| v.asVec3()))
                .unwrap_or([10.0, 0.0, 0.0]);
            let mut pInf = fieldBcs
                .get(pField)
                .and_then(|c| c.params.get("freestreamValue").and_then(|v| v.asF64()))
                .unwrap_or(pDef);
            uiKit::formGrid(ui, &format!("bcFlowFree_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Freestream Velocity", "physics.bc.velocity", |ui, fm| {
                    if uiKit::vec3Input(ui, tokens, fm, &mut uInf, 0.5, -1e5..=1e5, "m/s", 2) {
                        changed = true;
                    }
                });
                if uiKit::formRowF64(ui, tokens, "Freestream Pressure", &mut pInf, 100.0, -1e9..=1e9, pUnit, "physics.bc.pressure") {
                    changed = true;
                }
            });
            if changed {
                let mut uP = BTreeMap::new();
                uP.insert("freestreamValue".into(), BcParamValue::Vector3(uInf));
                uP.insert("value".into(), BcParamValue::Vector3(uInf));
                fieldBcs.insert("U".into(), FieldBcConfig { bcType: "freestreamVelocity".into(), params: uP });
                let mut pP = BTreeMap::new();
                pP.insert("freestreamValue".into(), BcParamValue::Scalar(pInf));
                pP.insert("value".into(), BcParamValue::Scalar(pInf));
                fieldBcs.insert(pField.into(), FieldBcConfig { bcType: "freestreamPressure".into(), params: pP });
            }
        }
        BcBoundaryKind::Wall => {
            uiKit::rowLabel(ui, tokens, m, "Wall Momentum", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let curU = fieldBcs.get("U").cloned();
            let mut motion = match curU.as_ref().map(|c| c.bcType.as_str()) {
                Some("slip") => WallMotionMode::Slip,
                Some("partialSlip") => WallMotionMode::PartialSlip,
                Some("translatingWallVelocity") => WallMotionMode::Translating,
                Some("movingWallVelocity") => WallMotionMode::MovingWall,
                Some("rotatingWallVelocity") => WallMotionMode::Rotating,
                Some("fixedShearStress") => WallMotionMode::FixedShearStress,
                _ => WallMotionMode::NoSlip,
            };
            let mut valFrac = curU.as_ref().and_then(|c| c.params.get("valueFraction").and_then(|v| v.asF64())).unwrap_or(0.5);
            let mut moveVel = curU
                .as_ref()
                .and_then(|c| c.params.get("U").or_else(|| c.params.get("value")).and_then(|v| v.asVec3()))
                .unwrap_or([0.0, 0.0, 0.0]);
            let mut rotOrigin = curU.as_ref().and_then(|c| c.params.get("origin").and_then(|v| v.asVec3())).unwrap_or([0.0, 0.0, 0.0]);
            let mut rotAxis = curU.as_ref().and_then(|c| c.params.get("axis").and_then(|v| v.asVec3())).unwrap_or([0.0, 0.0, 1.0]);
            let mut rotOmega = curU.as_ref().and_then(|c| c.params.get("omega").and_then(|v| v.asF64())).unwrap_or(10.0);
            let mut tauVec = curU.as_ref().and_then(|c| c.params.get("tau").and_then(|v| v.asVec3())).unwrap_or([0.0, 0.0, 0.0]);

            uiKit::formGrid(ui, &format!("bcFlowWall_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Wall Motion", "physics.bc.wallMotion", |ui, fm| {
                    if let Some(nextM) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        ("bcWallMotionDd", patchName),
                        motion,
                        &WallMotionMode::ALL,
                        WallMotionMode::label,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 11.5 },
                    ) && nextM != motion
                    {
                        motion = nextM;
                        changed = true;
                    }
                });
                match motion {
                    WallMotionMode::PartialSlip => {
                        if uiKit::formRowF64(ui, tokens, "No-Slip Fraction", &mut valFrac, 0.05, 0.0..=1.0, "0=slip, 1=noSlip", "physics.bc.wallMotion") {
                            changed = true;
                        }
                    }
                    WallMotionMode::Translating | WallMotionMode::MovingWall => {
                        uiKit::formRow(ui, tokens, "Wall Velocity", "physics.bc.wallMotion", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut moveVel, 0.1, -1e5..=1e5, "m/s", 2) {
                                changed = true;
                            }
                        });
                    }
                    WallMotionMode::Rotating => {
                        uiKit::formRow(ui, tokens, "Axis Origin", "physics.bc.wallMotion", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut rotOrigin, 0.01, -1e5..=1e5, "m", 3) {
                                changed = true;
                            }
                        });
                        uiKit::formRow(ui, tokens, "Axis Direction", "physics.bc.wallMotion", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut rotAxis, 0.1, -1.0..=1.0, "", 2) {
                                changed = true;
                            }
                        });
                        if uiKit::formRowF64(ui, tokens, "Angular Speed", &mut rotOmega, 1.0, -1e6..=1e6, "rad/s", "physics.bc.wallMotion") {
                            changed = true;
                        }
                    }
                    WallMotionMode::FixedShearStress => {
                        uiKit::formRow(ui, tokens, "Shear Stress (tau)", "physics.bc.wallMotion", |ui, fm| {
                            if uiKit::vec3Input(ui, tokens, fm, &mut tauVec, 0.1, -1e6..=1e6, "Pa", 2) {
                                changed = true;
                            }
                        });
                    }
                    WallMotionMode::NoSlip | WallMotionMode::Slip => {}
                }
            });
            if changed {
                match motion {
                    WallMotionMode::NoSlip => {
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "noSlip".into(), params: BTreeMap::new() });
                    }
                    WallMotionMode::Slip => {
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "slip".into(), params: BTreeMap::new() });
                    }
                    WallMotionMode::PartialSlip => {
                        let mut np = BTreeMap::new();
                        np.insert("valueFraction".into(), BcParamValue::Scalar(valFrac));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "partialSlip".into(), params: np });
                    }
                    WallMotionMode::Translating => {
                        let mut np = BTreeMap::new();
                        np.insert("U".into(), BcParamValue::Vector3(moveVel));
                        np.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "translatingWallVelocity".into(), params: np });
                    }
                    WallMotionMode::MovingWall => {
                        let mut np = BTreeMap::new();
                        np.insert("value".into(), BcParamValue::Vector3(moveVel));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "movingWallVelocity".into(), params: np });
                    }
                    WallMotionMode::Rotating => {
                        let mut np = BTreeMap::new();
                        np.insert("origin".into(), BcParamValue::Vector3(rotOrigin));
                        np.insert("axis".into(), BcParamValue::Vector3(rotAxis));
                        np.insert("omega".into(), BcParamValue::Scalar(rotOmega));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "rotatingWallVelocity".into(), params: np });
                    }
                    WallMotionMode::FixedShearStress => {
                        let mut np = BTreeMap::new();
                        np.insert("tau".into(), BcParamValue::Vector3(tauVec));
                        np.insert("value".into(), BcParamValue::Vector3([0.0, 0.0, 0.0]));
                        fieldBcs.insert("U".into(), FieldBcConfig { bcType: "fixedShearStress".into(), params: np });
                    }
                }
            }
        }
    }

    if changed {
        rawDraftKey.clear();
        events.physicsChanged = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn renderThermalTab(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    patchName: &str,
    kind: BcBoundaryKind,
    isCompressible: bool,
    isThermophysical: bool,
    tempDefault: f64,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    events: &mut BcPopupEvents,
    rawDraftKey: &mut String,
) {
    let mut changed = false;
    let curT = fieldBcs.get("T").cloned();
    match kind {
        BcBoundaryKind::Wall => {
            uiKit::rowLabel(ui, tokens, m, "Wall Thermal Condition", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut mode = match curT.as_ref().map(|c| c.bcType.as_str()) {
                Some("fixedValue" | "fixedValueTemp") => WallThermalMode::FixedTemperature,
                Some("fixedGradient") => WallThermalMode::FixedGradient,
                Some("compressible::turbulentTemperatureCoupledBaffleMixed") => WallThermalMode::CoupledCht,
                Some("compressible::turbulentTemperatureRadCoupledMixed") => WallThermalMode::CoupledChtRad,
                Some("externalWallHeatFluxTemperature") => {
                    match curT.as_ref().and_then(|c| c.params.get("mode").and_then(|v| v.asStr())) {
                        Some("power") => WallThermalMode::TotalPower,
                        Some("coefficient") => WallThermalMode::Convection,
                        _ => WallThermalMode::HeatFlux,
                    }
                }
                _ => WallThermalMode::Adiabatic,
            };
            let mut tempK = curT.as_ref().and_then(|c| c.params.get("value").and_then(|v| v.asF64())).unwrap_or(tempDefault);
            let mut powerW = curT.as_ref().and_then(|c| c.params.get("Q").and_then(|v| v.asF64())).unwrap_or(100.0);
            let mut flux = curT.as_ref().and_then(|c| c.params.get("q").and_then(|v| v.asF64())).unwrap_or(0.0);
            let mut htc = curT.as_ref().and_then(|c| c.params.get("h").and_then(|v| v.asF64())).unwrap_or(15.0);
            let mut tInf = curT.as_ref().and_then(|c| c.params.get("Ta").and_then(|v| v.asF64())).unwrap_or(tempDefault);
            let mut gradT = curT.as_ref().and_then(|c| c.params.get("gradient").and_then(|v| v.asF64())).unwrap_or(0.0);

            uiKit::formGrid(ui, &format!("bcThermWall_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Thermal Mode", "physics.bc.thermal", |ui, fm| {
                    if let Some(nextM) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        ("bcWallThermDd", patchName),
                        mode,
                        &WallThermalMode::ALL,
                        WallThermalMode::label,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 11.5 },
                    ) && nextM != mode
                    {
                        mode = nextM;
                        changed = true;
                    }
                });
                match mode {
                    WallThermalMode::Adiabatic | WallThermalMode::CoupledCht | WallThermalMode::CoupledChtRad => {}
                    WallThermalMode::FixedTemperature => {
                        if uiKit::formRowF64(ui, tokens, "Temperature", &mut tempK, 1.0, 1.0..=5000.0, "K", "physics.bc.thermal") {
                            changed = true;
                        }
                    }
                    WallThermalMode::TotalPower => {
                        if uiKit::formRowF64(ui, tokens, "Total Power (Q)", &mut powerW, 10.0, -1e9..=1e9, "W", "physics.bc.thermal") {
                            changed = true;
                        }
                    }
                    WallThermalMode::HeatFlux => {
                        if uiKit::formRowF64(ui, tokens, "Heat Flux (q)", &mut flux, 10.0, -1e8..=1e8, "W/m\u{00B2}", "physics.bc.thermal") {
                            changed = true;
                        }
                    }
                    WallThermalMode::Convection => {
                        if uiKit::formRowF64(ui, tokens, "Heat Transfer Coeff (h)", &mut htc, 1.0, 0.0..=1e6, "W/(m\u{00B2}\u{00B7}K)", "physics.bc.thermal") {
                            changed = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Ambient Temp (Ta)", &mut tInf, 1.0, 1.0..=5000.0, "K", "physics.bc.thermal") {
                            changed = true;
                        }
                    }
                    WallThermalMode::FixedGradient => {
                        if uiKit::formRowF64(ui, tokens, "Normal Gradient", &mut gradT, 1.0, -1e6..=1e6, "K/m", "physics.bc.thermal") {
                            changed = true;
                        }
                    }
                }
            });
            if changed {
                match mode {
                    WallThermalMode::Adiabatic => {
                        fieldBcs.insert("T".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
                    }
                    WallThermalMode::FixedTemperature => {
                        let mut np = BTreeMap::new();
                        np.insert("value".into(), BcParamValue::Scalar(tempK));
                        fieldBcs.insert("T".into(), FieldBcConfig { bcType: "fixedValue".into(), params: np });
                    }
                    WallThermalMode::TotalPower => {
                        let mut np = BTreeMap::new();
                        np.insert("mode".into(), BcParamValue::Text("power".into()));
                        np.insert("Q".into(), BcParamValue::Scalar(powerW));
                        if isThermophysical {
                            np.insert("kappaMethod".into(), BcParamValue::Text("fluidThermo".into()));
                        } else {
                            np.insert("kappaMethod".into(), BcParamValue::Text("lookup".into()));
                            np.insert("kappa".into(), BcParamValue::Text("kappa".into()));
                        }
                        np.insert("value".into(), BcParamValue::Scalar(tempDefault));
                        fieldBcs.insert("T".into(), FieldBcConfig { bcType: "externalWallHeatFluxTemperature".into(), params: np });
                    }
                    WallThermalMode::HeatFlux => {
                        let mut np = BTreeMap::new();
                        np.insert("mode".into(), BcParamValue::Text("flux".into()));
                        np.insert("q".into(), BcParamValue::Scalar(flux));
                        if isThermophysical {
                            np.insert("kappaMethod".into(), BcParamValue::Text("fluidThermo".into()));
                        } else {
                            np.insert("kappaMethod".into(), BcParamValue::Text("lookup".into()));
                            np.insert("kappa".into(), BcParamValue::Text("kappa".into()));
                        }
                        np.insert("value".into(), BcParamValue::Scalar(tempDefault));
                        fieldBcs.insert("T".into(), FieldBcConfig { bcType: "externalWallHeatFluxTemperature".into(), params: np });
                    }
                    WallThermalMode::Convection => {
                        let mut np = BTreeMap::new();
                        np.insert("mode".into(), BcParamValue::Text("coefficient".into()));
                        np.insert("h".into(), BcParamValue::Scalar(htc));
                        np.insert("Ta".into(), BcParamValue::Scalar(tInf));
                        if isThermophysical {
                            np.insert("kappaMethod".into(), BcParamValue::Text("fluidThermo".into()));
                        } else {
                            np.insert("kappaMethod".into(), BcParamValue::Text("lookup".into()));
                            np.insert("kappa".into(), BcParamValue::Text("kappa".into()));
                        }
                        np.insert("value".into(), BcParamValue::Scalar(tInf));
                        fieldBcs.insert("T".into(), FieldBcConfig { bcType: "externalWallHeatFluxTemperature".into(), params: np });
                    }
                    WallThermalMode::FixedGradient => {
                        let mut np = BTreeMap::new();
                        np.insert("gradient".into(), BcParamValue::Scalar(gradT));
                        fieldBcs.insert("T".into(), FieldBcConfig { bcType: "fixedGradient".into(), params: np });
                    }
                    WallThermalMode::CoupledCht => {
                        let mut np = BTreeMap::new();
                        np.insert("Tnbr".into(), BcParamValue::Text("T".into()));
                        np.insert("kappaMethod".into(), BcParamValue::Text("fluidThermo".into()));
                        np.insert("value".into(), BcParamValue::Scalar(tempDefault));
                        fieldBcs.insert("T".into(), FieldBcConfig { bcType: "compressible::turbulentTemperatureCoupledBaffleMixed".into(), params: np });
                    }
                    WallThermalMode::CoupledChtRad => {
                        let mut np = BTreeMap::new();
                        np.insert("Tnbr".into(), BcParamValue::Text("T".into()));
                        np.insert("qrNbr".into(), BcParamValue::Text("qr".into()));
                        np.insert("qr".into(), BcParamValue::Text("qr".into()));
                        np.insert("kappaMethod".into(), BcParamValue::Text("fluidThermo".into()));
                        np.insert("value".into(), BcParamValue::Scalar(tempDefault));
                        fieldBcs.insert("T".into(), FieldBcConfig { bcType: "compressible::turbulentTemperatureRadCoupledMixed".into(), params: np });
                    }
                }
                let jay = fieldBcs
                    .get("alphat")
                    .is_some_and(|a| a.bcType.contains("Jayatilleke"));
                let mut aP = BTreeMap::new();
                aP.insert("Prt".into(), BcParamValue::Scalar(0.85));
                aP.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert(
                    "alphat".into(),
                    FieldBcConfig {
                        bcType: defaultAlphatWallType(isCompressible, jay).into(),
                        params: aP,
                    },
                );
            }
        }
        BcBoundaryKind::PressureOutlet | BcBoundaryKind::OpenAtmosphere => {
            uiKit::rowLabel(ui, tokens, m, "Backflow Temperature", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut useTotalT = isCompressible
                && curT.as_ref().is_some_and(|c| c.bcType == "inletOutletTotalTemperature");
            let mut tempK = curT
                .as_ref()
                .and_then(|c| {
                    c.params
                        .get("T0")
                        .or_else(|| c.params.get("inletValue"))
                        .or_else(|| c.params.get("value"))
                        .and_then(|v| v.asF64())
                })
                .unwrap_or(tempDefault);
            uiKit::formGrid(ui, &format!("bcThermOut_{patchName}"), |ui| {
                if isCompressible {
                    uiKit::formRow(ui, tokens, "Backflow Mode", "physics.bc.thermal", |ui, fm| {
                        let prev = useTotalT;
                        uiKit::segmentedTabs(
                            ui,
                            tokens,
                            fm,
                            &[(false, "Static (inletOutlet)"), (true, "Total (T0)")],
                            &mut useTotalT,
                            false,
                        );
                        if useTotalT != prev {
                            changed = true;
                        }
                    });
                }
                if uiKit::formRowF64(ui, tokens, "Temperature", &mut tempK, 1.0, 1.0..=5000.0, "K", "physics.bc.thermal") {
                    changed = true;
                }
            });
            if changed {
                let mut np = BTreeMap::new();
                if useTotalT {
                    np.insert("gamma".into(), BcParamValue::Scalar(1.4));
                    np.insert("T0".into(), BcParamValue::Scalar(tempK));
                    np.insert("value".into(), BcParamValue::Scalar(tempK));
                    fieldBcs.insert("T".into(), FieldBcConfig { bcType: "inletOutletTotalTemperature".into(), params: np });
                } else {
                    np.insert("inletValue".into(), BcParamValue::Scalar(tempK));
                    np.insert("value".into(), BcParamValue::Scalar(tempK));
                    fieldBcs.insert("T".into(), FieldBcConfig { bcType: "inletOutlet".into(), params: np });
                }
            }
        }
        BcBoundaryKind::Freestream => {
            uiKit::rowLabel(ui, tokens, m, "Freestream Temperature", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut tempK = curT
                .as_ref()
                .and_then(|c| c.params.get("freestreamValue").and_then(|v| v.asF64()))
                .unwrap_or(tempDefault);
            uiKit::formGrid(ui, &format!("bcThermFree_{patchName}"), |ui| {
                if uiKit::formRowF64(ui, tokens, "Freestream Temperature", &mut tempK, 1.0, 1.0..=5000.0, "K", "physics.bc.thermal") {
                    changed = true;
                }
            });
            if changed {
                let mut np = BTreeMap::new();
                np.insert("freestreamValue".into(), BcParamValue::Scalar(tempK));
                np.insert("value".into(), BcParamValue::Scalar(tempK));
                fieldBcs.insert("T".into(), FieldBcConfig { bcType: "freestream".into(), params: np });
            }
        }
        BcBoundaryKind::Outflow | BcBoundaryKind::FlowRateOutlet => {
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Info,
                "Zero-Gradient Thermal Outflow",
                Some("Applies zeroGradient on 0/T."),
            );
        }
        _ => {
            uiKit::rowLabel(ui, tokens, m, "Inlet Temperature", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut useTotalT = isCompressible
                && curT.as_ref().is_some_and(|c| c.bcType == "totalTemperature");
            let mut tempK = curT
                .as_ref()
                .and_then(|c| c.params.get("T0").or_else(|| c.params.get("value")).and_then(|v| v.asF64()))
                .unwrap_or(tempDefault);
            uiKit::formGrid(ui, &format!("bcThermIn_{patchName}"), |ui| {
                if isCompressible {
                    uiKit::formRow(ui, tokens, "Condition", "physics.bc.thermal", |ui, fm| {
                        let prev = useTotalT;
                        uiKit::segmentedTabs(
                            ui,
                            tokens,
                            fm,
                            &[(false, "Static (fixedValue)"), (true, "Total (totalTemperature)")],
                            &mut useTotalT,
                            false,
                        );
                        if useTotalT != prev {
                            changed = true;
                        }
                    });
                }
                if uiKit::formRowF64(
                    ui,
                    tokens,
                    if useTotalT { "Total Temperature (T0)" } else { "Temperature" },
                    &mut tempK,
                    1.0,
                    1.0..=5000.0,
                    "K",
                    "physics.bc.thermal",
                ) {
                    changed = true;
                }
            });
            if changed {
                if useTotalT {
                    let mut np = BTreeMap::new();
                    np.insert("gamma".into(), BcParamValue::Scalar(1.4));
                    np.insert("T0".into(), BcParamValue::Scalar(tempK));
                    np.insert("value".into(), BcParamValue::Scalar(tempK));
                    fieldBcs.insert("T".into(), FieldBcConfig { bcType: "totalTemperature".into(), params: np });
                } else {
                    let mut np = BTreeMap::new();
                    np.insert("value".into(), BcParamValue::Scalar(tempK));
                    fieldBcs.insert("T".into(), FieldBcConfig { bcType: "fixedValue".into(), params: np });
                }
            }
        }
    }

    if changed {
        rawDraftKey.clear();
        events.physicsChanged = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn renderWallFunctionsTab(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    patchName: &str,
    turbFamily: TurbFamily,
    hasThermal: bool,
    isCompressible: bool,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    events: &mut BcPopupEvents,
    rawDraftKey: &mut String,
) {
    let title = match turbFamily {
        TurbFamily::KEpsilon => "Wall Functions (k, epsilon, nut)",
        TurbFamily::KOmega => "Wall Functions (k, omega, nut)",
        TurbFamily::SpalartAllmaras => "Wall Functions (nuTilda, nut)",
        TurbFamily::Les { hasK: true } => "LES Wall Functions (k, nut)",
        TurbFamily::Les { hasK: false } => "LES Wall Functions (nut)",
        TurbFamily::Laminar => "Wall Functions",
    };
    uiKit::rowLabel(ui, tokens, m, title, tokens.accent, true, false, false);
    ui.add_space(m.gapY * 0.4);
    let curNut = fieldBcs.get("nut").cloned();
    let mut preset = match curNut.as_ref().map(|c| c.bcType.as_str()) {
        Some("nutLowReWallFunction") => WallFunctionPreset::LowRe,
        Some("nutUSpaldingWallFunction") => WallFunctionPreset::Spalding,
        Some("nutkRoughWallFunction") => WallFunctionPreset::RoughWall,
        _ => WallFunctionPreset::Standard,
    };
    let mut ks = curNut.as_ref().and_then(|c| c.params.get("Ks").and_then(|v| v.asF64())).unwrap_or(0.0);
    let mut cs = curNut.as_ref().and_then(|c| c.params.get("Cs").and_then(|v| v.asF64())).unwrap_or(0.5);
    let mut jayThermal = !isCompressible
        || fieldBcs
            .get("alphat")
            .is_some_and(|a| a.bcType.contains("Jayatilleke"));
    let mut changed = false;

    uiKit::formGrid(ui, &format!("bcWallFunc_{patchName}"), |ui| {
        uiKit::formRow(ui, tokens, "Wall Function Model", "physics.bc.wallFunctions", |ui, fm| {
            if let Some(nextP) = uiKit::enumDropdown(
                ui,
                tokens,
                fm,
                ("bcWallFuncDd", patchName),
                preset,
                &WallFunctionPreset::ALL,
                WallFunctionPreset::label,
                DropdownWidth::FitContent { maxW: fm.ctrlH * 12.0 },
            ) && nextP != preset
            {
                preset = nextP;
                changed = true;
            }
        });
        if preset == WallFunctionPreset::RoughWall {
            if uiKit::formRowF64(ui, tokens, "Sand-Grain Roughness (Ks)", &mut ks, 1e-4, 0.0..=1.0, "m", "physics.bc.wallFunctions") {
                changed = true;
            }
            if uiKit::formRowF64(ui, tokens, "Roughness Constant (Cs)", &mut cs, 0.05, 0.5..=1.0, "", "physics.bc.wallFunctions") {
                changed = true;
            }
        }
        if hasThermal && isCompressible
            && uiKit::formRowCheckbox(ui, tokens, "Jayatilleke Thermal Wall Function", &mut jayThermal, "Use alphatJayatillekeWallFunction")
        {
            changed = true;
        }
    });

    if changed {
        applyWallFunctionPreset(preset, turbFamily, ks, cs, fieldBcs);
        if hasThermal {
            let mut aP = BTreeMap::new();
            aP.insert("Prt".into(), BcParamValue::Scalar(0.85));
            aP.insert("value".into(), BcParamValue::Scalar(0.0));
            fieldBcs.insert(
                "alphat".into(),
                FieldBcConfig {
                    bcType: defaultAlphatWallType(isCompressible, jayThermal).into(),
                    params: aP,
                },
            );
        }
        rawDraftKey.clear();
        events.physicsChanged = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn renderTurbulenceTab(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    patchName: &str,
    turbFamily: TurbFamily,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    events: &mut BcPopupEvents,
    rawDraftKey: &mut String,
) {
    let mut changed = false;
    match turbFamily {
        TurbFamily::SpalartAllmaras => {
            uiKit::rowLabel(ui, tokens, m, "Spalart-Allmaras (nuTilda)", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut nuTilda = fieldBcs
                .get("nuTilda")
                .and_then(|c| c.params.get("value").and_then(|v| v.asF64()))
                .unwrap_or(5e-5);
            uiKit::formGrid(ui, &format!("bcTurbSa_{patchName}"), |ui| {
                if uiKit::formRowF64(ui, tokens, "Modified Viscosity (\u{03BD}~)", &mut nuTilda, 1e-5, 0.0..=1e3, "m\u{00B2}/s", "physics.bc.turbulence") {
                    changed = true;
                }
            });
            if changed {
                let mut np = BTreeMap::new();
                np.insert("value".into(), BcParamValue::Scalar(nuTilda));
                fieldBcs.insert("nuTilda".into(), FieldBcConfig { bcType: "fixedValue".into(), params: np });
                let mut nP = BTreeMap::new();
                nP.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert("nut".into(), FieldBcConfig { bcType: "calculated".into(), params: nP });
            }
        }
        TurbFamily::Les { hasK: false } => {
            uiKit::statusBanner(
                ui,
                tokens,
                BannerKind::Info,
                "LES Eddy Viscosity (nut)",
                Some("Sub-grid viscosity nut is automatically set to calculated on inflow/outflow patches."),
            );
        }
        TurbFamily::Les { hasK: true } => {
            uiKit::rowLabel(ui, tokens, m, "LES Sub-Grid Kinetic Energy (k)", tokens.accent, true, false, false);
            ui.add_space(m.gapY * 0.4);
            let mut kVal = fieldBcs
                .get("k")
                .and_then(|c| c.params.get("value").and_then(|v| v.asF64()))
                .unwrap_or(1e-3);
            uiKit::formGrid(ui, &format!("bcTurbLes_{patchName}"), |ui| {
                if uiKit::formRowF64(ui, tokens, "SGS Kinetic Energy (k)", &mut kVal, 1e-4, 0.0..=1e6, "m\u{00B2}/s\u{00B2}", "physics.bc.turbulence") {
                    changed = true;
                }
            });
            if changed {
                let mut kp = BTreeMap::new();
                kp.insert("value".into(), BcParamValue::Scalar(kVal));
                fieldBcs.insert("k".into(), FieldBcConfig { bcType: "fixedValue".into(), params: kp });
                let mut nP = BTreeMap::new();
                nP.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert("nut".into(), FieldBcConfig { bcType: "calculated".into(), params: nP });
            }
        }
        TurbFamily::KEpsilon | TurbFamily::KOmega => {
            let turbField2 = if turbFamily == TurbFamily::KOmega { "omega" } else { "epsilon" };
            uiKit::rowLabel(
                ui,
                tokens,
                m,
                &format!("Turbulence Specification (k / {turbField2})"),
                tokens.accent,
                true,
                false,
                false,
            );
            ui.add_space(m.gapY * 0.4);
            let curK = fieldBcs.get("k").cloned();
            let cur2 = fieldBcs.get(turbField2).cloned();
            let mut method = match curK.as_ref().map(|c| c.bcType.as_str()) {
                Some("fixedValue" | "fixedValueScalar") => TurbSpecMethod::Direct,
                _ => {
                    if cur2.as_ref().is_some_and(|c2| c2.params.contains_key("mixingLength")) {
                        TurbSpecMethod::IntensityLength
                    } else {
                        TurbSpecMethod::IntensityDh
                    }
                }
            };
            let mut intensityPct = curK
                .as_ref()
                .and_then(|c| c.params.get("intensity").and_then(|v| v.asF64()))
                .map(|f| f * 100.0)
                .unwrap_or(5.0);
            let mut mixLen = cur2
                .as_ref()
                .and_then(|c| c.params.get("mixingLength").and_then(|v| v.asF64()))
                .unwrap_or(0.014);
            let mut dh = (mixLen / 0.07).max(1e-4);
            let mut viscRatio = 10.0;
            let mut kVal = curK.as_ref().and_then(|c| c.params.get("value").and_then(|v| v.asF64())).unwrap_or(0.1);
            let mut f2Val = cur2.as_ref().and_then(|c| c.params.get("value").and_then(|v| v.asF64())).unwrap_or(0.5);

            uiKit::formGrid(ui, &format!("bcTurb_{patchName}"), |ui| {
                uiKit::formRow(ui, tokens, "Specification Method", "physics.bc.turbulence", |ui, fm| {
                    if let Some(nextM) = uiKit::enumDropdown(
                        ui,
                        tokens,
                        fm,
                        ("bcTurbSpecDd", patchName),
                        method,
                        &TurbSpecMethod::ALL,
                        TurbSpecMethod::label,
                        DropdownWidth::FitContent { maxW: fm.ctrlH * 10.5 },
                    ) && nextM != method
                    {
                        method = nextM;
                        changed = true;
                    }
                });
                match method {
                    TurbSpecMethod::Direct => {
                        if uiKit::formRowF64(ui, tokens, "Turbulent Kinetic Energy (k)", &mut kVal, 0.01, 1e-8..=1e6, "m\u{00B2}/s\u{00B2}", "physics.bc.turbulence") {
                            changed = true;
                        }
                        let f2Lbl = if turbField2 == "omega" {
                            "Specific Dissipation (\u{03C9})"
                        } else {
                            "Dissipation Rate (\u{03B5})"
                        };
                        let f2Unit = if turbField2 == "omega" { "1/s" } else { "m\u{00B2}/s\u{00B3}" };
                        if uiKit::formRowF64(ui, tokens, f2Lbl, &mut f2Val, 0.05, 1e-8..=1e8, f2Unit, "physics.bc.turbulence") {
                            changed = true;
                        }
                    }
                    TurbSpecMethod::IntensityDh => {
                        if uiKit::formRowF64(ui, tokens, "Turbulent Intensity", &mut intensityPct, 0.5, 0.1..=50.0, "%", "physics.bc.turbulence") {
                            changed = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Hydraulic Diameter", &mut dh, 0.01, 1e-4..=100.0, "m", "physics.bc.turbulence") {
                            mixLen = 0.07 * dh;
                            changed = true;
                        }
                    }
                    TurbSpecMethod::IntensityLength => {
                        if uiKit::formRowF64(ui, tokens, "Turbulent Intensity", &mut intensityPct, 0.5, 0.1..=50.0, "%", "physics.bc.turbulence") {
                            changed = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Turbulent Length Scale", &mut mixLen, 0.002, 1e-5..=10.0, "m", "physics.bc.turbulence") {
                            changed = true;
                        }
                    }
                    TurbSpecMethod::IntensityViscRatio => {
                        if uiKit::formRowF64(ui, tokens, "Turbulent Intensity", &mut intensityPct, 0.5, 0.1..=50.0, "%", "physics.bc.turbulence") {
                            changed = true;
                        }
                        if uiKit::formRowF64(ui, tokens, "Turbulent Viscosity Ratio", &mut viscRatio, 1.0, 0.1..=1e4, "\u{03BC}t/\u{03BC}", "physics.bc.turbulence") {
                            mixLen = (0.07 * 0.1 * (viscRatio / 10.0).sqrt()).clamp(1e-4, 5.0);
                            changed = true;
                        }
                    }
                }
            });

            if changed {
                if method == TurbSpecMethod::Direct {
                    let mut kP = BTreeMap::new();
                    kP.insert("value".into(), BcParamValue::Scalar(kVal));
                    fieldBcs.insert("k".into(), FieldBcConfig { bcType: "fixedValue".into(), params: kP });
                    let mut f2P = BTreeMap::new();
                    f2P.insert("value".into(), BcParamValue::Scalar(f2Val));
                    fieldBcs.insert(turbField2.into(), FieldBcConfig { bcType: "fixedValue".into(), params: f2P });
                } else {
                    let mut kP = BTreeMap::new();
                    kP.insert("intensity".into(), BcParamValue::Scalar((intensityPct / 100.0).clamp(1e-4, 0.99)));
                    kP.insert("value".into(), BcParamValue::Scalar(kVal));
                    fieldBcs.insert("k".into(), FieldBcConfig { bcType: "turbulentIntensityKineticEnergyInlet".into(), params: kP });
                    let f2Bc = if turbField2 == "omega" {
                        "turbulentMixingLengthFrequencyInlet"
                    } else {
                        "turbulentMixingLengthDissipationRateInlet"
                    };
                    let mut f2P = BTreeMap::new();
                    f2P.insert("mixingLength".into(), BcParamValue::Scalar(mixLen.max(1e-5)));
                    f2P.insert("value".into(), BcParamValue::Scalar(f2Val));
                    fieldBcs.insert(turbField2.into(), FieldBcConfig { bcType: f2Bc.into(), params: f2P });
                }
                let mut nP = BTreeMap::new();
                nP.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert("nut".into(), FieldBcConfig { bcType: "calculated".into(), params: nP });
            }
        }
        TurbFamily::Laminar => {}
    }

    if changed {
        rawDraftKey.clear();
        events.physicsChanged = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn renderVofTab(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    patchName: &str,
    kind: BcBoundaryKind,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    events: &mut BcPopupEvents,
    rawDraftKey: &mut String,
) {
    uiKit::rowLabel(ui, tokens, m, "Phase Fraction (0/alpha.water)", tokens.accent, true, false, false);
    ui.add_space(m.gapY * 0.4);
    let curA = fieldBcs.get("alpha.water").cloned();
    let mut changed = false;

    if kind == BcBoundaryKind::Wall {
        let mut useAngle = curA
            .as_ref()
            .is_some_and(|c| c.bcType == "constantAlphaContactAngle");
        let mut theta0 = curA
            .as_ref()
            .and_then(|c| c.params.get("theta0").and_then(|v| v.asF64()))
            .unwrap_or(90.0);
        uiKit::formGrid(ui, &format!("bcVofWall_{patchName}"), |ui| {
            uiKit::formRow(ui, tokens, "Wetting Model", "physics.bc.vof", |ui, fm| {
                let prev = useAngle;
                uiKit::segmentedTabs(
                    ui,
                    tokens,
                    fm,
                    &[(false, "Zero Gradient (90\u{00B0})"), (true, "Contact Angle")],
                    &mut useAngle,
                    false,
                );
                if useAngle != prev {
                    changed = true;
                }
            });
            if useAngle
                && uiKit::formRowF64(ui, tokens, "Contact Angle (theta0)", &mut theta0, 1.0, 0.0..=180.0, "\u{00B0}", "physics.bc.vof")
            {
                changed = true;
            }
        });
        if changed {
            if useAngle {
                let mut np = BTreeMap::new();
                np.insert("theta0".into(), BcParamValue::Scalar(theta0));
                np.insert("limit".into(), BcParamValue::Text("gradient".into()));
                np.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "constantAlphaContactAngle".into(), params: np });
            } else {
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "zeroGradient".into(), params: BTreeMap::new() });
            }
        }
    } else {
        let isOutlet = matches!(
            kind,
            BcBoundaryKind::PressureOutlet | BcBoundaryKind::OpenAtmosphere | BcBoundaryKind::Outflow | BcBoundaryKind::FlowRateOutlet
        );
        let mut useVarHeight = isOutlet
            && curA.as_ref().is_some_and(|c| c.bcType == "variableHeightFlowRate");
        let mut alphaVal = curA
            .as_ref()
            .and_then(|c| c.params.get("inletValue").or_else(|| c.params.get("value")).and_then(|v| v.asF64()))
            .unwrap_or(0.0);
        uiKit::formGrid(ui, &format!("bcVofFlow_{patchName}"), |ui| {
            if isOutlet {
                uiKit::formRow(ui, tokens, "Outlet Model", "physics.bc.vof", |ui, fm| {
                    let prev = useVarHeight;
                    uiKit::segmentedTabs(
                        ui,
                        tokens,
                        fm,
                        &[(false, "inletOutlet"), (true, "variableHeightFlowRate")],
                        &mut useVarHeight,
                        false,
                    );
                    if useVarHeight != prev {
                        changed = true;
                    }
                });
            }
            if !useVarHeight
                && uiKit::formRowF64(ui, tokens, "Liquid Fraction (\u{03B1})", &mut alphaVal, 0.05, 0.0..=1.0, "0=gas, 1=liq", "physics.bc.vof")
            {
                changed = true;
            }
        });
        if changed {
            if useVarHeight {
                let mut np = BTreeMap::new();
                np.insert("lowerBound".into(), BcParamValue::Scalar(0.0));
                np.insert("upperBound".into(), BcParamValue::Scalar(1.0));
                np.insert("value".into(), BcParamValue::Scalar(0.0));
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "variableHeightFlowRate".into(), params: np });
            } else if isOutlet {
                let mut np = BTreeMap::new();
                np.insert("inletValue".into(), BcParamValue::Scalar(alphaVal));
                np.insert("value".into(), BcParamValue::Scalar(alphaVal));
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "inletOutlet".into(), params: np });
            } else {
                let mut np = BTreeMap::new();
                np.insert("value".into(), BcParamValue::Scalar(alphaVal));
                fieldBcs.insert("alpha.water".into(), FieldBcConfig { bcType: "fixedValue".into(), params: np });
            }
        }
    }

    if changed {
        rawDraftKey.clear();
        events.physicsChanged = true;
    }
}

#[allow(clippy::too_many_arguments)]
fn showCopyConditionsDialog(
    ctx: &egui::Context,
    tokens: Tokens,
    state: &mut BcPopupState,
    patchList: &[PatchView],
    useMesh: bool,
    meshObjOpt: Option<&mut MeshObjectState>,
    namedGroups: &mut [NamedPatchGroup],
    events: &mut BcPopupEvents,
) {
    if patchList.is_empty() {
        state.copyDlgOpen = false;
        return;
    }
    if state.copySrcPatch.is_empty() || !patchList.iter().any(|p| p.name == state.copySrcPatch) {
        state.copySrcPatch = patchList[0].name.clone();
        state.copyDstPatches.clear();
    }
    let Some(srcPv) = patchList.iter().find(|p| p.name == state.copySrcPatch) else {
        return;
    };
    let srcKind = srcPv.kind;
    let srcCat = srcKind.categoryIndex();
    let srcSummary = srcPv.summary.clone();
    let compatibleTargets: Vec<&PatchView> = patchList
        .iter()
        .filter(|p| {
            p.name != state.copySrcPatch
                && (state.copyAllowAllFamilies || p.kind.categoryIndex() == srcCat)
        })
        .collect();
    state
        .copyDstPatches
        .retain(|n| compatibleTargets.iter().any(|p| &p.name == n));

    let m = UiMetrics::forCtx(ctx, UiDensity::Form);
    let screen = ctx.content_rect();
    let dlgW = (screen.width() * 0.54).clamp(m.ctrlH * 22.0, m.ctrlH * 32.0);
    let dlgH = (screen.height() * 0.48).clamp(m.ctrlH * 12.0, m.ctrlH * 18.0);
    let familyLbl = match srcCat {
        0 => "Inlets",
        1 => "Outlets",
        2 => "Openings",
        3 => "Walls",
        _ => "Constraints & Interfaces",
    };
    let scopeTxt = if state.copyAllowAllFamilies {
        "All patches (updates role + field BCs)"
    } else {
        "Same boundary family (preserves patch names)"
    };
    let subtitle = format!(
        "{scopeTxt} \u{00B7} {familyLbl} ({})",
        srcKind.label()
    );
    let dstCount = state.copyDstPatches.len();
    let applyLbl = if dstCount > 0 {
        format!("Copy to {dstCount} Patch{}", if dstCount == 1 { "" } else { "es" })
    } else {
        "Copy".to_string()
    };

    let cfg = DialogShellConfig {
        subtitle: Some(&subtitle),
        width: dlgW,
        maxBodyHeight: dlgH,
        mode: DialogMode::Modal,
        allowPopout: false,
        showFooter: true,
        primaryLabel: &applyLbl,
        primaryIcon: Some(SvgIcon::Layers),
        primaryDisabled: dstCount == 0,
        primaryDisabledReason: Some("Select one or more target patches of the same type."),
        cancelLabel: "Cancel",
        showCancel: true,
        forceFront: true,
        resizable: false,
        guideKey: Some("physics.bc.dialog"),
        disableBodyScroll: true,
        ..DialogShellConfig::modal(
            "ffCopyBoundaryConditionsModal",
            "Copy Boundary Conditions",
            SvgIcon::Layers,
        )
    };

    let outcome = DialogShell::show(ctx, tokens, &cfg, |ui| {
        let bodyW = ui.available_width();
        let bodyH = (dlgH - m.ctrlH * 1.1).max(m.ctrlH * 9.0);
        let colW = ((bodyW - m.gapX * 3.0) * 0.5).max(m.ctrlH * 9.5);
        let listH = (bodyH - m.ctrlH * 1.6).max(m.ctrlH * 6.5);
        let shiftHeld = ui.input(|i| i.modifiers.shift);
        let catNames = ["Inlets", "Outlets", "Open / Far-Field", "Walls", "Constraints & Interfaces"];

        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(colW);
                uiKit::splitRow(
                    ui,
                    UiDensity::Inline,
                    |ui, im| {
                        uiKit::rowLabel(ui, tokens, im, "From Boundary Zone", tokens.accent, true, false, false);
                    },
                    |ui, im| {
                        uiKit::chip(ui, tokens, im, &srcSummary, ChipTone::Muted);
                    },
                );
                ui.add_space(m.gapY * 0.4);
                uiKit::card(ui, tokens, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("ffCopyBcFromList")
                        .max_height(listH)
                        .min_scrolled_height(listH)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for (catIdx, catTitle) in catNames.iter().enumerate() {
                                let catPatches: Vec<&PatchView> = patchList
                                    .iter()
                                    .filter(|pv| pv.kind.categoryIndex() == catIdx)
                                    .collect();
                                if catPatches.is_empty() {
                                    continue;
                                }
                                let mut isOpen = !state.copyCollapsedGroups[catIdx];
                                uiKit::collapsibleGroupHeader(ui, tokens, m, &mut isOpen, catTitle, catPatches.len());
                                state.copyCollapsedGroups[catIdx] = !isOpen;
                                if isOpen {
                                    for pv in catPatches {
                                        let isSel = state.copySrcPatch == pv.name;
                                        let pCol = crate::ui::theme::rgbBytes(pv.color);
                                        if uiKit::patchListRow(ui, tokens, m, isSel, pCol, &pv.name, &pv.summary)
                                            .clicked()
                                        {
                                            if state.copySrcPatch != pv.name {
                                                state.copySrcPatch = pv.name.clone();
                                                state.copyDstPatches.clear();
                                                state.copyLastDst = None;
                                            }
                                        }
                                    }
                                }
                                ui.add_space(m.gapY * 0.25);
                            }
                        });
                });
            });

            uiKit::toolbarSep(ui, tokens, m, bodyH);

            ui.vertical(|ui| {
                ui.set_width(colW);
                uiKit::splitRow(
                    ui,
                    UiDensity::Inline,
                    |ui, im| {
                        uiKit::rowLabel(ui, tokens, im, "To Boundary Zones", tokens.accent, true, false, false);
                        if uiKit::toggleChip(
                            ui,
                            tokens,
                            im,
                            if state.copyAllowAllFamilies { "All Patches" } else { "Same Family" },
                            state.copyAllowAllFamilies,
                            tokens.accent,
                            "Toggle copying across different boundary families (updates role and field BCs)",
                        )
                        .clicked()
                        {
                            state.copyAllowAllFamilies = !state.copyAllowAllFamilies;
                        }
                    },
                    |ui, im| {
                        if !compatibleTargets.is_empty() {
                            let allSel = compatibleTargets
                                .iter()
                                .all(|p| state.copyDstPatches.contains(&p.name));
                            if uiKit::pillBtn(
                                ui,
                                tokens,
                                im,
                                if allSel { "None" } else { "All" },
                                None,
                                None,
                                "",
                            )
                            .clicked()
                            {
                                if allSel {
                                    state.copyDstPatches.clear();
                                } else {
                                    for p in &compatibleTargets {
                                        state.copyDstPatches.insert(p.name.clone());
                                    }
                                }
                            }
                        }
                    },
                );
                ui.add_space(m.gapY * 0.4);
                uiKit::card(ui, tokens, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("ffCopyBcToList")
                        .max_height(listH)
                        .min_scrolled_height(listH)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if compatibleTargets.is_empty() {
                                uiKit::statusBanner(
                                    ui,
                                    tokens,
                                    BannerKind::Info,
                                    "No other patches share this type",
                                    Some("Change another patch's boundary type first to copy numeric field data to it."),
                                );
                                return;
                            }
                            let orderedNames: Vec<String> =
                                compatibleTargets.iter().map(|p| p.name.clone()).collect();
                            for pv in &compatibleTargets {
                                let isPicked = state.copyDstPatches.contains(&pv.name);
                                let pCol = crate::ui::theme::rgbBytes(pv.color);
                                if uiKit::patchListRow(ui, tokens, m, isPicked, pCol, &pv.name, &pv.summary)
                                    .clicked()
                                {
                                    if shiftHeld
                                        && let Some(ref anchor) = state.copyLastDst
                                        && let (Some(aPos), Some(bPos)) = (
                                            orderedNames.iter().position(|n| n == anchor),
                                            orderedNames.iter().position(|n| n == &pv.name),
                                        )
                                    {
                                        let (lo, hi) = if aPos <= bPos { (aPos, bPos) } else { (bPos, aPos) };
                                        for n in &orderedNames[lo..=hi] {
                                            state.copyDstPatches.insert(n.clone());
                                        }
                                    } else if isPicked {
                                        state.copyDstPatches.remove(&pv.name);
                                    } else {
                                        state.copyDstPatches.insert(pv.name.clone());
                                    }
                                    state.copyLastDst = Some(pv.name.clone());
                                }
                            }
                        });
                });
            });
        });
    });

    match outcome {
        DialogOutcome::Apply => {
            let srcDataOpt = if useMesh {
                meshObjOpt
                    .as_deref()
                    .and_then(|mo| mo.patches.iter().find(|p| p.name == state.copySrcPatch))
                    .map(|p| (p.roleId.clone(), p.fieldBcs.clone()))
            } else {
                namedGroups
                    .iter()
                    .find(|g| g.name == state.copySrcPatch)
                    .map(|g| (g.roleId.clone(), g.fieldBcs.clone()))
            };
            if let Some((srcRole, srcBcs)) = srcDataOpt {
                if useMesh
                    && let Some(mo) = meshObjOpt
                {
                    for mp in &mut mo.patches {
                        if state.copyDstPatches.contains(&mp.name) && mp.name != state.copySrcPatch {
                            mp.roleId = srcRole.clone();
                            mp.fieldBcs = srcBcs.clone();
                            mp.patchType = freeFOAMProtocol::expectedPolyMeshPatchType(
                                &mp.roleId,
                                &mp.fieldBcs,
                            )
                            .to_string();
                        }
                    }
                } else {
                    for g in namedGroups.iter_mut() {
                        if state.copyDstPatches.contains(&g.name) && g.name != state.copySrcPatch {
                            g.roleId = srcRole.clone();
                            g.fieldBcs = srcBcs.clone();
                        }
                    }
                }
                state.rawDraftKey.clear();
                state.fieldDrafts.clear();
                state.fieldLintErrors.clear();
                events.physicsChanged = true;
            }
            state.copyDlgOpen = false;
        }
        DialogOutcome::Cancel | DialogOutcome::Closed => {
            state.copyDlgOpen = false;
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn renderBcDictTab(
    ui: &mut egui::Ui,
    tokens: Tokens,
    m: UiMetrics,
    innerH: f32,
    patchName: &str,
    roleId: &str,
    activeFields: &[&freeFOAMProtocol::FieldSchema],
    isCompressible: bool,
    rhoDefault: f64,
    turbId: &str,
    schema: &PhysicsSchemaRegistry,
    fieldBcs: &mut BTreeMap<String, FieldBcConfig>,
    state: &mut BcPopupState,
    events: &mut BcPopupEvents,
) {
    if activeFields.is_empty() {
        return;
    }

    let buildFieldText = |fid: &str, bcs: &BTreeMap<String, FieldBcConfig>| -> String {
        if let Some(cfg) = bcs.get(fid) {
            formatOpenFoamBcBlock(&cfg.bcType, &cfg.params, fid, isCompressible, rhoDefault)
        } else {
            let defBcId = schema.defaultBcId(roleId, fid, turbId);
            let mut defParams = BTreeMap::new();
            if let Some(bcDef) = schema.bcType(&defBcId) {
                for p in &bcDef.parameters {
                    defParams.insert(p.key.clone(), p.default.clone());
                }
            }
            formatOpenFoamBcBlock(&defBcId, &defParams, fid, isCompressible, rhoDefault)
        }
    };

    let draftKey = format!("{patchName}::cards::{}", activeFields.len());
    if state.rawDraftKey != draftKey {
        state.rawDraftKey = draftKey;
        state.fieldDrafts.clear();
        state.fieldLintErrors.clear();
        for f in activeFields {
            let txt = buildFieldText(&f.id, fieldBcs);
            let diags = lintOpenFoamFieldBlock(&f.id, &txt, isCompressible);
            state.fieldDrafts.insert(f.id.clone(), txt);
            state.fieldLintErrors.insert(f.id.clone(), diags);
        }
    }

    egui::ScrollArea::vertical()
        .id_salt(("ffBcDictCardsScroll", patchName))
        .max_height(innerH)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            for f in activeFields {
                let fid = f.id.as_str();
                if !state.fieldDrafts.contains_key(fid) {
                    let txt = buildFieldText(fid, fieldBcs);
                    let diags = lintOpenFoamFieldBlock(fid, &txt, isCompressible);
                    state.fieldDrafts.insert(fid.to_string(), txt);
                    state.fieldLintErrors.insert(fid.to_string(), diags);
                }
                let errList = state.fieldLintErrors.get(fid).cloned().unwrap_or_default();
                let errLines: Vec<usize> = errList.iter().map(|d| d.line).collect();
                let mut isOpen = !state.collapsedFields.contains(fid);
                let cardTitle = format!("0/{fid} \u{00B7} {patchName}");
                let Some(buf) = state.fieldDrafts.get_mut(fid) else {
                    continue;
                };

                let (changed, resetClicked) = uiKit::codeBlockCard(
                    ui,
                    tokens,
                    ("bcFieldCard", patchName, fid),
                    &cardTitle,
                    &mut isOpen,
                    buf,
                    "type            fixedValue;\nvalue           uniform 0;",
                    &errLines,
                    errList.len(),
                );
                if isOpen {
                    state.collapsedFields.remove(fid);
                } else {
                    state.collapsedFields.insert(fid.to_string());
                }
                if resetClicked {
                    let fresh = buildFieldText(fid, fieldBcs);
                    let diags = lintOpenFoamFieldBlock(fid, &fresh, isCompressible);
                    *buf = fresh;
                    state.fieldLintErrors.insert(fid.to_string(), diags);
                } else if changed {
                    let diags = lintOpenFoamFieldBlock(fid, buf, isCompressible);
                    let ok = diags.is_empty();
                    state.fieldLintErrors.insert(fid.to_string(), diags);
                    if ok && let Some(cfg) = parseOpenFoamFieldBlock(buf) {
                        fieldBcs.insert(fid.to_string(), cfg);
                        events.physicsChanged = true;
                    }
                }
                if isOpen && let Some(errs) = state.fieldLintErrors.get(fid) && !errs.is_empty() {
                    for d in errs.iter().take(2) {
                        uiKit::row(ui, UiDensity::Inline, |ui, im| {
                            uiKit::chip(ui, tokens, im, &format!("L{}", d.line), ChipTone::Err);
                            uiKit::marqueeLabel(ui, tokens, im, &d.message, tokens.err, false, im.ctrlH * 15.0, false);
                        });
                    }
                }
                ui.add_space(m.gapY * 0.65);
            }
        });
}
