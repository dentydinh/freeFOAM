use crate::cadToolState::{ActiveCadTool, SketchShapeKind, SketchSubOp};
use crate::ui::svgIcons::SvgIcon;
use crate::ui::theme::WorkspaceTab;

#[derive(Debug, Clone)]
pub enum ToolAction {
    NewCase,
    OpenCaseDir,
    SaveSession,
    ImportCadFile,
    ExportOpenFoamCase,
    ExportCaseArchive,
    ExitApp,

    CompassWorld,
    CompassByFace,
    CompassMoveOrigin,
    CompassXPlus,
    CompassYPlus,
    CompassZPlus,
    CompassFlip,
    ViewOnCompass,

    ActivateSketchShape(SketchShapeKind),
    SketchOffset2D,
    SketchFillet2D,
    SketchTrim2D,
    SketchSectionFromBrep,
    SketchBoolean2D,

    ActivateCadTool(ActiveCadTool),
    ActivateRotateModel,
    UnifyNormals,
    ToggleBoxSelect,
    ToggleSection,

    GenerateMesh,
    CheckMesh,
    LoadSkinMesh,
    OpenMeshSetup,
    OpenExtrudeMesh,
    StlCheck,
    StlAutoFix,
    StlSplitShells,
    StlDecimate,
    StlSmooth,
    RunSolver,
    GracefulStopSolver,
    StopSolver,
    ReconstructPar,
    RunPostProcess,
    ToggleResiduals,
    OpenParaView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolPaletteTab {
    #[default]
    Compass,
    Sketch,
    Geometry,
    Prepare,
    Mesh,
    Tools,
}

impl ToolPaletteTab {
    pub const ALL: [Self; 6] = [
        Self::Compass,
        Self::Sketch,
        Self::Geometry,
        Self::Prepare,
        Self::Mesh,
        Self::Tools,
    ];

    pub fn toWorkspaceTab(self) -> WorkspaceTab {
        match self {
            Self::Compass | Self::Sketch | Self::Geometry | Self::Prepare => WorkspaceTab::Geometry,
            Self::Mesh | Self::Tools => WorkspaceTab::Mesh,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Compass => "Compass",
            Self::Sketch => "Sketch",
            Self::Geometry => "Geometry",
            Self::Prepare => "Prepare",
            Self::Mesh => "Mesh",
            Self::Tools => "Tools",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Compass => "Rapid UCS work plane, origin & axis orientation (syncs F7 grid & F8 triad)",
            Self::Sketch => "Interactive 2D sketch on Compass plane (100% SMLib v1.0.2 + OSNAP)",
            Self::Geometry => "Direct Edit, 3D Transform, Sweep, Solids & Array",
            Self::Prepare => "Booleans, CFD Fluid Domains, Share Topology & Healing",
            Self::Mesh => "Volume Mesh (VTK) & STL Facet Surface Mesh (SmPolyBrep)",
            Self::Tools => "Geometry / Mesh Diagnostics & Advanced Selection",
        }
    }

    pub fn icon(self) -> SvgIcon {
        match self {
            Self::Compass => SvgIcon::CompassUcs,
            Self::Sketch => SvgIcon::PencilSketch,
            Self::Geometry => SvgIcon::Box,
            Self::Prepare => SvgIcon::Enclosure,
            Self::Mesh => SvgIcon::GridMesh,
            Self::Tools => SvgIcon::Wrench,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolActiveKind {
    None,
    CompassWorld,
    CompassFacePending,
    CompassOriginPending,
    CompassXPlus,
    CompassYPlus,
    CompassZPlus,
    SketchShape(SketchShapeKind),
    SketchSubOp(SketchSubOp),
    ActiveTool(ActiveCadTool),
    RotateModel,
    BoxSelect,
}

pub struct ToolSpec {
    pub icon: SvgIcon,
    pub title: &'static str,
    pub hint: &'static str,
    pub action: ToolAction,
    pub activeKind: ToolActiveKind,
}

pub struct ToolCluster {
    pub id: &'static str,
    pub items: &'static [ToolSpec],
}


static COMPASS_CLUSTERS: &[ToolCluster] = &[
    ToolCluster {
        id: "compassCore",
        items: &[
            ToolSpec {
                icon: SvgIcon::UcsWorld,
                title: "World UCS (WCS)",
                hint: "Reset Compass work plane to World Oxy (+Z) at (0,0,0)",
                action: ToolAction::CompassWorld,
                activeKind: ToolActiveKind::CompassWorld,
            },
            ToolSpec {
                icon: SvgIcon::UcsFace,
                title: "UCS by Face",
                hint: "Align Compass origin & normal to selected or picked CAD face",
                action: ToolAction::CompassByFace,
                activeKind: ToolActiveKind::CompassFacePending,
            },
            ToolSpec {
                icon: SvgIcon::UcsOrigin,
                title: "Move Origin",
                hint: "Click viewport or snap point to relocate Compass origin",
                action: ToolAction::CompassMoveOrigin,
                activeKind: ToolActiveKind::CompassOriginPending,
            },
            ToolSpec {
                icon: SvgIcon::UcsXPlus,
                title: "X+ (Oyz)",
                hint: "Orient Compass work plane to Oyz with normal +X (syncs F7 grid)",
                action: ToolAction::CompassXPlus,
                activeKind: ToolActiveKind::CompassXPlus,
            },
            ToolSpec {
                icon: SvgIcon::UcsYPlus,
                title: "Y+ (Oxz)",
                hint: "Orient Compass work plane to Oxz with normal +Y (syncs F7 grid)",
                action: ToolAction::CompassYPlus,
                activeKind: ToolActiveKind::CompassYPlus,
            },
            ToolSpec {
                icon: SvgIcon::UcsZPlus,
                title: "Z+ (Oxy)",
                hint: "Orient Compass work plane to Oxy with normal +Z (syncs F7 grid)",
                action: ToolAction::CompassZPlus,
                activeKind: ToolActiveKind::CompassZPlus,
            },
        ],
    },
    ToolCluster {
        id: "compassActions",
        items: &[
            ToolSpec {
                icon: SvgIcon::RefreshCw,
                title: "Flip Normal (±)",
                hint: "Invert active Compass Z normal direction while preserving origin",
                action: ToolAction::CompassFlip,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::Eye,
                title: "View on Compass",
                hint: "Align camera normal to active Compass work plane",
                action: ToolAction::ViewOnCompass,
                activeKind: ToolActiveKind::None,
            },
        ],
    },
];

static SKETCH_CLUSTERS: &[ToolCluster] = &[
    ToolCluster {
        id: "sketchDraw",
        items: &[
            ToolSpec {
                icon: SvgIcon::SketchLine,
                title: "Line / Polyline",
                hint: "Click points on Compass plane (click Pt1 to close loop)",
                action: ToolAction::ActivateSketchShape(SketchShapeKind::Line),
                activeKind: ToolActiveKind::SketchShape(SketchShapeKind::Line),
            },
            ToolSpec {
                icon: SvgIcon::SketchRect,
                title: "Rectangle",
                hint: "Draw 2-corner rectangle on Compass plane (SmApiCreateRectangle)",
                action: ToolAction::ActivateSketchShape(SketchShapeKind::Rectangle),
                activeKind: ToolActiveKind::SketchShape(SketchShapeKind::Rectangle),
            },
            ToolSpec {
                icon: SvgIcon::SketchCircle,
                title: "Circle",
                hint: "Center + radius circle on Compass plane (SmApiCreateCircle)",
                action: ToolAction::ActivateSketchShape(SketchShapeKind::Circle),
                activeKind: ToolActiveKind::SketchShape(SketchShapeKind::Circle),
            },
            ToolSpec {
                icon: SvgIcon::SketchCircle,
                title: "Ellipse",
                hint: "Center + Rx/Ry ellipse on Compass plane (SmApiCreateEllipse)",
                action: ToolAction::ActivateSketchShape(SketchShapeKind::Ellipse),
                activeKind: ToolActiveKind::SketchShape(SketchShapeKind::Ellipse),
            },
            ToolSpec {
                icon: SvgIcon::SketchArc,
                title: "Arc (3-Pt)",
                hint: "Start -> Mid -> End 3-point arc on Compass plane (SmApiCreateArc)",
                action: ToolAction::ActivateSketchShape(SketchShapeKind::Arc),
                activeKind: ToolActiveKind::SketchShape(SketchShapeKind::Arc),
            },
            ToolSpec {
                icon: SvgIcon::SketchPolygon,
                title: "Polygon",
                hint: "Regular N-sided polygon on Compass plane (SmApiCreateRegularPolygon)",
                action: ToolAction::ActivateSketchShape(SketchShapeKind::Polygon),
                activeKind: ToolActiveKind::SketchShape(SketchShapeKind::Polygon),
            },
            ToolSpec {
                icon: SvgIcon::SketchSpline,
                title: "Spline",
                hint: "Smooth NURBS spline through control points (SmApiCreateCurveInterpPoints)",
                action: ToolAction::ActivateSketchShape(SketchShapeKind::Spline),
                activeKind: ToolActiveKind::SketchShape(SketchShapeKind::Spline),
            },
        ],
    },
    ToolCluster {
        id: "sketchEdit",
        items: &[
            ToolSpec {
                icon: SvgIcon::SketchOffset,
                title: "Offset 2D",
                hint: "Offset 2D sketch curves by SI distance [m] (SmApiOffsetCurve)",
                action: ToolAction::SketchOffset2D,
                activeKind: ToolActiveKind::SketchSubOp(SketchSubOp::Offset2D),
            },
            ToolSpec {
                icon: SvgIcon::SketchFillet,
                title: "Fillet / Chamfer 2D",
                hint: "Round or chamfer 2D profile corners (SmApiChamferFillet)",
                action: ToolAction::SketchFillet2D,
                activeKind: ToolActiveKind::SketchSubOp(SketchSubOp::Corner2D),
            },
            ToolSpec {
                icon: SvgIcon::SketchTrim,
                title: "Trim / Split",
                hint: "Intersect & trim 2D sketch curves via SMLib (SmApiIntersectCurves)",
                action: ToolAction::SketchTrim2D,
                activeKind: ToolActiveKind::SketchSubOp(SketchSubOp::Trim2D),
            },
            ToolSpec {
                icon: SvgIcon::SectionCut,
                title: "Section-to-Sketch",
                hint: "Slice active B-Rep with Compass plane into 2D sketch loops (SmApiIntersectBrepWithPlane)",
                action: ToolAction::SketchSectionFromBrep,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::SketchBoolean,
                title: "2D Boolean",
                hint: "Union, Difference, or Intersection of 2D sketch profiles (SmApiPolyBoolean)",
                action: ToolAction::SketchBoolean2D,
                activeKind: ToolActiveKind::SketchSubOp(SketchSubOp::Boolean2D),
            },
        ],
    },
];

static GEOMETRY_CLUSTERS: &[ToolCluster] = &[
    ToolCluster {
        id: "geomDirectEdit",
        items: &[
            ToolSpec {
                icon: SvgIcon::PullExtrude,
                title: "Pull (Alt+P)",
                hint: "Offset solid, fillet, or chamfer via SMLib (SI [m])",
                action: ToolAction::ActivateCadTool(ActiveCadTool::Pull),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::Pull),
            },
            ToolSpec {
                icon: SvgIcon::ArrowMove,
                title: "Move (Alt+M)",
                hint: "Translate or scale solid body along Compass/WCS axes (SI [m])",
                action: ToolAction::ActivateCadTool(ActiveCadTool::Move),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::Move),
            },
            ToolSpec {
                icon: SvgIcon::Rotate3d,
                title: "Rotate Model",
                hint: "Rotate CAD solid around Compass origin & axis (SmApiRotate)",
                action: ToolAction::ActivateRotateModel,
                activeKind: ToolActiveKind::RotateModel,
            },
            ToolSpec {
                icon: SvgIcon::FillPatch,
                title: "Fill / Remove Fillets (Alt+F)",
                hint: "Remove small CAD rounds or heal/cap open B-Rep shells (SMLib)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::Fill),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::Fill),
            },
        ],
    },
    ToolCluster {
        id: "geomSweepArray",
        items: &[
            ToolSpec {
                icon: SvgIcon::Revolve,
                title: "Revolve (Alt+R)",
                hint: "Revolve 2D sketch profile around Compass axis (SmApiCreateRotationalSweep)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::Revolve),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::Revolve),
            },
            ToolSpec {
                icon: SvgIcon::PipeSweep,
                title: "Pipe Sweep",
                hint: "Sweep circular pipe along 2D arc/spline path (SmApiCreatePipeSweep)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::PipeSweep),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::PipeSweep),
            },
            ToolSpec {
                icon: SvgIcon::LoftSkin,
                title: "Loft",
                hint: "Create smooth tapered CFD transition solid (SmApiCreateCone)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::Loft),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::Loft),
            },
            ToolSpec {
                icon: SvgIcon::ShellOffset,
                title: "Shell / Hollow",
                hint: "Hollow solid with uniform SI wall thickness (SmApiShellBrepFull)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::ShellOffset),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::ShellOffset),
            },
            ToolSpec {
                icon: SvgIcon::PrimitiveBox,
                title: "Primitive (Alt+I)",
                hint: "Insert Box, Cylinder, Sphere, Cone, or Torus on Compass frame",
                action: ToolAction::ActivateCadTool(ActiveCadTool::CreatePrimitive),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::CreatePrimitive),
            },
            ToolSpec {
                icon: SvgIcon::MirrorFlip,
                title: "Mirror Body",
                hint: "Mirror solid across Compass / symmetry plane (SmBrep::Mirror)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::MirrorBody),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::MirrorBody),
            },
            ToolSpec {
                icon: SvgIcon::PatternGrid,
                title: "Pattern (Lin/Circ)",
                hint: "Replicate fins, blades, or arrays along Compass axis (SmApiBrepCopy)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::PatternBody),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::PatternBody),
            },
        ],
    },
];

static PREPARE_CLUSTERS: &[ToolCluster] = &[
    ToolCluster {
        id: "prepBooleanSplit",
        items: &[
            ToolSpec {
                icon: SvgIcon::Boolean,
                title: "Combine (Boolean)",
                hint: "Multi-body or primitive Subtract, Union, Intersect, Merge (SMLib)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::Combine),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::Combine),
            },
            ToolSpec {
                icon: SvgIcon::SplitBody,
                title: "Split Body (Alt+S)",
                hint: "Watertight solid slice by Compass plane or picked face",
                action: ToolAction::ActivateCadTool(ActiveCadTool::SplitBody),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::SplitBody),
            },
            ToolSpec {
                icon: SvgIcon::Split,
                title: "Split Face",
                hint: "Imprint Compass cutting plane across faces for CFD boundary patches",
                action: ToolAction::ActivateCadTool(ActiveCadTool::SplitFace),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::SplitFace),
            },
        ],
    },
    ToolCluster {
        id: "prepCfdFluid",
        items: &[
            ToolSpec {
                icon: SvgIcon::Enclosure,
                title: "Fluid Enclosure (Alt+E)",
                hint: "Create Box/Cylinder external CFD domain with 6-side SI cushions [m]",
                action: ToolAction::ActivateCadTool(ActiveCadTool::Enclosure),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::Enclosure),
            },
            ToolSpec {
                icon: SvgIcon::VolumeExtract,
                title: "Volume Extract",
                hint: "Pick opening caps + internal seed to extract fluid volume",
                action: ToolAction::ActivateCadTool(ActiveCadTool::VolumeExtract),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::VolumeExtract),
            },
            ToolSpec {
                icon: SvgIcon::ShareTopo,
                title: "Share Topology",
                hint: "Conformal multi-body CHT/MRF imprint & stitch (SmApiNonManifoldBoolean)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::ShareTopology),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::ShareTopology),
            },
        ],
    },
    ToolCluster {
        id: "prepRepair",
        items: &[
            ToolSpec {
                icon: SvgIcon::StitchHeal,
                title: "Stitch & Heal",
                hint: "Sew lamina edges into watertight solid (SmApiStitchAdvanced)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::Repair),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::Repair),
            },
            ToolSpec {
                icon: SvgIcon::Trash,
                title: "Remove Faces",
                hint: "Delete selected faces and re-stitch shell (SmApiSimpleFaceStitch)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::RemoveFaces),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::RemoveFaces),
            },
            ToolSpec {
                icon: SvgIcon::UnifyNormals,
                title: "Unify Normals",
                hint: "Align inverted B-Rep face normals outward (SmApiUnifyNormals)",
                action: ToolAction::UnifyNormals,
                activeKind: ToolActiveKind::None,
            },
        ],
    },
];

static TOOLS_CLUSTERS: &[ToolCluster] = &[
    ToolCluster {
        id: "toolsDiag",
        items: &[
            ToolSpec {
                icon: SvgIcon::CheckGeom,
                title: "Check Geometry & Mass",
                hint: "Read-only SMLib solid check, open edges & mass properties",
                action: ToolAction::ActivateCadTool(ActiveCadTool::CheckGeom),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::CheckGeom),
            },
            ToolSpec {
                icon: SvgIcon::Interference,
                title: "Interference Check",
                hint: "Multi-body overlap & exact volume intersection (SmApiBrepRelationship)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::InterferenceCheck),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::InterferenceCheck),
            },
            ToolSpec {
                icon: SvgIcon::Ruler,
                title: "Exact B-Rep Gap",
                hint: "Analytical minimum distance [m] between B-Rep solids (SmApiBrepDistance)",
                action: ToolAction::ActivateCadTool(ActiveCadTool::ExactMeasure),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::ExactMeasure),
            },
            ToolSpec {
                icon: SvgIcon::GridMesh,
                title: "Mesh Quality (VTK)",
                hint: "Inspect VTK mesh cell quality, non-orthogonality & skewness",
                action: ToolAction::CheckMesh,
                activeKind: ToolActiveKind::None,
            },
        ],
    },
    ToolCluster {
        id: "toolsSelect",
        items: &[
            ToolSpec {
                icon: SvgIcon::BoxSelect,
                title: "Box / Crossing Select",
                hint: "Drag L->R for Window Select (blue) or R->L for Crossing Select (green)",
                action: ToolAction::ToggleBoxSelect,
                activeKind: ToolActiveKind::BoxSelect,
            },
            ToolSpec {
                icon: SvgIcon::SeedBound,
                title: "Seed & Boundary (Alt+B)",
                hint: "Pick boundary stopper faces + 1 seed face to flood-fill enclosed region",
                action: ToolAction::ActivateCadTool(ActiveCadTool::SeedAndBound),
                activeKind: ToolActiveKind::ActiveTool(ActiveCadTool::SeedAndBound),
            },
        ],
    },
];


static MESH_CLUSTERS: &[ToolCluster] = &[
    ToolCluster {
        id: "meshVolume",
        items: &[
            ToolSpec {
                icon: SvgIcon::GridMesh,
                title: "Load Skin Mesh",
                hint: "Load OpenFOAM boundary skin mesh via VTK + OpenMP engine",
                action: ToolAction::LoadSkinMesh,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::Cog,
                title: "Mesh Setup",
                hint: "Configure snappyHexMesh / cfMesh sizing & boundary layers",
                action: ToolAction::OpenMeshSetup,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::CheckGeom,
                title: "Check Mesh",
                hint: "Run OpenFOAM checkMesh diagnostics in WSL",
                action: ToolAction::CheckMesh,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::PullExtrude,
                title: "Extrude Mesh (2D/Wedge)",
                hint: "Run OpenFOAM extrudeMesh utility for 2D planar or axisymmetric wedge meshes",
                action: ToolAction::OpenExtrudeMesh,
                activeKind: ToolActiveKind::None,
            },
        ],
    },
    ToolCluster {
        id: "meshStlFacet",
        items: &[
            ToolSpec {
                icon: SvgIcon::CheckSquare,
                title: "Check STL",
                hint: "Inspect active STL manifoldness, open edges & shells (SmPolyBrep)",
                action: ToolAction::StlCheck,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::Wrench,
                title: "Auto-Fix STL",
                hint: "Weld vertices, remove degenerate/internal faces, stitch & fill holes (SmPolyBrep)",
                action: ToolAction::StlAutoFix,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::Layers,
                title: "Split STL Shells",
                hint: "Separate disconnected STL shells into distinct patches (SmPolyBrep)",
                action: ToolAction::StlSplitShells,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::Diamond,
                title: "Decimate STL",
                hint: "Quadric edge-collapse triangle reduction preserving sharp features (SmPolyBrep)",
                action: ToolAction::StlDecimate,
                activeKind: ToolActiveKind::None,
            },
            ToolSpec {
                icon: SvgIcon::Activity,
                title: "Smooth STL",
                hint: "Relax STL surface mesh polygons (SmPolyBrep)",
                action: ToolAction::StlSmooth,
                activeKind: ToolActiveKind::None,
            },
        ],
    },
];

pub fn clustersForTab(tab: ToolPaletteTab) -> &'static [ToolCluster] {
    match tab {
        ToolPaletteTab::Compass => COMPASS_CLUSTERS,
        ToolPaletteTab::Sketch => SKETCH_CLUSTERS,
        ToolPaletteTab::Geometry => GEOMETRY_CLUSTERS,
        ToolPaletteTab::Prepare => PREPARE_CLUSTERS,
        ToolPaletteTab::Mesh => MESH_CLUSTERS,
        ToolPaletteTab::Tools => TOOLS_CLUSTERS,
    }
}
