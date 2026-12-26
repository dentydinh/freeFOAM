use crate::ui::theme::Tokens;
use crate::ui::uiKit::{self, DropdownWidth, UiDensity, UiMetrics};
use egui::{Grid, Ui};
use freeFOAMProtocol::{
    DictParamSchema, DimensionSet, DisplayUnitConverter,
};
use freeFOAMProtocol::BcParamValue;
use std::collections::BTreeMap;

struct ParamSpecRef<'a> {
    key: &'a str,
    label: &'a str,
    kind: &'a str,
    dimensions: [i8; 7],
    default: &'a BcParamValue,
    min: Option<f64>,
    max: Option<f64>,
    options: &'a [String],
    onlyWhen: &'a BTreeMap<String, String>,
}

impl<'a> From<&'a DictParamSchema> for ParamSpecRef<'a> {
    fn from(s: &'a DictParamSchema) -> Self {
        Self {
            key: &s.key,
            label: &s.label,
            kind: &s.kind,
            dimensions: s.dimensions,
            default: &s.default,
            min: s.min,
            max: s.max,
            options: &s.options,
            onlyWhen: &s.onlyWhen,
        }
    }
}

fn defaultFromParts(kind: &str, default: &BcParamValue, options: &[String]) -> BcParamValue {
    match kind {
        "bool" => BcParamValue::Bool(default.asBool().unwrap_or(false)),
        "scalar" => BcParamValue::Scalar(default.asF64().unwrap_or(0.0)),
        "vector3" => BcParamValue::Vector3(default.asVec3().unwrap_or([0.0; 3])),
        "enum" => BcParamValue::Text(
            default
                .asStr()
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| options.first().cloned())
                .unwrap_or_default(),
        ),
        "text" => BcParamValue::Text(default.asStr().unwrap_or_default().to_string()),
        _ => default.clone(),
    }
}

fn paramMatchesExpected(val: &BcParamValue, expected: &str) -> bool {
    match val {
        BcParamValue::Text(a) => a == expected,
        BcParamValue::Bool(a) => (*a && expected == "true") || (!*a && expected == "false"),
        BcParamValue::Scalar(a) => expected.parse::<f64>().is_ok_and(|n| (*a - n).abs() < 1e-12),
        BcParamValue::Vector3(_) => false,
    }
}

fn specListIsVisible(
    onlyWhen: &BTreeMap<String, String>,
    params: &BTreeMap<String, BcParamValue>,
    allSpecs: &[ParamSpecRef<'_>],
) -> bool {
    for (k, expected) in onlyWhen {
        if let Some(val) = params.get(k) {
            if !paramMatchesExpected(val, expected) {
                return false;
            }
        } else if let Some(spec) = allSpecs.iter().find(|s| s.key == k) {
            let defVal = defaultFromParts(spec.kind, spec.default, spec.options);
            if !paramMatchesExpected(&defVal, expected) {
                return false;
            }
        } else {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn showParamRefsForm(
    ui: &mut Ui,
    tokens: Tokens,
    idSalt: &str,
    specs: &[ParamSpecRef<'_>],
    params: &mut BTreeMap<String, BcParamValue>,
    isKinematicP: bool,
    pressureDisplayInPa: &mut bool,
    rho: f64,
) -> bool {
    let visibleIndices: Vec<usize> = specs
        .iter()
        .enumerate()
        .filter(|(_, s)| specListIsVisible(s.onlyWhen, params, specs))
        .map(|(i, _)| i)
        .collect();

    if visibleIndices.is_empty() {
        return false;
    }

    let mut changed = false;
    let fm = UiMetrics::forUi(ui, UiDensity::Form);

    Grid::new(idSalt)
        .num_columns(2)
        .spacing([fm.gapX + 0.5 * fm.x, fm.gapY])
        .show(ui, |ui| {
            for idx in visibleIndices {
                let spec = &specs[idx];
                let currentVal = params
                    .get(spec.key)
                    .cloned()
                    .unwrap_or_else(|| defaultFromParts(spec.kind, spec.default, spec.options));

                uiKit::row(ui, UiDensity::Form, |ui, m| {
                    uiKit::rowLabel(
                        ui,
                        tokens,
                        m,
                        spec.label,
                        tokens.textMuted,
                        false,
                        false,
                        false,
                    );
                    if matches!(spec.kind, "scalar" | "vector3") && spec.dimensions != [0; 7] {
                        let sym = DimensionSet(spec.dimensions).siSymbol();
                        uiKit::monoChip(ui, tokens, m, &sym);
                    }
                });

                uiKit::row(ui, UiDensity::Form, |ui, m| match spec.kind {
                    "scalar" => {
                        let minV = spec.min.unwrap_or(f64::NEG_INFINITY);
                        let maxV = spec.max.unwrap_or(f64::INFINITY);
                        let mut rawVal = currentVal
                            .asF64()
                            .unwrap_or_else(|| spec.default.asF64().unwrap_or(0.0));

                        if isKinematicP && spec.dimensions == [0, 2, -2, 0, 0, 0, 0] {
                            if *pressureDisplayInPa {
                                let mut paVal = DisplayUnitConverter::kinematicPToPa(rawVal, rho);
                                let paMin = if minV.is_finite() {
                                    DisplayUnitConverter::kinematicPToPa(minV, rho)
                                } else {
                                    f64::NEG_INFINITY
                                };
                                let paMax = if maxV.is_finite() {
                                    DisplayUnitConverter::kinematicPToPa(maxV, rho)
                                } else {
                                    f64::INFINITY
                                };
                                let step = (paVal.abs() * 0.02).max(0.1);
                                let tip = format!("OpenFOAM 0/p value: {:.4} m²/s²", rawVal);
                                if uiKit::dragF64(
                                    ui,
                                    tokens,
                                    m,
                                    &mut paVal,
                                    step,
                                    paMin..=paMax,
                                    "",
                                    "Pa",
                                    4,
                                    &tip,
                                ) {
                                    let kinNext = DisplayUnitConverter::paToKinematicP(paVal, rho);
                                    params.insert(spec.key.to_string(), BcParamValue::Scalar(kinNext));
                                    changed = true;
                                }
                            } else {
                                let step = (rawVal.abs() * 0.02).max(0.01);
                                if uiKit::dragF64(
                                    ui,
                                    tokens,
                                    m,
                                    &mut rawVal,
                                    step,
                                    minV..=maxV,
                                    "",
                                    "m²/s²",
                                    4,
                                    "",
                                ) {
                                    params.insert(spec.key.to_string(), BcParamValue::Scalar(rawVal));
                                    changed = true;
                                }
                            }

                            if uiKit::toggleChip(
                                ui,
                                tokens,
                                m,
                                "m²/s² | Pa",
                                *pressureDisplayInPa,
                                tokens.accent,
                                "Toggle between kinematic (m²/s²) and static pressure (Pa)",
                            )
                            .clicked()
                            {
                                *pressureDisplayInPa = !*pressureDisplayInPa;
                            }
                        } else if spec.dimensions == [0, 0, 0, 1, 0, 0, 0] {
                            let celsius = DisplayUnitConverter::kelvinToCelsius(rawVal);
                            let tip = format!("{celsius:.2} °C");
                            if uiKit::dragF64(
                                ui,
                                tokens,
                                m,
                                &mut rawVal,
                                0.5,
                                minV..=maxV,
                                "",
                                "K",
                                3,
                                &tip,
                            ) {
                                params.insert(spec.key.to_string(), BcParamValue::Scalar(rawVal));
                                changed = true;
                            }
                        } else {
                            let step = (rawVal.abs() * 0.02).max(1e-4);
                            if uiKit::dragF64(
                                ui,
                                tokens,
                                m,
                                &mut rawVal,
                                step,
                                minV..=maxV,
                                "",
                                "",
                                5,
                                "",
                            ) {
                                params.insert(spec.key.to_string(), BcParamValue::Scalar(rawVal));
                                changed = true;
                            }
                        }
                    }
                    "vector3" => {
                        let mut v = currentVal.asVec3().unwrap_or([0.0, 0.0, 0.0]);
                        let step = (v[0].abs().max(v[1].abs()).max(v[2].abs()) * 0.02).max(0.05);
                        if uiKit::vec3Input(ui, tokens, m, &mut v, step, f64::NEG_INFINITY..=f64::INFINITY, "", 4) {
                            params.insert(spec.key.to_string(), BcParamValue::Vector3(v));
                            changed = true;
                        }
                    }
                    "enum" => {
                        let currentTxt = currentVal
                            .asStr()
                            .map(str::to_string)
                            .unwrap_or_else(|| spec.options.first().cloned().unwrap_or_default());
                        uiKit::dropdown(
                            ui,
                            tokens,
                            m,
                            (idSalt, spec.key),
                            &currentTxt,
                            DropdownWidth::Fill,
                            |ui, dm| {
                                for opt in spec.options {
                                    if uiKit::dropdownItem(ui, tokens, dm, currentTxt == *opt, opt) {
                                        params.insert(
                                            spec.key.to_string(),
                                            BcParamValue::Text(opt.clone()),
                                        );
                                        changed = true;
                                    }
                                }
                            },
                        );
                    }
                    "bool" => {
                        let b = currentVal.asBool().unwrap_or(false);
                        if uiKit::toggleChip(
                            ui,
                            tokens,
                            m,
                            if b { "ON" } else { "OFF" },
                            b,
                            tokens.accent,
                            "Toggle boolean parameter",
                        )
                        .clicked()
                        {
                            params.insert(spec.key.to_string(), BcParamValue::Bool(!b));
                            changed = true;
                        }
                    }
                    _ => {
                        let mut txt = currentVal.asStr().unwrap_or_default().to_string();
                        if uiKit::textInput(ui, tokens, m, &mut txt, ui.available_width(), "").changed() {
                            params.insert(spec.key.to_string(), BcParamValue::Text(txt));
                            changed = true;
                        }
                    }
                });

                ui.end_row();
            }
        });

    changed
}

pub fn showDictParamsForm(
    ui: &mut Ui,
    tokens: Tokens,
    idSalt: &str,
    specs: &[DictParamSchema],
    params: &mut BTreeMap<String, BcParamValue>,
) -> bool {
    let refs: Vec<ParamSpecRef<'_>> = specs.iter().map(ParamSpecRef::from).collect();
    let mut dummyPa = false;
    showParamRefsForm(ui, tokens, idSalt, &refs, params, false, &mut dummyPa, 1.2)
}
