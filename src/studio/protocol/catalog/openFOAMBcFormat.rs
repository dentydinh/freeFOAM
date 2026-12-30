use crate::catalog::physicsCatalog::{FieldSchema, PhysicsSchemaRegistry};
use crate::wire::binCodec;
use crate::wire::rpc::{BcParamValue, FieldBcConfig};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const BC_CACHE_MAGIC: &[u8; 4] = b"FFBC";
const BC_CACHE_VERSION: u32 = 1;

pub const BC_DOC_SECTION_PREFIX: &str = "/* \u{2550}\u{2550} 0/";
pub const BC_DOC_SECTION_SUFFIX: &str = " \u{2550}\u{2550} */";

pub struct FormattedOpenFoamBc {
    pub ofType: String,
    pub extraParams: Vec<(String, String)>,
    pub mainVal: String,
    pub skipNonUniform: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BcLintDiag {
    pub line: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BcCacheEntry {
    name: String,
    roleId: String,
    fieldBcs: BTreeMap<String, FieldBcConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BcCachePayload {
    version: u32,
    entries: Vec<BcCacheEntry>,
}

pub fn formatOpenFoamScalar(v: f64) -> String {
    if !v.is_finite() || v == 0.0 {
        return "0".to_string();
    }
    let neg = v.is_sign_negative();
    let absV = v.abs();
    let sci = format!("{absV:.8e}");
    let Some((mantRaw, expRaw)) = sci.split_once('e') else {
        return "0".to_string();
    };
    let exp: i32 = expRaw.parse().unwrap_or(0);
    let mut digits = mantRaw.replace('.', "");
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let mut body = if (-4..=6).contains(&exp) {
        let intPos = exp + 1;
        if intPos <= 0 {
            let zeros = "0".repeat((-intPos) as usize);
            format!("0.{zeros}{digits}")
        } else if (intPos as usize) >= digits.len() {
            let zeros = "0".repeat(intPos as usize - digits.len());
            format!("{digits}{zeros}")
        } else {
            let split = intPos as usize;
            format!("{}.{}", &digits[..split], &digits[split..])
        }
    } else if digits.len() == 1 {
        format!("{digits}e{exp}")
    } else {
        format!("{}.{}e{exp}", &digits[..1], &digits[1..])
    };
    if body == "0" {
        return body;
    }
    if neg {
        body.insert(0, '-');
    }
    body
}

pub fn sanitizeCleanF64(v: f64) -> f64 {
    if !v.is_finite() || v == 0.0 {
        return 0.0;
    }
    let cleaned = formatOpenFoamScalar(v);
    let parsed = cleaned.parse::<f64>().unwrap_or(v);
    if parsed == 0.0 { 0.0 } else { parsed }
}

pub fn parseOpenFoamVec3(raw: &str) -> Option<[f64; 3]> {
    let mut s = raw.trim();
    if let Some(rest) = s.strip_prefix("uniform") {
        s = rest.trim();
    } else if let Some(rest) = s.strip_prefix("constant") {
        s = rest.trim();
    }
    let inner = s.strip_prefix('(')?.strip_suffix(')')?.trim();
    let mut parts = inner.split_whitespace();
    let x = parts.next()?.parse::<f64>().ok()?;
    let y = parts.next()?.parse::<f64>().ok()?;
    let z = parts.next()?.parse::<f64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some([sanitizeCleanF64(x), sanitizeCleanF64(y), sanitizeCleanF64(z)])
}

pub fn parseOpenFoamParamValue(raw: &str) -> BcParamValue {
    let tr = raw.trim();
    if tr.starts_with("nonuniform") {
        return BcParamValue::Text(tr.to_string());
    }
    if let Some(vec3) = parseOpenFoamVec3(tr) {
        return BcParamValue::Vector3(vec3);
    }
    let mut cleaned = tr;
    if let Some(rest) = cleaned.strip_prefix("uniform") {
        cleaned = rest.trim();
    } else if let Some(rest) = cleaned.strip_prefix("constant") {
        cleaned = rest.trim();
    }
    if let Ok(num) = cleaned.parse::<f64>() {
        return BcParamValue::Scalar(sanitizeCleanF64(num));
    }
    if cleaned.eq_ignore_ascii_case("true") {
        return BcParamValue::Bool(true);
    }
    if cleaned.eq_ignore_ascii_case("false") {
        return BcParamValue::Bool(false);
    }
    BcParamValue::Text(cleaned.to_string())
}

pub fn inferRoleFromDiskBcs(
    patchType: &str,
    fieldBcs: &BTreeMap<String, FieldBcConfig>,
    pField: &str,
) -> String {
    if let Some(u) = fieldBcs.get("U") {
        match u.bcType.as_str() {
            "symmetry" | "symmetryPlane" | "empty" | "wedge" | "cyclic" | "cyclicAMI"
            | "cyclicACMI" => return "symmetry".into(),
            "noSlip"
            | "slip"
            | "partialSlip"
            | "translatingWallVelocity"
            | "movingWallVelocity"
            | "rotatingWallVelocity"
            | "fixedShearStress" => return "wall".into(),
            "flowRateInletVelocity"
            | "swirlFlowRateInletVelocity"
            | "surfaceNormalFixedValue"
            | "cylindricalInletVelocity"
            | "pressureInletVelocity"
            | "pressureDirectedInletVelocity"
            | "freestreamVelocity"
            | "freestream"
            | "pressureInletOutletVelocity"
            | "atmBoundaryLayerInletVelocity" => return "inlet".into(),
            "flowRateOutletVelocity"
            | "matchedFlowRateOutletVelocity"
            | "inletOutlet"
            | "outletInlet"
            | "advective"
            | "waveTransmissive" => return "outlet".into(),
            "fixedValue" | "fixedValueVector" => {
                if patchType == "wall" {
                    return "wall".into();
                }
                return "inlet".into();
            }
            "zeroGradient" => {
                if patchType != "wall"
                    && fieldBcs.get(pField).is_some_and(|p| {
                        matches!(
                            p.bcType.as_str(),
                            "fixedValue"
                                | "totalPressure"
                                | "prghTotalPressure"
                                | "prghPressure"
                                | "prghTotalHydrostaticPressure"
                                | "advective"
                                | "waveTransmissive"
                                | "zeroGradient"
                        )
                    })
                {
                    return "outlet".into();
                }
            }
            _ => {}
        }
    }
    match patchType {
        "symmetry" | "symmetryPlane" | "empty" | "wedge" | "cyclic" | "cyclicAMI" | "cyclicACMI" => {
            "symmetry".into()
        }
        _ => "wall".into(),
    }
}

pub fn expectedPolyMeshPatchType(
    roleId: &str,
    fieldBcs: &BTreeMap<String, FieldBcConfig>,
) -> &'static str {
    if let Some(u) = fieldBcs.get("U") {
        match u.bcType.as_str() {
            "symmetry" => return "symmetry",
            "symmetryPlane" => return "symmetryPlane",
            "empty" => return "empty",
            "wedge" => return "wedge",
            "cyclic" => return "cyclic",
            "cyclicAMI" => return "cyclicAMI",
            "cyclicACMI" => return "cyclicACMI",
            "noSlip"
            | "slip"
            | "partialSlip"
            | "translatingWallVelocity"
            | "movingWallVelocity"
            | "rotatingWallVelocity"
            | "fixedShearStress" => return "wall",
            "flowRateInletVelocity"
            | "swirlFlowRateInletVelocity"
            | "surfaceNormalFixedValue"
            | "cylindricalInletVelocity"
            | "pressureInletVelocity"
            | "pressureDirectedInletVelocity"
            | "pressureInletOutletVelocity"
            | "flowRateOutletVelocity"
            | "matchedFlowRateOutletVelocity"
            | "inletOutlet"
            | "freestreamVelocity"
            | "freestream" => return "patch",
            _ => {}
        }
    }
    match roleId {
        "wall" => "wall",
        "symmetry" => "symmetry",
        "empty" => "empty",
        "wedge" => "wedge",
        "cyclicAMI" => "cyclicAMI",
        _ => "patch",
    }
}

pub fn formatOpenFoamBcDict(
    bcType: &str,
    params: &BTreeMap<String, BcParamValue>,
    fieldId: &str,
    isCompressible: bool,
    rhoDefault: f64,
) -> FormattedOpenFoamBc {
    if bcType == "__raw__" {
        let rawBody = params
            .get("__rawBody")
            .and_then(|v| v.asStr())
            .unwrap_or("")
            .to_string();
        return FormattedOpenFoamBc {
            ofType: "__raw__".into(),
            extraParams: Vec::new(),
            mainVal: rawBody,
            skipNonUniform: false,
        };
    }

    let mut ofType = match bcType {
        "fixedValueTemp" | "fixedValueVector" | "fixedValueScalar" | "fixedValueTurb" => "fixedValue",
        "inletOutletScalar" | "inletOutletVector" => "inletOutlet",
        "compressibleAlphatWallFunction" => {
            if isCompressible {
                "compressible::alphatWallFunction"
            } else {
                "alphatJayatillekeWallFunction"
            }
        }
        other => other,
    };
    if !isCompressible
        && matches!(
            ofType,
            "compressible::alphatWallFunction" | "compressible::alphatJayatillekeWallFunction"
        )
    {
        ofType = "alphatJayatillekeWallFunction";
    }

    let mut extraParams: Vec<(String, String)> = Vec::new();
    let mut mainVal = String::new();
    let mut skipNonUniform = false;

    if ofType == "flowRateInletVelocity" || ofType == "flowRateOutletVelocity" {
        let isOutlet = ofType == "flowRateOutletVelocity";
        let isMass = params
            .get("rateMode")
            .and_then(|v| v.asStr())
            .map(|s| s == "massFlowRate")
            .unwrap_or_else(|| params.contains_key("massFlowRate"));
        let rateKey = if isMass {
            "massFlowRate"
        } else {
            "volumetricFlowRate"
        };
        let q = params
            .get(rateKey)
            .and_then(|v| v.asF64())
            .or_else(|| params.get("flowRate").and_then(|v| v.asF64()))
            .unwrap_or(0.01);
        extraParams.push((rateKey.into(), format!("constant {}", formatOpenFoamScalar(q))));
        if isMass {
            if isCompressible || params.contains_key("rho") {
                let rhoName = params
                    .get("rho")
                    .and_then(|v| v.asStr())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("rho");
                extraParams.push(("rho".into(), rhoName.into()));
            }
            let rhoKey = if isOutlet { "rhoOutlet" } else { "rhoInlet" };
            let rhoVal = params
                .get(rhoKey)
                .or_else(|| params.get("rhoInlet"))
                .or_else(|| params.get("rhoOutlet"))
                .and_then(|v| v.asF64())
                .unwrap_or(rhoDefault);
            extraParams.push((rhoKey.into(), formatOpenFoamScalar(rhoVal)));
        }
        if !isOutlet
            && let Some(extrap) = params.get("extrapolateProfile").and_then(|v| v.asBool())
            && extrap
        {
            extraParams.push(("extrapolateProfile".into(), "true".into()));
        }
        mainVal = params
            .get("value")
            .and_then(|v| v.asVec3())
            .map(|a| {
                format!(
                    "uniform ({} {} {})",
                    formatOpenFoamScalar(a[0]),
                    formatOpenFoamScalar(a[1]),
                    formatOpenFoamScalar(a[2])
                )
            })
            .unwrap_or_else(|| "uniform (0 0 0)".into());
    } else if ofType == "surfaceNormalFixedValue" {
        let spd = params
            .get("speed")
            .and_then(|v| v.asF64())
            .or_else(|| params.get("refValue").and_then(|v| v.asF64()).map(|x| x.abs()))
            .unwrap_or(1.0);
        extraParams.push((
            "refValue".into(),
            format!("uniform {}", formatOpenFoamScalar(-spd.abs())),
        ));
    } else {
        for (k, v) in params {
            if k == "__rawBody" || k == "rateMode" {
                continue;
            }
            if ofType == "waveTransmissive" && k == "field" {
                continue;
            }
            let outKey = if k == "prt" && fieldId == "alphat" {
                "Prt"
            } else {
                k.as_str()
            };
            let formatted = match v {
                BcParamValue::Scalar(s) => {
                    let cs = formatOpenFoamScalar(*s);
                    let isFunction1Scalar = (outKey == "omega" && ofType == "rotatingWallVelocity")
                        || (matches!(outKey, "Q" | "Ta")
                            && ofType == "externalWallHeatFluxTemperature")
                        || (matches!(outKey, "axialVelocity" | "radialVelocity" | "rpm")
                            && ofType == "cylindricalInletVelocity")
                        || (matches!(outKey, "flowRate" | "rpm")
                            && ofType == "swirlFlowRateInletVelocity");
                    let isBareScalar = matches!(
                        outKey,
                        "rhoInlet"
                            | "rhoOutlet"
                            | "Cmu"
                            | "kappa"
                            | "E"
                            | "Prt"
                            | "gamma"
                            | "intensity"
                            | "mixingLength"
                            | "lInf"
                            | "fieldInf"
                            | "theta0"
                            | "lowerBound"
                            | "upperBound"
                            | "emissivity"
                            | "relaxation"
                    );
                    if isFunction1Scalar {
                        format!("constant {cs}")
                    } else if isBareScalar {
                        cs
                    } else {
                        format!("uniform {cs}")
                    }
                }
                BcParamValue::Vector3(arr) => {
                    let vx = formatOpenFoamScalar(arr[0]);
                    let vy = formatOpenFoamScalar(arr[1]);
                    let vz = formatOpenFoamScalar(arr[2]);
                    if k == "U" && ofType == "translatingWallVelocity" {
                        format!("constant ({vx} {vy} {vz})")
                    } else if matches!(k.as_str(), "origin" | "axis")
                        || (k == "tau" && ofType == "fixedShearStress")
                    {
                        format!("({vx} {vy} {vz})")
                    } else {
                        format!("uniform ({vx} {vy} {vz})")
                    }
                }
                BcParamValue::Text(w) => {
                    if w.starts_with("nonuniform") {
                        skipNonUniform = true;
                    }
                    w.clone()
                }
                BcParamValue::Bool(b) => {
                    if *b {
                        "true".into()
                    } else {
                        "false".into()
                    }
                }
            };
            if outKey == "value" {
                mainVal = formatted;
            } else {
                extraParams.push((outKey.to_string(), formatted));
            }
        }
        if mainVal.is_empty()
            && matches!(
                ofType,
                "fixedValue"
                    | "inletOutlet"
                    | "totalPressure"
                    | "prghTotalPressure"
                    | "prghPressure"
                    | "prghTotalHydrostaticPressure"
                    | "pressureInletVelocity"
                    | "pressureDirectedInletVelocity"
                    | "pressureInletOutletVelocity"
                    | "fixedFluxPressure"
                    | "cylindricalInletVelocity"
                    | "swirlFlowRateInletVelocity"
                    | "matchedFlowRateOutletVelocity"
                    | "translatingWallVelocity"
                    | "movingWallVelocity"
                    | "fixedShearStress"
                    | "externalWallHeatFluxTemperature"
                    | "totalTemperature"
                    | "inletOutletTotalTemperature"
                    | "compressible::turbulentTemperatureCoupledBaffleMixed"
                    | "compressible::turbulentTemperatureRadCoupledMixed"
                    | "turbulentIntensityKineticEnergyInlet"
                    | "turbulentMixingLengthDissipationRateInlet"
                    | "turbulentMixingLengthFrequencyInlet"
                    | "constantAlphaContactAngle"
                    | "variableHeightFlowRate"
                    | "advective"
                    | "waveTransmissive"
                    | "freestreamVelocity"
                    | "freestreamPressure"
                    | "freestream"
                    | "calculated"
                    | "kqRWallFunction"
                    | "epsilonWallFunction"
                    | "omegaWallFunction"
                    | "nutkWallFunction"
                    | "nutUSpaldingWallFunction"
                    | "nutUWallFunction"
                    | "nutLowReWallFunction"
                    | "nutkRoughWallFunction"
                    | "alphatWallFunction"
                    | "compressible::alphatWallFunction"
                    | "alphatJayatillekeWallFunction"
                    | "compressible::alphatJayatillekeWallFunction"
            )
        {
            mainVal = if fieldId == "U" {
                "uniform (0 0 0)".into()
            } else if fieldId == "T" {
                "uniform 300".into()
            } else if (fieldId == "p" || fieldId == "p_rgh") && isCompressible {
                "uniform 101325".into()
            } else if fieldId == "k" {
                "uniform 0.375".into()
            } else if fieldId == "epsilon" || fieldId == "omega" {
                "uniform 1".into()
            } else {
                "uniform 0".into()
            };
        }
    }

    FormattedOpenFoamBc {
        ofType: ofType.into(),
        extraParams,
        mainVal,
        skipNonUniform,
    }
}

pub fn formatOpenFoamBcBlock(
    bcType: &str,
    params: &BTreeMap<String, BcParamValue>,
    fieldId: &str,
    isCompressible: bool,
    rhoDefault: f64,
) -> String {
    let f = formatOpenFoamBcDict(bcType, params, fieldId, isCompressible, rhoDefault);
    if f.ofType == "__raw__" {
        return f.mainVal;
    }
    let mut lines = vec![format!("type            {};", f.ofType)];
    for (k, v) in f.extraParams {
        lines.push(format!("{k:<15} {v};"));
    }
    if !f.mainVal.is_empty() {
        lines.push(format!("value           {};", f.mainVal));
    }
    lines.join("\n")
}

#[allow(clippy::too_many_arguments)]
pub fn formatPatchAllFieldsDoc(
    patchName: &str,
    activeFields: &[&FieldSchema],
    roleId: &str,
    fieldBcs: &BTreeMap<String, FieldBcConfig>,
    isCompressible: bool,
    rhoDefault: f64,
    turbId: &str,
    schema: &PhysicsSchemaRegistry,
) -> String {
    let mut sections: Vec<String> = Vec::with_capacity(activeFields.len());
    for field in activeFields {
        let header = format!(
            "{}{} \u{00B7} {patchName}{}",
            BC_DOC_SECTION_PREFIX, field.id, BC_DOC_SECTION_SUFFIX
        );
        let body = if let Some(cfg) = fieldBcs.get(&field.id) {
            formatOpenFoamBcBlock(&cfg.bcType, &cfg.params, &field.id, isCompressible, rhoDefault)
        } else {
            let defBcId = schema.defaultBcId(roleId, &field.id, turbId);
            let mut defParams = BTreeMap::new();
            if let Some(bcDef) = schema.bcType(&defBcId) {
                for p in &bcDef.parameters {
                    defParams.insert(p.key.clone(), p.default.clone());
                }
            }
            formatOpenFoamBcBlock(&defBcId, &defParams, &field.id, isCompressible, rhoDefault)
        };
        sections.push(format!("{header}\n{body}"));
    }
    sections.join("\n\n")
}

fn parseSectionHeaderField(line: &str) -> Option<String> {
    let tr = line.trim();
    if !tr.starts_with("/*") || !tr.ends_with("*/") {
        return None;
    }
    let idx = tr.find("0/")?;
    let rest = &tr[idx + 2..];
    let fid: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
        .collect();
    if fid.is_empty() { None } else { Some(fid) }
}

fn hasCommaNumberTypo(s: &str) -> bool {
    let bytes = s.as_bytes();
    for i in 1..bytes.len().saturating_sub(1) {
        if bytes[i] == b',' && bytes[i - 1].is_ascii_digit() && bytes[i + 1].is_ascii_digit() {
            return true;
        }
    }
    false
}

fn hasVectorCommaTypo(s: &str) -> bool {
    let mut depth = 0i32;
    for ch in s.chars() {
        match ch {
            '(' => depth += 1,
            ')' => depth = (depth - 1).max(0),
            ',' if depth > 0 => return true,
            _ => {}
        }
    }
    false
}

pub fn lintOpenFoamFieldBlock(
    fieldId: &str,
    text: &str,
    isCompressible: bool,
) -> Vec<BcLintDiag> {
    let wrapped = format!(
        "{}{fieldId} \u{00B7} patch{}\n{text}",
        BC_DOC_SECTION_PREFIX, BC_DOC_SECTION_SUFFIX
    );
    lintOpenFoamBcDoc(&wrapped, isCompressible)
        .into_iter()
        .map(|d| BcLintDiag {
            line: d.line.saturating_sub(1).max(1),
            message: d.message,
        })
        .collect()
}

pub fn parseOpenFoamFieldBlock(text: &str) -> Option<FieldBcConfig> {
    let wrapped = format!(
        "{}F \u{00B7} patch{}\n{text}",
        BC_DOC_SECTION_PREFIX, BC_DOC_SECTION_SUFFIX
    );
    parsePatchAllFieldsDoc(&wrapped).remove("F")
}

pub fn lintOpenFoamBcDoc(text: &str, isCompressible: bool) -> Vec<BcLintDiag> {
    let mut diags: Vec<BcLintDiag> = Vec::new();
    let mut parenDepth: i32 = 0;
    let mut braceDepth: i32 = 0;
    let mut bracketDepth: i32 = 0;
    let mut curField: Option<(String, usize)> = None;
    let mut curType: Option<String> = None;
    let mut curHasAnyEntry = false;
    let mut inBlockComment = false;

    let flushSection = |fieldOpt: &Option<(String, usize)>,
                        typeOpt: &Option<String>,
                        hasAny: bool,
                        out: &mut Vec<BcLintDiag>| {
        if let Some((fid, startLine)) = fieldOpt
            && hasAny
            && typeOpt.is_none()
        {
            out.push(BcLintDiag {
                line: *startLine,
                message: format!("0/{fid}: Missing required 'type <bcType>;' entry"),
            });
        }
    };

    for (idx, rawLine) in text.lines().enumerate() {
        let lineNum = idx + 1;
        if let Some(fid) = parseSectionHeaderField(rawLine) {
            flushSection(&curField, &curType, curHasAnyEntry, &mut diags);
            curField = Some((fid, lineNum));
            curType = None;
            curHasAnyEntry = false;
            continue;
        }

        let mut line = rawLine.trim();
        if inBlockComment {
            if let Some(endPos) = line.find("*/") {
                line = line[endPos + 2..].trim();
                inBlockComment = false;
            } else {
                continue;
            }
        }
        if let Some(cPos) = line.find("//") {
            line = line[..cPos].trim();
        }
        if line.starts_with("/*") {
            if let Some(endPos) = line.find("*/") {
                line = line[endPos + 2..].trim();
            } else {
                inBlockComment = true;
                continue;
            }
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        curHasAnyEntry = true;

        for ch in line.chars() {
            match ch {
                '(' => parenDepth += 1,
                ')' => parenDepth -= 1,
                '{' => braceDepth += 1,
                '}' => braceDepth -= 1,
                '[' => bracketDepth += 1,
                ']' => bracketDepth -= 1,
                _ => {}
            }
        }
        if parenDepth < 0 {
            diags.push(BcLintDiag { line: lineNum, message: "Unmatched ')' parenthesis".into() });
            parenDepth = 0;
        }
        if braceDepth < 0 {
            diags.push(BcLintDiag { line: lineNum, message: "Unmatched '}' brace".into() });
            braceDepth = 0;
        }
        if bracketDepth < 0 {
            diags.push(BcLintDiag { line: lineNum, message: "Unmatched ']' bracket".into() });
            bracketDepth = 0;
        }

        if hasCommaNumberTypo(line) {
            diags.push(BcLintDiag {
                line: lineNum,
                message: "Use decimal point '.' instead of ',' in numbers".into(),
            });
        } else if hasVectorCommaTypo(line) {
            diags.push(BcLintDiag {
                line: lineNum,
                message: "OpenFOAM vectors use spaces '(x y z)', not commas".into(),
            });
        }

        if braceDepth == 0
            && parenDepth == 0
            && !line.ends_with(';')
            && !line.ends_with('{')
            && !line.ends_with('}')
            && !line.ends_with('(')
            && !line.ends_with(')')
        {
            diags.push(BcLintDiag {
                line: lineNum,
                message: "Missing ';' at end of OpenFOAM entry".into(),
            });
        }

        if braceDepth == 0
            && let Some(stmt) = line.strip_suffix(';')
        {
            let mut parts = stmt.split_whitespace();
            if let Some(key) = parts.next() {
                let valRest = stmt[key.len()..].trim();
                if key == "type" {
                    let bc = valRest.trim_matches('"').to_string();
                    if bc == "waveTransmissive" && !isCompressible {
                        diags.push(BcLintDiag {
                            line: lineNum,
                            message: "waveTransmissive requires compressible thermo:psi; use advective".into(),
                        });
                    }
                    curType = Some(bc);
                } else if matches!(
                    key,
                    "massFlowRate" | "volumetricFlowRate" | "Q" | "Ta" | "omega"
                ) && valRest.starts_with("uniform")
                {
                    diags.push(BcLintDiag {
                        line: lineNum,
                        message: format!("'{key}' is a Function1 in v2412: use 'constant', not 'uniform'"),
                    });
                } else if key == "U"
                    && curType.as_deref() == Some("translatingWallVelocity")
                    && valRest.starts_with("uniform")
                {
                    diags.push(BcLintDiag {
                        line: lineNum,
                        message: "translatingWallVelocity 'U' is Function1<vector>: use 'constant (vx vy vz)'".into(),
                    });
                } else if key == "rhoInlet"
                    && curType.as_deref() == Some("flowRateOutletVelocity")
                {
                    diags.push(BcLintDiag {
                        line: lineNum,
                        message: "flowRateOutletVelocity uses 'rhoOutlet', not 'rhoInlet'".into(),
                    });
                } else if matches!(key, "valueFraction" | "inletDirection")
                    && !valRest.starts_with("uniform")
                    && !valRest.starts_with("nonuniform")
                {
                    diags.push(BcLintDiag {
                        line: lineNum,
                        message: format!("'{key}' is a Field in v2412: prefix with 'uniform'"),
                    });
                }
            }
        }
    }

    flushSection(&curField, &curType, curHasAnyEntry, &mut diags);
    let lastLine = text.lines().count().max(1);
    if parenDepth > 0 {
        diags.push(BcLintDiag { line: lastLine, message: "Unclosed '(' parenthesis".into() });
    }
    if braceDepth > 0 {
        diags.push(BcLintDiag { line: lastLine, message: "Unclosed '{' brace".into() });
    }
    if bracketDepth > 0 {
        diags.push(BcLintDiag { line: lastLine, message: "Unclosed '[' bracket".into() });
    }
    diags
}

pub fn parsePatchAllFieldsDoc(text: &str) -> BTreeMap<String, FieldBcConfig> {
    let mut sections: Vec<(String, Vec<&str>)> = Vec::new();
    for line in text.lines() {
        if let Some(fid) = parseSectionHeaderField(line) {
            sections.push((fid, Vec::new()));
        } else if let Some(last) = sections.last_mut() {
            last.1.push(line);
        }
    }

    let mut out = BTreeMap::new();
    for (fid, bodyLines) in sections {
        let bodyRaw = bodyLines.join("\n").trim().to_string();
        if bodyRaw.is_empty() {
            continue;
        }
        let hasComplex = bodyRaw.contains('{')
            || bodyRaw.contains('}')
            || bodyRaw.contains('#')
            || bodyRaw.contains("table")
            || bodyRaw.contains("coded");
        if hasComplex {
            let mut pm = BTreeMap::new();
            pm.insert("__rawBody".into(), BcParamValue::Text(bodyRaw));
            out.insert(fid, FieldBcConfig { bcType: "__raw__".into(), params: pm });
            continue;
        }

        let mut bcType = String::new();
        let mut params = BTreeMap::new();
        let mut parsedClean = true;
        for rawLine in &bodyLines {
            let mut l = rawLine.trim();
            if let Some(c) = l.find("//") {
                l = l[..c].trim();
            }
            if l.is_empty() {
                continue;
            }
            let Some(stmt) = l.strip_suffix(';') else {
                parsedClean = false;
                break;
            };
            let mut ws = stmt.split_whitespace();
            let Some(key) = ws.next() else {
                continue;
            };
            let valStr = stmt[key.len()..].trim();
            if key == "type" {
                bcType = valStr.trim_matches('"').to_string();
            } else {
                params.insert(key.to_string(), parseOpenFoamParamValue(valStr));
            }
        }
        if !parsedClean || bcType.is_empty() {
            let mut pm = BTreeMap::new();
            pm.insert("__rawBody".into(), BcParamValue::Text(bodyRaw));
            out.insert(fid, FieldBcConfig { bcType: "__raw__".into(), params: pm });
            continue;
        }
        if bcType == "flowRateInletVelocity" || bcType == "flowRateOutletVelocity" {
            if params.contains_key("massFlowRate") {
                params.insert("rateMode".into(), BcParamValue::Text("massFlowRate".into()));
            } else if params.contains_key("volumetricFlowRate") {
                params.insert("rateMode".into(), BcParamValue::Text("volumetricFlowRate".into()));
            }
        }
        if bcType == "surfaceNormalFixedValue"
            && let Some(rv) = params.get("refValue").and_then(|v| v.asF64())
        {
            params.insert("speed".into(), BcParamValue::Scalar(sanitizeCleanF64(rv.abs())));
        }
        out.insert(fid, FieldBcConfig { bcType, params });
    }
    out
}

pub fn saveBcDiskCache(
    caseDir: &Path,
    entries: &[(String, String, BTreeMap<String, FieldBcConfig>)],
) -> anyhow::Result<()> {
    let payload = BcCachePayload {
        version: BC_CACHE_VERSION,
        entries: entries
            .iter()
            .map(|(name, roleId, fieldBcs)| BcCacheEntry {
                name: name.clone(),
                roleId: roleId.clone(),
                fieldBcs: fieldBcs.clone(),
            })
            .collect(),
    };
    let encoded = binCodec::toBytes(&payload).map_err(|e| anyhow::anyhow!("{e}"))?;
    let mut bytes = Vec::with_capacity(BC_CACHE_MAGIC.len() + encoded.len());
    bytes.extend_from_slice(BC_CACHE_MAGIC);
    bytes.extend_from_slice(&encoded);
    let dir = caseDir.join("freeFOAM");
    fs::create_dir_all(&dir)?;
    let target = dir.join("bcCache.ffb");
    let tmp = dir.join("bcCache.ffb.tmp");
    fs::write(&tmp, &bytes)?;
    fs::rename(&tmp, &target)?;
    Ok(())
}

pub fn loadBcDiskCache(
    caseDir: &Path,
) -> BTreeMap<String, (String, BTreeMap<String, FieldBcConfig>)> {
    let mut out = BTreeMap::new();
    let path = caseDir.join("freeFOAM").join("bcCache.ffb");
    let Ok(bytes) = fs::read(path) else {
        return out;
    };
    if bytes.len() <= BC_CACHE_MAGIC.len() || &bytes[..BC_CACHE_MAGIC.len()] != BC_CACHE_MAGIC {
        return out;
    }
    let Ok(payload) = binCodec::fromBytes::<BcCachePayload>(&bytes[BC_CACHE_MAGIC.len()..]) else {
        return out;
    };
    if payload.version != BC_CACHE_VERSION {
        return out;
    }
    for e in payload.entries {
        out.insert(e.name, (e.roleId, e.fieldBcs));
    }
    out
}

pub fn summarizePatchBcCompact(
    roleId: &str,
    fieldBcs: &BTreeMap<String, FieldBcConfig>,
    pField: &str,
    hasThermal: bool,
    hasVof: bool,
) -> String {
    if let Some(u) = fieldBcs.get("U") {
        match u.bcType.as_str() {
            "symmetry" => return "Symmetry".into(),
            "symmetryPlane" => return "SymPlane".into(),
            "empty" => return "Empty 2D".into(),
            "wedge" => return "Wedge".into(),
            "cyclic" | "cyclicAMI" | "cyclicACMI" => return "Cyclic AMI".into(),
            _ => {}
        }
    }
    if roleId == "symmetry" {
        return "Symmetry".into();
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(u) = fieldBcs.get("U") {
        match u.bcType.as_str() {
            "__raw__" => parts.push("Custom U".into()),
            "flowRateInletVelocity" | "flowRateOutletVelocity" => {
                let isMass = u
                    .params
                    .get("rateMode")
                    .and_then(|v| v.asStr())
                    .map(|s| s == "massFlowRate")
                    .unwrap_or_else(|| u.params.contains_key("massFlowRate"));
                if isMass {
                    let m = u
                        .params
                        .get("massFlowRate")
                        .and_then(|v| v.asF64())
                        .or_else(|| u.params.get("flowRate").and_then(|v| v.asF64()))
                        .unwrap_or(0.5);
                    parts.push(format!("{m:.3} kg/s"));
                } else {
                    let q = u
                        .params
                        .get("volumetricFlowRate")
                        .and_then(|v| v.asF64())
                        .or_else(|| u.params.get("flowRate").and_then(|v| v.asF64()))
                        .unwrap_or(0.01);
                    parts.push(format!("{q:.3} m\u{00B3}/s"));
                }
            }
            "swirlFlowRateInletVelocity" => {
                let q = u.params.get("flowRate").and_then(|v| v.asF64()).unwrap_or(0.01);
                parts.push(format!("Swirl {q:.3} m\u{00B3}/s"));
            }
            "matchedFlowRateOutletVelocity" => {
                let src = u.params.get("inletPatch").and_then(|v| v.asStr()).unwrap_or("inlet");
                parts.push(format!("Match {src}"));
            }
            "surfaceNormalFixedValue" => {
                let v = u
                    .params
                    .get("speed")
                    .and_then(|x| x.asF64())
                    .or_else(|| u.params.get("refValue").and_then(|x| x.asF64()).map(|n| n.abs()))
                    .unwrap_or(1.0);
                parts.push(format!("{v:.2} m/s"));
            }
            "cylindricalInletVelocity" => parts.push("Swirl".into()),
            "fixedValue" | "fixedValueVector" => {
                let v = u.params.get("value").and_then(|x| x.asVec3()).unwrap_or([0.0, 0.0, 0.0]);
                parts.push(format!("({:.1},{:.1},{:.1})", v[0], v[1], v[2]));
            }
            "pressureInletVelocity" | "pressureDirectedInletVelocity" | "pressureInletOutletVelocity" => {
                let p0 = fieldBcs
                    .get(pField)
                    .and_then(|p| p.params.get("p0").or_else(|| p.params.get("value")).and_then(|v| v.asF64()))
                    .unwrap_or(101325.0);
                parts.push(format!("{p0:.0} Pa"));
            }
            "freestreamVelocity" | "freestream" => {
                let v = u
                    .params
                    .get("freestreamValue")
                    .and_then(|x| x.asVec3())
                    .unwrap_or([10.0, 0.0, 0.0]);
                let mag = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                parts.push(format!("U\u{221E}={mag:.1} m/s"));
            }
            "inletOutlet" => {
                let p = fieldBcs
                    .get(pField)
                    .and_then(|x| {
                        x.params
                            .get("value")
                            .or_else(|| x.params.get("p0"))
                            .or_else(|| x.params.get("p"))
                            .or_else(|| x.params.get("fieldInf"))
                            .and_then(|v| v.asF64())
                    })
                    .unwrap_or(101325.0);
                parts.push(format!("{p:.0} Pa"));
            }
            "zeroGradient" => parts.push("Outflow".into()),
            "noSlip" => parts.push("No-Slip".into()),
            "slip" => parts.push("Slip".into()),
            "partialSlip" => parts.push("PartSlip".into()),
            "translatingWallVelocity" => parts.push("Transl".into()),
            "movingWallVelocity" => parts.push("Moving".into()),
            "rotatingWallVelocity" => parts.push("Rotating".into()),
            "fixedShearStress" => parts.push("Shear".into()),
            other => parts.push(other.into()),
        }
    } else if roleId == "outlet" {
        let p = fieldBcs
            .get(pField)
            .and_then(|x| x.params.get("value").or_else(|| x.params.get("p0")).and_then(|v| v.asF64()))
            .unwrap_or(101325.0);
        parts.push(format!("{p:.0} Pa"));
    } else if roleId == "wall" {
        parts.push("No-Slip".into());
    } else {
        parts.push("Unset".into());
    }

    if hasThermal
        && let Some(t) = fieldBcs.get("T")
    {
        if t.bcType == "__raw__" {
            parts.push("Custom T".into());
        } else if t.bcType == "zeroGradient" {
            parts.push("Adiab".into());
        } else if t.bcType.contains("Coupled") {
            parts.push("CHT".into());
        } else if t.bcType == "externalWallHeatFluxTemperature" {
            let mode = t.params.get("mode").and_then(|x| x.asStr()).unwrap_or("flux");
            if mode == "power" {
                let q = t.params.get("Q").and_then(|x| x.asF64()).unwrap_or(0.0);
                parts.push(format!("{q:.0} W"));
            } else if mode == "coefficient" {
                let h = t.params.get("h").and_then(|x| x.asF64()).unwrap_or(10.0);
                if let Some(ta) = t.params.get("Ta").and_then(|x| x.asF64()) {
                    parts.push(format!("h={h:.0} \u{00B7} {ta:.0} K"));
                } else {
                    parts.push(format!("h={h:.0}"));
                }
            } else {
                let q = t.params.get("q").and_then(|x| x.asF64()).unwrap_or(0.0);
                parts.push(format!("{q:.0} W/m\u{00B2}"));
            }
        } else if let Some(tv) = t
            .params
            .get("value")
            .or_else(|| t.params.get("T0"))
            .or_else(|| t.params.get("inletValue"))
            .or_else(|| t.params.get("freestreamValue"))
            .and_then(|x| x.asF64())
        {
            parts.push(format!("{tv:.0} K"));
        }
    } else if hasThermal && roleId == "wall" {
        parts.push("Adiab".into());
    }

    if hasVof
        && let Some(a) = fieldBcs.get("alpha.water")
    {
        if a.bcType == "constantAlphaContactAngle" {
            let th = a.params.get("theta0").and_then(|x| x.asF64()).unwrap_or(90.0);
            parts.push(format!("\u{03B8}={th:.0}\u{00B0}"));
        } else if let Some(av) = a
            .params
            .get("value")
            .or_else(|| a.params.get("inletValue"))
            .and_then(|x| x.asF64())
        {
            parts.push(format!("\u{03B1}={av:.2}"));
        }
    }

    parts.join(" \u{00B7} ")
}

