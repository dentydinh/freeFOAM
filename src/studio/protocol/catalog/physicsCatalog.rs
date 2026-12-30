use crate::assetsCatalogGenerated::ff::assets as fb;
use crate::BcParamValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const DEFAULT_FIELDS_FFB: &[u8] = include_bytes!("../../../../assets/physics/fields.ffb");
const DEFAULT_SOLVERS_FFB: &[u8] = include_bytes!("../../../../assets/physics/solvers.ffb");
const DEFAULT_TURBULENCE_FFB: &[u8] = include_bytes!("../../../../assets/physics/turbulenceModels.ffb");
const DEFAULT_BCS_FFB: &[u8] = include_bytes!("../../../../assets/physics/boundaryConditions.ffb");
const DEFAULT_MATERIALS_FFB: &[u8] = include_bytes!("../../../../assets/physics/materials.ffb");
const DEFAULT_SOLVE_CATALOG_FFB: &[u8] = include_bytes!("../../../../assets/physics/solveCatalog.ffb");
const DEFAULT_DICTS_FFB: &[u8] = include_bytes!("../../../../assets/physics/dictSchemas.ffb");

#[derive(Debug, Clone)]
pub struct FieldSchema {
    pub id: String,
    pub label: String,
    pub foamClass: String,
    pub valueKind: String,
    pub dimensionsIncompressible: [i8; 7],
    pub dimensionsCompressible: [i8; 7],
    pub defaultInternalIncompressible: BcParamValue,
    pub defaultInternalCompressible: BcParamValue,
    pub isTurbulence: bool,
    pub isThermal: bool,
    pub isMultiphase: bool,
}

#[derive(Debug, Clone)]
pub struct SolverSchema {
    pub id: String,
    pub label: String,
    pub category: String,
    pub description: String,
    pub timeMode: String,
    pub pressureField: String,
    pub pressureMode: String,
    pub algorithm: String,
    pub requiresThermo: bool,
    pub requiresGravity: bool,
    pub requiresEnergy: bool,
    pub requiresVof: bool,
    pub supportsTurbulence: bool,
    pub baseFields: Vec<String>,
    pub defaultDeltaT: f64,
    pub defaultEndTime: f64,
    pub defaultWriteInterval: f64,
    pub residualFields: Vec<String>,
    pub installed: bool,
}

#[derive(Debug, Clone)]
pub struct TurbulenceModelSchema {
    pub id: String,
    pub label: String,
    pub simulationType: String,
    pub modelKey: String,
    pub fieldsIncompressible: Vec<String>,
    pub fieldsCompressible: Vec<String>,
    pub requiresWallDist: bool,
    pub defaultWallBcs: BTreeMap<String, String>,
    pub defaultInletBcs: BTreeMap<String, String>,
    pub defaultOutletBcs: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct RheologyParamSchema {
    pub key: String,
    pub label: String,
    pub dimensions: [i8; 7],
    pub default: BcParamValue,
}

#[derive(Debug, Clone)]
pub struct RheologyModelSchema {
    pub id: String,
    pub label: String,
    pub params: Vec<RheologyParamSchema>,
}

#[derive(Debug, Clone)]
pub struct PatchRoleSchema {
    pub id: String,
    pub label: String,
    pub color: [u8; 4],
    pub isBoundary: bool,
    pub autoTagPatterns: Vec<String>,
    pub defaultBcByField: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct BcParamSchema {
    pub key: String,
    pub ofKey: String,
    pub label: String,
    pub kind: String,
    pub dimensions: [i8; 7],
    pub default: BcParamValue,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub options: Vec<String>,
    pub ofFormat: Option<String>,
    pub negate: bool,
    pub onlyWhen: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct BcTypeSchema {
    pub id: String,
    pub ofType: String,
    pub label: String,
    pub fields: Vec<String>,
    pub roles: Vec<String>,
    pub prescribesDirichletP: bool,
    pub autoCalc: bool,
    pub parameters: Vec<BcParamSchema>,
    pub extraEntries: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct MaterialTempPoint {
    pub tK: f64,
    pub rho: f64,
    pub mu: f64,
    pub cp: f64,
    pub k: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialSchema {
    pub id: String,
    pub name: String,
    pub phase: String,
    pub category: String,
    pub formula: String,
    pub description: String,
    pub provenance: String,
    pub rho: f64,
    pub nu: f64,
    pub mu: f64,
    pub cp: f64,
    pub k: f64,
    pub pr: f64,
    pub mw: f64,
    pub beta: f64,
    pub tRef: f64,
    pub tempTable: Vec<MaterialTempPoint>,
}

impl MaterialSchema {
    pub fn evaluateAtTemp(&self, tK: f64) -> Self {
        let mut out = self.clone();
        if !tK.is_finite() || tK <= 0.0 || self.tempTable.is_empty() {
            return out;
        }
        let tbl = &self.tempTable;
        let (rho, mu, cp, k) = if tK <= tbl[0].tK {
            let p = tbl[0];
            (p.rho, p.mu, p.cp, p.k)
        } else if tK >= tbl[tbl.len() - 1].tK {
            let p = tbl[tbl.len() - 1];
            (p.rho, p.mu, p.cp, p.k)
        } else {
            let mut res = (self.rho, self.mu, self.cp, self.k);
            for w in tbl.windows(2) {
                let (a, b) = (w[0], w[1]);
                if tK >= a.tK && tK <= b.tK {
                    let span = (b.tK - a.tK).max(1e-9);
                    let f = ((tK - a.tK) / span).clamp(0.0, 1.0);
                    res = (
                        a.rho + (b.rho - a.rho) * f,
                        a.mu + (b.mu - a.mu) * f,
                        a.cp + (b.cp - a.cp) * f,
                        a.k + (b.k - a.k) * f,
                    );
                    break;
                }
            }
            res
        };
        out.rho = crate::catalog::sanitizeCleanF64(rho.max(1e-6));
        out.mu = crate::catalog::sanitizeCleanF64(mu.max(0.0));
        out.cp = crate::catalog::sanitizeCleanF64(cp.max(0.0));
        out.k = crate::catalog::sanitizeCleanF64(k.max(0.0));
        if self.phase.eq_ignore_ascii_case("Fluid") {
            out.nu = crate::catalog::sanitizeCleanF64(out.mu / out.rho);
            out.pr = crate::catalog::sanitizeCleanF64(if out.k > 1e-12 {
                (out.mu * out.cp) / out.k
            } else {
                self.pr
            });
            if self.category.eq_ignore_ascii_case("Gas") {
                out.beta = crate::catalog::sanitizeCleanF64(1.0 / tK);
            }
        } else {
            out.nu = 0.0;
            out.pr = 0.0;
        }
        out.tRef = tK;
        out
    }

    pub fn tempRangeK(&self) -> Option<(f64, f64)> {
        if self.tempTable.len() >= 2 {
            Some((self.tempTable[0].tK, self.tempTable[self.tempTable.len() - 1].tK))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SolveCatalogSchema {
    pub version: u32,
    pub ddtSchemes: Vec<String>,
    pub gradSchemes: Vec<String>,
    pub divVelocitySchemes: Vec<String>,
    pub divScalarSchemes: Vec<String>,
    pub divAlphaSchemes: Vec<String>,
    pub laplacianSchemes: Vec<String>,
    pub interpolationSchemes: Vec<String>,
    pub snGradSchemes: Vec<String>,
    pub wallDistMethods: Vec<String>,
    pub linearSolvers: Vec<String>,
    pub preconditioners: Vec<String>,
    pub smoothers: Vec<String>,
    pub startFromOptions: Vec<String>,
    pub stopAtOptions: Vec<String>,
    pub writeControlOptions: Vec<String>,
    pub writeFormatOptions: Vec<String>,
    pub timeFormatOptions: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DictParamSchema {
    pub key: String,
    pub ofKey: String,
    pub label: String,
    pub kind: String,
    pub dimensions: [i8; 7],
    pub default: BcParamValue,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub options: Vec<String>,
    pub onlyWhen: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct FvOptionSchema {
    pub id: String,
    pub ofType: String,
    pub label: String,
    pub description: String,
    pub parameters: Vec<DictParamSchema>,
}

#[derive(Debug, Clone)]
pub struct FunctionObjectSchema {
    pub id: String,
    pub ofType: String,
    pub label: String,
    pub description: String,
    pub libs: Vec<String>,
    pub parameters: Vec<DictParamSchema>,
}

#[derive(Debug, Clone)]
pub struct RadiationModelSchema {
    pub id: String,
    pub ofType: String,
    pub label: String,
    pub radiationEnabled: bool,
    pub description: String,
    pub parameters: Vec<DictParamSchema>,
}

#[derive(Debug, Clone, Default)]
pub struct PhysicsSchemaRegistry {
    pub fields: Vec<FieldSchema>,
    pub solvers: Vec<SolverSchema>,
    pub turbulenceModels: Vec<TurbulenceModelSchema>,
    pub rheologyModels: Vec<RheologyModelSchema>,
    pub roles: Vec<PatchRoleSchema>,
    pub bcTypes: Vec<BcTypeSchema>,
    pub materials: Vec<MaterialSchema>,
    pub wallDistMethods: Vec<String>,
    pub solveCatalog: SolveCatalogSchema,
    pub fvOptions: Vec<FvOptionSchema>,
    pub functionObjects: Vec<FunctionObjectSchema>,
    pub radiationModels: Vec<RadiationModelSchema>,
}

fn upsertById<T>(target: &mut Vec<T>, incoming: Vec<T>, idOf: fn(&T) -> &str) {
    for item in incoming {
        let itemId = idOf(&item);
        if let Some(existing) = target.iter_mut().find(|x| idOf(x) == itemId) {
            *existing = item;
        } else {
            target.push(item);
        }
    }
}

fn normalizeKey(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn readStrVec(vec: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&str>>>) -> Vec<String> {
    vec.map(|v| v.iter().map(str::to_string).collect()).unwrap_or_default()
}

fn readDims(vec: Option<flatbuffers::Vector<'_, i8>>) -> [i8; 7] {
    let mut out = [0i8; 7];
    if let Some(v) = vec {
        for (i, slot) in out.iter_mut().enumerate() {
            if i < v.len() {
                *slot = v.get(i);
            }
        }
    }
    out
}

fn readRgba(vec: Option<flatbuffers::Vector<'_, u8>>) -> [u8; 4] {
    let mut out = [128u8, 128, 128, 255];
    if let Some(v) = vec {
        for (i, slot) in out.iter_mut().enumerate() {
            if i < v.len() {
                *slot = v.get(i);
            }
        }
    }
    out
}

fn readPairs(vec: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::StringPair<'_>>>>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(v) = vec {
        for p in v.iter() {
            out.insert(
                p.key().unwrap_or_default().to_string(),
                p.val().unwrap_or_default().to_string(),
            );
        }
    }
    out
}

fn readSchemaValue(val: Option<fb::SchemaValue<'_>>) -> BcParamValue {
    let Some(sv) = val else {
        return BcParamValue::Scalar(0.0);
    };
    match sv.kind() {
        fb::SchemaValueKind::Bool => BcParamValue::Bool(sv.boolVal()),
        fb::SchemaValueKind::Number => BcParamValue::Scalar(sv.numVal()),
        fb::SchemaValueKind::Text => BcParamValue::Text(sv.strVal().unwrap_or_default().to_string()),
        fb::SchemaValueKind::Vec3 => {
            let mut a = [0.0f64; 3];
            if let Some(v) = sv.vec3Val() {
                for (i, slot) in a.iter_mut().enumerate() {
                    if i < v.len() {
                        *slot = v.get(i);
                    }
                }
            }
            BcParamValue::Vector3(a)
        }
        _ => BcParamValue::Text(String::new()),
    }
}

fn parseFieldsFfb(bytes: &[u8]) -> anyhow::Result<Vec<FieldSchema>> {
    let root = flatbuffers::root::<fb::AssetsCatalogRoot>(bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(bundle) = root.fields() else {
        return Ok(Vec::new());
    };
    Ok(bundle
        .fields()
        .map(|list| {
            list.iter()
                .map(|f| {
                    let id = f.id().unwrap_or_default().to_string();
                    let mut dimensionsIncompressible = readDims(f.dimensionsIncompressible());
                    if id == "alphat" && dimensionsIncompressible == [1, -1, -1, 0, 0, 0, 0] {
                        dimensionsIncompressible = [0, 2, -1, 0, 0, 0, 0];
                    }
                    FieldSchema {
                        id,
                        label: f.label().unwrap_or_default().to_string(),
                        foamClass: f.foamClass().unwrap_or_default().to_string(),
                        valueKind: f.valueKind().unwrap_or_default().to_string(),
                        dimensionsIncompressible,
                        dimensionsCompressible: readDims(f.dimensionsCompressible()),
                        defaultInternalIncompressible: readSchemaValue(f.defaultInternalIncompressible()),
                        defaultInternalCompressible: readSchemaValue(f.defaultInternalCompressible()),
                        isTurbulence: f.isTurbulence(),
                        isThermal: f.isThermal(),
                        isMultiphase: f.isMultiphase(),
                    }
                })
                .collect()
        })
        .unwrap_or_default())
}

fn parseSolversFfb(bytes: &[u8]) -> anyhow::Result<Vec<SolverSchema>> {
    let root = flatbuffers::root::<fb::AssetsCatalogRoot>(bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(bundle) = root.solvers() else {
        return Ok(Vec::new());
    };
    Ok(bundle
        .solvers()
        .map(|list| {
            list.iter()
                .map(|s| SolverSchema {
                    id: s.id().unwrap_or_default().to_string(),
                    label: s.label().unwrap_or_default().to_string(),
                    category: s.category().unwrap_or_default().to_string(),
                    description: s.description().unwrap_or_default().to_string(),
                    timeMode: s.timeMode().unwrap_or_default().to_string(),
                    pressureField: s.pressureField().unwrap_or_default().to_string(),
                    pressureMode: s.pressureMode().unwrap_or_default().to_string(),
                    algorithm: s.algorithm().unwrap_or_default().to_string(),
                    requiresThermo: s.requiresThermo(),
                    requiresGravity: s.requiresGravity(),
                    requiresEnergy: s.requiresEnergy(),
                    requiresVof: s.requiresVof(),
                    supportsTurbulence: s.supportsTurbulence(),
                    baseFields: readStrVec(s.baseFields()),
                    defaultDeltaT: s.defaultDeltaT(),
                    defaultEndTime: s.defaultEndTime(),
                    defaultWriteInterval: s.defaultWriteInterval(),
                    residualFields: readStrVec(s.residualFields()),
                    installed: s.installed(),
                })
                .collect()
        })
        .unwrap_or_default())
}

fn parseTurbulenceFfb(bytes: &[u8]) -> anyhow::Result<(Vec<TurbulenceModelSchema>, Vec<RheologyModelSchema>)> {
    let root = flatbuffers::root::<fb::AssetsCatalogRoot>(bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(bundle) = root.turbulenceModels() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let models = bundle
        .models()
        .map(|list| {
            list.iter()
                .map(|m| TurbulenceModelSchema {
                    id: m.id().unwrap_or_default().to_string(),
                    label: m.label().unwrap_or_default().to_string(),
                    simulationType: m.simulationType().unwrap_or_default().to_string(),
                    modelKey: m.modelKey().unwrap_or_default().to_string(),
                    fieldsIncompressible: readStrVec(m.fieldsIncompressible()),
                    fieldsCompressible: readStrVec(m.fieldsCompressible()),
                    requiresWallDist: m.requiresWallDist(),
                    defaultWallBcs: readPairs(m.defaultWallBcs()),
                    defaultInletBcs: readPairs(m.defaultInletBcs()),
                    defaultOutletBcs: readPairs(m.defaultOutletBcs()),
                })
                .collect()
        })
        .unwrap_or_default();
    let rheology = bundle
        .rheologyModels()
        .map(|list| {
            list.iter()
                .map(|r| RheologyModelSchema {
                    id: r.id().unwrap_or_default().to_string(),
                    label: r.label().unwrap_or_default().to_string(),
                    params: r
                        .params()
                        .map(|pl| {
                            pl.iter()
                                .map(|p| RheologyParamSchema {
                                    key: p.key().unwrap_or_default().to_string(),
                                    label: p.label().unwrap_or_default().to_string(),
                                    dimensions: readDims(p.dimensions()),
                                    default: readSchemaValue(p.defaultVal()),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((models, rheology))
}

fn parseBoundaryConditionsFfb(bytes: &[u8]) -> anyhow::Result<(Vec<PatchRoleSchema>, Vec<BcTypeSchema>)> {
    let root = flatbuffers::root::<fb::AssetsCatalogRoot>(bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(bundle) = root.boundaryConditions() else {
        return Ok((Vec::new(), Vec::new()));
    };
    let roles = bundle
        .roles()
        .map(|list| {
            list.iter()
                .map(|r| PatchRoleSchema {
                    id: r.id().unwrap_or_default().to_string(),
                    label: r.label().unwrap_or_default().to_string(),
                    color: readRgba(r.color()),
                    isBoundary: r.isBoundary(),
                    autoTagPatterns: readStrVec(r.autoTagPatterns()),
                    defaultBcByField: readPairs(r.defaultBcByField()),
                })
                .collect()
        })
        .unwrap_or_default();
    let bcTypes = bundle
        .bcTypes()
        .map(|list| {
            list.iter()
                .map(|bc| BcTypeSchema {
                    id: bc.id().unwrap_or_default().to_string(),
                    ofType: bc.ofType().unwrap_or_default().to_string(),
                    label: bc.label().unwrap_or_default().to_string(),
                    fields: readStrVec(bc.fields()),
                    roles: readStrVec(bc.roles()),
                    prescribesDirichletP: bc.prescribesDirichletP(),
                    autoCalc: bc.autoCalc(),
                    parameters: bc
                        .parameters()
                        .map(|pl| {
                            pl.iter()
                                .map(|p| BcParamSchema {
                                    key: p.key().unwrap_or_default().to_string(),
                                    ofKey: p.ofKey().unwrap_or_default().to_string(),
                                    label: p.label().unwrap_or_default().to_string(),
                                    kind: p.kind().unwrap_or_default().to_string(),
                                    dimensions: readDims(p.dimensions()),
                                    default: readSchemaValue(p.defaultVal()),
                                    min: p.hasMin().then(|| p.minVal()),
                                    max: p.hasMax().then(|| p.maxVal()),
                                    options: readStrVec(p.options()),
                                    ofFormat: p.ofFormat().map(str::to_string),
                                    negate: p.negate(),
                                    onlyWhen: readPairs(p.onlyWhen()),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    extraEntries: readPairs(bc.extraEntries()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((roles, bcTypes))
}

fn parseMaterialsFfb(bytes: &[u8]) -> anyhow::Result<Vec<MaterialSchema>> {
    let root = flatbuffers::root::<fb::AssetsCatalogRoot>(bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(bundle) = root.materials() else {
        return Ok(Vec::new());
    };
    Ok(bundle
        .materials()
        .map(|list| {
            list.iter()
                .map(|m| MaterialSchema {
                    id: m.id().unwrap_or_default().to_string(),
                    name: m.name().unwrap_or_default().to_string(),
                    phase: m.phase().unwrap_or_default().to_string(),
                    category: m.category().unwrap_or_default().to_string(),
                    formula: m.formula().unwrap_or_default().to_string(),
                    description: m.description().unwrap_or_default().to_string(),
                    provenance: m.provenance().unwrap_or_default().to_string(),
                    rho: m.rho(),
                    nu: m.nu(),
                    mu: m.mu(),
                    cp: m.cp(),
                    k: m.k(),
                    pr: m.pr(),
                    mw: m.mw(),
                    beta: m.beta(),
                    tRef: m.tRef(),
                    tempTable: m
                        .tempTable()
                        .map(|tt| {
                            tt.iter()
                                .map(|pt| MaterialTempPoint {
                                    tK: pt.tK(),
                                    rho: pt.rho(),
                                    mu: pt.mu(),
                                    cp: pt.cp(),
                                    k: pt.k(),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default())
}

fn encodeMaterialsFfb(materials: &[MaterialSchema]) -> Vec<u8> {
    let mut fbb = flatbuffers::FlatBufferBuilder::with_capacity(4096);
    let mut matOffs = Vec::with_capacity(materials.len());
    for m in materials {
        let id = fbb.create_string(&m.id);
        let name = fbb.create_string(&m.name);
        let phase = fbb.create_string(&m.phase);
        let category = fbb.create_string(&m.category);
        let formula = fbb.create_string(&m.formula);
        let description = fbb.create_string(&m.description);
        let provenance = fbb.create_string(&m.provenance);
        let tt: Vec<fb::MaterialTempPointAsset> = m
            .tempTable
            .iter()
            .map(|pt| fb::MaterialTempPointAsset::new(pt.tK, pt.rho, pt.mu, pt.cp, pt.k))
            .collect();
        let tempTable = (!tt.is_empty()).then(|| fbb.create_vector(&tt));
        let off = fb::MaterialSchemaAsset::create(
            &mut fbb,
            &fb::MaterialSchemaAssetArgs {
                id: Some(id),
                name: Some(name),
                phase: Some(phase),
                category: Some(category),
                formula: Some(formula),
                description: Some(description),
                provenance: Some(provenance),
                rho: m.rho,
                nu: m.nu,
                mu: m.mu,
                cp: m.cp,
                k: m.k,
                pr: m.pr,
                mw: m.mw,
                beta: m.beta,
                tRef: m.tRef,
                tempTable,
            },
        );
        matOffs.push(off);
    }
    let matsVec = fbb.create_vector(&matOffs);
    let bundle = fb::MaterialsBundle::create(
        &mut fbb,
        &fb::MaterialsBundleArgs {
            version: 1,
            materials: Some(matsVec),
        },
    );
    let root = fb::AssetsCatalogRoot::create(
        &mut fbb,
        &fb::AssetsCatalogRootArgs {
            materials: Some(bundle),
            ..Default::default()
        },
    );
    fbb.finish(root, None);
    fbb.finished_data().to_vec()
}

fn parseSolveCatalogFfb(bytes: &[u8]) -> anyhow::Result<SolveCatalogSchema> {
    let root = flatbuffers::root::<fb::AssetsCatalogRoot>(bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(c) = root.solveCatalog() else {
        return Ok(SolveCatalogSchema::default());
    };
    Ok(SolveCatalogSchema {
        version: c.version(),
        ddtSchemes: readStrVec(c.ddtSchemes()),
        gradSchemes: readStrVec(c.gradSchemes()),
        divVelocitySchemes: readStrVec(c.divVelocitySchemes()),
        divScalarSchemes: readStrVec(c.divScalarSchemes()),
        divAlphaSchemes: readStrVec(c.divAlphaSchemes()),
        laplacianSchemes: readStrVec(c.laplacianSchemes()),
        interpolationSchemes: readStrVec(c.interpolationSchemes()),
        snGradSchemes: readStrVec(c.snGradSchemes()),
        wallDistMethods: readStrVec(c.wallDistMethods()),
        linearSolvers: readStrVec(c.linearSolvers()),
        preconditioners: readStrVec(c.preconditioners()),
        smoothers: readStrVec(c.smoothers()),
        startFromOptions: readStrVec(c.startFromOptions()),
        stopAtOptions: readStrVec(c.stopAtOptions()),
        writeControlOptions: readStrVec(c.writeControlOptions()),
        writeFormatOptions: readStrVec(c.writeFormatOptions()),
        timeFormatOptions: readStrVec(c.timeFormatOptions()),
    })
}

fn parseDictParams(
    vec: Option<flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<fb::DictParamAsset<'_>>>>,
) -> Vec<DictParamSchema> {
    vec.map(|pl| {
        pl.iter()
            .map(|p| DictParamSchema {
                key: p.key().unwrap_or_default().to_string(),
                ofKey: p.ofKey().unwrap_or_default().to_string(),
                label: p.label().unwrap_or_default().to_string(),
                kind: p.kind().unwrap_or_default().to_string(),
                dimensions: readDims(p.dimensions()),
                default: readSchemaValue(p.defaultVal()),
                min: p.hasMin().then(|| p.minVal()),
                max: p.hasMax().then(|| p.maxVal()),
                options: readStrVec(p.options()),
                onlyWhen: readPairs(p.onlyWhen()),
            })
            .collect()
    })
    .unwrap_or_default()
}

fn parseDictSchemasFfb(
    bytes: &[u8],
) -> anyhow::Result<(Vec<FvOptionSchema>, Vec<FunctionObjectSchema>, Vec<RadiationModelSchema>)> {
    let root = flatbuffers::root::<fb::AssetsCatalogRoot>(bytes).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some(bundle) = root.dictSchemas() else {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    };
    let fvOptions = bundle
        .fvOptions()
        .map(|list| {
            list.iter()
                .map(|x| FvOptionSchema {
                    id: x.id().unwrap_or_default().to_string(),
                    ofType: x.ofType().unwrap_or_default().to_string(),
                    label: x.label().unwrap_or_default().to_string(),
                    description: x.description().unwrap_or_default().to_string(),
                    parameters: parseDictParams(x.parameters()),
                })
                .collect()
        })
        .unwrap_or_default();
    let functionObjects = bundle
        .functionObjects()
        .map(|list| {
            list.iter()
                .map(|x| FunctionObjectSchema {
                    id: x.id().unwrap_or_default().to_string(),
                    ofType: x.ofType().unwrap_or_default().to_string(),
                    label: x.label().unwrap_or_default().to_string(),
                    description: x.description().unwrap_or_default().to_string(),
                    libs: readStrVec(x.libs()),
                    parameters: parseDictParams(x.parameters()),
                })
                .collect()
        })
        .unwrap_or_default();
    let radiationModels = bundle
        .radiationModels()
        .map(|list| {
            list.iter()
                .map(|x| RadiationModelSchema {
                    id: x.id().unwrap_or_default().to_string(),
                    ofType: x.ofType().unwrap_or_default().to_string(),
                    label: x.label().unwrap_or_default().to_string(),
                    radiationEnabled: x.radiationEnabled(),
                    description: x.description().unwrap_or_default().to_string(),
                    parameters: parseDictParams(x.parameters()),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok((fvOptions, functionObjects, radiationModels))
}

impl PhysicsSchemaRegistry {
    pub fn loadDefault() -> anyhow::Result<Self> {
        let fields = parseFieldsFfb(DEFAULT_FIELDS_FFB)?;
        let solvers = parseSolversFfb(DEFAULT_SOLVERS_FFB)?;
        let (turbulenceModels, rheologyModels) = parseTurbulenceFfb(DEFAULT_TURBULENCE_FFB)?;
        let (roles, bcTypes) = parseBoundaryConditionsFfb(DEFAULT_BCS_FFB)?;
        let materials = parseMaterialsFfb(DEFAULT_MATERIALS_FFB)?;
        let solveCatalog = parseSolveCatalogFfb(DEFAULT_SOLVE_CATALOG_FFB)?;
        let (fvOptions, functionObjects, radiationModels) = parseDictSchemasFfb(DEFAULT_DICTS_FFB)?;

        Ok(Self {
            fields,
            solvers,
            turbulenceModels,
            rheologyModels,
            roles,
            bcTypes,
            materials,
            wallDistMethods: solveCatalog.wallDistMethods.clone(),
            solveCatalog,
            fvOptions,
            functionObjects,
            radiationModels,
        })
    }

    pub fn userSchemaDir() -> PathBuf {
        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = std::env::var_os("APPDATA")
                && !appdata.is_empty()
            {
                return PathBuf::from(appdata).join("freeFOAM").join("physics");
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
                && !xdg.is_empty()
            {
                return PathBuf::from(xdg).join("freeFOAM").join("physics");
            }
            if let Some(home) = std::env::var_os("HOME")
                && !home.is_empty()
            {
                return PathBuf::from(home).join(".config").join("freeFOAM").join("physics");
            }
        }
        std::env::temp_dir().join("freeFOAM").join("physics")
    }

    pub fn loadWithOverrides(caseDir: Option<&Path>) -> Self {
        let mut reg = Self::loadDefault().unwrap_or_default();
        reg.mergeDir(&Self::userSchemaDir());
        if let Some(dir) = caseDir {
            reg.mergeDir(&dir.join("freeFOAM").join("physics"));
        }
        reg
    }

    fn mergeDir(&mut self, dir: &Path) {
        if !dir.is_dir() {
            return;
        }
        if let Ok(raw) = fs::read(dir.join("fields.ffb"))
            && let Ok(parsed) = parseFieldsFfb(&raw)
        {
            upsertById(&mut self.fields, parsed, |x| &x.id);
        }
        if let Ok(raw) = fs::read(dir.join("solvers.ffb"))
            && let Ok(parsed) = parseSolversFfb(&raw)
        {
            upsertById(&mut self.solvers, parsed, |x| &x.id);
        }
        if let Ok(raw) = fs::read(dir.join("turbulenceModels.ffb"))
            && let Ok((models, rheo)) = parseTurbulenceFfb(&raw)
        {
            upsertById(&mut self.turbulenceModels, models, |x| &x.id);
            upsertById(&mut self.rheologyModels, rheo, |x| &x.id);
        }
        if let Ok(raw) = fs::read(dir.join("boundaryConditions.ffb"))
            && let Ok((roles, bcs)) = parseBoundaryConditionsFfb(&raw)
        {
            upsertById(&mut self.roles, roles, |x| &x.id);
            upsertById(&mut self.bcTypes, bcs, |x| &x.id);
        }
        if let Ok(raw) = fs::read(dir.join("materials.ffb"))
            && let Ok(parsed) = parseMaterialsFfb(&raw)
        {
            upsertById(&mut self.materials, parsed, |x| &x.id);
        }
        if let Ok(raw) = fs::read(dir.join("solveCatalog.ffb"))
            && let Ok(parsed) = parseSolveCatalogFfb(&raw)
        {
            if !parsed.wallDistMethods.is_empty() {
                self.wallDistMethods = parsed.wallDistMethods.clone();
            }
            self.solveCatalog = parsed;
        }
        if let Ok(raw) = fs::read(dir.join("dictSchemas.ffb"))
            && let Ok((fvo, fo, rad)) = parseDictSchemasFfb(&raw)
        {
            upsertById(&mut self.fvOptions, fvo, |x| &x.id);
            upsertById(&mut self.functionObjects, fo, |x| &x.id);
            upsertById(&mut self.radiationModels, rad, |x| &x.id);
        }
    }

    pub fn exportDefaultSchemas(targetDir: &Path) -> anyhow::Result<usize> {
        fs::create_dir_all(targetDir)?;
        let files: [(&str, &[u8]); 7] = [
            ("fields.ffb", DEFAULT_FIELDS_FFB),
            ("solvers.ffb", DEFAULT_SOLVERS_FFB),
            ("turbulenceModels.ffb", DEFAULT_TURBULENCE_FFB),
            ("boundaryConditions.ffb", DEFAULT_BCS_FFB),
            ("materials.ffb", DEFAULT_MATERIALS_FFB),
            ("solveCatalog.ffb", DEFAULT_SOLVE_CATALOG_FFB),
            ("dictSchemas.ffb", DEFAULT_DICTS_FFB),
        ];
        for (name, content) in files {
            fs::write(targetDir.join(name), content)?;
        }
        Ok(files.len())
    }

    pub fn saveCustomMaterial(&mut self, mat: MaterialSchema) -> anyhow::Result<PathBuf> {
        anyhow::ensure!(
            !mat.id.trim().is_empty()
                && mat.rho.is_finite()
                && mat.rho > 0.0
                && mat.cp.is_finite()
                && mat.cp >= 0.0
                && mat.tRef.is_finite()
                && mat.tRef > 0.0
                && mat.nu.is_finite()
                && mat.nu >= 0.0
                && mat.mu.is_finite()
                && mat.mu >= 0.0,
            "invalid material properties for '{}'",
            mat.id
        );
        upsertById(&mut self.materials, vec![mat], |x| &x.id);
        let dir = Self::userSchemaDir();
        fs::create_dir_all(&dir)?;
        let path = dir.join("materials.ffb");
        let payload = encodeMaterialsFfb(&self.materials);
        fs::write(&path, payload)?;
        Ok(path)
    }

    pub fn mergeDiscoveredSolvers(&mut self, binNames: &[String]) {
        for rawBin in binNames {
            let name = Path::new(rawBin.trim())
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(rawBin.trim())
                .trim_end_matches(".exe");
            if name.is_empty() {
                continue;
            }
            if let Some(existing) = self.solvers.iter_mut().find(|s| s.id == name) {
                existing.installed = true;
            } else if name.ends_with("Foam") {
                self.solvers.push(SolverSchema {
                    id: name.to_string(),
                    label: name.to_string(),
                    category: "CustomUser".to_string(),
                    description: format!("Discovered OpenFOAM solver binary ({name})"),
                    timeMode: "steady".to_string(),
                    pressureField: "p".to_string(),
                    pressureMode: "kinematic".to_string(),
                    algorithm: "SIMPLE".to_string(),
                    requiresThermo: false,
                    requiresGravity: false,
                    requiresEnergy: false,
                    requiresVof: false,
                    supportsTurbulence: true,
                    baseFields: vec!["U".to_string(), "p".to_string()],
                    defaultDeltaT: 1.0,
                    defaultEndTime: 1000.0,
                    defaultWriteInterval: 100.0,
                    residualFields: vec!["U".to_string(), "p".to_string()],
                    installed: true,
                });
            }
        }
    }

    pub fn solver(&self, id: &str) -> Option<&SolverSchema> {
        self.solvers.iter().find(|s| s.id == id)
    }

    pub fn turbulence(&self, id: &str) -> Option<&TurbulenceModelSchema> {
        self.turbulenceModels.iter().find(|t| t.id == id)
    }

    pub fn field(&self, id: &str) -> Option<&FieldSchema> {
        self.fields.iter().find(|f| f.id == id)
    }

    pub fn role(&self, id: &str) -> Option<&PatchRoleSchema> {
        self.roles.iter().find(|r| r.id == id)
    }

    pub fn bcType(&self, id: &str) -> Option<&BcTypeSchema> {
        self.bcTypes.iter().find(|b| b.id == id)
    }

    pub fn material(&self, idOrName: &str) -> Option<&MaterialSchema> {
        let query = idOrName.trim();
        if query.is_empty() {
            return None;
        }
        if let Some(m) = self.materials.iter().find(|m| m.id == query || m.name == query) {
            return Some(m);
        }
        if let Some(m) = self.materials.iter().find(|m| {
            m.id.eq_ignore_ascii_case(query)
                || m.name.eq_ignore_ascii_case(query)
                || m.formula.eq_ignore_ascii_case(query)
        }) {
            return Some(m);
        }
        let normQ = normalizeKey(query);
        if normQ.is_empty() {
            return None;
        }
        if let Some(m) = self.materials.iter().find(|m| {
            normalizeKey(&m.id) == normQ
                || normalizeKey(&m.name) == normQ
                || normalizeKey(&m.formula) == normQ
        }) {
            return Some(m);
        }
        self.materials
            .iter()
            .find(|m| normalizeKey(&m.name).starts_with(&normQ))
    }

    pub fn resolveActiveFields(&self, solverId: &str, turbId: &str) -> Vec<&FieldSchema> {
        let Some(solver) = self.solver(solverId) else {
            return Vec::new();
        };
        let mut orderedIds: Vec<&str> = Vec::new();
        for fid in &solver.baseFields {
            if !orderedIds.contains(&fid.as_str()) {
                orderedIds.push(fid.as_str());
            }
        }
        if solver.supportsTurbulence
            && let Some(turb) = self.turbulence(turbId)
        {
            let extra = if solver.requiresThermo || solver.requiresEnergy {
                &turb.fieldsCompressible
            } else {
                &turb.fieldsIncompressible
            };
            for fid in extra {
                if !orderedIds.contains(&fid.as_str()) {
                    orderedIds.push(fid.as_str());
                }
            }
        }
        orderedIds
            .into_iter()
            .filter_map(|fid| self.field(fid))
            .collect()
    }

    pub fn defaultBcId(&self, roleId: &str, fieldId: &str, turbId: &str) -> String {
        if let Some(turb) = self.turbulence(turbId) {
            let map = match roleId {
                "wall" => Some(&turb.defaultWallBcs),
                "inlet" => Some(&turb.defaultInletBcs),
                "outlet" => Some(&turb.defaultOutletBcs),
                _ => None,
            };
            if let Some(m) = map
                && let Some(bcId) = m.get(fieldId)
            {
                return bcId.clone();
            }
        }
        if let Some(role) = self.role(roleId)
            && let Some(bcId) = role.defaultBcByField.get(fieldId)
        {
            return bcId.clone();
        }
        "zeroGradient".to_string()
    }

}
