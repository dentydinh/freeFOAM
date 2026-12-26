use egui::{Color32, CornerRadius, Margin, Stroke, Visuals};

pub const UI_UNIT_BASE: f32 = 4.0;
pub const ALPHA_UNIT: u8 = 16;
pub const TITLEBAR_H: f32 = UI_UNIT_BASE * 9.0;

pub const fn alphaLevel(k: u8) -> u8 {
    let v = (k as u16) * (ALPHA_UNIT as u16);
    if v > 255 { 255 } else { v as u8 }
}

pub fn withAlpha(c: Color32, k: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alphaLevel(k))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceTab {
    File,
    Geometry,
    Mesh,
    Simulation,
    Settings,
}

impl WorkspaceTab {
    pub const ALL: [Self; 5] = [
        Self::File,
        Self::Geometry,
        Self::Mesh,
        Self::Simulation,
        Self::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::File => "FILE",
            Self::Geometry => "GEOMETRY",
            Self::Mesh => "MESH",
            Self::Simulation => "SIMULATION",
            Self::Settings => "SETTINGS",
        }
    }

    pub fn accent(self, dark: bool) -> Color32 {
        match (self, dark) {
            (Self::File, true) => Color32::from_rgb(138, 172, 214),
            (Self::Geometry, true) => Color32::from_rgb(56, 166, 242),
            (Self::Mesh, true) => Color32::from_rgb(72, 201, 146),
            (Self::Simulation, true) => Color32::from_rgb(245, 183, 49),
            (Self::Settings, true) => Color32::from_rgb(156, 174, 198),
            (Self::File, false) => Color32::from_rgb(52, 86, 134),
            (Self::Geometry, false) => Color32::from_rgb(14, 96, 174),
            (Self::Mesh, false) => Color32::from_rgb(12, 116, 74),
            (Self::Simulation, false) => Color32::from_rgb(146, 86, 4),
            (Self::Settings, false) => Color32::from_rgb(68, 82, 104),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub dark: bool,
    pub appBar: Color32,
    pub ribbonBg: Color32,
    pub panelBg: Color32,
    pub cardBg: Color32,
    pub hudBg: Color32,
    pub border: Color32,
    pub borderSubtle: Color32,
    pub textPrimary: Color32,
    pub textMuted: Color32,
    pub hover: Color32,
    pub active: Color32,
    pub accent: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
}

impl Tokens {
    pub fn forTab(dark: bool, tab: WorkspaceTab) -> Self {
        let accent = tab.accent(dark);
        if dark {
            Self {
                dark: true,
                appBar: Color32::from_rgb(22, 26, 33),
                ribbonBg: Color32::from_rgb(28, 33, 42),
                panelBg: Color32::from_rgb(26, 31, 40),
                cardBg: Color32::from_rgb(35, 41, 53),
                hudBg: Color32::from_rgba_unmultiplied(22, 26, 34, alphaLevel(14)),
                border: Color32::from_rgb(68, 80, 102),
                borderSubtle: Color32::from_rgb(54, 64, 82),
                textPrimary: Color32::from_rgb(242, 246, 252),
                textMuted: Color32::from_rgb(166, 178, 196),
                hover: Color32::from_rgb(44, 52, 66),
                active: Color32::from_rgb(52, 64, 84),
                accent,
                ok: Color32::from_rgb(66, 198, 132),
                warn: Color32::from_rgb(245, 183, 49),
                err: Color32::from_rgb(248, 113, 113),
            }
        } else {
            Self {
                dark: false,
                appBar: Color32::from_rgb(236, 240, 245),
                ribbonBg: Color32::from_rgb(245, 247, 250),
                panelBg: Color32::from_rgb(242, 245, 249),
                cardBg: Color32::from_rgb(255, 255, 255),
                hudBg: Color32::from_rgba_unmultiplied(248, 250, 253, alphaLevel(15)),
                border: Color32::from_rgb(176, 186, 202),
                borderSubtle: Color32::from_rgb(204, 212, 224),
                textPrimary: Color32::from_rgb(22, 28, 40),
                textMuted: Color32::from_rgb(80, 92, 110),
                hover: Color32::from_rgb(226, 233, 242),
                active: Color32::from_rgb(210, 222, 238),
                accent,
                ok: Color32::from_rgb(14, 118, 70),
                warn: Color32::from_rgb(148, 86, 4),
                err: Color32::from_rgb(184, 34, 34),
            }
        }
    }

    pub fn applyToCtx(self, ctx: &egui::Context) {
        let mut style = (*ctx.global_style()).clone();
        let mut v = if self.dark { Visuals::dark() } else { Visuals::light() };
        let rad = (UI_UNIT_BASE * 1.25) as u8;
        let winRad = (UI_UNIT_BASE * 2.0) as u8;

        v.panel_fill = self.panelBg;
        v.window_fill = self.panelBg;
        v.extreme_bg_color = self.appBar;
        v.faint_bg_color = self.cardBg;
        v.window_stroke = Stroke::new(1.0, self.border);
        v.window_corner_radius = CornerRadius::same(winRad);

        let states = [
            (&mut v.widgets.noninteractive, self.panelBg, self.cardBg, self.borderSubtle),
            (&mut v.widgets.inactive, self.cardBg, self.cardBg, self.border),
            (&mut v.widgets.hovered, self.hover, self.hover, self.accent),
            (&mut v.widgets.active, self.active, self.active, self.accent),
        ];
        for (w, fill, weakFill, strokeCol) in states {
            w.bg_fill = fill;
            w.weak_bg_fill = weakFill;
            w.bg_stroke = Stroke::new(1.0, strokeCol);
            w.fg_stroke = Stroke::new(1.0, self.textPrimary);
            w.corner_radius = CornerRadius::same(rad);
            w.expansion = 0.0;
        }
        v.widgets.open.bg_stroke = Stroke::new(1.0, self.accent);
        v.widgets.open.corner_radius = CornerRadius::same(rad);
        v.widgets.open.expansion = 0.0;

        v.selection.bg_fill = self.accentFill(alphaLevel(if self.dark { 4 } else { 3 }));
        v.selection.stroke = Stroke::new(1.0, self.accent);
        v.text_options.font_hinting = true;
        v.text_options.subpixel_binning = false;

        style.visuals = v;
        style.spacing.item_spacing = egui::vec2(UI_UNIT_BASE * 1.5, UI_UNIT_BASE * 1.25);
        style.spacing.button_padding = egui::vec2(UI_UNIT_BASE * 2.0, UI_UNIT_BASE);
        style.spacing.window_margin = Margin::same(winRad as i8);
        style.spacing.indent = UI_UNIT_BASE * 3.5;
        style.interaction.tooltip_delay = f32::INFINITY;
        style.interaction.tooltip_grace_time = 0.0;
        style.interaction.show_tooltips_only_when_still = true;
        style.interaction.selectable_labels = false;
        ctx.set_global_style(style);
    }

    #[inline]
    pub fn onAccent(self) -> Color32 {
        fn lin(c: u8) -> f32 {
            let s = c as f32 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        }
        let lum = 0.2126 * lin(self.accent.r())
            + 0.7152 * lin(self.accent.g())
            + 0.0722 * lin(self.accent.b());
        if lum > 0.22 {
            Color32::from_rgb(16, 20, 28)
        } else {
            Color32::WHITE
        }
    }

    #[inline]
    pub fn accentFill(self, alpha: u8) -> Color32 {
        Color32::from_rgba_unmultiplied(self.accent.r(), self.accent.g(), self.accent.b(), alpha)
    }

    #[inline]
    pub fn accentStep(self, k: u8) -> Color32 {
        withAlpha(self.accent, k)
    }

    #[inline]
    pub fn surfaceStep(self, kDark: u8, kLight: u8) -> Color32 {
        let a = alphaLevel(if self.dark { kDark } else { kLight });
        Color32::from_rgba_unmultiplied(self.cardBg.r(), self.cardBg.g(), self.cardBg.b(), a)
    }

    #[inline]
    pub fn floatingWindowFrame(self, margin: i8) -> egui::Frame {
        let a = if self.dark { alphaLevel(15) } else { 255 };
        egui::Frame::new()
            .fill(Color32::from_rgba_unmultiplied(self.panelBg.r(), self.panelBg.g(), self.panelBg.b(), a))
            .stroke(Stroke::new(1.0, self.border))
            .corner_radius(CornerRadius::same((UI_UNIT_BASE * 2.0) as u8))
            .inner_margin(Margin::same(margin))
    }
}

pub fn ansiPalette16(idx: u8, bright: bool, dark: bool) -> Color32 {
    if dark {
        match (idx % 8, bright) {
            (0, false) => Color32::from_rgb(92, 102, 118),
            (1, false) => Color32::from_rgb(228, 94, 94),
            (2, false) => Color32::from_rgb(72, 201, 146),
            (3, false) => Color32::from_rgb(245, 183, 49),
            (4, false) => Color32::from_rgb(78, 168, 246),
            (5, false) => Color32::from_rgb(186, 134, 248),
            (6, false) => Color32::from_rgb(66, 206, 224),
            (7, false) => Color32::from_rgb(218, 224, 234),
            (0, true) => Color32::from_rgb(138, 150, 168),
            (1, true) => Color32::from_rgb(252, 118, 118),
            (2, true) => Color32::from_rgb(102, 228, 168),
            (3, true) => Color32::from_rgb(255, 206, 86),
            (4, true) => Color32::from_rgb(110, 192, 255),
            (5, true) => Color32::from_rgb(212, 162, 255),
            (6, true) => Color32::from_rgb(102, 232, 246),
            _ => Color32::from_rgb(244, 247, 252),
        }
    } else {
        match (idx % 8, bright) {
            (0, false) => Color32::from_rgb(44, 52, 66),
            (1, false) => Color32::from_rgb(184, 38, 42),
            (2, false) => Color32::from_rgb(14, 118, 70),
            (3, false) => Color32::from_rgb(158, 96, 8),
            (4, false) => Color32::from_rgb(16, 90, 178),
            (5, false) => Color32::from_rgb(132, 46, 176),
            (6, false) => Color32::from_rgb(12, 116, 134),
            (7, false) => Color32::from_rgb(24, 30, 42),
            (0, true) => Color32::from_rgb(88, 98, 114),
            (1, true) => Color32::from_rgb(212, 48, 52),
            (2, true) => Color32::from_rgb(18, 138, 82),
            (3, true) => Color32::from_rgb(180, 112, 12),
            (4, true) => Color32::from_rgb(22, 108, 206),
            (5, true) => Color32::from_rgb(154, 58, 200),
            (6, true) => Color32::from_rgb(16, 134, 154),
            _ => Color32::from_rgb(16, 22, 32),
        }
    }
}

pub fn ansiIndexedColor(idx: u8, bold: bool, dark: bool) -> Color32 {
    if idx < 16 {
        ansiPalette16(idx % 8, idx >= 8 || bold, dark)
    } else if idx >= 232 {
        let v = 8 + (idx - 232) * 10;
        let out = if dark { v } else { 255u8.saturating_sub(v).min(120) };
        Color32::from_rgb(out, out, out)
    } else {
        let n = idx - 16;
        let comp = |c: u8| if c == 0 { 0 } else { 55 + c * 40 };
        let mut r = comp(n / 36);
        let mut g = comp((n % 36) / 6);
        let mut b = comp(n % 6);
        if !dark {
            let lum = (r as u16 * 299 + g as u16 * 587 + b as u16 * 114) / 1000;
            if lum > 155 {
                r = (r as u16 * 65 / 100) as u8;
                g = (g as u16 * 65 / 100) as u8;
                b = (b as u16 * 65 / 100) as u8;
            }
        }
        Color32::from_rgb(r, g, b)
    }
}

pub fn ansiSpecColor(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn rgbBytes(rgb: [u8; 4]) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

pub fn rgbaBytes(rgba: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
}

pub fn withRawAlpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

pub fn windowCloseHoverBg() -> Color32 {
    Color32::from_rgb(208, 48, 56)
}

pub fn badgeHaloColor(dark: bool, alphaSteps: u8) -> Color32 {
    let a = alphaLevel(alphaSteps);
    if dark {
        Color32::from_rgba_unmultiplied(12, 16, 22, a)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, a)
    }
}

pub fn marqueePalette(isWindow: bool) -> (Color32, Color32, Color32) {
    if isWindow {
        (
            Color32::from_rgb(56, 152, 242),
            Color32::from_rgba_unmultiplied(56, 152, 242, alphaLevel(2)),
            Color32::from_rgba_unmultiplied(20, 44, 72, alphaLevel(14)),
        )
    } else {
        (
            Color32::from_rgb(66, 206, 118),
            Color32::from_rgba_unmultiplied(66, 206, 118, alphaLevel(2)),
            Color32::from_rgba_unmultiplied(18, 56, 36, alphaLevel(14)),
        )
    }
}

pub fn viewportHighlightCyan() -> Color32 {
    Color32::from_rgb(72, 224, 255)
}

pub fn boxZoomColor() -> Color32 {
    Color32::from_rgb(66, 206, 250)
}

pub fn axisColor(axis: usize, positive: bool) -> Color32 {
    match (axis, positive) {
        (0, true) => Color32::from_rgb(232, 76, 76),
        (0, false) => Color32::from_rgb(138, 60, 64),
        (1, true) => Color32::from_rgb(66, 198, 108),
        (1, false) => Color32::from_rgb(54, 118, 76),
        (2, true) => Color32::from_rgb(56, 152, 242),
        (2, false) => Color32::from_rgb(54, 96, 146),
        (3, _) => Color32::from_rgb(236, 92, 92),
        (4, _) => Color32::from_rgb(66, 206, 118),
        _ => Color32::from_rgb(66, 162, 250),
    }
}

pub fn viewGizmoColors() -> (Color32, Color32, Color32) {
    (
        Color32::from_rgb(18, 22, 28),
        Color32::from_rgb(195, 202, 212),
        Color32::from_rgb(185, 194, 208),
    )
}

pub fn plotCanvasColors(tintIdx: u8) -> (Color32, Color32, Color32, Color32) {
    match tintIdx {
        0 => (
            Color32::from_rgb(227, 231, 237),
            Color32::from_rgb(217, 222, 229),
            Color32::from_rgb(184, 193, 206),
            Color32::from_rgb(30, 41, 59),
        ),
        1 => (
            Color32::from_rgb(209, 217, 227),
            Color32::from_rgb(198, 207, 218),
            Color32::from_rgb(165, 176, 192),
            Color32::from_rgb(30, 41, 59),
        ),
        _ => (
            Color32::from_rgb(24, 29, 38),
            Color32::from_rgb(20, 24, 32),
            Color32::from_rgb(56, 66, 84),
            Color32::from_rgb(218, 226, 238),
        ),
    }
}

pub fn chartSeriesPalette(lightCanvas: bool) -> &'static [Color32] {
    const LIGHT: [Color32; 8] = [
        Color32::from_rgb(161, 98, 7),
        Color32::from_rgb(77, 124, 15),
        Color32::from_rgb(162, 28, 175),
        Color32::from_rgb(3, 105, 161),
        Color32::from_rgb(180, 83, 9),
        Color32::from_rgb(109, 40, 217),
        Color32::from_rgb(4, 120, 87),
        Color32::from_rgb(190, 18, 60),
    ];
    const DARK: [Color32; 8] = [
        Color32::from_rgb(250, 204, 21),
        Color32::from_rgb(163, 230, 53),
        Color32::from_rgb(244, 114, 182),
        Color32::from_rgb(56, 189, 248),
        Color32::from_rgb(251, 146, 60),
        Color32::from_rgb(192, 132, 252),
        Color32::from_rgb(74, 222, 128),
        Color32::from_rgb(248, 113, 113),
    ];
    if lightCanvas { &LIGHT } else { &DARK }
}

pub fn chartSeriesColor(name: &str, idx: usize, lightCanvas: bool) -> Color32 {
    if lightCanvas {
        match name {
            "Ux" | "U" => Color32::from_rgb(29, 78, 216),
            "Uy" => Color32::from_rgb(194, 65, 12),
            "Uz" => Color32::from_rgb(21, 128, 61),
            "p_rgh" | "p" => Color32::from_rgb(185, 28, 28),
            "h" | "T" | "e" => Color32::from_rgb(126, 34, 206),
            "k" => Color32::from_rgb(15, 118, 110),
            "epsilon" => Color32::from_rgb(190, 24, 93),
            "omega" => Color32::from_rgb(14, 116, 144),
            _ => {
                let pal = chartSeriesPalette(true);
                pal[idx % pal.len()]
            }
        }
    } else {
        match name {
            "Ux" | "U" => Color32::from_rgb(96, 165, 250),
            "Uy" => Color32::from_rgb(251, 146, 60),
            "Uz" => Color32::from_rgb(74, 222, 128),
            "p_rgh" | "p" => Color32::from_rgb(248, 113, 113),
            "h" | "T" | "e" => Color32::from_rgb(192, 132, 252),
            "k" => Color32::from_rgb(45, 212, 191),
            "epsilon" => Color32::from_rgb(244, 114, 182),
            "omega" => Color32::from_rgb(34, 211, 238),
            _ => {
                let pal = chartSeriesPalette(false);
                pal[idx % pal.len()]
            }
        }
    }
}
