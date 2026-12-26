use crate::ui::svgIcons::{SvgIcon, paintSvg};
use crate::ui::theme::Tokens;
use crate::ui::uiKit::{self, ChipTone, DropdownWidth, UiDensity, UiMetrics};
use egui::{Align, Color32, CornerRadius, FontId, Layout, RichText, Sense, Stroke, Ui, vec2};
use egui_plot::{HoverPosition, Line, Plot, PlotBounds, PlotPoints};
use freeFOAMProtocol::{ActiveProcessDto, CaseMonitorEntryDto, TelemetrySample};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotTab {
    Residuals,
    Processes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotCanvasTint {
    MatteGray,
    SlateGray,
    Dark,
}

impl PlotCanvasTint {
    pub fn label(self) -> &'static str {
        match self {
            Self::MatteGray => "Matte Gray",
            Self::SlateGray => "Slate Gray",
            Self::Dark => "Dark",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::MatteGray => Self::SlateGray,
            Self::SlateGray => Self::Dark,
            Self::Dark => Self::MatteGray,
        }
    }

    pub fn isLight(self) -> bool {
        !matches!(self, Self::Dark)
    }

    pub fn plotBg(self) -> Color32 {
        crate::ui::theme::plotCanvasColors(match self {
            Self::MatteGray => 0,
            Self::SlateGray => 1,
            Self::Dark => 2,
        })
        .0
    }

    pub fn frameBg(self) -> Color32 {
        crate::ui::theme::plotCanvasColors(match self {
            Self::MatteGray => 0,
            Self::SlateGray => 1,
            Self::Dark => 2,
        })
        .1
    }

    pub fn gridColor(self) -> Color32 {
        crate::ui::theme::plotCanvasColors(match self {
            Self::MatteGray => 0,
            Self::SlateGray => 1,
            Self::Dark => 2,
        })
        .2
    }

    pub fn axisText(self) -> Color32 {
        crate::ui::theme::plotCanvasColors(match self {
            Self::MatteGray => 0,
            Self::SlateGray => 1,
            Self::Dark => 2,
        })
        .3
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessFilter {
    All,
    ActiveJobs,
    StudioSystem,
}

#[derive(Debug, Clone)]
pub struct CachedSeriesMeta {
    pub name: String,
    pub latest: f64,
    pub colorIdx: usize,
}

#[derive(Debug, Clone)]
pub struct CachedPlotCurve {
    pub name: String,
    pub colorIdx: usize,
    pub points: Vec<[f64; 2]>,
}

#[derive(Debug, Clone)]
pub struct PlotWindowState {
    pub useFinal: bool,
    pub logScale: bool,
    pub autoFollow: bool,
    pub windowLimit: usize,
    pub hiddenFields: BTreeSet<String>,
    pub selectedMonitor: String,
    pub canvasTint: PlotCanvasTint,
    pub hoveredField: Option<String>,
    pub procFilter: ProcessFilter,
    pub expandedJobPids: BTreeSet<u32>,
    pub cachedSeriesKey: u64,
    pub cachedMeta: Vec<CachedSeriesMeta>,
    pub cachedCurves: Vec<CachedPlotCurve>,
    pub cachedBounds: (f64, f64, f64, f64),
}

impl Default for PlotWindowState {
    fn default() -> Self {
        Self {
            useFinal: false,
            logScale: true,
            autoFollow: true,
            windowLimit: 0,
            hiddenFields: BTreeSet::new(),
            selectedMonitor: "Residuals".into(),
            canvasTint: PlotCanvasTint::MatteGray,
            hoveredField: None,
            procFilter: ProcessFilter::All,
            expandedJobPids: BTreeSet::new(),
            cachedSeriesKey: 0,
            cachedMeta: Vec::new(),
            cachedCurves: Vec::new(),
            cachedBounds: (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY),
        }
    }
}

#[derive(Debug, Clone)]
pub enum PlotWindowAction {
    ClearResiduals,
    ExportCsv,
    WriteAndStop,
    KillProcessGroup { pgid: u32, forceKill: bool },
    RefreshProcesses,
}

const PREFERRED_FIELD_ORDER: [&str; 12] = [
    "Ux", "Uy", "Uz", "U", "p_rgh", "p", "h", "T", "e", "k", "epsilon", "omega",
];

fn fieldColor(name: &str, idx: usize, lightCanvas: bool) -> Color32 {
    crate::ui::theme::chartSeriesColor(name, idx, lightCanvas)
}

fn collectResidualSeries(
    telemetry: &[TelemetrySample],
    useFinal: bool,
) -> Vec<(String, Vec<[f64; 2]>)> {
    let mut map: BTreeMap<String, Vec<[f64; 2]>> = BTreeMap::new();
    for s in telemetry {
        for r in &s.residuals {
            let v = if useFinal && r.finalVal > 0.0 {
                r.finalVal
            } else {
                r.initial
            };
            if v > 0.0 && v.is_finite() {
                map.entry(r.field.clone()).or_default().push([s.iteration, v]);
            }
        }
    }
    let mut ordered = Vec::with_capacity(map.len());
    for pref in PREFERRED_FIELD_ORDER {
        if let Some(pts) = map.remove(pref) {
            ordered.push((pref.to_string(), pts));
        }
    }
    for (k, pts) in map {
        ordered.push((k, pts));
    }
    ordered
}

fn downsampleMinMax(pts: &[[f64; 2]], maxBuckets: usize) -> Vec<[f64; 2]> {
    let cap = maxBuckets.max(64);
    if pts.len() <= cap * 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(cap * 2 + 2);
    let n = pts.len();
    out.push(pts[0]);
    let interior = n - 2;
    let bucketCount = cap.saturating_sub(1).max(1);
    for b in 0..bucketCount {
        let start = 1 + (b * interior) / bucketCount;
        let end = (1 + ((b + 1) * interior) / bucketCount).min(n - 1);
        if start >= end {
            continue;
        }
        let mut minIdx = start;
        let mut maxIdx = start;
        let mut minY = pts[start][1];
        let mut maxY = pts[start][1];
        for (i, p) in pts.iter().enumerate().take(end).skip(start + 1) {
            if p[1] < minY {
                minY = p[1];
                minIdx = i;
            }
            if p[1] > maxY {
                maxY = p[1];
                maxIdx = i;
            }
        }
        if minIdx == maxIdx {
            out.push(pts[minIdx]);
        } else if minIdx < maxIdx {
            out.push(pts[minIdx]);
            out.push(pts[maxIdx]);
        } else {
            out.push(pts[maxIdx]);
            out.push(pts[minIdx]);
        }
    }
    out.push(pts[n - 1]);
    out
}

fn mixHashU64(h: &mut u64, v: u64) {
    *h ^= v;
    *h = h.wrapping_mul(1099511628211);
}

fn mixHashStr(h: &mut u64, s: &str) {
    for &b in s.as_bytes() {
        *h ^= b as u64;
        *h = h.wrapping_mul(1099511628211);
    }
}

fn formatSciReal(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let av = v.abs();
    if av == 0.0 || (1e-3..1e4).contains(&av) {
        format!("{v:.4}")
    } else {
        format!("{v:.2e}")
    }
}

fn formatRamLabel(ramMb: f64) -> String {
    if ramMb >= 1024.0 {
        format!("{:.2} GB", ramMb / 1024.0)
    } else {
        format!("{:.0} MB", ramMb)
    }
}

fn drawKpiCard(
    ui: &mut Ui,
    tokens: Tokens,
    m: UiMetrics,
    width: f32,
    title: &str,
    badge: &str,
    badgeTone: ChipTone,
    primaryVal: &str,
    frac: f32,
    barColor: Color32,
    footLeft: &str,
    footRight: &str,
) {
    let fontSmall = (m.fontSz * 0.85).round().max(9.0);
    let fontBig = (m.fontSz * 1.15).round().max(12.0);
    uiKit::tintedFrame(
        ui,
        tokens.cardBg,
        tokens.borderSubtle,
        m.radius,
        m.padX as i8,
        (m.padY + 2.0) as i8,
        |ui| {
            ui.set_width((width - m.padX * 2.0).max(m.ctrlH * 4.0));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(fontSmall)
                        .strong()
                        .color(tokens.textMuted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !badge.is_empty() {
                        uiKit::chip(ui, tokens, m, badge, badgeTone);
                    }
                });
            });
            ui.add_space(m.gapY * 0.5);
            ui.label(
                RichText::new(primaryVal)
                    .font(FontId::monospace(fontBig))
                    .strong()
                    .color(tokens.textPrimary),
            );
            ui.add_space(m.gapY * 0.6);
            let barH = (m.x * 1.25).round().max(4.0);
            let (barRect, _) = ui.allocate_exact_size(vec2(ui.available_width(), barH), Sense::hover());
            let r = CornerRadius::same((barH * 0.5).round() as u8);
            ui.painter().rect_filled(barRect, r, tokens.borderSubtle);
            let fillW = (barRect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { barH } else { 0.0 });
            if fillW > 0.0 {
                let fillRect = egui::Rect::from_min_size(barRect.min, vec2(fillW, barH));
                ui.painter().rect_filled(fillRect, r, barColor);
            }
            ui.add_space(m.gapY * 0.5);
            ui.horizontal(|ui| {
                ui.label(RichText::new(footLeft).size(fontSmall).color(tokens.textMuted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(footRight)
                            .font(FontId::monospace(fontSmall))
                            .color(tokens.textMuted),
                    );
                });
            });
        });
}

fn drawRightAlignedMono(ui: &mut Ui, width: f32, rowH: f32, fontSz: f32, text: &str, color: Color32) {
    ui.allocate_ui_with_layout(
        vec2(width, rowH),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.label(RichText::new(text).font(FontId::monospace(fontSz)).color(color));
        },
    );
}

#[allow(clippy::too_many_arguments)]
pub fn showPlotWindow(
    ui: &mut Ui,
    tokens: Tokens,
    activeTab: &mut PlotTab,
    state: &mut PlotWindowState,
    telemetry: &[TelemetrySample],
    _residualTargets: &BTreeMap<String, f64>,
    caseMonitors: &[CaseMonitorEntryDto],
    solverRunning: bool,
    processes: &[ActiveProcessDto],
    totalHostRamMb: f64,
    totalWslRamMb: f64,
    totalWslCpuPct: f64,
    _pLabel: &str,
    _turbLabel: &str,
    _energyLabel: &str,
) -> Option<PlotWindowAction> {
    let screen = ui.ctx().content_rect();
    let m = UiMetrics::forUi(ui, UiDensity::Inline);
    let minBodyH = (screen.height() * 0.34).clamp(m.ctrlH * 10.0, m.ctrlH * 18.0);
    let fontSmall = (m.fontSz * 0.88).round().max(10.0);
    let fontMono = (m.fontSz * 0.90).round().max(10.0);
    let mut action: Option<PlotWindowAction> = None;

    let curTab = *activeTab;
    uiKit::splitRow(
        ui,
        UiDensity::Inline,
        |ui, fm| {
            uiKit::segmentedTabs(
                ui,
                tokens,
                fm,
                &[
                    (PlotTab::Residuals, "Residuals & Monitors"),
                    (PlotTab::Processes, "Processes & Jobs"),
                ],
                activeTab,
                false,
            );
        },
        |ui, fm| match curTab {
            PlotTab::Residuals => {
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    if state.autoFollow { "Auto-Fit" } else { "Fit" },
                    state.autoFollow,
                    tokens.accent,
                    "",
                )
                .clicked()
                {
                    state.autoFollow = true;
                }
                if uiKit::toggleChip(
                    ui,
                    tokens,
                    fm,
                    if state.logScale { "Log" } else { "Lin" },
                    state.logScale,
                    tokens.accent,
                    "",
                )
                .clicked()
                {
                    state.logScale = !state.logScale;
                }
                if state.selectedMonitor == "Residuals" {
                    if uiKit::toggleChip(
                        ui,
                        tokens,
                        fm,
                        if state.useFinal { "Final" } else { "Initial" },
                        state.useFinal,
                        tokens.accent,
                        "",
                    )
                    .clicked()
                    {
                        state.useFinal = !state.useFinal;
                    }
                }
                if state.selectedMonitor == "Residuals" {
                    if uiKit::iconBtn(ui, tokens, fm, SvgIcon::Download, false, None, "").clicked() {
                        action = Some(PlotWindowAction::ExportCsv);
                    }
                    if uiKit::iconBtn(ui, tokens, fm, SvgIcon::Trash, false, None, "").clicked() {
                        action = Some(PlotWindowAction::ClearResiduals);
                    }
                }
            }
            PlotTab::Processes => {
                if solverRunning
                    && uiKit::pillBtn(ui, tokens, fm, "Write & Stop", Some(SvgIcon::Save), Some(tokens.warn), "").clicked()
                {
                    action = Some(PlotWindowAction::WriteAndStop);
                }
                if uiKit::iconBtn(ui, tokens, fm, SvgIcon::RefreshCw, false, None, "").clicked() {
                    action = Some(PlotWindowAction::RefreshProcesses);
                }
            }
        },
    );

    ui.add_space(m.gapY);
    ui.separator();
    ui.add_space(m.gapY);

    ui.vertical(|ui| {
        ui.set_min_height(minBodyH);
        match *activeTab {
            PlotTab::Residuals => {
                let mut monitors = vec!["Residuals".to_string()];
                for mon in caseMonitors {
                    if !monitors.contains(&mon.name) {
                        monitors.push(mon.name.clone());
                    }
                }
                if !monitors.contains(&state.selectedMonitor) {
                    state.selectedMonitor = "Residuals".into();
                }

                let isResidualMode = state.selectedMonitor == "Residuals";
                let statusMonName = state.selectedMonitor.clone();
                let cachedSeriesCount = state.cachedMeta.len();
                let latestIter = telemetry.last().map(|t| t.iteration).unwrap_or(0.0);

                uiKit::splitRow(
                    ui,
                    UiDensity::Inline,
                    |ui, fm| {
                        let curMon = state.selectedMonitor.clone();
                        uiKit::dropdown(
                            ui,
                            tokens,
                            fm,
                            "ff_plot_monitor_dd",
                            &curMon,
                            DropdownWidth::FitContent { maxW: fm.ctrlH * 10.5 },
                            |ui, dm| {
                                for mon in &monitors {
                                    if uiKit::dropdownItem(ui, tokens, dm, state.selectedMonitor == *mon, mon) {
                                        state.selectedMonitor = mon.clone();
                                        state.autoFollow = true;
                                        state.hoveredField = None;
                                    }
                                }
                            },
                        );
                        for (lim, lbl) in [(0usize, "All"), (500, "Last 500"), (100, "Last 100")] {
                            if uiKit::toggleChip(
                                ui,
                                tokens,
                                fm,
                                lbl,
                                state.windowLimit == lim,
                                tokens.accent,
                                "",
                            )
                            .clicked()
                            {
                                state.windowLimit = lim;
                                state.autoFollow = true;
                            }
                        }
                    },
                    |ui, fm| {
                        let statusTxt = if isResidualMode {
                            format!("Iter {:.0} \u{00B7} {} fields", latestIter, cachedSeriesCount)
                        } else {
                            format!("{} \u{00B7} {} series", statusMonName, cachedSeriesCount)
                        };
                        uiKit::chip(
                            ui,
                            tokens,
                            fm,
                            &statusTxt,
                            if solverRunning { ChipTone::Ok } else { ChipTone::Muted },
                        );
                        if uiKit::toggleChip(
                            ui,
                            tokens,
                            fm,
                            state.canvasTint.label(),
                            state.canvasTint.isLight(),
                            tokens.accent,
                            "",
                        )
                        .clicked()
                        {
                            state.canvasTint = state.canvasTint.next();
                        }
                    },
                );

                ui.add_space(m.gapY);

                let availW = ui.available_width().max(m.ctrlH * 24.0);
                let railW = (availW * 0.26).clamp(m.ctrlH * 7.5, m.ctrlH * 12.0);
                let plotW = (availW - railW - m.gapX).max(m.ctrlH * 9.0);
                let plotH = (minBodyH - m.ctrlH * 1.6).max(m.ctrlH * 8.0);
                let widthBucket = ((plotW / 32.0).round() as u64).max(4);
                let maxBuckets = (plotW as usize).clamp(120, 600);
                let useLog = isResidualMode && state.logScale;

                let mut cacheKey: u64 = 14695981039346656037;
                mixHashStr(&mut cacheKey, &state.selectedMonitor);
                mixHashU64(&mut cacheKey, telemetry.len() as u64);
                mixHashU64(&mut cacheKey, latestIter.to_bits());
                if let Some(lastSample) = telemetry.last() {
                    mixHashU64(&mut cacheKey, lastSample.residuals.len() as u64);
                    if let Some(firstRes) = lastSample.residuals.first() {
                        mixHashU64(&mut cacheKey, firstRes.initial.to_bits());
                        mixHashU64(&mut cacheKey, firstRes.finalVal.to_bits());
                    }
                }
                mixHashU64(&mut cacheKey, state.useFinal as u64);
                mixHashU64(&mut cacheKey, useLog as u64);
                mixHashU64(&mut cacheKey, state.windowLimit as u64);
                mixHashU64(&mut cacheKey, widthBucket);
                for hf in &state.hiddenFields {
                    mixHashStr(&mut cacheKey, hf);
                }
                if !isResidualMode
                    && let Some(mon) = caseMonitors.iter().find(|x| x.name == state.selectedMonitor)
                {
                    mixHashU64(&mut cacheKey, mon.series.len() as u64);
                    for s in &mon.series {
                        mixHashStr(&mut cacheKey, &s.name);
                        mixHashU64(&mut cacheKey, s.times.len() as u64);
                        if let Some(&lv) = s.values.last() {
                            mixHashU64(&mut cacheKey, lv.to_bits());
                        }
                    }
                }

                if state.cachedSeriesKey != cacheKey {
                    let rawSeries = if isResidualMode {
                        collectResidualSeries(telemetry, state.useFinal)
                    } else if let Some(mon) = caseMonitors.iter().find(|x| x.name == state.selectedMonitor) {
                        mon.series
                            .iter()
                            .map(|s| {
                                let pts: Vec<[f64; 2]> = s
                                    .times
                                    .iter()
                                    .zip(s.values.iter())
                                    .filter(|(t, v)| t.is_finite() && v.is_finite())
                                    .map(|(&t, &v)| [t, v])
                                    .collect();
                                (s.name.clone(), pts)
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };

                    let mut meta = Vec::with_capacity(rawSeries.len());
                    let mut curves = Vec::with_capacity(rawSeries.len());
                    let mut xMin = f64::INFINITY;
                    let mut xMax = f64::NEG_INFINITY;
                    let mut yMin = f64::INFINITY;
                    let mut yMax = f64::NEG_INFINITY;

                    for (idx, (fname, pts)) in rawSeries.into_iter().enumerate() {
                        let latest = pts.last().map(|p| p[1]).unwrap_or(0.0);
                        meta.push(CachedSeriesMeta {
                            name: fname.clone(),
                            latest,
                            colorIdx: idx,
                        });
                        if state.hiddenFields.contains(&fname) {
                            continue;
                        }
                        let slice = if state.windowLimit > 0 && pts.len() > state.windowLimit {
                            &pts[pts.len() - state.windowLimit..]
                        } else {
                            pts.as_slice()
                        };
                        let mapped: Vec<[f64; 2]> = slice
                            .iter()
                            .map(|p| {
                                let yv = if useLog {
                                    p[1].max(1e-16).log10()
                                } else {
                                    p[1]
                                };
                                xMin = xMin.min(p[0]);
                                xMax = xMax.max(p[0]);
                                yMin = yMin.min(yv);
                                yMax = yMax.max(yv);
                                [p[0], yv]
                            })
                            .collect();
                        let decimated = downsampleMinMax(&mapped, maxBuckets);
                        curves.push(CachedPlotCurve {
                            name: fname,
                            colorIdx: idx,
                            points: decimated,
                        });
                    }

                    state.cachedSeriesKey = cacheKey;
                    state.cachedMeta = meta;
                    state.cachedCurves = curves;
                    state.cachedBounds = (xMin, xMax, yMin, yMax);
                }

                if state.cachedMeta.is_empty() {
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            RichText::new(
                                "No solver telemetry yet — submit a job via WSL2 / OpenFOAM to stream live residuals.",
                            )
                            .size(m.fontSz)
                            .color(tokens.textMuted),
                        );
                    });
                    return;
                }

                let (xMin, xMax, yMin, yMax) = state.cachedBounds;
                let tint = state.canvasTint;
                let lightCanvas = tint.isLight();
                let yAxisLabel = if isResidualMode {
                    if state.useFinal {
                        "Final Residual"
                    } else {
                        "Initial Residual"
                    }
                } else {
                    state.selectedMonitor.as_str()
                };

                let mut nextHovered: Option<String> = None;

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = m.gapX;

                    uiKit::tintedFrame(
                        ui,
                        tint.frameBg(),
                        tokens.border,
                        m.radius,
                        4,
                        4,
                        |ui| {
                            ui.style_mut().visuals.extreme_bg_color = tint.plotBg();
                            ui.style_mut().visuals.widgets.noninteractive.bg_stroke =
                                Stroke::new(1.0, tint.gridColor());
                            ui.style_mut().visuals.widgets.noninteractive.fg_stroke =
                                Stroke::new(1.0, tint.axisText());
                            ui.style_mut().visuals.override_text_color = Some(tint.axisText());

                            let innerPlotW = (plotW - 10.0).max(m.ctrlH * 8.0);
                            let innerPlotH = (plotH - 10.0).max(m.ctrlH * 7.0);
                            let mut plot = Plot::new("ff_residuals_plot")
                                .width(innerPlotW)
                                .height(innerPlotH)
                                .y_axis_label(yAxisLabel)
                                .x_axis_label("Iteration")
                                .label_formatter(move |hp| {
                                    let fmtY = |y: f64| {
                                        if useLog {
                                            formatSciReal(10_f64.powf(y))
                                        } else {
                                            formatSciReal(y)
                                        }
                                    };
                                    Some(match hp {
                                        HoverPosition::NearDataPoint { plot_name, position, .. } => {
                                            format!("{plot_name}\nIter {:.0} \u{00B7} {}", position.x, fmtY(position.y))
                                        }
                                        HoverPosition::Elsewhere { position } => {
                                            format!("Iter {:.0} \u{00B7} {}", position.x, fmtY(position.y))
                                        }
                                    })
                                });
                            if useLog {
                                plot = plot.y_axis_formatter(|mark, _range| {
                                    let exp = mark.value.round();
                                    if (mark.value - exp).abs() < 0.08 {
                                        format!("1e{}", exp as i32)
                                    } else {
                                        String::new()
                                    }
                                });
                            }

                            let hoveredName = state.hoveredField.clone();
                            let _ = plot.show(ui, |plotUi| {
                                if plotUi.response().dragged()
                                    || plotUi.ctx().input(|i| {
                                        plotUi.response().hovered()
                                            && (i.smooth_scroll_delta.y.abs() > 0.1 || i.zoom_delta() != 1.0)
                                    })
                                {
                                    state.autoFollow = false;
                                }
                                if plotUi.response().double_clicked() {
                                    state.autoFollow = true;
                                }
                                if state.autoFollow
                                    && xMin.is_finite()
                                    && xMax.is_finite()
                                    && yMin.is_finite()
                                    && yMax.is_finite()
                                {
                                    let xLo = xMin;
                                    let xHi = if xMax <= xMin { xMin + 1.0 } else { xMax };
                                    let (yLo, yHi) = if useLog {
                                        let lo = yMin.floor();
                                        let hi = yMax.ceil().max(lo + 1.0);
                                        (lo, hi)
                                    } else {
                                        let span = (yMax - yMin).max(1e-9);
                                        (yMin - span * 0.08, yMax + span * 0.08)
                                    };
                                    plotUi.set_plot_bounds(PlotBounds::from_min_max([xLo, yLo], [xHi, yHi]));
                                }
                                for curve in &state.cachedCurves {
                                    let baseCol = fieldColor(&curve.name, curve.colorIdx, lightCanvas);
                                    let (col, strokeW) = match hoveredName.as_deref() {
                                        Some(h) if h == curve.name => (baseCol, 2.6),
                                        Some(_) => (crate::ui::theme::withRawAlpha(baseCol, 64), 1.0),
                                        None => (baseCol, 1.8),
                                    };
                                    plotUi.line(
                                        Line::new(curve.name.clone(), PlotPoints::from(curve.points.clone()))
                                            .color(col)
                                            .width(strokeW),
                                    );
                                }
                            });
                        });

                    uiKit::tintedFrame(
                        ui,
                        tokens.cardBg,
                        tokens.borderSubtle,
                        m.radius,
                        m.padX as i8,
                        m.padY as i8,
                        |ui| {
                            let innerRailW = (railW - m.padX * 2.0).max(m.ctrlH * 5.5);
                            ui.set_width(innerRailW);
                            ui.set_height((plotH - m.padY * 2.0).max(m.ctrlH * 7.0));

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("SERIES")
                                        .size(fontSmall)
                                        .strong()
                                        .color(tokens.textMuted),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("All / Reset")
                                                    .size(fontSmall)
                                                    .color(tokens.accent),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        state.hiddenFields.clear();
                                        state.autoFollow = true;
                                    }
                                });
                            });
                            ui.add_space(m.gapY * 0.4);
                            ui.separator();
                            ui.add_space(m.gapY * 0.4);

                            let valW = (innerRailW * 0.44).clamp(m.ctrlH * 2.6, m.ctrlH * 4.2);
                            let swatchW = (m.x * 1.1).round().max(3.0);
                            let nameMaxW = (innerRailW - valW - swatchW - m.gapX * 2.0).max(m.ctrlH * 2.0);
                            let footerH = m.rowH * 1.1;
                            let listMaxH = (ui.available_height() - footerH).max(m.ctrlH * 3.0);

                            egui::ScrollArea::vertical()
                                .id_salt("ff_series_rail_scroll")
                                .max_height(listMaxH)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    for meta in &state.cachedMeta {
                                        let visible = !state.hiddenFields.contains(&meta.name);
                                        let baseCol = fieldColor(&meta.name, meta.colorIdx, lightCanvas);
                                        let rowCol = if visible {
                                            tokens.textPrimary
                                        } else {
                                            tokens.textMuted
                                        };
                                        let swatchCol = if visible {
                                            baseCol
                                        } else {
                                            tokens.borderSubtle
                                        };
                                        let rowResp = ui
                                            .horizontal(|ui| {
                                                let (swRect, swResp) = ui.allocate_exact_size(
                                                    vec2(swatchW, m.rowH * 0.65),
                                                    Sense::click(),
                                                );
                                                ui.painter().rect_filled(
                                                    swRect,
                                                    CornerRadius::same(2),
                                                    swatchCol,
                                                );
                                                let nmResp = uiKit::marqueeLabel(
                                                    ui,
                                                    tokens,
                                                    m,
                                                    &meta.name,
                                                    rowCol,
                                                    visible,
                                                    nameMaxW,
                                                    true,
                                                );
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    ui.label(
                                                        RichText::new(formatSciReal(meta.latest))
                                                            .font(FontId::monospace(fontSmall))
                                                            .color(if visible {
                                                                tokens.textPrimary
                                                            } else {
                                                                tokens.textMuted
                                                            }),
                                                    );
                                                });
                                                swResp.union(nmResp)
                                            })
                                            .inner;
                                        if rowResp.hovered() && visible {
                                            nextHovered = Some(meta.name.clone());
                                        }
                                        if rowResp.clicked() {
                                            if visible {
                                                state.hiddenFields.insert(meta.name.clone());
                                            } else {
                                                state.hiddenFields.remove(&meta.name);
                                            }
                                        }
                                    }
                                });

                            ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                                ui.label(
                                    RichText::new("Click to toggle \u{00B7} Hover to solo")
                                        .size((m.fontSz * 0.80).round().max(9.0))
                                        .color(tokens.textMuted),
                                );
                            });
                        });
                });

                state.hoveredField = nextHovered;
            }
            PlotTab::Processes => {
                let activeJobs: Vec<&ActiveProcessDto> =
                    processes.iter().filter(|p| p.source == "wsl2").collect();
                let hostProcs: Vec<&ActiveProcessDto> =
                    processes.iter().filter(|p| p.source != "wsl2").collect();
                let wslRanks: u32 = activeJobs.iter().map(|p| p.ranks).sum();
                let activeSolverRamMb: f64 = activeJobs.iter().map(|p| p.ramMb).sum();
                let cpuThreads = std::thread::available_parallelism()
                    .map(|n| n.get() as f32)
                    .unwrap_or(16.0);
                let cpuFrac = (totalWslCpuPct as f32) / (cpuThreads * 100.0).max(100.0);
                let wslVmFrac = (totalWslRamMb as f32) / (16.0 * 1024.0);
                let hostFrac = (totalHostRamMb as f32) / (2.0 * 1024.0);

                let availW = ui.available_width().max(m.ctrlH * 24.0);
                let cardW = ((availW - m.gapX * 2.0) / 3.0).max(m.ctrlH * 7.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = m.gapX;
                    drawKpiCard(
                        ui,
                        tokens,
                        m,
                        cardW,
                        "ACTIVE SOLVER",
                        if wslRanks > 0 { "RUNNING" } else { "IDLE" },
                        if wslRanks > 0 { ChipTone::Ok } else { ChipTone::Muted },
                        &format!("{wslRanks} Ranks \u{00B7} {:.0}%", totalWslCpuPct),
                        cpuFrac,
                        tokens.ok,
                        &format!("{wslRanks} / {:.0} threads", cpuThreads),
                        &format!("{} RSS", formatRamLabel(activeSolverRamMb)),
                    );
                    drawKpiCard(
                        ui,
                        tokens,
                        m,
                        cardW,
                        "WSL2 VM (VMMEM)",
                        "WSL2",
                        if totalWslRamMb > 0.0 { ChipTone::Accent } else { ChipTone::Muted },
                        &formatRamLabel(totalWslRamMb),
                        wslVmFrac,
                        tokens.accent,
                        "Allocated VM RAM",
                        &format!("{} jobs", activeJobs.len()),
                    );
                    drawKpiCard(
                        ui,
                        tokens,
                        m,
                        cardW,
                        "STUDIO + ENGINE",
                        "Windows",
                        ChipTone::Muted,
                        &formatRamLabel(totalHostRamMb),
                        hostFrac,
                        tokens.warn,
                        "Host working set",
                        &format!("{} procs", hostProcs.len()),
                    );
                });

                ui.add_space(m.gapY);

                uiKit::splitRow(
                    ui,
                    UiDensity::Inline,
                    |ui, fm| {
                        let allLbl = format!("All ({})", processes.len());
                        let jobLbl = format!("Active Jobs ({})", activeJobs.len());
                        let sysLbl = format!("Studio & System ({})", hostProcs.len());
                        for (flt, lbl) in [
                            (ProcessFilter::All, allLbl.as_str()),
                            (ProcessFilter::ActiveJobs, jobLbl.as_str()),
                            (ProcessFilter::StudioSystem, sysLbl.as_str()),
                        ] {
                            if uiKit::toggleChip(
                                ui,
                                tokens,
                                fm,
                                lbl,
                                state.procFilter == flt,
                                tokens.accent,
                                "",
                            )
                            .clicked()
                            {
                                state.procFilter = flt;
                            }
                        }
                    },
                    |ui, _fm| {
                        ui.label(
                            RichText::new("MPI ranks grouped as 1 atomic job")
                                .size(fontSmall)
                                .color(tokens.textMuted),
                        );
                    },
                );

                ui.add_space(m.gapY);

                let showJobs = matches!(state.procFilter, ProcessFilter::All | ProcessFilter::ActiveJobs);
                let showHost = matches!(state.procFilter, ProcessFilter::All | ProcessFilter::StudioSystem);

                let tableW = ui.available_width();
                let originW = (tableW * 0.11).clamp(m.ctrlH * 2.8, m.ctrlH * 4.5);
                let pidW = (tableW * 0.09).clamp(m.ctrlH * 2.2, m.ctrlH * 3.5);
                let cpuW = (tableW * 0.11).clamp(m.ctrlH * 2.8, m.ctrlH * 4.5);
                let ramW = (tableW * 0.11).clamp(m.ctrlH * 2.8, m.ctrlH * 4.4);
                let actW = (tableW * 0.20).clamp(m.ctrlH * 5.2, m.ctrlH * 8.0);
                let nameW = (tableW - originW - pidW - cpuW - ramW - actW - m.gapX * 5.0)
                    .max(tableW * 0.36);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = m.gapX;
                    ui.allocate_ui_with_layout(vec2(nameW, m.rowH * 0.85), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("PROCESS / JOB").size(fontSmall).strong().color(tokens.textMuted));
                    });
                    ui.allocate_ui_with_layout(vec2(originW, m.rowH * 0.85), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("ORIGIN").size(fontSmall).strong().color(tokens.textMuted));
                    });
                    drawRightAlignedMono(ui, pidW, m.rowH * 0.85, fontSmall, "PID", tokens.textMuted);
                    drawRightAlignedMono(ui, cpuW, m.rowH * 0.85, fontSmall, "CPU %", tokens.textMuted);
                    drawRightAlignedMono(ui, ramW, m.rowH * 0.85, fontSmall, "MEMORY", tokens.textMuted);
                    ui.allocate_ui_with_layout(vec2(actW, m.rowH * 0.85), Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("ACTION").size(fontSmall).strong().color(tokens.textMuted));
                    });
                });
                ui.separator();

                let listH = (minBodyH - m.ctrlH * 5.2).max(m.ctrlH * 4.5);
                egui::ScrollArea::vertical()
                    .id_salt("ff_processes_table_scroll")
                    .max_height(listH)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if processes.is_empty() {
                            ui.add_space(m.gapY);
                            ui.label(
                                RichText::new("No active processes reported yet — click Refresh.")
                                    .size(m.fontSz)
                                    .color(tokens.textMuted),
                            );
                            return;
                        }

                        if showJobs && !activeJobs.is_empty() {
                            ui.add_space(m.gapY * 0.4);
                            ui.label(
                                RichText::new(format!(
                                    "ACTIVE COMPUTE JOBS (WSL2) \u{00B7} {} JOB(S)",
                                    activeJobs.len()
                                ))
                                .size(fontSmall)
                                .strong()
                                .color(tokens.ok),
                            );
                            ui.add_space(m.gapY * 0.3);

                            for job in &activeJobs {
                                let hasChildren = !job.childRanks.is_empty();
                                let expanded = state.expandedJobPids.contains(&job.pid);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = m.gapX;
                                    ui.allocate_ui_with_layout(
                                        vec2(nameW, m.rowH),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            let mut usedW = 0.0;
                                            if hasChildren {
                                                let (chevRect, chevResp) = ui.allocate_exact_size(
                                                    vec2(m.caretW, m.rowH),
                                                    Sense::click(),
                                                );
                                                let icRect = egui::Rect::from_center_size(
                                                    chevRect.center(),
                                                    vec2(m.iconS * 0.85, m.iconS * 0.85),
                                                );
                                                paintSvg(
                                                    ui.painter(),
                                                    icRect,
                                                    if expanded {
                                                        SvgIcon::ChevronDown
                                                    } else {
                                                        SvgIcon::ChevronRight
                                                    },
                                                    tokens.textMuted,
                                                );
                                                if chevResp.clicked() {
                                                    if expanded {
                                                        state.expandedJobPids.remove(&job.pid);
                                                    } else {
                                                        state.expandedJobPids.insert(job.pid);
                                                    }
                                                }
                                                usedW += m.caretW + m.gapX;
                                            }
                                            let chipReserve = if job.ranks > 1 { m.ctrlH * 2.8 } else { 0.0 };
                                            let lblW = (nameW - usedW - chipReserve).max(m.ctrlH * 3.0);
                                            uiKit::marqueeLabel(
                                                ui,
                                                tokens,
                                                m,
                                                &job.name,
                                                tokens.textPrimary,
                                                true,
                                                lblW,
                                                false,
                                            );
                                            if job.ranks > 1 {
                                                uiKit::chip(
                                                    ui,
                                                    tokens,
                                                    m,
                                                    &format!("MPI \u{00D7}{}", job.ranks),
                                                    ChipTone::Ok,
                                                );
                                            }
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        vec2(originW, m.rowH),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            uiKit::chip(ui, tokens, m, "WSL2", ChipTone::Ok);
                                        },
                                    );
                                    drawRightAlignedMono(ui, pidW, m.rowH, fontMono, &format!("{}", job.pid), tokens.textMuted);
                                    drawRightAlignedMono(ui, cpuW, m.rowH, fontMono, &format!("{:.1}%", job.cpuPct), tokens.textPrimary);
                                    drawRightAlignedMono(ui, ramW, m.rowH, fontMono, &formatRamLabel(job.ramMb), tokens.textPrimary);
                                    ui.allocate_ui_with_layout(
                                        vec2(actW, m.rowH),
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            let targetId = if job.pid > 0 { job.pid } else { job.pgid };
                                            if targetId > 0
                                                && uiKit::pillBtn(
                                                    ui,
                                                    tokens,
                                                    m,
                                                    "Kill Job",
                                                    Some(SvgIcon::X),
                                                    Some(tokens.err),
                                                    "",
                                                )
                                                .clicked()
                                            {
                                                action = Some(PlotWindowAction::KillProcessGroup {
                                                    pgid: targetId,
                                                    forceKill: false,
                                                });
                                            }
                                            if solverRunning
                                                && uiKit::pillBtn(
                                                    ui,
                                                    tokens,
                                                    m,
                                                    "Stop",
                                                    Some(SvgIcon::Save),
                                                    Some(tokens.warn),
                                                    "",
                                                )
                                                .clicked()
                                            {
                                                action = Some(PlotWindowAction::WriteAndStop);
                                            }
                                        },
                                    );
                                });

                                if expanded && hasChildren {
                                    let childCount = job.childRanks.len();
                                    let indentW = (m.caretW * 1.2).max(12.0);
                                    for (ci, rk) in job.childRanks.iter().enumerate() {
                                        let isLast = ci + 1 == childCount;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = m.gapX;
                                            ui.allocate_ui_with_layout(
                                                vec2(nameW, m.rowH * 0.9),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    uiKit::drawTreeGuides(ui, tokens, &[], isLast, m.rowH * 0.9, indentW);
                                                    let rkLbl = format!("Rank #{}", rk.rankIdx);
                                                    uiKit::marqueeLabel(
                                                        ui,
                                                        tokens,
                                                        m,
                                                        &rkLbl,
                                                        tokens.textMuted,
                                                        false,
                                                        (nameW - indentW - m.gapX).max(m.ctrlH * 2.5),
                                                        false,
                                                    );
                                                },
                                            );
                                            ui.allocate_ui_with_layout(
                                                vec2(originW, m.rowH * 0.9),
                                                Layout::left_to_right(Align::Center),
                                                |ui| {
                                                    ui.label(RichText::new("MPI Rank").size(fontSmall).color(tokens.textMuted));
                                                },
                                            );
                                            drawRightAlignedMono(ui, pidW, m.rowH * 0.9, fontSmall, &format!("{}", rk.pid), tokens.textMuted);
                                            drawRightAlignedMono(ui, cpuW, m.rowH * 0.9, fontSmall, &format!("{:.1}%", rk.cpuPct), tokens.textMuted);
                                            drawRightAlignedMono(ui, ramW, m.rowH * 0.9, fontSmall, &formatRamLabel(rk.ramMb), tokens.textMuted);
                                            ui.allocate_ui_with_layout(
                                                vec2(actW, m.rowH * 0.9),
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(RichText::new("Managed by MPI").size(fontSmall).color(tokens.textMuted));
                                                },
                                            );
                                        });
                                    }
                                }
                            }
                        }

                        if showHost && !hostProcs.is_empty() {
                            ui.add_space(m.gapY * 0.6);
                            ui.label(
                                RichText::new(format!(
                                    "HOST & VM SERVICES \u{00B7} {} PROCESS(ES)",
                                    hostProcs.len()
                                ))
                                .size(fontSmall)
                                .strong()
                                .color(tokens.textMuted),
                            );
                            ui.add_space(m.gapY * 0.3);

                            for procItem in &hostProcs {
                                let isVm = procItem.source == "wsl2_vm";
                                let originLbl = if isVm { "WSL2 VM" } else { "Windows" };
                                let originTone = if isVm { ChipTone::Accent } else { ChipTone::Muted };
                                let roleTxt = if isVm {
                                    "Managed by WSL"
                                } else if procItem.name.to_ascii_lowercase().contains("studio") {
                                    "Active UI"
                                } else {
                                    "Local Engine"
                                };
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = m.gapX;
                                    ui.allocate_ui_with_layout(
                                        vec2(nameW, m.rowH),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            uiKit::marqueeLabel(
                                                ui,
                                                tokens,
                                                m,
                                                &procItem.name,
                                                tokens.textPrimary,
                                                false,
                                                nameW,
                                                false,
                                            );
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        vec2(originW, m.rowH),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            uiKit::chip(ui, tokens, m, originLbl, originTone);
                                        },
                                    );
                                    drawRightAlignedMono(ui, pidW, m.rowH, fontMono, &format!("{}", procItem.pid), tokens.textMuted);
                                    drawRightAlignedMono(ui, cpuW, m.rowH, fontMono, &format!("{:.1}%", procItem.cpuPct), tokens.textMuted);
                                    drawRightAlignedMono(ui, ramW, m.rowH, fontMono, &formatRamLabel(procItem.ramMb), tokens.textPrimary);
                                    ui.allocate_ui_with_layout(
                                        vec2(actW, m.rowH),
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            ui.label(RichText::new(roleTxt).size(fontSmall).color(tokens.textMuted));
                                        },
                                    );
                                });
                            }
                        }
                    });
            }
        }
    });
    action
}
