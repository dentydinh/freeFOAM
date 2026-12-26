use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::f32::consts::TAU;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum SvgIcon {
    Folder = 0,
    FolderOpen,
    Clock,
    Database,
    Cog,
    Layers,
    FileCode,
    Terminal,
    Box,
    FileText,
    Diamond,
    File,
    ChevronRight,
    ChevronDown,
    ChevronsUp,
    Search,
    RefreshCw,
    X,
    Eye,
    EyeOff,
    CheckSquare,
    Ban,
    FilePlus,
    Save,
    Upload,
    Download,
    PanelLeft,
    Enclosure,
    Droplet,
    Boolean,
    Split,
    Wrench,
    GridMesh,
    Ruler,
    SectionCut,
    Activity,
    Calculator,
    Tag,
    Play,
    Stop,
    ExternalLink,
    Sun,
    Moon,
    Mouse,
    Globe,
    Server,
    Keyboard,
    HardDrive,
    Palette,
    History,
    Trash,
    Minimize,
    Maximize,
    Restore,
    Wind,
    Cpu,
    HelpCircle,
    ArrowMove,
    PullExtrude,
    FillPatch,
    SplitBody,
    ProjectCurve,
    ShellOffset,
    MirrorFlip,
    ShareTopo,
    VolumeExtract,
    Pin,
    PinOff,
    SeedBound,
    CompassUcs,
    PencilSketch,
    PlaneDatum,
    MassScale,
    StitchHeal,
    CheckGeom,
    SketchLine,
    SketchRect,
    SketchCircle,
    SketchArc,
    Revolve,
    PipeSweep,
    LoftSkin,
    PrimitiveBox,
    PatternGrid,
    UnifyNormals,
    Interference,
    BoxSelect,
    UndoCad,
    RedoCad,
    ViewIso,
    ViewFit,
    UcsWorld,
    UcsFace,
    UcsOrigin,
    UcsXPlus,
    UcsYPlus,
    UcsZPlus,
    SketchPolygon,
    SketchSpline,
    SketchOffset,
    SketchFillet,
    SketchTrim,
    SketchBoolean,
    Rotate3d,
    Camera,
}

impl SvgIcon {
    pub const COUNT: usize = 105;

    fn source(self) -> &'static str {
        match self {
            Self::Folder => include_str!("../../../assets/icons/folder.svg"),
            Self::FolderOpen => include_str!("../../../assets/icons/folder-open.svg"),
            Self::Clock => include_str!("../../../assets/icons/clock.svg"),
            Self::Database => include_str!("../../../assets/icons/database.svg"),
            Self::Cog => include_str!("../../../assets/icons/cog.svg"),
            Self::Layers => include_str!("../../../assets/icons/layers.svg"),
            Self::FileCode => include_str!("../../../assets/icons/file-code.svg"),
            Self::Terminal => include_str!("../../../assets/icons/terminal.svg"),
            Self::Box => include_str!("../../../assets/icons/box.svg"),
            Self::FileText => include_str!("../../../assets/icons/file-text.svg"),
            Self::Diamond => include_str!("../../../assets/icons/diamond.svg"),
            Self::File => include_str!("../../../assets/icons/file.svg"),
            Self::ChevronRight => include_str!("../../../assets/icons/chevron-right.svg"),
            Self::ChevronDown => include_str!("../../../assets/icons/chevron-down.svg"),
            Self::ChevronsUp => include_str!("../../../assets/icons/chevrons-up.svg"),
            Self::Search => include_str!("../../../assets/icons/search.svg"),
            Self::RefreshCw => include_str!("../../../assets/icons/refresh-cw.svg"),
            Self::X => include_str!("../../../assets/icons/x.svg"),
            Self::Eye => include_str!("../../../assets/icons/eye.svg"),
            Self::EyeOff => include_str!("../../../assets/icons/eye-off.svg"),
            Self::CheckSquare => include_str!("../../../assets/icons/check-square.svg"),
            Self::Ban => include_str!("../../../assets/icons/ban.svg"),
            Self::FilePlus => include_str!("../../../assets/icons/file-plus.svg"),
            Self::Save => include_str!("../../../assets/icons/save.svg"),
            Self::Upload => include_str!("../../../assets/icons/upload.svg"),
            Self::Download => include_str!("../../../assets/icons/download.svg"),
            Self::PanelLeft => include_str!("../../../assets/icons/panel-left.svg"),
            Self::Enclosure => include_str!("../../../assets/icons/enclosure.svg"),
            Self::Droplet => include_str!("../../../assets/icons/droplet.svg"),
            Self::Boolean => include_str!("../../../assets/icons/boolean.svg"),
            Self::Split => include_str!("../../../assets/icons/split.svg"),
            Self::Wrench => include_str!("../../../assets/icons/wrench.svg"),
            Self::GridMesh => include_str!("../../../assets/icons/grid-mesh.svg"),
            Self::Ruler => include_str!("../../../assets/icons/ruler.svg"),
            Self::SectionCut => include_str!("../../../assets/icons/section-cut.svg"),
            Self::Activity => include_str!("../../../assets/icons/activity.svg"),
            Self::Calculator => include_str!("../../../assets/icons/calculator.svg"),
            Self::Tag => include_str!("../../../assets/icons/tag.svg"),
            Self::Play => include_str!("../../../assets/icons/play.svg"),
            Self::Stop => include_str!("../../../assets/icons/stop.svg"),
            Self::ExternalLink => include_str!("../../../assets/icons/external-link.svg"),
            Self::Sun => include_str!("../../../assets/icons/sun.svg"),
            Self::Moon => include_str!("../../../assets/icons/moon.svg"),
            Self::Mouse => include_str!("../../../assets/icons/mouse.svg"),
            Self::Globe => include_str!("../../../assets/icons/globe.svg"),
            Self::Server => include_str!("../../../assets/icons/server.svg"),
            Self::Keyboard => include_str!("../../../assets/icons/keyboard.svg"),
            Self::HardDrive => include_str!("../../../assets/icons/hard-drive.svg"),
            Self::Palette => include_str!("../../../assets/icons/palette.svg"),
            Self::History => include_str!("../../../assets/icons/history.svg"),
            Self::Trash => include_str!("../../../assets/icons/trash.svg"),
            Self::Minimize => include_str!("../../../assets/icons/minimize.svg"),
            Self::Maximize => include_str!("../../../assets/icons/maximize.svg"),
            Self::Restore => include_str!("../../../assets/icons/restore.svg"),
            Self::Wind => include_str!("../../../assets/icons/wind.svg"),
            Self::Cpu => include_str!("../../../assets/icons/cpu.svg"),
            Self::HelpCircle => include_str!("../../../assets/icons/help-circle.svg"),
            Self::ArrowMove => include_str!("../../../assets/icons/arrow-move.svg"),
            Self::PullExtrude => include_str!("../../../assets/icons/pull-extrude.svg"),
            Self::FillPatch => include_str!("../../../assets/icons/fill-patch.svg"),
            Self::SplitBody => include_str!("../../../assets/icons/split-body.svg"),
            Self::ProjectCurve => include_str!("../../../assets/icons/project-curve.svg"),
            Self::ShellOffset => include_str!("../../../assets/icons/shell-offset.svg"),
            Self::MirrorFlip => include_str!("../../../assets/icons/mirror-flip.svg"),
            Self::ShareTopo => include_str!("../../../assets/icons/share-topo.svg"),
            Self::VolumeExtract => include_str!("../../../assets/icons/volume-extract.svg"),
            Self::Pin => include_str!("../../../assets/icons/pin.svg"),
            Self::PinOff => include_str!("../../../assets/icons/pin-off.svg"),
            Self::SeedBound => include_str!("../../../assets/icons/seed-bound.svg"),
            Self::CompassUcs => include_str!("../../../assets/icons/compass-ucs.svg"),
            Self::PencilSketch => include_str!("../../../assets/icons/pencil-sketch.svg"),
            Self::PlaneDatum => include_str!("../../../assets/icons/plane-datum.svg"),
            Self::MassScale => include_str!("../../../assets/icons/mass-scale.svg"),
            Self::StitchHeal => include_str!("../../../assets/icons/stitch-heal.svg"),
            Self::CheckGeom => include_str!("../../../assets/icons/check-geom.svg"),
            Self::SketchLine => include_str!("../../../assets/icons/sketch-line.svg"),
            Self::SketchRect => include_str!("../../../assets/icons/sketch-rect.svg"),
            Self::SketchCircle => include_str!("../../../assets/icons/sketch-circle.svg"),
            Self::SketchArc => include_str!("../../../assets/icons/sketch-arc.svg"),
            Self::Revolve => include_str!("../../../assets/icons/revolve.svg"),
            Self::PipeSweep => include_str!("../../../assets/icons/pipe-sweep.svg"),
            Self::LoftSkin => include_str!("../../../assets/icons/loft-skin.svg"),
            Self::PrimitiveBox => include_str!("../../../assets/icons/primitive-box.svg"),
            Self::PatternGrid => include_str!("../../../assets/icons/pattern-grid.svg"),
            Self::UnifyNormals => include_str!("../../../assets/icons/unify-normals.svg"),
            Self::Interference => include_str!("../../../assets/icons/interference.svg"),
            Self::BoxSelect => include_str!("../../../assets/icons/box-select.svg"),
            Self::UndoCad => include_str!("../../../assets/icons/undo-cad.svg"),
            Self::RedoCad => include_str!("../../../assets/icons/redo-cad.svg"),
            Self::ViewIso => include_str!("../../../assets/icons/view-iso.svg"),
            Self::ViewFit => include_str!("../../../assets/icons/view-fit.svg"),
            Self::UcsWorld => include_str!("../../../assets/icons/ucs-world.svg"),
            Self::UcsFace => include_str!("../../../assets/icons/ucs-face.svg"),
            Self::UcsOrigin => include_str!("../../../assets/icons/ucs-origin.svg"),
            Self::UcsXPlus => include_str!("../../../assets/icons/ucs-x-plus.svg"),
            Self::UcsYPlus => include_str!("../../../assets/icons/ucs-y-plus.svg"),
            Self::UcsZPlus => include_str!("../../../assets/icons/ucs-z-plus.svg"),
            Self::SketchPolygon => include_str!("../../../assets/icons/sketch-polygon.svg"),
            Self::SketchSpline => include_str!("../../../assets/icons/sketch-spline.svg"),
            Self::SketchOffset => include_str!("../../../assets/icons/sketch-offset.svg"),
            Self::SketchFillet => include_str!("../../../assets/icons/sketch-fillet.svg"),
            Self::SketchTrim => include_str!("../../../assets/icons/sketch-trim.svg"),
            Self::SketchBoolean => include_str!("../../../assets/icons/sketch-boolean.svg"),
            Self::Rotate3d => include_str!("../../../assets/icons/rotate-3d.svg"),
            Self::Camera => include_str!("../../../assets/icons/camera.svg"),
        }
    }
}

#[derive(Debug, Clone)]
enum SvgPrim {
    Polyline { pts: Vec<[f32; 2]>, closed: bool },
    Circle { cx: f32, cy: f32, r: f32 },
    RoundedRect { x: f32, y: f32, w: f32, h: f32, rx: f32 },
    Line { a: [f32; 2], b: [f32; 2] },
}

#[derive(Debug, Clone)]
struct SvgGraphic {
    prims: Vec<SvgPrim>,
    strokeScale: f32,
}

static ICON_CACHE: OnceLock<Vec<SvgGraphic>> = OnceLock::new();

fn graphicFor(icon: SvgIcon) -> &'static SvgGraphic {
    let cache = ICON_CACHE.get_or_init(|| {
        let mut all = Vec::with_capacity(SvgIcon::COUNT);
        for raw in [
            SvgIcon::Folder,
            SvgIcon::FolderOpen,
            SvgIcon::Clock,
            SvgIcon::Database,
            SvgIcon::Cog,
            SvgIcon::Layers,
            SvgIcon::FileCode,
            SvgIcon::Terminal,
            SvgIcon::Box,
            SvgIcon::FileText,
            SvgIcon::Diamond,
            SvgIcon::File,
            SvgIcon::ChevronRight,
            SvgIcon::ChevronDown,
            SvgIcon::ChevronsUp,
            SvgIcon::Search,
            SvgIcon::RefreshCw,
            SvgIcon::X,
            SvgIcon::Eye,
            SvgIcon::EyeOff,
            SvgIcon::CheckSquare,
            SvgIcon::Ban,
            SvgIcon::FilePlus,
            SvgIcon::Save,
            SvgIcon::Upload,
            SvgIcon::Download,
            SvgIcon::PanelLeft,
            SvgIcon::Enclosure,
            SvgIcon::Droplet,
            SvgIcon::Boolean,
            SvgIcon::Split,
            SvgIcon::Wrench,
            SvgIcon::GridMesh,
            SvgIcon::Ruler,
            SvgIcon::SectionCut,
            SvgIcon::Activity,
            SvgIcon::Calculator,
            SvgIcon::Tag,
            SvgIcon::Play,
            SvgIcon::Stop,
            SvgIcon::ExternalLink,
            SvgIcon::Sun,
            SvgIcon::Moon,
            SvgIcon::Mouse,
            SvgIcon::Globe,
            SvgIcon::Server,
            SvgIcon::Keyboard,
            SvgIcon::HardDrive,
            SvgIcon::Palette,
            SvgIcon::History,
            SvgIcon::Trash,
            SvgIcon::Minimize,
            SvgIcon::Maximize,
            SvgIcon::Restore,
            SvgIcon::Wind,
            SvgIcon::Cpu,
            SvgIcon::HelpCircle,
            SvgIcon::ArrowMove,
            SvgIcon::PullExtrude,
            SvgIcon::FillPatch,
            SvgIcon::SplitBody,
            SvgIcon::ProjectCurve,
            SvgIcon::ShellOffset,
            SvgIcon::MirrorFlip,
            SvgIcon::ShareTopo,
            SvgIcon::VolumeExtract,
            SvgIcon::Pin,
            SvgIcon::PinOff,
            SvgIcon::SeedBound,
            SvgIcon::CompassUcs,
            SvgIcon::PencilSketch,
            SvgIcon::PlaneDatum,
            SvgIcon::MassScale,
            SvgIcon::StitchHeal,
            SvgIcon::CheckGeom,
            SvgIcon::SketchLine,
            SvgIcon::SketchRect,
            SvgIcon::SketchCircle,
            SvgIcon::SketchArc,
            SvgIcon::Revolve,
            SvgIcon::PipeSweep,
            SvgIcon::LoftSkin,
            SvgIcon::PrimitiveBox,
            SvgIcon::PatternGrid,
            SvgIcon::UnifyNormals,
            SvgIcon::Interference,
            SvgIcon::BoxSelect,
            SvgIcon::UndoCad,
            SvgIcon::RedoCad,
            SvgIcon::ViewIso,
            SvgIcon::ViewFit,
            SvgIcon::UcsWorld,
            SvgIcon::UcsFace,
            SvgIcon::UcsOrigin,
            SvgIcon::UcsXPlus,
            SvgIcon::UcsYPlus,
            SvgIcon::UcsZPlus,
            SvgIcon::SketchPolygon,
            SvgIcon::SketchSpline,
            SvgIcon::SketchOffset,
            SvgIcon::SketchFillet,
            SvgIcon::SketchTrim,
            SvgIcon::SketchBoolean,
            SvgIcon::Rotate3d,
            SvgIcon::Camera,
        ] {
            all.push(parseSvg(raw.source()));
        }
        all
    });
    &cache[icon as usize]
}

pub fn paintSvg(painter: &egui::Painter, rect: Rect, icon: SvgIcon, color: Color32) {
    let g = graphicFor(icon);
    let side = rect.width().min(rect.height()).max(1.0);
    let origin = pos2(
        rect.center().x - side * 0.5,
        rect.center().y - side * 0.5,
    );
    let strokeW = (side * g.strokeScale).clamp(1.0, 2.2);
    let stroke = Stroke::new(strokeW, color);

    let mapPt = |p: [f32; 2]| pos2(origin.x + p[0] * side, origin.y + p[1] * side);

    for prim in &g.prims {
        match prim {
            SvgPrim::Line { a, b } => {
                let pa = mapPt(*a);
                let pb = mapPt(*b);
                if (pa - pb).length_sq() < 0.04 {
                    painter.circle_filled(pa, strokeW * 0.65, color);
                } else {
                    painter.line_segment([pa, pb], stroke);
                }
            }
            SvgPrim::Circle { cx, cy, r } => {
                let center = mapPt([*cx, *cy]);
                let rad = (*r * side).max(0.7);
                if rad <= 1.2 {
                    painter.circle_filled(center, rad, color);
                } else {
                    painter.circle_stroke(center, rad, stroke);
                }
            }
            SvgPrim::RoundedRect { x, y, w, h, rx } => {
                let r = Rect::from_min_size(mapPt([*x, *y]), vec2(*w * side, *h * side));
                let cr = (*rx * side).round().clamp(0.0, 255.0) as u8;
                painter.rect_stroke(r, CornerRadius::same(cr), stroke, egui::StrokeKind::Middle);
            }
            SvgPrim::Polyline { pts, closed } => {
                if pts.len() < 2 {
                    continue;
                }
                let mapped: Vec<Pos2> = pts.iter().map(|p| mapPt(*p)).collect();
                if *closed {
                    painter.add(Shape::closed_line(mapped, stroke));
                } else {
                    painter.add(Shape::line(mapped, stroke));
                }
            }
        }
    }
}

fn parseSvg(xml: &str) -> SvgGraphic {
    let mut vbX = 0.0_f32;
    let mut vbY = 0.0_f32;
    let mut vbW = 24.0_f32;
    let mut vbH = 24.0_f32;
    let mut strokeWidth = 1.9_f32;
    let mut prims = Vec::new();

    let mut rest = xml;
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt + 1..];
        let Some(gt) = rest.find('>') else { break };
        let tag = rest[..gt].trim();
        rest = &rest[gt + 1..];
        if tag.is_empty() || tag.starts_with('/') || tag.starts_with('!') || tag.starts_with('?') {
            continue;
        }
        let nameEnd = tag
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(tag.len());
        let name = &tag[..nameEnd];
        let attrs = &tag[nameEnd..];

        match name {
            "svg" => {
                if let Some(vb) = attrStr(attrs, "viewBox") {
                    let nums = parseF32List(vb);
                    if nums.len() >= 4 && nums[2] > 0.0 && nums[3] > 0.0 {
                        vbX = nums[0];
                        vbY = nums[1];
                        vbW = nums[2];
                        vbH = nums[3];
                    }
                }
                if let Some(sw) = attrF32(attrs, "stroke-width") {
                    strokeWidth = sw;
                }
            }
            "line" => {
                let x1 = attrF32(attrs, "x1").unwrap_or(0.0);
                let y1 = attrF32(attrs, "y1").unwrap_or(0.0);
                let x2 = attrF32(attrs, "x2").unwrap_or(0.0);
                let y2 = attrF32(attrs, "y2").unwrap_or(0.0);
                prims.push(SvgPrim::Line {
                    a: normPt(x1, y1, vbX, vbY, vbW, vbH),
                    b: normPt(x2, y2, vbX, vbY, vbW, vbH),
                });
            }
            "circle" => {
                let cx = attrF32(attrs, "cx").unwrap_or(0.0);
                let cy = attrF32(attrs, "cy").unwrap_or(0.0);
                let r = attrF32(attrs, "r").unwrap_or(0.0);
                let p = normPt(cx, cy, vbX, vbY, vbW, vbH);
                prims.push(SvgPrim::Circle {
                    cx: p[0],
                    cy: p[1],
                    r: r / vbW.max(vbH),
                });
            }
            "ellipse" => {
                let cx = attrF32(attrs, "cx").unwrap_or(0.0);
                let cy = attrF32(attrs, "cy").unwrap_or(0.0);
                let rx = attrF32(attrs, "rx").unwrap_or(0.0);
                let ry = attrF32(attrs, "ry").unwrap_or(0.0);
                let segs = 20usize;
                let mut pts = Vec::with_capacity(segs);
                for i in 0..segs {
                    let a = (i as f32 / segs as f32) * TAU;
                    pts.push(normPt(cx + rx * a.cos(), cy + ry * a.sin(), vbX, vbY, vbW, vbH));
                }
                prims.push(SvgPrim::Polyline { pts, closed: true });
            }
            "rect" => {
                let x = attrF32(attrs, "x").unwrap_or(0.0);
                let y = attrF32(attrs, "y").unwrap_or(0.0);
                let w = attrF32(attrs, "width").unwrap_or(0.0);
                let h = attrF32(attrs, "height").unwrap_or(0.0);
                let rx = attrF32(attrs, "rx").or_else(|| attrF32(attrs, "ry")).unwrap_or(0.0);
                let p = normPt(x, y, vbX, vbY, vbW, vbH);
                prims.push(SvgPrim::RoundedRect {
                    x: p[0],
                    y: p[1],
                    w: w / vbW,
                    h: h / vbH,
                    rx: rx / vbW.max(vbH),
                });
            }
            "polyline" | "polygon" => {
                if let Some(pstr) = attrStr(attrs, "points") {
                    let nums = parseF32List(pstr);
                    let mut pts = Vec::with_capacity(nums.len() / 2);
                    for pair in nums.chunks_exact(2) {
                        pts.push(normPt(pair[0], pair[1], vbX, vbY, vbW, vbH));
                    }
                    if pts.len() >= 2 {
                        prims.push(SvgPrim::Polyline {
                            pts,
                            closed: name == "polygon",
                        });
                    }
                }
            }
            "path" => {
                if let Some(d) = attrStr(attrs, "d") {
                    parseSvgPathD(d, vbX, vbY, vbW, vbH, &mut prims);
                }
            }
            _ => {}
        }
    }

    SvgGraphic {
        prims,
        strokeScale: (strokeWidth / vbW.max(vbH)).clamp(0.055, 0.11),
    }
}

#[inline]
fn normPt(x: f32, y: f32, vbX: f32, vbY: f32, vbW: f32, vbH: f32) -> [f32; 2] {
    [(x - vbX) / vbW, (y - vbY) / vbH]
}

fn attrStr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let mut s = attrs;
    while let Some(pos) = s.find(key) {
        let beforeOk = pos == 0 || s.as_bytes()[pos - 1].is_ascii_whitespace();
        let after = &s[pos + key.len()..];
        let trimmed = after.trim_start();
        if beforeOk && let Some(eqRest) = trimmed.strip_prefix('=') {
            let valPart = eqRest.trim_start();
            if let Some(q) = valPart.as_bytes().first().copied()
                && (q == b'"' || q == b'\'')
            {
                let inner = &valPart[1..];
                if let Some(end) = inner.find(q as char) {
                    return Some(&inner[..end]);
                }
            }
        }
        s = &s[pos + key.len()..];
    }
    None
}

fn attrF32(attrs: &str, key: &str) -> Option<f32> {
    attrStr(attrs, key)?.trim().parse::<f32>().ok()
}

fn parseF32List(s: &str) -> Vec<f32> {
    let mut cur = PathScanner::new(s);
    let mut out = Vec::new();
    while let Some(v) = cur.nextNumber() {
        out.push(v);
    }
    out
}

struct PathScanner<'a> {
    bytes: &'a [u8],
    i: usize,
}

impl<'a> PathScanner<'a> {
    fn new(s: &'a str) -> Self {
        Self { bytes: s.as_bytes(), i: 0 }
    }

    fn skipSep(&mut self) {
        while self.i < self.bytes.len() {
            let b = self.bytes[self.i];
            if b.is_ascii_whitespace() || b == b',' {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn peekCmd(&mut self) -> Option<u8> {
        self.skipSep();
        let b = *self.bytes.get(self.i)?;
        if b.is_ascii_alphabetic() { Some(b) } else { None }
    }

    fn nextCmd(&mut self) -> Option<u8> {
        let c = self.peekCmd()?;
        self.i += 1;
        Some(c)
    }

    fn nextFlag(&mut self) -> Option<bool> {
        self.skipSep();
        let b = *self.bytes.get(self.i)?;
        if b == b'0' || b == b'1' {
            self.i += 1;
            Some(b == b'1')
        } else {
            None
        }
    }

    fn nextNumber(&mut self) -> Option<f32> {
        self.skipSep();
        let start = self.i;
        if self.i < self.bytes.len() && (self.bytes[self.i] == b'+' || self.bytes[self.i] == b'-') {
            self.i += 1;
        }
        let mut hasDigit = false;
        while self.i < self.bytes.len() && self.bytes[self.i].is_ascii_digit() {
            hasDigit = true;
            self.i += 1;
        }
        if self.i < self.bytes.len() && self.bytes[self.i] == b'.' {
            self.i += 1;
            while self.i < self.bytes.len() && self.bytes[self.i].is_ascii_digit() {
                hasDigit = true;
                self.i += 1;
            }
        }
        if !hasDigit {
            self.i = start;
            return None;
        }
        if self.i < self.bytes.len() && (self.bytes[self.i] == b'e' || self.bytes[self.i] == b'E') {
            let expStart = self.i;
            self.i += 1;
            if self.i < self.bytes.len() && (self.bytes[self.i] == b'+' || self.bytes[self.i] == b'-') {
                self.i += 1;
            }
            let mut expDigits = false;
            while self.i < self.bytes.len() && self.bytes[self.i].is_ascii_digit() {
                expDigits = true;
                self.i += 1;
            }
            if !expDigits {
                self.i = expStart;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.i]).ok()?.parse::<f32>().ok()
    }
}

fn parseSvgPathD(
    d: &str,
    vbX: f32,
    vbY: f32,
    vbW: f32,
    vbH: f32,
    out: &mut Vec<SvgPrim>,
) {
    let mut sc = PathScanner::new(d);
    let mut cx = 0.0_f32;
    let mut cy = 0.0_f32;
    let mut sx = 0.0_f32;
    let mut sy = 0.0_f32;
    let mut lastCtrl: Option<[f32; 2]> = None;
    let mut lastCmd = 0u8;
    let mut curPts: Vec<[f32; 2]> = Vec::new();

    let flush = |pts: &mut Vec<[f32; 2]>, closed: bool, out: &mut Vec<SvgPrim>| {
        if pts.len() >= 2 {
            out.push(SvgPrim::Polyline {
                pts: std::mem::take(pts),
                closed,
            });
        } else {
            pts.clear();
        }
    };

    while sc.i < sc.bytes.len() {
        let cmd = if let Some(c) = sc.nextCmd() {
            c
        } else {
            break;
        };

        let mut active = cmd;
        loop {
            match active {
                b'M' | b'm' => {
                    let Some(x) = sc.nextNumber() else { break };
                    let Some(y) = sc.nextNumber() else { break };
                    flush(&mut curPts, false, out);
                    if active == b'm' {
                        cx += x;
                        cy += y;
                    } else {
                        cx = x;
                        cy = y;
                    }
                    sx = cx;
                    sy = cy;
                    curPts.push(normPt(cx, cy, vbX, vbY, vbW, vbH));
                    lastCtrl = None;
                    lastCmd = active;
                    active = if active == b'm' { b'l' } else { b'L' };
                }
                b'L' | b'l' => {
                    let Some(x) = sc.nextNumber() else { break };
                    let Some(y) = sc.nextNumber() else { break };
                    if active == b'l' {
                        cx += x;
                        cy += y;
                    } else {
                        cx = x;
                        cy = y;
                    }
                    curPts.push(normPt(cx, cy, vbX, vbY, vbW, vbH));
                    lastCtrl = None;
                    lastCmd = active;
                }
                b'H' | b'h' => {
                    let Some(x) = sc.nextNumber() else { break };
                    cx = if active == b'h' { cx + x } else { x };
                    curPts.push(normPt(cx, cy, vbX, vbY, vbW, vbH));
                    lastCtrl = None;
                    lastCmd = active;
                }
                b'V' | b'v' => {
                    let Some(y) = sc.nextNumber() else { break };
                    cy = if active == b'v' { cy + y } else { y };
                    curPts.push(normPt(cx, cy, vbX, vbY, vbW, vbH));
                    lastCtrl = None;
                    lastCmd = active;
                }
                b'C' | b'c' => {
                    let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                    ) else {
                        break;
                    };
                    let (p1x, p1y, p2x, p2y, ex, ey) = if active == b'c' {
                        (cx + x1, cy + y1, cx + x2, cy + y2, cx + x, cy + y)
                    } else {
                        (x1, y1, x2, y2, x, y)
                    };
                    sampleCubic(cx, cy, p1x, p1y, p2x, p2y, ex, ey, vbX, vbY, vbW, vbH, &mut curPts);
                    cx = ex;
                    cy = ey;
                    lastCtrl = Some([p2x, p2y]);
                    lastCmd = active;
                }
                b'S' | b's' => {
                    let (Some(x2), Some(y2), Some(x), Some(y)) = (
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                    ) else {
                        break;
                    };
                    let (p1x, p1y) = if matches!(lastCmd, b'C' | b'c' | b'S' | b's')
                        && let Some([lx, ly]) = lastCtrl
                    {
                        (2.0 * cx - lx, 2.0 * cy - ly)
                    } else {
                        (cx, cy)
                    };
                    let (p2x, p2y, ex, ey) = if active == b's' {
                        (cx + x2, cy + y2, cx + x, cy + y)
                    } else {
                        (x2, y2, x, y)
                    };
                    sampleCubic(cx, cy, p1x, p1y, p2x, p2y, ex, ey, vbX, vbY, vbW, vbH, &mut curPts);
                    cx = ex;
                    cy = ey;
                    lastCtrl = Some([p2x, p2y]);
                    lastCmd = active;
                }
                b'Q' | b'q' => {
                    let (Some(x1), Some(y1), Some(x), Some(y)) = (
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                    ) else {
                        break;
                    };
                    let (qx, qy, ex, ey) = if active == b'q' {
                        (cx + x1, cy + y1, cx + x, cy + y)
                    } else {
                        (x1, y1, x, y)
                    };
                    sampleQuad(cx, cy, qx, qy, ex, ey, vbX, vbY, vbW, vbH, &mut curPts);
                    cx = ex;
                    cy = ey;
                    lastCtrl = Some([qx, qy]);
                    lastCmd = active;
                }
                b'T' | b't' => {
                    let (Some(x), Some(y)) = (sc.nextNumber(), sc.nextNumber()) else { break };
                    let (qx, qy) = if matches!(lastCmd, b'Q' | b'q' | b'T' | b't')
                        && let Some([lx, ly]) = lastCtrl
                    {
                        (2.0 * cx - lx, 2.0 * cy - ly)
                    } else {
                        (cx, cy)
                    };
                    let (ex, ey) = if active == b't' { (cx + x, cy + y) } else { (x, y) };
                    sampleQuad(cx, cy, qx, qy, ex, ey, vbX, vbY, vbW, vbH, &mut curPts);
                    cx = ex;
                    cy = ey;
                    lastCtrl = Some([qx, qy]);
                    lastCmd = active;
                }
                b'A' | b'a' => {
                    let (Some(rx), Some(ry), Some(rot), Some(large), Some(sweep), Some(x), Some(y)) = (
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                        sc.nextFlag(),
                        sc.nextFlag(),
                        sc.nextNumber(),
                        sc.nextNumber(),
                    ) else {
                        break;
                    };
                    let (ex, ey) = if active == b'a' { (cx + x, cy + y) } else { (x, y) };
                    sampleArc(cx, cy, rx, ry, rot, large, sweep, ex, ey, vbX, vbY, vbW, vbH, &mut curPts);
                    cx = ex;
                    cy = ey;
                    lastCtrl = None;
                    lastCmd = active;
                }
                b'Z' | b'z' => {
                    flush(&mut curPts, true, out);
                    cx = sx;
                    cy = sy;
                    lastCtrl = None;
                    lastCmd = active;
                    break;
                }
                _ => break,
            }
            if sc.peekCmd().is_some() {
                break;
            }
        }
    }
    flush(&mut curPts, false, out);
}

#[allow(clippy::too_many_arguments)]
fn sampleCubic(
    x0: f32, y0: f32, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32,
    vbX: f32, vbY: f32, vbW: f32, vbH: f32, out: &mut Vec<[f32; 2]>,
) {
    const STEPS: usize = 8;
    for i in 1..=STEPS {
        let t = i as f32 / STEPS as f32;
        let mt = 1.0 - t;
        let x = mt * mt * mt * x0 + 3.0 * mt * mt * t * x1 + 3.0 * mt * t * t * x2 + t * t * t * x3;
        let y = mt * mt * mt * y0 + 3.0 * mt * mt * t * y1 + 3.0 * mt * t * t * y2 + t * t * t * y3;
        out.push(normPt(x, y, vbX, vbY, vbW, vbH));
    }
}

#[allow(clippy::too_many_arguments)]
fn sampleQuad(
    x0: f32, y0: f32, x1: f32, y1: f32, x2: f32, y2: f32,
    vbX: f32, vbY: f32, vbW: f32, vbH: f32, out: &mut Vec<[f32; 2]>,
) {
    const STEPS: usize = 6;
    for i in 1..=STEPS {
        let t = i as f32 / STEPS as f32;
        let mt = 1.0 - t;
        let x = mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x2;
        let y = mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y2;
        out.push(normPt(x, y, vbX, vbY, vbW, vbH));
    }
}

#[allow(clippy::too_many_arguments)]
fn sampleArc(
    x1: f32, y1: f32, mut rx: f32, mut ry: f32, xRotDeg: f32,
    largeArc: bool, sweep: bool, x2: f32, y2: f32,
    vbX: f32, vbY: f32, vbW: f32, vbH: f32, out: &mut Vec<[f32; 2]>,
) {
    if (x1 - x2).abs() < 1e-5 && (y1 - y2).abs() < 1e-5 {
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-5 || ry < 1e-5 {
        out.push(normPt(x2, y2, vbX, vbY, vbW, vbH));
        return;
    }

    let phi = xRotDeg.to_radians();
    let (sinP, cosP) = phi.sin_cos();
    let dx2 = (x1 - x2) * 0.5;
    let dy2 = (y1 - y2) * 0.5;
    let x1p = cosP * dx2 + sinP * dy2;
    let y1p = -sinP * dx2 + cosP * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = (rx2 * y1p2 + ry2 * x1p2).max(1e-9);
    let sign = if largeArc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * (-ry * x1p / rx);

    let cx = cosP * cxp - sinP * cyp + (x1 + x2) * 0.5;
    let cy = sinP * cxp + cosP * cyp + (y1 + y2) * 0.5;

    let angleBetween = |ux: f32, uy: f32, vx: f32, vy: f32| -> f32 {
        let dot = ux * vx + uy * vy;
        let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1e-9);
        let a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 { -a } else { a }
    };

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;
    let theta1 = angleBetween(1.0, 0.0, ux, uy);
    let mut dtheta = angleBetween(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let steps = ((dtheta.abs() / (TAU / 24.0)).ceil() as usize).clamp(4, 24);
    for i in 1..=steps {
        let th = theta1 + dtheta * (i as f32 / steps as f32);
        let (st, ct) = th.sin_cos();
        let px = cosP * (rx * ct) - sinP * (ry * st) + cx;
        let py = sinP * (rx * ct) + cosP * (ry * st) + cy;
        out.push(normPt(px, py, vbX, vbY, vbW, vbH));
    }
}
