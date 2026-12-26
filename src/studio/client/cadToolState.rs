use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveCadTool {
    #[default]
    Select,
    SeedAndBound,
    Pull,
    Move,
    Fill,
    Combine,
    SplitBody,
    SplitFace,
    ShellOffset,
    Enclosure,
    VolumeExtract,
    ShareTopology,
    Repair,
    CheckGeom,
    Sketch2D,
    Revolve,
    PipeSweep,
    Loft,
    CreatePrimitive,
    MirrorBody,
    PatternBody,
    RemoveFaces,
    InterferenceCheck,
    ExactMeasure,
}

impl ActiveCadTool {
    pub fn title(self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::SeedAndBound => "Seed & Bound",
            Self::Pull => "Pull",
            Self::Move => "Move",
            Self::Fill => "Fill",
            Self::Combine => "Combine",
            Self::SplitBody => "Split Body",
            Self::SplitFace => "Split Face",
            Self::ShellOffset => "Shell / Offset",
            Self::Enclosure => "Enclosure",
            Self::VolumeExtract => "Volume Extract",
            Self::ShareTopology => "Share Topology",
            Self::Repair => "Repair & Stitch",
            Self::CheckGeom => "Check Geometry",
            Self::Sketch2D => "2D Sketch",
            Self::Revolve => "Revolve",
            Self::PipeSweep => "Pipe Sweep",
            Self::Loft => "Loft",
            Self::CreatePrimitive => "Insert Primitive",
            Self::MirrorBody => "Mirror Body",
            Self::PatternBody => "Pattern Body",
            Self::RemoveFaces => "Remove Faces",
            Self::InterferenceCheck => "Interference",
            Self::ExactMeasure => "Exact Distance",
        }
    }

    pub fn guideKey(self) -> &'static str {
        match self {
            Self::Select => "cad.tool.select",
            Self::SeedAndBound => "cad.tool.seedBound",
            Self::Pull => "cad.tool.pull",
            Self::Move => "cad.tool.move",
            Self::Fill => "cad.tool.fill",
            Self::Combine => "cad.tool.combine",
            Self::SplitBody => "cad.tool.splitBody",
            Self::SplitFace => "cad.tool.splitFace",
            Self::ShellOffset => "cad.tool.shell",
            Self::Enclosure => "cad.tool.enclosure",
            Self::VolumeExtract => "cad.tool.volumeExtract",
            Self::ShareTopology => "cad.tool.shareTopo",
            Self::Repair => "cad.tool.repair",
            Self::CheckGeom => "cad.tool.checkGeom",
            Self::Sketch2D => "cad.tool.sketch2d",
            Self::Revolve => "cad.tool.revolve",
            Self::PipeSweep => "cad.tool.pipeSweep",
            Self::Loft => "cad.tool.loft",
            Self::CreatePrimitive => "cad.tool.primitive",
            Self::MirrorBody => "cad.tool.mirror",
            Self::PatternBody => "cad.tool.pattern",
            Self::RemoveFaces => "cad.tool.removeFaces",
            Self::InterferenceCheck => "cad.tool.interference",
            Self::ExactMeasure => "cad.tool.exactMeasure",
        }
    }

    pub fn isInteractive(self) -> bool {
        self != Self::Select
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionBucket {
    #[default]
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoveKind {
    #[default]
    Translate,
    Rotate,
    Scale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MoveAxisMode {
    #[default]
    AxisX,
    AxisY,
    AxisZ,
    FaceNormal,
}

impl MoveAxisMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::AxisX => "X",
            Self::AxisY => "Y",
            Self::AxisZ => "Z",
            Self::FaceNormal => "Normal",
        }
    }

    pub fn unitVec(self, faceNormal: [f32; 3]) -> [f64; 3] {
        match self {
            Self::AxisX => [1.0, 0.0, 0.0],
            Self::AxisY => [0.0, 1.0, 0.0],
            Self::AxisZ => [0.0, 0.0, 1.0],
            Self::FaceNormal => {
                let len = (faceNormal[0] as f64).hypot(faceNormal[1] as f64).hypot(faceNormal[2] as f64);
                if len > 1e-6 {
                    [
                        faceNormal[0] as f64 / len,
                        faceNormal[1] as f64 / len,
                        faceNormal[2] as f64 / len,
                    ]
                } else {
                    [0.0, 0.0, 1.0]
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct MoveToolOpts {
    pub kind: MoveKind,
    pub axis: MoveAxisMode,
    pub distanceM: f64,
    pub angleDeg: f64,
    pub scaleFactor: f64,
    pub copyOnDrag: bool,
    pub anchorPickPending: bool,
}

impl Default for MoveToolOpts {
    fn default() -> Self {
        Self {
            kind: MoveKind::Translate,
            axis: MoveAxisMode::AxisZ,
            distanceM: 0.0,
            angleDeg: 0.0,
            scaleFactor: 1.0,
            copyOnDrag: false,
            anchorPickPending: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PullExtrudeType {
    #[default]
    Auto,
    Add,
    Cut,
    NewBody,
}

impl PullExtrudeType {
    pub const ALL: [Self; 4] = [Self::Auto, Self::Add, Self::Cut, Self::NewBody];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Add => "Add",
            Self::Cut => "Cut",
            Self::NewBody => "New",
        }
    }

    pub fn rpcKey(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Add => "add",
            Self::Cut => "cut",
            Self::NewBody => "new",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PullKind {
    #[default]
    OffsetSolid,
    Fillet,
    Chamfer,
}

#[derive(Debug, Clone)]
pub struct PullToolOpts {
    pub kind: PullKind,
    pub extrudeType: PullExtrudeType,
    pub distanceM: f64,
    pub bothSides: bool,
    pub extendedOffset: bool,
    pub checkSelfInt: bool,
}

impl Default for PullToolOpts {
    fn default() -> Self {
        Self {
            kind: PullKind::OffsetSolid,
            extrudeType: PullExtrudeType::Auto,
            distanceM: 0.100,
            bothSides: false,
            extendedOffset: true,
            checkSelfInt: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FillKind {
    #[default]
    Auto,
    RemoveFillets,
    HealCaps,
}

#[derive(Debug, Clone, Default)]
pub struct FillToolOpts {
    pub kind: FillKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CombineKind {
    #[default]
    Subtract,
    Union,
    Intersect,
    Merge,
}

impl CombineKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Subtract => "Subtract",
            Self::Union => "Union",
            Self::Intersect => "Intersect",
            Self::Merge => "Merge",
        }
    }

    pub fn rpcKey(self) -> &'static str {
        match self {
            Self::Subtract => "subtract",
            Self::Union => "union",
            Self::Intersect => "intersect",
            Self::Merge => "merge",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CombinePrimitive {
    #[default]
    Cylinder,
    Box,
    Sphere,
}

impl CombinePrimitive {
    pub const ALL: [Self; 3] = [Self::Cylinder, Self::Box, Self::Sphere];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cylinder => "Cylinder",
            Self::Box => "Box",
            Self::Sphere => "Sphere",
        }
    }

    pub fn rpcKey(self) -> &'static str {
        match self {
            Self::Cylinder => "cylinder",
            Self::Box => "box",
            Self::Sphere => "sphere",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CombineToolOpts {
    pub kind: CombineKind,
    pub primitive: CombinePrimitive,
    pub sizeRatio: f64,
    pub centerOffset: [f64; 3],
    pub keepCutter: bool,
    pub useMultiBody: bool,
    pub targetBodyId: u32,
    pub toolBodyId: u32,
}

impl Default for CombineToolOpts {
    fn default() -> Self {
        Self {
            kind: CombineKind::Subtract,
            primitive: CombinePrimitive::Cylinder,
            sizeRatio: 0.25,
            centerOffset: [0.0, 0.0, 0.0],
            keepCutter: false,
            useMultiBody: false,
            targetBodyId: 0,
            toolBodyId: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitPlanePreset {
    #[default]
    PlaneYZ,
    PlaneXZ,
    PlaneXY,
    PickedFace,
}

#[derive(Debug, Clone)]
pub struct SplitToolOpts {
    pub preset: SplitPlanePreset,
    pub origin: [f64; 3],
    pub normal: [f64; 3],
    pub offsetM: f64,
    pub flipNormal: bool,
    pub keepBoth: bool,
}

impl Default for SplitToolOpts {
    fn default() -> Self {
        Self {
            preset: SplitPlanePreset::PlaneYZ,
            origin: [0.0, 0.0, 0.0],
            normal: [1.0, 0.0, 0.0],
            offsetM: 0.0,
            flipNormal: false,
            keepBoth: true,
        }
    }
}

impl SplitToolOpts {
    pub fn effectivePlane(&self, defaultOrigin: [f64; 3]) -> ([f64; 3], [f64; 3]) {
        let baseOrig = match self.preset {
            SplitPlanePreset::PickedFace => self.origin,
            _ => defaultOrigin,
        };
        let mut n = match self.preset {
            SplitPlanePreset::PlaneYZ => [1.0, 0.0, 0.0],
            SplitPlanePreset::PlaneXZ => [0.0, 1.0, 0.0],
            SplitPlanePreset::PlaneXY => [0.0, 0.0, 1.0],
            SplitPlanePreset::PickedFace => self.normal,
        };
        let len = n[0].hypot(n[1]).hypot(n[2]);
        if len > 1e-9 {
            n = [n[0] / len, n[1] / len, n[2] / len];
        } else {
            n = [1.0, 0.0, 0.0];
        }
        if self.flipNormal {
            n = [-n[0], -n[1], -n[2]];
        }
        let orig = [
            baseOrig[0] + n[0] * self.offsetM,
            baseOrig[1] + n[1] * self.offsetM,
            baseOrig[2] + n[2] * self.offsetM,
        ];
        (orig, n)
    }
}

#[derive(Debug, Clone)]
pub struct ShellToolOpts {
    pub thicknessM: f64,
    pub outward: bool,
}

impl Default for ShellToolOpts {
    fn default() -> Self {
        Self {
            thicknessM: 0.005,
            outward: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EnclosureShape {
    #[default]
    Box,
    Cylinder,
}

impl EnclosureShape {
    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Cylinder => "Cylinder",
        }
    }

    pub fn rpcKey(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Cylinder => "cylinder",
        }
    }
}

#[derive(Debug, Clone)]
pub struct EnclosureToolOpts {
    pub shape: EnclosureShape,
    pub symmetric: bool,
    pub padding: [f64; 6],
    pub subtractModel: bool,
}

impl Default for EnclosureToolOpts {
    fn default() -> Self {
        Self {
            shape: EnclosureShape::Box,
            symmetric: false,
            padding: [0.5, 1.5, 0.5, 0.5, 0.5, 0.5],
            subtractModel: true,
        }
    }
}

impl EnclosureToolOpts {
    pub fn applySymmetric(&mut self, val: f64) {
        let v = val.max(0.0);
        self.padding = [v, v, v, v, v, v];
    }
}

#[derive(Debug, Clone, Default)]
pub struct VolumeExtractOpts {
    pub capFaces: BTreeSet<u32>,
    pub seedFace: Option<u32>,
    pub highlightCavityFaces: bool,
    pub cavityFaceIds: BTreeSet<u32>,
    pub leakDetected: bool,
}

#[derive(Debug, Clone)]
pub struct RepairToolOpts {
    pub toleranceM: f64,
    pub intoSolid: bool,
}

impl Default for RepairToolOpts {
    fn default() -> Self {
        Self {
            toleranceM: 1e-4,
            intoSolid: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SketchShapeKind {
    #[default]
    Circle,
    Rectangle,
    Polygon,
    Arc,
    Line,
    Spline,
    Ellipse,
}

impl SketchShapeKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Circle => "Circle",
            Self::Rectangle => "Rect",
            Self::Polygon => "Poly",
            Self::Arc => "Arc",
            Self::Line => "Line",
            Self::Spline => "Spline",
            Self::Ellipse => "Ellipse",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SketchSubOp {
    #[default]
    Draw,
    Offset2D,
    Corner2D,
    Boolean2D,
    Trim2D,
}

#[derive(Debug, Clone)]
pub struct Sketch2DOpts {
    pub shape: SketchShapeKind,
    pub subOp: SketchSubOp,
    pub sides: usize,
    pub revolveAngleDeg: f64,
    pub revolveAxis: MoveAxisMode,
    pub pipeRadiusM: f64,
    pub construction: bool,
    pub autoLookAt: bool,
    pub sliceModel: bool,
    pub compassOffsetM: f64,
}

impl Default for Sketch2DOpts {
    fn default() -> Self {
        Self {
            shape: SketchShapeKind::Circle,
            subOp: SketchSubOp::Draw,
            sides: 6,
            revolveAngleDeg: 360.0,
            revolveAxis: MoveAxisMode::AxisY,
            pipeRadiusM: 0.04,
            construction: false,
            autoLookAt: true,
            sliceModel: false,
            compassOffsetM: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrimitiveKind {
    #[default]
    Box,
    Cylinder,
    Sphere,
    Cone,
    Torus,
}

impl PrimitiveKind {
    pub const ALL: [Self; 5] = [Self::Box, Self::Cylinder, Self::Sphere, Self::Cone, Self::Torus];

    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Cylinder => "Cyl",
            Self::Sphere => "Sphere",
            Self::Cone => "Cone",
            Self::Torus => "Torus",
        }
    }

    pub fn rpcKey(self) -> &'static str {
        match self {
            Self::Box => "box",
            Self::Cylinder => "cylinder",
            Self::Sphere => "sphere",
            Self::Cone => "cone",
            Self::Torus => "torus",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PrimitiveRole {
    #[default]
    Solid,
    Fluid,
    MrfZone,
    PorousZone,
}

impl PrimitiveRole {
    pub const ALL: [Self; 4] = [Self::Solid, Self::Fluid, Self::MrfZone, Self::PorousZone];

    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid",
            Self::Fluid => "Fluid",
            Self::MrfZone => "MRF",
            Self::PorousZone => "Porous",
        }
    }

    pub fn rpcKey(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Fluid => "fluid",
            Self::MrfZone => "mrf",
            Self::PorousZone => "porous",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PrimitiveToolOpts {
    pub kind: PrimitiveKind,
    pub role: PrimitiveRole,
    pub origin: [f64; 3],
    pub dims: [f64; 3],
    pub radiusM: f64,
    pub radius2M: f64,
    pub addAsNewBody: bool,
}

impl Default for PrimitiveToolOpts {
    fn default() -> Self {
        Self {
            kind: PrimitiveKind::Cylinder,
            role: PrimitiveRole::MrfZone,
            origin: [0.0, 0.0, 0.0],
            dims: [0.4, 0.4, 0.5],
            radiusM: 0.20,
            radius2M: 0.08,
            addAsNewBody: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MirrorToolOpts {
    pub preset: SplitPlanePreset,
    pub offsetM: f64,
    pub keepOriginal: bool,
}

impl Default for MirrorToolOpts {
    fn default() -> Self {
        Self {
            preset: SplitPlanePreset::PlaneYZ,
            offsetM: 0.0,
            keepOriginal: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PatternKind {
    #[default]
    Linear,
    Circular,
}

impl PatternKind {
    pub const ALL: [Self; 2] = [Self::Linear, Self::Circular];

    pub fn label(self) -> &'static str {
        match self {
            Self::Linear => "Linear",
            Self::Circular => "Circular",
        }
    }
}

#[derive(Debug, Clone)]
pub struct PatternToolOpts {
    pub kind: PatternKind,
    pub axis: MoveAxisMode,
    pub count: usize,
    pub pitchM: f64,
    pub totalAngleDeg: f64,
}

impl Default for PatternToolOpts {
    fn default() -> Self {
        Self {
            kind: PatternKind::Circular,
            axis: MoveAxisMode::AxisZ,
            count: 4,
            pitchM: 0.25,
            totalAngleDeg: 360.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoftToolOpts {
    pub radiusStartM: f64,
    pub radiusEndM: f64,
    pub heightM: f64,
}

impl Default for LoftToolOpts {
    fn default() -> Self {
        Self {
            radiusStartM: 0.16,
            radiusEndM: 0.08,
            heightM: 0.40,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CadBodySummary {
    pub bodyId: u32,
    pub name: String,
    pub role: String,
    pub firstFaceId: u32,
    pub lastFaceId: u32,
}

#[derive(Debug, Clone, Default)]
pub struct CadMassReport {
    pub isSolid: bool,
    pub faceCount: usize,
    pub edgeCount: usize,
    pub openEdgeCount: usize,
    pub solidCount: usize,
    pub volumeM3: f64,
    pub areaM2: f64,
    pub centroid: [f64; 3],
    pub bboxMin: [f64; 3],
    pub bboxMax: [f64; 3],
    pub bodies: Vec<CadBodySummary>,
    pub interfering: bool,
    pub overlapVolumeM3: f64,
    pub interferencePairs: Vec<freeFOAMProtocol::CadInterferencePair>,
    pub exactDistanceM: Option<f64>,
    pub curveCount: usize,
    pub curvesClosed: bool,
    pub clampedLimit: bool,
    pub clampedValue: Option<f64>,
    pub stlOpenEdges: u32,
    pub stlNonManifoldEdges: u32,
    pub stlShellCount: u32,
    pub stlTriCount: u32,
    pub note: String,
}

#[derive(Debug, Clone, Default)]
pub struct CadGizmoDragState {
    pub activeAxis: Option<u8>,
    pub dragging: bool,
    pub liveBaseCaptured: bool,
    pub liveBaseIsSurface: bool,
    pub liveBaseIsEdge: bool,
    pub liveBaseBodyId: u32,
    pub liveBaseFaceId: u32,
    pub liveBaseNormal: [f64; 3],
    pub liveBaseAnchorWorld: [f32; 3],
    pub liveBaseArmLen: f32,
    pub maxClampedVal: Option<f64>,
    pub rawDragVal: f64,
    pub kernelFrameValid: bool,
    pub kernelIsEdge: bool,
    pub kernelIsConcave: bool,
    pub kernelAnchor: [f32; 3],
    pub kernelNormal: [f32; 3],
    pub kernelSurfaceKind: String,
    pub kernelRadiusM: f64,
    pub dragStartScreen: [f32; 2],
    pub dragStartValue: f64,
    pub dragStartParam: f64,
    pub dragStartAngleRad: f64,
    pub dragHasStartParam: bool,
    pub ctrlCopyActive: bool,
    pub dragAxisScreen: [f32; 2],
    pub dragAxisPx: f32,
    pub anchorWorld: [f32; 3],
    pub anchorNormal: [f32; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompassUcs {
    pub origin: [f64; 3],
    pub xAxis: [f64; 3],
    pub yAxis: [f64; 3],
    pub zAxis: [f64; 3],
    pub label: String,
}

impl Default for CompassUcs {
    fn default() -> Self {
        Self::worldXy()
    }
}

impl CompassUcs {
    pub fn worldXy() -> Self {
        Self {
            origin: [0.0, 0.0, 0.0],
            xAxis: [1.0, 0.0, 0.0],
            yAxis: [0.0, 1.0, 0.0],
            zAxis: [0.0, 0.0, 1.0],
            label: "WCS: Oxy (+Z)".to_string(),
        }
    }

    pub fn planeYzXPlus(origin: [f64; 3]) -> Self {
        Self {
            origin,
            xAxis: [0.0, 1.0, 0.0],
            yAxis: [0.0, 0.0, 1.0],
            zAxis: [1.0, 0.0, 0.0],
            label: "UCS: Oyz (+X)".to_string(),
        }
    }

    pub fn planeXzYPlus(origin: [f64; 3]) -> Self {
        Self {
            origin,
            xAxis: [0.0, 0.0, 1.0],
            yAxis: [1.0, 0.0, 0.0],
            zAxis: [0.0, 1.0, 0.0],
            label: "UCS: Oxz (+Y)".to_string(),
        }
    }

    pub fn planeXyZPlus(origin: [f64; 3]) -> Self {
        Self {
            origin,
            xAxis: [1.0, 0.0, 0.0],
            yAxis: [0.0, 1.0, 0.0],
            zAxis: [0.0, 0.0, 1.0],
            label: "UCS: Oxy (+Z)".to_string(),
        }
    }

    pub fn fromFace(centroid: [f64; 3], normal: [f64; 3]) -> Self {
        let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
        let z = if len > 1e-12 {
            [normal[0] / len, normal[1] / len, normal[2] / len]
        } else {
            [0.0, 0.0, 1.0]
        };
        let refAxis = if z[2].abs() >= 0.9 {
            [0.0, 1.0, 0.0]
        } else {
            [0.0, 0.0, 1.0]
        };
        let cx = [
            refAxis[1] * z[2] - refAxis[2] * z[1],
            refAxis[2] * z[0] - refAxis[0] * z[2],
            refAxis[0] * z[1] - refAxis[1] * z[0],
        ];
        let xLen = (cx[0] * cx[0] + cx[1] * cx[1] + cx[2] * cx[2]).sqrt().max(1e-12);
        let x = [cx[0] / xLen, cx[1] / xLen, cx[2] / xLen];
        let cy = [
            z[1] * x[2] - z[2] * x[1],
            z[2] * x[0] - z[0] * x[2],
            z[0] * x[1] - z[1] * x[0],
        ];
        let yLen = (cy[0] * cy[0] + cy[1] * cy[1] + cy[2] * cy[2]).sqrt().max(1e-12);
        let y = [cy[0] / yLen, cy[1] / yLen, cy[2] / yLen];
        Self {
            origin: centroid,
            xAxis: x,
            yAxis: y,
            zAxis: z,
            label: "UCS: Face".to_string(),
        }
    }

    pub fn moveOrigin(&mut self, pt: [f64; 3]) {
        self.origin = pt;
        if self.label.starts_with("WCS:") {
            self.label = self.label.replacen("WCS:", "UCS:", 1);
        }
    }

    pub fn flipNormal(&mut self) {
        self.zAxis = [-self.zAxis[0], -self.zAxis[1], -self.zAxis[2]];
        self.yAxis = [-self.yAxis[0], -self.yAxis[1], -self.yAxis[2]];
        if self.label.contains("(+") {
            self.label = self.label.replace("(+", "(-");
        } else if self.label.contains("(-") {
            self.label = self.label.replace("(-", "(+");
        } else if !self.label.ends_with(" (Flipped)") {
            self.label.push_str(" (Flipped)");
        } else {
            self.label = self.label.trim_end_matches(" (Flipped)").to_string();
        }
    }

    pub fn isWorld(&self) -> bool {
        let origSq = self.origin[0] * self.origin[0]
            + self.origin[1] * self.origin[1]
            + self.origin[2] * self.origin[2];
        origSq < 1e-12
            && (self.xAxis[0] - 1.0).abs() < 1e-6
            && (self.yAxis[1] - 1.0).abs() < 1e-6
            && (self.zAxis[2] - 1.0).abs() < 1e-6
    }

    pub fn localToWorld(&self, u: f64, v: f64) -> [f64; 3] {
        [
            self.origin[0] + self.xAxis[0] * u + self.yAxis[0] * v,
            self.origin[1] + self.xAxis[1] * u + self.yAxis[1] * v,
            self.origin[2] + self.xAxis[2] * u + self.yAxis[2] * v,
        ]
    }

    pub fn worldToLocal(&self, pt: [f64; 3]) -> [f64; 3] {
        let rel = [
            pt[0] - self.origin[0],
            pt[1] - self.origin[1],
            pt[2] - self.origin[2],
        ];
        [
            rel[0] * self.xAxis[0] + rel[1] * self.xAxis[1] + rel[2] * self.xAxis[2],
            rel[0] * self.yAxis[0] + rel[1] * self.yAxis[1] + rel[2] * self.yAxis[2],
            rel[0] * self.zAxis[0] + rel[1] * self.zAxis[1] + rel[2] * self.zAxis[2],
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    None,
    Grid,
    Origin,
    Endpoint,
    Midpoint,
    Center,
    Intersection,
    Tangent,
    Perpendicular,
}

impl SnapKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Grid => "Grid",
            Self::Origin => "Origin",
            Self::Endpoint => "End",
            Self::Midpoint => "Mid",
            Self::Center => "Ctr",
            Self::Intersection => "X",
            Self::Tangent => "T",
            Self::Perpendicular => "⊥",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct OsnapConfig {
    pub grid: bool,
    pub endpoint: bool,
    pub midpoint: bool,
    pub center: bool,
    pub intersection: bool,
    pub tangent: bool,
    pub perpendicular: bool,
}

impl Default for OsnapConfig {
    fn default() -> Self {
        Self {
            grid: true,
            endpoint: true,
            midpoint: true,
            center: true,
            intersection: true,
            tangent: true,
            perpendicular: true,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SnapHit {
    pub uv: [f64; 2],
    pub world: [f64; 3],
    pub screenPos: [f32; 2],
    pub kind: SnapKind,
}

#[derive(Debug, Clone, Default)]
pub struct LiveDimInput {
    pub active: bool,
    pub buffer: String,
    pub bufferSecondary: String,
    pub activeField: u8,
    pub label: String,
    pub committedThisFrame: bool,
    pub lockedVal0: Option<f64>,
    pub lockedVal1: Option<f64>,
    pub frozen: bool,
}

impl LiveDimInput {
    pub fn clear(&mut self) {
        self.active = false;
        self.buffer.clear();
        self.bufferSecondary.clear();
        self.activeField = 0;
        self.label.clear();
        self.lockedVal0 = None;
        self.lockedVal1 = None;
        self.frozen = false;
    }
}

#[derive(Debug, Clone)]
pub enum SketchEntity2D {
    Line { a: [f64; 2], b: [f64; 2] },
    Rectangle { a: [f64; 2], b: [f64; 2] },
    Circle { center: [f64; 2], radius: f64 },
    Ellipse { center: [f64; 2], rx: f64, ry: f64 },
    Arc3Pt { start: [f64; 2], mid: [f64; 2], end: [f64; 2] },
    Polygon { center: [f64; 2], radius: f64, sides: usize },
    Spline { points: Vec<[f64; 2]> },
    Polyline { points: Vec<[f64; 2]>, closed: bool },
}

impl SketchEntity2D {
    pub fn isClosed(&self) -> bool {
        matches!(
            self,
            Self::Circle { .. }
                | Self::Ellipse { .. }
                | Self::Rectangle { .. }
                | Self::Polygon { .. }
                | Self::Polyline { closed: true, .. }
        )
    }

    pub fn toFbInput(&self) -> freeFOAMProtocol::SketchEntityInput {
        match self {
            Self::Line { a, b } => freeFOAMProtocol::SketchEntityInput {
                kind: "line".into(),
                x0: a[0],
                y0: a[1],
                x1: b[0],
                y1: b[1],
                ..Default::default()
            },
            Self::Rectangle { a, b } => {
                let cx = 0.5 * (a[0] + b[0]);
                let cy = 0.5 * (a[1] + b[1]);
                let width = (b[0] - a[0]).abs().max(1e-4);
                let height = (b[1] - a[1]).abs().max(1e-4);
                freeFOAMProtocol::SketchEntityInput {
                    kind: "rectangle".into(),
                    cx,
                    cy,
                    width,
                    height,
                    ..Default::default()
                }
            }
            Self::Circle { center, radius } => freeFOAMProtocol::SketchEntityInput {
                kind: "circle".into(),
                cx: center[0],
                cy: center[1],
                radius: radius.max(1e-4),
                ..Default::default()
            },
            Self::Ellipse { center, rx, ry } => freeFOAMProtocol::SketchEntityInput {
                kind: "ellipse".into(),
                cx: center[0],
                cy: center[1],
                radius1: rx.max(1e-4),
                radius2: ry.max(1e-4),
                ..Default::default()
            },
            Self::Arc3Pt { start, mid, end } => {
                let (cx, cy, r, a0, a1) = arc3PtParams(*start, *mid, *end);
                freeFOAMProtocol::SketchEntityInput {
                    kind: "arc".into(),
                    cx,
                    cy,
                    radius: r.max(1e-4),
                    startDeg: a0,
                    endDeg: a1,
                    ..Default::default()
                }
            }
            Self::Polygon { center, radius, sides } => freeFOAMProtocol::SketchEntityInput {
                kind: "polygon".into(),
                cx: center[0],
                cy: center[1],
                sides: (*sides).clamp(3, 64) as u32,
                radius: radius.max(1e-4),
                ..Default::default()
            },
            Self::Spline { points } => freeFOAMProtocol::SketchEntityInput {
                kind: "spline".into(),
                points: points.clone(),
                ..Default::default()
            },
            Self::Polyline { points, closed } => freeFOAMProtocol::SketchEntityInput {
                kind: "polyline".into(),
                closed: *closed,
                points: points.clone(),
                ..Default::default()
            },
        }
    }

    pub fn endpoints2d(&self) -> Vec<[f64; 2]> {
        match self {
            Self::Line { a, b } => vec![*a, *b],
            Self::Rectangle { a, b } => vec![*a, [b[0], a[1]], *b, [a[0], b[1]]],
            Self::Circle { .. } => Vec::new(),
            Self::Ellipse { center, rx, ry } => vec![
                [center[0] + rx, center[1]],
                [center[0] - rx, center[1]],
                [center[0], center[1] + ry],
                [center[0], center[1] - ry],
            ],
            Self::Arc3Pt { start, end, .. } => vec![*start, *end],
            Self::Polygon { center, radius, sides } => polygonVertices(*center, *radius, *sides),
            Self::Spline { points } | Self::Polyline { points, .. } => points.clone(),
        }
    }

    pub fn midpoints2d(&self) -> Vec<[f64; 2]> {
        match self {
            Self::Line { a, b } => vec![[0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]],
            Self::Rectangle { .. } => {
                let pts = self.endpoints2d();
                (0..4)
                    .map(|i| {
                        let p0 = pts[i];
                        let p1 = pts[(i + 1) % 4];
                        [0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1])]
                    })
                    .collect()
            }
            Self::Polygon { center, radius, sides } => {
                let verts = polygonVertices(*center, *radius, *sides);
                let n = verts.len();
                (0..n)
                    .map(|i| {
                        let p0 = verts[i];
                        let p1 = verts[(i + 1) % n];
                        [0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1])]
                    })
                    .collect()
            }
            Self::Arc3Pt { start, mid, end } => {
                let (cx, cy, r, a0, a1) = arc3PtParams(*start, *mid, *end);
                let am = (0.5 * (a0 + a1)).to_radians();
                vec![[cx + r * am.cos(), cy + r * am.sin()]]
            }
            Self::Polyline { points, closed } => {
                if points.len() < 2 {
                    return Vec::new();
                }
                let segs = if *closed { points.len() } else { points.len() - 1 };
                (0..segs)
                    .map(|i| {
                        let p0 = points[i];
                        let p1 = points[(i + 1) % points.len()];
                        [0.5 * (p0[0] + p1[0]), 0.5 * (p0[1] + p1[1])]
                    })
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn centers2d(&self) -> Vec<[f64; 2]> {
        match self {
            Self::Circle { center, .. }
            | Self::Ellipse { center, .. }
            | Self::Polygon { center, .. } => vec![*center],
            Self::Rectangle { a, b } => vec![[0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]],
            Self::Arc3Pt { start, mid, end } => {
                let (cx, cy, _, _, _) = arc3PtParams(*start, *mid, *end);
                vec![[cx, cy]]
            }
            _ => Vec::new(),
        }
    }

    pub fn segments2d(&self) -> Vec<([f64; 2], [f64; 2])> {
        match self {
            Self::Line { a, b } => vec![(*a, *b)],
            Self::Rectangle { a, b } => vec![
                (*a, [b[0], a[1]]),
                ([b[0], a[1]], *b),
                (*b, [a[0], b[1]]),
                ([a[0], b[1]], *a),
            ],
            Self::Polygon { center, radius, sides } => {
                let verts = polygonVertices(*center, *radius, *sides);
                let n = verts.len();
                (0..n).map(|i| (verts[i], verts[(i + 1) % n])).collect()
            }
            Self::Polyline { points, closed } => {
                if points.len() < 2 {
                    return Vec::new();
                }
                let segs = if *closed { points.len() } else { points.len() - 1 };
                (0..segs)
                    .map(|i| (points[i], points[(i + 1) % points.len()]))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn sampleLoop2d(&self, segs: usize) -> Vec<[f64; 2]> {
        let s = segs.max(8);
        match self {
            Self::Line { a, b } => vec![*a, *b],
            Self::Rectangle { a, b } => vec![*a, [b[0], a[1]], *b, [a[0], b[1]], *a],
            Self::Circle { center, radius } => (0..=s)
                .map(|i| {
                    let ang = std::f64::consts::TAU * (i as f64 / s as f64);
                    [center[0] + radius * ang.cos(), center[1] + radius * ang.sin()]
                })
                .collect(),
            Self::Ellipse { center, rx, ry } => (0..=s)
                .map(|i| {
                    let ang = std::f64::consts::TAU * (i as f64 / s as f64);
                    [center[0] + rx * ang.cos(), center[1] + ry * ang.sin()]
                })
                .collect(),
            Self::Polygon { center, radius, sides } => {
                let mut verts = polygonVertices(*center, *radius, *sides);
                if let Some(&f) = verts.first() {
                    verts.push(f);
                }
                verts
            }
            Self::Arc3Pt { start, mid, end } => sampleArc3Pt2d(*start, *mid, *end, s),
            Self::Spline { points } => points.clone(),
            Self::Polyline { points, closed } => {
                let mut out = points.clone();
                if *closed && let Some(&f) = points.first() && points.len() >= 2 {
                    out.push(f);
                }
                out
            }
        }
    }
}

pub fn polygonVertices(center: [f64; 2], radius: f64, sides: usize) -> Vec<[f64; 2]> {
    let n = sides.max(3);
    (0..n)
        .map(|i| {
            let ang = std::f64::consts::TAU * (i as f64 / n as f64);
            [center[0] + radius * ang.cos(), center[1] + radius * ang.sin()]
        })
        .collect()
}

pub fn arc3PtParams(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> (f64, f64, f64, f64, f64) {
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if !d.is_finite() || d.abs() < 1e-9 {
        let cx = 0.5 * (a[0] + c[0]);
        let cy = 0.5 * (a[1] + c[1]);
        let r = (c[0] - a[0]).hypot(c[1] - a[1]) * 0.5;
        return (cx, cy, r.max(1e-4), 0.0, 180.0);
    }
    let a2 = a[0] * a[0] + a[1] * a[1];
    let b2 = b[0] * b[0] + b[1] * b[1];
    let c2 = c[0] * c[0] + c[1] * c[1];
    let ux = (a2 * (b[1] - c[1]) + b2 * (c[1] - a[1]) + c2 * (a[1] - b[1])) / d;
    let uy = (a2 * (c[0] - b[0]) + b2 * (a[0] - c[0]) + c2 * (b[0] - a[0])) / d;
    let r = (a[0] - ux).hypot(a[1] - uy).max(1e-4);
    let angA = (a[1] - uy).atan2(a[0] - ux).to_degrees();
    let angC = (c[1] - uy).atan2(c[0] - ux).to_degrees();
    let mut span = (angC - angA).rem_euclid(360.0);
    let angB = (b[1] - uy).atan2(b[0] - ux).to_degrees();
    let midSpan = (angB - angA).rem_euclid(360.0);
    if midSpan > span {
        span = span - 360.0;
    }
    (ux, uy, r, angA, angA + span)
}

pub fn sampleArc3Pt2d(a: [f64; 2], b: [f64; 2], c: [f64; 2], segs: usize) -> Vec<[f64; 2]> {
    let n = segs.max(8);
    let (cx, cy, r, a0, a1) = arc3PtParams(a, b, c);
    if !cx.is_finite() || !cy.is_finite() || !r.is_finite() || r > 1e6 {
        return vec![a, b, c];
    }
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let ang = (a0 + (a1 - a0) * t).to_radians();
            [cx + r * ang.cos(), cy + r * ang.sin()]
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct SketchSession2D {
    pub entities: Vec<SketchEntity2D>,
    pub constructionFlags: Vec<bool>,
    pub draftPts: Vec<[f64; 2]>,
    pub closedLoopDetected: bool,
    pub hoverSnap: Option<SnapHit>,
    pub alignGuideU: Option<f64>,
    pub alignGuideV: Option<f64>,
    pub offsetDistM: f64,
    pub filletRadiusM: f64,
    pub filletChamfer: bool,
    pub boolMode: String,
}

impl Default for SketchSession2D {
    fn default() -> Self {
        Self {
            entities: Vec::new(),
            constructionFlags: Vec::new(),
            draftPts: Vec::new(),
            closedLoopDetected: false,
            hoverSnap: None,
            alignGuideU: None,
            alignGuideV: None,
            offsetDistM: 0.02,
            filletRadiusM: 0.015,
            filletChamfer: false,
            boolMode: "union".to_string(),
        }
    }
}

impl SketchSession2D {
    pub fn clear(&mut self) {
        self.entities.clear();
        self.constructionFlags.clear();
        self.draftPts.clear();
        self.closedLoopDetected = false;
        self.alignGuideU = None;
        self.alignGuideV = None;
    }

    pub fn pushEntity(&mut self, ent: SketchEntity2D, isConstruction: bool) {
        self.entities.push(ent);
        self.constructionFlags.push(isConstruction);
    }

    pub fn popLastEntity(&mut self) {
        self.entities.pop();
        self.constructionFlags.pop();
    }

    pub fn setEntitiesWithFlags(&mut self, ents: Vec<SketchEntity2D>, flags: Vec<bool>) {
        let len = ents.len();
        let mut cf = flags;
        cf.resize(len, false);
        self.entities = ents;
        self.constructionFlags = cf;
    }

    pub fn isEntityConstruction(&self, idx: usize) -> bool {
        self.constructionFlags.get(idx).copied().unwrap_or(false)
    }

    pub fn toFbEntities(&self) -> Vec<freeFOAMProtocol::SketchEntityInput> {
        self.entities
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.isEntityConstruction(*i))
            .map(|(_, e)| e.toFbInput())
            .collect()
    }
}

#[derive(Debug, Clone, Default)]
pub struct CadToolState {
    pub compass: CompassUcs,
    pub compassBaseOrigin: [f64; 3],
    pub osnap: OsnapConfig,
    pub sketchSession: SketchSession2D,
    pub liveDim: LiveDimInput,
    pub pickOriginPending: bool,
    pub pickFaceUcsPending: bool,
    pub pendingCompassFaceId: Option<u32>,
    pub activeTool: ActiveCadTool,
    pub bucket: SelectionBucket,
    pub secondaryFaces: BTreeSet<u32>,
    pub seedFace: Option<u32>,
    pub moveOpts: MoveToolOpts,
    pub pullOpts: PullToolOpts,
    pub fillOpts: FillToolOpts,
    pub combineOpts: CombineToolOpts,
    pub splitOpts: SplitToolOpts,
    pub shellOpts: ShellToolOpts,
    pub enclosureOpts: EnclosureToolOpts,
    pub volumeOpts: VolumeExtractOpts,
    pub repairOpts: RepairToolOpts,
    pub sketchOpts: Sketch2DOpts,
    pub primitiveOpts: PrimitiveToolOpts,
    pub mirrorOpts: MirrorToolOpts,
    pub patternOpts: PatternToolOpts,
    pub loftOpts: LoftToolOpts,
    pub massReport: Option<CadMassReport>,
    pub gizmo: CadGizmoDragState,
    pub boxSelectMode: bool,
    pub boxSelectStart: Option<[f32; 2]>,
    pub boxSelectCur: Option<[f32; 2]>,
    pub lastClickTimeSec: f64,
    pub lastClickFaceId: u32,
    pub clickStreak: u8,
    pub hoveredEdgeIdx: Option<usize>,
    pub selectedEdgeIndices: BTreeSet<usize>,
    pub autoSelectPendingSurface: bool,
    pub moveAnchorWorld: Option<[f32; 3]>,
}

impl CadToolState {
    pub fn resetCompassBase(&mut self) {
        self.compassBaseOrigin = self.compass.origin;
        self.sketchOpts.compassOffsetM = 0.0;
    }

    pub fn applyCompassOffset(&mut self) {
        let d = self.sketchOpts.compassOffsetM;
        self.compass.origin = [
            self.compassBaseOrigin[0] + self.compass.zAxis[0] * d,
            self.compassBaseOrigin[1] + self.compass.zAxis[1] * d,
            self.compassBaseOrigin[2] + self.compass.zAxis[2] * d,
        ];
        if d.abs() > 1e-9 && self.compass.label.starts_with("WCS:") {
            self.compass.label = self.compass.label.replacen("WCS:", "UCS:", 1);
        }
    }

    pub fn activate(&mut self, tool: ActiveCadTool) {
        self.activeTool = tool;
        self.sketchSession.draftPts.clear();
        self.liveDim.clear();
        self.moveOpts.anchorPickPending = false;
        self.moveOpts.copyOnDrag = false;
        self.moveOpts.distanceM = 0.0;
        self.moveOpts.angleDeg = 0.0;
        self.moveOpts.scaleFactor = 1.0;
        self.gizmo.ctrlCopyActive = false;
        self.gizmo.dragHasStartParam = false;
        self.gizmo.dragging = false;
        self.gizmo.liveBaseCaptured = false;
        self.gizmo.liveBaseIsEdge = false;
        self.gizmo.maxClampedVal = None;
        self.gizmo.rawDragVal = 0.0;
        self.gizmo.kernelFrameValid = false;
        self.gizmo.activeAxis = None;
        match tool {
            ActiveCadTool::SeedAndBound => {
                self.bucket = SelectionBucket::Secondary;
                self.seedFace = None;
            }
            ActiveCadTool::VolumeExtract => {
                self.bucket = SelectionBucket::Secondary;
                self.volumeOpts.highlightCavityFaces = false;
                self.volumeOpts.cavityFaceIds.clear();
                self.volumeOpts.leakDetected = false;
            }
            ActiveCadTool::SplitBody | ActiveCadTool::SplitFace => {
                self.bucket = SelectionBucket::Primary;
            }
            _ => {
                self.bucket = SelectionBucket::Primary;
            }
        }
    }

    pub fn resetToSelect(&mut self) {
        self.activeTool = ActiveCadTool::Select;
        self.bucket = SelectionBucket::Primary;
        self.sketchSession.draftPts.clear();
        self.sketchOpts.subOp = SketchSubOp::Draw;
        self.moveOpts.anchorPickPending = false;
        self.moveOpts.copyOnDrag = false;
        self.moveOpts.distanceM = 0.0;
        self.moveOpts.angleDeg = 0.0;
        self.moveOpts.scaleFactor = 1.0;
        self.moveAnchorWorld = None;
        self.gizmo.ctrlCopyActive = false;
        self.gizmo.dragHasStartParam = false;
        self.gizmo.dragging = false;
        self.gizmo.liveBaseCaptured = false;
        self.gizmo.liveBaseIsEdge = false;
        self.gizmo.maxClampedVal = None;
        self.gizmo.rawDragVal = 0.0;
        self.gizmo.kernelFrameValid = false;
        self.gizmo.activeAxis = None;
        self.gizmo.dragAxisScreen = [0.0, 0.0];
        self.gizmo.dragAxisPx = 0.0;
        self.boxSelectMode = false;
        self.boxSelectStart = None;
        self.boxSelectCur = None;
        self.pickOriginPending = false;
        self.pickFaceUcsPending = false;
        self.pendingCompassFaceId = None;
        self.liveDim.clear();
        self.secondaryFaces.clear();
        self.seedFace = None;
        self.volumeOpts.highlightCavityFaces = false;
        self.volumeOpts.cavityFaceIds.clear();
    }

    pub fn canCompleteWithContext(&self, hasGeometry: bool, selectedFaceCount: usize, isTargetSurface: bool) -> bool {
        let curveCount = self.massReport.as_ref().map(|r| r.curveCount).unwrap_or(0);
        let localEnts = self.sketchSession.entities.len();
        match self.activeTool {
            ActiveCadTool::Revolve => isTargetSurface || curveCount > 0 || localEnts > 0,
            ActiveCadTool::PipeSweep => curveCount > 0 || localEnts > 0,
            ActiveCadTool::RemoveFaces => hasGeometry && selectedFaceCount > 0,
            _ => self.canComplete(hasGeometry),
        }
    }

    pub fn canComplete(&self, hasGeometry: bool) -> bool {
        match self.activeTool {
            ActiveCadTool::Select => false,
            ActiveCadTool::Enclosure
            | ActiveCadTool::Sketch2D
            | ActiveCadTool::Revolve
            | ActiveCadTool::PipeSweep
            | ActiveCadTool::Loft
            | ActiveCadTool::CreatePrimitive => true,
            ActiveCadTool::SeedAndBound => self.seedFace.is_some(),
            ActiveCadTool::VolumeExtract => hasGeometry && self.volumeOpts.seedFace.is_some(),
            ActiveCadTool::Pull => hasGeometry && self.pullOpts.distanceM.abs() > 1e-9,
            ActiveCadTool::Move => hasGeometry && match self.moveOpts.kind {
                MoveKind::Translate => self.moveOpts.distanceM.abs() > 1e-9,
                MoveKind::Rotate => self.moveOpts.angleDeg.abs() > 1e-6,
                MoveKind::Scale => (self.moveOpts.scaleFactor - 1.0).abs() > 1e-6 && self.moveOpts.scaleFactor > 1e-4,
            },
            ActiveCadTool::ShellOffset => hasGeometry && self.shellOpts.thicknessM.abs() > 1e-9,
            ActiveCadTool::Fill
            | ActiveCadTool::Combine
            | ActiveCadTool::SplitBody
            | ActiveCadTool::SplitFace
            | ActiveCadTool::ShareTopology
            | ActiveCadTool::Repair
            | ActiveCadTool::CheckGeom
            | ActiveCadTool::MirrorBody
            | ActiveCadTool::PatternBody
            | ActiveCadTool::RemoveFaces
            | ActiveCadTool::InterferenceCheck
            | ActiveCadTool::ExactMeasure => hasGeometry,
        }
    }
}
